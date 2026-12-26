use std::path::Path;

use chrono::{DateTime, TimeZone, Utc};
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    contracts::{
        Artifact, ArtifactKind, DocumentDepth, DocumentOptions, DocumentScope, DocumentTemplateId,
    },
    index::database::{Database, DatabaseError},
};

use super::plan::DocumentPlan;

#[derive(Debug, thiserror::Error)]
pub enum JobError {
    #[error(transparent)]
    Database(#[from] DatabaseError),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error("document job was not found")]
    NotFound,
    #[error("document job has an invalid timestamp")]
    InvalidTimestamp,
    #[error("invalid document job transition from {from:?} to {to:?}")]
    InvalidTransition {
        from: DocumentJobState,
        to: DocumentJobState,
    },
    #[error("invalid document job value: {0}")]
    InvalidValue(String),
    #[error("document QA failed: {0}")]
    Qa(String),
    #[error("document rendering failed: {0}")]
    Render(String),
    #[error(transparent)]
    Store(#[from] crate::skills::store::StoreError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DocumentJobState {
    Planned,
    Running,
    Delivered,
    Enriching,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DocumentStepKind {
    Plan,
    Produce,
    Interpret,
    Realise,
    Synthesise,
    Assemble,
    Qa,
    Render,
    Enrich,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DocumentStepState {
    Pending,
    Running,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentRequest {
    pub template: DocumentTemplateId,
    pub scope: DocumentScope,
    pub depth: DocumentDepth,
    pub formats: Vec<crate::contracts::ArtifactKind>,
    pub options: DocumentOptions,
    #[serde(default)]
    pub improve_wording: bool,
    #[serde(default)]
    pub target_node_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentJob {
    pub id: Uuid,
    pub thread_id: Uuid,
    pub template: DocumentTemplateId,
    pub depth: DocumentDepth,
    pub scope: DocumentScope,
    pub options: DocumentOptions,
    pub formats: Vec<ArtifactKind>,
    pub improve_wording: bool,
    pub target_node_id: Option<String>,
    pub plan: Option<DocumentPlan>,
    pub state: DocumentJobState,
    pub phase: Option<String>,
    pub artifact_v1: Option<Uuid>,
    pub artifact_v2: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentJobStep {
    pub job_id: Uuid,
    pub node_id: String,
    pub kind: DocumentStepKind,
    pub fingerprint: String,
    pub state: DocumentStepState,
    pub attempts: u32,
    pub output: Option<serde_json::Value>,
    pub error: Option<String>,
    pub started_at: Option<DateTime<Utc>>,
    pub finished_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentProgress {
    pub job_id: Uuid,
    pub phase: String,
    pub done: u32,
    pub total: u32,
    pub node_id: Option<String>,
    pub eta_seconds: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentJobResult {
    pub job: DocumentJob,
    pub artifacts: Vec<Artifact>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum StepStart {
    Reused(Option<serde_json::Value>),
    Run(DocumentJobStep),
}

pub fn create(
    database: &Database,
    thread_id: Uuid,
    request: &DocumentRequest,
    plan: Option<&DocumentPlan>,
) -> Result<DocumentJob, JobError> {
    let job = DocumentJob {
        id: Uuid::new_v4(),
        thread_id,
        template: request.template,
        depth: request.depth,
        scope: request.scope.clone(),
        options: request.options.clone(),
        formats: request.formats.clone(),
        improve_wording: request.improve_wording,
        target_node_id: request.target_node_id.clone(),
        plan: plan.cloned(),
        state: DocumentJobState::Planned,
        phase: Some("plan".into()),
        artifact_v1: None,
        artifact_v2: None,
        created_at: Utc::now(),
        finished_at: None,
    };
    let template = json_enum(job.template)?;
    let depth = json_enum(job.depth)?;
    let scope = serde_json::to_string(&job.scope)?;
    let options = serde_json::to_string(&job.options)?;
    let encoded_plan = job.plan.as_ref().map(serde_json::to_string).transpose()?;
    let formats = serde_json::to_string(&job.formats)?;
    database.with_connection(|connection| {
        connection.execute(
            "INSERT INTO document_jobs (
               id, thread_id, template, depth, scope, options, plan, state, phase, created_at, formats,
               improve_wording, target_node_id
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            rusqlite::params![
                job.id.to_string(),
                job.thread_id.to_string(),
                template,
                depth,
                scope,
                options,
                encoded_plan,
                state_name(job.state),
                job.phase,
                job.created_at.timestamp(),
                formats,
                i64::from(job.improve_wording),
                job.target_node_id,
            ],
        )?;
        Ok(())
    })?;
    Ok(job)
}

pub fn get(database: &Database, job_id: Uuid) -> Result<DocumentJob, JobError> {
    let record = database.with_connection(|connection| {
        connection
            .query_row(
                "SELECT thread_id, template, depth, scope, options, plan, state, phase,
                        artifact_v1, artifact_v2, created_at, finished_at, formats,
                        improve_wording, target_node_id
                 FROM document_jobs WHERE id = ?1",
                [job_id.to_string()],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, Option<String>>(5)?,
                        row.get::<_, String>(6)?,
                        row.get::<_, Option<String>>(7)?,
                        row.get::<_, Option<String>>(8)?,
                        row.get::<_, Option<String>>(9)?,
                        row.get::<_, i64>(10)?,
                        row.get::<_, Option<i64>>(11)?,
                        row.get::<_, String>(12)?,
                        row.get::<_, i64>(13)?,
                        row.get::<_, Option<String>>(14)?,
                    ))
                },
            )
            .optional()
    })?;
    let record = record.ok_or(JobError::NotFound)?;
    Ok(DocumentJob {
        id: job_id,
        thread_id: parse_uuid(&record.0)?,
        template: parse_enum(&record.1)?,
        depth: parse_enum(&record.2)?,
        scope: serde_json::from_str(&record.3)?,
        options: serde_json::from_str(&record.4)?,
        formats: serde_json::from_str(&record.12)?,
        improve_wording: record.13 != 0,
        target_node_id: record.14,
        plan: record.5.as_deref().map(serde_json::from_str).transpose()?,
        state: parse_state(&record.6)?,
        phase: record.7,
        artifact_v1: record.8.as_deref().map(parse_uuid).transpose()?,
        artifact_v2: record.9.as_deref().map(parse_uuid).transpose()?,
        created_at: timestamp(record.10)?,
        finished_at: record.11.map(timestamp).transpose()?,
    })
}

pub fn resumable(database: &Database) -> Result<Vec<DocumentJob>, JobError> {
    let ids = database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT id FROM document_jobs WHERE state IN ('running','enriching')
             ORDER BY created_at, id COLLATE BINARY",
        )?;
        statement
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()
    })?;
    ids.into_iter()
        .map(|id| get(database, parse_uuid(&id)?))
        .collect()
}

pub fn active_for_artifact(
    database: &Database,
    artifact_id: Uuid,
) -> Result<Option<DocumentJob>, JobError> {
    for job in resumable(database)?.into_iter().rev() {
        if matches!(
            job.scope,
            DocumentScope::Artifact {
                artifact_id: scoped
            } if scoped == artifact_id
        ) {
            return Ok(Some(job));
        }
    }
    Ok(None)
}

pub fn transition(
    database: &Database,
    job_id: Uuid,
    next: DocumentJobState,
    phase: Option<&str>,
    artifact: Option<Uuid>,
) -> Result<DocumentJob, JobError> {
    let current = get(database, job_id)?;
    if !valid_transition(current.state, next) {
        return Err(JobError::InvalidTransition {
            from: current.state,
            to: next,
        });
    }
    let finished_at = matches!(
        next,
        DocumentJobState::Completed | DocumentJobState::Failed | DocumentJobState::Cancelled
    )
    .then(|| Utc::now().timestamp());
    database.with_connection(|connection| {
        connection.execute(
            "UPDATE document_jobs SET state=?2, phase=?3,
               artifact_v1=CASE WHEN ?2='delivered' THEN COALESCE(?4,artifact_v1) ELSE artifact_v1 END,
               artifact_v2=CASE WHEN ?2 IN ('completed','cancelled') THEN COALESCE(?4,artifact_v2) ELSE artifact_v2 END,
               finished_at=?5 WHERE id=?1",
            rusqlite::params![
                job_id.to_string(), state_name(next), phase, artifact.map(|id| id.to_string()), finished_at,
            ],
        )?;
        Ok(())
    })?;
    get(database, job_id)
}

pub fn start_step(
    database: &Database,
    job_id: Uuid,
    node_id: &str,
    kind: DocumentStepKind,
    fingerprint: &str,
) -> Result<StepStart, JobError> {
    let kind_name = step_kind_name(kind);
    let existing = database.with_connection(|connection| {
        connection
            .query_row(
                "SELECT fingerprint, state, output, attempts FROM document_job_steps
                 WHERE job_id=?1 AND node_id=?2 AND kind=?3",
                rusqlite::params![job_id.to_string(), node_id, kind_name],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, Option<String>>(2)?,
                        row.get::<_, i64>(3)?,
                    ))
                },
            )
            .optional()
    })?;
    if let Some((stored_fingerprint, state, output, _)) = &existing
        && stored_fingerprint == fingerprint
        && state == "completed"
    {
        return Ok(StepStart::Reused(
            output.as_deref().map(serde_json::from_str).transpose()?,
        ));
    }
    let attempts = existing.map_or(1, |record| record.3.saturating_add(1).max(1));
    let started_at = Utc::now();
    database.with_connection(|connection| {
        connection.execute(
            "INSERT INTO document_job_steps (
               job_id,node_id,kind,fingerprint,state,attempts,output,error,started_at,finished_at
             ) VALUES (?1,?2,?3,?4,'running',?5,NULL,NULL,?6,NULL)
             ON CONFLICT(job_id,node_id,kind) DO UPDATE SET
               fingerprint=excluded.fingerprint,state='running',attempts=excluded.attempts,
               output=NULL,error=NULL,started_at=excluded.started_at,finished_at=NULL",
            rusqlite::params![
                job_id.to_string(),
                node_id,
                kind_name,
                fingerprint,
                attempts,
                started_at.timestamp()
            ],
        )?;
        Ok(())
    })?;
    Ok(StepStart::Run(DocumentJobStep {
        job_id,
        node_id: node_id.into(),
        kind,
        fingerprint: fingerprint.into(),
        state: DocumentStepState::Running,
        attempts: attempts as u32,
        output: None,
        error: None,
        started_at: Some(started_at),
        finished_at: None,
    }))
}

