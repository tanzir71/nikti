use std::collections::{BTreeMap, BTreeSet};

use chrono::Utc;
use regex::Regex;
use rusqlite::{OptionalExtension, params};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{
    contracts::{SkillPlan, canonical_period_ordinal},
    index::database::{Database, DatabaseError},
    skills::registry,
};

use super::{findings, preflight, run_integrity::Sources, surveillance, terminal};

const DEFAULT_SURVEILLANCE_CADENCE: i64 = 86_400;
const DEFAULT_WATCHLIST_CADENCE: i64 = 3_600;
const MAX_DUE_PER_TICK: usize = 20;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutomationNotice {
    pub automation_id: Uuid,
    pub thread_id: Uuid,
    pub title: String,
    pub body: String,
    pub event_count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ThresholdRule {
    pub metric: String,
    pub operator: String,
    pub threshold: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RecipeStep {
    pub skill_id: String,
    #[serde(default)]
    pub bound_params: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedRecipe {
    pub id: Uuid,
    pub thread_id: Uuid,
    pub name: String,
    pub steps: Vec<RecipeStep>,
}

#[derive(Debug, thiserror::Error)]
pub enum AutomationError {
    #[error(transparent)]
    Database(#[from] DatabaseError),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error("automation state is invalid: {0}")]
    Invalid(String),
    #[error("scheduled detector run failed: {0}")]
    Surveillance(String),
    #[error("saved view promotion failed: {0}")]
    SavedView(String),
}

#[derive(Debug, Clone)]
struct StoredAutomation {
    id: Uuid,
    thread_id: Uuid,
    kind: String,
    cadence_seconds: i64,
    config: serde_json::Value,
    state: serde_json::Value,
}

/// Applies the durable side effect associated with an automation/workspace
/// skill before its deterministic dataset is resolved. Repeated execution is
/// idempotent for schedules and view promotion.
pub fn prepare_execution(
    database: &Database,
    plan: &SkillPlan,
) -> Result<Vec<AutomationNotice>, AutomationError> {
    match plan.skill_id.as_str() {
        "scheduled_surveillance" => {
            let id = configure_surveillance(database, plan)?;
            // Keep the durable cadence even when the current local source
            // shape cannot complete a detector run. `run_one` records the
            // error for the schedule snapshot and the next tick may recover.
            Ok(run_one(database, id, Utc::now().timestamp())
                .ok()
                .flatten()
                .into_iter()
                .collect())
        }
        "watchlist_monitor" => {
            let id = configure_watchlist(database, plan)?;
            run_one(database, id, Utc::now().timestamp()).map(|notice| notice.into_iter().collect())
        }
        "saved_view" => {
            promote_latest_block(database, plan.thread_id)?;
            Ok(Vec::new())
        }
        "skill_recipe" => {
            save_recipe(database, plan)?;
            Ok(Vec::new())
        }
        _ => Ok(Vec::new()),
    }
}

pub fn run_due(database: &Database, now: i64) -> Result<Vec<AutomationNotice>, AutomationError> {
    due_with(database, None, now)
}

pub(crate) fn run_scheduled(
    sources: Sources<'_>,
    now: i64,
) -> Result<Vec<AutomationNotice>, AutomationError> {
    due_with(sources.portfolio, Some(sources), now)
}

fn due_with(
    database: &Database,
    sources: Option<Sources<'_>>,
    now: i64,
) -> Result<Vec<AutomationNotice>, AutomationError> {
    let due = database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT id FROM automations
             WHERE enabled = 1 AND next_run_at <= ?1
             ORDER BY next_run_at, id COLLATE BINARY LIMIT ?2",
        )?;
        statement
            .query_map(params![now, MAX_DUE_PER_TICK as i64], |row| {
                row.get::<_, String>(0)
            })?
            .collect::<Result<Vec<_>, _>>()
    })?;
    let mut notices = Vec::new();
    for id in due {
        let id =
            Uuid::parse_str(&id).map_err(|error| AutomationError::Invalid(error.to_string()))?;
        if let Ok(Some(notice)) = run_with(database, id, now, sources) {
            notices.push(notice);
        }
    }
    Ok(notices)
}

pub fn mark_notified(
    database: &Database,
    automation_id: Uuid,
    notified_at: i64,
) -> Result<(), AutomationError> {
    database.with_connection(|connection| {
        connection.execute(
            "UPDATE automation_events SET notified_at = ?2
             WHERE automation_id = ?1 AND notified_at IS NULL",
            params![automation_id.to_string(), notified_at],
        )?;
        Ok(())
    })?;
    Ok(())
}

fn configure_surveillance(database: &Database, plan: &SkillPlan) -> Result<Uuid, AutomationError> {
    let cadence = parse_cadence(&plan.request).unwrap_or(DEFAULT_SURVEILLANCE_CADENCE);
    upsert_automation(
        database,
        plan.thread_id,
        "scheduled_surveillance",
        cadence,
        &serde_json::json!({ "request": plan.request }),
    )
}

fn configure_watchlist(database: &Database, plan: &SkillPlan) -> Result<Uuid, AutomationError> {
    let rules = parse_threshold_rules(&plan.request);
    if rules.is_empty() {
        return Err(AutomationError::Invalid(
            "watchlist_monitor requires explicit metric rules such as revenue >= 100".into(),
        ));
    }
    let cadence = parse_cadence(&plan.request).unwrap_or(DEFAULT_WATCHLIST_CADENCE);
    upsert_automation(
        database,
        plan.thread_id,
        "watchlist_monitor",
        cadence,
        &serde_json::json!({ "request": plan.request, "rules": rules }),
    )
}

fn upsert_automation(
    database: &Database,
    thread_id: Uuid,
    kind: &str,
    cadence_seconds: i64,
    config: &serde_json::Value,
) -> Result<Uuid, AutomationError> {
    let existing = database.with_connection(|connection| {
        connection
            .query_row(
                "SELECT id FROM automations WHERE thread_id = ?1 AND kind = ?2",
                params![thread_id.to_string(), kind],
                |row| row.get::<_, String>(0),
            )
            .optional()
    })?;
    let id = existing
        .map(|value| {
            Uuid::parse_str(&value).map_err(|error| AutomationError::Invalid(error.to_string()))
        })
        .transpose()?
        .unwrap_or_else(Uuid::new_v4);
    let now = Utc::now().timestamp();
    database.with_connection(|connection| {
        connection.execute(
            "INSERT INTO automations (
               id, thread_id, kind, cadence_seconds, config, state, enabled,
               last_run_at, next_run_at, last_error, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, '{}', 1, NULL, ?6, NULL, ?6, ?6)
             ON CONFLICT(thread_id, kind) DO UPDATE SET
               cadence_seconds = excluded.cadence_seconds,
               config = excluded.config,
               enabled = 1,
               next_run_at = excluded.next_run_at,
               last_error = NULL,
               updated_at = excluded.updated_at",
            params![
                id.to_string(),
                thread_id.to_string(),
                kind,
                cadence_seconds,
                serde_json::to_string(config).map_err(json_to_sql_error)?,
                now,
            ],
        )?;
        Ok(())
    })?;
    Ok(id)
}

