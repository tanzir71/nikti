use super::*;
use crate::sources::{
    connector::{self, Connector},
    connectors::ecb_fx::EcbFx,
};

fn fixture(db: &Database, agreement: bool) -> Vec<FactClaim> {
    let raw = connector::fixture(
        include_bytes!("../../fixtures/public/ecb-history.csv"),
        "https://data-api.ecb.europa.eu/service/data/EXR/D.GBP+USD.EUR.SP00.A?startPeriod=2026-04-01&endPeriod=2026-04-08&format=csvdata",
    );
    let mut claims = EcbFx.normalise(&raw, raw.fetched_at).unwrap();
    for (source, currency, value) in [
        ("local_pdf", "USD", "4.6393"),
        (
            "sec_edgar",
            "GBP",
            if agreement { "3.48517" } else { "3.4860412925" },
        ),
    ] {
        claims.push(connector::claim(
            source,
            "entity".into(),
            "income_statement.revenue",
            "2026-04-01/2026-04-08".into(),
            value.into(),
            currency.into(),
            Some(currency.into()),
            source.into(),
            raw.fetched_at,
            raw.fetched_at,
            &raw,
            BTreeMap::new(),
        ));
    }
    db.with_connection(|c| {
        let public:bool=c.query_row("SELECT NOT EXISTS(SELECT 1 FROM sqlite_master WHERE name='runs')",[],|r|r.get(0))?;
        for claim in &claims {
            if public {c.execute("INSERT OR IGNORE INTO entities(id,kind,canonical_name,in_portfolio,origin) VALUES(?1,'company',?1,0,?2)",params![claim.entity_id,claim.source_id])?;} else {c.execute("INSERT OR IGNORE INTO entities(id,kind,canonical_name,in_portfolio) VALUES(?1,'company',?1,?2)",params![claim.entity_id,claim.entity_id=="entity"])?;}
            c.execute("INSERT OR IGNORE INTO documents(id,source,content_hash) VALUES(?1,'local','synthetic-hash')",[&claim.citation.document_id])?;
            store::persist_claim(c,claim)?;
        }
        store::refresh_resolutions(c,raw.fetched_at.timestamp())
    }).unwrap();
    claims
}
fn decision(review: &Disagreement, select: bool) -> ResolutionDecision {
    ResolutionDecision {
        disagreement_id: review.id.clone(),
        selected_claim_id: select.then(|| review.claim_ids[0].clone()),
        reason: "Reviewed the original statements and the cited period-average calculation".into(),
    }
}

#[test]
fn contradictions_require_selection_and_keep_originals_and_append_only_decisions() {
    for db in [
        Database::open_in_memory().unwrap(),
        Database::open_reference_in_memory().unwrap(),
    ] {
        fixture(&db, false);
        let before = db.with_connection(|c| store::claims(c)).unwrap();
        let review = super::super::decisions::list(&db, Some("entity"))
            .unwrap()
            .remove(0);
        let p = review
            .currency_comparison
            .as_ref()
            .unwrap()
            .projection
            .as_ref()
            .unwrap();
        assert_eq!(p.verdict, Verdict::Contradicted);
        assert_eq!(p.citations.len(), 10);
        assert!(
            super::super::export::require_resolved(&db, "entity")
                .unwrap_err()
                .contains("currency reconciliation")
        );
        let accepted =
            super::super::decisions::decide(&db, &decision(&review, false), "analyst").unwrap();
        assert_eq!(accepted.status, DisagreementStatus::Accepted);
        assert!(super::super::export::require_resolved(&db, "entity").is_err());
        let selected =
            super::super::decisions::decide(&db, &decision(&review, true), "analyst").unwrap();
        assert_eq!(selected.status, DisagreementStatus::Resolved);
        super::super::export::require_resolved(&db, "entity").unwrap();
        assert_eq!(current(&db).unwrap()[0], selected);
        assert_eq!(db.with_connection(|c| store::claims(c)).unwrap(), before);
        db.with_connection(|c| {
            assert_eq!(
                c.query_row("SELECT COUNT(*) FROM currency_review_decisions", [], |r| {
                    r.get::<_, u32>(0)
                })?,
                2
            );
            assert!(
                c.execute("UPDATE currency_review_decisions SET reason='rewrite'", [])
                    .is_err()
            );
            assert!(
                c.execute("DELETE FROM currency_review_decisions", [])
                    .is_err()
            );
            Ok(())
        })
        .unwrap();
    }
}

