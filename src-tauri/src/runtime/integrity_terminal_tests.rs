use super::{
    integrity_terminal as terminal,
    terminal::{self as grammar, TerminalCommand},
};
use crate::{
    index::database::Database,
    models::{
        decisions::{self, ResolutionDecision},
        store,
    },
    sources::{
        connector::{self, Connector, SourceQuery},
        connectors::ecb_fx::EcbFx,
        sync,
    },
};

fn fixture() -> (tempfile::TempDir, Database) {
    let directory = tempfile::tempdir().unwrap();
    let db = Database::open_reference(&directory.path().join("reference.sqlite")).unwrap();
    let raw = connector::fixture(
        include_bytes!("../../fixtures/public/ecb-daily.xml"),
        "https://www.ecb.europa.eu/stats/eurofxref/eurofxref-daily.xml",
    );
    let query = SourceQuery {
        start_date: None,
        end_date: None,
        entity: None,
        force_refresh: false,
        offline: true,
    };
    let claims = EcbFx.normalise(&raw, raw.fetched_at).unwrap();
    sync::persist(&db, &EcbFx, &EcbFx.plan(&query).unwrap(), &raw, &claims).unwrap();
    (directory, db)
}

#[test]
fn local_freshness_needs_no_credentials_for_execution_or_pinned_refresh() {
    use crate::contracts::{NewThreadInput, ThreadKind};
    let db = Database::open_in_memory().unwrap();
    let thread = super::threads::create(
        &db,
        NewThreadInput {
            title: "Freshness review".into(),
            scope: "core".into(),
            kind: ThreadKind::Terminal,
            period: None,
        },
    )
    .unwrap();
    let original =
        grammar::execute_and_persist(&db, thread.id, "CORE FRESH", "CORE FRESH").unwrap();
    let local = original
        .output
        .rows
        .iter()
        .find(|r| r["source"] == "local_pdf")
        .unwrap();
    assert!(local["missing_credentials"].is_empty());
    grammar::pin_persisted_block(&db, thread.id, original.id).unwrap();
    let refreshed = grammar::refresh_pinned_with_reference(&db, None, None, thread.id)
        .unwrap()
        .unwrap();
    let local = refreshed
        .block
        .output
        .rows
        .iter()
        .find(|r| r["source"] == "local_pdf")
        .unwrap();
    assert!(local["missing_credentials"].is_empty());
    assert_eq!(
        grammar::list_blocks(&db, thread.id).unwrap(),
        vec![original]
    );
    let (_dir, reference) = fixture();
    let public = terminal::query(
        &reference,
        "PUBLIC",
        &grammar::parse("FX:ALL FRESH").unwrap().canonical,
    )
    .unwrap();
    assert!(public.rows.iter().all(|r| r["source"] != "local_pdf"));
}