fn run_one(
    database: &Database,
    automation_id: Uuid,
    now: i64,
) -> Result<Option<AutomationNotice>, AutomationError> {
    run_with(database, automation_id, now, None)
}

fn run_with(
    database: &Database,
    automation_id: Uuid,
    now: i64,
    sources: Option<Sources<'_>>,
) -> Result<Option<AutomationNotice>, AutomationError> {
    let automation = load_automation(database, automation_id)?;
    let result = match automation.kind.as_str() {
        "scheduled_surveillance" => run_surveillance(database, &automation, now, sources),
        "watchlist_monitor" => run_watchlist(database, &automation, now),
        other => Err(AutomationError::Invalid(format!(
            "unknown automation kind {other}"
        ))),
    };
    let next_run = now.saturating_add(automation.cadence_seconds.max(60));
    let error = result.as_ref().err().map(ToString::to_string);
    database.with_connection(|connection| {
        connection.execute(
            "UPDATE automations SET last_run_at = ?2, next_run_at = ?3,
                    last_error = ?4, updated_at = ?2 WHERE id = ?1",
            params![automation_id.to_string(), now, next_run, error],
        )?;
        Ok(())
    })?;
    result
}

fn load_automation(
    database: &Database,
    automation_id: Uuid,
) -> Result<StoredAutomation, AutomationError> {
    let record = database.with_connection(|connection| {
        connection
            .query_row(
                "SELECT thread_id, kind, cadence_seconds, config, state
                 FROM automations WHERE id = ?1 AND enabled = 1",
                [automation_id.to_string()],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, i64>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                    ))
                },
            )
            .optional()
    })?;
    let Some((thread_id, kind, cadence_seconds, config, state)) = record else {
        return Err(AutomationError::Invalid(
            "automation was not found or is disabled".into(),
        ));
    };
    Ok(StoredAutomation {
        id: automation_id,
        thread_id: Uuid::parse_str(&thread_id)
            .map_err(|error| AutomationError::Invalid(error.to_string()))?,
        kind,
        cadence_seconds,
        config: serde_json::from_str(&config)?,
        state: serde_json::from_str(&state)?,
    })
}

