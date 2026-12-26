use super::*;
use crate::{
    checks::{
        snapshot::CheckSnapshot,
        suite::{CheckSuite, OnUnmetRequirement, Scope, SuiteCheck},
    },
    contracts::{NewThreadInput, ThreadKind},
    models::store,
    runtime::{receipt, report, threads},
    sources::connector,
};
use std::collections::BTreeMap;

fn add_claim(db: &Database, period: &str, source: &str, value: &str) -> String {
    let raw = connector::fixture(
        b"synthetic terminal workflow",
        "https://example.test/workflow",
    );
    let claim = connector::claim(
        source,
        "acme".into(),
        "income_statement.revenue",
        period.into(),
        value.into(),
        "USD".into(),
        Some("USD".into()),
        format!("{source}:{period}"),
        raw.fetched_at,
        raw.fetched_at,
        &raw,
        BTreeMap::new(),
    );
    db.with_connection(|c| {
        c.execute("INSERT OR IGNORE INTO documents(id,source,company_id,content_hash,fetched_at) VALUES(?1,'local','acme',?2,?3)", rusqlite::params![claim.citation.document_id,raw.content_hash,raw.fetched_at.timestamp()])?;
        store::persist_claim(c, &claim)?;
        store::refresh_resolutions(c, chrono::Utc::now().timestamp())
    }).unwrap();
    claim.id
}

fn fixture() -> (Database, Uuid, CheckSuite) {
    let db = Database::open_in_memory().unwrap();
    db.with_connection(|c| c.execute("INSERT INTO entities(id,kind,canonical_name,in_portfolio) VALUES('acme','company','ACME',1)", [])).unwrap();
    add_claim(&db, "2026Q1", "local_pdf", "100.001");
    add_claim(&db, "2026Q2", "local_pdf", "125.001");
    let thread = threads::create(
        &db,
        NewThreadInput {
            title: "Close review".into(),
            kind: ThreadKind::Terminal,
            scope: "core".into(),
            period: None,
        },
    )
    .unwrap();
    let suite = CheckSuite {
        suite_version: 1,
        id: "one_period".into(),
        title: "One period".into(),
        scope: Scope {
            portfolio: "core".into(),
            periods: 1,
        },
        checks: vec![SuiteCheck {
            id: "unit_scale_coherence".into(),
            params: BTreeMap::new(),
        }],
        on_unmet_requirement: OnUnmetRequirement::BlindSpot,
    };
    save_suite(&db, &suite);
    (db, thread.id, suite)
}

fn save_suite(db: &Database, suite: &CheckSuite) {
    db.with_connection(|c| c.execute("INSERT INTO check_suites(id,version,payload,created_at,updated_at) VALUES(?1,1,?2,0,0) ON CONFLICT(id) DO UPDATE SET payload=excluded.payload", rusqlite::params![suite.id,serde_json::to_string(suite).unwrap()])).unwrap();
}