#[test]
fn coverage_pins_accept_only_the_exact_legacy_binding_shape() {
    use crate::{
        contracts::{NewThreadInput, ThreadKind},
        runtime::views::BindingTool,
    };
    let db = Database::open_in_memory().unwrap();
    let thread = super::threads::create(
        &db,
        NewThreadInput {
            title: "Coverage review".into(),
            scope: "core".into(),
            kind: ThreadKind::Terminal,
            period: None,
        },
    )
    .unwrap();
    let block =
        grammar::execute_and_persist(&db, thread.id, "CORE COVERAGE", "CORE COVERAGE").unwrap();
    assert_eq!(block.manifest.bindings[0].tool, BindingTool::IntegrityQuery);
    grammar::pin_persisted_block(&db, thread.id, block.id).unwrap();
    let mut legacy = block.manifest.clone();
    legacy.bindings[0].tool = BindingTool::QueryGraph;
    legacy.bindings[0].params =
        std::collections::BTreeMap::from([("entities".into(), "CORE".into())]);
    db.with_connection(|c| {
        c.execute(
            "UPDATE threads SET manifest=?2 WHERE id=?1",
            rusqlite::params![
                thread.id.to_string(),
                serde_json::to_string(&legacy).unwrap()
            ],
        )
    })
    .unwrap();
    assert!(
        grammar::pinned_refresh_plan(&db, thread.id)
            .unwrap()
            .is_some()
    );
    legacy.bindings[0]
        .params
        .insert("entities".into(), "OTHER".into());
    db.with_connection(|c| {
        c.execute(
            "UPDATE threads SET manifest=?2 WHERE id=?1",
            rusqlite::params![
                thread.id.to_string(),
                serde_json::to_string(&legacy).unwrap()
            ],
        )
    })
    .unwrap();
    assert!(grammar::pinned_refresh_plan(&db, thread.id).is_err());
}
#[test]
fn public_integrity_commands_read_cache_without_portfolio_or_network() {
    let (_dir, db) = fixture();
    for command in [
        "FX:EUR/GBP SOURCES",
        "FX:EUR/GBP FRESH",
        "FX:EUR/GBP CHECK quarterly_close",
        "FX:EUR/GBP COVERAGE",
        "FX:EUR/GBP RECON fx.reference_rate",
    ] {
        let parsed = grammar::parse(command).unwrap();
        let output = terminal::query(&db, "PUBLIC", &parsed.canonical).unwrap();
        assert!(!output.rows.is_empty(), "{command}");
        assert_eq!(output.rows.len(), output.row_citations.len());
    }
    let id = db
        .with_connection(|c| {
            Ok(store::claims(c)?
                .into_iter()
                .find(|c| c.entity_id == "FX:EUR/GBP")
                .unwrap()
                .id)
        })
        .unwrap();
    let output = terminal::query(
        &db,
        "PUBLIC",
        &TerminalCommand::Trace {
            cell_ref: id.clone(),
            check_run_id: None,
        },
    )
    .unwrap();
    assert_eq!(output.rows[0]["value"], "0.85740");
    assert_eq!(output.rows[0]["claim_id"], id);
}
#[test]
fn unresolved_acknowledgment_and_selection_control_export_without_editing_claims() {
    let (_dir, db) = fixture();
    let mut claim = db
        .with_connection(|c| {
            Ok(store::claims(c)?
                .into_iter()
                .find(|c| c.entity_id == "FX:EUR/GBP")
                .unwrap())
        })
        .unwrap();
    let first = terminal::query(
        &db,
        "PUBLIC",
        &grammar::parse("FX:EUR/GBP CHECK").unwrap().canonical,
    )
    .unwrap()
    .rows[0]["run_id"]
        .clone();
    claim.id = "analyst:disputed-fx".into();
    claim.source_id = "analyst".into();
    claim.value = "0.90000".into();
    claim.citation.backend_record_id = "analyst-fx-assertion".into();
    db.with_connection(|c| {
        store::persist_claim(c, &claim)?;
        store::refresh_resolutions(c, claim.fetched_at.timestamp())
    })
    .unwrap();
    assert!(
        crate::models::export::require_resolved(&db, "FX:EUR/GBP")
            .unwrap_err()
            .contains("fx.reference_rate")
    );
    let second = terminal::query(
        &db,
        "PUBLIC",
        &grammar::parse("FX:EUR/GBP CHECK").unwrap().canonical,
    )
    .unwrap()
    .rows[0]["run_id"]
        .clone();
    let changes = terminal::query(
        &db,
        "PUBLIC",
        &TerminalCommand::Diff {
            run_a: first,
            run_b: second,
        },
    )
    .unwrap();
    assert!(
        changes
            .rows
            .iter()
            .any(|r| r["kind"] == "fact" && r["change"] == "changed")
    );
    let d = decisions::list(&db, Some("FX:EUR/GBP")).unwrap().remove(0);
    decisions::decide(
        &db,
        &ResolutionDecision {
            disagreement_id: d.id.clone(),
            selected_claim_id: None,
            reason: "Awaiting analyst source correction".into(),
        },
        "analyst:test",
    )
    .unwrap();
    assert!(crate::models::export::require_resolved(&db, "FX:EUR/GBP").is_err());
    decisions::decide(
        &db,
        &ResolutionDecision {
            disagreement_id: d.id,
            selected_claim_id: Some(claim.id.clone()),
            reason: "Reviewed the cited observation".into(),
        },
        "analyst:test",
    )
    .unwrap();
    crate::models::export::require_resolved(&db, "FX:EUR/GBP").unwrap();
    claim.fetched_at += chrono::Duration::seconds(60);
    db.with_connection(|c| {
        store::persist_claim(c, &claim)?;
        store::refresh_resolutions(c, claim.fetched_at.timestamp())
    })
    .unwrap();
    crate::models::export::require_resolved(&db, "FX:EUR/GBP").unwrap();
    claim.value = "0.95000".into();
    db.with_connection(|c| {
        store::persist_claim(c, &claim)?;
        store::refresh_resolutions(c, claim.fetched_at.timestamp())
    })
    .unwrap();
    assert!(crate::models::export::require_resolved(&db, "FX:EUR/GBP").is_err());
}