fn run_surveillance(
    database: &Database,
    automation: &StoredAutomation,
    now: i64,
    sources: Option<Sources<'_>>,
) -> Result<Option<AutomationNotice>, AutomationError> {
    let run = preflight::run_for_thread(database, automation.thread_id)
        .map_err(|error| AutomationError::Surveillance(error.to_string()))?;
    if let Some(sources) = sources {
        sources
            .refresh(run.id)
            .map_err(|e| AutomationError::Surveillance(e.to_string()))?;
    }
    surveillance::run_to_review(database, run.id)
        .map_err(|error| AutomationError::Surveillance(error.to_string()))?;
    let findings = findings::list_for_run(database, run.id)
        .map_err(|error| AutomationError::Surveillance(error.to_string()))?;
    let mut new_titles = Vec::new();
    for finding in findings {
        let payload = serde_json::json!({
            "runId": run.id,
            "findingFingerprint": finding.fingerprint,
            "headline": finding.headline,
            "severity": finding.severity,
        });
        if insert_event(
            database,
            automation.id,
            &finding.fingerprint,
            "new_finding",
            &payload,
            now,
        )? {
            new_titles.push(finding.headline);
        }
    }
    if new_titles.is_empty() {
        return Ok(None);
    }
    let preview = new_titles
        .iter()
        .take(3)
        .cloned()
        .collect::<Vec<_>>()
        .join("; ");
    Ok(Some(AutomationNotice {
        automation_id: automation.id,
        thread_id: automation.thread_id,
        title: "New surveillance findings".into(),
        body: format!("{} new finding(s): {preview}", new_titles.len()),
        event_count: new_titles.len() as u32,
    }))
}

fn run_watchlist(
    database: &Database,
    automation: &StoredAutomation,
    now: i64,
) -> Result<Option<AutomationNotice>, AutomationError> {
    let rules = automation
        .config
        .get("rules")
        .cloned()
        .ok_or_else(|| AutomationError::Invalid("watchlist rules are missing".into()))?;
    let rules: Vec<ThresholdRule> = serde_json::from_value(rules)?;
    let observations = latest_observations(database, &rules)?;
    let mut previous = serde_json::from_value::<BTreeMap<String, bool>>(automation.state.clone())
        .unwrap_or_default();
    let mut next = BTreeMap::new();
    let mut crossed = Vec::new();
    for observation in observations {
        let key = format!(
            "{}:{}:{}:{}",
            observation.entity_id,
            observation.rule.metric,
            observation.rule.operator,
            observation.rule.threshold
        );
        let triggered = compare(
            &observation.value,
            &observation.rule.operator,
            &observation.rule.threshold,
        )?;
        if triggered && !previous.remove(&key).unwrap_or(false) {
            let fingerprint = format!(
                "sha256:{}",
                hex::encode(Sha256::digest(format!(
                    "{key}:{}:{}",
                    observation.period, observation.value
                )))
            );
            let payload = serde_json::json!({
                "entityId": observation.entity_id,
                "entity": observation.entity_name,
                "metric": observation.rule.metric,
                "operator": observation.rule.operator,
                "threshold": observation.rule.threshold,
                "value": observation.value,
                "period": observation.period,
            });
            if insert_event(
                database,
                automation.id,
                &fingerprint,
                "threshold_crossing",
                &payload,
                now,
            )? {
                crossed.push(format!(
                    "{} {} {} {} ({} in {})",
                    observation.entity_name,
                    observation.rule.metric,
                    observation.rule.operator,
                    observation.rule.threshold,
                    observation.value,
                    observation.period
                ));
            }
        }
        next.insert(key, triggered);
    }
    database.with_connection(|connection| {
        connection.execute(
            "UPDATE automations SET state = ?2 WHERE id = ?1",
            params![
                automation.id.to_string(),
                serde_json::to_string(&next).map_err(json_to_sql_error)?
            ],
        )?;
        Ok(())
    })?;
    if crossed.is_empty() {
        return Ok(None);
    }
    Ok(Some(AutomationNotice {
        automation_id: automation.id,
        thread_id: automation.thread_id,
        title: "Watchlist threshold crossed".into(),
        body: crossed
            .iter()
            .take(3)
            .cloned()
            .collect::<Vec<_>>()
            .join("; "),
        event_count: crossed.len() as u32,
    }))
}

