use rusqlite::OptionalExtension;
use sha2::Digest;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;
mod integrity;
pub(crate) mod manual_refresh;
pub use integrity::*;

use crate::{
    AppState,
    contracts::{
        ActionOutcome, Artifact, ArtifactKind, ArtifactSummary, CellValue, ConversationTurn,
        DataFreshness, DatasetColumn, DocumentChange, EvidenceCard, EvidenceKind, Finding,
        FollowUp, FollowUpAction, FollowUpAnchor, FollowUpEvent, GroundedAnswer, GroundingCoverage,
        MessageContextDetails, NewThreadInput, QuestionMode, ResponseContext, RetryMode,
        SkillDataset, SkillPlan, SkillSelection, SourceKind, SubjectState, SurveillanceAction,
        ThreadContextView, ThreadMessage, ThreadSummary, WorkspaceId, WorkspaceState,
    },
    documents::{
        ComposedDocument, DocBlock, DocSection, DocumentArtifactInfo, DocumentParagraphChange,
        DocumentParagraphDiff, DocumentSectionInfo, DocumentVersionInfo, Run, SlotOrigin,
        job::{DocumentJob, DocumentJobResult, DocumentRequest},
        plan::{CoverageProbe, DocumentPlan},
    },
    llm::{
        client::ChatMessage,
        policy::{CallSite, DataClass},
    },
    runtime::{
        edge_reviews, findings, grounding, preflight, report, surveillance, terminal, threads,
        workbook,
    },
};

#[tauri::command]
pub async fn readiness(
    state: State<'_, AppState>,
) -> Result<crate::runtime::readiness::Readiness, String> {
    let mut readiness = crate::runtime::readiness::snapshot(
        &state.database,
        crate::runtime::readiness::DatabaseHealth {
            healthy: state.reference.is_some(),
            reason: state.reference_error.clone(),
        },
        state.inference.status(),
    );
    if let Some(error) = &state.portfolio_error {
        readiness.portfolio_database.healthy = false;
        readiness.portfolio_database.reason = Some(error.clone());
        readiness.entity_count = None;
        readiness.fact_count = None;
        readiness.unmapped_fact_count = None;
        readiness.indexed_document_count = None;
        readiness.last_successful_sync_as_of = None;
        readiness.last_completed_detection_run = None;
    }
    readiness.reference_http_error = state.reference_http_error.clone();
    Ok(readiness)
}

