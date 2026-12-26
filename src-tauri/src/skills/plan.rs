use std::collections::BTreeSet;

use chrono::Utc;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::{
    contracts::{ComposedText, SkillPlan},
    index::database::{Database, DatabaseError},
    llm::{
        client::ChatMessage,
        policy::{CallSite, DataClass},
        preflight::InferenceManager,
        prompts,
    },
    runtime::threads,
};

use super::registry;

type PlanningCandidates = (Vec<String>, Vec<String>, Vec<String>);

#[derive(Debug, thiserror::Error)]
pub enum PlanError {
    #[error(transparent)]
    Database(#[from] DatabaseError),
    #[error("thread was not found")]
    ThreadNotFound,
    #[error("skill {0} is not registered")]
    UnknownSkill(String),
    #[error("skill request must be one to 4000 characters")]
    InvalidRequest,
}

pub fn plan(
    database: &Database,
    thread_id: Uuid,
    skill_id: &str,
    request: &str,
) -> Result<SkillPlan, PlanError> {
    if threads::get(database, thread_id)
        .map_err(|error| match error {
            threads::ThreadError::Database(error) => PlanError::Database(error),
            threads::ThreadError::Invalid(_) => PlanError::ThreadNotFound,
        })?
        .is_none()
    {
        return Err(PlanError::ThreadNotFound);
    }
    let manifest = registry::list()
        .into_iter()
        .find(|manifest| manifest.id == skill_id)
        .ok_or_else(|| PlanError::UnknownSkill(skill_id.into()))?;
    let request = request.trim();
    if request.is_empty() || request.chars().count() > 4_000 {
        return Err(PlanError::InvalidRequest);
    }
    let output_labels = manifest
        .outputs
        .iter()
        .map(|kind| format!("{kind:?}").to_ascii_uppercase())
        .collect::<Vec<_>>()
        .join(", ");
    Ok(SkillPlan {
        id: Uuid::new_v4(),
        thread_id,
        skill_id: manifest.id,
        request: request.into(),
        summary: format!(
            "I'll run {} against the current thread's local data and produce {}. Missing inputs will remain explicit gaps.",
            manifest.title,
            if output_labels.is_empty() {
                "an inline result"
            } else {
                &output_labels
            }
        ),
        parameters: parameters_for_request(request),
        outputs: manifest.outputs,
        created_at: Utc::now(),
    })
}

fn parameters_for_request(request: &str) -> serde_json::Value {
    let period_pattern = regex::Regex::new(
        r"(?i)\b(?:FY|Q[1-4]\s*|H[12]\s*)?20\d{2}(?:\s*[–-]\s*(?:FY|Q[1-4]\s*|H[12]\s*)?20\d{2})?|\blatest\b",
    )
    .expect("period regex");
    let periods = period_pattern
        .find_iter(request)
        .map(|value| value.as_str().trim().to_owned())
        .collect::<Vec<_>>();
    let peers = regex::Regex::new(r"(?i)\s+(?:vs\.?|versus|and)\s+")
        .expect("peer regex")
        .split(request)
        .map(|value| period_pattern.replace_all(value, "").trim().to_owned())
        .filter(|value| !value.is_empty())
        .take(4)
        .collect::<Vec<_>>();
    serde_json::json!({
        "request": request,
        "entity": peers.first(),
        "peers": peers.get(1..).unwrap_or_default(),
        "period": periods.first(),
        "periods": periods,
    })
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct PlanningToolArguments {
    entities: String,
    metrics: String,
    periods: String,
    emphasis: String,
}

/// Builds a constrained plan from database-owned candidate identifiers. The
/// model may select from those identifiers but cannot add a value, formula, or
/// output format. Unknown selections are discarded before the plan reaches the
/// confirmation UI.
pub async fn plan_with_inference(
    database: &Database,
    inference: &InferenceManager,
    thread_id: Uuid,
    skill_id: &str,
    request: &str,
    cancellation: &CancellationToken,
) -> Result<SkillPlan, PlanError> {
    let fallback = plan(database, thread_id, skill_id, request)?;
    let Some(manifest) = registry::list()
        .into_iter()
        .find(|manifest| manifest.id == skill_id)
    else {
        return Err(PlanError::UnknownSkill(skill_id.into()));
    };
    if !manifest.requires_inference {
        return Ok(fallback);
    }

    let (entities, metrics, periods) = planning_candidates(database, thread_id, request)?;
    let candidates = format!(
        "Entities: {}\nMetrics: {}\nPeriods: {}",
        numbered_candidates('C', &entities),
        numbered_candidates('M', &metrics),
        numbered_candidates('P', &periods)
    );
    let completion = inference
        .execute_required_tool::<PlanningToolArguments>(
            database,
            None,
            CallSite::SkillPlanning,
            DataClass::Confidential,
            vec![
                ChatMessage {
                    role: "system".into(),
                    content: prompts::SKILL_PLANNING.system.into(),
                },
                ChatMessage {
                    role: "user".into(),
                    content: format!(
                        "Skill: {}\nDescription: {}\nRequest: {}\n\nAllowed candidates:\n{}",
                        manifest.id, manifest.description, request, candidates
                    ),
                },
            ],
            "plan_skill",
            "Select validated entities, metrics, periods, and a short qualitative emphasis for this skill plan.",
            cancellation,
        )
        .await;
    let Ok(completion) = completion else {
        return Ok(fallback);
    };

    let mut selected_entities = validated_list(&completion.output.entities, &entities, 20);
    let mut selected_metrics = validated_list(&completion.output.metrics, &metrics, 40);
    let mut selected_periods = validated_list(&completion.output.periods, &periods, 20);
    selected_entities.sort();
    selected_metrics.sort();
    selected_periods.sort();
    let emphasis = single_line(&completion.output.emphasis, 240).and_then(|value| {
        ComposedText::new(value)
            .ok()
            .map(|value| value.as_str().to_owned())
    });
    let scope = [
        (!selected_entities.is_empty())
            .then(|| format!("entities {}", selected_entities.join(", "))),
        (!selected_metrics.is_empty()).then(|| format!("metrics {}", selected_metrics.join(", "))),
        (!selected_periods.is_empty()).then(|| format!("periods {}", selected_periods.join(", "))),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join("; ");
    let output_labels = manifest
        .outputs
        .iter()
        .map(|kind| format!("{kind:?}").to_ascii_uppercase())
        .collect::<Vec<_>>()
        .join(", ");
    let scope_summary = if scope.is_empty() {
        String::new()
    } else {
        format!(" for {scope}")
    };
    Ok(SkillPlan {
        id: Uuid::new_v4(),
        thread_id,
        skill_id: manifest.id,
        request: request.trim().into(),
        summary: format!(
            "I'll run {}{}{} and produce {}. Missing inputs will remain explicit gaps.",
            manifest.title,
            scope_summary,
            emphasis
                .as_deref()
                .map(|value| format!(" with emphasis on {value}"))
                .unwrap_or_default(),
            if output_labels.is_empty() {
                "an inline result"
            } else {
                &output_labels
            }
        ),
        parameters: serde_json::json!({
            "request": request.trim(),
            "entities": selected_entities,
            "metrics": selected_metrics,
            "periods": selected_periods,
            "emphasis": emphasis,
        }),
        outputs: manifest.outputs,
        created_at: Utc::now(),
    })
}

fn planning_candidates(
    database: &Database,
    thread_id: Uuid,
    request: &str,
) -> Result<PlanningCandidates, PlanError> {
    let candidates = database
        .with_connection(|connection| {
            let entities = connection
                .prepare("SELECT id FROM entities ORDER BY id COLLATE BINARY LIMIT 200")?
                .query_map([], |row| row.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()?;
            let metrics = connection
                .prepare(
                    "SELECT DISTINCT metric FROM facts ORDER BY metric COLLATE BINARY LIMIT 200",
                )?
                .query_map([], |row| row.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()?;
            let periods = connection
                .prepare(
                    "SELECT DISTINCT period FROM facts ORDER BY period COLLATE BINARY LIMIT 100",
                )?
                .query_map([], |row| row.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()?;
            Ok((entities, metrics, periods))
        })
        .map_err(PlanError::Database)?;
    let mut priority_entities = Vec::new();
    let mut priority_metrics = Vec::new();
    let mut priority_periods = Vec::new();
    if let Ok(state) = crate::runtime::thread_state::current(database, thread_id) {
        let subject = crate::runtime::thread_state::effective_subject(&state);
        priority_entities.extend(
            subject
                .entities
                .into_iter()
                .filter_map(|slot| slot.value.id),
        );
        priority_metrics.extend(subject.metrics.into_iter().map(|slot| slot.value));
        priority_periods.extend(subject.periods.into_iter().map(|slot| slot.value));
    }
    Ok((
        rank_candidates(candidates.0, priority_entities, request, 20),
        rank_candidates(candidates.1, priority_metrics, request, 30),
        rank_candidates(candidates.2, priority_periods, request, 12),
    ))
}

fn rank_candidates(
    candidates: Vec<String>,
    priority: Vec<String>,
    request: &str,
    limit: usize,
) -> Vec<String> {
    let normalized_request = request.to_ascii_lowercase();
    let priority = priority.into_iter().collect::<BTreeSet<_>>();
    let mut candidates = candidates
        .into_iter()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    candidates.sort_by_key(|candidate| {
        (
            std::cmp::Reverse(priority.contains(candidate)),
            std::cmp::Reverse(normalized_request.contains(&candidate.to_ascii_lowercase())),
            candidate.clone(),
        )
    });
    candidates.truncate(limit);
    candidates
}

fn numbered_candidates(prefix: char, candidates: &[String]) -> String {
    candidates
        .iter()
        .enumerate()
        .map(|(index, candidate)| format!("{prefix}{}: {candidate}", index + 1))
        .collect::<Vec<_>>()
        .join(", ")
}

fn validated(values: Vec<String>, allowed: &[String], limit: usize) -> Vec<String> {
    values
        .into_iter()
        .filter(|value| allowed.contains(value))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .take(limit)
        .collect()
}

fn validated_list(values: &str, allowed: &[String], limit: usize) -> Vec<String> {
    validated(
        values
            .split(',')
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
            .collect(),
        allowed,
        limit,
    )
}

fn single_line(value: &str, limit: usize) -> Option<String> {
    let value = value.split_whitespace().collect::<Vec<_>>().join(" ");
    (!value.is_empty()).then(|| value.chars().take(limit).collect())
}