pub fn finish_step(
    database: &Database,
    job_id: Uuid,
    node_id: &str,
    kind: DocumentStepKind,
    output: &serde_json::Value,
) -> Result<(), JobError> {
    let encoded_output = serde_json::to_string(output)?;
    let changed = database.with_connection(|connection| {
        connection.execute(
            "UPDATE document_job_steps SET state='completed',output=?4,error=NULL,finished_at=?5
             WHERE job_id=?1 AND node_id=?2 AND kind=?3 AND state='running'",
            rusqlite::params![
                job_id.to_string(),
                node_id,
                step_kind_name(kind),
                encoded_output,
                Utc::now().timestamp()
            ],
        )
    })?;
    if changed == 0 {
        return Err(JobError::NotFound);
    }
    Ok(())
}

pub fn fail_step(
    database: &Database,
    job_id: Uuid,
    node_id: &str,
    kind: DocumentStepKind,
    error: &str,
) -> Result<(), JobError> {
    database.with_connection(|connection| {
        connection.execute(
            "UPDATE document_job_steps SET state='failed',error=?4,finished_at=?5
             WHERE job_id=?1 AND node_id=?2 AND kind=?3",
            rusqlite::params![
                job_id.to_string(),
                node_id,
                step_kind_name(kind),
                error,
                Utc::now().timestamp()
            ],
        )?;
        Ok(())
    })?;
    Ok(())
}