#[tauri::command]
pub fn health(state: State<'_, AppState>) -> Result<String, String> {
    if let Some(error) = &state.portfolio_error {
        return Ok(format!("unavailable · {error}"));
    }
    state
        .database
        .with_connection(|connection| {
            connection.query_row("SELECT vec_version()", [], |row| row.get::<_, String>(0))
        })
        .map(|vec_version| format!("ready · sqlite-vec {vec_version}"))
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn reindex_status(
    state: State<'_, AppState>,
) -> Result<crate::runtime::reindex::ReindexStatus, String> {
    state
        .reindex
        .read()
        .map(|status| status.clone())
        .map_err(|_| "reindex status lock was poisoned".into())
}

#[tauri::command]
pub fn inference_status(
    state: State<'_, AppState>,
) -> Result<crate::llm::preflight::InferenceStatus, String> {
    Ok(state.inference.status())
}

#[tauri::command]
pub fn inference_configuration(
    state: State<'_, AppState>,
) -> Result<crate::llm::preflight::InferenceConfiguration, String> {
    Ok(state.inference.configuration())
}

#[tauri::command]
pub async fn refresh_inference_status(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<crate::llm::preflight::InferenceStatus, String> {
    let previous = state.inference.status();
    let status = state.inference.refresh(&state.database).await;
    if status != previous {
        crate::runtime::follow_ups::bump_data_epoch(&state.database)?;
    }
    let _ = app.emit("inference-status-changed", status.clone());
    resume_enriching_jobs(&app, &state, &status)?;
    Ok(status)
}

#[tauri::command]
pub async fn quick_inference_status(
    app: AppHandle,
    state: State<'_, AppState>,
    manual: Option<bool>,
) -> Result<crate::llm::preflight::InferenceStatus, String> {
    let previous = state.inference.status();
    // Only the explicit retry button can probe a local provider while offline.
    if !state.online() && !manual.unwrap_or(false) {
        return Ok(previous);
    }
    let status = state.inference.quick_check(&state.database).await;
    if status != previous {
        crate::runtime::follow_ups::bump_data_epoch(&state.database)?;
    }
    let _ = app.emit("inference-status-changed", status.clone());
    resume_enriching_jobs(&app, &state, &status)?;
    Ok(status)
}

#[tauri::command]
pub async fn configure_local_inference(
    app: AppHandle,
    input: crate::llm::preflight::LocalInferenceInput,
    state: State<'_, AppState>,
) -> Result<crate::llm::preflight::InferenceStatus, String> {
    state.require_primary_workspace()?;
    if !crate::egress::started() || !state.online() || state.inference.configuration().managed {
        return Err("Model configuration is unavailable while offline or managed.".into());
    }
    let status = crate::llm::preflight::InferenceManager::try_configuration(&state.database, &input).await?;
    if status.state != crate::llm::preflight::InferenceState::Ready {
        return Ok(status);
    }
    state.inference.use_configuration(&state.database, input, &status)?;
    crate::runtime::follow_ups::bump_data_epoch(&state.database)?;
    let _ = app.emit("inference-status-changed", status.clone());
    resume_enriching_jobs(&app, &state, &status)?;
    Ok(status)
}

fn resume_enriching_jobs(
    app: &AppHandle,
    state: &AppState,
    status: &crate::llm::preflight::InferenceStatus,
) -> Result<(), String> {
    if status.state != crate::llm::preflight::InferenceState::Ready {
        return Ok(());
    }
    let app_data_dir = crate::workspace::root()
        .map_err(|error| error.to_string())?;
    for job in crate::documents::job::resumable(&state.database)
        .map_err(|error| error.to_string())?
        .into_iter()
        .filter(|job| job.state == crate::documents::job::DocumentJobState::Enriching)
    {
        spawn_document_enrichment(
            app.clone(),
            state.database.clone(),
            app_data_dir.clone(),
            state.inference.clone(),
            state.document_cancellations.clone(),
            job.id,
        );
    }
    Ok(())
}

#[tauri::command]
pub async fn save_egress_log(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<String>, String> {
    let database = state.database.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let Some(selected) = app
            .dialog()
            .file()
            .add_filter(
                concat!(crate::brand::product_name!(), " inference audit"),
                &["json"],
            )
            .set_file_name(crate::brand::EGRESS_FILE)
            .blocking_save_file()
        else {
            return Ok(None);
        };
        let path = selected.into_path().map_err(|error| error.to_string())?;
        let bytes = crate::llm::audit::export_json(&database).map_err(|error| error.to_string())?;
        std::fs::write(&path, bytes).map_err(|error| error.to_string())?;
        Ok(Some(path.to_string_lossy().into_owned()))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub fn egress_summary(
    run_id: Option<Uuid>,
    state: State<'_, AppState>,
) -> Result<crate::llm::audit::EgressSummary, String> {
    crate::llm::audit::summary(&state.database, run_id).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn list_threads(state: State<'_, AppState>) -> Result<Vec<ThreadSummary>, String> {
    threads::list(&state.database).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn create_thread(
    mut input: NewThreadInput,
    state: State<'_, AppState>,
) -> Result<ThreadSummary, String> {
    if state.database.active_workspace() == WorkspaceId::Sample
        && !input.title.starts_with("SAMPLE · ")
    {
        input.title = format!("SAMPLE · {}", input.title);
    }
    threads::create(&state.database, input).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn workspace_state(state: State<'_, AppState>) -> WorkspaceState {
    WorkspaceState {
        id: state.database.active_workspace(),
        sample_available: state.database.sample_available(),
    }
}

#[tauri::command]
pub fn switch_workspace(
    app: AppHandle,
    workspace: WorkspaceId,
    state: State<'_, AppState>,
) -> Result<WorkspaceState, String> {
    let _pilot=crate::pilot::RUN.try_lock().map_err(|_|"Finish the active Pilot job before switching workspaces.")?;
    if crate::calls::active(){return Err("Stop and save your recording before switching workspaces.".into());}
    let _guard=crate::insights::IMPORT_LOCK.try_lock().map_err(|_|"Finishing a file import. Try again shortly.")?;
    crate::pilot::floating::dismiss(&app)?;
    state
        .database
        .switch_workspace(workspace)
        .map_err(|error| error.to_string())?;
    Ok(WorkspaceState {
        id: state.database.active_workspace(),
        sample_available: state.database.sample_available(),
    })
}

#[tauri::command]
pub fn reset_sample_workspace(app: AppHandle, state: State<'_, AppState>) -> Result<WorkspaceState, String> {
    let _pilot=crate::pilot::RUN.try_lock().map_err(|_|"Finish the active Pilot job before switching workspaces.")?;
    if crate::calls::active(){return Err("Stop and save your recording before switching workspaces.".into());}
    let _guard=crate::insights::IMPORT_LOCK.try_lock().map_err(|_|"Finishing a file import. Try again shortly.")?;
    crate::pilot::floating::dismiss(&app)?;
    state
        .database
        .reset_sample_workspace()
        .map_err(|error| error.to_string())?;
    Ok(WorkspaceState {
        id: state.database.active_workspace(),
        sample_available: state.database.sample_available(),
    })
}

#[tauri::command]
pub async fn start_model(
    page: Option<u32>,
    entity_id: Option<String>,
    visit_started_at: Option<i64>,
    state: State<'_, AppState>,
) -> Result<crate::runtime::ideas::StartModel, String> {
    state.require_portfolio()?;
    let offline = match state.reference.as_deref() {
        Some(reference) => crate::opendata::offline(reference).unwrap_or(true),
        None => true,
    };
    let visit_started_at = visit_started_at.unwrap_or_else(|| chrono::Utc::now().timestamp());
    let mut model = crate::runtime::ideas::start_model_scoped_at(
        &state.database,
        offline,
        page.unwrap_or(0),
        entity_id.as_deref(),
        visit_started_at,
    )?;
    if let Some(reference) = state.reference.as_deref() {
        let periods=reference.with_connection(|connection|{let mut statement=connection.prepare("SELECT DISTINCT last_period FROM pack_readiness WHERE last_period IS NOT NULL AND state IN ('ready','partial','stale')")?;statement.query_map([],|row|row.get::<_,String>(0))?.collect::<Result<Vec<_>,_>>()}).unwrap_or_default();
        let current_to = periods
            .iter()
            .max_by_key(|period| crate::opendata::packs::period::ordinal(period).unwrap_or(0));
        if let Some(period) = current_to {
            model
                .status_line
                .text
                .push(crate::runtime::ideas::ReasonPart::Text {
                    text: format!("Saudi data current to {period}."),
                });
            for (id, label, question) in [
                (
                    "start:saudi:macro",
                    "Saudi macro snapshot",
                    "How is the Saudi economy doing?",
                ),
                (
                    "start:saudi:inflation",
                    "Saudi inflation",
                    "Saudi inflation",
                ),
                ("start:saudi:rates", "Saudi policy rate", "Saudi repo rate"),
            ] {
                model.more_ways.insert(
                    0,
                    FollowUp {
                        id: id.into(),
                        label: label.into(),
                        detail: "Ready from prepared official data".into(),
                        category: crate::contracts::FollowUpCategory::Explore,
                        action: FollowUpAction::Ask {
                            text: question.into(),
                            frame: None,
                        },
                        readiness: crate::contracts::FollowUpReadiness::Ready {
                            expected: Some("Instant · local data".into()),
                        },
                        cost: crate::contracts::FollowUpCost::Instant,
                        template_id: "saudi.start".into(),
                    },
                );
            }
            let new_series=reference.with_connection(|connection|connection.query_row(
                "SELECT series_id FROM pack_observations WHERE first_seen_at>?1 ORDER BY period DESC,first_seen_at DESC LIMIT 1",
                [visit_started_at],|row|row.get::<_,String>(0),
            ).optional()).ok().flatten();
            if let Some(concept) = new_series.as_deref().and_then(|series| {
                crate::concepts::catalogue()
                    .iter()
                    .find(|concept| concept.series.iter().any(|candidate| candidate == series))
            }) {
                if let Ok(result) = crate::playbooks::run::execute(
                    reference,
                    &crate::playbooks::bind::concept_answer(&concept.id, None, false)?,
                ) {
                    if let Some(answer) = result.answer {
                        model.more_ways.insert(
                            0,
                            FollowUp {
                                id: format!("start:saudi:new:{}", concept.id),
                                label: format!(
                                    "New since your last visit: {}, {}{} ({})",
                                    answer.label,
                                    answer.value.display,
                                    answer.value.unit_label,
                                    answer.source_line
                                ),
                                detail: "A newly stored official observation is ready to review."
                                    .into(),
                                category: crate::contracts::FollowUpCategory::Explore,
                                action: FollowUpAction::Ask {
                                    text: concept.label_en.clone(),
                                    frame: None,
                                },
                                readiness: crate::contracts::FollowUpReadiness::Ready {
                                    expected: Some("Instant · local data".into()),
                                },
                                cost: crate::contracts::FollowUpCost::Instant,
                                template_id: "saudi.new_official_data".into(),
                            },
                        );
                    }
                }
            }
        }
    }
    Ok(model)
}

#[tauri::command]
pub fn start_idea_trend_refresh(
    app: AppHandle,
    force: bool,
    state: State<'_, AppState>,
) -> Result<bool, String> {
    use std::sync::atomic::Ordering;

    state.require_portfolio()?;
    state.require_primary_workspace()?;
    if !state.online() {
        return Ok(false);
    }
    let trends_enabled = state
        .database
        .with_connection(|connection| {
            connection
                .query_row(
                    "SELECT value FROM idea_preferences WHERE key='use_trends'",
                    [],
                    |row| row.get::<_, String>(0),
                )
                .optional()
        })
        .map_err(|error| error.to_string())?
        .as_deref()
        != Some("false");
    if !trends_enabled {
        return Ok(false);
    }
    if state.trend_refresh_running.swap(true, Ordering::AcqRel) {
        return Ok(false);
    }
    let Some(reference) = state.reference.clone() else {
        state.trend_refresh_running.store(false, Ordering::Release);
        return Err(state
            .reference_error
            .clone()
            .unwrap_or_else(|| "Public reference database unavailable".into()));
    };
    let Some(http) = state.reference_http.clone() else {
        state.trend_refresh_running.store(false, Ordering::Release);
        return Err(state
            .reference_http_error
            .clone()
            .unwrap_or_else(|| "Public HTTP client unavailable".into()));
    };
    let database = state.database.clone();
    let running = state.trend_refresh_running.clone();
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let _ = handle.emit(
            "idea-trend-refresh",
            serde_json::json!({ "state": "running" }),
        );
        let window_end = chrono::Utc::now().date_naive() - chrono::Duration::days(1);
        let result = crate::runtime::trends::refresh(
            &database,
            &reference,
            &http,
            window_end,
            force,
            &CancellationToken::new(),
        )
        .await;
        match result {
            Ok(summary) => {
                let changed = summary.signals_written > 0 || summary.articles_written > 0;
                let _ = handle.emit("idea-trend-refresh", &summary);
                if changed {
                    let _ = handle.emit("start-model-updated", &summary);
                }
            }
            Err(error) => {
                let _ = handle.emit(
                    "idea-trend-refresh",
                    serde_json::json!({ "state": "paused", "lastError": error }),
                );
            }
        }
        running.store(false, Ordering::Release);
    });
    Ok(true)
}

#[tauri::command]
pub fn list_trend_articles(
    entity_id: String,
    state: State<'_, AppState>,
) -> Result<Vec<crate::runtime::trends::TrendArticle>, String> {
    state.require_portfolio()?;
    crate::runtime::trends::list_articles(&state.database, &entity_id)
}

#[tauri::command]
pub fn idea_settings(
    state: State<'_, AppState>,
) -> Result<crate::runtime::ideas::IdeaSettings, String> {
    state.require_portfolio()?;
    crate::runtime::ideas::settings(&state.database)
}

#[tauri::command]
pub fn set_idea_preference(
    key: String,
    enabled: bool,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.require_portfolio()?;
    crate::runtime::ideas::set_preference(&state.database, &key, enabled)
}

#[tauri::command]
pub fn reset_idea_history_influence(state: State<'_, AppState>) -> Result<(), String> {
    state.require_portfolio()?;
    crate::runtime::ideas::reset_history_influence(&state.database)
}

#[tauri::command]
pub fn restore_hidden_idea_company(
    entity_id: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.require_portfolio()?;
    crate::runtime::ideas::restore_company(&state.database, &entity_id)
}

#[tauri::command]
pub fn dismiss_start_notice(dismiss_key: String, state: State<'_, AppState>) -> Result<(), String> {
    state.require_portfolio()?;
    crate::runtime::ideas::dismiss_notice(&state.database, &dismiss_key)
}

#[tauri::command]
pub fn record_idea_event(
    idea_id: String,
    entity_id: Option<String>,
    event: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.require_portfolio()?;
    crate::runtime::ideas::record_event(&state.database, &idea_id, entity_id.as_deref(), &event)
}

#[tauri::command]
pub fn set_ideas_enabled(enabled: bool, state: State<'_, AppState>) -> Result<(), String> {
    state.require_portfolio()?;
    crate::runtime::ideas::set_enabled(&state.database, enabled)
}

#[tauri::command]
pub fn route_input(
    thread_id: Uuid,
    text: String,
    state: State<'_, AppState>,
) -> Result<crate::contracts::RoutedInput, String> {
    crate::runtime::router::route_with_catalogue(
        &state.database,
        state.reference.as_deref(),
        thread_id,
        &text,
    )
}

#[tauri::command]
pub fn list_research_companies(
    search: Option<String>,
    offset: Option<u32>,
    limit: Option<u32>,
    state: State<'_, AppState>,
) -> Result<crate::contracts::ResearchCompanyPage, String> {
    state.require_portfolio()?;
    crate::runtime::discovery::companies(
        &state.database,
        search.as_deref().unwrap_or(""),
        offset.unwrap_or(0),
        limit.unwrap_or(20),
    )
}

#[tauri::command]
pub async fn fetch_open_data(
    app: AppHandle,
    message_id: Uuid,
    frame: crate::contracts::IntentFrame,
    no_external_fetch: bool,
    state: State<'_, AppState>,
) -> Result<crate::opendata::FetchReport, String> {
    state.require_primary_workspace()?;
    let reference = state.reference.as_deref().ok_or_else(|| {
        state
            .reference_error
            .clone()
            .unwrap_or_else(|| "Public reference database unavailable".into())
    })?;
    let http = state.reference_http.as_deref().ok_or_else(|| {
        state
            .reference_http_error
            .clone()
            .unwrap_or_else(|| "Public HTTP client unavailable".into())
    })?;
    crate::opendata::fetch(
        &app,
        reference,
        &state.database,
        http,
        message_id,
        frame,
        no_external_fetch,
        &CancellationToken::new(),
    )
    .await
}

#[tauri::command]
pub fn get_fetch_report(
    message_id: Uuid,
    state: State<'_, AppState>,
) -> Result<Option<crate::opendata::FetchReport>, String> {
    crate::opendata::report(&state.database, message_id)
}

#[tauri::command]
pub fn get_public_snapshot(
    document_id: String,
    state: State<'_, AppState>,
) -> Result<Option<crate::opendata::PublicSnapshot>, String> {
    let reference = state
        .reference
        .as_deref()
        .ok_or_else(|| "Public reference database unavailable".to_owned())?;
    crate::opendata::snapshot(reference, &document_id)
}

#[tauri::command]
pub fn list_public_sources(
    state: State<'_, AppState>,
) -> Result<Vec<crate::opendata::SourceOverview>, String> {
    let database = state.reference.as_deref().ok_or_else(|| {
        state
            .reference_error
            .clone()
            .unwrap_or_else(|| "Public reference database unavailable".into())
    })?;
    crate::opendata::list_sources(database)
}

#[tauri::command]
pub fn list_public_egress(
    state: State<'_, AppState>,
) -> Result<Vec<crate::opendata::PublicEgressEntry>, String> {
    let database = state.reference.as_deref().ok_or_else(|| {
        state
            .reference_error
            .clone()
            .unwrap_or_else(|| "Public reference database unavailable".into())
    })?;
    crate::opendata::list_egress(database)
}

#[tauri::command]
pub fn set_public_source_enabled(
    source_id: String,
    enabled: bool,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.require_primary_workspace()?;
    let database = state.reference.as_deref().ok_or_else(|| {
        state
            .reference_error
            .clone()
            .unwrap_or_else(|| "Public reference database unavailable".into())
    })?;
    crate::opendata::set_source_enabled(database, &source_id, enabled)?;
    crate::runtime::follow_ups::bump_data_epoch(&state.database)?;
    Ok(())
}

#[tauri::command]
pub fn set_public_offline(offline: bool, state: State<'_, AppState>) -> Result<(), String> {
    state.require_primary_workspace()?;
    let database = state.reference.as_deref().ok_or_else(|| {
        state
            .reference_error
            .clone()
            .unwrap_or_else(|| "Public reference database unavailable".into())
    })?;
    crate::opendata::set_offline(database, offline)?;
    crate::runtime::follow_ups::bump_data_epoch(&state.database)?;
    Ok(())
}

#[tauri::command]
pub fn public_offline(state: State<'_, AppState>) -> Result<bool, String> {
    let database = state.reference.as_deref().ok_or_else(|| {
        state
            .reference_error
            .clone()
            .unwrap_or_else(|| "Public reference database unavailable".into())
    })?;
    crate::opendata::offline(database)
}

#[tauri::command]
pub fn pack_status(
    state: State<'_, AppState>,
) -> Result<Vec<crate::opendata::packs::PackStatus>, String> {
    let database = state.reference.as_deref().ok_or_else(|| {
        state
            .reference_error
            .clone()
            .unwrap_or_else(|| "Public reference database unavailable".into())
    })?;
    crate::opendata::packs::store::statuses(database)
}

#[tauri::command]
pub fn source_register() -> Vec<crate::coverage::SourceRegisterEntry> {
    crate::coverage::register::entries().to_vec()
}

#[tauri::command]
pub fn host_reachability(
    state: State<'_, AppState>,
) -> Result<Vec<crate::coverage::HostReachability>, String> {
    let database = state.reference.as_deref().ok_or_else(|| {
        state
            .reference_error
            .clone()
            .unwrap_or_else(|| "Public reference database unavailable".into())
    })?;
    crate::coverage::reachability::list(database)
}

#[tauri::command]
pub fn catalogue_sources(
    state: State<'_, AppState>,
) -> Result<Vec<crate::coverage::CatalogueSourceSummary>, String> {
    let database = state.reference.as_deref().ok_or_else(|| {
        state
            .reference_error
            .clone()
            .unwrap_or_else(|| "Public reference database unavailable".into())
    })?;
    crate::coverage::sync::statuses(database)
}

#[tauri::command]
pub fn catalogue_datasets(
    source_id: Option<String>,
    include_removed: Option<bool>,
    limit: Option<usize>,
    state: State<'_, AppState>,
) -> Result<Vec<crate::coverage::CatalogueDataset>, String> {
    let database = state.reference.as_deref().ok_or_else(|| {
        state
            .reference_error
            .clone()
            .unwrap_or_else(|| "Public reference database unavailable".into())
    })?;
    crate::coverage::catalogue::list(
        database,
        source_id.as_deref(),
        include_removed.unwrap_or(false),
        limit.unwrap_or(200),
    )
}

#[tauri::command]
pub fn catalogue_categories(
    source_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<Vec<crate::coverage::CatalogueCategorySummary>, String> {
    let database = state.reference.as_deref().ok_or_else(|| {
        state
            .reference_error
            .clone()
            .unwrap_or_else(|| "Public reference database unavailable".into())
    })?;
    crate::coverage::catalogue::categories(database, source_id.as_deref())
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn browse_catalogue(
    source_id: Option<String>,
    category: Option<String>,
    publisher: Option<String>,
    frequency: Option<String>,
    level: Option<String>,
    licence: Option<String>,
    limit: Option<usize>,
    query: Option<String>,
    local_only: Option<bool>,
    offset: Option<usize>,
    state: State<'_, AppState>,
) -> Result<Vec<crate::coverage::CatalogueDataset>, String> {
    let database = state.reference.as_deref().ok_or_else(|| {
        state
            .reference_error
            .clone()
            .unwrap_or_else(|| "Public reference database unavailable".into())
    })?;
    crate::coverage::browser::page(
        database,
        &crate::coverage::browser::CatalogueBrowseOptions {
            source_id,
            category,
            publisher,
            frequency,
            level,
            licence,
            query,
            local_only: local_only.unwrap_or(false),
            offset: offset.unwrap_or(0),
            limit,
        },
    )
    .map(|page| page.datasets)
}

#[tauri::command]
pub fn catalogue_page(
    options: crate::coverage::browser::CatalogueBrowseOptions,
    state: State<'_, AppState>,
) -> Result<crate::coverage::browser::CataloguePage, String> {
    let database = state
        .reference
        .as_deref()
        .ok_or("Public reference database unavailable")?;
    crate::coverage::browser::page(database, &options)
}

#[tauri::command]
pub fn source_items_page(
    options: crate::coverage::items::SourceBrowseOptions,
    state: State<'_, AppState>,
) -> Result<crate::coverage::items::SourceItemsPage, String> {
    crate::coverage::items::page(
        state
            .reference
            .as_deref()
            .ok_or("Public reference database unavailable")?,
        &options,
    )
}

#[tauri::command]
pub fn government_coverage(
    state: State<'_, AppState>,
) -> Result<crate::coverage::government::GovernmentCoverage, String> {
    crate::coverage::government::coverage(
        state
            .reference
            .as_deref()
            .ok_or("Public reference database unavailable")?,
    )
}
#[tauri::command]
pub fn government_discovery_jobs(
    publisher_id: String,
    offset: Option<usize>,
    limit: Option<usize>,
    state: State<'_, AppState>,
) -> Result<crate::coverage::government::DiscoveryJobStatus, String> {
    crate::coverage::government::jobs(
        state
            .reference
            .as_deref()
            .ok_or("Public reference database unavailable")?,
        &publisher_id,
        offset.unwrap_or(0),
        limit.unwrap_or(10),
    )
}
#[tauri::command]
pub async fn government_discovery_control(
    publisher_id: Option<String>,
    action: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.require_primary_workspace()?;
    let db = state
        .reference
        .as_deref()
        .ok_or("Public reference database unavailable")?;
    crate::coverage::government::control(db, publisher_id.as_deref(), &action)?;
    Ok(())
}
#[tauri::command]
pub fn publications_page(
    query: Option<String>,
    publisher: Option<String>,
    topic: Option<String>,
    local_only: Option<bool>,
    offset: Option<usize>,
    limit: Option<usize>,
    state: State<'_, AppState>,
) -> Result<crate::coverage::publications::PublicationPage, String> {
    crate::coverage::publications::page(
        state
            .reference
            .as_deref()
            .ok_or("Public reference database unavailable")?,
        query.as_deref().unwrap_or_default(),
        publisher.as_deref(),
        topic.as_deref(),
        local_only.unwrap_or(false),
        offset.unwrap_or(0),
        limit.unwrap_or(50),
    )
}
#[tauri::command]
pub fn publication_preview(
    document_id: String,
    offset: Option<usize>,
    limit: Option<usize>,
    state: State<'_, AppState>,
) -> Result<crate::coverage::publications::PublicationPreview, String> {
    crate::coverage::publications::preview(
        state
            .reference
            .as_deref()
            .ok_or("Public reference database unavailable")?,
        &document_id,
        offset.unwrap_or(0),
        limit.unwrap_or(10),
    )
}
#[tauri::command]
pub fn publication_document(
    document_id: String,
    state: State<'_, AppState>,
) -> Result<crate::coverage::publications::Publication, String> {
    crate::coverage::publications::document(
        state
            .reference
            .as_deref()
            .ok_or("Public reference database unavailable")?,
        &document_id,
    )
}
#[tauri::command]
pub fn import_publication_file(
    publication_id: String,
    path: String,
    state: State<'_, AppState>,
) -> Result<String, String> {
    state.require_primary_workspace()?;
    crate::coverage::publications::import_file(
        state
            .reference
            .as_deref()
            .ok_or("Public reference database unavailable")?,
        &publication_id,
        std::path::Path::new(&path),
    )
}
#[tauri::command]
pub async fn fetch_publication(
    publication_id: String,
    force_refresh: Option<bool>,
    state: State<'_, AppState>,
) -> Result<String, String> {
    state.require_primary_workspace()?;
    crate::coverage::publications::fetch(
        state
            .reference
            .as_deref()
            .ok_or("Public reference database unavailable")?,
        state
            .reference_http
            .as_deref()
            .ok_or("Public HTTP client unavailable")?,
        &publication_id,
        force_refresh.unwrap_or(false),
    )
    .await
}
#[tauri::command]
pub fn export_publication(
    document_id: String,
    path: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    crate::coverage::publications::original(
        state
            .reference
            .as_deref()
            .ok_or("Public reference database unavailable")?,
        &document_id,
        std::path::Path::new(&path),
    )
}

#[tauri::command]
pub fn dataset_rows(
    dataset_id: String,
    table_id: String,
    offset: Option<usize>,
    limit: Option<usize>,
    state: State<'_, AppState>,
) -> Result<crate::coverage::browser::DatasetRowsPage, String> {
    let database = state
        .reference
        .as_deref()
        .ok_or("Public reference database unavailable")?;
    crate::coverage::browser::rows(
        database,
        &dataset_id,
        &table_id,
        offset.unwrap_or(0),
        limit.unwrap_or(50),
    )
}

#[tauri::command]
pub fn browse_source_assets(
    kind: String,
    query: Option<String>,
    state: State<'_, AppState>,
) -> Result<Vec<crate::coverage::browser::SourceAsset>, String> {
    let database = state
        .reference
        .as_deref()
        .ok_or("Public reference database unavailable")?;
    crate::coverage::browser::assets(database, &kind, query.as_deref().unwrap_or_default())
}
#[tauri::command]
pub fn source_assets_page(
    kind: String,
    query: Option<String>,
    publisher: Option<String>,
    topic: Option<String>,
    offset: Option<usize>,
    limit: Option<usize>,
    state: State<'_, AppState>,
) -> Result<crate::coverage::browser::SourceAssetPage, String> {
    crate::coverage::browser::assets_page(
        state
            .reference
            .as_deref()
            .ok_or("Public reference database unavailable")?,
        &kind,
        query.as_deref().unwrap_or_default(),
        publisher.as_deref(),
        topic.as_deref(),
        offset.unwrap_or(0),
        limit.unwrap_or(50),
    )
}

#[tauri::command]
pub fn catalogue_search(
    query: String,
    limit: Option<usize>,
    options: Option<crate::coverage::browser::CatalogueBrowseOptions>,
    state: State<'_, AppState>,
) -> Result<Vec<crate::coverage::CatalogueSearchHit>, String> {
    let database = state.reference.as_deref().ok_or_else(|| {
        state
            .reference_error
            .clone()
            .unwrap_or_else(|| "Public reference database unavailable".into())
    })?;
    if let Some(mut options) = options {
        options.query = Some(query);
        options.limit = limit.or(options.limit);
        return crate::coverage::browser::page(database, &options).map(|page| {
            page.datasets
                .into_iter()
                .map(|dataset| crate::coverage::CatalogueSearchHit {
                    publisher_chain: crate::coverage::search::publisher_chain(&dataset),
                    dataset,
                    score: 1.0,
                    host_state: crate::coverage::HostState::Unknown,
                })
                .collect()
        });
    }
    crate::coverage::search::search(database, &query, limit.unwrap_or(20))
}

#[tauri::command]
pub fn coverage_for(
    topic: String,
    arabic: Option<bool>,
    state: State<'_, AppState>,
) -> Result<crate::coverage::CoverageCard, String> {
    let database = state.reference.as_deref().ok_or_else(|| {
        state
            .reference_error
            .clone()
            .unwrap_or_else(|| "Public reference database unavailable".into())
    })?;
    crate::coverage::search::coverage_for(database, &topic, arabic.unwrap_or(false))
}

#[tauri::command]
pub async fn sync_catalogues(
    source_id: Option<String>,
    request_id: Option<Uuid>,
    state: State<'_, AppState>,
) -> Result<Vec<crate::coverage::CatalogueSyncOutcome>, String> {
    let request = manual_refresh::Request::begin(request_id)?;
    state.require_primary_workspace()?;
    let database = state.reference.as_deref().ok_or_else(|| {
        state
            .reference_error
            .clone()
            .unwrap_or_else(|| "Public reference database unavailable".into())
    })?;
    crate::coverage::sync::seed_static(database)?;
    let http = state.reference_http.as_deref().ok_or_else(|| {
        state
            .reference_http_error
            .clone()
            .unwrap_or_else(|| "Public HTTP client unavailable".into())
    })?;
    let offline = crate::opendata::offline(database)?;
    if offline {
        return Err("Turn off offline mode before refreshing catalogues".into());
    }
    let result = match source_id.as_deref() {
        None => {
            let (datasaudi, cma) = tokio::join!(
                crate::coverage::sync::refresh_datasaudi_with_cancel(database,http,true,offline,&request.cancel),
                crate::coverage::sync::refresh_cma_with_cancel(database,http,offline,&request.cancel)
            );
            Ok(vec![datasaudi?,cma?])
        },
        Some("datasaudi") => Ok(vec![crate::coverage::sync::refresh_datasaudi_with_cancel(database,http,true,offline,&request.cancel).await?]),
        Some("cma_odl") => Ok(vec![crate::coverage::sync::refresh_cma_with_cancel(database,http,offline,&request.cancel).await?]),
        Some("sama_stat") => Ok(vec![crate::coverage::sync::refresh_sama(database,http,&request.cancel).await?]),
        Some("nsdp") => {crate::coverage::sync::seed_prepared(database)?;Ok(Vec::new())},
        Some("kapsarc") => Ok(vec![crate::coverage::CatalogueSyncOutcome {
            source_id: "kapsarc".into(),
            status: "blocked".into(),
            records: crate::coverage::catalogue::list(database, Some("kapsarc"), false, 2_000)?
                .len() as u32,
            message: Some(
                "KAPSARC's robots policy blocks automated API catalogue access; import an official export."
                    .into(),
            ),
        }]),
        Some("odp") => Ok(vec![crate::coverage::CatalogueSyncOutcome {
            source_id: "odp".into(),
            status: "unreachable".into(),
            records: crate::coverage::catalogue::list(database, Some("odp"), false, 2_000)?.len()
                as u32,
            message: Some("Not reachable from this network. Import an official export.".into()),
        }]),
        Some(other) => Err(format!("catalogue sync for {other} is not available")),
    };
    request.finish(result)
}

#[tauri::command]
pub fn import_catalogue_file(
    source_id: String,
    path: String,
    state: State<'_, AppState>,
) -> Result<crate::coverage::CatalogueSyncOutcome, String> {
    state.require_primary_workspace()?;
    let database = state.reference.as_deref().ok_or_else(|| {
        state
            .reference_error
            .clone()
            .unwrap_or_else(|| "Public reference database unavailable".into())
    })?;
    crate::coverage::sync::import_catalogue_file(database, &source_id, std::path::Path::new(&path))
}

#[tauri::command]
pub async fn fetch_dataset(
    dataset_id: String,
    resource_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<crate::coverage::DatasetFetchOutcome, String> {
    state.require_primary_workspace()?;
    let database = state.reference.as_deref().ok_or_else(|| {
        state
            .reference_error
            .clone()
            .unwrap_or_else(|| "Public reference database unavailable".into())
    })?;
    let http = state.reference_http.as_deref().ok_or_else(|| {
        state
            .reference_http_error
            .clone()
            .unwrap_or_else(|| "Public HTTP client unavailable".into())
    })?;
    crate::coverage::fetch::fetch_dataset(
        database,
        http,
        &dataset_id,
        resource_id.as_deref(),
        crate::opendata::offline(database)?,
    )
    .await
}

#[tauri::command]
pub fn import_dataset_file(
    dataset_id: String,
    resource_id: Option<String>,
    path: String,
    state: State<'_, AppState>,
) -> Result<crate::coverage::DatasetFetchOutcome, String> {
    state.require_primary_workspace()?;
    let database = state.reference.as_deref().ok_or_else(|| {
        state
            .reference_error
            .clone()
            .unwrap_or_else(|| "Public reference database unavailable".into())
    })?;
    crate::coverage::fetch::import_dataset_file(
        database,
        &dataset_id,
        resource_id.as_deref(),
        std::path::Path::new(&path),
    )
}

#[tauri::command]
pub fn dataset_answer(
    dataset_id: String,
    state: State<'_, AppState>,
) -> Result<crate::coverage::DatasetAnswer, String> {
    let database = state.reference.as_deref().ok_or_else(|| {
        state
            .reference_error
            .clone()
            .unwrap_or_else(|| "Public reference database unavailable".into())
    })?;
    crate::coverage::fetch::answer(database, &dataset_id)
}

#[tauri::command]
pub fn pin_dataset(dataset_id: String, state: State<'_, AppState>) -> Result<(), String> {
    let database = state.reference.as_deref().ok_or_else(|| {
        state
            .reference_error
            .clone()
            .unwrap_or_else(|| "Public reference database unavailable".into())
    })?;
    crate::coverage::fetch::pin(database, &dataset_id)
}

#[tauri::command]
pub fn export_dataset_appendix(
    dataset_id: String,
    path: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.require_primary_workspace()?;
    let database = state.reference.as_deref().ok_or_else(|| {
        state
            .reference_error
            .clone()
            .unwrap_or_else(|| "Public reference database unavailable".into())
    })?;
    crate::coverage::fetch::export_appendix(database, &dataset_id, std::path::Path::new(&path))
}

#[tauri::command]
pub fn rebuild_dataset_lineage(state: State<'_, AppState>) -> Result<usize, String> {
    let database = state.reference.as_deref().ok_or_else(|| {
        state
            .reference_error
            .clone()
            .unwrap_or_else(|| "Public reference database unavailable".into())
    })?;
    crate::coverage::lineage::build_candidates(database)?;
    crate::coverage::lineage::compare_values(database)
}

#[tauri::command]
pub fn dataset_links(
    state: State<'_, AppState>,
) -> Result<Vec<crate::coverage::DatasetLink>, String> {
    let database = state.reference.as_deref().ok_or_else(|| {
        state
            .reference_error
            .clone()
            .unwrap_or_else(|| "Public reference database unavailable".into())
    })?;
    crate::coverage::lineage::links(database)
}

#[tauri::command]
pub fn promotion_queue(
    state: State<'_, AppState>,
) -> Result<Vec<crate::coverage::PromotionCandidate>, String> {
    let database = state.reference.as_deref().ok_or_else(|| {
        state
            .reference_error
            .clone()
            .unwrap_or_else(|| "Public reference database unavailable".into())
    })?;
    crate::coverage::promotion::list(database)
}

#[tauri::command]
pub fn export_promotion_queue(state: State<'_, AppState>) -> Result<String, String> {
    let database = state.reference.as_deref().ok_or_else(|| {
        state
            .reference_error
            .clone()
            .unwrap_or_else(|| "Public reference database unavailable".into())
    })?;
    crate::coverage::promotion::export_json(database)
}

#[tauri::command]
pub fn enforcement_history(
    names: Vec<String>,
    state: State<'_, AppState>,
) -> Result<Vec<crate::runtime::public_detectors::EnforcementMatch>, String> {
    let database = state.reference.as_deref().ok_or_else(|| {
        state
            .reference_error
            .clone()
            .unwrap_or_else(|| "Public reference database unavailable".into())
    })?;
    crate::runtime::public_detectors::enforcement_history(database, &names)
}

#[tauri::command]
pub fn suggest_dataset_mapping(
    dataset_id: String,
    note: Option<String>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let database = state.reference.as_deref().ok_or_else(|| {
        state
            .reference_error
            .clone()
            .unwrap_or_else(|| "Public reference database unavailable".into())
    })?;
    crate::coverage::promotion::suggest(database, &dataset_id, note.as_deref())
}

#[tauri::command]
pub async fn refresh_packs(
    app: AppHandle,
    source_id: Option<String>,
    request_id: Option<Uuid>,
    state: State<'_, AppState>,
) -> Result<crate::opendata::packs::sync::PackSyncSummary, String> {
    let request = manual_refresh::Request::begin(request_id)?;
    state.require_primary_workspace()?;
    let database = state.reference.as_deref().ok_or_else(|| {
        state
            .reference_error
            .clone()
            .unwrap_or_else(|| "Public reference database unavailable".into())
    })?;
    let http = state.reference_http.as_deref().ok_or_else(|| {
        state
            .reference_http_error
            .clone()
            .unwrap_or_else(|| "Public HTTP client unavailable".into())
    })?;
    if crate::opendata::offline(database)? {
        return Err("Public data is offline. Turn off offline mode before refreshing.".into());
    }
    let summary = crate::opendata::packs::sync::refresh(
        Some(&app),
        database,
        http,
        source_id.as_deref(),
        true,
        &request.cancel,
    )
    .await?;
    crate::runtime::follow_ups::bump_data_epoch(&state.database)?;
    request.finish(Ok(summary))
}

#[tauri::command]
pub fn import_pack_file(
    source_id: String,
    dataset_id: Option<String>,
    path: String,
    state: State<'_, AppState>,
) -> Result<crate::opendata::packs::sync::PackSyncOutcome, String> {
    state.require_primary_workspace()?;
    let database = state.reference.as_deref().ok_or_else(|| {
        state
            .reference_error
            .clone()
            .unwrap_or_else(|| "Public reference database unavailable".into())
    })?;
    let path = std::path::Path::new(&path);
    if !path.is_file() {
        return Err("The selected import is not a file".into());
    }
    let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
    if bytes.is_empty() || bytes.len() > 32 * 1024 * 1024 {
        return Err("Imported Saudi data files must be between 1 byte and 32 MB".into());
    }
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("The imported file name is invalid")?;
    let sha256 = hex::encode(sha2::Sha256::digest(&bytes));
    let content_type = match path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("xml") => "application/xml",
        Some("json") => "application/json",
        Some("xlsx") => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        Some("pdf") => "application/pdf",
        _ => "application/octet-stream",
    };
    database.with_connection(|connection| connection.execute(
        "INSERT OR IGNORE INTO opendata_snapshots(sha256,connector_id,url,status,content_type,byte_len,payload,retrieved_at,origin)
         VALUES(?1,?2,?3,NULL,?4,?5,?6,unixepoch(),'user_import')",
        rusqlite::params![sha256,source_id,format!("user-import://{}", file_name.replace(' ', "%20")),content_type,bytes.len() as i64,bytes],
    ).map(|_| ())).map_err(|error| error.to_string())?;

    let (inserted, revisions, version, tier, publisher_as_of) = match source_id.as_str() {
        "nsdp_sdmx" => {
            let manifest = crate::opendata::packs::manifest::nsdp()?;
            let file = manifest
                .files
                .iter()
                .find(|file| file.name.eq_ignore_ascii_case(file_name))
                .ok_or_else(|| format!("{file_name} is not one of the 24 NSDP manifest files"))?;
            let parsed = crate::opendata::connectors::saudi::nsdp::parse(
                &bytes,
                &sha256,
                file,
                &manifest.cadence,
                &manifest.grace,
            )?;
            let publisher_as_of = parsed.publisher_as_of.clone();
            let (inserted, revisions) = crate::opendata::packs::store::persist(
                database,
                &manifest.id,
                &manifest.manifest_version,
                manifest.tier,
                parsed.publisher_as_of.as_deref(),
                &parsed.series,
                &parsed.observations,
            )?;
            (
                inserted,
                revisions,
                manifest.manifest_version,
                manifest.tier,
                publisher_as_of,
            )
        }
        "datasaudi" => {
            let manifest = crate::opendata::packs::manifest::datasaudi()?;
            let stem = path
                .file_stem()
                .and_then(|name| name.to_str())
                .unwrap_or_default();
            let query = dataset_id
                .as_deref()
                .and_then(|id| manifest.queries.iter().find(|query| query.cube == id))
                .or_else(|| {
                    manifest
                        .queries
                        .iter()
                        .find(|query| stem.contains(&query.cube))
                })
                .ok_or_else(|| {
                    "Choose a curated DataSaudi cube or name the JSON file after its cube"
                        .to_owned()
                })?;
            let parsed = crate::opendata::connectors::saudi::datasaudi::parse(
                &bytes, &sha256, &manifest, query,
            )?;
            let publisher_as_of = parsed.publisher_as_of.clone();
            let (inserted, revisions) = crate::opendata::packs::store::persist(
                database,
                &manifest.id,
                &manifest.manifest_version,
                manifest.tier,
                parsed.publisher_as_of.as_deref(),
                &parsed.series,
                &parsed.observations,
            )?;
            (
                inserted,
                revisions,
                manifest.manifest_version,
                manifest.tier,
                publisher_as_of,
            )
        }
        "cma_open_data" => {
            use std::collections::{BTreeMap, BTreeSet};

            let manifest = crate::opendata::packs::manifest::cma()?;
            let max_bytes = manifest
                .workbooks
                .iter()
                .map(|workbook| workbook.max_bytes)
                .max()
                .unwrap_or(10 * 1024 * 1024);
            if bytes.len() > max_bytes {
                return Err(format!(
                    "CMA workbook exceeds the {max_bytes}-byte manifest limit"
                ));
            }
            let mut series = Vec::new();
            let mut observations = Vec::new();
            let mut publisher_as_of = None::<String>;
            let mut parsed_sheets = 0usize;
            for workbook in &manifest.workbooks {
                for recipe in &workbook.recipes {
                    let parsed =
                        match crate::opendata::connectors::saudi::cma_xlsx::parse(&bytes, recipe) {
                            Ok(value) => value,
                            Err(error) if error.contains("Cannot find sheet") => continue,
                            Err(error) => {
                                return Err(format!(
                                    "{} · {}: {error}",
                                    workbook.title, recipe.sheet
                                ));
                            }
                        };
                    parsed_sheets += 1;
                    let mut groups = BTreeMap::<
                        (Option<String>, Option<String>),
                        Vec<crate::opendata::connectors::saudi::cma_xlsx::CmaObservation>,
                    >::new();
                    for observation in parsed {
                        groups
                            .entry((observation.label_en.clone(), observation.label_ar.clone()))
                            .or_default()
                            .push(observation);
                    }
                    let aggregate_labels = groups
                        .keys()
                        .filter(|(label_en, label_ar)| {
                            let label = format!(
                                "{} {}",
                                label_en.as_deref().unwrap_or_default(),
                                label_ar.as_deref().unwrap_or_default()
                            );
                            let normalized = crate::concepts::lexicon::normalize(&label);
                            normalized.split_whitespace().any(|token| {
                                matches!(token, "total" | "tasi" | "اجمالي" | "الاجمالي" | "تاسي")
                            })
                        })
                        .cloned()
                        .collect::<Vec<_>>();
                    let single_group = groups.len() == 1;
                    for (group_index, ((label_en, label_ar), rows)) in
                        groups.into_iter().enumerate()
                    {
                        let is_primary = single_group
                            || (aggregate_labels.len() == 1
                                && aggregate_labels[0] == (label_en.clone(), label_ar.clone()));
                        let suffix = label_en
                            .as_deref()
                            .or(label_ar.as_deref())
                            .map(cma_series_slug)
                            .filter(|value| !value.is_empty())
                            .unwrap_or_else(|| format!("row_{}", group_index + 1));
                        let series_id = if is_primary {
                            recipe.series_id.clone()
                        } else {
                            format!("{}:{suffix}", recipe.series_id)
                        };
                        let frequency = if rows.iter().any(|row| row.period.contains("-Q")) {
                            "Q"
                        } else if rows.iter().any(|row| row.period.contains("-H")) {
                            "H"
                        } else {
                            "A"
                        };
                        let notes = rows
                            .iter()
                            .filter_map(|row| row.note.clone())
                            .collect::<BTreeSet<_>>()
                            .into_iter()
                            .collect::<Vec<_>>();
                        series.push(crate::opendata::packs::store::SeriesInput {
                            series_id: series_id.clone(),
                            source_id: "cma_open_data".into(),
                            label_en: label_en.clone().unwrap_or_else(|| recipe.sheet.clone()),
                            label_ar: label_ar.clone(),
                            freq: frequency.into(),
                            value_kind: recipe.value_kind.clone(),
                            unit: Some(recipe.unit.clone()),
                            scale: recipe.scale,
                            base_period: None,
                            display_precision: if recipe.value_kind == "amount" { 0 } else { 2 },
                            publisher: manifest.source.clone(),
                            publisher_ar: Some("هيئة السوق المالية".into()),
                            aggregator: None,
                            publisher_link: Some(manifest.listing_url.clone()),
                            facets_json: serde_json::json!({
                                "labelEn": label_en,
                                "labelAr": label_ar,
                            })
                            .to_string(),
                            notes_json: serde_json::to_string(&notes)
                                .unwrap_or_else(|_| "[]".into()),
                            cadence: "P3M".into(),
                            grace: "P45D".into(),
                        });
                        for row in rows {
                            if publisher_as_of
                                .as_ref()
                                .is_none_or(|period| period < &row.period)
                            {
                                publisher_as_of = Some(row.period.clone());
                            }
                            observations.push(crate::opendata::packs::store::ObservationInput {
                                series_id: series_id.clone(),
                                period: row.period.clone(),
                                value: row.value,
                                snapshot_sha256: sha256.clone(),
                                locator: format!("{} / {} / {}", recipe.sheet, suffix, row.period),
                            });
                        }
                    }
                }
            }
            if parsed_sheets == 0 {
                return Err("The selected workbook contains none of the curated CMA sheets".into());
            }
            let (inserted, revisions) = crate::opendata::packs::store::persist(
                database,
                "cma_open_data",
                &manifest.manifest_version,
                manifest.tier,
                publisher_as_of.as_deref(),
                &series,
                &observations,
            )?;
            (
                inserted,
                revisions,
                manifest.manifest_version,
                manifest.tier,
                publisher_as_of,
            )
        }
        _ => return Err(format!("Imports for {source_id} are not available yet")),
    };
    crate::opendata::packs::store::mark_source(
        database,
        &source_id,
        &version,
        tier,
        crate::opendata::packs::PackSourceStatus::Ready,
        publisher_as_of.as_deref(),
        Some(&format!("Imported {file_name}")),
    )?;
    crate::opendata::packs::sync::rebuild(database)?;
    crate::coverage::sync::seed_prepared(database)?;
    crate::runtime::follow_ups::bump_data_epoch(&state.database)?;
    Ok(crate::opendata::packs::sync::PackSyncOutcome {
        source_id,
        status: crate::opendata::packs::PackSourceStatus::Ready,
        files_or_queries: 1,
        observations_added: inserted as u32,
        revisions: revisions as u32,
        failures: Vec::new(),
    })
}

fn cma_series_slug(label: &str) -> String {
    label
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect::<String>()
        .split('_')
        .filter(|part| !part.is_empty())
        .take(12)
        .collect::<Vec<_>>()
        .join("_")
}

#[tauri::command]
pub fn concept_catalogue() -> Vec<crate::concepts::ConceptSummary> {
    crate::concepts::summaries()
}

#[tauri::command]
pub fn library_search(
    query: String,
    filter: Option<crate::library::LibraryFilter>,
    k: Option<u8>,
    state: State<'_, AppState>,
) -> Result<Vec<crate::library::LibraryPassage>, String> {
    let database = state.reference.as_deref().ok_or_else(|| {
        state
            .reference_error
            .clone()
            .unwrap_or_else(|| "Public reference database unavailable".into())
    })?;
    crate::library::search::search(
        database,
        &query,
        &filter.unwrap_or_default(),
        k.unwrap_or(8),
    )
}

#[tauri::command]
pub fn import_library_pdf(
    file_name: String,
    bytes: Vec<u8>,
    page_count: u32,
    chunks: Vec<crate::runtime::pdf::PdfTextChunk>,
    doc_type: Option<String>,
    issuer: Option<String>,
    language: Option<String>,
    state: State<'_, AppState>,
) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    if bytes.is_empty() || bytes.len() > 32 * 1024 * 1024 || !bytes.starts_with(b"%PDF-") {
        return Err("Government-library import must be a PDF no larger than 32 MB".into());
    }
    if page_count == 0
        || chunks.is_empty()
        || chunks
            .iter()
            .any(|chunk| chunk.page == 0 || chunk.page > page_count || chunk.text.len() > 1_000_000)
    {
        return Err("Government-library PDF text is invalid".into());
    }
    let database = state.reference.as_deref().ok_or_else(|| {
        state
            .reference_error
            .clone()
            .unwrap_or_else(|| "Public reference database unavailable".into())
    })?;
    let digest = hex::encode(Sha256::digest(&bytes));
    let title = file_name
        .trim_end_matches(|character| matches!(character, '.' | 'p' | 'd' | 'f' | 'P' | 'D' | 'F'))
        .replace(['_', '-'], " ")
        .trim()
        .to_owned();
    let inferred_law = file_name.to_ascii_lowercase().contains("law") || file_name.contains("نظام");
    let doc_type = doc_type.unwrap_or_else(|| {
        if inferred_law {
            "law".into()
        } else {
            "government_report".into()
        }
    });
    let issuer = issuer.unwrap_or_else(|| {
        if inferred_law {
            "Bureau of Experts at the Council of Ministers".into()
        } else {
            "Saudi government".into()
        }
    });
    let language = language.unwrap_or_else(|| {
        if chunks
            .iter()
            .any(|chunk| crate::concepts::lexicon::is_arabic(&chunk.text))
        {
            "ar".into()
        } else {
            "en".into()
        }
    });
    let document_id = format!(
        "library:{}:{}",
        file_name
            .chars()
            .filter(|character| character.is_ascii_alphanumeric())
            .take(32)
            .collect::<String>()
            .to_ascii_lowercase(),
        &digest[..16]
    );
    let now = chrono::Utc::now().timestamp();
    database.with_connection(|connection|{
        let transaction=connection.transaction()?;
        transaction.execute("INSERT OR IGNORE INTO opendata_snapshots(sha256,connector_id,url,status,content_type,byte_len,payload,retrieved_at,origin) VALUES(?1,'saudi_documents',?2,NULL,'application/pdf',?3,?4,?5,'user_import')",rusqlite::params![digest,format!("user-import://{file_name}"),bytes.len() as i64,bytes,now])?;
        transaction.execute("INSERT OR IGNORE INTO library_meta(document_id,pack_id,doc_type,issuer,period,language,url,sha256,version_date) VALUES(?1,'saudi_documents',?2,?3,NULL,?4,?5,?6,?7)",rusqlite::params![document_id,doc_type,issuer,language,format!("user-import://{file_name}"),digest,chrono::Utc::now().date_naive().to_string()])?;
        for (index,chunk) in chunks.iter().enumerate(){
            let anchor=crate::library::anchors::detect(&chunk.text,chunk.page);
            if let Some(anchor)=&anchor { transaction.execute("INSERT OR IGNORE INTO library_anchors(document_id,kind,label,page,bbox,ord) VALUES(?1,?2,?3,?4,?5,?6)",rusqlite::params![document_id,anchor.kind,anchor.label,anchor.page,serde_json::to_string(&chunk.bbox).ok(),anchor.ordinal])?; }
            transaction.execute("INSERT OR IGNORE INTO library_passages(document_id,ordinal,text,page,bbox,anchor_kind,anchor_label,snapshot_sha256) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",rusqlite::params![document_id,index as i64,chunk.text,chunk.page,serde_json::to_string(&chunk.bbox).ok(),anchor.as_ref().map(|value|value.kind.as_str()),anchor.as_ref().map(|value|value.label.as_str()),digest])?;
        }
        transaction.commit()
    }).map_err(|error|error.to_string())?;
    crate::opendata::packs::store::mark_source(
        database,
        "saudi_documents",
        "1",
        crate::opendata::packs::manifest::SourceTier::A,
        crate::opendata::packs::store::PackSourceStatus::Ready,
        None,
        Some(&format!("Imported {title}")),
    )?;
    Ok(document_id)
}

#[tauri::command]
pub fn import_register_html(
    registry_id: String,
    path: String,
    state: State<'_, AppState>,
) -> Result<u32, String> {
    use sha2::{Digest, Sha256};
    let allowed = [
        "cma_registered_accounting_firms",
        "sama_licensed_banks",
        "sama_licensed_finance_companies",
        "sama_licensed_payment_providers",
    ];
    if !allowed.contains(&registry_id.as_str()) {
        return Err("Unknown Saudi register".into());
    }
    let bytes =
        std::fs::read(&path).map_err(|error| format!("Could not read register file: {error}"))?;
    if bytes.is_empty() || bytes.len() > 10 * 1024 * 1024 {
        return Err("Register import must be between 1 byte and 10 MB".into());
    }
    let database = state.reference.as_deref().ok_or_else(|| {
        state
            .reference_error
            .clone()
            .unwrap_or_else(|| "Public reference database unavailable".into())
    })?;
    let digest = hex::encode(Sha256::digest(&bytes));
    let now = chrono::Utc::now().timestamp();
    database.with_connection(|connection|connection.execute("INSERT OR IGNORE INTO opendata_snapshots(sha256,connector_id,url,status,content_type,byte_len,payload,retrieved_at,origin) VALUES(?1,'saudi_registers',?2,NULL,'text/html',?3,?4,?5,'user_import')",rusqlite::params![digest,format!("user-import://{registry_id}"),bytes.len() as i64,bytes,now]).map(|_|())).map_err(|error|error.to_string())?;
    let category = match registry_id.as_str() {
        "sama_licensed_banks" => "bank",
        "sama_licensed_payment_providers" => "payment",
        _ => "finance",
    };
    let entries = if registry_id == "cma_registered_accounting_firms" {
        crate::opendata::connectors::saudi::register_html::parse_table(&bytes)?
    } else {
        crate::opendata::connectors::saudi::register_html::parse_list(&bytes, category)?
    };
    let inserted = crate::opendata::connectors::saudi::register_html::persist(
        database,
        &registry_id,
        &digest,
        &entries,
    )?;
    crate::opendata::packs::store::mark_source(
        database,
        "saudi_registers",
        "1",
        crate::opendata::packs::manifest::SourceTier::A,
        crate::opendata::packs::store::PackSourceStatus::Ready,
        None,
        Some(&format!("Imported {registry_id}")),
    )?;
    Ok(inserted as u32)
}

#[tauri::command]
pub fn run_playbook(
    playbook_id: String,
    concept_id: Option<String>,
    window: Option<u32>,
    arabic: Option<bool>,
    state: State<'_, AppState>,
) -> Result<crate::playbooks::run::PlaybookResult, String> {
    let database = state.reference.as_deref().ok_or_else(|| {
        state
            .reference_error
            .clone()
            .unwrap_or_else(|| "Public reference database unavailable".into())
    })?;
    let arabic = arabic.unwrap_or(false);
    let bound = match playbook_id.as_str() {
        "concept_answer" => crate::playbooks::bind::concept_answer(
            concept_id
                .as_deref()
                .ok_or("concept_answer requires conceptId")?,
            window,
            arabic,
        )?,
        "macro_snapshot" => crate::playbooks::bind::macro_snapshot(arabic),
        _ => crate::playbooks::bind::playbook(&playbook_id, concept_id.as_deref(), window, arabic)?,
    };
    crate::playbooks::run::execute(database, &bound)
}

#[tauri::command]
pub fn set_thread_pinned(
    thread_id: Uuid,
    pinned: bool,
    state: State<'_, AppState>,
) -> Result<ThreadSummary, String> {
    threads::set_pinned(&state.database, thread_id, pinned).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn get_thread_context(
    thread_id: Uuid,
    state: State<'_, AppState>,
) -> Result<ThreadContextView, String> {
    crate::runtime::thread_state::view(&state.database, thread_id)
}

#[tauri::command]
pub fn set_thread_context_pins(
    thread_id: Uuid,
    pins: SubjectState,
    state: State<'_, AppState>,
) -> Result<ThreadContextView, String> {
    crate::runtime::thread_state::set_pins(&state.database, thread_id, pins)
}

#[tauri::command]
pub fn get_message_context(
    message_id: Uuid,
    state: State<'_, AppState>,
) -> Result<MessageContextDetails, String> {
    crate::runtime::thread_state::message_details(&state.database, message_id)
}

#[tauri::command]
pub fn list_thread_messages(
    thread_id: Uuid,
    state: State<'_, AppState>,
) -> Result<Vec<ThreadMessage>, String> {
    threads::messages(&state.database, thread_id).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn plan_follow_ups(
    thread_id: Uuid,
    anchor: FollowUpAnchor,
    state: State<'_, AppState>,
) -> Result<Vec<FollowUp>, String> {
    crate::runtime::follow_ups::plan_and_store(&state.database, Some(thread_id), &anchor)
}

#[tauri::command]
pub async fn run_follow_up(
    app: AppHandle,
    thread_id: Uuid,
    follow_up_id: String,
    state: State<'_, AppState>,
) -> Result<ActionOutcome, String> {
    crate::runtime::follow_ups::record_event(
        &state.database,
        &follow_up_id,
        Some(thread_id),
        FollowUpEvent::Clicked,
    )?;
    let (follow_up, action) =
        crate::runtime::follow_ups::resolve(&state.database, thread_id, &follow_up_id)?;
    match action {
        FollowUpAction::Ask { text, frame: _ } => {
            let database = state.database.clone();
            let message_id = Uuid::new_v4();
            let mut turn =
                send_thread_message(app, thread_id, Some(message_id), text, false, state).await?;
            threads::mark_suggested_display(&database, message_id, &follow_up.label)
                .map_err(|error| error.to_string())?;
            turn.user.via_follow_up = true;
            turn.user.content = follow_up.label;
            Ok(ActionOutcome::Turn {
                turn: Box::new(turn),
            })
        }
        FollowUpAction::Open { surface } => Ok(ActionOutcome::Navigate { surface }),
        FollowUpAction::Next { action } => Ok(ActionOutcome::Next { action }),
        FollowUpAction::FetchDataset { dataset_id } => {
            state.require_primary_workspace()?;
            let database = state.reference.as_deref().ok_or_else(|| {
                state
                    .reference_error
                    .clone()
                    .unwrap_or_else(|| "Public reference database unavailable".into())
            })?;
            let http = state.reference_http.as_deref().ok_or_else(|| {
                state
                    .reference_http_error
                    .clone()
                    .unwrap_or_else(|| "Public HTTP client unavailable".into())
            })?;
            let outcome = crate::coverage::fetch::fetch_dataset(
                database,
                http,
                &dataset_id,
                None,
                crate::opendata::offline(database)?,
            )
            .await?;
            Ok(ActionOutcome::DatasetFetched { outcome })
        }
        FollowUpAction::Terminal { command } => {
            threads::append_suggested_message(&state.database, thread_id, &follow_up.label)
                .map_err(|error| error.to_string())?;
            let block = terminal::execute_and_persist(
                &state.database,
                thread_id,
                &follow_up.label,
                &command,
            )
            .map_err(|error| error.to_string())?;
            Ok(ActionOutcome::Terminal { block })
        }
        FollowUpAction::RunSkill {
            skill_id,
            request,
            params,
        } => {
            threads::append_suggested_message(&state.database, thread_id, &follow_up.label)
                .map_err(|error| error.to_string())?;
            let mut plan =
                crate::skills::plan::plan(&state.database, thread_id, &skill_id, &request)
                    .map_err(|error| error.to_string())?;
            plan.parameters = params;
            Ok(ActionOutcome::PlanToConfirm { plan })
        }
        FollowUpAction::ComposeDocument {
            template,
            scope,
            formats,
        } => {
            threads::append_suggested_message(&state.database, thread_id, &follow_up.label)
                .map_err(|error| error.to_string())?;
            let app_data_dir = crate::workspace::root()
                .map_err(|error| error.to_string())?;
            let source = match scope {
                crate::contracts::DocumentScope::Artifact { artifact_id } => {
                    crate::skills::store::get(&state.database, artifact_id)
                        .map_err(|error| error.to_string())?
                }
                crate::contracts::DocumentScope::TerminalBlock { block_id } => {
                    persist_terminal_document_source(
                        &state.database,
                        &app_data_dir,
                        thread_id,
                        block_id,
                    )?
                }
                _ => {
                    persist_thread_document_source(&state.database, &app_data_dir, thread_id, None)?
                }
            };
            let mut options = crate::documents::compose::default_options(template);
            if state.database.active_workspace() == WorkspaceId::Sample {
                options.sample = true;
                options.classification = "SAMPLE — FICTIONAL DATA".into();
            }
            let depth = options.depth;
            let request = DocumentRequest {
                template,
                scope: crate::contracts::DocumentScope::Artifact {
                    artifact_id: source.id,
                },
                depth,
                formats,
                options,
                improve_wording: false,
                target_node_id: None,
            };
            let result = crate::documents::job::execute_deterministic(
                &state.database,
                &app_data_dir,
                &source,
                &request,
            )
            .map_err(|error| error.to_string())?;
            Ok(ActionOutcome::Artifacts {
                artifacts: result.artifacts,
            })
        }
        FollowUpAction::ReviseDocument {
            artifact_id,
            change,
        } => {
            threads::append_suggested_message(&state.database, thread_id, &follow_up.label)
                .map_err(|error| error.to_string())?;
            let app_data_dir = crate::workspace::root()
                .map_err(|error| error.to_string())?;
            let previous = crate::skills::store::get(&state.database, artifact_id)
                .map_err(|error| error.to_string())?;
            let composed = crate::skills::store::composition(&app_data_dir, &previous)
                .map_err(|error| error.to_string())?
                .ok_or_else(|| "this artifact is not a composed document".to_owned())?;
            let artifact = if let DocumentChange::EnrichWording { node_id } = &change {
                if state.inference.status().state != crate::llm::preflight::InferenceState::Ready {
                    return Err("Wording enrichment needs a configured, ready model.".into());
                }
                let job = crate::documents::job::begin_enrichment(
                    &state.database,
                    &previous,
                    &composed,
                    node_id.clone(),
                )
                .map_err(|error| error.to_string())?;
                spawn_document_enrichment(
                    app.clone(),
                    state.database.clone(),
                    app_data_dir,
                    state.inference.clone(),
                    state.document_cancellations.clone(),
                    job.id,
                );
                previous
            } else {
                crate::skills::execute::revise_document(
                    &state.database,
                    &app_data_dir,
                    &previous,
                    &composed,
                    change,
                )
                .map_err(|error| error.to_string())?
            };
            Ok(ActionOutcome::Artifacts {
                artifacts: vec![artifact],
            })
        }
        FollowUpAction::Retry { message_id, mode } => {
            let turn =
                retry_thread_message_with_mode(app, thread_id, message_id, mode, state).await?;
            Ok(ActionOutcome::Turn {
                turn: Box::new(turn),
            })
        }
        FollowUpAction::Surveillance {
            step: SurveillanceAction::Preflight,
        } => {
            state.require_portfolio()?;
            let run = preflight::run_for_thread(&state.database, thread_id)
                .map_err(|error| error.to_string())?;
            Ok(ActionOutcome::Run { run })
        }
        FollowUpAction::Surveillance {
            step: SurveillanceAction::Detect,
        } => {
            state.require_portfolio()?;
            let run = match preflight::latest_for_thread(&state.database, thread_id)
                .map_err(|error| error.to_string())?
            {
                Some(run) => run,
                None => preflight::run_for_thread(&state.database, thread_id)
                    .map_err(|error| error.to_string())?,
            };
            let run = run_detection(app, run.id, state).await?;
            Ok(ActionOutcome::Run { run })
        }
        FollowUpAction::Surveillance {
            step: SurveillanceAction::Review,
        } => {
            let run = preflight::latest_for_thread(&state.database, thread_id)
                .map_err(|error| error.to_string())?
                .ok_or_else(|| {
                    "Run the local preflight before reviewing surveillance.".to_owned()
                })?;
            Ok(ActionOutcome::Run { run })
        }
        FollowUpAction::Surveillance {
            step: SurveillanceAction::Export,
        } => Ok(ActionOutcome::Navigate {
            surface: crate::contracts::Surface::CreateReport { entity_id: None },
        }),
        FollowUpAction::Surveillance {
            step: SurveillanceAction::Replay,
        } => {
            state.require_portfolio()?;
            let run = preflight::latest_for_thread(&state.database, thread_id)
                .map_err(|error| error.to_string())?
                .ok_or_else(|| "There is no surveillance run to replay yet.".to_owned())?;
            let run = crate::runtime::run::replay_pinned(&state.database, run.id)
                .map_err(|error| error.to_string())?;
            Ok(ActionOutcome::Run { run })
        }
    }
}

#[tauri::command]
pub fn record_follow_up_event(
    thread_id: Option<Uuid>,
    follow_up_id: String,
    event: FollowUpEvent,
    state: State<'_, AppState>,
) -> Result<(), String> {
    crate::runtime::follow_ups::record_event(&state.database, &follow_up_id, thread_id, event)
}

#[tauri::command]
pub fn list_skills() -> Vec<crate::contracts::SkillManifest> {
    crate::skills::list()
}

#[tauri::command]
pub async fn select_skill(
    thread_id: Uuid,
    request: String,
    state: State<'_, AppState>,
) -> Result<SkillSelection, String> {
    if threads::get(&state.database, thread_id)
        .map_err(|error| error.to_string())?
        .is_none()
    {
        return Err("thread was not found".into());
    }
    let cancellation = tokio_util::sync::CancellationToken::new();
    Ok(crate::skills::select::select_with_inference(
        &state.database,
        &state.inference,
        Some(thread_id),
        &request,
        &cancellation,
    )
    .await)
}

#[tauri::command]
pub async fn plan_skill(
    thread_id: Uuid,
    skill_id: String,
    request: String,
    state: State<'_, AppState>,
) -> Result<SkillPlan, String> {
    let cancellation = tokio_util::sync::CancellationToken::new();
    crate::skills::plan::plan_with_inference(
        &state.database,
        &state.inference,
        thread_id,
        &skill_id,
        &request,
        &cancellation,
    )
    .await
    .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn execute_skill(
    app: AppHandle,
    thread_id: Uuid,
    plan: SkillPlan,
    message_id: Option<Uuid>,
    state: State<'_, AppState>,
) -> Result<Vec<Artifact>, String> {
    let app_data_dir = crate::workspace::root()
        .map_err(|error| error.to_string())?;
    let cancellation = tokio_util::sync::CancellationToken::new();
    let mut created = crate::skills::execute::execute_with_inference(
        &state.database,
        &app_data_dir,
        &state.inference,
        thread_id,
        &plan,
        message_id,
        &cancellation,
    )
    .await
    .map_err(|error| error.to_string())?;
    if created.is_empty() {
        return Ok(created);
    }
    let owner_message_id = if let Some(message_id) = message_id {
        message_id
    } else {
        let dataset = &created[0].dataset;
        let grounding = GroundedAnswer {
            claims: Vec::new(),
            cards: dataset.provenance.clone(),
            charts: dataset.charts.clone(),
            unsupported: dataset
                .gaps
                .iter()
                .map(|gap| format!("{}: {}", gap.key, gap.reason))
                .collect(),
            coverage: GroundingCoverage {
                cards_offered: dataset.provenance.len() as u32,
                cards_cited: dataset.provenance.len() as u32,
                ..GroundingCoverage::default()
            },
        };
        threads::append_grounded_message(
            &state.database,
            thread_id,
            &format!("## Skill completed\n\n{}", plan.summary),
            &grounding,
        )
        .map_err(|error| error.to_string())?
        .id
    };
    state
        .database
        .with_connection(|connection| {
            let transaction = connection.transaction()?;
            for artifact in &created {
                transaction.execute(
                    "UPDATE artifacts SET message_id = ?2 WHERE id = ?1 AND thread_id = ?3",
                    rusqlite::params![
                        artifact.id.to_string(),
                        owner_message_id.to_string(),
                        thread_id.to_string()
                    ],
                )?;
            }
            transaction.commit()
        })
        .map_err(|error| error.to_string())?;
    for artifact in &mut created {
        artifact.message_id = Some(owner_message_id);
    }
    Ok(created)
}

#[tauri::command]
pub fn list_artifacts(
    thread_id: Uuid,
    state: State<'_, AppState>,
) -> Result<Vec<ArtifactSummary>, String> {
    crate::skills::store::list(&state.database, thread_id).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn get_artifact(artifact_id: Uuid, state: State<'_, AppState>) -> Result<Artifact, String> {
    crate::skills::store::get(&state.database, artifact_id).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn get_document_info(
    app: AppHandle,
    artifact_id: Uuid,
    state: State<'_, AppState>,
) -> Result<Option<DocumentArtifactInfo>, String> {
    let artifact = crate::skills::store::get(&state.database, artifact_id)
        .map_err(|error| error.to_string())?;
    let app_data_dir = crate::workspace::root()
        .map_err(|error| error.to_string())?;
    let Some(composed) = crate::skills::store::composition(&app_data_dir, &artifact)
        .map_err(|error| error.to_string())?
    else {
        return Ok(None);
    };
    build_document_info(&state.database, &app_data_dir, &artifact, &composed).map(Some)
}

#[tauri::command]
pub fn document_paragraph_diff(
    app: AppHandle,
    from_artifact_id: Uuid,
    to_artifact_id: Uuid,
    state: State<'_, AppState>,
) -> Result<DocumentParagraphDiff, String> {
    let versions = crate::skills::store::document_versions(&state.database, from_artifact_id)
        .map_err(|error| error.to_string())?;
    if !versions
        .iter()
        .any(|version| version.artifact_id == to_artifact_id)
    {
        return Err("document versions must belong to the same immutable history".into());
    }
    let app_data_dir = crate::workspace::root()
        .map_err(|error| error.to_string())?;
    let from_artifact = crate::skills::store::get(&state.database, from_artifact_id)
        .map_err(|error| error.to_string())?;
    let to_artifact = crate::skills::store::get(&state.database, to_artifact_id)
        .map_err(|error| error.to_string())?;
    let from = crate::skills::store::composition(&app_data_dir, &from_artifact)
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "the earlier artifact has no document composition".to_owned())?;
    let to = crate::skills::store::composition(&app_data_dir, &to_artifact)
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "the later artifact has no document composition".to_owned())?;
    let before = from
        .slots
        .iter()
        .filter_map(|slot| {
            slot.final_slot
                .as_ref()
                .map(|value| (slot.id.as_str(), (&slot.section, slot_text(value))))
        })
        .collect::<std::collections::BTreeMap<_, _>>();
    let changes = to
        .slots
        .iter()
        .filter_map(|slot| {
            let after = slot.final_slot.as_ref().map(slot_text)?;
            let (section, before) = before.get(slot.id.as_str())?;
            (before != &after).then(|| DocumentParagraphChange {
                slot_id: slot.id.clone(),
                section: (*section).clone(),
                before: before.clone(),
                after,
            })
        })
        .collect();
    Ok(DocumentParagraphDiff {
        from_artifact_id,
        to_artifact_id,
        values_changed: changed_value_count(
            &document_exact_values(&from),
            &document_exact_values(&to),
        ),
        changes,
    })
}

fn slot_text(slot: &crate::documents::realise::RealisedSlot) -> String {
    slot.sentences
        .iter()
        .map(|sentence| sentence.text.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}

fn build_document_info(
    database: &crate::index::database::Database,
    app_data_dir: &std::path::Path,
    artifact: &Artifact,
    composed: &ComposedDocument,
) -> Result<DocumentArtifactInfo, String> {
    let active_job_id = crate::documents::job::active_for_artifact(database, artifact.id)
        .map_err(|error| error.to_string())?
        .map(|job| job.id);
    let records = crate::skills::store::document_versions(database, artifact.id)
        .map_err(|error| error.to_string())?;
    let mut previous_values: Option<Vec<String>> = None;
    let mut versions = Vec::with_capacity(records.len());
    for record in records.iter().rev() {
        let version_artifact = crate::skills::store::get(database, record.artifact_id)
            .map_err(|error| error.to_string())?;
        let version_document = crate::skills::store::composition(app_data_dir, &version_artifact)
            .map_err(|error| error.to_string())?;
        let values = version_document
            .as_ref()
            .map(document_exact_values)
            .unwrap_or_default();
        let values_changed = previous_values
            .as_ref()
            .map(|previous| changed_value_count(previous, &values))
            .unwrap_or(0);
        previous_values = Some(values);
        versions.push(DocumentVersionInfo {
            artifact_id: record.artifact_id,
            parent_artifact_id: record.parent_artifact_id,
            version: record.version,
            template: record.template.clone(),
            kind: record.kind,
            fingerprint: record.fingerprint.clone(),
            values_changed,
            created_at: record.created_at,
        });
    }
    versions.reverse();
    let version = records
        .iter()
        .find(|record| record.artifact_id == artifact.id)
        .map_or(1, |record| record.version);
    let page_count = document_page_count(app_data_dir, artifact, composed)?;
    let open_questions = composed.gaps.len().saturating_add(
        composed
            .slots
            .iter()
            .filter(|slot| slot.draft.is_none())
            .count(),
    ) as u32;
    Ok(DocumentArtifactInfo {
        artifact_id: artifact.id,
        job_id: active_job_id.or(composed.job_id),
        template: composed.template,
        options: composed.options.clone(),
        version,
        fingerprint: composed.fingerprint.clone(),
        citation_count: composed.sources.len() as u32,
        claims_dropped: composed.verification.claims_dropped,
        open_questions,
        page_count,
        composition_notes: composed.composition_notes.clone(),
        sections: section_info(&composed.sections, &composed.slots),
        versions,
    })
}

fn document_page_count(
    app_data_dir: &std::path::Path,
    artifact: &Artifact,
    composed: &ComposedDocument,
) -> Result<Option<u32>, String> {
    let bytes = if artifact.kind == ArtifactKind::Pdf {
        let path = crate::skills::store::absolute_path(app_data_dir, artifact)
            .map_err(|error| error.to_string())?;
        std::fs::read(path).map_err(|error| error.to_string())?
    } else {
        crate::skills::render::render(ArtifactKind::Pdf, composed)?
    };
    let pdf = lopdf::Document::load_mem(&bytes).map_err(|error| error.to_string())?;
    Ok(Some(pdf.get_pages().len() as u32))
}

fn section_info(
    sections: &[DocSection],
    slots: &[crate::documents::SlotRecord],
) -> Vec<DocumentSectionInfo> {
    let mut result = Vec::new();
    for section in sections {
        let origin = if slots.iter().any(|slot| {
            (slot.section == section.id || slot.section == section.number)
                && slot.origin == SlotOrigin::Enriched
        }) {
            SlotOrigin::Enriched
        } else {
            SlotOrigin::Deterministic
        };
        result.push(DocumentSectionInfo {
            number: section.number.clone(),
            id: section.id.clone(),
            title: section.title.clone(),
            state: section.state,
            origin,
            enrichable: slots.iter().any(|slot| {
                slot.section == section.id && slot.draft.is_some() && !slot.insight_ids.is_empty()
            }),
        });
        result.extend(section_info(&section.children, slots));
    }
    result
}

fn document_exact_values(document: &ComposedDocument) -> Vec<String> {
    let mut values = document
        .key_figures
        .iter()
        .map(|figure| figure.value.clone())
        .collect::<Vec<_>>();
    collect_section_values(&document.sections, &mut values);
    values
}

fn collect_section_values(sections: &[DocSection], values: &mut Vec<String>) {
    for section in sections {
        for block in &section.blocks {
            if let DocBlock::Table(table) = block {
                for row in &table.rows {
                    for cell in &row.cells {
                        for run in cell {
                            if let Run::Value { exact, .. } = run {
                                values.push(exact.clone());
                            }
                        }
                    }
                }
            }
        }
        collect_section_values(&section.children, values);
    }
}

fn changed_value_count(previous: &[String], current: &[String]) -> u32 {
    let shared = previous.len().max(current.len());
    (0..shared)
        .filter(|index| previous.get(*index) != current.get(*index))
        .count() as u32
}

#[tauri::command]
pub async fn revise_document(
    app: AppHandle,
    artifact_id: Uuid,
    change: DocumentChange,
    state: State<'_, AppState>,
) -> Result<Artifact, String> {
    let previous = crate::skills::store::get(&state.database, artifact_id)
        .map_err(|error| error.to_string())?;
    let app_data_dir = crate::workspace::root()
        .map_err(|error| error.to_string())?;
    let composed = crate::skills::store::composition(&app_data_dir, &previous)
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "this artifact is not a composed document".to_owned())?;
    if let DocumentChange::EnrichWording { node_id } = &change {
        if state.inference.status().state != crate::llm::preflight::InferenceState::Ready {
            return Err("Wording enrichment needs a configured, ready model.".into());
        }
        if !composed
            .slots
            .iter()
            .any(|slot| slot.draft.is_some() && !slot.insight_ids.is_empty())
        {
            return Err("This document has no evidence-backed narrative slots to improve.".into());
        }
        let job = crate::documents::job::begin_enrichment(
            &state.database,
            &previous,
            &composed,
            node_id.clone(),
        )
        .map_err(|error| error.to_string())?;
        spawn_document_enrichment(
            app,
            state.database.clone(),
            app_data_dir,
            state.inference.clone(),
            state.document_cancellations.clone(),
            job.id,
        );
        return Ok(previous);
    }
    crate::skills::execute::revise_document(
        &state.database,
        &app_data_dir,
        &previous,
        &composed,
        change,
    )
    .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn refresh_document(
    app: AppHandle,
    artifact_id: Uuid,
    state: State<'_, AppState>,
) -> Result<Artifact, String> {
    let previous = crate::skills::store::get(&state.database, artifact_id)
        .map_err(|error| error.to_string())?;
    let app_data_dir = crate::workspace::root()
        .map_err(|error| error.to_string())?;
    let composed = crate::skills::store::composition(&app_data_dir, &previous)
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "this artifact is not a composed document".to_owned())?;
    crate::skills::execute::refresh_document(&state.database, &app_data_dir, &previous, &composed)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn plan_document(
    artifact_id: Uuid,
    template: crate::contracts::DocumentTemplateId,
    depth: crate::contracts::DocumentDepth,
    state: State<'_, AppState>,
) -> Result<DocumentPlan, String> {
    let mut artifact = crate::skills::store::get(&state.database, artifact_id)
        .map_err(|error| error.to_string())?;
    append_saudi_document_context(&mut artifact.dataset, state.reference.as_deref())?;
    Ok(crate::documents::plan::compile(
        template,
        depth,
        CoverageProbe::from_dataset(&artifact.dataset),
    ))
}

#[tauri::command]
pub fn plan_thread_document(
    thread_id: Uuid,
    template: crate::contracts::DocumentTemplateId,
    depth: crate::contracts::DocumentDepth,
    options: Option<crate::contracts::DocumentOptions>,
    state: State<'_, AppState>,
) -> Result<DocumentPlan, String> {
    let mut dataset = thread_document_dataset_scoped(&state.database, thread_id, options.as_ref())?;
    append_saudi_document_context(&mut dataset, state.reference.as_deref())?;
    Ok(crate::documents::plan::compile(
        template,
        depth,
        CoverageProbe::from_dataset(&dataset),
    ))
}

#[tauri::command]
pub fn plan_workspace_document(
    template: crate::contracts::DocumentTemplateId,
    depth: crate::contracts::DocumentDepth,
    options: crate::contracts::DocumentOptions,
    state: State<'_, AppState>,
) -> Result<DocumentPlan, String> {
    let mut dataset = document_dataset_scoped(&state.database, None, Some(&options))?;
    append_saudi_document_context(&mut dataset, state.reference.as_deref())?;
    Ok(crate::documents::plan::compile(
        template,
        depth,
        CoverageProbe::from_dataset(&dataset),
    ))
}

#[tauri::command]
pub async fn create_document_report(
    app: AppHandle,
    artifact_id: Uuid,
    mut request: DocumentRequest,
    state: State<'_, AppState>,
) -> Result<DocumentJobResult, String> {
    if state.database.active_workspace() == WorkspaceId::Sample {
        request.options.sample = true;
        request.options.classification = "SAMPLE — FICTIONAL DATA".into();
    }
    let mut source = crate::skills::store::get(&state.database, artifact_id)
        .map_err(|error| error.to_string())?;
    append_saudi_document_context(&mut source.dataset, state.reference.as_deref())?;
    let app_data_dir = crate::workspace::root()
        .map_err(|error| error.to_string())?;
    let progress_app = app.clone();
    let result = crate::documents::job::execute_deterministic_with_progress(
        &state.database,
        &app_data_dir,
        &source,
        &request,
        move |progress| {
            let _ = progress_app.emit("document-progress", progress);
        },
    )
    .map_err(|error| error.to_string())?;
    if result.job.state != crate::documents::job::DocumentJobState::Enriching {
        return Ok(result);
    }
    spawn_document_enrichment(
        app,
        state.database.clone(),
        app_data_dir,
        state.inference.clone(),
        state.document_cancellations.clone(),
        result.job.id,
    );
    Ok(result)
}

pub(crate) fn spawn_document_enrichment(
    app: AppHandle,
    database: std::sync::Arc<crate::index::database::Database>,
    app_data_dir: std::path::PathBuf,
    inference: std::sync::Arc<crate::llm::preflight::InferenceManager>,
    cancellations: std::sync::Arc<
        std::sync::Mutex<std::collections::BTreeMap<Uuid, CancellationToken>>,
    >,
    job_id: Uuid,
) {
    let cancellation = CancellationToken::new();
    {
        let mut active = cancellations
            .lock()
            .expect("document cancellation lock poisoned");
        if active.contains_key(&job_id) {
            return;
        }
        active.insert(job_id, cancellation.clone());
    }
    tauri::async_runtime::spawn(async move {
        let progress_app = app.clone();
        let result = crate::documents::enrich::execute(
            &database,
            &app_data_dir,
            inference,
            job_id,
            &cancellation,
            move |progress| {
                let _ = progress_app.emit("document-progress", progress);
            },
        )
        .await;
        cancellations
            .lock()
            .expect("document cancellation lock poisoned")
            .remove(&job_id);
        match result {
            Ok(result) => {
                let _ = app.emit(
                    "document-artifacts-updated",
                    serde_json::json!({
                        "jobId": job_id,
                        "threadId": result.job.thread_id,
                        "artifactV2": result.job.artifact_v2,
                    }),
                );
            }
            Err(error) => {
                let _ = app.emit(
                    "document-progress-error",
                    serde_json::json!({"jobId": job_id, "error": error.to_string()}),
                );
            }
        }
    });
}

#[tauri::command]
pub async fn create_thread_document_report(
    app: AppHandle,
    thread_id: Uuid,
    mut request: DocumentRequest,
    state: State<'_, AppState>,
) -> Result<DocumentJobResult, String> {
    if state.database.active_workspace() == WorkspaceId::Sample {
        request.options.sample = true;
        request.options.classification = "SAMPLE — FICTIONAL DATA".into();
    }
    let app_data_dir = crate::workspace::root()
        .map_err(|error| error.to_string())?;
    let mut source = persist_thread_document_source(
        &state.database,
        &app_data_dir,
        thread_id,
        Some(&request.options),
    )?;
    append_saudi_document_context(&mut source.dataset, state.reference.as_deref())?;
    let dataset = source.dataset.clone();
    request.scope = crate::contracts::DocumentScope::Artifact {
        artifact_id: source.id,
    };
    let progress_app = app.clone();
    let mut result = crate::documents::job::execute_deterministic_with_progress(
        &state.database,
        &app_data_dir,
        &source,
        &request,
        move |progress| {
            let _ = progress_app.emit("document-progress", progress);
        },
    )
    .map_err(|error| error.to_string())?;
    if result.job.state == crate::documents::job::DocumentJobState::Enriching {
        spawn_document_enrichment(
            app.clone(),
            state.database.clone(),
            app_data_dir.clone(),
            state.inference.clone(),
            state.document_cancellations.clone(),
            result.job.id,
        );
    }
    let grounding = GroundedAnswer {
        claims: Vec::new(),
        cards: dataset.provenance.clone(),
        charts: dataset.charts.clone(),
        unsupported: dataset
            .gaps
            .iter()
            .map(|gap| format!("{}: {}", gap.key, gap.reason))
            .collect(),
        coverage: GroundingCoverage {
            cards_offered: dataset.provenance.len() as u32,
            cards_cited: dataset
                .provenance
                .iter()
                .filter(|card| card.citation.is_some())
                .count() as u32,
            ..GroundingCoverage::default()
        },
    };
    let template_label = serde_json::to_value(request.template)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_else(|| "report".into())
        .replace('_', " ");
    let owner = threads::append_grounded_message(
        &state.database,
        thread_id,
        &format!(
            "## Report ready\n\nThe deterministic {} is available in Outputs.",
            template_label
        ),
        &grounding,
    )
    .map_err(|error| error.to_string())?;
    state
        .database
        .with_connection(|connection| {
            let transaction = connection.transaction()?;
            for artifact in &result.artifacts {
                transaction.execute(
                    "UPDATE artifacts SET message_id=?2 WHERE id=?1 AND thread_id=?3",
                    rusqlite::params![
                        artifact.id.to_string(),
                        owner.id.to_string(),
                        thread_id.to_string()
                    ],
                )?;
            }
            transaction.commit()
        })
        .map_err(|error| error.to_string())?;
    for artifact in &mut result.artifacts {
        artifact.message_id = Some(owner.id);
    }
    Ok(result)
}

pub(crate) fn persist_thread_document_source(
    database: &crate::index::database::Database,
    app_data_dir: &std::path::Path,
    thread_id: Uuid,
    options: Option<&crate::contracts::DocumentOptions>,
) -> Result<Artifact, String> {
    let dataset = thread_document_dataset_scoped(database, thread_id, options)?;
    let plan = SkillPlan {
        id: Uuid::new_v4(),
        thread_id,
        skill_id: "guided_report".into(),
        request: "Compose a deterministic report from the thread's verified evidence".into(),
        summary: "Verified thread evidence prepared for document composition".into(),
        parameters: serde_json::json!({"scope": "thread"}),
        outputs: vec![ArtifactKind::Markdown],
        created_at: chrono::Utc::now(),
    };
    crate::skills::store::persist(
        database,
        app_data_dir,
        crate::skills::store::NewArtifact {
            thread_id,
            message_id: None,
            skill_id: "guided_report",
            kind: ArtifactKind::Markdown,
            title: "Verified report source",
            dataset: &dataset,
            composed: None,
            parent_artifact_id: None,
            plan: &plan,
            bytes: b"# Verified report source\n\nInternal source snapshot for a resumable document job.\n",
            thumbnail: None,
        },
    )
    .map_err(|error| error.to_string())
}

pub(crate) fn persist_terminal_document_source(
    database: &crate::index::database::Database,
    app_data_dir: &std::path::Path,
    thread_id: Uuid,
    block_id: Uuid,
) -> Result<Artifact, String> {
    let block = terminal::load_persisted_block(database, thread_id, block_id)
        .map_err(|error| error.to_string())?;
    let columns = block
        .output
        .columns
        .iter()
        .map(|column| DatasetColumn {
            id: column.clone(),
            label: block
                .output
                .column_labels
                .get(column)
                .cloned()
                .unwrap_or_else(|| column.replace('_', " ")),
            unit: block.output.column_units.get(column).cloned(),
        })
        .collect::<Vec<_>>();
    let mut provenance = Vec::new();
    let rows = block
        .output
        .rows
        .iter()
        .enumerate()
        .map(|(row_index, row)| {
            let citation = block
                .output
                .row_citations
                .get(row_index)
                .and_then(|citations| citations.first())
                .or_else(|| block.citations.first())
                .cloned();
            let card_id = citation.as_ref().map(|citation| {
                let id = format!("terminal:{}:{}", block.id, row_index + 1);
                let values = row
                    .values()
                    .enumerate()
                    .map(|(index, value)| (format!("V{}", index + 1), value.clone()))
                    .collect();
                provenance.push(EvidenceCard {
                    id: id.clone(),
                    kind: EvidenceKind::Fact,
                    label: format!("Terminal row {}", row_index + 1),
                    summary: "A cited row from the persisted terminal result.".into(),
                    values,
                    series_key: None,
                    citation: Some(citation.clone()),
                    source_kind: SourceKind::Derived,
                    as_of: citation.record_as_of,
                    confidence: 1.0,
                    used_by: Vec::new(),
                });
                id
            });
            block
                .output
                .columns
                .iter()
                .map(|column| {
                    let value = row.get(column).cloned().unwrap_or_default();
                    card_id.as_ref().map_or(
                        CellValue::Text {
                            value: value.clone(),
                        },
                        |card_id| CellValue::Exact {
                            value,
                            card_id: Some(card_id.clone()),
                        },
                    )
                })
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    let dataset = SkillDataset {
        columns,
        rows,
        provenance,
        gaps: if block.citations.is_empty() {
            vec![crate::contracts::DataGap {
                key: "terminal_citations".into(),
                reason: "The terminal result had no addressable source citation.".into(),
            }]
        } else {
            Vec::new()
        },
        charts: Vec::new(),
        computed_at: block.created_at,
        methodology: format!(
            "Exact persisted result of the closed terminal command: {}",
            block.canonical.canonical_text
        ),
    };
    let plan = SkillPlan {
        id: Uuid::new_v4(),
        thread_id,
        skill_id: "terminal_table_export".into(),
        request: format!("Export terminal block {}", block.id),
        summary: "Persisted terminal table prepared for deterministic export".into(),
        parameters: serde_json::json!({"blockId": block.id}),
        outputs: vec![ArtifactKind::Markdown],
        created_at: chrono::Utc::now(),
    };
    let body = format!(
        "# Terminal table source\n\nCommand: `{}`\n",
        block.canonical.canonical_text
    );
    crate::skills::store::persist(
        database,
        app_data_dir,
        crate::skills::store::NewArtifact {
            thread_id,
            message_id: None,
            skill_id: "terminal_table_export",
            kind: ArtifactKind::Markdown,
            title: "Terminal table source",
            dataset: &dataset,
            composed: None,
            parent_artifact_id: None,
            plan: &plan,
            bytes: body.as_bytes(),
            thumbnail: None,
        },
    )
    .map_err(|error| error.to_string())
}

fn append_saudi_document_context(
    dataset: &mut crate::contracts::SkillDataset,
    reference: Option<&crate::index::database::Database>,
) -> Result<(), String> {
    let Some(reference) = reference else {
        return Ok(());
    };
    crate::documents::producers::saudi_macro_context::append(dataset, reference).map(|_| ())
}

pub(crate) fn thread_document_dataset_scoped(
    database: &crate::index::database::Database,
    thread_id: Uuid,
    options: Option<&crate::contracts::DocumentOptions>,
) -> Result<crate::contracts::SkillDataset, String> {
    document_dataset_scoped(database, Some(thread_id), options)
}

fn document_dataset_scoped(
    database: &crate::index::database::Database,
    thread_id: Option<Uuid>,
    options: Option<&crate::contracts::DocumentOptions>,
) -> Result<crate::contracts::SkillDataset, String> {
    let messages = thread_id
        .map(|thread_id| threads::messages(database, thread_id))
        .transpose()
        .map_err(|error| error.to_string())?
        .unwrap_or_default();
    let mut cards = Vec::new();
    let mut charts = Vec::new();
    let mut gaps = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for grounding in messages.into_iter().filter_map(|message| message.grounding) {
        for card in grounding.cards {
            if seen.insert(card.id.clone()) {
                cards.push(card);
            }
        }
        for chart in grounding.charts {
            if !charts
                .iter()
                .any(|existing: &crate::contracts::ChartSpec| existing.id() == chart.id())
            {
                charts.push(chart);
            }
        }
        let gap_offset = gaps.len();
        gaps.extend(
            grounding
                .unsupported
                .into_iter()
                .enumerate()
                .map(|(index, reason)| crate::contracts::DataGap {
                    key: format!("gap-{}", gap_offset + index + 1),
                    reason,
                }),
        );
    }
    if let Some(options) = options {
        let requested_entities = options
            .peers
            .iter()
            .cloned()
            .collect::<std::collections::BTreeSet<_>>();
        let mut requested_entities = requested_entities;
        if let Some(entity_id) = &options.entity_id {
            requested_entities.insert(entity_id.clone());
        }
        let resolved_entities = requested_entities
            .iter()
            .map(|value| {
                database
                    .with_connection(|connection| {
                        connection
                            .query_row(
                                "SELECT id, canonical_name FROM entities
                                 WHERE id=?1 OR lower(canonical_name)=lower(?1)
                                 ORDER BY CASE WHEN id=?1 THEN 0 ELSE 1 END
                                 LIMIT 1",
                                [value],
                                |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
                            )
                            .optional()
                    })
                    .map_err(|error| error.to_string())
            })
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .flatten()
            .collect::<Vec<_>>();
        let entities = resolved_entities
            .iter()
            .map(|(id, _)| id.clone())
            .collect::<std::collections::BTreeSet<_>>();
        let present = cards
            .iter()
            .filter_map(|card| card.series_key.as_ref().map(|key| key.entity_id.clone()))
            .collect::<std::collections::BTreeSet<_>>();
        for (entity_id, entity_name) in &resolved_entities {
            if present.contains(entity_id) {
                continue;
            }
            let discovered = grounding::collect_cards(
                database,
                thread_id.unwrap_or_else(Uuid::nil),
                entity_name,
                true,
                20,
            )
            .map_err(|error| error.to_string())?;
            for mut card in discovered.into_iter().filter(|card| {
                card.series_key
                    .as_ref()
                    .is_some_and(|key| key.entity_id == *entity_id)
            }) {
                card.id = format!("E{}", cards.len() + 1);
                cards.push(card);
            }
        }
        if !requested_entities.is_empty() {
            cards.retain(|card| {
                card.series_key
                    .as_ref()
                    .is_some_and(|key| entities.contains(&key.entity_id))
            });
        }
        let start = options.period_start.as_deref().and_then(period_rank);
        let end = options.period_end.as_deref().and_then(period_rank);
        if start.is_some() || end.is_some() {
            cards.retain(|card| {
                let Some(rank) = card
                    .series_key
                    .as_ref()
                    .and_then(|key| period_rank(&key.period))
                else {
                    return true;
                };
                start.is_none_or(|minimum| rank >= minimum)
                    && end.is_none_or(|maximum| rank <= maximum)
            });
        }
    }
    let rows = cards
        .iter()
        .map(|card| {
            vec![
                crate::contracts::CellValue::Text {
                    value: card.label.clone(),
                },
                crate::contracts::CellValue::Text {
                    value: card.summary.clone(),
                },
            ]
        })
        .collect();
    Ok(crate::contracts::SkillDataset {
        columns: vec![
            crate::contracts::DatasetColumn {
                id: "evidence".into(),
                label: "Evidence".into(),
                unit: None,
            },
            crate::contracts::DatasetColumn {
                id: "summary".into(),
                label: "Verified summary".into(),
                unit: None,
            },
        ],
        rows,
        provenance: cards,
        gaps,
        charts,
        computed_at: chrono::Utc::now(),
        methodology: "Composed from the thread's stored evidence cards; no model call was used."
            .into(),
    })
}

fn period_rank(value: &str) -> Option<i64> {
    let digits = value
        .chars()
        .filter(char::is_ascii_digit)
        .collect::<String>();
    let year = digits.get(..4)?.parse::<i64>().ok()?;
    let suffix = if value.contains("Q1") {
        3
    } else if value.contains("Q2") || value.contains("H1") {
        6
    } else if value.contains("Q3") {
        9
    } else {
        12
    };
    Some(year * 16 + suffix)
}

#[tauri::command]
pub fn get_document_job(job_id: Uuid, state: State<'_, AppState>) -> Result<DocumentJob, String> {
    crate::documents::job::get(&state.database, job_id).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn resumable_document_jobs(state: State<'_, AppState>) -> Result<Vec<DocumentJob>, String> {
    crate::documents::job::resumable(&state.database).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn cancel_document_job(
    job_id: Uuid,
    state: State<'_, AppState>,
) -> Result<DocumentJob, String> {
    let job =
        crate::documents::job::get(&state.database, job_id).map_err(|error| error.to_string())?;
    if !matches!(
        job.state,
        crate::documents::job::DocumentJobState::Running
            | crate::documents::job::DocumentJobState::Enriching
    ) {
        return Err("only a running document job can be stopped".into());
    }
    let cancellation = state
        .document_cancellations
        .lock()
        .expect("document cancellation lock poisoned")
        .get(&job_id)
        .cloned();
    if let Some(cancellation) = cancellation {
        cancellation.cancel();
        return Ok(job);
    }
    if job.state == crate::documents::job::DocumentJobState::Enriching {
        return crate::documents::job::transition(
            &state.database,
            job_id,
            crate::documents::job::DocumentJobState::Cancelled,
            Some("stopped"),
            None,
        )
        .map_err(|error| error.to_string());
    }
    Err("the document job is not active in this process".into())
}

#[tauri::command]
pub fn artifact_preview(
    app: AppHandle,
    artifact_id: Uuid,
    page: u32,
    state: State<'_, AppState>,
) -> Result<Vec<u8>, String> {
    if page != 0 {
        return Err("artifact preview pages are zero-indexed and only page 0 is available".into());
    }
    let artifact = crate::skills::store::get(&state.database, artifact_id)
        .map_err(|error| error.to_string())?;
    if let Some(thumbnail) = artifact.thumbnail {
        return Ok(thumbnail);
    }
    if artifact.kind != ArtifactKind::Png {
        return Err("this artifact does not have a rendered PNG preview".into());
    }
    let app_data_dir = crate::workspace::root()
        .map_err(|error| error.to_string())?;
    let path = crate::skills::store::absolute_path(&app_data_dir, &artifact)
        .map_err(|error| error.to_string())?;
    std::fs::read(path).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn read_artifact_bytes(
    app: AppHandle,
    artifact_id: Uuid,
    state: State<'_, AppState>,
) -> Result<Vec<u8>, String> {
    let artifact = crate::skills::store::get(&state.database, artifact_id)
        .map_err(|error| error.to_string())?;
    let app_data_dir = crate::workspace::root()
        .map_err(|error| error.to_string())?;
    let path = crate::skills::store::absolute_path(&app_data_dir, &artifact)
        .map_err(|error| error.to_string())?;
    std::fs::read(path).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn save_chart_artifact(
    app: AppHandle,
    message_id: Uuid,
    chart_id: String,
    state: State<'_, AppState>,
) -> Result<Vec<Artifact>, String> {
    let message = state
        .database
        .with_connection(|connection| {
            connection.query_row(
                "SELECT thread_id FROM thread_messages WHERE id = ?1 AND role = 'assistant'",
                [message_id.to_string()],
                |row| row.get::<_, String>(0),
            )
        })
        .map_err(|_| "assistant message was not found".to_owned())?;
    let thread_id = Uuid::parse_str(&message).map_err(|error| error.to_string())?;
    let grounded = threads::messages(&state.database, thread_id)
        .map_err(|error| error.to_string())?
        .into_iter()
        .find(|message| message.id == message_id)
        .and_then(|message| message.grounding)
        .ok_or_else(|| "the message has no persisted grounded output".to_owned())?;
    let chart = grounded
        .charts
        .into_iter()
        .find(|chart| chart.id() == chart_id)
        .ok_or_else(|| "the persisted message does not contain that chart".to_owned())?;
    let x_values = chart
        .series()
        .iter()
        .flat_map(|series| {
            series
                .points
                .iter()
                .map(|point| (point.x_ordinal, point.x.clone()))
        })
        .collect::<std::collections::BTreeSet<_>>();
    let mut columns = vec![DatasetColumn {
        id: chart.x().id.clone(),
        label: chart.x().label.clone(),
        unit: chart.x().unit.clone(),
    }];
    columns.extend(chart.series().iter().map(|series| DatasetColumn {
        id: series.id.clone(),
        label: series.label.clone(),
        unit: None,
    }));
    let rows = x_values
        .into_iter()
        .map(|(_, x)| {
            let mut row = vec![CellValue::Text { value: x.clone() }];
            row.extend(chart.series().iter().map(|series| {
                series
                    .points
                    .iter()
                    .find(|point| point.x == x)
                    .and_then(|point| {
                        point.y.as_ref().map(|value| CellValue::Exact {
                            value: value.clone(),
                            card_id: point.card_id.clone(),
                        })
                    })
                    .unwrap_or_else(|| CellValue::Missing {
                        reason: "No verified value for this series and period".into(),
                    })
            }));
            row
        })
        .collect();
    let dataset = SkillDataset {
        columns,
        rows,
        provenance: grounded
            .cards
            .into_iter()
            .filter(|card| chart.card_ids().contains(&card.id))
            .collect(),
        gaps: Vec::new(),
        charts: vec![chart.clone()],
        computed_at: chrono::Utc::now(),
        methodology: format!(
            "Promoted from the exact persisted ChartSpec in message {message_id}. No current data was queried."
        ),
    };
    let plan = SkillPlan {
        id: Uuid::new_v4(),
        thread_id,
        skill_id: "generate_chart".into(),
        request: format!("Save chart {}", chart.title()),
        summary: "Promote the persisted chart to PNG and SVG artifacts.".into(),
        parameters: serde_json::json!({ "messageId": message_id, "chartId": chart.id() }),
        outputs: vec![ArtifactKind::Png, ArtifactKind::Svg],
        created_at: chrono::Utc::now(),
    };
    let app_data_dir = crate::workspace::root()
        .map_err(|error| error.to_string())?;
    let title = chart.title().to_owned();
    let png = crate::skills::render::render_dataset(ArtifactKind::Png, &title, &dataset)?;
    let svg = crate::skills::render::render_dataset(ArtifactKind::Svg, &title, &dataset)?;
    [
        (ArtifactKind::Png, png.as_slice()),
        (ArtifactKind::Svg, svg.as_slice()),
    ]
    .into_iter()
    .map(|(kind, bytes)| {
        crate::skills::store::persist(
            &state.database,
            &app_data_dir,
            crate::skills::store::NewArtifact {
                thread_id,
                message_id: Some(message_id),
                skill_id: "generate_chart",
                kind,
                title: &title,
                dataset: &dataset,
                composed: None,
                parent_artifact_id: None,
                plan: &plan,
                bytes,
                thumbnail: (kind == ArtifactKind::Svg).then_some(png.as_slice()),
            },
        )
        .map_err(|error| error.to_string())
    })
    .collect()
}

#[tauri::command]
pub fn open_artifact(
    app: AppHandle,
    artifact_id: Uuid,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let artifact = crate::skills::store::get(&state.database, artifact_id)
        .map_err(|error| error.to_string())?;
    let app_data_dir = crate::workspace::root()
        .map_err(|error| error.to_string())?;
    let path = crate::skills::store::absolute_path(&app_data_dir, &artifact)
        .map_err(|error| error.to_string())?;
    app.opener()
        .open_path(path.to_string_lossy(), None::<String>)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn save_artifact_as(
    app: AppHandle,
    artifact_id: Uuid,
    state: State<'_, AppState>,
) -> Result<Option<String>, String> {
    let database = state.database.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let artifact =
            crate::skills::store::get(&database, artifact_id).map_err(|error| error.to_string())?;
        let app_data_dir = crate::workspace::root()
            .map_err(|error| error.to_string())?;
        if let Some(doc) = crate::skills::store::composition(&app_data_dir, &artifact).map_err(|e|e.to_string())? {
            crate::reports::authorize(&artifact,&doc)?;
        }
        let source = crate::skills::store::absolute_path(&app_data_dir, &artifact)
            .map_err(|error| error.to_string())?;
        let Some(selected) = app
            .dialog()
            .file()
            .set_file_name(crate::skills::store::file_name(&artifact))
            .blocking_save_file()
        else {
            return Ok(None);
        };
        let destination = selected.into_path().map_err(|error| error.to_string())?;
        std::fs::copy(source, &destination).map_err(|error| error.to_string())?;
        Ok(Some(destination.to_string_lossy().into_owned()))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub fn regenerate_artifact(
    app: AppHandle,
    artifact_id: Uuid,
    state: State<'_, AppState>,
) -> Result<Artifact, String> {
    let previous = crate::skills::store::get(&state.database, artifact_id)
        .map_err(|error| error.to_string())?;
    let app_data_dir = crate::workspace::root()
        .map_err(|error| error.to_string())?;
    crate::skills::execute::regenerate(&state.database, &app_data_dir, &previous)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn delete_artifact(
    app: AppHandle,
    artifact_id: Uuid,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let app_data_dir = crate::workspace::root()
        .map_err(|error| error.to_string())?;
    crate::skills::store::delete(&state.database, &app_data_dir, artifact_id)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn delete_thread(thread_id: Uuid, state: State<'_, AppState>) -> Result<(), String> {
    threads::delete(&state.database, thread_id).map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn send_thread_message(
    app: AppHandle,
    thread_id: Uuid,
    message_id: Option<Uuid>,
    content: String,
    deep_research: bool,
    state: State<'_, AppState>,
) -> Result<ConversationTurn, String> {
    send_thread_message_with_mode(
        app,
        thread_id,
        message_id,
        content,
        deep_research,
        RetryMode::Same,
        state,
    )
    .await
}

async fn send_thread_message_with_mode(
    app: AppHandle,
    thread_id: Uuid,
    message_id: Option<Uuid>,
    content: String,
    deep_research: bool,
    retry_mode: RetryMode,
    state: State<'_, AppState>,
) -> Result<ConversationTurn, String> {
    let sample_workspace = state.database.active_workspace() == WorkspaceId::Sample;
    let (user, existing_assistant) = threads::begin_conversation_turn(
        &state.database,
        thread_id,
        message_id.unwrap_or_else(Uuid::new_v4),
        &content,
        deep_research,
    )
    .map_err(|error| error.to_string())?;
    if let Some(assistant) = existing_assistant {
        let grounding = assistant.grounding.clone();
        let follow_ups = assistant.follow_ups.clone();
        return Ok(ConversationTurn {
            user,
            assistant,
            source_count: grounding.as_ref().map_or(0, |answer| answer.cards.len()),
            data_freshness: Vec::new(),
            warning: None,
            grounding,
            artifacts: Vec::new(),
            follow_ups,
        });
    }
    let cancellation = tokio_util::sync::CancellationToken::new();
    let _active_conversation = ActiveConversationGuard::register(
        state.active_conversations.clone(),
        thread_id,
        user.id,
        cancellation.clone(),
    )?;
    let mut resolved = crate::runtime::resolve_turn::resolve_with_model(
        &state.database,
        &state.inference,
        thread_id,
        &content,
        &cancellation,
    )
    .await
    .map_err(|error| {
        let _ = threads::fail_conversation_turn(&state.database, user.id, &error);
        error
    })?;
    let selected_document = crate::coverage::publications::selected_document(&content).is_some();
    if selected_document {
        resolved.standalone = content.clone();
        resolved.route_hint = crate::contracts::RouteHint::Research;
    }
    crate::runtime::thread_state::save_resolution(&state.database, user.id, &resolved)?;
    let resolution_tokens = crate::llm::tokens::count(&resolved.standalone);
    crate::runtime::thread_state::store_context_trace(
        &state.database,
        thread_id,
        &crate::contracts::ContextTrace {
            site: "resolve".into(),
            prompt_id: crate::llm::prompts::RESOLVE.id.into(),
            prompt_version: crate::llm::prompts::RESOLVE.version,
            budget: 900,
            counted: resolution_tokens,
            blocks: vec![crate::contracts::ContextBlockTrace {
                kind: crate::contracts::ContextBlockKind::Question,
                tokens: resolution_tokens,
                kept: 1,
                dropped: 0,
            }],
            resolved_text: resolved.standalone.clone(),
            carried: resolved.carried.clone(),
        },
    )?;

    if !selected_document
        && retry_mode != RetryMode::AsGeneral
        && matches!(
            resolved.route_hint,
            crate::contracts::RouteHint::Macro | crate::contracts::RouteHint::Concept { .. }
        )
        && crate::playbooks::bind::matches_macro_snapshot(&resolved.standalone)
        && let Some(reference) = state.reference.as_deref()
    {
        let arabic = crate::concepts::lexicon::is_arabic(&resolved.original);
        let bound = crate::playbooks::bind::macro_snapshot(arabic);
        let result = crate::playbooks::run::execute(reference, &bound)?;
        let reply = crate::playbooks::run::render(&result, arabic);
        let source_count = result.grounding.cards.len();
        let mut assistant =
            threads::append_grounded_message(&state.database, thread_id, &reply, &result.grounding)
                .map_err(|error| error.to_string())?;
        complete_conversation_record(&state.database, user.id, &mut assistant, source_count, &[])?;
        crate::runtime::follow_ups::store_message_follow_ups(
            &state.database,
            &assistant,
            &result.follow_ups,
        )?;
        assistant.follow_ups = result.follow_ups.clone();
        emit_conversation_progress(
            &app,
            thread_id,
            user.id,
            "completed",
            "Saudi macro snapshot complete",
        );
        return Ok(ConversationTurn {
            user,
            assistant,
            source_count,
            data_freshness: Vec::new(),
            warning: (!result.gaps.is_empty()).then(|| result.gaps.join(" ")),
            grounding: Some(result.grounding),
            artifacts: Vec::new(),
            follow_ups: result.follow_ups,
        });
    }

    if !selected_document
        && retry_mode != RetryMode::AsGeneral
        && !matches!(
            resolved.route_hint,
            crate::contracts::RouteHint::General
                | crate::contracts::RouteHint::Meta
                | crate::contracts::RouteHint::Clarify
        )
        && let Some(playbook_id) = crate::playbooks::bind::matched_playbook(&resolved.standalone)
        && let Some(reference) = state.reference.as_deref()
    {
        let arabic = crate::concepts::lexicon::is_arabic(&resolved.original);
        let resolution = crate::concepts::resolve::resolve(&resolved.standalone);
        let resolved_concept = resolution
            .candidates
            .first()
            .map(|candidate| candidate.id.as_str());
        let slot = match playbook_id {
            "regulation_lookup" => Some(resolved.standalone.as_str()),
            "concept_compare" | "facet_breakdown" => {
                Some(resolved_concept.unwrap_or("inflation_cpi"))
            }
            _ => resolved_concept,
        };
        let bound = crate::playbooks::bind::playbook(playbook_id, slot, None, arabic)?;
        let result = crate::playbooks::run::execute(reference, &bound)?;
        let reply = crate::playbooks::run::render(&result, arabic);
        let source_count = result.grounding.cards.len();
        let mut assistant =
            threads::append_grounded_message(&state.database, thread_id, &reply, &result.grounding)
                .map_err(|error| error.to_string())?;
        complete_conversation_record(&state.database, user.id, &mut assistant, source_count, &[])?;
        crate::runtime::follow_ups::store_message_follow_ups(
            &state.database,
            &assistant,
            &result.follow_ups,
        )?;
        assistant.follow_ups = result.follow_ups.clone();
        emit_conversation_progress(
            &app,
            thread_id,
            user.id,
            "completed",
            "Saudi playbook complete",
        );
        return Ok(ConversationTurn {
            user,
            assistant,
            source_count,
            data_freshness: Vec::new(),
            warning: (!result.gaps.is_empty()).then(|| result.gaps.join(" ")),
            grounding: Some(result.grounding),
            artifacts: Vec::new(),
            follow_ups: result.follow_ups,
        });
    }

    // Saudi concepts are answered only from the prepared local pack. A question
    // never waits on a government host and does not require a model when the
    // deterministic lexicon has a candidate.
    if !selected_document
        && retry_mode != RetryMode::AsGeneral
        && matches!(
            resolved.route_hint,
            crate::contracts::RouteHint::Concept { .. }
        )
    {
        let resolution = crate::concepts::resolve::resolve(&resolved.standalone);
        if !resolution.candidates.is_empty()
            && let Some(reference) = state.reference.as_deref()
        {
            let mut selected_index = 0usize;
            if resolution.candidates.len() > 1 && retry_mode != RetryMode::DeterministicOnly {
                let latest_periods = resolution
                    .candidates
                    .iter()
                    .map(|candidate| {
                        crate::opendata::packs::readiness::get(reference, &candidate.id)
                            .ok()
                            .and_then(|readiness| readiness.last_period)
                    })
                    .collect::<Vec<_>>();
                let prompt = crate::llm::prompt_kit::choose_prompt(
                    &resolved.standalone,
                    &resolution.candidates,
                    &latest_periods,
                );
                let messages = vec![
                    ChatMessage {
                        role: "system".into(),
                        content: crate::llm::prompts::CHOOSE.system.into(),
                    },
                    ChatMessage {
                        role: "user".into(),
                        content: prompt,
                    },
                ];
                if let Ok(completion) = state
                    .inference
                    .execute_required_tool::<crate::llm::prompt_kit::ChooseOutput>(
                        &state.database,
                        None,
                        CallSite::Choose,
                        DataClass::Pseudonymized,
                        messages,
                        "choose",
                        "Choose the single named concept that best matches the request",
                        &cancellation,
                    )
                    .await
                    && let Ok(Some(index)) = crate::llm::prompt_kit::validate_choice(
                        completion.output.choice,
                        resolution.candidates.len(),
                    )
                {
                    selected_index = index;
                }
            }
            let candidate = &resolution.candidates[selected_index];
            emit_conversation_progress(
                &app,
                thread_id,
                user.id,
                "gathering_evidence",
                "Reading prepared Saudi government data",
            );
            let bound =
                crate::playbooks::bind::concept_answer(&candidate.id, None, resolution.arabic)?;
            let mut result = crate::playbooks::run::execute(reference, &bound)?;
            let alternatives = crate::playbooks::graph::candidate_follow_ups(
                &candidate.id,
                &resolution.candidates,
                resolution.arabic,
            );
            if !alternatives.is_empty() {
                result.follow_ups.splice(0..0, alternatives);
                result.follow_ups.truncate(5);
            }
            let reply = crate::playbooks::run::render(&result, resolution.arabic);
            let source_count = result.grounding.cards.len();
            let mut assistant = threads::append_grounded_message(
                &state.database,
                thread_id,
                &reply,
                &result.grounding,
            )
            .map_err(|error| error.to_string())?;
            complete_conversation_record(
                &state.database,
                user.id,
                &mut assistant,
                source_count,
                &[],
            )?;
            crate::runtime::follow_ups::store_message_follow_ups(
                &state.database,
                &assistant,
                &result.follow_ups,
            )?;
            assistant.follow_ups = result.follow_ups.clone();
            let warning = (!result.gaps.is_empty()).then(|| result.gaps.join(" "));
            emit_conversation_progress(
                &app,
                thread_id,
                user.id,
                "completed",
                "Saudi data response complete",
            );
            return Ok(ConversationTurn {
                user,
                assistant,
                source_count,
                data_freshness: Vec::new(),
                warning,
                grounding: Some(result.grounding),
                artifacts: Vec::new(),
                follow_ups: result.follow_ups,
            });
        }
    }

    let (mut mode, mut discovery) = match &resolved.route_hint {
        crate::contracts::RouteHint::Research
        | crate::contracts::RouteHint::Concept { .. }
        | crate::contracts::RouteHint::Playbook { .. }
        | crate::contracts::RouteHint::Macro => (QuestionMode::Research, None),
        crate::contracts::RouteHint::Clarify => (QuestionMode::Clarification, None),
        crate::contracts::RouteHint::General | crate::contracts::RouteHint::Meta => {
            (QuestionMode::General, None)
        }
    };
    if !selected_document && retry_mode == RetryMode::AsGeneral {
        mode = QuestionMode::General;
        discovery = None;
    }
    if mode != QuestionMode::Research {
        let (reply, warning) = match mode {
            QuestionMode::Discovery => (crate::runtime::discovery::reply(&state.database, state.reference.as_deref(), state.portfolio_error.as_deref(), discovery.expect("discovery mode has a kind"))?, None),
            QuestionMode::Clarification => (clarification_reply(&state.database, thread_id)?, None),
            QuestionMode::General if retry_mode == RetryMode::DeterministicOnly => (
                "This retry was limited to deterministic local processing. Add a company, source, or table for an evidence-backed answer, or retry normally for general model wording.".to_owned(),
                None,
            ),
            QuestionMode::General if matches!(resolved.route_hint, crate::contracts::RouteHint::Meta) => (
                meta_reply(&state.database, thread_id)?,
                None,
            ),
            QuestionMode::General if sample_workspace => (
                "This sample workspace answers company questions from fictional records stored locally. Ask about a sample company, metric, period, relationship, or integrity flag.".to_owned(),
                None,
            ),
            QuestionMode::General => general_reply(&app, &state, thread_id, user.id, &resolved, &cancellation).await,
            QuestionMode::Research => unreachable!(),
        };
        if cancellation.is_cancelled() {
            threads::fail_conversation_turn(&state.database, user.id, "cancelled by user")
                .map_err(|error| error.to_string())?;
            emit_conversation_progress(&app, thread_id, user.id, "cancelled", "Response stopped");
            return Err("Response cancelled".into());
        }
        let mut assistant = threads::append_contextual_message(
            &state.database,
            thread_id,
            &reply,
            ResponseContext { mode, discovery },
        )
        .map_err(|error| error.to_string())?;
        complete_conversation_record(&state.database, user.id, &mut assistant, 0, &[])?;
        let follow_ups = assistant.follow_ups.clone();
        emit_conversation_progress(&app, thread_id, user.id, "completed", "Response complete");
        return Ok(ConversationTurn {
            user,
            assistant,
            source_count: 0,
            data_freshness: Vec::new(),
            warning,
            grounding: None,
            artifacts: Vec::new(),
            follow_ups,
        });
    }
    let research_query = resolved.standalone.clone();

    if cancellation.is_cancelled() {
        threads::fail_conversation_turn(&state.database, user.id, "cancelled by user")
            .map_err(|error| error.to_string())?;
        emit_conversation_progress(&app, thread_id, user.id, "cancelled", "Response stopped");
        return Err("Response cancelled".into());
    }

    emit_conversation_progress(
        &app,
        thread_id,
        user.id,
        "gathering_evidence",
        "Gathering addressable local evidence",
    );
    let cards = grounding::collect_cards(
        &state.database,
        thread_id,
        &research_query,
        deep_research,
        if deep_research { 20 } else { 12 },
    )
    .map_err(|error| {
        let message = error.to_string();
        let _ = threads::fail_conversation_turn(&state.database, user.id, &message);
        message
    })?;
    let cards = grounding::with_derived_cards(cards);

    let data_freshness = Vec::new();

    if cards.is_empty() {
        let (mut assistant, grounding) = if let Some(error) = &state.portfolio_error {
            let message = threads::append_contextual_message(
                &state.database,
                thread_id,
                &format!(
                    "Company evidence is unavailable because the local workspace could not be opened. Your saved data has been preserved. Details: {error}"
                ),
                ResponseContext {
                    mode: QuestionMode::Research,
                    discovery: None,
                },
            )
            .map_err(|error| error.to_string())?;
            (message, None)
        } else {
            let detail = if resolved.frame.intent == crate::contracts::Intent::Relationships
                && resolved.frame.entities.len() == 2
            {
                "The current sources don’t confirm a link between these two companies. Check Graph or attach a filing that names both."
            } else {
                grounding::deterministic_no_evidence_reply()
            };
            let answer = GroundedAnswer {
                claims: Vec::new(),
                cards: Vec::new(),
                charts: Vec::new(),
                unsupported: vec![detail.to_owned()],
                coverage: GroundingCoverage::default(),
            };
            let message = threads::append_grounded_message(
                &state.database,
                thread_id,
                detail,
                &answer,
            )
            .map_err(|error| error.to_string())?;
            (message, Some(answer))
        };
        complete_conversation_record(&state.database, user.id, &mut assistant, 0, &data_freshness)?;
        let follow_ups = assistant.follow_ups.clone();
        emit_conversation_progress(&app, thread_id, user.id, "completed", "Response complete");
        return Ok(ConversationTurn {
            user,
            assistant,
            source_count: 0,
            data_freshness,
            warning: None,
            grounding,
            artifacts: Vec::new(),
            follow_ups,
        });
    }

    emit_conversation_progress(
        &app,
        thread_id,
        user.id,
        "generating",
        "Composing claims against the gathered evidence",
    );
    let stream_app = app.clone();
    let mut streamed_units = 0_usize;
    let composed = if sample_workspace || retry_mode == RetryMode::DeterministicOnly {
        Ok(grounding::compose_deterministic_answer(&cards))
    } else {
        grounding::compose_grounded_answer_with_progress(
            &state.inference,
            &state.database,
            thread_id,
            &research_query,
            &cards,
            &cancellation,
            |delta| {
                streamed_units = streamed_units.saturating_add(delta);
                emit_conversation_progress(
                    &stream_app,
                    thread_id,
                    user.id,
                    "streaming",
                    &format!("Receiving structured response · {streamed_units} units"),
                );
            },
        )
        .await
    };
    if cancellation.is_cancelled() {
        threads::fail_conversation_turn(&state.database, user.id, "cancelled by user")
            .map_err(|error| error.to_string())?;
        emit_conversation_progress(&app, thread_id, user.id, "cancelled", "Response stopped");
        return Err("Response cancelled".into());
    }
    let _ = app.emit("inference-status-changed", state.inference.status());

    let (mut answer, inference_warning) = match composed {
        Ok(candidate) => {
            let verified = grounding::verify(&candidate, &cards);
            let warning = (verified.answer.coverage.claims_rejected > 0).then(|| {
                format!(
                    "{} model claim(s) were dropped because they could not be traced to the supplied evidence.",
                    verified.answer.coverage.claims_rejected
                )
            });
            (verified.answer, warning)
        }
        Err(error) => {
            let fallback = grounding::compose_deterministic_answer(&cards);
            let mut verified = grounding::verify(&fallback, &cards).answer;
            verified.coverage.rejection_reasons.push(format!(
                "structured grounding was unavailable; a deterministic evidence summary was used: {error}"
            ));
            (verified, None)
        }
    };
    if resolved.frame.intent == crate::contracts::Intent::Compare
        && resolved.frame.entities.len() == 2
        && !resolved.frame.metrics.is_empty()
        && !cards.iter().any(|card| {
            card.source_kind == crate::contracts::SourceKind::Derived
                && card.label.starts_with("Deterministic comparison · ")
        })
    {
        answer.unsupported.push(
            "A like-for-like comparison is missing. Check that both companies have an undisputed figure for the same metric, period and unit.".into()
        );
    }
    let prior_charts = threads::messages(&state.database, thread_id)
        .map_err(|error| error.to_string())?
        .into_iter()
        .filter_map(|message| message.grounding)
        .flat_map(|grounding| grounding.charts)
        .collect::<Vec<_>>();
    answer.charts = grounding::conversation_charts(&answer, &answer.cards, &content);
    grounding::link_superseded_charts(&mut answer.charts, &prior_charts);
    let (reply, cited_cards) =
        grounding::render_answer(&answer, &cards).map_err(|error| error.to_string())?;
    answer.cards = cited_cards;
    answer.coverage.cards_cited = answer.cards.len() as u32;
    let source_count = answer.cards.len();
    let warning = inference_warning;
    let mut assistant =
        threads::append_grounded_message(&state.database, thread_id, &reply, &answer)
            .map_err(|error| error.to_string())?;
    complete_conversation_record(
        &state.database,
        user.id,
        &mut assistant,
        source_count,
        &data_freshness,
    )?;
    let follow_ups = assistant.follow_ups.clone();
    emit_conversation_progress(
        &app,
        thread_id,
        user.id,
        "completed",
        "Grounded response complete",
    );
    Ok(ConversationTurn {
        user,
        assistant,
        source_count,
        data_freshness,
        warning,
        grounding: Some(answer),
        artifacts: Vec::new(),
        follow_ups,
    })
}

async fn general_reply(
    app: &AppHandle,
    state: &AppState,
    thread_id: Uuid,
    message_id: Uuid,
    resolved: &crate::contracts::ResolvedTurn,
    cancellation: &CancellationToken,
) -> (String, Option<String>) {
    emit_conversation_progress(
        app,
        thread_id,
        message_id,
        "generating",
        "Answering a general question",
    );
    let state_line = thread_state_line(&state.database, thread_id);
    let mut recent_turns = Vec::new();
    if let Ok(history) = threads::messages(&state.database, thread_id) {
        let mut pairs = Vec::new();
        let mut pending_user = None;
        for item in history.into_iter().filter(|item| item.id != message_id) {
            match item.role {
                crate::contracts::ThreadMessageRole::User => pending_user = Some(item),
                crate::contracts::ThreadMessageRole::Assistant => {
                    if let Some(user) = pending_user.take() {
                        pairs.push((user, item));
                    }
                }
            }
        }
        let start = pairs.len().saturating_sub(3);
        for (user, assistant) in pairs.into_iter().skip(start) {
            let user_content = crate::runtime::thread_state::resolution(&state.database, user.id)
                .ok()
                .flatten()
                .map_or(user.content, |turn| turn.standalone);
            let assistant_content = assistant.grounding.as_ref().map_or_else(
                || crate::llm::harness::excerpt(&assistant.content, 900).to_owned(),
                |grounding| {
                    let claims = grounding
                        .claims
                        .iter()
                        .take(4)
                        .map(|claim| claim.text.as_str())
                        .collect::<Vec<_>>()
                        .join(" ");
                    let series = grounding
                        .cards
                        .iter()
                        .filter_map(|card| card.series_key.as_ref())
                        .collect::<Vec<_>>();
                    let entity = series
                        .first()
                        .map_or("the thread subject", |key| key.entity_name.as_str());
                    let metrics = series
                        .iter()
                        .map(|key| key.metric.as_str())
                        .collect::<std::collections::BTreeSet<_>>()
                        .into_iter()
                        .collect::<Vec<_>>()
                        .join(", ");
                    let periods = series
                        .iter()
                        .map(|key| key.period.as_str())
                        .collect::<std::collections::BTreeSet<_>>()
                        .into_iter()
                        .collect::<Vec<_>>()
                        .join(", ");
                    format!(
                        "{claims}\nCited {} records for {entity}: {metrics} × {periods}",
                        grounding.cards.len()
                    )
                },
            );
            recent_turns.push(format!(
                "User: {user_content}\nAssistant: {assistant_content}"
            ));
        }
    }
    let assembled = crate::llm::context::assemble(
        CallSite::ThreadConversation,
        &crate::llm::prompts::GENERAL,
        vec![
            crate::llm::context::Block {
                kind: crate::contracts::ContextBlockKind::ThreadState,
                priority: 1,
                items: vec![state_line],
            },
            crate::llm::context::Block {
                kind: crate::contracts::ContextBlockKind::RecentTurns,
                priority: 5,
                items: recent_turns,
            },
            crate::llm::context::Block {
                kind: crate::contracts::ContextBlockKind::Question,
                priority: 0,
                items: vec![resolved.standalone.clone()],
            },
        ],
        crate::llm::context::TokenBudget {
            input: state.inference.input_budget(CallSite::ThreadConversation),
        },
        &crate::llm::tokens::EstimatedTokenCounter,
        &resolved.standalone,
        &resolved.carried,
    );
    let (messages, trace) = match assembled {
        Ok(value) => value,
        Err(error) => {
            return (
                "The thread context is too large to answer safely. Shorten the question or start a focused thread.".into(),
                Some(error.to_string()),
            );
        }
    };
    if let Err(error) =
        crate::runtime::thread_state::store_context_trace(&state.database, thread_id, &trace)
    {
        return (
            "The local model could not answer because the context trace could not be saved.".into(),
            Some(error),
        );
    }
    let result = state
        .inference
        .execute_chat_stream(
            &state.database,
            None,
            CallSite::ThreadConversation,
            DataClass::Confidential,
            messages,
            1_024,
            cancellation,
            |delta| {
                emit_conversation_token(app, thread_id, message_id, delta);
                emit_conversation_progress(
                    app,
                    thread_id,
                    message_id,
                    "streaming",
                    "Answering a general question",
                );
            },
        )
        .await;
    let _ = app.emit("inference-status-changed", state.inference.status());
    match result {
        Ok(completion) if !completion.content.trim().is_empty() => (completion.content,None),
        Ok(_) => ("The local model returned an empty response. Try again or check Model configuration.".into(),Some("Local inference returned no text".into())),
        Err(error) => ("The local model could not answer this question. Review the diagnostic below, then retry, shorten your question, or check Model configuration. Company and source discovery still work without a model.".into(),Some(error.to_string())),
    }
}

fn thread_state_line(database: &crate::index::database::Database, thread_id: Uuid) -> String {
    let state = crate::runtime::thread_state::current(database, thread_id).unwrap_or_default();
    let subject = crate::runtime::thread_state::effective_subject(&state);
    let entities = subject
        .entities
        .iter()
        .map(|slot| slot.value.name.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let metrics = subject
        .metrics
        .iter()
        .map(|slot| slot.value.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let periods = subject
        .periods
        .iter()
        .map(|slot| slot.value.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "Thread subject: {}; already retrieved: {} × {}",
        if entities.is_empty() {
            "not set"
        } else {
            &entities
        },
        if metrics.is_empty() {
            "no metrics"
        } else {
            &metrics
        },
        if periods.is_empty() {
            "no periods"
        } else {
            &periods
        },
    )
}

fn meta_reply(
    database: &crate::index::database::Database,
    thread_id: Uuid,
) -> Result<String, String> {
    let state = crate::runtime::thread_state::current(database, thread_id)?;
    let subject = crate::runtime::thread_state::effective_subject(&state);
    let entities = subject
        .entities
        .iter()
        .map(|slot| slot.value.name.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let metrics = subject
        .metrics
        .iter()
        .map(|slot| slot.value.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let periods = subject
        .periods
        .iter()
        .map(|slot| slot.value.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    if entities.is_empty() && metrics.is_empty() && periods.is_empty() {
        return Ok("This thread does not have a resolved subject yet. Name a company, metric, or period to start one.".into());
    }
    Ok(format!(
        "This thread is about {}. The retrieved metrics are {} across {}.",
        if entities.is_empty() {
            "the current analysis"
        } else {
            &entities
        },
        if metrics.is_empty() {
            "not set"
        } else {
            &metrics
        },
        if periods.is_empty() {
            "the available periods"
        } else {
            &periods
        },
    ))
}

fn clarification_reply(
    database: &crate::index::database::Database,
    thread_id: Uuid,
) -> Result<String, String> {
    let state = crate::runtime::thread_state::current(database, thread_id)?;
    let subject = crate::runtime::thread_state::effective_subject(&state);
    let candidates = subject
        .entities
        .iter()
        .map(|slot| slot.value.name.as_str())
        .collect::<Vec<_>>();
    if candidates.is_empty() {
        Ok("Which company, country, or document should I investigate? Name it and the question you want answered. You can also ask which companies are available for research.".into())
    } else {
        Ok(format!(
            "I can carry the thread forward with {}. Choose that company or name another company, metric, or period.",
            candidates.join(" or ")
        ))
    }
}

struct ActiveConversationGuard {
    active: std::sync::Arc<
        std::sync::Mutex<std::collections::BTreeMap<Uuid, crate::ActiveConversation>>,
    >,
    thread_id: Uuid,
    message_id: Uuid,
}

impl ActiveConversationGuard {
    fn register(
        active: std::sync::Arc<
            std::sync::Mutex<std::collections::BTreeMap<Uuid, crate::ActiveConversation>>,
        >,
        thread_id: Uuid,
        message_id: Uuid,
        cancellation: tokio_util::sync::CancellationToken,
    ) -> Result<Self, String> {
        let mut conversations = active
            .lock()
            .map_err(|_| "active conversation lock was poisoned".to_owned())?;
        if let Some(previous) = conversations.insert(
            thread_id,
            crate::ActiveConversation {
                message_id,
                cancellation,
            },
        ) {
            previous.cancellation.cancel();
        }
        drop(conversations);
        Ok(Self {
            active,
            thread_id,
            message_id,
        })
    }
}

impl Drop for ActiveConversationGuard {
    fn drop(&mut self) {
        if let Ok(mut conversations) = self.active.lock()
            && conversations
                .get(&self.thread_id)
                .is_some_and(|active| active.message_id == self.message_id)
        {
            conversations.remove(&self.thread_id);
        }
    }
}

#[tauri::command]
pub fn cancel_thread_message(
    app: AppHandle,
    thread_id: Uuid,
    state: State<'_, AppState>,
) -> Result<bool, String> {
    let active = state
        .active_conversations
        .lock()
        .map_err(|_| "active conversation lock was poisoned".to_owned())?
        .get(&thread_id)
        .cloned();
    let Some(active) = active else {
        return Ok(false);
    };
    active.cancellation.cancel();
    emit_conversation_progress(
        &app,
        thread_id,
        active.message_id,
        "cancelled",
        "Stopping response",
    );
    Ok(true)
}

fn emit_conversation_progress(
    app: &AppHandle,
    thread_id: Uuid,
    message_id: Uuid,
    stage: &str,
    detail: &str,
) {
    let _ = app.emit(
        "conversation-progress",
        serde_json::json!({
            "threadId": thread_id,
            "messageId": message_id,
            "stage": stage,
            "detail": detail,
        }),
    );
}

fn emit_conversation_token(app: &AppHandle, thread_id: Uuid, message_id: Uuid, delta: &str) {
    let _ = app.emit(
        "conversation-token",
        serde_json::json!({
            "threadId": thread_id,
            "messageId": message_id,
            "delta": delta,
        }),
    );
}

fn complete_conversation_record(
    database: &crate::index::database::Database,
    user_message_id: Uuid,
    assistant: &mut ThreadMessage,
    source_count: usize,
    freshness: &[DataFreshness],
) -> Result<(), String> {
    let freshness = serde_json::to_string(freshness).map_err(|error| error.to_string())?;
    threads::complete_conversation_turn(
        database,
        user_message_id,
        assistant.id,
        source_count,
        &freshness,
    )
    .map_err(|error| error.to_string())?;
    crate::opendata::rebind_report(database, user_message_id, assistant.id)?;
    crate::runtime::thread_state::complete(database, user_message_id, assistant)?;
    assistant.follow_ups = crate::runtime::follow_ups::plan_and_store_message(database, assistant)?;
    if crate::runtime::thread_state::resolution(database, user_message_id)?
        .as_ref()
        .is_some_and(|resolved| {
            crate::runtime::resolve_turn::asks_for_next_step(&resolved.original)
        })
        && let Some(next) = assistant.follow_ups.iter().find(|follow_up| {
            follow_up.category == crate::contracts::FollowUpCategory::Verify
                && !follow_up.template_id.starts_with("floor.")
        })
    {
        assistant.content.push_str(&format!(
            "\n\n**Suggested next check:** {} — {}",
            next.label, next.detail
        ));
        database
            .with_connection(|connection| {
                connection.execute(
                    "UPDATE thread_messages SET content=?2 WHERE id=?1",
                    rusqlite::params![assistant.id.to_string(), assistant.content],
                )?;
                Ok(())
            })
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub async fn retry_thread_message(
    app: AppHandle,
    thread_id: Uuid,
    message_id: Uuid,
    state: State<'_, AppState>,
) -> Result<ConversationTurn, String> {
    retry_thread_message_with_mode(app, thread_id, message_id, RetryMode::Same, state).await
}

async fn retry_thread_message_with_mode(
    app: AppHandle,
    thread_id: Uuid,
    message_id: Uuid,
    mode: RetryMode,
    state: State<'_, AppState>,
) -> Result<ConversationTurn, String> {
    let (content, deep_research) =
        threads::conversation_turn_input(&state.database, thread_id, message_id)
            .map_err(|error| error.to_string())?;
    send_thread_message_with_mode(
        app,
        thread_id,
        Some(message_id),
        content,
        deep_research,
        mode,
        state,
    )
    .await
}

#[tauri::command]
pub fn parse_terminal_command(
    input: String,
) -> Result<crate::runtime::terminal::ParsedTerminalCommand, String> {
    terminal::parse(&input).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn terminal_catalogue() -> Vec<crate::runtime::command_catalogue::CommandDescriptor> {
    crate::runtime::command_catalogue::catalogue()
}

async fn prefetch_public(state: &AppState, source: &str, entity: String) -> Result<(), String> {
    if let Some(reference) = &state.reference {
        if let Some(http) = &state.reference_http {
            crate::sources::sync::run_source(
                reference,
                http,
                source,
                &crate::sources::connector::SourceQuery {
                    start_date: None,
                    end_date: None,
                    entity: Some(entity),
                    force_refresh: false,
                    offline: false,
                },
                &tokio_util::sync::CancellationToken::new(),
            )
            .await
            .map_err(|e| e.to_string())?;
        } else {
            crate::sources::sync::failure(
                reference,
                source,
                "http-client",
                state
                    .reference_http_error
                    .as_deref()
                    .unwrap_or("Public HTTP client unavailable"),
            )
            .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn execute_terminal_command(
    thread_id: Uuid,
    input: String,
    command: String,
    state: State<'_, AppState>,
) -> Result<crate::runtime::terminal::TerminalBlock, String> {
    let parsed = terminal::parse(&command).map_err(|e| e.to_string())?;
    if let Some((source, entity)) = terminal::public_query(&parsed.canonical) {
        prefetch_public(&state, source, entity).await?;
        return terminal::execute_public_and_persist(
            &state.database,
            state.reference.as_deref(),
            state.reference_error.as_deref(),
            thread_id,
            &input,
            &command,
        )
        .map_err(|e| e.to_string());
    }
    if terminal::public_integrity(&parsed.canonical, state.reference.as_deref()) {
        return terminal::execute_public_and_persist(
            &state.database,
            state.reference.as_deref(),
            state.reference_error.as_deref(),
            thread_id,
            &input,
            &command,
        )
        .map_err(|e| e.to_string());
    }
    state.require_portfolio()?;
    integrity::refresh_linked_reference(&state)?;
    if matches!(parsed.canonical, terminal::TerminalCommand::Check { .. }) {
        let run = terminal::prepare_check_run(&state.database, thread_id, &command)
            .map_err(|e| e.to_string())?;
        crate::runtime::run_integrity::synchronize(
            state.database.clone(),
            state.reference.as_deref(),
            state.reference_http.as_deref(),
            run.id,
            &tokio_util::sync::CancellationToken::new(),
        )
        .await
        .map_err(|e| e.to_string())?;
        return terminal::execute_prepared_check(
            &state.database,
            thread_id,
            &input,
            &command,
            run.id,
        )
        .map_err(|e| e.to_string());
    }
    if let terminal::TerminalCommand::Verify { document } = &parsed.canonical {
        let thread = threads::get(&state.database, thread_id)
            .map_err(|e| e.to_string())?
            .ok_or("Thread not found")?;
        let entity: Option<String> = state
            .database
            .with_connection(|c| {
                c.query_row(
                    "SELECT company_id FROM documents WHERE id=?1",
                    [document],
                    |r| r.get(0),
                )
            })
            .map_err(|e| e.to_string())?;
        if let Some(entity) = entity {
            terminal::authorize_scope(&state.database, &thread.scope, &entity)
                .map_err(|e| e.to_string())?;
        }
        crate::runtime::claim_extraction::extract_document(
            &state.database,
            &state.inference,
            document,
            &tokio_util::sync::CancellationToken::new(),
        )
        .await?;
    }
    terminal::execute_and_persist(&state.database, thread_id, &input, &command)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn sync_public_source(
    source_id: String,
    query: crate::sources::connector::SourceQuery,
    request_id: Option<Uuid>,
    state: State<'_, AppState>,
) -> Result<crate::sources::sync::SourceSyncResult, String> {
    let request = manual_refresh::Request::begin(request_id)?;
    if request_id.is_some() {
        state.require_primary_workspace()?;
    }
    let reference = state.reference.as_ref().ok_or_else(|| {
        state
            .reference_error
            .clone()
            .unwrap_or_else(|| "Reference database unavailable".into())
    })?;
    let http = state.reference_http.as_ref().ok_or_else(|| {
        state
            .reference_http_error
            .clone()
            .unwrap_or_else(|| "Public HTTP client unavailable".into())
    })?;
    let result = crate::sources::sync::run_source(
        reference,
        http,
        &source_id,
        &query,
        &request.cancel,
    )
    .await
    .map_err(|e| e.to_string());
    request.finish(result)
}

#[tauri::command]
pub fn list_terminal_blocks(
    thread_id: Uuid,
    state: State<'_, AppState>,
) -> Result<Vec<crate::runtime::terminal::TerminalBlock>, String> {
    terminal::list_blocks(&state.database, thread_id).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn pin_terminal_block(
    thread_id: Uuid,
    block_id: Uuid,
    state: State<'_, AppState>,
) -> Result<crate::runtime::views::ViewManifest, String> {
    terminal::pin_persisted_block(&state.database, thread_id, block_id)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn refresh_pinned_thread(
    thread_id: Uuid,
    state: State<'_, AppState>,
) -> Result<Option<crate::runtime::terminal::PinnedViewRefresh>, String> {
    if let Some((manifest, _)) =
        terminal::pinned_refresh_plan(&state.database, thread_id).map_err(|e| e.to_string())?
    {
        let parsed = terminal::parse(&manifest.title).map_err(|e| e.to_string())?;
        if let Some((source, entity)) = terminal::public_query(&parsed.canonical) {
            prefetch_public(&state, source, entity).await?;
        } else if !terminal::public_integrity(&parsed.canonical, state.reference.as_deref()) {
            state.require_portfolio()?;
        }
    }
    terminal::refresh_pinned_with_reference(
        &state.database,
        state.reference.as_deref(),
        state.reference_error.as_deref(),
        thread_id,
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn promote_terminal_block(
    thread_id: Uuid,
    block_id: Uuid,
    state: State<'_, AppState>,
) -> Result<crate::runtime::terminal::PromotedView, String> {
    state.require_portfolio()?;
    let block = terminal::load_persisted_block(&state.database, thread_id, block_id)
        .map_err(|e| e.to_string())?;
    if terminal::public_query(&block.canonical.canonical).is_some()
        || terminal::public_integrity(&block.canonical.canonical, state.reference.as_deref())
    {
        crate::models::export::require_resolved(
            state
                .reference
                .as_deref()
                .ok_or("Public reference database unavailable")?,
            &block.manifest.scope.portfolio,
        )?;
    }
    let identity = crate::identity::local();
    let database = state.database.clone();
    let evidence = if terminal::public_query(&block.canonical.canonical).is_some()
        || terminal::public_integrity(&block.canonical.canonical, state.reference.as_deref())
    {
        state
            .reference
            .clone()
            .ok_or("Public reference database unavailable")?
    } else {
        database.clone()
    };
    tauri::async_runtime::spawn_blocking(move || {
        terminal::promote_with_evidence(&database, &evidence, thread_id, block_id, identity)
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub fn list_promoted_views(
    thread_id: Uuid,
    state: State<'_, AppState>,
) -> Result<Vec<crate::runtime::terminal::PromotedView>, String> {
    terminal::list_promoted_views(&state.database, thread_id).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn plan_prompt_view(
    thread_id: Uuid,
    prompt: String,
    state: State<'_, AppState>,
) -> Result<terminal::PromptViewPlan, String> {
    terminal::plan_prompt_view(&state.database, thread_id, &prompt)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn list_model_edge_reviews(
    state: State<'_, AppState>,
) -> Result<Vec<edge_reviews::ModelEdgeReview>, String> {
    edge_reviews::pending(&state.database).map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn review_model_edge(
    review_key: String,
    outcome: edge_reviews::EdgeReviewOutcome,
    state: State<'_, AppState>,
) -> Result<edge_reviews::EdgeReviewDecision, String> {
    state.require_portfolio()?;
    let identity = crate::identity::local();
    let database = state.database.clone();
    tauri::async_runtime::spawn_blocking(move || {
        edge_reviews::decide(&database, &review_key, outcome, &identity.user_id)
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub fn merge_entity_alias(
    alias: String,
    entity_id: String,
    state: State<'_, AppState>,
) -> Result<crate::graph::resolution::AliasDecision, String> {
    state.require_portfolio()?;
    crate::graph::resolution::persist_alias(
        &state.database,
        crate::graph::resolution::AliasDecision {
            alias,
            entity_id,
            decided_by: crate::identity::USER_ID.into(),
            decided_at: chrono::Utc::now().timestamp(),
        },
    )
    .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn export_alias_table(
    state: State<'_, AppState>,
) -> Result<crate::graph::resolution::AliasTableExport, String> {
    crate::graph::resolution::export_alias_table(&state.database).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn import_alias_table(
    export: crate::graph::resolution::AliasTableExport,
    state: State<'_, AppState>,
) -> Result<usize, String> {
    state.require_portfolio()?;
    crate::graph::resolution::import_alias_table(&state.database, export)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn save_alias_table_file(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<String>, String> {
    let database = state.database.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let Some(selected) = app
            .dialog()
            .file()
            .add_filter(
                concat!(crate::brand::product_name!(), " alias table"),
                &["json"],
            )
            .set_file_name(crate::brand::ALIASES_FILE)
            .blocking_save_file()
        else {
            return Ok(None);
        };
        let path = selected.into_path().map_err(|error| error.to_string())?;
        let export = crate::graph::resolution::export_alias_table(&database)
            .map_err(|error| error.to_string())?;
        let bytes = serde_json::to_vec_pretty(&export).map_err(|error| error.to_string())?;
        std::fs::write(&path, bytes).map_err(|error| error.to_string())?;
        Ok(Some(path.to_string_lossy().into_owned()))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn save_original_evidence(
    app: AppHandle,
    document_id: String,
    state: State<'_, AppState>,
) -> Result<Option<String>, String> {
    state.require_portfolio()?;
    let database = state.database.clone();
    let root = crate::workspace::root().map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        let (name, bytes) = crate::runtime::docx::read_original(&database, &root, &document_id)
            .map_err(|e| e.to_string())?;
        let Some(selected) = app
            .dialog()
            .file()
            .add_filter("Original Word document", &["docx"])
            .set_file_name(&name)
            .blocking_save_file()
        else {
            return Ok(None);
        };
        let path = selected.into_path().map_err(|e| e.to_string())?;
        std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
        Ok(Some(path.to_string_lossy().into_owned()))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn import_alias_table_file(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<usize>, String> {
    state.require_portfolio()?;
    let database = state.database.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let Some(selected) = app
            .dialog()
            .file()
            .add_filter(
                concat!(crate::brand::product_name!(), " alias table"),
                &["json"],
            )
            .blocking_pick_file()
        else {
            return Ok(None);
        };
        let path = selected.into_path().map_err(|error| error.to_string())?;
        let metadata = std::fs::metadata(&path).map_err(|error| error.to_string())?;
        if metadata.len() > 5 * 1024 * 1024 {
            return Err("alias table exceeds the 5 MB limit".into());
        }
        let bytes = std::fs::read(&path).map_err(|error| error.to_string())?;
        let export: crate::graph::resolution::AliasTableExport =
            serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
        let imported = crate::graph::resolution::import_alias_table(&database, export)
            .map_err(|error| error.to_string())?;
        Ok(Some(imported))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub fn latest_run(
    thread_id: Uuid,
    state: State<'_, AppState>,
) -> Result<Option<crate::runtime::run::PersistedRun>, String> {
    preflight::latest_for_thread(&state.database, thread_id).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn run_preflight(
    thread_id: Uuid,
    state: State<'_, AppState>,
) -> Result<crate::runtime::run::PersistedRun, String> {
    state.require_portfolio()?;
    preflight::run_for_thread(&state.database, thread_id).map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn run_detection(
    app: AppHandle,
    run_id: Uuid,
    state: State<'_, AppState>,
) -> Result<crate::runtime::run::PersistedRun, String> {
    state.require_portfolio()?;
    let cancel = tokio_util::sync::CancellationToken::new();
    crate::runtime::run_integrity::synchronize(
        state.database.clone(),
        state.reference.as_deref(),
        state.reference_http.as_deref(),
        run_id,
        &cancel,
    )
    .await
    .map_err(|e| e.to_string())?;
    let _ = app.emit("sweep-synced", run_id);
    let result = surveillance::run_to_review_with_inference(
        &state.database,
        &state.inference,
        run_id,
        &tokio_util::sync::CancellationToken::new(),
    )
    .await;
    let _ = app.emit("inference-status-changed", state.inference.status());
    result.map_err(|error| error.to_string())
}

#[tauri::command]
pub fn replay_pinned_run(
    run_id: Uuid,
    state: State<'_, AppState>,
) -> Result<crate::runtime::run::PersistedRun, String> {
    state.require_portfolio()?;
    crate::runtime::run::replay_pinned(&state.database, run_id).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn list_findings(run_id: Uuid, state: State<'_, AppState>) -> Result<Vec<Finding>, String> {
    findings::list_for_run(&state.database, run_id).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn dismiss_finding(
    run_id: Uuid,
    finding_fingerprint: String,
    reason: String,
    state: State<'_, AppState>,
) -> Result<crate::runtime::findings::FindingDismissal, String> {
    state.require_portfolio()?;
    findings::dismiss(
        &state.database,
        run_id,
        &finding_fingerprint,
        &reason,
        crate::identity::USER_ID,
        None,
    )
    .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn add_finding_note(
    finding_fingerprint: String,
    period: Option<String>,
    note: String,
    state: State<'_, AppState>,
) -> Result<crate::runtime::findings::FindingNote, String> {
    state.require_portfolio()?;
    findings::add_note(
        &state.database,
        &finding_fingerprint,
        period.as_deref(),
        &note,
        crate::identity::USER_ID,
    )
    .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn list_finding_notes(
    finding_fingerprint: String,
    state: State<'_, AppState>,
) -> Result<Vec<crate::runtime::findings::FindingNote>, String> {
    findings::notes(&state.database, &finding_fingerprint).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn import_portfolio_workbook(
    app: AppHandle,
    file_name: String,
    bytes: Vec<u8>,
    sheet: Option<String>,
    state: State<'_, AppState>,
) -> Result<workbook::ImportedWorkbook, String> {
    state.require_portfolio()?;
    if !file_name.to_ascii_lowercase().ends_with(".xlsx") {
        return Err("portfolio import accepts .xlsx workbooks only".into());
    }
    let portfolio =
        workbook::parse_portfolio(&bytes, sheet.as_deref()).map_err(|error| error.to_string())?;
    let content_hash = hex::encode(sha2::Sha256::digest(&bytes));
    let relative_path = std::path::PathBuf::from("imports").join(format!("{content_hash}.xlsx"));
    let app_data_dir = crate::workspace::root()
        .map_err(|error| error.to_string())?;
    let absolute_path = app_data_dir.join(&relative_path);
    if let Some(parent) = absolute_path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    std::fs::write(&absolute_path, &bytes).map_err(|error| error.to_string())?;
    let document_id =
        match workbook::persist_portfolio(&state.database, &relative_path, &bytes, &portfolio) {
            Ok(document_id) => document_id,
            Err(error) => {
                let _ = std::fs::remove_file(&absolute_path);
                return Err(error.to_string());
            }
        };
    let display_name=file_name.rsplit(['/', '\\']).next().unwrap_or("Portfolio.xlsx");
    state.database.with_connection(|db|db.execute(
        "INSERT INTO library_files(document_id,title,origin,collection) VALUES(?1,?2,'Upload','upload')
         ON CONFLICT(document_id) DO UPDATE SET hidden=0",
        rusqlite::params![document_id,display_name])).map_err(|e|e.to_string())?;
    Ok(workbook::ImportedWorkbook {
        document_id,
        portfolio,
    })
}

#[tauri::command]
pub async fn import_local_pdf(
    app: AppHandle,
    file_name: String,
    company_id: String,
    bytes: Vec<u8>,
    page_count: u32,
    chunks: Vec<crate::runtime::pdf::PdfTextChunk>,
    state: State<'_, AppState>,
) -> Result<crate::runtime::pdf::ImportedPdf, String> {
    state.require_portfolio()?;
    let app_data_dir = crate::workspace::root()
        .map_err(|error| error.to_string())?;
    let queue = state.index_queue.clone();
    let event_file_name = file_name.clone();
    let total = chunks.len();
    let _ = app.emit(
        "index:progress",
        serde_json::json!({
            "state": "queued",
            "fileName": event_file_name,
            "current": 0,
            "total": total,
            "message": "Waiting for the bounded local indexing worker",
        }),
    );
    let _permit = queue
        .acquire_owned()
        .await
        .map_err(|_| "local indexing worker is unavailable".to_owned())?;
    let _ = app.emit(
        "index:progress",
        serde_json::json!({
            "state": "running",
            "fileName": event_file_name,
            "current": 0,
            "total": total,
            "message": "Building lexical and local vector search data",
        }),
    );
    let database = state.database.clone();
    let progress_app = app.clone();
    let progress_file_name = file_name.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        crate::runtime::pdf::import_with_progress(
            &database,
            &app_data_dir,
            &file_name,
            &company_id,
            &bytes,
            page_count,
            chunks,
            |current, total| {
                let _ = progress_app.emit(
                    "index:progress",
                    serde_json::json!({
                        "state": "running",
                        "fileName": progress_file_name,
                        "current": current,
                        "total": total,
                        "message": "Building lexical and local vector search data",
                    }),
                );
            },
        )
    })
    .await
    .map_err(|error| error.to_string())?;
    match result {
        Ok(mut imported) => {
            let import_note = imported
                .document_id
                .starts_with("local-docx:")
                .then(|| imported.relationship_extraction_message.clone());
            let extraction_app = app.clone();
            let extraction_file_name = event_file_name.clone();
            let _ = app.emit(
                "index:progress",
                serde_json::json!({
                    "state": "running",
                    "fileName": event_file_name,
                    "current": 0,
                    "total": total,
                    "message": "Checking document prose for explicit relationships",
                }),
            );
            let extraction = crate::runtime::relationship_extraction::extract_document(
                &state.database,
                &state.inference,
                &imported.document_id,
                &tokio_util::sync::CancellationToken::new(),
                move |current, total| {
                    let _ = extraction_app.emit(
                        "index:progress",
                        serde_json::json!({
                            "state": "running",
                            "fileName": extraction_file_name,
                            "current": current,
                            "total": total,
                            "message": "Checking document prose for explicit relationships",
                        }),
                    );
                },
            )
            .await;
            let claim_message = crate::runtime::claim_extraction::extract_document(
                &state.database,
                &state.inference,
                &imported.document_id,
                &tokio_util::sync::CancellationToken::new(),
            )
            .await
            .unwrap_or_else(|error| format!("Claim extraction not checked: {error}"));
            match extraction {
                Ok(outcome) => {
                    imported.model_edges_queued = outcome.edges_queued;
                    imported.relationship_extraction_message = outcome.message;
                }
                Err(error) => {
                    imported.relationship_extraction_message = format!(
                        "Local search is ready, but relationship extraction failed loudly: {error}"
                    );
                }
            }
            let _ = app.emit("inference-status-changed", state.inference.status());
            imported
                .relationship_extraction_message
                .push_str(&format!(" {claim_message}"));
            if let Some(note) = import_note {
                imported.relationship_extraction_message =
                    format!("{note} {}", imported.relationship_extraction_message);
            }
            let _ = app.emit(
                "index:progress",
                serde_json::json!({
                    "state": "complete",
                    "fileName": event_file_name,
                    "current": total,
                    "total": total,
                    "message": imported.relationship_extraction_message,
                }),
            );
            Ok(imported)
        }
        Err(error) => {
            let _ = app.emit(
                "index:progress",
                serde_json::json!({
                    "state": "failed",
                    "fileName": event_file_name,
                    "current": 0,
                    "total": total,
                    "message": error.to_string(),
                }),
            );
            Err(error.to_string())
        }
    }
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn import_thread_pdf(
    app: AppHandle,
    thread_id: Uuid,
    file_name: String,
    bytes: Vec<u8>,
    page_count: u32,
    chunks: Vec<crate::runtime::pdf::PdfTextChunk>,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let app_data_dir = crate::workspace::root()
        .map_err(|error| error.to_string())?;
    let total = chunks.len();
    let event_file_name = file_name.clone();
    let _ = app.emit(
        "index:progress",
        serde_json::json!({
            "state": "queued",
            "fileName": event_file_name,
            "current": 0,
            "total": total,
            "message": "Waiting for the bounded local indexing worker",
        }),
    );
    let _permit = state
        .index_queue
        .clone()
        .acquire_owned()
        .await
        .map_err(|_| "local indexing worker is unavailable".to_owned())?;
    let database = state.database.clone();
    let progress_app = app.clone();
    let progress_file_name = file_name.clone();
    let imported = tauri::async_runtime::spawn_blocking(move || {
        crate::runtime::pdf::import_thread_attachment_with_progress(
            &database,
            &app_data_dir,
            &file_name,
            &bytes,
            page_count,
            chunks,
            |current, total| {
                let _ = progress_app.emit(
                    "index:progress",
                    serde_json::json!({
                        "state": "running",
                        "fileName": progress_file_name,
                        "current": current,
                        "total": total,
                        "message": "Building lexical and local vector search data",
                    }),
                );
            },
        )
    })
    .await
    .map_err(|error| error.to_string())?
    .map_err(|error| error.to_string())?;
    let document_id = imported.document_id;
    state
        .database
        .with_connection(|connection| {
            connection.execute(
                "INSERT INTO thread_documents (thread_id, document_id, attached_at)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(thread_id, document_id) DO NOTHING",
                rusqlite::params![
                    thread_id.to_string(),
                    document_id,
                    chrono::Utc::now().timestamp(),
                ],
            )?;
            Ok(())
        })
        .map_err(|error| error.to_string())?;
    let _ = app.emit(
        "index:progress",
        serde_json::json!({
            "state": "complete",
            "fileName": event_file_name,
            "current": total,
            "total": total,
            "message": "Attached PDF indexed locally for this thread",
        }),
    );
    Ok(document_id)
}

#[tauri::command]
pub fn import_manual_portfolio_entities(
    names: Vec<String>,
    state: State<'_, AppState>,
) -> Result<Vec<crate::runtime::workbook::WorkbookEntity>, String> {
    state.require_portfolio()?;
    workbook::persist_manual_entities(&state.database, names).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn import_pasted_table(
    app: AppHandle,
    thread_id: Uuid,
    raw: String,
    cells: Vec<Vec<String>>,
    entity_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<crate::runtime::paste::PastedTable, String> {
    state.require_portfolio()?;
    let app_data_dir = crate::workspace::root()
        .map_err(|error| error.to_string())?;
    crate::runtime::paste::import(
        &state.database,
        &app_data_dir,
        thread_id,
        raw,
        cells,
        entity_id,
    )
}

#[tauri::command]
pub async fn read_evidence_pdf(
    app: AppHandle,
    document_id: String,
    state: State<'_, AppState>,
) -> Result<Vec<u8>, String> {
    let app_data_dir = crate::workspace::root()
        .map_err(|error| error.to_string())?;
    crate::runtime::pdf::read_bytes(&state.database, &app_data_dir, &document_id)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn export_findings_workbook(
    run_id: Uuid,
    state: State<'_, AppState>,
) -> Result<Vec<u8>, String> {
    state.require_portfolio()?;
    integrity::refresh_linked_reference(&state)?;
    let run = crate::runtime::run::get(&state.database, run_id)
        .map_err(|e| e.to_string())?
        .ok_or("Run not found")?;
    crate::models::export::require_resolved(&state.database, &run.scope)?;
    let findings =
        findings::list_for_run(&state.database, run_id).map_err(|error| error.to_string())?;
    workbook::export_findings(&findings).map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn save_report_export(
    app: AppHandle,
    run_id: Uuid,
    title: String,
    state: State<'_, AppState>,
) -> Result<Option<report::SavedReport>, String> {
    state.require_portfolio()?;
    integrity::refresh_linked_reference(&state)?;
    let database = state.database.clone();
    let identity = crate::identity::local();
    tauri::async_runtime::spawn_blocking(move || {
        let Some(selected) = app.dialog().file().blocking_pick_folder() else {
            return Ok(None);
        };
        let base = selected.into_path().map_err(|error| error.to_string())?;
        let export = report::build_for_run(&database, run_id, &title, identity)
            .map_err(|error| error.to_string())?;
        let directory = unique_report_directory(&base, &title, run_id)?;
        std::fs::create_dir(&directory).map_err(|error| error.to_string())?;
        let receipt =
            serde_json::to_vec_pretty(&export.receipt).map_err(|error| error.to_string())?;
        let outputs: [(&str, &[u8]); 4] = [
            ("report.docx", &export.docx),
            ("report.pdf", &export.pdf),
            ("findings.xlsx", &export.workbook),
            ("verification-receipt.json", &receipt),
        ];
        for (name, bytes) in outputs {
            if let Err(error) = std::fs::write(directory.join(name), bytes) {
                for written in [
                    "report.docx",
                    "report.pdf",
                    "findings.xlsx",
                    "verification-receipt.json",
                ] {
                    let _ = std::fs::remove_file(directory.join(written));
                }
                let _ = std::fs::remove_dir(&directory);
                return Err(error.to_string());
            }
        }
        report::mark_exported(&database, run_id, &export).map_err(|error| error.to_string())?;
        Ok(Some(report::SavedReport {
            directory: directory.to_string_lossy().into_owned(),
            files: outputs.iter().map(|(name, _)| (*name).to_owned()).collect(),
        }))
    })
    .await
    .map_err(|error| error.to_string())?
}

fn unique_report_directory(
    base: &std::path::Path,
    title: &str,
    run_id: Uuid,
) -> Result<std::path::PathBuf, String> {
    if !base.is_dir() {
        return Err("selected export location is not a directory".into());
    }
    let mut slug = title
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    slug.truncate(60);
    if slug.is_empty() {
        slug = "report".into();
    }
    let run = run_id.simple().to_string();
    let stem = format!("{}-{slug}-{}", crate::brand::ID, &run[..8]);
    for suffix in 1..=1_000_u16 {
        let name = if suffix == 1 {
            stem.clone()
        } else {
            format!("{stem}-{suffix}")
        };
        let candidate = base.join(name);
        if !candidate.exists() {
            return Ok(candidate);
        }
    }
    Err("could not allocate a unique report directory".into())
}

#[cfg(test)]
mod cancellation_tests {
    use super::*;

    #[test]
    fn replacing_and_dropping_an_active_conversation_is_safe() {
        let active = std::sync::Arc::new(std::sync::Mutex::new(std::collections::BTreeMap::new()));
        let thread_id = Uuid::new_v4();
        let first = tokio_util::sync::CancellationToken::new();
        let first_guard = ActiveConversationGuard::register(
            active.clone(),
            thread_id,
            Uuid::new_v4(),
            first.clone(),
        )
        .unwrap();
        let second = tokio_util::sync::CancellationToken::new();
        let second_guard = ActiveConversationGuard::register(
            active.clone(),
            thread_id,
            Uuid::new_v4(),
            second.clone(),
        )
        .unwrap();
        assert!(first.is_cancelled());
        assert!(!second.is_cancelled());
        drop(first_guard);
        assert_eq!(active.lock().unwrap().len(), 1);
        drop(second_guard);
        assert!(active.lock().unwrap().is_empty());
    }

    #[test]
    fn thread_report_source_preserves_gaps_without_a_model() {
        let database = crate::index::database::Database::open_in_memory().unwrap();
        let thread = crate::runtime::threads::create(
            &database,
            crate::contracts::NewThreadInput {
                title: "Report source".into(),
                scope: "ACME".into(),
                period: None,
                kind: crate::contracts::ThreadKind::Review,
            },
        )
        .unwrap();
        crate::runtime::threads::append_grounded_message(
            &database,
            thread.id,
            "Evidence review",
            &crate::contracts::GroundedAnswer {
                claims: Vec::new(),
                cards: Vec::new(),
                charts: Vec::new(),
                unsupported: vec!["FY2021 filing is missing".into()],
                coverage: crate::contracts::GroundingCoverage::default(),
            },
        )
        .unwrap();
        let dataset = thread_document_dataset_scoped(&database, thread.id, None).unwrap();
        assert_eq!(dataset.gaps.len(), 1);
        assert!(dataset.gaps[0].reason.contains("FY2021"));
        assert!(dataset.methodology.contains("no model call"));
    }

    #[test]
    fn workspace_report_source_resolves_company_and_period_options_without_a_thread() {
        let database = crate::index::database::Database::open_in_memory().unwrap();
        database
            .with_connection(|connection| crate::index::sample::seed(connection))
            .unwrap();
        let mut options = crate::documents::compose::default_options(
            crate::contracts::DocumentTemplateId::IntegrityReview,
        );
        options.entity_id = Some("Example Meridian Materials".into());
        options.period_start = Some("FY2023".into());
        options.period_end = Some("FY2024".into());

        let dataset = document_dataset_scoped(&database, None, Some(&options)).unwrap();
        assert!(!dataset.provenance.is_empty());
        assert!(dataset.provenance.iter().all(|card| {
            card.series_key.as_ref().is_some_and(|key| {
                key.entity_id == "sample-meridian-materials"
                    && matches!(key.period.as_str(), "FY2023" | "FY2024")
            })
        }));
    }

    #[test]
    fn terminal_export_source_keeps_the_exact_rows_and_citations() {
        let database = crate::index::database::Database::open_in_memory().unwrap();
        let thread = crate::runtime::threads::create(
            &database,
            crate::contracts::NewThreadInput {
                title: "Terminal export".into(),
                scope: "ACME".into(),
                period: Some("FY2025".into()),
                kind: crate::contracts::ThreadKind::Terminal,
            },
        )
        .unwrap();
        database
            .with_connection(|connection| {
                connection.execute_batch(
                    "INSERT INTO entities(id,kind,canonical_name,in_portfolio)
                     VALUES('acme','company','ACME',1);
                     INSERT INTO documents(id,source,company_id,backend_record_id,content_hash,fetched_at)
                     VALUES('doc','local','acme','doc-record','hash',100);
                     INSERT INTO facts(
                       backend_record_id,company_id,metric,period,value,unit,source_document_id,
                       source_page,source_bbox,fetched_at,adapter_id,adapter_version
                     ) VALUES(
                       'fact','acme','revenue','FY2025','412','SARm','doc',7,
                       '{\"x1\":0.1,\"y1\":0.2,\"x2\":0.8,\"y2\":0.3}',100,'fixture','1'
                     );",
                )
            })
            .unwrap();
        let block = crate::runtime::terminal::execute_and_persist(
            &database,
            thread.id,
            "ACME FA FY2025",
            "ACME FA FY2025",
        )
        .unwrap();
        let directory = tempfile::tempdir().unwrap();
        let source =
            persist_terminal_document_source(&database, directory.path(), thread.id, block.id)
                .unwrap();

        assert_eq!(source.dataset.rows.len(), 1);
        assert_eq!(source.dataset.provenance.len(), 1);
        assert_eq!(
            source.dataset.provenance[0]
                .citation
                .as_ref()
                .map(|citation| citation.document_id.as_str()),
            Some("doc")
        );
        assert!(
            source.dataset.rows[0]
                .iter()
                .any(|cell| matches!(cell, CellValue::Exact { value, .. } if value == "412"))
        );
        assert_eq!(source.plan.parameters["blockId"], block.id.to_string());
    }
}
