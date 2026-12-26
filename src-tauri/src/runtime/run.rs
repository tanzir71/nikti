use std::collections::{BTreeMap, BTreeSet};

use chrono::{TimeZone, Utc};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;
use ts_rs::TS;
use uuid::Uuid;

use crate::{
    contracts::RunFingerprint,
    index::database::{Database, DatabaseError},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum RunStatus {
    Queued,
    Running,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum StepStatus {
    Queued,
    Running,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum RunStepKind {
    Scope,
    Preflight,
    Sync,
    Reconcile,
    Detect,
    Check,
    Rank,
    Narrate,
    SelfCheck,
    Review,
    Export,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PersistedRunStep {
    pub id: Uuid,
    pub run_id: Uuid,
    pub ordinal: u32,
    pub kind: RunStepKind,
    pub status: StepStatus,
    pub input: Value,
    pub output: Option<Value>,
    pub dependencies: Vec<Uuid>,
    pub progress_current: u64,
    pub progress_total: Option<u64>,
    pub retry_count: u32,
    pub error: Option<String>,
    #[serde(default)]
    pub follow_ups: Vec<crate::contracts::FollowUp>,
    #[ts(type = "string | null")]
    pub started_at: Option<chrono::DateTime<Utc>>,
    #[ts(type = "string | null")]
    pub completed_at: Option<chrono::DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PersistedRun {
    pub id: Uuid,
    pub thread_id: Option<Uuid>,
    pub status: RunStatus,
    pub scope: String,
    pub fingerprint: RunFingerprint,
    pub coverage: Value,
    pub partial: bool,
    #[ts(type = "string")]
    pub created_at: chrono::DateTime<Utc>,
    #[ts(type = "string | null")]
    pub completed_at: Option<chrono::DateTime<Utc>>,
    pub steps: Vec<PersistedRunStep>,
}

#[derive(Debug, Clone)]
pub struct StepDefinition {
    pub key: String,
    pub kind: RunStepKind,
    pub input: Value,
    pub depends_on: Vec<String>,
}

#[derive(Debug, Error)]
pub enum RunError {
    #[error(transparent)]
    Database(#[from] DatabaseError),
    #[error("run definition is invalid: {0}")]
    InvalidDefinition(String),
    #[error("run or step was not found")]
    NotFound,
    #[error("run step cannot transition from {from:?} to {to:?}")]
    InvalidTransition { from: StepStatus, to: StepStatus },
    #[error("run step dependencies are not complete")]
    DependenciesIncomplete,
    #[error("stored run data is invalid: {0}")]
    StoredData(String),
}

pub fn surveillance_definition(scope: &str) -> Vec<StepDefinition> {
    let step = |key: &str, kind, depends_on: &[&str]| StepDefinition {
        key: key.into(),
        kind,
        input: serde_json::json!({ "scope": scope }),
        depends_on: depends_on.iter().map(|value| (*value).into()).collect(),
    };
    vec![
        step("scope", RunStepKind::Scope, &[]),
        step("preflight", RunStepKind::Preflight, &["scope"]),
        step("sync", RunStepKind::Sync, &["preflight"]),
        step("reconcile", RunStepKind::Reconcile, &["sync"]),
        step("detect", RunStepKind::Detect, &["reconcile"]),
        step("check", RunStepKind::Check, &["detect"]),
        step("rank", RunStepKind::Rank, &["check"]),
        step("narrate", RunStepKind::Narrate, &["rank"]),
        step("self_check", RunStepKind::SelfCheck, &["narrate"]),
        step("review", RunStepKind::Review, &["self_check"]),
        step("export", RunStepKind::Export, &["review"]),
    ]
}

pub fn create(
    database: &Database,
    thread_id: Option<Uuid>,
    scope: &str,
    fingerprint: &RunFingerprint,
    steps: Vec<StepDefinition>,
) -> Result<PersistedRun, RunError> {
    validate_definition(&steps)?;
    let run_id = Uuid::new_v4();
    let now = Utc::now().timestamp();
    let fingerprint = serde_json::to_string(fingerprint)
        .map_err(|error| RunError::InvalidDefinition(error.to_string()))?;
    database.with_connection(|connection| {
        let transaction = connection.transaction()?;
        transaction.execute(
            "INSERT INTO runs (
                id, thread_id, status, scope, fingerprint, coverage,
                created_at, completed_at, partial
             ) VALUES (?1, ?2, 'queued', ?3, ?4, '{}', ?5, NULL, 0)",
            params![
                run_id.to_string(),
                thread_id.map(|id| id.to_string()),
                scope,
                fingerprint,
                now
            ],
        )?;
        let ids: BTreeMap<String, Uuid> = steps
            .iter()
            .map(|step| (step.key.clone(), Uuid::new_v4()))
            .collect();
        for (ordinal, step) in steps.iter().enumerate() {
            transaction.execute(
                "INSERT INTO run_steps (
                    id, run_id, ordinal, kind, status, input, output,
                    started_at, completed_at, progress_current, progress_total,
                    retry_count, error
                 ) VALUES (?1, ?2, ?3, ?4, 'queued', ?5, NULL, NULL, NULL, 0, NULL, 0, NULL)",
                params![
                    ids[&step.key].to_string(),
                    run_id.to_string(),
                    ordinal as i64,
                    kind_name(step.kind),
                    serde_json::to_string(&step.input).map_err(json_to_sql_error)?,
                ],
            )?;
            for dependency in &step.depends_on {
                transaction.execute(
                    "INSERT INTO run_step_dependencies (run_id, step_id, depends_on_step_id)
                     VALUES (?1, ?2, ?3)",
                    params![
                        run_id.to_string(),
                        ids[&step.key].to_string(),
                        ids[dependency].to_string()
                    ],
                )?;
            }
        }
        transaction.commit()
    })?;
    get(database, run_id)?.ok_or(RunError::NotFound)
}

pub fn get(database: &Database, run_id: Uuid) -> Result<Option<PersistedRun>, RunError> {
    let parsed = database
        .with_connection(|connection| {
            let run = connection
                .query_row(
                    "SELECT id, thread_id, status, scope, fingerprint, coverage,
                            created_at, completed_at, partial
                     FROM runs WHERE id = ?1",
                    params![run_id.to_string()],
                    |row| {
                        Ok(StoredRun {
                            id: row.get(0)?,
                            thread_id: row.get(1)?,
                            status: row.get(2)?,
                            scope: row.get(3)?,
                            fingerprint: row.get(4)?,
                            coverage: row.get(5)?,
                            created_at: row.get(6)?,
                            completed_at: row.get(7)?,
                            partial: row.get::<_, i64>(8)? == 1,
                        })
                    },
                )
                .optional()?;
            let Some(run) = run else { return Ok(None) };
            let steps = load_steps(connection, run_id)?;
            Ok(Some((run, steps)))
        })?
        .map(|(run, steps)| parse_run(run, steps))
        .transpose()?;
    let Some(mut run) = parsed else {
        return Ok(None);
    };
    let thread_id = run.thread_id;
    for step in &mut run.steps {
        step.follow_ups =
            crate::runtime::follow_ups::plan_and_store_run_step(database, thread_id, step)
                .unwrap_or_default();
    }
    Ok(Some(run))
}

pub fn next_runnable(
    database: &Database,
    run_id: Uuid,
) -> Result<Option<PersistedRunStep>, RunError> {
    Ok(get(database, run_id)?.and_then(|run| {
        let complete: BTreeSet<Uuid> = run
            .steps
            .iter()
            .filter(|step| step.status == StepStatus::Completed)
            .map(|step| step.id)
            .collect();
        run.steps.into_iter().find(|step| {
            step.status == StepStatus::Queued
                && step
                    .dependencies
                    .iter()
                    .all(|dependency| complete.contains(dependency))
        })
    }))
}

pub fn start_step(database: &Database, step_id: Uuid) -> Result<PersistedRunStep, RunError> {
    transition_to_running(database, step_id)?;
    step(database, step_id)?.ok_or(RunError::NotFound)
}

pub fn update_progress(
    database: &Database,
    step_id: Uuid,
    current: u64,
    total: Option<u64>,
) -> Result<PersistedRunStep, RunError> {
    if total.is_some_and(|total| current > total) {
        return Err(RunError::InvalidDefinition(
            "step progress cannot exceed its total".into(),
        ));
    }
    database.with_connection(|connection| {
        let status: String = connection.query_row(
            "SELECT status FROM run_steps WHERE id = ?1",
            params![step_id.to_string()],
            |row| row.get(0),
        )?;
        if status != "running" {
            return Err(rusqlite::Error::InvalidQuery);
        }
        connection.execute(
            "UPDATE run_steps SET progress_current = ?2, progress_total = ?3 WHERE id = ?1",
            params![
                step_id.to_string(),
                current as i64,
                total.map(|value| value as i64)
            ],
        )?;
        Ok(())
    })?;
    step(database, step_id)?.ok_or(RunError::NotFound)
}

pub fn complete_step(
    database: &Database,
    step_id: Uuid,
    output: &Value,
) -> Result<PersistedRunStep, RunError> {
    finish_step(database, step_id, StepStatus::Completed, Some(output), None)?;
    step(database, step_id)?.ok_or(RunError::NotFound)
}

pub fn fail_step(
    database: &Database,
    step_id: Uuid,
    message: &str,
) -> Result<PersistedRunStep, RunError> {
    if message.trim().is_empty() || message.len() > 2_000 {
        return Err(RunError::InvalidDefinition(
            "step error must be 1-2000 characters".into(),
        ));
    }
    finish_step(database, step_id, StepStatus::Failed, None, Some(message))?;
    step(database, step_id)?.ok_or(RunError::NotFound)
}

pub fn retry_step(database: &Database, step_id: Uuid) -> Result<PersistedRunStep, RunError> {
    database.with_connection(|connection| {
        let status: String = connection.query_row(
            "SELECT status FROM run_steps WHERE id = ?1",
            params![step_id.to_string()],
            |row| row.get(0),
        )?;
        if status != "failed" {
            return Err(rusqlite::Error::InvalidQuery);
        }
        connection.execute(
            "UPDATE run_steps
             SET status = 'queued', output = NULL, started_at = NULL,
                 completed_at = NULL, progress_current = 0, progress_total = NULL,
                 retry_count = retry_count + 1, error = NULL
             WHERE id = ?1",
            params![step_id.to_string()],
        )?;
        let run_id: String = connection.query_row(
            "SELECT run_id FROM run_steps WHERE id = ?1",
            params![step_id.to_string()],
            |row| row.get(0),
        )?;
        connection.execute(
            "UPDATE runs SET status = 'running', completed_at = NULL WHERE id = ?1",
            params![run_id],
        )?;
        Ok(())
    })?;
    step(database, step_id)?.ok_or(RunError::NotFound)
}

pub fn cancel(database: &Database, run_id: Uuid) -> Result<PersistedRun, RunError> {
    let now = Utc::now().timestamp();
    database.with_connection(|connection| {
        let changed = connection.execute(
            "UPDATE runs
             SET status = 'cancelled', completed_at = ?2, partial = 1
             WHERE id = ?1 AND status IN ('queued', 'running', 'failed')",
            params![run_id.to_string(), now],
        )?;
        if changed == 0 {
            return Err(rusqlite::Error::QueryReturnedNoRows);
        }
        connection.execute(
            "UPDATE run_steps
             SET status = 'cancelled', completed_at = ?2, error = 'cancelled by user'
             WHERE run_id = ?1 AND status IN ('queued', 'running', 'failed')",
            params![run_id.to_string(), now],
        )?;
        Ok(())
    })?;
    get(database, run_id)?.ok_or(RunError::NotFound)
}

pub fn set_coverage(database: &Database, run_id: Uuid, coverage: &Value) -> Result<(), RunError> {
    let serialized = serde_json::to_string(coverage)
        .map_err(|error| RunError::InvalidDefinition(error.to_string()))?;
    database.with_connection(|connection| {
        let changed = connection.execute(
            "UPDATE runs SET coverage = ?2 WHERE id = ?1",
            params![run_id.to_string(), serialized],
        )?;
        if changed == 0 {
            return Err(rusqlite::Error::QueryReturnedNoRows);
        }
        Ok(())
    })?;
    Ok(())
}

pub fn record_served_inference(
    database: &Database,
    run_id: Uuid,
    provider_tier: &str,
    served_provider: &str,
    served_model: &str,
) -> Result<RunFingerprint, RunError> {
    if !matches!(provider_tier, "local" | "cloud")
        || served_provider.trim().is_empty()
        || served_provider.len() > 200
        || served_model.trim().is_empty()
        || served_model.len() > 300
    {
        return Err(RunError::InvalidDefinition(
            "served provider and model must be bounded non-empty values".into(),
        ));
    }
    let mut fingerprint = get(database, run_id)?
        .ok_or(RunError::NotFound)?
        .fingerprint;
    fingerprint.served_provider = Some(served_provider.trim().into());
    fingerprint.model = Some(served_model.trim().into());
    fingerprint.provider_tier = Some(provider_tier.into());
    let serialized = serde_json::to_string(&fingerprint)
        .map_err(|error| RunError::StoredData(error.to_string()))?;
    database.with_connection(|connection| {
        connection.execute(
            "UPDATE runs SET fingerprint = ?2 WHERE id = ?1",
            params![run_id.to_string(), serialized],
        )?;
        Ok(())
    })?;
    Ok(fingerprint)
}

pub fn resume_interrupted(database: &Database) -> Result<usize, RunError> {
    database
        .with_connection(|connection| {
            let count = connection.execute(
                "UPDATE run_steps
                 SET status = 'queued', started_at = NULL, error = 'interrupted before completion'
                 WHERE status = 'running'",
                [],
            )?;
            connection.execute(
                "UPDATE runs SET status = 'queued'
                 WHERE status = 'running' AND EXISTS (
                    SELECT 1 FROM run_steps WHERE run_steps.run_id = runs.id AND run_steps.status = 'queued'
                 )",
                [],
            )?;
            Ok(count)
        })
        .map_err(Into::into)
}

pub fn replay_pinned(database: &Database, source_run_id: Uuid) -> Result<PersistedRun, RunError> {
    let source = get(database, source_run_id)?.ok_or(RunError::NotFound)?;
    let report_steps: Vec<&PersistedRunStep> = source
        .steps
        .iter()
        .take_while(|step| step.kind != RunStepKind::Export)
        .collect();
    if !matches!(report_steps.len(), 7 | 10)
        || report_steps
            .last()
            .is_none_or(|step| step.kind != RunStepKind::Review)
        || report_steps
            .iter()
            .any(|step| step.status != StepStatus::Completed)
    {
        return Err(RunError::InvalidDefinition(
            "only reviewed runs can be replayed from a pinned fingerprint".into(),
        ));
    }

    let replay = create(
        database,
        source.thread_id,
        &source.scope,
        &source.fingerprint,
        // Preserve the stored graph: legacy runs have no integrity steps.
        // Replaying must never manufacture checks that did not originally run.
        source
            .steps
            .iter()
            .map(|step| StepDefinition {
                key: step.id.to_string(),
                kind: step.kind,
                input: step.input.clone(),
                depends_on: step.dependencies.iter().map(ToString::to_string).collect(),
            })
            .collect(),
    )?;
    set_coverage(database, replay.id, &source.coverage)?;
    for source_step in report_steps {
        let target = next_runnable(database, replay.id)?.ok_or_else(|| {
            RunError::StoredData("pinned replay had no runnable target step".into())
        })?;
        if target.kind != source_step.kind {
            return Err(RunError::StoredData(format!(
                "pinned replay expected {:?}, received {:?}",
                source_step.kind, target.kind
            )));
        }
        start_step(database, target.id)?;
        complete_step(
            database,
            target.id,
            source_step.output.as_ref().unwrap_or(&Value::Null),
        )?;
    }
    database.with_connection(|connection| {
        connection.execute(
            "INSERT INTO findings (
                id, run_id, fingerprint, detector, severity, lifecycle, payload, input_fingerprint
             ) SELECT id, ?2, fingerprint, detector, severity, lifecycle, payload, input_fingerprint
               FROM findings WHERE run_id = ?1",
            params![source_run_id.to_string(), replay.id.to_string()],
        )?;
        Ok(())
    })?;
    get(database, replay.id)?.ok_or(RunError::NotFound)
}

fn transition_to_running(database: &Database, step_id: Uuid) -> Result<(), RunError> {
    database.with_connection(|connection| {
        let transaction = connection.transaction()?;
        let (run_id, status): (String, String) = transaction.query_row(
            "SELECT run_id, status FROM run_steps WHERE id = ?1",
            params![step_id.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        if status != "queued" {
            return Err(rusqlite::Error::InvalidQuery);
        }
        let incomplete: i64 = transaction.query_row(
            "SELECT COUNT(*)
             FROM run_step_dependencies dependency
             JOIN run_steps parent ON parent.id = dependency.depends_on_step_id
             WHERE dependency.step_id = ?1 AND parent.status <> 'completed'",
            params![step_id.to_string()],
            |row| row.get(0),
        )?;
        if incomplete > 0 {
            return Err(rusqlite::Error::ExecuteReturnedResults);
        }
        let now = Utc::now().timestamp();
        transaction.execute(
            "UPDATE run_steps SET status = 'running', started_at = ?2, error = NULL WHERE id = ?1",
            params![step_id.to_string(), now],
        )?;
        transaction.execute(
            "UPDATE runs SET status = 'running' WHERE id = ?1 AND status = 'queued'",
            params![run_id],
        )?;
        transaction.commit()
    })?;
    Ok(())
}

fn finish_step(
    database: &Database,
    step_id: Uuid,
    target: StepStatus,
    output: Option<&Value>,
    error: Option<&str>,
) -> Result<(), RunError> {
    database.with_connection(|connection| {
        let transaction = connection.transaction()?;
        let (run_id, current): (String, String) = transaction.query_row(
            "SELECT run_id, status FROM run_steps WHERE id = ?1",
            params![step_id.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        if current != "running" {
            return Err(rusqlite::Error::InvalidQuery);
        }
        let now = Utc::now().timestamp();
        transaction.execute(
            "UPDATE run_steps
             SET status = ?2, output = ?3, completed_at = ?4, error = ?5,
                 progress_current = CASE
                   WHEN progress_total IS NOT NULL THEN progress_total
                   ELSE progress_current
                 END
             WHERE id = ?1",
            params![
                step_id.to_string(),
                step_status_name(target),
                output
                    .map(serde_json::to_string)
                    .transpose()
                    .map_err(json_to_sql_error)?,
                now,
                error
            ],
        )?;
        if target == StepStatus::Failed {
            transaction.execute(
                "UPDATE runs SET status = 'failed', completed_at = ?2, partial = 1 WHERE id = ?1",
                params![run_id, now],
            )?;
        } else {
            let remaining: i64 = transaction.query_row(
                "SELECT COUNT(*) FROM run_steps WHERE run_id = ?1 AND status <> 'completed'",
                params![run_id],
                |row| row.get(0),
            )?;
            if remaining == 0 {
                transaction.execute(
                    "UPDATE runs SET status = 'completed', completed_at = ?2 WHERE id = ?1",
                    params![run_id, now],
                )?;
            }
        }
        transaction.commit()
    })?;
    Ok(())
}

pub fn get_step(database: &Database, step_id: Uuid) -> Result<Option<PersistedRunStep>, RunError> {
    database
        .with_connection(|connection| {
            let stored = connection
                .query_row(
                    "SELECT id, run_id, ordinal, kind, status, input, output,
                            started_at, completed_at, progress_current, progress_total,
                            retry_count, error
                     FROM run_steps WHERE id = ?1",
                    params![step_id.to_string()],
                    stored_step_from_row,
                )
                .optional()?;
            let dependencies = if stored.is_some() {
                load_dependencies(connection, step_id)?
            } else {
                Vec::new()
            };
            Ok(stored.map(|stored| (stored, dependencies)))
        })?
        .map(|(stored, dependencies)| parse_step(stored, dependencies))
        .transpose()
}

fn step(database: &Database, step_id: Uuid) -> Result<Option<PersistedRunStep>, RunError> {
    get_step(database, step_id)
}

fn load_steps(
    connection: &rusqlite::Connection,
    run_id: Uuid,
) -> Result<Vec<(StoredStep, Vec<String>)>, rusqlite::Error> {
    let mut statement = connection.prepare(
        "SELECT id, run_id, ordinal, kind, status, input, output,
                started_at, completed_at, progress_current, progress_total,
                retry_count, error
         FROM run_steps WHERE run_id = ?1 ORDER BY ordinal, id COLLATE BINARY",
    )?;
    let stored = statement
        .query_map(params![run_id.to_string()], stored_step_from_row)?
        .collect::<Result<Vec<_>, _>>()?;
    stored
        .into_iter()
        .map(|step| {
            let id = Uuid::parse_str(&step.id).map_err(uuid_to_sql_error)?;
            Ok((step, load_dependencies(connection, id)?))
        })
        .collect()
}

fn load_dependencies(
    connection: &rusqlite::Connection,
    step_id: Uuid,
) -> Result<Vec<String>, rusqlite::Error> {
    let mut statement = connection.prepare(
        "SELECT depends_on_step_id FROM run_step_dependencies
         WHERE step_id = ?1 ORDER BY depends_on_step_id COLLATE BINARY",
    )?;
    statement
        .query_map(params![step_id.to_string()], |row| row.get(0))?
        .collect()
}

#[derive(Debug)]
struct StoredRun {
    id: String,
    thread_id: Option<String>,
    status: String,
    scope: String,
    fingerprint: String,
    coverage: String,
    created_at: i64,
    completed_at: Option<i64>,
    partial: bool,
}

#[derive(Debug)]
struct StoredStep {
    id: String,
    run_id: String,
    ordinal: i64,
    kind: String,
    status: String,
    input: String,
    output: Option<String>,
    started_at: Option<i64>,
    completed_at: Option<i64>,
    progress_current: i64,
    progress_total: Option<i64>,
    retry_count: i64,
    error: Option<String>,
}

fn stored_step_from_row(row: &rusqlite::Row<'_>) -> Result<StoredStep, rusqlite::Error> {
    Ok(StoredStep {
        id: row.get(0)?,
        run_id: row.get(1)?,
        ordinal: row.get(2)?,
        kind: row.get(3)?,
        status: row.get(4)?,
        input: row.get(5)?,
        output: row.get(6)?,
        started_at: row.get(7)?,
        completed_at: row.get(8)?,
        progress_current: row.get(9)?,
        progress_total: row.get(10)?,
        retry_count: row.get(11)?,
        error: row.get(12)?,
    })
}

fn parse_run(
    stored: StoredRun,
    steps: Vec<(StoredStep, Vec<String>)>,
) -> Result<PersistedRun, RunError> {
    Ok(PersistedRun {
        id: parse_uuid(&stored.id)?,
        thread_id: stored.thread_id.as_deref().map(parse_uuid).transpose()?,
        status: parse_run_status(&stored.status)?,
        scope: stored.scope,
        fingerprint: parse_json(&stored.fingerprint)?,
        coverage: parse_json(&stored.coverage)?,
        partial: stored.partial,
        created_at: parse_timestamp(stored.created_at)?,
        completed_at: stored.completed_at.map(parse_timestamp).transpose()?,
        steps: steps
            .into_iter()
            .map(|(step, dependencies)| parse_step(step, dependencies))
            .collect::<Result<_, _>>()?,
    })
}

fn parse_step(stored: StoredStep, dependencies: Vec<String>) -> Result<PersistedRunStep, RunError> {
    Ok(PersistedRunStep {
        id: parse_uuid(&stored.id)?,
        run_id: parse_uuid(&stored.run_id)?,
        ordinal: stored.ordinal.try_into().map_err(stored_number_error)?,
        kind: parse_kind(&stored.kind)?,
        status: parse_step_status(&stored.status)?,
        input: parse_json(&stored.input)?,
        output: stored.output.as_deref().map(parse_json).transpose()?,
        dependencies: dependencies
            .iter()
            .map(|value| parse_uuid(value))
            .collect::<Result<_, _>>()?,
        progress_current: stored
            .progress_current
            .try_into()
            .map_err(stored_number_error)?,
        progress_total: stored
            .progress_total
            .map(|value| value.try_into().map_err(stored_number_error))
            .transpose()?,
        retry_count: stored.retry_count.try_into().map_err(stored_number_error)?,
        error: stored.error,
        follow_ups: Vec::new(),
        started_at: stored.started_at.map(parse_timestamp).transpose()?,
        completed_at: stored.completed_at.map(parse_timestamp).transpose()?,
    })
}

fn validate_definition(steps: &[StepDefinition]) -> Result<(), RunError> {
    if steps.is_empty() {
        return Err(RunError::InvalidDefinition(
            "at least one step is required".into(),
        ));
    }
    let keys: BTreeSet<&str> = steps.iter().map(|step| step.key.as_str()).collect();
    if keys.len() != steps.len() {
        return Err(RunError::InvalidDefinition(
            "step keys must be unique".into(),
        ));
    }
    let ordinal: BTreeMap<&str, usize> = steps
        .iter()
        .enumerate()
        .map(|(index, step)| (step.key.as_str(), index))
        .collect();
    for (index, step) in steps.iter().enumerate() {
        if step.key.is_empty() || step.key.len() > 80 {
            return Err(RunError::InvalidDefinition(
                "step keys must be 1-80 characters".into(),
            ));
        }
        for dependency in &step.depends_on {
            let Some(dependency_index) = ordinal.get(dependency.as_str()) else {
                return Err(RunError::InvalidDefinition(format!(
                    "step {} names an unknown dependency {dependency}",
                    step.key
                )));
            };
            if *dependency_index >= index {
                return Err(RunError::InvalidDefinition(format!(
                    "step {} depends on itself or a later step",
                    step.key
                )));
            }
        }
    }
    Ok(())
}

fn kind_name(kind: RunStepKind) -> &'static str {
    match kind {
        RunStepKind::Scope => "scope",
        RunStepKind::Preflight => "preflight",
        RunStepKind::Sync => "sync",
        RunStepKind::Reconcile => "reconcile",
        RunStepKind::Check => "check",
        RunStepKind::Detect => "detect",
        RunStepKind::Rank => "rank",
        RunStepKind::Narrate => "narrate",
        RunStepKind::SelfCheck => "self_check",
        RunStepKind::Review => "review",
        RunStepKind::Export => "export",
    }
}

fn parse_kind(value: &str) -> Result<RunStepKind, RunError> {
    match value {
        "scope" => Ok(RunStepKind::Scope),
        "preflight" => Ok(RunStepKind::Preflight),
        "sync" => Ok(RunStepKind::Sync),
        "reconcile" => Ok(RunStepKind::Reconcile),
        "check" => Ok(RunStepKind::Check),
        "detect" => Ok(RunStepKind::Detect),
        "rank" => Ok(RunStepKind::Rank),
        "narrate" => Ok(RunStepKind::Narrate),
        "self_check" => Ok(RunStepKind::SelfCheck),
        "review" => Ok(RunStepKind::Review),
        "export" => Ok(RunStepKind::Export),
        other => Err(RunError::StoredData(format!(
            "unknown run step kind {other}"
        ))),
    }
}

fn step_status_name(status: StepStatus) -> &'static str {
    match status {
        StepStatus::Queued => "queued",
        StepStatus::Running => "running",
        StepStatus::Completed => "completed",
        StepStatus::Failed => "failed",
        StepStatus::Cancelled => "cancelled",
    }
}

fn parse_step_status(value: &str) -> Result<StepStatus, RunError> {
    match value {
        "queued" => Ok(StepStatus::Queued),
        "running" => Ok(StepStatus::Running),
        "completed" => Ok(StepStatus::Completed),
        "failed" => Ok(StepStatus::Failed),
        "cancelled" => Ok(StepStatus::Cancelled),
        other => Err(RunError::StoredData(format!("unknown step status {other}"))),
    }
}

fn parse_run_status(value: &str) -> Result<RunStatus, RunError> {
    match value {
        "queued" => Ok(RunStatus::Queued),
        "running" => Ok(RunStatus::Running),
        "completed" => Ok(RunStatus::Completed),
        "failed" => Ok(RunStatus::Failed),
        "cancelled" => Ok(RunStatus::Cancelled),
        other => Err(RunError::StoredData(format!("unknown run status {other}"))),
    }
}

fn parse_uuid(value: &str) -> Result<Uuid, RunError> {
    Uuid::parse_str(value).map_err(|error| RunError::StoredData(error.to_string()))
}

fn parse_json<T: serde::de::DeserializeOwned>(value: &str) -> Result<T, RunError> {
    serde_json::from_str(value).map_err(|error| RunError::StoredData(error.to_string()))
}

fn parse_timestamp(value: i64) -> Result<chrono::DateTime<Utc>, RunError> {
    Utc.timestamp_opt(value, 0)
        .single()
        .ok_or_else(|| RunError::StoredData(format!("invalid timestamp {value}")))
}

fn stored_number_error(error: std::num::TryFromIntError) -> RunError {
    RunError::StoredData(error.to_string())
}

fn json_to_sql_error(error: serde_json::Error) -> rusqlite::Error {
    rusqlite::Error::ToSqlConversionFailure(Box::new(error))
}

fn uuid_to_sql_error(error: uuid::Error) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(36, rusqlite::types::Type::Text, Box::new(error))
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;

    fn fingerprint() -> RunFingerprint {
        RunFingerprint {
            index_snapshot: "sha256:index".into(),
            model: None,
            served_provider: None,
            provider_tier: None,
            prompts_version: 1,
            adapters: BTreeMap::from([("fs-related-parties".into(), "1".into())]),
            backend_as_of: Utc::now(),
        }
    }

    fn create_run(database: &Database) -> PersistedRun {
        create(
            database,
            None,
            "Northern Portfolio",
            &fingerprint(),
            surveillance_definition("Northern Portfolio"),
        )
        .unwrap()
    }

    #[test]
    fn dag_persists_full_inputs_and_dependencies() {
        let database = Database::open_in_memory().unwrap();
        let run = create_run(&database);
        assert_eq!(run.steps.len(), 11);
        assert_eq!(run.steps[0].input["scope"], "Northern Portfolio");
        assert_eq!(run.steps[1].dependencies, vec![run.steps[0].id]);
        assert_eq!(
            next_runnable(&database, run.id).unwrap().unwrap().kind,
            RunStepKind::Scope
        );
    }

    #[test]
    fn only_steps_with_completed_dependencies_are_runnable() {
        let database = Database::open_in_memory().unwrap();
        let run = create_run(&database);
        let scope = next_runnable(&database, run.id).unwrap().unwrap();
        start_step(&database, scope.id).unwrap();
        assert!(next_runnable(&database, run.id).unwrap().is_none());
        complete_step(
            &database,
            scope.id,
            &serde_json::json!({ "scopeId": "portfolio-1" }),
        )
        .unwrap();
        assert_eq!(
            next_runnable(&database, run.id).unwrap().unwrap().kind,
            RunStepKind::Preflight
        );
    }

    #[test]
    fn completed_step_outputs_survive_database_reopen() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("run.sqlite");
        let run_id;
        let step_id;
        {
            let database = Database::open(&path).unwrap();
            let run = create_run(&database);
            run_id = run.id;
            step_id = run.steps[0].id;
            start_step(&database, step_id).unwrap();
            complete_step(
                &database,
                step_id,
                &serde_json::json!({ "entities": 41, "exact": "1,284" }),
            )
            .unwrap();
        }
        let reopened = Database::open(&path).unwrap();
        let run = get(&reopened, run_id).unwrap().unwrap();
        assert_eq!(run.steps[0].output.as_ref().unwrap()["exact"], "1,284");
        assert_eq!(run.steps[0].status, StepStatus::Completed);
    }

    #[test]
    fn fingerprint_records_actually_served_inference_identity() {
        let database = Database::open_in_memory().unwrap();
        let created = create_run(&database);
        let updated = record_served_inference(
            &database,
            created.id,
            "cloud",
            "served-provider-b",
            "served-model-v2",
        )
        .unwrap();
        assert_eq!(
            updated.served_provider.as_deref(),
            Some("served-provider-b")
        );
        assert_eq!(updated.model.as_deref(), Some("served-model-v2"));
        assert_eq!(updated.provider_tier.as_deref(), Some("cloud"));
        assert_eq!(
            get(&database, created.id).unwrap().unwrap().fingerprint,
            updated
        );
    }

    #[test]
    fn interrupted_running_steps_resume_as_queued() {
        let database = Database::open_in_memory().unwrap();
        let run = create_run(&database);
        start_step(&database, run.steps[0].id).unwrap();
        assert_eq!(resume_interrupted(&database).unwrap(), 1);
        let resumed = get(&database, run.id).unwrap().unwrap();
        assert_eq!(resumed.status, RunStatus::Queued);
        assert_eq!(resumed.steps[0].status, StepStatus::Queued);
        assert_eq!(
            resumed.steps[0].error.as_deref(),
            Some("interrupted before completion")
        );
    }

    #[test]
    fn cancellation_keeps_completed_outputs_and_marks_run_partial() {
        let database = Database::open_in_memory().unwrap();
        let run = create_run(&database);
        let first = run.steps[0].id;
        start_step(&database, first).unwrap();
        complete_step(&database, first, &serde_json::json!({ "kept": true })).unwrap();
        let cancelled = cancel(&database, run.id).unwrap();
        assert!(cancelled.partial);
        assert_eq!(cancelled.status, RunStatus::Cancelled);
        assert_eq!(cancelled.steps[0].status, StepStatus::Completed);
        assert_eq!(cancelled.steps[0].output.as_ref().unwrap()["kept"], true);
        assert!(
            cancelled.steps[1..]
                .iter()
                .all(|step| step.status == StepStatus::Cancelled)
        );
    }

    #[test]
    fn failed_steps_are_explicitly_retryable() {
        let database = Database::open_in_memory().unwrap();
        let run = create_run(&database);
        let step_id = run.steps[0].id;
        start_step(&database, step_id).unwrap();
        fail_step(&database, step_id, "backend unavailable").unwrap();
        let retried = retry_step(&database, step_id).unwrap();
        assert_eq!(retried.status, StepStatus::Queued);
        assert_eq!(retried.retry_count, 1);
        assert!(retried.error.is_none());
    }

    #[test]
    fn legacy_reviewed_runs_replay_without_inventing_checks() {
        let database = Database::open_in_memory().unwrap();
        let mut steps = surveillance_definition("legacy");
        steps.retain(|s| {
            !matches!(
                s.kind,
                RunStepKind::Sync | RunStepKind::Reconcile | RunStepKind::Check
            )
        });
        for i in 0..steps.len() {
            steps[i].depends_on = if i == 0 {
                vec![]
            } else {
                vec![steps[i - 1].key.clone()]
            };
        }
        let record = create(&database, None, "legacy", &fingerprint(), steps).unwrap();
        for step in record.steps.iter().take(7) {
            start_step(&database, step.id).unwrap();
            complete_step(&database, step.id, &serde_json::json!({"legacy": true})).unwrap();
        }
        let replay = replay_pinned(&database, record.id).unwrap();
        assert_eq!(replay.steps.len(), 8);
        assert_eq!(replay.steps.last().unwrap().status, StepStatus::Queued);
        assert!(!replay.steps.iter().any(|s| s.kind == RunStepKind::Check));
    }

    #[test]
    fn invalid_or_cyclic_order_is_rejected_before_persistence() {
        let database = Database::open_in_memory().unwrap();
        let steps = vec![StepDefinition {
            key: "scope".into(),
            kind: RunStepKind::Scope,
            input: Value::Null,
            depends_on: vec!["scope".into()],
        }];
        assert!(matches!(
            create(&database, None, "scope", &fingerprint(), steps),
            Err(RunError::InvalidDefinition(_))
        ));
    }
}