pub fn execute_deterministic(
    database: &Database,
    app_data_dir: &Path,
    source: &Artifact,
    request: &DocumentRequest,
) -> Result<DocumentJobResult, JobError> {
    execute_deterministic_with_progress(database, app_data_dir, source, request, |_| {})
}

pub fn begin_enrichment(
    database: &Database,
    source: &Artifact,
    composed: &super::ComposedDocument,
    target_node_id: Option<String>,
) -> Result<DocumentJob, JobError> {
    if active_for_artifact(database, source.id)?.is_some() {
        return Err(JobError::InvalidValue(
            "wording enrichment is already in progress for this artifact".into(),
        ));
    }
    if let Some(existing_id) = composed.job_id
        && get(database, existing_id).is_ok_and(|job| {
            matches!(
                job.state,
                DocumentJobState::Running | DocumentJobState::Enriching
            )
        })
    {
        return Err(JobError::InvalidValue(
            "wording enrichment is already in progress for this document".into(),
        ));
    }
    if let Some(target) = target_node_id.as_deref()
        && !composed.slots.iter().any(|slot| {
            slot.section == target && slot.draft.is_some() && !slot.insight_ids.is_empty()
        })
    {
        return Err(JobError::InvalidValue(format!(
            "section {target} has no evidence-backed narrative slots to improve"
        )));
    }
    let probe = super::plan::CoverageProbe::from_dataset(&source.dataset);
    let plan = super::plan::compile(composed.template, composed.options.depth, probe);
    let request = DocumentRequest {
        template: composed.template,
        scope: DocumentScope::Artifact {
            artifact_id: source.id,
        },
        depth: composed.options.depth,
        formats: vec![source.kind],
        options: composed.options.clone(),
        improve_wording: true,
        target_node_id,
    };
    let job = create(database, source.thread_id, &request, Some(&plan))?;
    transition(
        database,
        job.id,
        DocumentJobState::Running,
        Some("delivering"),
        None,
    )?;
    transition(
        database,
        job.id,
        DocumentJobState::Delivered,
        Some("delivered"),
        Some(source.id),
    )?;
    transition(
        database,
        job.id,
        DocumentJobState::Enriching,
        Some("enrich"),
        None,
    )
}

