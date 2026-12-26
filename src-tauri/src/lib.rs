pub mod brand;
pub mod charts;
pub mod checks;
mod ledger;
mod watchlist;
mod company;
mod reports;
mod workflows;
mod egress;
mod model_packs;
mod file_hash;
#[cfg(any(feature="pp-ocr",feature="agent-voice"))]
mod onnx;
mod workspace;
mod schedule;
mod pilot;
mod mcp;
mod calls;
pub mod voice;
mod insights;
pub mod commands;
pub mod concepts;
pub mod contracts;
pub mod coverage;
mod desk;
mod thread_materials;
pub mod documents;
pub mod graph;
mod identity;
pub mod index;
pub mod library;
pub mod llm;
pub mod models;
pub mod opendata;
pub mod playbooks;
pub mod research;
pub mod runtime;
pub mod skills;
pub mod sources;

#[cfg(test)]
pub(crate) mod test_http;

use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, RwLock, atomic::AtomicBool},
};

use index::database::Database;
use tauri::{Emitter, Manager};
use tauri_plugin_notification::NotificationExt;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

#[derive(Clone)]
pub struct ActiveConversation {
    pub message_id: Uuid,
    pub cancellation: CancellationToken,
}

pub struct AppState {
    pub database: Arc<Database>,
    pub portfolio_error: Option<String>,
    pub reference: Option<Arc<Database>>,
    pub reference_error: Option<String>,
    pub reference_http: Option<Arc<sources::http::HttpClient>>,
    pub reference_http_error: Option<String>,
    pub reindex: Arc<RwLock<runtime::reindex::ReindexStatus>>,
    pub inference: Arc<llm::preflight::InferenceManager>,
    pub inference_queue: Arc<tokio::sync::Semaphore>,
    pub index_queue: Arc<tokio::sync::Semaphore>,
    pub trend_refresh_running: Arc<AtomicBool>,
    pub active_conversations: Arc<Mutex<BTreeMap<Uuid, ActiveConversation>>>,
    pub document_cancellations: Arc<Mutex<BTreeMap<Uuid, CancellationToken>>>,
}

impl AppState {
    fn new(
        stores: index::stores::Stores,
        reindex: Arc<RwLock<runtime::reindex::ReindexStatus>>,
    ) -> Self {
        let inference = Arc::new(
            llm::preflight::InferenceManager::from_environment_and_database(&stores.portfolio),
        );
        let (reference_http, reference_http_error) = match stores
            .reference
            .clone()
            .map(|reference| {
                sources::http::HttpClient::for_workspace(reference, stores.portfolio.clone())
            })
            .transpose()
        {
            Ok(client) => (client.map(Arc::new), None),
            Err(error) => (None, Some(error.to_string())),
        };
        Self {
            database: stores.portfolio,
            portfolio_error: stores.portfolio_error,
            reference: stores.reference,
            reference_error: stores.reference_error,
            reference_http,
            reference_http_error,
            reindex,
            inference: inference.clone(),
            inference_queue: inference.queue(),
            index_queue: Arc::new(tokio::sync::Semaphore::new(1)),
            trend_refresh_running: Arc::new(AtomicBool::new(false)),
            active_conversations: Arc::new(Mutex::new(BTreeMap::new())),
            document_cancellations: Arc::new(Mutex::new(BTreeMap::new())),
        }
    }

    fn online(&self) -> bool {
        self.reference_http
            .as_ref()
            .is_some_and(|client| !client.offline())
    }

    fn background_fetches(&self) -> Option<(Arc<Database>, Arc<sources::http::HttpClient>)> {
        if !self.online() {
            return None;
        }
        Some((self.reference.clone()?, self.reference_http.clone()?))
    }

    pub fn require_portfolio(&self) -> Result<(), String> {
        match &self.portfolio_error {
            Some(error) => Err(format!(
                "Portfolio database unavailable: {error}. Public reference data remains independent. Repair the portfolio before saving portfolio changes."
            )),
            None => Ok(()),
        }
    }