#[test]
fn terminal_check_freezes_custom_suite_resumes_replays_and_receipts_it() {
    let (db, thread, mut suite) = fixture();
    let command = "ACME CHECK one_period";
    let prepared = terminal::prepare_check_run(&db, thread, command).unwrap();
    assert_eq!(prepared.scope, "ACME");
    run_integrity::prepare(&db, prepared.id).unwrap();
    // Neither changes to the saved suite nor later source observations may
    // change a run whose reconciliation input has already been frozen.
    suite.checks.clear();
    suite.scope.periods = 40;
    save_suite(&db, &suite);
    add_claim(&db, "2026Q3", "local_pdf", "999999");
    let next = run::next_runnable(&db, prepared.id).unwrap().unwrap();
    assert_eq!(next.kind, run::RunStepKind::Detect);
    run::start_step(&db, next.id).unwrap();
    assert_eq!(run::resume_interrupted(&db).unwrap(), 1);
    let block =
        terminal::execute_prepared_check(&db, thread, command, command, prepared.id).unwrap();
    let reviewed = run::get(&db, prepared.id).unwrap().unwrap();
    assert_eq!(reviewed.steps.len(), 11);
    assert!(
        reviewed
            .steps
            .iter()
            .take(10)
            .all(|s| s.status == run::StepStatus::Completed)
    );
    assert_eq!(reviewed.steps[10].kind, run::RunStepKind::Export);
    assert_eq!(reviewed.steps[10].status, run::StepStatus::Queued);
    let detected = run_integrity::completed(&reviewed, run::RunStepKind::Detect).unwrap();
    assert_eq!(detected["detectorsChecked"].as_array().unwrap().len(), 5);
    assert!(detected.get("period").is_some());
    let checks = run_integrity::saved_check(&reviewed).unwrap().unwrap();
    assert_eq!(checks.suite_id, "one_period");
    assert_eq!(checks.outcome.results.len(), 1);
    assert_eq!(
        checks.outcome.results[0].subject.period.as_deref(),
        Some("2026Q2")
    );
    assert_eq!(
        block.output.rows[0]["workflow_run_id"],
        prepared.id.to_string()
    );
    assert_eq!(block.output.rows[0]["run_id"], checks.id);
    assert!(block.output.reason.as_deref().unwrap().contains("cached"));
    let snapshot: CheckSnapshot = db
        .with_connection(|c| {
            c.query_row(
                "SELECT snapshot FROM check_runs WHERE id=?1",
                [&checks.id],
                |r| serde_json::from_str(&r.get::<_, String>(0)?).map_err(store::json_error),
            )
        })
        .unwrap();
    assert_eq!(snapshot.facts.len(), 1);
    assert_eq!(snapshot.facts[0].value.as_deref(), Some("125.001"));
    let export = report::build_for_run(
        &db,
        reviewed.id,
        "Close",
        receipt::ReceiptActor {
            user_id: "analyst".into(),
            org_id: "local".into(),
        },
    )
    .unwrap();
    assert_eq!(
        export.receipt.checks.as_ref().unwrap().suite_id,
        "one_period"
    );
    assert_eq!(
        receipt::verify_document(&export.receipt, "Close", &export.pdf),
        receipt::ReceiptVerification::Match
    );
    assert_eq!(export.receipt.receipt_version, 2);
    assert!(
        export
            .receipt
            .entries
            .iter()
            .any(|e| e.slot.ends_with(":coverage:confirmed") && !e.computed_from.is_empty())
    );
    let mut changed = export.receipt.clone();
    changed.checks.as_mut().unwrap().verdict_counts.confirmed += 1;
    assert_eq!(
        receipt::verify_document(&changed, "Close", &export.pdf),
        receipt::ReceiptVerification::Altered
    );
    assert!(
        printpdf::PdfDocument::parse(&export.pdf, &Default::default(), &mut Vec::new()).is_ok()
    );
    let replayed = run::replay_pinned(&db, reviewed.id).unwrap();
    assert_eq!(
        run_integrity::completed(&replayed, run::RunStepKind::Detect),
        Some(detected)
    );
    assert_eq!(replayed.steps[5].input, reviewed.steps[5].input);
    assert_eq!(run_integrity::saved_check(&replayed).unwrap(), Some(checks));
    assert_eq!(replayed.steps[10].status, run::StepStatus::Queued);
    let count: i64 = db
        .with_connection(|c| c.query_row("SELECT COUNT(*) FROM check_runs", [], |r| r.get(0)))
        .unwrap();
    assert_eq!(count, 1);
}

#[test]
fn terminal_close_exposes_conflict_trace_and_blocks_report_export() {
    let (db, thread, _) = fixture();
    let claim = add_claim(&db, "2026Q2", "sec_edgar", "125.003");
    let command = "ACME CHECK quarterly_close";
    let block = terminal::execute_and_persist(&db, thread, command, command).unwrap();
    let conflict = block
        .output
        .rows
        .iter()
        .find(|r| r["check"] == "model_cross_source" && r["period"] == "2026Q2")
        .unwrap();
    assert_eq!(conflict["delta"], "0.002");
    assert_eq!(conflict["verdict"], "contradicted");
    let run_id = Uuid::parse_str(&conflict["workflow_run_id"]).unwrap();
    assert!(
        block
            .output
            .export_block_reason
            .as_deref()
            .unwrap()
            .contains("unresolved")
    );
    let trace = crate::commands::trace(&db, &claim, Some(&conflict["run_id"])).unwrap();
    assert_eq!(trace.claim.value, "125.003");
    assert!(
        report::build_for_run(
            &db,
            run_id,
            "Close",
            receipt::ReceiptActor {
                user_id: "analyst".into(),
                org_id: "local".into()
            }
        )
        .unwrap_err()
        .to_string()
        .contains("unresolved")
    );
}

#[test]
fn invalid_terminal_check_does_not_start_a_run() {
    let (db, thread, _) = fixture();
    for command in [
        "ACME CHECK missing_suite",
        "OUTSIDE CHECK quarterly_close",
        "ACME CHECK quarterly_close | derive value=evil()",
    ] {
        assert!(
            terminal::prepare_check_run(&db, thread, command).is_err(),
            "{command}"
        );
    }
    let count: i64 = db
        .with_connection(|c| c.query_row("SELECT COUNT(*) FROM runs", [], |r| r.get(0)))
        .unwrap();
    assert_eq!(count, 0);
}