pub fn execute_deterministic_with_progress(
    database: &Database,
    app_data_dir: &Path,
    source: &Artifact,
    request: &DocumentRequest,
    mut progress: impl FnMut(DocumentProgress),
) -> Result<DocumentJobResult, JobError> {
    if request.formats.is_empty()
        || request
            .formats
            .iter()
            .any(|kind| matches!(kind, ArtifactKind::Png | ArtifactKind::Svg))
    {
        return Err(JobError::InvalidValue(
            "a document job needs at least one document format".into(),
        ));
    }
    let probe = super::plan::CoverageProbe::from_dataset(&source.dataset);
    let plan = super::plan::compile(request.template, request.depth, probe);
    let mut job = create(database, source.thread_id, request, Some(&plan))?;
    job = transition(
        database,
        job.id,
        DocumentJobState::Running,
        Some("plan"),
        None,
    )?;
    progress(DocumentProgress {
        job_id: job.id,
        phase: "plan".into(),
        done: 0,
        total: 8,
        node_id: Some("document".into()),
        eta_seconds: None,
    });
    let artifacts = match execute_deterministic_inner(
        database,
        app_data_dir,
        source,
        request,
        &plan,
        &job,
        &mut progress,
    ) {
        Ok(artifacts) => artifacts,
        Err(error) => {
            let _ = transition(
                database,
                job.id,
                DocumentJobState::Failed,
                Some("failed"),
                None,
            );
            return Err(error);
        }
    };
    let completed = get(database, job.id)?;
    Ok(DocumentJobResult {
        job: completed,
        artifacts,
    })
}