    pub fn require_primary_workspace(&self) -> Result<(), String> {
        if self.database.active_workspace() == contracts::WorkspaceId::Sample {
            Err("Public network access is disabled in the sample workspace. Return to your workspace to use connected data.".into())
        } else {
            Ok(())
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    if std::env::args_os().nth(1).is_some_and(|arg|arg=="--run-due"){
        if let Err(e)=schedule::run_due(){eprintln!("{e}");std::process::exit(1);}
        return;
    }
    let mut builder = tauri::Builder::default();

    #[cfg(desktop)]
    {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
                let _ = window.set_focus();
            }
        }));
    }

    builder
        .on_page_load(|window, _payload| {
            if window.label() == pilot::floating::LABEL {
                pilot::floating::stop(pilot::floating::LABEL);
            }
            if window.label() == "main" {
                let _ = pilot::floating::dismiss(window.app_handle());
                pilot::escape::end(None);
                calls::page_closed();
                model_packs::cancel_model_download();
                commands::manual_refresh::page_closed();
            }
        })
        .on_window_event(|window,event|{
            if window.label()==pilot::floating::LABEL {
                match event {
                    tauri::WindowEvent::CloseRequested { .. } => pilot::floating::stop(pilot::floating::LABEL),
                    tauri::WindowEvent::Destroyed => pilot::floating::closed(window.app_handle()),
                    _ => {}
                }
            }
            if window.label()=="main" && matches!(event,tauri::WindowEvent::Destroyed) {
                let _ = pilot::floating::dismiss(window.app_handle());
                pilot::escape::end(None);
                calls::page_closed();
                model_packs::cancel_model_download();
                commands::manual_refresh::page_closed();
            }
        })
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_window_state::Builder::default().with_denylist(&[pilot::floating::LABEL]).build())
        .setup(|app| {
            #[cfg(any(feature = "pp-ocr", feature = "agent-voice"))]
            if let Ok(resources) = app.path().resource_dir() {
                onnx::set_resource_dir(resources);
            }
            let app_data_dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&app_data_dir)?;
            app.manage(schedule::desktop_guard(&app_data_dir).map_err(std::io::Error::other)?);
            let app_data_dir=workspace::initialize(app_data_dir).map_err(std::io::Error::other)?;
            let stores = index::stores::Stores::open(&app_data_dir)
                .map_err(|error| std::io::Error::other(error.to_string()))?;
            if stores.portfolio_error.is_none() {
                pilot::recover(&stores.portfolio).map_err(std::io::Error::other)?;
            }
            let reindex_requested =
                stores.portfolio_error.is_none() && Database::reindex_requested(&app_data_dir);
            let reindex = Arc::new(RwLock::new(if reindex_requested {
                runtime::reindex::ReindexStatus::running()
            } else {
                runtime::reindex::ReindexStatus::idle()
            }));
            if let Some(db)=stores.reference.clone() {
                egress::install(db,stores.portfolio.clone()).map_err(std::io::Error::other)?;
            }
            let state = AppState::new(stores, reindex.clone());
            let inference = state.inference.clone();
            let background = state.background_fetches();
            app.manage(state);
            insights::start_folder_monitor(app.handle().clone());

            {
                let coverage_state = app.state::<AppState>();
                if let Some(reference) = coverage_state.reference.clone() {
                    coverage::government::seed(&reference).map_err(std::io::Error::other)?;
                    let _ = coverage::sync::seed_static(&reference);
                }
            }

            if let Some((reference, http)) = background.filter(|_|egress::started() && egress::saudi_enabled()) {
                let discovery_reference = reference.clone();
                let discovery_http = http.clone();
                let discovery_handle = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    while !discovery_http.offline() {
                        match coverage::government::run_session(&discovery_reference, &discovery_http, None, 500).await {
                            Ok(count) if count > 0 => {
                                let _ = discovery_handle.emit("pack-updated", "government-discovery");
                            }
                            Err(error) => eprintln!("Government discovery session: {error}"),
                            _ => {}
                        }
                        tokio::time::sleep(std::time::Duration::from_secs(60)).await;
                    }
                });
                let pack_handle = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    if http.offline() {
                        return;
                    }
                    let _ = coverage::sync::refresh_datasaudi(&reference, &http, false, false).await;
                    if !http.offline() {
                        let _ = coverage::fetch::refresh_pinned(&reference, &http, false).await;
                    }
                    if !http.offline()
                        && opendata::packs::sync::needs_launch_refresh(&reference)
                    {
                        let _ = opendata::packs::sync::refresh(
                            Some(&pack_handle), &reference, &http, Some("p0"), false, &CancellationToken::new(),
                        ).await;
                    }
                });
            }

            if !app.state::<AppState>().online() {
                inference.defer_probe();
            } else if inference.should_probe() {
                let inference_handle = app.handle().clone();
                let inference_database = app.state::<AppState>().database.clone();
                let inference_document_dir = app_data_dir.clone();
                let inference_cancellations = app
                    .state::<AppState>()
                    .document_cancellations
                    .clone();
                let probe_inference = inference.clone();
                tauri::async_runtime::spawn(async move {
                    let status = probe_inference.refresh(&inference_database).await;
                    let ready = status.state == llm::preflight::InferenceState::Ready;
                    let _ = inference_handle.emit("inference-status-changed", status);
                    if ready {
                        for job in documents::job::resumable(&inference_database)
                            .unwrap_or_default()
                            .into_iter()
                            .filter(|job| {
                                job.state == documents::job::DocumentJobState::Enriching
                            })
                        {
                            commands::spawn_document_enrichment(
                                inference_handle.clone(),
                                inference_database.clone(),
                                inference_document_dir.clone(),
                                probe_inference.clone(),
                                inference_cancellations.clone(),
                                job.id,
                            );
                        }
                    }
                });
            }

            if reindex_requested {
                let reindex_handle = app.handle().clone();
                let reindex_dir = app_data_dir.clone();
                let database_path = app_data_dir.join(crate::brand::DATABASE);
                tauri::async_runtime::spawn_blocking(move || {
                    let next =
                        match Database::apply_requested_reindex_at(&database_path, &reindex_dir) {
                            Ok(true) => runtime::reindex::ReindexStatus::complete(),
                            Ok(false) => runtime::reindex::ReindexStatus::idle(),
                            Err(error) => runtime::reindex::ReindexStatus::failed(error),
                        };
                    *reindex.write().expect("reindex status lock poisoned") = next.clone();
                    let _ = reindex_handle.emit("reindex-status-changed", next);
                });
            }

            let document_handle = app.handle().clone();
            let document_database = app.state::<AppState>().database.clone();
            let document_cancellations = app
                .state::<AppState>()
                .document_cancellations
                .clone();
            let document_dir = app_data_dir.clone();
            let document_inference = inference.clone();
            tauri::async_runtime::spawn(async move {
                let jobs = documents::job::resumable(&document_database).unwrap_or_default();
                for job in jobs {
                    let result = match job.state {
                        documents::job::DocumentJobState::Running => {
                            let database = document_database.clone();
                            let directory = document_dir.clone();
                            tauri::async_runtime::spawn_blocking(move || {
                                documents::job::resume_running(&database, &directory, job.id)
                                    .map_err(|error| error.to_string())
                            })
                            .await
                            .map_err(|error| error.to_string())
                            .and_then(|result| result)
                        }
                        documents::job::DocumentJobState::Enriching
                            if document_inference.status().state
                                == llm::preflight::InferenceState::Ready =>
                        {
                            let job_id = job.id;
                            let cancellation = CancellationToken::new();
                            let progress_handle = document_handle.clone();
                            let registered = {
                                let mut active = document_cancellations
                                    .lock()
                                    .expect("document cancellation lock poisoned");
                                if active.contains_key(&job_id) {
                                    false
                                } else {
                                    active.insert(job_id, cancellation.clone());
                                    true
                                }
                            };
                            if !registered {
                                continue;
                            }
                            let result = documents::enrich::execute(
                                &document_database,
                                &document_dir,
                                document_inference.clone(),
                                job_id,
                                &cancellation,
                                move |progress| {
                                    let _ = progress_handle.emit("document-progress", progress);
                                },
                            )
                            .await
                            .map_err(|error| error.to_string());
                            document_cancellations
                                .lock()
                                .expect("document cancellation lock poisoned")
                                .remove(&job_id);
                            result
                        }
                        documents::job::DocumentJobState::Enriching => {
                            let _ = document_handle.emit(
                                "document-progress-error",
                                serde_json::json!({
                                    "jobId": job.id,
                                    "error": "Wording enrichment is paused until the configured model is ready."
                                }),
                            );
                            continue;
                        }
                        _ => continue,
                    };
                    match result {
                        Ok(result) => {
                            if result.job.improve_wording {
                                let _ = document_handle.emit(
                                    "document-artifacts-updated",
                                    serde_json::json!({
                                        "jobId": result.job.id,
                                        "threadId": result.job.thread_id,
                                        "artifactV2": result.job.artifact_v2,
                                    }),
                                );
                                continue;
                            }
                            let _ = document_handle.emit(
                                "document-progress",
                                documents::job::DocumentProgress {
                                    job_id: result.job.id,
                                    phase: "completed".into(),
                                    done: 8,
                                    total: 8,
                                    node_id: None,
                                    eta_seconds: Some(0),
                                },
                            );
                        }
                        Err(error) => {
                            let _ = document_handle.emit(
                                "document-progress-error",
                                serde_json::json!({
                                    "jobId": job.id, "error": error.to_string(),
                                }),
                            );
                        }
                    }
                }
            });

            let automation_handle = app.handle().clone();
            let automation_database = app.state::<AppState>().database.clone();
            tauri::async_runtime::spawn(async move {
                let mut interval = tokio::time::interval(std::time::Duration::from_secs(60));
                interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                loop {
                    interval.tick().await;
                    let database = automation_database.clone();
                    let reference=automation_handle.state::<AppState>().reference.clone();
                    let http=automation_handle.state::<AppState>().reference_http.clone();
                    let result = tauri::async_runtime::spawn_blocking(move || {
                        let now=chrono::Utc::now().timestamp();
                        let sources=runtime::run_integrity::Sources {
                            portfolio:&database, reference:reference.as_deref(), http:http.as_deref()
                        };
                        let workflows=workflows::run_due(sources,now);
                        (runtime::automation::run_scheduled(sources,now),workflows)
                    })
                    .await;
                    let Ok((legacy,scheduled)) = result else {continue;};
                    if let Ok(titles)=scheduled {
                        for title in titles {
                            let _=automation_handle.notification().builder().title(&title).body("Ready to review on the Desk.").show();
                            let _=automation_handle.emit("workflow-changed",());
                        }
                    }
                    let Ok(notices)=legacy else {continue;};
                    for notice in notices {
                        if automation_handle
                            .notification()
                            .builder()
                            .title(&notice.title)
                            .body(&notice.body)
                            .show()
                            .is_ok()
                        {
                            let _ = runtime::automation::mark_notified(
                                &automation_database,
                                notice.automation_id,
                                chrono::Utc::now().timestamp(),
                            );
                        }
                        let _ = automation_handle.emit("automation-event", &notice);
                    }
                }
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::health,
            commands::readiness,
            commands::sync_public_source,
            commands::manual_refresh::cancel_source_refresh,
            commands::check_coverage,
            commands::source_matrix,
            commands::freshness_map,
            commands::run_check_suite,
            commands::list_check_results,
            commands::list_suites,
            commands::save_suite,
            commands::list_disagreements,
            commands::resolve_disagreement,
            commands::list_reference_links,
            commands::list_reference_alias_candidates,
            commands::review_reference_alias,
            commands::adopt_reference_alias,
            commands::link_reference_entity,
            commands::refresh_reference_links,
            commands::trace_value,
            commands::citation_details,
            commands::reindex_status,
            commands::inference_status,
            commands::inference_configuration,
            commands::refresh_inference_status,
            commands::quick_inference_status,
            commands::configure_local_inference,
            commands::save_egress_log,
            commands::egress_summary,
            commands::list_threads,
            commands::create_thread,
            commands::workspace_state,
            commands::switch_workspace,
            commands::reset_sample_workspace,
            desk::desk_changes_since,
            ledger::claims_list,
            ledger::claim_detail,
            ledger::thread::review_claim_in_thread,
            ledger::claim_decide,
            ledger::run_ledger_checks,
            ledger::export_claims,
            watchlist::watchlist_overview,
            watchlist::watchlist_lookup,
            watchlist::import_holdings,
            company::company_profile,
            company::explain_value,
            graph::lanes::graph_lanes,
            graph::lanes::graph_add_edge,
            graph::sanctions::sanction_match_review,
            workflows::draft::workflow_draft,
            workflows::suggestions::workflow_suggestions,
            workflows::workflow_save,
            workflows::workflow_pause,
            workflows::workflow_rehearse,
            workflows::workflow_run,
            workflows::workflow_review,
            workflows::run::workflow_continue,
            workflows::workflow_list,
            calls::call_list,
            calls::deletion::call_delete,
            calls::call_plan,
            calls::restrictions::call_blocked_numbers,
            calls::restrictions::call_set_blocked,
            calls::recording::call_begin,
            calls::recording::call_end,
            calls::recording::call_audio,
            calls::recording::call_capture_step,
            calls::playback::call_excerpt,
            calls::recording::call_note,
            calls::call_transcript,
            calls::call_answer,
            calls::call_speaker,
            mcp::mcp_pick,
            mcp::mcp_connect,
            mcp::mcp_forget,
            mcp::mcp_servers,
            pilot::pilot_options,
            pilot::floating::pilot_float,
            pilot::floating::pilot_return,
            pilot::pilot_settings,
            pilot::pilot_plan,
            pilot::filings::pilot_prior_filings,
            pilot::filings::pilot_reopen_comparison,
            pilot::filings::pilot_compare_filings,
            pilot::reading::review_table_row,
            pilot::reading::saved_reading_preview,
            pilot::sheet::pilot_sheet_plan,
            pilot::pilot_choice,
            pilot::pilot_back,
            pilot::pilot_search,
            pilot::pilot_decide,
            pilot::pilot_resume,
            pilot::pilot_pause,
            pilot::pilot_dictate,
            pilot::status::pilot_status_audio,
            calls::voice_status,
            calls::preview::call_opening_preview,
            calls::preview::call_choose_voice,
            runtime::ocr::settings::ocr_status,
            runtime::ocr::settings::ocr_select,
            runtime::ocr::settings::ocr_install,
            runtime::ocr::settings::ocr_download,
            voice::packs::voice_install,
            voice::packs::voice_download,
            voice::packs::agent_voice_install,
            voice::packs::agent_voice_download,
            voice::packs::call_controls_install,
            voice::packs::call_controls_download,
            model_packs::cancel_model_download,
            schedule::schedule_work,
            workspace::workspace_info,
            workspace::workspace_usage,
            workspace::workspace_choose,
            workspace::workspace_switch_on_restart,
            workspace::workspace_backup,
            egress::open_external_link,
            egress::check_for_updates,
            egress::source_key,
            egress::sip::sip_line,
            egress::lookup_feed,
            egress::setup_started,
            egress::device_network,
            egress::configure_network,
            egress::model_host,
            egress::discover_models,
            egress::setup_model,
            egress::disable_model,
            egress::save_network_log,
            workflows::activity_list,
            reports::report_list,
            reports::report_detail,
            reports::report_leave_out,
            reports::export_evidence_bundle,
            reports::export_thread_bundle,
            reports::verify_evidence_bundle,
            insights::shelf_list,
            insights::shelf_filters,
            insights::shelf_open,
            insights::shelf_recognize,
            insights::shelf_records,
            insights::shelf_sheet,
            insights::shelf_import,
            insights::shelf_search,
            insights::watch_folder_add,
            insights::watch_folder_remove,
            insights::watch_folder_list,
            insights::watch_receipts,
            insights::watch_review,
            thread_materials::thread_materials,
            thread_materials::add_call_question,
            commands::start_model,
            commands::start_idea_trend_refresh,
            commands::list_trend_articles,
            commands::idea_settings,
            commands::set_idea_preference,
            commands::reset_idea_history_influence,
            commands::restore_hidden_idea_company,
            commands::dismiss_start_notice,
            commands::record_idea_event,
            commands::set_ideas_enabled,
            commands::route_input,
            commands::list_research_companies,
            commands::fetch_open_data,
            commands::get_fetch_report,
            commands::get_public_snapshot,
            commands::list_public_sources,
            commands::list_public_egress,
            commands::set_public_source_enabled,
            commands::set_public_offline,
            commands::public_offline,
            commands::pack_status,
            commands::source_register,
            commands::host_reachability,
            commands::catalogue_sources,
            commands::catalogue_datasets,
            commands::catalogue_categories,
            commands::browse_catalogue,
            commands::catalogue_page,
            commands::government_coverage,
            commands::government_discovery_jobs,
            commands::government_discovery_control,
            commands::publications_page,
            commands::source_items_page,
            commands::publication_preview,
            commands::publication_document,
            commands::import_publication_file,
            commands::fetch_publication,
            commands::export_publication,
            commands::dataset_rows,
            commands::browse_source_assets,
            commands::source_assets_page,
            commands::catalogue_search,
            commands::coverage_for,
            commands::sync_catalogues,
            commands::import_catalogue_file,
            commands::fetch_dataset,
            commands::import_dataset_file,
            commands::dataset_answer,
            commands::pin_dataset,
            commands::export_dataset_appendix,
            commands::rebuild_dataset_lineage,
            commands::dataset_links,
            commands::promotion_queue,
            commands::export_promotion_queue,
            commands::enforcement_history,
            commands::suggest_dataset_mapping,
            commands::refresh_packs,
            commands::import_pack_file,
            commands::concept_catalogue,
            commands::library_search,
            commands::import_library_pdf,
            commands::import_register_html,
            commands::run_playbook,
            commands::set_thread_pinned,
            commands::get_thread_context,
            commands::set_thread_context_pins,
            commands::get_message_context,
            commands::list_thread_messages,
            commands::plan_follow_ups,
            commands::run_follow_up,
            commands::record_follow_up_event,
            commands::send_thread_message,
            commands::cancel_thread_message,
            commands::list_skills,
            commands::select_skill,
            commands::plan_skill,
            commands::execute_skill,
            commands::list_artifacts,
            commands::get_artifact,
            commands::get_document_info,
            commands::document_paragraph_diff,
            commands::revise_document,
            commands::refresh_document,
            commands::plan_document,
            commands::plan_thread_document,
            commands::plan_workspace_document,
            commands::create_document_report,
            commands::create_thread_document_report,
            commands::get_document_job,
            commands::resumable_document_jobs,
            commands::cancel_document_job,
            commands::artifact_preview,
            commands::read_artifact_bytes,
            commands::save_chart_artifact,
            commands::open_artifact,
            commands::save_artifact_as,
            commands::regenerate_artifact,
            commands::delete_artifact,
            commands::retry_thread_message,
            commands::delete_thread,
            commands::parse_terminal_command,
            commands::build_research_answer,
            commands::authorize_research_export,
            commands::terminal_catalogue,
            commands::execute_terminal_command,
            commands::list_terminal_blocks,
            commands::pin_terminal_block,
            commands::refresh_pinned_thread,
            commands::promote_terminal_block,
            commands::list_promoted_views,
            commands::plan_prompt_view,
            commands::list_model_edge_reviews,
            commands::review_model_edge,
            commands::merge_entity_alias,
            commands::export_alias_table,
            commands::import_alias_table,
            commands::save_alias_table_file,
            commands::import_alias_table_file,
            commands::latest_run,
            commands::run_preflight,
            commands::run_detection,
            commands::replay_pinned_run,
            commands::list_findings,
            commands::dismiss_finding,
            commands::add_finding_note,
            commands::list_finding_notes,
            commands::import_analyst_csv,
            commands::import_portfolio_workbook,
            commands::import_manual_portfolio_entities,
            commands::import_pasted_table,
            commands::import_local_pdf,
            commands::save_original_evidence,
            commands::import_thread_pdf,
            commands::read_evidence_pdf,
            commands::export_findings_workbook,
            commands::save_report_export,
        ])
        .run(tauri::generate_context!())
        .expect(concat!("error while running ", crate::brand::product_name!()));
}