#[test]
fn references_do_not_bypass_private_scope_gates() {
    let db = Database::open_in_memory().unwrap();
    let access = super::terminal::TerminalAccess {
        scopes: std::collections::BTreeSet::from(["ALLOWED".into()]),
        public_scopes: std::collections::BTreeSet::new(),
    };
    for command in [
        "DENIED CHECK",
        "DENIED RECON income_statement.revenue",
        "DENIED SOURCES",
        "DENIED FRESH",
    ] {
        assert!(grammar::dispatch(&grammar::parse(command).unwrap(), &access).is_err());
    }
    let output = terminal::query(
        &db,
        "ALLOWED",
        &TerminalCommand::Verify {
            document: "missing-document".into(),
        },
    )
    .unwrap();
    assert!(
        output
            .rows
            .iter()
            .all(|r| r["verdict"] == "not_checked" && !r["not_checked_reason"].is_empty())
    );
}

#[test]
fn historical_public_trace_survives_retired_claims_and_verifies_snapshot_binding() {
    let (_dir, db) = fixture();
    let original = db
        .with_connection(|c| {
            Ok(store::claims(c)?
                .into_iter()
                .find(|c| c.entity_id == "FX:EUR/GBP")
                .unwrap())
        })
        .unwrap();
    let checked = terminal::query(
        &db,
        "PUBLIC",
        &grammar::parse("FX:EUR/GBP CHECK").unwrap().canonical,
    )
    .unwrap();
    let run = &checked.rows[0]["run_id"];
    let parsed = grammar::parse(&format!("TRACE {} --run {run}", original.id)).unwrap();
    let before = terminal::query(&db, "PUBLIC", &parsed.canonical).unwrap();
    db.with_connection(|c| {
        c.execute(
            "UPDATE fact_claims SET active=0 WHERE id=?1",
            [&original.id],
        )
    })
    .unwrap();
    assert!(crate::commands::trace(&db, &original.id, None).is_err());
    assert!(grammar::public_integrity(&parsed.canonical, Some(&db)));
    let after = terminal::query(&db, "PUBLIC", &parsed.canonical).unwrap();
    assert_eq!(before, after);
    assert_eq!(after.rows[0]["value"], original.value);
    assert_eq!(after.rows[0]["selected_check_run_id"], *run);
    assert_eq!(after.row_citations[0], vec![original.citation]);
    let missing = grammar::parse(&format!("TRACE absent --run {run}")).unwrap();
    assert!(grammar::public_integrity(&missing.canonical, Some(&db)));
    assert!(
        terminal::query(&db, "PUBLIC", &missing.canonical)
            .unwrap_err()
            .to_string()
            .contains("absent from the selected run")
    );
    db.with_connection(|c| c.execute("UPDATE check_runs SET snapshot=json_set(snapshot,'$.facts[0].claims[0].value','999') WHERE id=?1", [run])).unwrap();
    assert!(
        terminal::query(&db, "PUBLIC", &parsed.canonical)
            .unwrap_err()
            .to_string()
            .contains("snapshot binding")
    );
}