pub fn resume_running(
    database: &Database,
    app_data_dir: &Path,
    job_id: Uuid,
) -> Result<DocumentJobResult, JobError> {
    let job = get(database, job_id)?;
    if job.state != DocumentJobState::Running {
        return Err(JobError::InvalidValue(
            "only a deterministic running job can resume here".into(),
        ));
    }
    let source_id = match job.scope {
        DocumentScope::Artifact { artifact_id } => artifact_id,
        _ => {
            return Err(JobError::InvalidValue(
                "the resumable job does not have an artifact scope".into(),
            ));
        }
    };
    let source = crate::skills::store::get(database, source_id)?;
    let plan = job.plan.clone().unwrap_or_else(|| {
        super::plan::compile(
            job.template,
            job.depth,
            super::plan::CoverageProbe::from_dataset(&source.dataset),
        )
    });
    let request = DocumentRequest {
        template: job.template,
        scope: DocumentScope::Artifact {
            artifact_id: source_id,
        },
        depth: job.depth,
        formats: job.formats.clone(),
        options: job.options.clone(),
        improve_wording: job.improve_wording,
        target_node_id: job.target_node_id.clone(),
    };
    let mut progress = |_| {};
    let artifacts = match execute_deterministic_inner(
        database,
        app_data_dir,
        &source,
        &request,
        &plan,
        &job,
        &mut progress,
    ) {
        Ok(artifacts) => artifacts,
        Err(error) => {
            let _ = transition(
                database,
                job.id,
                DocumentJobState::Failed,
                Some("failed"),
                None,
            );
            return Err(error);
        }
    };
    Ok(DocumentJobResult {
        job: get(database, job.id)?,
        artifacts,
    })
}

fn execute_deterministic_inner(
    database: &Database,
    app_data_dir: &Path,
    source: &Artifact,
    request: &DocumentRequest,
    plan: &DocumentPlan,
    job: &DocumentJob,
    progress: &mut dyn FnMut(DocumentProgress),
) -> Result<Vec<Artifact>, JobError> {
    checkpoint(
        database,
        job.id,
        "document",
        DocumentStepKind::Plan,
        &plan.fingerprint,
        serde_json::to_value(plan)?,
    )?;
    progress(DocumentProgress {
        job_id: job.id,
        phase: "plan".into(),
        done: 1,
        total: 8,
        node_id: Some("document".into()),
        eta_seconds: None,
    });
    let mut options = request.options.clone();
    options.depth = request.depth;
    let mut composed = super::compose::compose(
        request.template,
        options,
        super::CompositionInput {
            title: &source.title,
            title_ar: None,
            dataset: &source.dataset,
            claims: &[],
            unsupported: &[],
            model: None,
            composition_notes: vec![format!("Deterministic document job {}", job.id)],
        },
    );
    composed.job_id = Some(job.id);
    for (index, (phase, kind)) in [
        ("produce", DocumentStepKind::Produce),
        ("interpret", DocumentStepKind::Interpret),
        ("realise", DocumentStepKind::Realise),
        ("synthesise", DocumentStepKind::Synthesise),
        ("assemble", DocumentStepKind::Assemble),
    ]
    .into_iter()
    .enumerate()
    {
        transition_phase(database, job.id, phase)?;
        checkpoint(
            database,
            job.id,
            "document",
            kind,
            &composed.fingerprint,
            serde_json::json!({"sections": composed.sections.len(), "slots": composed.slots.len()}),
        )?;
        progress(DocumentProgress {
            job_id: job.id,
            phase: phase.into(),
            done: index as u32 + 2,
            total: 8,
            node_id: Some("document".into()),
            eta_seconds: None,
        });
    }
    transition_phase(database, job.id, "qa")?;
    let qa = super::qa::validate_document(&composed, Some(plan));
    checkpoint(
        database,
        job.id,
        "document",
        DocumentStepKind::Qa,
        &composed.fingerprint,
        serde_json::to_value(&qa)?,
    )?;
    if !qa.passed {
        return Err(JobError::Qa(qa.errors.join("; ")));
    }
    progress(DocumentProgress {
        job_id: job.id,
        phase: "qa".into(),
        done: 7,
        total: 8,
        node_id: Some("document".into()),
        eta_seconds: None,
    });
    transition_phase(database, job.id, "render")?;
    let preview_pdf =
        crate::skills::render::render(ArtifactKind::Pdf, &composed).map_err(JobError::Render)?;
    let thumbnail = crate::skills::render::png::render_pdf_thumbnail(&preview_pdf, 320)
        .map_err(JobError::Render)?;
    let mut parent = crate::skills::store::composition(app_data_dir, source)?.map(|_| source.id);
    let mut first = None;
    let mut artifacts = Vec::new();
    for kind in &request.formats {
        let bytes = if *kind == ArtifactKind::Pdf {
            preview_pdf.clone()
        } else {
            crate::skills::render::render(*kind, &composed).map_err(JobError::Render)?
        };
        let fingerprint = format!("{}:{kind:?}", composed.fingerprint);
        match start_step(
            database,
            job.id,
            &format!("render.{kind:?}"),
            DocumentStepKind::Render,
            &fingerprint,
        )? {
            StepStart::Reused(Some(output)) => {
                if let Some(id) = output.get("artifactId").and_then(serde_json::Value::as_str) {
                    let artifact = crate::skills::store::get(database, parse_uuid(id)?)?;
                    first.get_or_insert(artifact.id);
                    parent = Some(artifact.id);
                    artifacts.push(artifact);
                    continue;
                }
            }
            StepStart::Reused(None) | StepStart::Run(_) => {}
        }
        let mut artifact_plan = source.plan.clone();
        artifact_plan.outputs = vec![*kind];
        let artifact = crate::skills::store::persist(
            database,
            app_data_dir,
            crate::skills::store::NewArtifact {
                thread_id: source.thread_id,
                message_id: source.message_id,
                skill_id: &source.skill_id,
                kind: *kind,
                title: &composed.masthead.title,
                dataset: &source.dataset,
                composed: Some(&composed),
                parent_artifact_id: parent,
                plan: &artifact_plan,
                bytes: &bytes,
                thumbnail: Some(&thumbnail),
            },
        )?;
        finish_step(
            database,
            job.id,
            &format!("render.{kind:?}"),
            DocumentStepKind::Render,
            &serde_json::json!({"artifactId": artifact.id}),
        )?;
        first.get_or_insert(artifact.id);
        parent = Some(artifact.id);
        artifacts.push(artifact);
    }
    let artifact_v1 =
        first.ok_or_else(|| JobError::InvalidValue("no document artifact was rendered".into()))?;
    transition(
        database,
        job.id,
        DocumentJobState::Delivered,
        Some("delivered"),
        Some(artifact_v1),
    )?;
    if request.improve_wording {
        transition(
            database,
            job.id,
            DocumentJobState::Enriching,
            Some("enrich"),
            None,
        )?;
    } else {
        transition(
            database,
            job.id,
            DocumentJobState::Completed,
            Some("completed"),
            None,
        )?;
    }
    progress(DocumentProgress {
        job_id: job.id,
        phase: if request.improve_wording {
            "enrich".into()
        } else {
            "completed".into()
        },
        done: if request.improve_wording { 0 } else { 8 },
        total: if request.improve_wording {
            composed
                .slots
                .iter()
                .filter(|slot| slot.draft.is_some() && !slot.insight_ids.is_empty())
                .count() as u32
        } else {
            8
        },
        node_id: None,
        eta_seconds: request
            .improve_wording
            .then(|| {
                composed
                    .slots
                    .iter()
                    .filter(|slot| slot.draft.is_some() && !slot.insight_ids.is_empty())
                    .count() as u32
                    * 35
            })
            .or(Some(0)),
    });
    Ok(artifacts)
}