#[derive(Debug)]
struct Observation {
    entity_id: String,
    entity_name: String,
    period: String,
    value: String,
    rule: ThresholdRule,
}

fn latest_observations(
    database: &Database,
    rules: &[ThresholdRule],
) -> Result<Vec<Observation>, AutomationError> {
    let wanted = rules
        .iter()
        .map(|rule| rule.metric.as_str())
        .collect::<BTreeSet<_>>();
    let facts = database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT fact.company_id, entity.canonical_name, fact.metric, fact.period, fact.value
             FROM workspace_facts fact JOIN entities entity ON entity.id = fact.company_id
             WHERE entity.in_portfolio = 1
             ORDER BY fact.company_id, fact.metric, fact.period, fact.id",
        )?;
        statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()
    })?;
    let mut latest = BTreeMap::<(String, String), (i64, String, String, String)>::new();
    for (entity_id, entity_name, metric, period, value) in facts {
        let metric = canonical_metric(&metric);
        if !wanted.contains(metric.as_str()) {
            continue;
        }
        let ordinal = canonical_period_ordinal(&period).unwrap_or(i64::MIN);
        let entry = latest.entry((entity_id.clone(), metric)).or_insert((
            ordinal,
            entity_name.clone(),
            period.clone(),
            value.clone(),
        ));
        if ordinal >= entry.0 {
            *entry = (ordinal, entity_name, period, value);
        }
    }
    let mut output = Vec::new();
    for ((entity_id, metric), (_, entity_name, period, value)) in latest {
        for rule in rules.iter().filter(|rule| rule.metric == metric) {
            output.push(Observation {
                entity_id: entity_id.clone(),
                entity_name: entity_name.clone(),
                period: period.clone(),
                value: value.clone(),
                rule: rule.clone(),
            });
        }
    }
    Ok(output)
}

fn insert_event(
    database: &Database,
    automation_id: Uuid,
    fingerprint: &str,
    kind: &str,
    payload: &serde_json::Value,
    now: i64,
) -> Result<bool, AutomationError> {
    Ok(database.with_connection(|connection| {
        connection.execute(
            "INSERT OR IGNORE INTO automation_events (
               id, automation_id, fingerprint, kind, payload, created_at, notified_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL)",
            params![
                Uuid::new_v4().to_string(),
                automation_id.to_string(),
                fingerprint,
                kind,
                serde_json::to_string(payload).map_err(json_to_sql_error)?,
                now,
            ],
        )
    })? > 0)
}

fn promote_latest_block(
    database: &Database,
    thread_id: Uuid,
) -> Result<Option<Uuid>, AutomationError> {
    let Some(block) = terminal::list_blocks(database, thread_id)
        .map_err(|error| AutomationError::SavedView(error.to_string()))?
        .into_iter()
        .last()
    else {
        return Ok(None);
    };
    let promoted =
        terminal::promote_persisted_block(database, thread_id, block.id, crate::identity::local())
            .map_err(|error| AutomationError::SavedView(error.to_string()))?;
    Ok(Some(promoted.id))
}