#[test]
fn historical_workflow_trace_and_why_preserve_retired_evidence_and_replay_selection() {
    let (db, thread, _) = fixture();
    let claim = add_claim(&db, "2026Q2", "sec_edgar", "125.003");
    let checked = terminal::execute_and_persist(
        &db,
        thread,
        "ACME CHECK quarterly_close",
        "ACME CHECK quarterly_close",
    )
    .unwrap();
    let conflict = checked
        .output
        .rows
        .iter()
        .find(|r| r["check"] == "model_cross_source" && r["period"] == "2026Q2")
        .unwrap();
    let workflow = Uuid::parse_str(&conflict["workflow_run_id"]).unwrap();
    let check = run_integrity::saved_check(&run::get(&db, workflow).unwrap().unwrap())
        .unwrap()
        .unwrap();
    let finding = check
        .outcome
        .findings
        .iter()
        .find(|f| f.detector == "model_cross_source")
        .unwrap();
    let command = format!("WHY {} --run {workflow}", finding.fingerprint);
    let before = terminal::execute_and_persist(&db, thread, &command, &command)
        .unwrap()
        .output;
    assert_eq!(before.rows.len(), 2);
    assert!(
        before
            .rows
            .iter()
            .any(|r| r["claim_id"] == claim && r["value"] == "125.003")
    );
    db.with_connection(|c| {
        c.execute(
            "UPDATE fact_claims SET value='999',active=0 WHERE entity_id='acme'",
            [],
        )
    })
    .unwrap();
    let trace = crate::commands::trace(&db, &claim, Some(&workflow.to_string())).unwrap();
    assert_eq!(trace.claim.value, "125.003");
    assert_eq!(trace.workflow_run_id, Some(workflow.to_string()));
    let after = terminal::execute_and_persist(&db, thread, &command, &command)
        .unwrap()
        .output;
    assert_eq!(before, after);
    let replay = run::replay_pinned(&db, workflow).unwrap();
    let trace = crate::commands::trace(&db, &claim, Some(&replay.id.to_string())).unwrap();
    assert_eq!(trace.selected_check_run_id, Some(check.id));
    assert_eq!(trace.workflow_run_id, Some(replay.id.to_string()));
    assert_eq!(trace.claim.value, "125.003");
    // Existing access includes current portfolio entities. Removing membership
    // must not let a saved run bypass that gate from an unrelated scope.
    db.with_connection(|c| c.execute("UPDATE entities SET in_portfolio=0 WHERE id='acme'", []))
        .unwrap();
    let outside = crate::runtime::integrity_terminal::query(
        &db,
        "unrelated",
        &terminal::parse(&format!("TRACE {claim} --run {workflow}"))
            .unwrap()
            .canonical,
    );
    assert!(outside.is_err());
    let outside = crate::runtime::integrity_terminal::query(
        &db,
        "unrelated",
        &terminal::parse(&command).unwrap().canonical,
    );
    assert!(outside.is_err());
}

#[test]
fn trace_includes_frozen_fx_inputs_in_the_private_check_scope() {
    let (db, _, _) = fixture();
    let suite = crate::checks::suite::builtin(
        "quarterly_close",
        Scope {
            portfolio: "core".into(),
            periods: 4,
        },
    )
    .unwrap();
    let mut snapshot =
        crate::checks::snapshot::load(&db, &suite.manifest().scope, chrono::Utc::now()).unwrap();
    let raw = connector::fixture(b"synthetic frozen rate", "https://example.test/fx");
    let rate = connector::claim(
        "ecb_fx",
        "FX:EUR/USD".into(),
        "fx.reference_rate",
        "2026-09-01".into(),
        "1.10000".into(),
        "USD".into(),
        Some("USD".into()),
        "frozen-rate".into(),
        raw.fetched_at,
        raw.fetched_at,
        &raw,
        BTreeMap::new(),
    );
    snapshot.fx_rates.push(rate.clone());
    let checked = crate::checks::engine::execute_snapshot(&db, &suite, &snapshot, None).unwrap();
    let query = terminal::parse(&format!("TRACE {} --run {}", rate.id, checked.id)).unwrap();
    let traced = crate::runtime::integrity_terminal::query(&db, "core", &query.canonical).unwrap();
    assert_eq!(traced.rows[0]["value"], "1.10000");
    assert!(crate::commands::trace(&db, &rate.id, None).is_err());
    assert_eq!(
        crate::commands::trace(&db, &rate.id, Some(&checked.id))
            .unwrap()
            .check_run_ids,
        vec![checked.id]
    );
    let mut conflict = snapshot.facts[0].claims[0].clone();
    conflict.value = "0".into();
    snapshot.fx_rates.push(conflict.clone());
    let ambiguous = crate::checks::engine::execute_snapshot(&db, &suite, &snapshot, None).unwrap();
    assert!(
        crate::commands::trace(&db, &conflict.id, Some(&ambiguous.id))
            .unwrap_err()
            .contains("conflicting frozen versions")
    );
}