fn checkpoint(
    database: &Database,
    job_id: Uuid,
    node_id: &str,
    kind: DocumentStepKind,
    fingerprint: &str,
    output: serde_json::Value,
) -> Result<(), JobError> {
    if matches!(
        start_step(database, job_id, node_id, kind, fingerprint)?,
        StepStart::Run(_)
    ) {
        finish_step(database, job_id, node_id, kind, &output)?;
    }
    Ok(())
}

fn transition_phase(database: &Database, job_id: Uuid, phase: &str) -> Result<(), JobError> {
    database.with_connection(|connection| {
        connection.execute(
            "UPDATE document_jobs SET phase=?2 WHERE id=?1 AND state='running'",
            rusqlite::params![job_id.to_string(), phase],
        )?;
        Ok(())
    })?;
    Ok(())
}

fn valid_transition(from: DocumentJobState, to: DocumentJobState) -> bool {
    use DocumentJobState::*;
    matches!(
        (from, to),
        (Planned, Running)
            | (Planned, Cancelled)
            | (Running, Delivered)
            | (Running, Failed)
            | (Running, Cancelled)
            | (Delivered, Enriching)
            | (Delivered, Completed)
            | (Enriching, Completed)
            | (Enriching, Failed)
            | (Enriching, Cancelled)
    )
}