pub fn recipe_steps(plan: &SkillPlan) -> Result<Vec<RecipeStep>, AutomationError> {
    let manifests = registry::list();
    let allowed = manifests
        .iter()
        .filter(|manifest| manifest.id != "skill_recipe")
        .map(|manifest| manifest.id.as_str())
        .collect::<BTreeSet<_>>();
    let mut steps = plan
        .parameters
        .get("steps")
        .cloned()
        .and_then(|value| serde_json::from_value::<Vec<RecipeStep>>(value).ok())
        .unwrap_or_else(|| {
            let normalized = normalize(&plan.request);
            let mut found = manifests
                .iter()
                .filter(|manifest| manifest.id != "skill_recipe")
                .filter_map(|manifest| {
                    let needle = manifest.id.replace('_', " ");
                    normalized.find(&needle).map(|position| {
                        (
                            position,
                            RecipeStep {
                                skill_id: manifest.id.clone(),
                                bound_params: serde_json::json!({}),
                            },
                        )
                    })
                })
                .collect::<Vec<_>>();
            found.sort_by_key(|(position, _)| *position);
            found.into_iter().map(|(_, step)| step).collect()
        });
    steps.dedup_by(|left, right| {
        left.skill_id == right.skill_id && left.bound_params == right.bound_params
    });
    if steps.is_empty() {
        return Err(AutomationError::Invalid(
            "recipe must contain at least one registered skill ID".into(),
        ));
    }
    if steps.len() > 20 {
        return Err(AutomationError::Invalid(
            "recipe exceeds the 20-step limit".into(),
        ));
    }
    for step in &steps {
        if !allowed.contains(step.skill_id.as_str()) || !registry::is_executable(&step.skill_id) {
            return Err(AutomationError::Invalid(format!(
                "recipe step {} is not an executable registered skill",
                step.skill_id
            )));
        }
        if !step.bound_params.is_object() {
            return Err(AutomationError::Invalid(format!(
                "recipe step {} bound_params must be an object",
                step.skill_id
            )));
        }
    }
    Ok(steps)
}

fn save_recipe(database: &Database, plan: &SkillPlan) -> Result<SavedRecipe, AutomationError> {
    let steps = recipe_steps(plan)?;
    let id = Uuid::new_v4();
    let now = Utc::now().timestamp();
    let name = plan
        .parameters
        .get("name")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("Thread skill recipe")
        .trim()
        .chars()
        .take(120)
        .collect::<String>();
    database.with_connection(|connection| {
        connection.execute(
            "INSERT INTO skill_recipes (id, thread_id, name, steps, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
            params![
                id.to_string(),
                plan.thread_id.to_string(),
                name,
                serde_json::to_string(&steps).map_err(json_to_sql_error)?,
                now,
            ],
        )?;
        Ok(())
    })?;
    Ok(SavedRecipe {
        id,
        thread_id: plan.thread_id,
        name,
        steps,
    })
}

fn parse_threshold_rules(request: &str) -> Vec<ThresholdRule> {
    let rule = Regex::new(
        r"(?i)([a-z][a-z0-9 _-]{0,80}?)\s*(<=|>=|=|<|>)\s*(-?[0-9][0-9,]*(?:\.[0-9]+)?)",
    )
    .expect("threshold regex is valid");
    let mut output = Vec::new();
    for capture in rule.captures_iter(request).take(100) {
        let metric = canonical_metric(capture.get(1).map_or("", |value| value.as_str()));
        let threshold = capture
            .get(3)
            .map_or("", |value| value.as_str())
            .replace(',', "");
        if metric.is_empty() || threshold.parse::<Decimal>().is_err() {
            continue;
        }
        output.push(ThresholdRule {
            metric,
            operator: capture.get(2).map_or("", |value| value.as_str()).into(),
            threshold,
        });
    }
    output
}

fn parse_cadence(request: &str) -> Option<i64> {
    let lower = request.to_ascii_lowercase();
    if lower.contains("weekly") || lower.contains("every week") {
        return Some(7 * 86_400);
    }
    if lower.contains("daily") || lower.contains("every day") {
        return Some(86_400);
    }
    if lower.contains("hourly") || lower.contains("every hour") {
        return Some(3_600);
    }
    let cadence =
        Regex::new(r"every\s+([0-9]{1,4})\s+(minute|minutes|hour|hours|day|days|week|weeks)")
            .expect("cadence regex is valid");
    let captures = cadence.captures(&lower)?;
    let amount = captures.get(1)?.as_str().parse::<i64>().ok()?;
    let unit = match captures.get(2)?.as_str() {
        "minute" | "minutes" => 60,
        "hour" | "hours" => 3_600,
        "day" | "days" => 86_400,
        "week" | "weeks" => 7 * 86_400,
        _ => return None,
    };
    Some(amount.saturating_mul(unit).clamp(60, 366 * 86_400))
}