#[test]
fn amount_rate_scale_and_identity_changes_invalidate_decisions_but_refresh_times_do_not() {
    for mutation in [
        "UPDATE fact_claims SET value='5' WHERE source_id='local_pdf'",
        "UPDATE fact_claims SET value='1.2' WHERE source_id='ecb_fx' AND currency='USD'",
        "UPDATE fact_claims SET scale=6 WHERE source_id='local_pdf'",
        "UPDATE fact_claims SET extra_json=json_set(extra_json,'$.unmet_identity_link','Confirm counterparty identity') WHERE source_id='sec_edgar'",
    ] {
        let db = Database::open_in_memory().unwrap();
        fixture(&db, false);
        let review = current(&db).unwrap().remove(0);
        super::super::decisions::decide(&db, &decision(&review, true), "analyst").unwrap();
        db.with_connection(|c| c.execute("UPDATE fact_claims SET fetched_at=fetched_at+10", []))
            .unwrap();
        assert_eq!(
            current(&db).unwrap()[0].status,
            DisagreementStatus::Resolved
        );
        db.with_connection(|c| {
            c.execute(mutation, [])?;
            store::refresh_resolutions(c, Utc::now().timestamp())
        })
        .unwrap();
        let changed = current(&db).unwrap().remove(0);
        assert_ne!(changed.id, review.id);
        assert!(is_blocking(&changed));
        assert!(
            super::super::decisions::decide(&db, &decision(&review, true), "analyst")
                .unwrap_err()
                .contains("changed")
        );
        assert!(super::super::export::require_resolved(&db, "entity").is_err());
    }
}

#[test]
fn missing_and_unavailable_rates_cannot_be_approved_and_agreement_clears_automatically() {
    let db = Database::open_in_memory().unwrap();
    fixture(&db, true);
    assert!(list(&db, None).unwrap().is_empty());
    super::super::export::require_resolved(&db, "entity").unwrap();
    db.with_connection(|c|c.execute("UPDATE sources SET last_error='Offline: live freshness was not checked' WHERE id='ecb_fx'",[])).unwrap();
    let failed = current(&db).unwrap().remove(0);
    assert!(
        failed
            .currency_comparison
            .as_ref()
            .unwrap()
            .projection
            .is_none()
    );
    assert!(
        super::super::decisions::decide(&db, &decision(&failed, true), "analyst")
            .unwrap_err()
            .contains("NotChecked")
    );
    db.with_connection(|c| {
        c.execute("UPDATE sources SET last_error=NULL WHERE id='ecb_fx'", [])?;
        c.execute(
            "UPDATE fact_claims SET active=0 WHERE source_id='ecb_fx' AND period='2026-04-01'",
            [],
        )
    })
    .unwrap();
    let missing = current(&db).unwrap().remove(0);
    assert!(missing.reason.contains("No cached ECB"));
    assert_ne!(failed.id, missing.id);
    assert!(super::super::decisions::decide(&db, &decision(&missing, true), "analyst").is_err());
    let mut invalid = decision(&missing, false);
    invalid.reason = " ".into();
    assert!(super::super::decisions::decide(&db, &invalid, "analyst").is_err());
}

#[test]
fn selection_survives_reopening_each_store() {
    let temp = tempfile::tempdir().unwrap();
    for reference in [false, true] {
        let path = temp.path().join(if reference {
            "reference.sqlite"
        } else {
            "private.sqlite"
        });
        let open = || {
            if reference {
                Database::open_reference(&path)
            } else {
                Database::open(&path)
            }
        };
        let selected = {
            let db = open().unwrap();
            fixture(&db, false);
            let review = current(&db).unwrap().remove(0);
            super::super::decisions::decide(&db, &decision(&review, true), "analyst").unwrap()
        };
        let db = open().unwrap();
        assert_eq!(current(&db).unwrap()[0], selected);
        db.with_connection(|c| {
            assert_eq!(
                c.pragma_query_value(None, "user_version", |r| r.get::<_, u32>(0))?,
                if reference {
                    crate::index::database::schema::REFERENCE_VERSION as u32
                } else {
                    crate::index::database::schema::CURRENT_VERSION as u32
                }
            );
            Ok(())
        })
        .unwrap();
    }
}