fn state_name(state: DocumentJobState) -> &'static str {
    match state {
        DocumentJobState::Planned => "planned",
        DocumentJobState::Running => "running",
        DocumentJobState::Delivered => "delivered",
        DocumentJobState::Enriching => "enriching",
        DocumentJobState::Completed => "completed",
        DocumentJobState::Failed => "failed",
        DocumentJobState::Cancelled => "cancelled",
    }
}

fn parse_state(value: &str) -> Result<DocumentJobState, JobError> {
    match value {
        "planned" => Ok(DocumentJobState::Planned),
        "running" => Ok(DocumentJobState::Running),
        "delivered" => Ok(DocumentJobState::Delivered),
        "enriching" => Ok(DocumentJobState::Enriching),
        "completed" => Ok(DocumentJobState::Completed),
        "failed" => Ok(DocumentJobState::Failed),
        "cancelled" => Ok(DocumentJobState::Cancelled),
        other => Err(JobError::InvalidValue(other.into())),
    }
}

fn step_kind_name(kind: DocumentStepKind) -> &'static str {
    match kind {
        DocumentStepKind::Plan => "plan",
        DocumentStepKind::Produce => "produce",
        DocumentStepKind::Interpret => "interpret",
        DocumentStepKind::Realise => "realise",
        DocumentStepKind::Synthesise => "synthesise",
        DocumentStepKind::Assemble => "assemble",
        DocumentStepKind::Qa => "qa",
        DocumentStepKind::Render => "render",
        DocumentStepKind::Enrich => "enrich",
    }
}

fn json_enum<T: Serialize>(value: T) -> Result<String, JobError> {
    Ok(serde_json::to_string(&value)?.trim_matches('"').to_owned())
}

fn parse_enum<T: for<'de> Deserialize<'de>>(value: &str) -> Result<T, JobError> {
    Ok(serde_json::from_str(&format!("\"{value}\""))?)
}

fn parse_uuid(value: &str) -> Result<Uuid, JobError> {
    Uuid::parse_str(value).map_err(|_| JobError::InvalidValue(value.into()))
}