fn compare(value: &str, operator: &str, threshold: &str) -> Result<bool, AutomationError> {
    let value = value.replace(',', "").parse::<Decimal>().map_err(|_| {
        AutomationError::Invalid(format!("fact value {value} is not an exact decimal"))
    })?;
    let threshold = threshold.parse::<Decimal>().map_err(|_| {
        AutomationError::Invalid(format!("threshold {threshold} is not an exact decimal"))
    })?;
    Ok(match operator {
        "<=" => value <= threshold,
        ">=" => value >= threshold,
        "<" => value < threshold,
        ">" => value > threshold,
        "=" => value == threshold,
        _ => {
            return Err(AutomationError::Invalid(format!(
                "unsupported threshold operator {operator}"
            )));
        }
    })
}

fn canonical_metric(value: &str) -> String {
    value
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character
            } else {
                '_'
            }
        })
        .collect::<String>()
        .split('_')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("_")
}

fn normalize(value: &str) -> String {
    value
        .to_ascii_lowercase()
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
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

fn json_to_sql_error(error: serde_json::Error) -> rusqlite::Error {
    rusqlite::Error::ToSqlConversionFailure(Box::new(error))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        contracts::{ArtifactKind, NewThreadInput, SkillPlan, ThreadKind},
        runtime::threads,
    };

    fn plan(database: &Database, skill_id: &str, request: &str) -> SkillPlan {
        let thread = threads::create(
            database,
            NewThreadInput {
                title: "Automation fixture".into(),
                kind: ThreadKind::Surveillance,
                scope: "portfolio".into(),
                period: None,
            },
        )
        .unwrap();
        SkillPlan {
            id: Uuid::new_v4(),
            thread_id: thread.id,
            skill_id: skill_id.into(),
            request: request.into(),
            summary: String::new(),
            parameters: serde_json::json!({ "request": request }),
            outputs: vec![ArtifactKind::Markdown],
            created_at: Utc::now(),
        }
    }

    #[test]
    fn watchlist_crossings_are_stateful_and_fingerprint_deduplicated() {
        let database = Database::open_in_memory().unwrap();
        let plan = plan(&database, "watchlist_monitor", "revenue >= 100 every hour");
        database
            .with_connection(|connection| {
                connection.execute_batch(
                    "INSERT INTO entities (id, kind, canonical_name, aliases, in_portfolio)
                     VALUES ('alpha', 'company', 'Alpha', '[]', 1);
                     INSERT INTO documents (id, source, content_hash) VALUES ('doc', 'local', 'hash');
                     INSERT INTO facts (
                       backend_record_id, company_id, metric, period, value, unit,
                       source_document_id, source_page, source_bbox, fetched_at,
                       adapter_id, adapter_version
                     ) VALUES ('fact', 'alpha', 'revenue', 'FY2024', '125', 'SAR',
                       'doc', 1, '{}', 1, 'fixture', 'v1');",
                )?;
                Ok(())
            })
            .unwrap();
        let first = prepare_execution(&database, &plan).unwrap();
        assert_eq!(first.len(), 1);
        let id = first[0].automation_id;
        assert!(
            run_one(&database, id, Utc::now().timestamp())
                .unwrap()
                .is_none()
        );
        let event_count = database
            .with_connection(|connection| {
                connection.query_row("SELECT COUNT(*) FROM automation_events", [], |row| {
                    row.get::<_, i64>(0)
                })
            })
            .unwrap();
        assert_eq!(event_count, 1);
    }

    #[test]
    fn recipes_accept_only_registered_declarative_steps() {
        let database = Database::open_in_memory().unwrap();
        let valid = plan(
            &database,
            "skill_recipe",
            "Run coverage report then red flag checklist then export memo",
        );
        let steps = recipe_steps(&valid).unwrap();
        assert_eq!(
            steps
                .iter()
                .map(|step| step.skill_id.as_str())
                .collect::<Vec<_>>(),
            ["coverage_report", "red_flag_checklist", "export_memo",]
        );
        let mut invalid = valid;
        invalid.parameters = serde_json::json!({
            "steps": [{ "skillId": "shell_exec", "boundParams": {} }]
        });
        assert!(recipe_steps(&invalid).is_err());
    }
}
