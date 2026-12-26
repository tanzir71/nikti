//! Run orchestration is the only boundary allowed to fetch. Reconcile freezes
//! evidence, and Check consumes that saved snapshot even after interruption.
use super::run::{self, PersistedRun, RunError, RunStepKind, StepStatus};
use crate::{
    checks::{engine, snapshot, suite},
    contracts::BlindSpot,
    index::database::Database,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncOutput {
    pub sources: Vec<Value>,
    #[serde(default)]
    pub public_requests: u32,
    #[serde(default)]
    pub local_imports: usize,
    pub blind_spots: Vec<BlindSpot>,
}

impl SyncOutput {
    pub fn unavailable(&mut self, source: &str, reason: impl Into<String>) {
        self.blind_spots.push(BlindSpot {
            detector: format!("sync/{source}"),
            reason: reason.into(),
            affected_entities: vec![],
        });
    }
}

pub fn completed(run: &PersistedRun, kind: RunStepKind) -> Option<&Value> {
    run.steps
        .iter()
        .find(|s| s.kind == kind && s.status == StepStatus::Completed)
        .and_then(|s| s.output.as_ref())
}

/// Completed phases are immutable. This also makes resumption after Rank,
/// Narrate or SelfCheck safe without repeating their side effects.
pub fn phase<T: Serialize + serde::de::DeserializeOwned>(
    database: &Database,
    run_id: Uuid,
    kind: RunStepKind,
    work: impl FnOnce() -> Result<T, String>,
) -> Result<T, RunError> {
    let record = run::get(database, run_id)?.ok_or(RunError::NotFound)?;
    if let Some(output) = completed(&record, kind) {
        return serde_json::from_value(output.clone())
            .map_err(|e| RunError::StoredData(e.to_string()));
    }
    let step = run::next_runnable(database, run_id)?
        .filter(|s| s.kind == kind)
        .ok_or_else(|| RunError::StoredData(format!("{kind:?} is not runnable")))?;
    run::start_step(database, step.id)?;
    match work() {
        Ok(output) => {
            let value =
                serde_json::to_value(&output).map_err(|e| RunError::StoredData(e.to_string()))?;
            run::complete_step(database, step.id, &value)?;
            Ok(output)
        }
        Err(reason) => {
            run::fail_step(database, step.id, &reason)?;
            Err(RunError::StoredData(reason))
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReconcileOutput {
    pub checks: snapshot::CheckSnapshot,
    pub graph: crate::graph::PortfolioGraph,
    pub facts: Vec<super::financial_detectors::FinancialFact>,
    pub period: Option<String>,
    pub export_block_reason: Option<String>,
}

pub fn configured_suite(record: &PersistedRun) -> Result<suite::ValidatedSuite, String> {
    let step = record
        .steps
        .iter()
        .find(|s| s.kind == RunStepKind::Check)
        .ok_or("Run has no check step")?;
    if let Some(value) = step.input.get("suite") {
        let manifest: suite::CheckSuite =
            serde_json::from_value(value.clone()).map_err(|e| e.to_string())?;
        if !snapshot::same_scope(&manifest.scope.portfolio, &record.scope) {
            return Err("Stored check suite scope does not match the run".into());
        }
        suite::validate(manifest)
    } else {
        suite::builtin(
            "pre_report",
            suite::Scope {
                portfolio: record.scope.clone(),
                periods: 40,
            },
        )
    }
}

pub fn prepare(database: &Database, run_id: Uuid) -> Result<(), RunError> {
    let record = run::get(database, run_id)?.ok_or(RunError::NotFound)?;
    if !record.steps.iter().any(|s| s.kind == RunStepKind::Sync) {
        return Ok(());
    }
    phase(database, run_id, RunStepKind::Sync, || {
        let mut output = SyncOutput::default();
        output.unavailable("sources", "Live source synchronization was not requested; this run uses cached and imported evidence.");
        Ok(output)
    })?;
    let _: ReconcileOutput = phase(database, run_id, RunStepKind::Reconcile, || {
        let as_of = chrono::Utc::now();
        database
            .with_connection(|connection| {
                let tx = connection.transaction()?;
                crate::models::store::refresh_resolutions(&tx, as_of.timestamp())?;
                tx.commit()
            })
            .map_err(|e| e.to_string())?;
        let selected = configured_suite(&record)?;
        let checks = snapshot::load(database, &selected.manifest().scope, as_of)?;
        let output = ReconcileOutput {
            graph: super::surveillance::load_graph(database).map_err(|e| e.to_string())?,
            facts: super::surveillance::load_financial_facts(database)
                .map_err(|e| e.to_string())?
                .into_iter()
                .filter(|f| checks.entities.contains(&f.entity_id))
                .collect(),
            period: super::surveillance::load_period(database, record.thread_id)
                .map_err(|e| e.to_string())?,
            export_block_reason: crate::models::export::require_resolved(database, &record.scope)
                .err(),
            checks,
        };
        use sha2::{Digest, Sha256};
        let mut fingerprint = super::preflight::fingerprint(database).map_err(|e| e.to_string())?;
        fingerprint.index_snapshot = format!(
            "sha256:{}",
            hex::encode(Sha256::digest(
                serde_json::to_vec(&output).map_err(|e| e.to_string())?
            ))
        );
        database
            .with_connection(|connection| {
                connection
                    .execute(
                        "UPDATE runs SET fingerprint=?2 WHERE id=?1",
                        rusqlite::params![
                            run_id.to_string(),
                            serde_json::to_string(&fingerprint)
                                .map_err(crate::models::store::json_error)?
                        ],
                    )
                    .map(|_| ())
            })
            .map_err(|e| e.to_string())?;
        Ok(output)
    })?;
    Ok(())
}

pub fn check(database: &Database, run_id: Uuid) -> Result<Option<engine::CheckRun>, RunError> {
    let record = run::get(database, run_id)?.ok_or(RunError::NotFound)?;
    if !record.steps.iter().any(|s| s.kind == RunStepKind::Check) {
        return Ok(None);
    }
    phase(database, run_id, RunStepKind::Check, || {
        let snapshot: ReconcileOutput = serde_json::from_value(
            completed(&record, RunStepKind::Reconcile).cloned().ok_or("Reconciliation snapshot missing")?
        ).map_err(|e| e.to_string())?;
        let suite = configured_suite(&record)?;
        // A crash after check persistence and before completing the step must
        // reuse that execution, not create duplicate audit records.
        let existing = database.with_connection(|connection| {
            use rusqlite::OptionalExtension;
            connection.query_row("SELECT outcome FROM check_runs WHERE run_id=?1 ORDER BY rowid DESC LIMIT 1",
                [run_id.to_string()], |r| r.get::<_, String>(0)).optional()
        }).map_err(|e| e.to_string())?;
        if let Some(value) = existing { return serde_json::from_str(&value).map_err(|e| e.to_string()); }
        engine::execute_snapshot(database, &suite, &snapshot.checks, Some(run_id))
    }).map(Some)
}

pub fn saved_check(record: &PersistedRun) -> Result<Option<engine::CheckRun>, String> {
    completed(record, RunStepKind::Check)
        .map(|value| serde_json::from_value(value.clone()).map_err(|e| e.to_string()))
        .transpose()
}

pub fn sync_blind_spots(record: &PersistedRun) -> Vec<BlindSpot> {
    completed(record, RunStepKind::Sync)
        .and_then(|v| serde_json::from_value::<SyncOutput>(v.clone()).ok())
        .map(|s| s.blind_spots)
        .unwrap_or_default()
}

/// Shared by the desktop timer, --run-due and manual workflow workers.
/// The synchronous entry point runs only on the blocking worker, before
/// opening a transaction to freeze the evidence for the run.
#[derive(Clone, Copy)]
pub(crate) struct Sources<'a> {
    pub portfolio: &'a std::sync::Arc<Database>,
    pub reference: Option<&'a Database>,
    pub http: Option<&'a crate::sources::http::HttpClient>,
}

impl Sources<'_> {
    pub fn refresh(self, run_id: Uuid) -> Result<(), RunError> {
        tauri::async_runtime::block_on(synchronize(
            self.portfolio.clone(),
            self.reference,
            self.http,
            run_id,
            &tokio_util::sync::CancellationToken::new(),
        ))
    }
}

pub async fn synchronize(
    database: std::sync::Arc<Database>,
    reference: Option<&Database>,
    http: Option<&crate::sources::http::HttpClient>,
    run_id: Uuid,
    cancel: &tokio_util::sync::CancellationToken,
) -> Result<(), RunError> {
    let record = run::get(&database, run_id)?.ok_or(RunError::NotFound)?;
    if !record.steps.iter().any(|s| s.kind == RunStepKind::Sync)
        || completed(&record, RunStepKind::Sync).is_some()
    {
        return Ok(());
    }
    let step = run::next_runnable(&database, run_id)?
        .filter(|s| s.kind == RunStepKind::Sync)
        .ok_or_else(|| RunError::StoredData("Sync is not runnable".into()))?;
    run::start_step(&database, step.id)?;
    let (result, count) = crate::egress::count_public_requests(sync_evidence(
        &database, reference, http, &record, step.id, cancel,
    ))
    .await;
    let mut output = match result {
        Ok(output) => output,
        Err(error) => {
            run::fail_step(&database, step.id, &error.to_string())?;
            return Err(error);
        }
    };
    output.public_requests = count;
    let value = serde_json::to_value(output).map_err(|e| RunError::StoredData(e.to_string()))?;
    run::complete_step(&database, step.id, &value)?;
    Ok(())
}

async fn sync_evidence(
    database: &std::sync::Arc<Database>,
    reference: Option<&Database>,
    http: Option<&crate::sources::http::HttpClient>,
    record: &PersistedRun,
    step_id: Uuid,
    cancel: &tokio_util::sync::CancellationToken,
) -> Result<SyncOutput, RunError> {
    use super::watchlist_sync::{self, Targets};
    let mut output = SyncOutput::default();
    let workspace = database.active_workspace();
    let sample = workspace == crate::contracts::WorkspaceId::Sample;
    let selected = database
        .with_connection(|db| {
            db.prepare("SELECT 1 FROM entities WHERE id=?1 AND kind='company' AND in_portfolio=1")?
                .exists([&record.scope])
        })?
        .then_some(record.scope.as_str());
    let watchlist = record.scope.eq_ignore_ascii_case("watchlist") || selected.is_some();
    let active = || {
        if cancel.is_cancelled() || database.active_workspace() != workspace {
            Err(RunError::StoredData(
                "Sweep stopped before reconciliation.".into(),
            ))
        } else {
            Ok(())
        }
    };
    active()?;
    if watchlist && !sample {
        let db = database.clone();
        match tokio::task::spawn_blocking(move || crate::insights::refresh_watched_files(&db)).await
        {
            Ok(Ok(scan)) => {
                output.local_imports = scan.imported;
                if scan.unreadable != 0 {
                    output.unavailable(
                        "folders",
                        format!(
                            "{} watched folders or files could not be read.",
                            scan.unreadable
                        ),
                    );
                }
                if scan.held != 0 {
                    output.unavailable(
                        "folders",
                        format!("{} watched files need review in the Library.", scan.held),
                    );
                }
            }
            _ => output.unavailable(
                "folders",
                "Could not refresh watched files. Check the Library import history.",
            ),
        }
    }
    active()?;
    let links = crate::models::reference_links::current(database).map_err(RunError::StoredData)?;
    let mut targets = Targets::new();
    if !sample {
        targets.entry(("ecb_fx", "ALL".into())).or_default();
        if watchlist {
            watchlist_sync::plan(database, selected, &links, &mut targets, &mut output)
                .map_err(RunError::StoredData)?;
        } else {
            for id in std::iter::once(&record.scope).chain(links.iter().map(|l| &l.public_id)) {
                if let Some(target) = super::terminal::parse(&format!("{id} FA"))
                    .ok()
                    .and_then(|p| super::terminal::public_query(&p.canonical))
                {
                    targets.entry(target).or_default();
                }
            }
        }
    }
    let offline = sample || reference.is_none_or(|db| crate::opendata::offline(db).unwrap_or(true));
    let total = targets.len() as u64 + 2;
    run::update_progress(database, step_id, 1, Some(total))?;
    for (index, ((source, entity), companies)) in targets.into_iter().enumerate() {
        active()?;
        let problem = match (reference, http) {
            (Some(reference), Some(http))
                if crate::opendata::source_enabled(reference, source).unwrap_or(false) =>
            {
                let query = crate::sources::connector::SourceQuery {
                    start_date: None,
                    end_date: None,
                    entity: (!entity.is_empty()).then_some(entity),
                    force_refresh: false,
                    offline,
                };
                match crate::sources::sync::run_source(reference, http, source, &query, cancel)
                    .await
                {
                    Ok(result) => {
                        let reason = result.check.not_checked_reason.clone();
                        let mut receipt = serde_json::to_value(&result)
                            .map_err(|e| RunError::StoredData(e.to_string()))?;
                        let unlinked = watchlist_sync::describe_result(
                            &mut receipt,
                            source,
                            query.entity.as_deref(),
                            &companies,
                            &links,
                        );
                        output.sources.push(receipt);
                        if reason.is_none() && result.claim_count > 0 {
                            if !unlinked.is_empty() {
                                watchlist_sync::gap(
                                    &mut output,
                                    source,
                                    "Review the public identity in Last filing before using the record.",
                                    unlinked,
                                );
                            }
                        }
                        reason
                    }
                    Err(error) => Some(error.to_string()),
                }
            }
            (Some(_), Some(_)) => Some("Source disabled in settings.".to_owned()),
            _ => Some("Public data is unavailable. Using previously linked records.".to_owned()),
        };
        if let Some(reason) = problem {
            watchlist_sync::gap(&mut output, source, reason, companies);
        }
        active()?;
        run::update_progress(database, step_id, index as u64 + 2, Some(total))?;
    }
    if !sample {
        let linked = if let Some(reference) = reference {
            crate::models::reference_links::refresh(database, reference).map(|_| ())
        } else {
            crate::models::reference_links::unavailable(
                database,
                "Reference store unavailable. Linked evidence is cached.",
            )
        };
        if let Err(reason) = linked {
            output.unavailable("reference-links", reason);
        }
    }
    if let (Some(reference), Some(http)) = (reference, http)
        && !offline
        && crate::opendata::source_enabled(reference, "ecb_fx").unwrap_or(false)
        && let Err(reason) = super::currency_sync::synchronize(
            database,
            reference,
            http,
            record,
            &mut output,
            cancel,
        )
        .await
    {
        output.unavailable("ecb-history", reason);
    }
    active()?;
    if watchlist {
        watchlist_sync::gaps_after_refresh(database, selected, &mut output)
            .map_err(RunError::StoredData)?;
    }
    run::update_progress(database, step_id, total, Some(total))?;
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        contracts::{NewThreadInput, ThreadKind},
        runtime::{preflight, surveillance, threads},
    };

    fn measured(database: &Database) -> PersistedRun {
        let thread = threads::create(
            database,
            NewThreadInput {
                title: "Integrity run".into(),
                kind: ThreadKind::Surveillance,
                scope: "Portfolio".into(),
                period: None,
            },
        )
        .unwrap();
        preflight::run_for_thread(database, thread.id).unwrap()
    }

    #[test]
    fn every_new_phase_resumes_and_reuses_the_frozen_snapshot() {
        for kind in [
            RunStepKind::Sync,
            RunStepKind::Reconcile,
            RunStepKind::Detect,
            RunStepKind::Check,
            RunStepKind::Rank,
            RunStepKind::Narrate,
            RunStepKind::SelfCheck,
            RunStepKind::Review,
        ] {
            let database = Database::open_in_memory().unwrap();
            let record = measured(&database);
            let reviewed = surveillance::run_to_review(&database, record.id).unwrap();
            let interrupted = reviewed.steps.iter().find(|s| s.kind == kind).unwrap();
            database.with_connection(|c| {
                c.execute("UPDATE run_steps SET status='queued',output=NULL WHERE run_id=?1 AND ordinal>=?2", rusqlite::params![record.id.to_string(), interrupted.ordinal])?;
                c.execute("UPDATE run_steps SET status='running' WHERE id=?1", [interrupted.id.to_string()])?;
                Ok(())
            }).unwrap();
            assert_eq!(run::resume_interrupted(&database).unwrap(), 1);
            let resumed = surveillance::run_to_review(&database, record.id).unwrap();
            assert_eq!(resumed.steps.last().unwrap().status, StepStatus::Queued);
            assert_eq!(
                saved_check(&resumed).unwrap().unwrap().id,
                saved_check(&reviewed).unwrap().unwrap().id
            );
            let count: i64 = database
                .with_connection(|c| {
                    c.query_row("SELECT COUNT(*) FROM check_runs", [], |r| r.get(0))
                })
                .unwrap();
            assert_eq!(count, 1, "{kind:?} duplicated checks");
        }
    }

    #[test]
    fn changing_data_after_reconcile_cannot_change_the_run_checks() {
        let database = Database::open_in_memory().unwrap();
        let record = measured(&database);
        prepare(&database, record.id).unwrap();
        database.with_connection(|c| c.execute("INSERT INTO entities(id,kind,canonical_name,in_portfolio) VALUES('later','company','Later',1)", []).map(|_| ())).unwrap();
        let reviewed = surveillance::run_to_review(&database, record.id).unwrap();
        let checked = saved_check(&reviewed).unwrap().unwrap();
        let snapshot: String = database
            .with_connection(|c| {
                c.query_row(
                    "SELECT snapshot FROM check_runs WHERE id=?1",
                    [checked.id],
                    |r| r.get(0),
                )
            })
            .unwrap();
        assert!(!snapshot.contains("later"));
        assert!(!sync_blind_spots(&reviewed).is_empty());
        let replay = run::replay_pinned(&database, reviewed.id).unwrap();
        assert_eq!(
            completed(&reviewed, RunStepKind::Check),
            completed(&replay, RunStepKind::Check)
        );
        let compared = super::super::integrity_terminal::query(
            &database,
            "Portfolio",
            &super::super::terminal::TerminalCommand::Diff {
                run_a: reviewed.id.to_string(),
                run_b: replay.id.to_string(),
            },
        );
        assert!(compared.is_ok(), "{compared:?}");
    }

    #[test]
    fn report_receipt_includes_saved_check_counts_and_verifies() {
        let database = Database::open_in_memory().unwrap();
        let record = measured(&database);
        surveillance::run_to_review(&database, record.id).unwrap();
        let export = super::super::report::build_for_run(
            &database,
            record.id,
            "Integrity",
            super::super::receipt::ReceiptActor {
                user_id: "local-user".into(),
                org_id: "local".into(),
            },
        )
        .unwrap();
        let checks = export.receipt.checks.as_ref().unwrap();
        assert_eq!(checks.suite_id, "pre_report");
        assert_eq!(checks.verdict_counts.confirmed, 0);
        assert!(checks.verdict_counts.not_checked > 0);
        assert!(export.receipt.coverage.gaps > 0);
        assert_eq!(
            super::super::receipt::verify_document(&export.receipt, "Integrity", &export.pdf),
            super::super::receipt::ReceiptVerification::Match
        );
    }
}