#[test]
fn recon_retains_originals_projects_both_sources_and_freezes_research_gaps() {
    use crate::{
        checks::{snapshot, suite::Scope},
        contracts::{NewThreadInput, ThreadKind},
        runtime::{terminal, threads},
    };
    let db = Database::open_in_memory().unwrap();
    fixture(&db, false);
    let thread = threads::create(
        &db,
        NewThreadInput {
            title: "Currency reconciliation".into(),
            kind: ThreadKind::Terminal,
            scope: "entity".into(),
            period: None,
        },
    )
    .unwrap();
    let command = "ENTITY RECON income_statement.revenue";
    let blocked = terminal::execute_and_persist(&db, thread.id, command, command).unwrap();
    assert_eq!(blocked.output.rows.len(), 4);
    let originals = blocked
        .output
        .rows
        .iter()
        .filter(|r| r["row_kind"] == "original")
        .collect::<Vec<_>>();
    assert_eq!(originals.len(), 2);
    assert!(
        originals
            .iter()
            .any(|r| r["value"] == "4.6393" && r["currency"] == "USD")
    );
    assert!(
        originals
            .iter()
            .any(|r| r["value"] == "3.4860412925" && r["currency"] == "GBP")
    );
    for (row, cites) in blocked
        .output
        .rows
        .iter()
        .zip(&blocked.output.row_citations)
        .filter(|(r, _)| r["row_kind"] == "currency_projection")
    {
        assert_eq!(row["verdict"], "contradicted");
        assert_eq!(row["provenance"], "derived");
        assert_eq!(row["currency"], "EUR");
        assert_eq!(cites.len(), 10);
        assert!(row["methodology"].contains("1.159825 USD/EUR"));
    }
    assert!(blocked.output.export_block_reason.is_some());
    let saved = snapshot::load(
        &db,
        &Scope {
            portfolio: "entity".into(),
            periods: 4,
        },
        Utc::now(),
    )
    .unwrap();
    let answer = crate::research::compose::assemble(&blocked, &saved, None, None).unwrap();
    assert_eq!(answer.integrity.disagreements, 1);
    let review = &saved.currency_reviews[0];
    super::super::decisions::decide(&db, &decision(review, true), "analyst").unwrap();
    let selected = terminal::execute_and_persist(&db, thread.id, command, command).unwrap();
    assert!(selected.output.export_block_reason.is_none());
    assert!(
        selected
            .output
            .rows
            .iter()
            .filter(|r| r["row_kind"] == "currency_projection")
            .all(|r| r["resolution"] == "resolved" && !r["selected_claim"].is_empty())
    );
    assert!(is_blocking(&saved.currency_reviews[0]));
    let repeated = crate::research::compose::assemble(&blocked, &saved, None, None).unwrap();
    assert_eq!(answer, repeated);
}

