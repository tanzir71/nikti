use std::collections::BTreeSet;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::{
    contracts::SkillSelection,
    index::database::Database,
    llm::{
        client::ChatMessage,
        policy::{CallSite, DataClass},
        preflight::InferenceManager,
        prompts,
    },
};

use super::registry;

pub fn select(request: &str) -> SkillSelection {
    let query = normalize(request);
    let terms = query.split_whitespace().collect::<BTreeSet<_>>();
    let mut ranked = registry::list()
        .into_iter()
        .map(|skill| {
            let exact = (query.contains(&skill.id.replace('_', " ")) as i32) * 20;
            let keyword_score = skill
                .keywords
                .iter()
                .map(|keyword| normalize(keyword))
                .filter(|keyword| terms.contains(keyword.as_str()))
                .count() as i32
                * 4;
            let description_score = normalize(&skill.description)
                .split_whitespace()
                .filter(|term| terms.contains(term))
                .count() as i32;
            (skill.id, exact + keyword_score + description_score)
        })
        .collect::<Vec<_>>();
    ranked.sort_by(|left, right| right.1.cmp(&left.1).then_with(|| left.0.cmp(&right.0)));
    // A single description-word overlap (for example, "review") is too weak
    // to select a skill. Keep that request in confirmation mode instead of
    // manufacturing intent from generic language.
    let best = ranked.first().filter(|(_, score)| *score >= 2);
    let confidence = best.map_or(0.0, |(_, score)| (*score as f32 / 24.0).min(1.0));
    SkillSelection {
        skill_id: best.map(|(id, _)| id.clone()),
        confidence,
        alternatives: ranked
            .iter()
            .filter(|(_, score)| *score >= 2)
            .take(3)
            .map(|(id, _)| id.clone())
            .collect(),
        requires_confirmation: confidence < 0.72,
    }
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SelectionToolArguments {
    skill_id: String,
}

/// Let the configured local model perform the single-label classification, but
/// accept only a registry ID and derive confidence/alternatives in Rust. If the
/// endpoint is unavailable or returns an invented ID the deterministic ranker
/// remains the reviewable fallback.
pub async fn select_with_inference(
    database: &Database,
    inference: &InferenceManager,
    thread_id: Option<Uuid>,
    request: &str,
    cancellation: &CancellationToken,
) -> SkillSelection {
    let deterministic = select(request);
    if deterministic.confidence >= 0.9 {
        return deterministic;
    }
    let manifests = registry::list();
    let offered = if deterministic.alternatives.is_empty() {
        manifests.iter().take(12).collect::<Vec<_>>()
    } else {
        manifests
            .iter()
            .filter(|skill| deterministic.alternatives.contains(&skill.id))
            .collect::<Vec<_>>()
    };
    let catalogue = offered
        .iter()
        .map(|skill| {
            format!(
                "{} | {} | keywords: {}",
                skill.id,
                skill.description,
                skill
                    .keywords
                    .iter()
                    .take(6)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let thread_subject = thread_id
        .and_then(|thread_id| crate::runtime::thread_state::current(database, thread_id).ok())
        .map(|state| crate::runtime::thread_state::effective_subject(&state))
        .map(|subject| {
            format!(
                "entities {}; metrics {}; periods {}",
                subject
                    .entities
                    .iter()
                    .map(|slot| slot.value.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", "),
                subject
                    .metrics
                    .iter()
                    .map(|slot| slot.value.as_str())
                    .collect::<Vec<_>>()
                    .join(", "),
                subject
                    .periods
                    .iter()
                    .map(|slot| slot.value.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        })
        .unwrap_or_else(|| "not set".into());
    let completion = inference
        .execute_required_tool::<SelectionToolArguments>(
            database,
            None,
            CallSite::SkillSelection,
            DataClass::Confidential,
            vec![
                ChatMessage {
                    role: "system".into(),
                    content: prompts::SKILL_SELECTION.system.into(),
                },
                ChatMessage {
                    role: "user".into(),
                    content: format!(
                        "Thread subject: {thread_subject}\nRequest:\n{request}\n\nRegistered skills:\n{catalogue}"
                    ),
                },
            ],
            "select_skill",
            "Return exactly one skill ID copied from the registered catalogue.",
            cancellation,
        )
        .await;
    let Ok(completion) = completion else {
        return SkillSelection {
            requires_confirmation: true,
            ..deterministic
        };
    };
    let selected = completion.output.skill_id;
    if !offered.iter().any(|manifest| manifest.id == selected) {
        return SkillSelection {
            requires_confirmation: true,
            ..deterministic
        };
    }

    let agrees = deterministic.skill_id.as_deref() == Some(selected.as_str());
    let confidence = if agrees {
        deterministic.confidence.max(0.82)
    } else if deterministic.alternatives.contains(&selected) {
        0.68
    } else {
        0.52
    };
    let mut alternatives = vec![selected.clone()];
    alternatives.extend(
        deterministic
            .alternatives
            .into_iter()
            .filter(|candidate| candidate != &selected),
    );
    alternatives.truncate(3);
    SkillSelection {
        skill_id: Some(selected),
        confidence,
        alternatives,
        requires_confirmation: confidence < 0.72,
    }
}

fn normalize(value: &str) -> String {
    value
        .to_lowercase()
        .chars()
        .map(|character| {
            if character.is_alphanumeric() {
                character
            } else {
                ' '
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_skill_language_ranks_the_expected_manifest() {
        let selected = select("Create a source coverage map for the portfolio");
        assert_eq!(selected.skill_id.as_deref(), Some("source_coverage_map"));
        assert!(!selected.alternatives.is_empty());
    }
}