#[test]
fn why_exposes_the_selected_runs_claims_and_never_substitutes_current_values() {
    use crate::{
        checks::{engine, suite},
        contracts::{AuthorityTier, ProvenanceClass},
    };
    use std::collections::BTreeMap;
    let (_dir, db) = fixture();
    let mut manual = db
        .with_connection(|c| {
            Ok(store::claims(c)?
                .into_iter()
                .find(|c| c.entity_id == "FX:EUR/GBP")
                .unwrap())
        })
        .unwrap();
    manual.id = "manual-fx".into();
    manual.source_id = "analyst".into();
    manual.value = "0.90000".into();
    manual.authority = AuthorityTier::Analyst;
    manual.provenance = ProvenanceClass::Analyst;
    manual.citation.backend_record_id = "manual-fx-source".into();
    let suite = suite::validate(suite::CheckSuite {
        suite_version: 1,
        id: "lineage_fixture".into(),
        title: "Lineage fixture".into(),
        scope: suite::Scope {
            portfolio: "FX:EUR/GBP".into(),
            periods: 4,
        },
        checks: vec![suite::SuiteCheck {
            id: "model_cross_source".into(),
            params: BTreeMap::from([("model_id".into(), "fx.reference_rate".into())]),
        }],
        on_unmet_requirement: suite::OnUnmetRequirement::BlindSpot,
    })
    .unwrap();
    let persist = |claim: &crate::contracts::FactClaim| {
        db.with_connection(|c| {
            store::persist_claim(c, claim)?;
            store::refresh_resolutions(c, claim.fetched_at.timestamp())
        })
        .unwrap();
        engine::execute(&db, &suite, manual.fetched_at, None).unwrap()
    };
    let first = persist(&manual);
    assert_eq!(first.outcome.findings.len(), 1);
    let fingerprint = &first.outcome.findings[0].fingerprint;
    manual.value = "0.95000".into();
    let second = persist(&manual);
    assert_eq!(second.outcome.findings[0].fingerprint, *fingerprint);
    let latest = terminal::query(
        &db,
        "PUBLIC",
        &grammar::parse(&format!("WHY {fingerprint}"))
            .unwrap()
            .canonical,
    )
    .unwrap();
    assert!(latest.rows.iter().any(|r| r["value"] == "0.95000"));
    let historical_command =
        grammar::parse(&format!("WHY {fingerprint} --run {}", first.id)).unwrap();
    let historical = terminal::query(&db, "PUBLIC", &historical_command.canonical).unwrap();
    assert_eq!(historical.rows.len(), 2);
    assert!(historical.rows.iter().any(|r| r["value"] == "0.90000"));
    assert!(
        historical
            .rows
            .iter()
            .all(|r| r["lineage_status"] == "traced" && r["check_run_id"] == first.id)
    );
    for (row, citations) in historical.rows.iter().zip(&historical.row_citations) {
        let trace = terminal::query(
            &db,
            "PUBLIC",
            &grammar::parse(&row["trace_command"]).unwrap().canonical,
        )
        .unwrap();
        assert_eq!(trace.rows[0]["value"], row["value"]);
        assert_eq!(&trace.row_citations[0], citations);
    }
    db.with_connection(|c| c.execute("UPDATE fact_claims SET value='999',active=0", []))
        .unwrap();
    assert_eq!(
        terminal::query(&db, "PUBLIC", &historical_command.canonical).unwrap(),
        historical
    );
    db.with_connection(|c| {
        c.execute(
            "UPDATE check_runs SET snapshot='malformed unrelated snapshot' WHERE id=?1",
            [&second.id],
        )
    })
    .unwrap();
    let trace = crate::commands::trace(&db, "manual-fx", Some(&first.id)).unwrap();
    assert_eq!(trace.claim.value, "0.90000");
    assert_eq!(trace.check_run_ids, vec![first.id.clone()]);
    db.with_connection(|c| c.execute("UPDATE check_runs SET snapshot=json_set(snapshot,'$.facts[0].claims[0].value','1000') WHERE id=?1",[&first.id])).unwrap();
    assert!(
        terminal::query(&db, "PUBLIC", &historical_command.canonical)
            .unwrap_err()
            .to_string()
            .contains("snapshot binding")
    );
}

#[test]
fn historical_command_selectors_are_closed_and_preserve_reference_case() {
    let id = "550e8400-e29b-41d4-a716-446655440000";
    for verb in ["TRACE", "WHY"] {
        let before = format!("case:Sensitive {verb} --run {id}");
        let after = format!("{verb} case:Sensitive --run {id}");
        assert_eq!(
            grammar::parse(&before).unwrap(),
            grammar::parse(&after).unwrap()
        );
        let parsed = grammar::parse(&after).unwrap();
        assert_eq!(grammar::parse(&parsed.canonical_text).unwrap(), parsed);
        for bad in [
            format!("{verb} claim --run nope"),
            format!("{verb} claim --at {id}"),
            format!("{verb} claim --run {id} extra"),
            format!("{verb} claim {id}"),
            format!("{verb} claim --run"),
            format!("{verb} claim --run {id} --run {id}"),
        ] {
            assert!(grammar::parse(&bad).is_err(), "{bad}");
        }
    }
    let legacy: TerminalCommand =
        serde_json::from_value(serde_json::json!({"command":"trace","cell_ref":"case:Sensitive"}))
            .unwrap();
    assert_eq!(
        legacy,
        grammar::parse("TRACE case:Sensitive").unwrap().canonical
    );
    assert!(
        serde_json::to_value(legacy)
            .unwrap()
            .get("check_run_id")
            .is_none()
    );
}