#[test]
fn report_requires_a_new_resolved_run_and_binds_currency_decisions_and_citations() {
    use crate::{
        contracts::{NewThreadInput, ThreadKind},
        runtime::{receipt, report, run, run_integrity, terminal, threads},
    };
    use std::io::Read;
    let db = Database::open_in_memory().unwrap();
    fixture(&db, false);
    let thread = threads::create(
        &db,
        NewThreadInput {
            title: "FX close".into(),
            kind: ThreadKind::Terminal,
            scope: "entity".into(),
            period: None,
        },
    )
    .unwrap();
    let command = "ENTITY CHECK pre_report";
    let run_check = || {
        let block = terminal::execute_and_persist(&db, thread.id, command, command).unwrap();
        uuid::Uuid::parse_str(&block.output.rows[0]["workflow_run_id"]).unwrap()
    };
    let actor = || receipt::ReceiptActor {
        user_id: "analyst".into(),
        org_id: "local".into(),
    };
    let old = run_check();
    assert!(
        report::build_for_run(&db, old, "FX close", actor())
            .unwrap_err()
            .to_string()
            .contains("currency reconciliation")
    );
    let review = current(&db).unwrap().remove(0);
    let selected =
        super::super::decisions::decide(&db, &decision(&review, true), "analyst").unwrap();
    assert!(
        report::build_for_run(&db, old, "FX close", actor())
            .unwrap_err()
            .to_string()
            .contains("Rerun")
    );
    let fresh = run_check();
    let record = run::get(&db, fresh).unwrap().unwrap();
    let frozen = run_integrity::completed(&record, run::RunStepKind::Reconcile).unwrap();
    let snapshot: run_integrity::ReconcileOutput = serde_json::from_value(frozen.clone()).unwrap();
    assert_eq!(snapshot.checks.currency_reviews[0], selected);
    let export = report::build_for_run(&db, fresh, "FX close", actor()).unwrap();
    receipt::validate_minimal_disclosure(&export.receipt).unwrap();
    let comparison = selected.currency_comparison.as_ref().unwrap();
    for expected in [
        &comparison.left.value,
        &comparison.right.value,
        &comparison.projection.as_ref().unwrap().left_eur,
        &comparison.projection.as_ref().unwrap().right_eur,
        &comparison.projection.as_ref().unwrap().delta,
    ] {
        assert!(
            export.receipt.entries.iter().any(|e| &e.value == expected),
            "Receipt is missing {expected}"
        );
    }
    let delta = export
        .receipt
        .entries
        .iter()
        .find(|e| e.slot.ends_with(":delta") && e.slot.contains(":currency:"))
        .unwrap();
    assert_eq!(delta.computed_from.len(), 10);
    assert!(
        delta
            .computed_from
            .iter()
            .all(|id| export.receipt.entries.iter().any(|e| &e.slot == id))
    );
    assert!(delta.not_checked_reason.is_none());
    let saved_decision = export
        .receipt
        .decisions
        .iter()
        .find(|d| d.review_id == selected.id)
        .unwrap();
    assert_eq!(saved_decision.selected_claim_id, selected.resolved_claim_id);
    assert_eq!(saved_decision.decided_by, "analyst");
    let serialized_receipt = serde_json::to_string(&export.receipt).unwrap();
    assert!(!serialized_receipt.contains(selected.decision_reason.as_deref().unwrap()));
    let mut altered = export.receipt.clone();
    altered.decisions[0].reason_hash = "sha256:changed".into();
    assert_eq!(
        receipt::verify_document(&altered, "FX close", &export.pdf),
        receipt::ReceiptVerification::Altered
    );
    assert_eq!(
        receipt::verify_document(&export.receipt, "FX close", &export.pdf),
        receipt::ReceiptVerification::Match
    );
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(export.docx)).unwrap();
    let mut xml = String::new();
    zip.by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    for expected in [
        selected.id.as_str(),
        selected.decision_reason.as_deref().unwrap(),
        "4.6393",
        "3.4860412925",
        "4.001",
        "period-average",
        "1.159825",
        "0.8712925",
    ] {
        assert!(xml.contains(expected), "Missing {expected}");
    }
    for c in &selected
        .currency_comparison
        .as_ref()
        .unwrap()
        .projection
        .as_ref()
        .unwrap()
        .citations
    {
        assert!(xml.contains(&c.backend_record_id));
    }
    db.with_connection(|c| {
        c.execute(
            "UPDATE fact_claims SET value='999' WHERE model_id='fx.reference_rate'",
            [],
        )
    })
    .unwrap();
    let replay = run::replay_pinned(&db, fresh).unwrap();
    assert_eq!(
        run_integrity::completed(&replay, run::RunStepKind::Reconcile).unwrap(),
        frozen
    );
    assert!(report::build_for_run(&db, fresh, "FX close", actor()).is_err());
}