#[cfg(test)]
mod startup_tests {
    use super::*;

    #[tokio::test]
    async fn fresh_workspace_schedules_no_background_fetches() {
        let dir = tempfile::tempdir().unwrap();
        let stores = index::stores::Stores::open(dir.path()).unwrap();
        let state = AppState::new(
            stores,
            Arc::new(RwLock::new(runtime::reindex::ReindexStatus::idle())),
        );
        assert!(state.portfolio_error.is_none());
        let reference = state.reference.as_ref().unwrap();
        assert!(state.reference_http.is_some());
        assert!(opendata::offline(reference).unwrap());
        assert!(!state.online());
        assert!(state.background_fetches().is_none());
        assert!(opendata::list_egress(reference).unwrap().is_empty());
        opendata::set_offline(reference, false).unwrap();
        let (_, queued_client) = state.background_fetches().unwrap();
        assert!(!queued_client.offline());
        state
            .database
            .switch_workspace(contracts::WorkspaceId::Sample)
            .unwrap();
        assert!(state.background_fetches().is_none());
        assert!(queued_client.offline());
        state
            .database
            .switch_workspace(contracts::WorkspaceId::Primary)
            .unwrap();
        assert!(!queued_client.offline());
        opendata::set_offline(reference, true).unwrap();
        assert!(queued_client.offline());
    }
}