fn timestamp(value: i64) -> Result<DateTime<Utc>, JobError> {
    Utc.timestamp_opt(value, 0)
        .single()
        .ok_or(JobError::InvalidTimestamp)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        contracts::{
            ArtifactKind, DeckTheme, DocumentLanguage, DocumentPaper, NewThreadInput, SkillDataset,
            SkillPlan, ThreadKind,
        },
        documents::{
            CompositionInput, compose,
            plan::{CoverageProbe, compile},
        },
        runtime::threads,
        skills::store::{self, NewArtifact},
    };

    fn request() -> DocumentRequest {
        DocumentRequest {
            template: DocumentTemplateId::IntegrityReview,
            scope: DocumentScope::Thread,
            depth: DocumentDepth::Full,
            formats: vec![ArtifactKind::Pdf],
            options: DocumentOptions {
                paper: DocumentPaper::A4,
                language: DocumentLanguage::En,
                deck_theme: DeckTheme::Light,
                classification: "INTERNAL".into(),
                include_appendix: true,
                sample: true,
                depth: DocumentDepth::Full,
                entity_id: None,
                peers: Vec::new(),
                period_start: None,
                period_end: None,
            },
            improve_wording: false,
            target_node_id: None,
        }
    }

    #[test]
    fn completed_steps_are_reused_and_jobs_resume_without_thread_foreign_keys() {
        let database = Database::open_in_memory().unwrap();
        let thread_id = Uuid::new_v4();
        let plan = compile(
            DocumentTemplateId::IntegrityReview,
            DocumentDepth::Full,
            CoverageProbe::default(),
        );
        let job = create(&database, thread_id, &request(), Some(&plan)).unwrap();
        transition(
            &database,
            job.id,
            DocumentJobState::Running,
            Some("produce"),
            None,
        )
        .unwrap();
        assert!(matches!(
            start_step(
                &database,
                job.id,
                "financial",
                DocumentStepKind::Produce,
                "fp"
            )
            .unwrap(),
            StepStart::Run(_)
        ));
        finish_step(
            &database,
            job.id,
            "financial",
            DocumentStepKind::Produce,
            &serde_json::json!({"rows": 3}),
        )
        .unwrap();
        assert!(matches!(
            start_step(
                &database,
                job.id,
                "financial",
                DocumentStepKind::Produce,
                "fp"
            )
            .unwrap(),
            StepStart::Reused(Some(_))
        ));
        assert_eq!(resumable(&database).unwrap().len(), 1);
    }

    #[test]
    fn enrichment_target_is_persisted_for_resume() {
        let database = Database::open_in_memory().unwrap();
        let mut request = request();
        request.improve_wording = true;
        request.target_node_id = Some("financial-performance".into());
        let job = create(&database, Uuid::new_v4(), &request, None).unwrap();

        let persisted = get(&database, job.id).unwrap();
        assert_eq!(
            persisted.target_node_id.as_deref(),
            Some("financial-performance")
        );
    }

    #[test]
    fn active_artifact_job_is_discoverable_without_mutating_the_artifact() {
        let database = Database::open_in_memory().unwrap();
        let artifact_id = Uuid::new_v4();
        let mut request = request();
        request.scope = DocumentScope::Artifact { artifact_id };
        let job = create(&database, Uuid::new_v4(), &request, None).unwrap();
        transition(
            &database,
            job.id,
            DocumentJobState::Running,
            Some("produce"),
            None,
        )
        .unwrap();

        assert_eq!(
            active_for_artifact(&database, artifact_id)
                .unwrap()
                .map(|active| active.id),
            Some(job.id)
        );
    }

    #[test]
    fn deterministic_job_delivers_a_versioned_artifact_with_its_job_id() {
        let database = Database::open_in_memory().unwrap();
        let directory = tempfile::tempdir().unwrap();
        let thread = threads::create(
            &database,
            NewThreadInput {
                title: "Job fixture".into(),
                kind: ThreadKind::Review,
                scope: "portfolio".into(),
                period: None,
            },
        )
        .unwrap();
        let dataset = SkillDataset {
            columns: Vec::new(),
            rows: Vec::new(),
            provenance: Vec::new(),
            gaps: Vec::new(),
            charts: Vec::new(),
            computed_at: Utc::now(),
            methodology: "fixture".into(),
        };
        let plan = SkillPlan {
            id: Uuid::new_v4(),
            thread_id: thread.id,
            skill_id: "coverage_report".into(),
            request: "coverage".into(),
            summary: "fixture".into(),
            parameters: serde_json::json!({}),
            outputs: vec![ArtifactKind::Pdf],
            created_at: Utc::now(),
        };
        let source_document = compose(
            DocumentTemplateId::DataAppendix,
            super::super::compose::default_options(DocumentTemplateId::DataAppendix),
            CompositionInput {
                title: "Fixture",
                title_ar: None,
                dataset: &dataset,
                claims: &[],
                unsupported: &[],
                model: None,
                composition_notes: Vec::new(),
            },
        );
        let source = store::persist(
            &database,
            directory.path(),
            NewArtifact {
                thread_id: thread.id,
                message_id: None,
                skill_id: "coverage_report",
                kind: ArtifactKind::Pdf,
                title: "Fixture",
                dataset: &dataset,
                composed: Some(&source_document),
                parent_artifact_id: None,
                plan: &plan,
                bytes: b"%PDF-fixture",
                thumbnail: None,
            },
        )
        .unwrap();
        let mut request = request();
        request.depth = DocumentDepth::Brief;
        request.options.depth = DocumentDepth::Brief;
        let result = execute_deterministic(&database, directory.path(), &source, &request).unwrap();
        assert_eq!(result.job.state, DocumentJobState::Completed);
        assert_eq!(result.artifacts.len(), 1);
        let document = store::composition(directory.path(), &result.artifacts[0])
            .unwrap()
            .unwrap();
        assert_eq!(document.job_id, Some(result.job.id));
        assert!(
            std::fs::read(store::absolute_path(directory.path(), &result.artifacts[0]).unwrap())
                .unwrap()
                .starts_with(b"%PDF-")
        );
    }
}
