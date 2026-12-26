use super::*;
use crate::{
    contracts::{NewThreadInput, ThreadKind, Verdict},
    index::database::Database,
    runtime::{terminal, threads},
    sources::{
        connector::{self, Connector, SourceQuery},
        connectors::ecb_fx::EcbFx,
        sync,
    },
};

fn fixture() -> (
    tempfile::TempDir,
    Database,
    Database,
    uuid::Uuid,
    crate::runtime::terminal::TerminalBlock,
) {
    let dir = tempfile::tempdir().unwrap();
    let reference = Database::open_reference(&dir.path().join("reference.sqlite")).unwrap();
    let database = Database::open_in_memory().unwrap();
    let raw = connector::fixture(
        include_bytes!("../../fixtures/public/ecb-daily.xml"),
        "https://www.ecb.europa.eu/stats/eurofxref/eurofxref-daily.xml",
    );
    let q = SourceQuery {
        start_date: None,
        end_date: None,
        entity: None,
        force_refresh: false,
        offline: true,
    };
    let claims = EcbFx.normalise(&raw, raw.fetched_at).unwrap();
    sync::persist(&reference, &EcbFx, &EcbFx.plan(&q).unwrap(), &raw, &claims).unwrap();
    let thread = threads::create(
        &database,
        NewThreadInput {
            title: "Research".into(),
            kind: ThreadKind::Terminal,
            scope: "PUBLIC".into(),
            period: None,
        },
    )
    .unwrap();
    let block = terminal::execute_public_and_persist(
        &database,
        Some(&reference),
        None,
        thread.id,
        "FX:EUR/GBP FA | chart",
        "FX:EUR/GBP FA | chart",
    )
    .unwrap();
    (dir, database, reference, thread.id, block)
}
#[test]
fn research_methodology_is_deterministic_and_invalid_interpretation_propagates() {
    let (_dir, _db, reference, _thread, block) = fixture();
    let snapshot = crate::checks::snapshot::load(
        &reference,
        &crate::checks::suite::Scope {
            portfolio: "FX:EUR/GBP".into(),
            periods: 4,
        },
        block.created_at,
    )
    .unwrap();
    let first = compose::assemble(&block, &snapshot, None, None).unwrap();
    let second = compose::assemble(&block, &snapshot, None, None).unwrap();
    assert_eq!(first, second);
    assert_eq!(first.cells[0].value, "0.85740");
    assert_eq!(first.cells[0].verdict, Verdict::NotChecked);
    assert!(!first.cells[0].citations.is_empty());
    assert!(
        compose::assemble(&block, &snapshot, None, Some("Revenue was 123.".into()))
            .unwrap_err()
            .contains("numeric literals")
    );
    let mut uncited = block;
    uncited.output.row_citations[0].clear();
    assert!(
        compose::assemble(&uncited, &snapshot, None, None)
            .unwrap_err()
            .contains("citation")
    );
}
#[test]
fn reconciliation_calculations_are_derived_and_cite_both_inputs() {
    use crate::{contracts::ProvenanceClass, models::store};
    let (_dir, db, reference, thread, _) = fixture();
    let original = reference
        .with_connection(|c| store::claims(c))
        .unwrap()
        .into_iter()
        .find(|c| c.currency == "GBP")
        .unwrap();
    let mut other = original.clone();
    other.id = "synthetic-secondary-rate".into();
    other.source_id = "local_pdf".into();
    other.value = "0.85000".into();
    other.citation.backend_record_id = "synthetic-secondary-observation".into();
    reference
        .with_connection(|c| {
            store::persist_claim(c, &other)?;
            store::refresh_resolutions(c, chrono::Utc::now().timestamp())
        })
        .unwrap();
    let command = format!("{} RECON {}", original.entity_id, original.model_id);
    let block = terminal::execute_public_and_persist(
        &db,
        Some(&reference),
        None,
        thread,
        &command,
        &command,
    )
    .unwrap();
    let saved = compose::build(&db, &reference, thread, block.id, None, false).unwrap();
    assert_eq!(
        saved.answer.cells.len(),
        4,
        "scale belongs to metadata, not answer values"
    );
    for cell in &saved.answer.cells {
        assert!(cell.citations.contains(&original.citation));
        assert!(cell.citations.contains(&other.citation));
        if cell.label.ends_with("spread") {
            assert_eq!(cell.value, "0.00740");
            assert_eq!(cell.provenance, ProvenanceClass::Derived);
        } else {
            assert!(cell.label.ends_with("value"));
            assert_eq!(cell.provenance, ProvenanceClass::Sourced);
            assert!(cell.value == original.value || cell.value == other.value);
        }
    }
    assert!(saved.export_block_reason.is_some());
    if let Some(chart) = &saved.answer.chart {
        assert_eq!(
            chart
                .draft()
                .series
                .iter()
                .find(|s| s.key == "spread")
                .unwrap()
                .provenance,
            ProvenanceClass::Derived
        );
    }
}

#[test]
fn persisted_answers_reopen_and_promote_with_their_own_receipt() {
    let (_dir, db, reference, thread, block) = fixture();
    let first = compose::build(&db, &reference, thread, block.id, None, false).unwrap();
    let second = compose::build(&db, &reference, thread, block.id, None, false).unwrap();
    assert_eq!(first, second);
    let promoted = terminal::promote_with_evidence(
        &db,
        &reference,
        thread,
        block.id,
        crate::runtime::receipt::ReceiptActor {
            user_id: "test-analyst".into(),
            org_id: "test-org".into(),
        },
    )
    .unwrap();
    let answer = promoted.artifact.research_answer.unwrap();
    let receipt = answer.receipt.as_ref().unwrap();
    assert_eq!(receipt.fingerprint, answer.fingerprint);
    assert_eq!(receipt.entries[0].value, "0.85740");
    assert_eq!(receipt.entries[0].verdict, Verdict::NotChecked);
    assert!(receipt.signature.is_none());
}

#[test]
fn public_pipeline_preserves_source_and_fraction_provenance_through_saved_receipts() {
    use crate::{contracts::ProvenanceClass, models::store, runtime::receipt};
    let (_dir, db, reference, thread, _) = fixture();
    let original = reference
        .with_connection(|c| store::claims(c))
        .unwrap()
        .into_iter()
        .find(|claim| claim.currency == "GBP")
        .unwrap();
    // Public FA retains distinct reporting durations ending on the latest day.
    for (period, value) in [("2026-09-01/2026-09-08", "1.71480")] {
        let mut claim = original.clone();
        claim.id = format!("synthetic-rate-{period}");
        claim.period = period.into();
        claim.value = value.into();
        claim.citation.backend_record_id = claim.id.clone();
        reference
            .with_connection(|c| store::persist_claim(c, &claim))
            .unwrap();
    }
    reference
        .with_connection(|c| store::refresh_resolutions(c, chrono::Utc::now().timestamp()))
        .unwrap();
    let command =
        "FX:EUR/GBP FA | sort value asc | derive value percent_of_total as custom_ratio | chart";
    let block =
        terminal::execute_public_and_persist(&db, Some(&reference), None, thread, command, command)
            .unwrap();
    assert_eq!(block.output.rows.len(), 2);
    assert_eq!(block.output.rows[0]["value"], "0.85740");
    assert_eq!(block.output.rows[0]["custom_ratio"], "100/3");
    assert_eq!(block.output.rows[1]["custom_ratio"], "200/3");
    let saved = compose::build(&db, &reference, thread, block.id, None, false).unwrap();
    assert_eq!(
        saved,
        compose::build(&db, &reference, thread, block.id, None, false).unwrap()
    );
    assert_eq!(saved.answer.cells.len(), 4);
    for cell in &saved.answer.cells {
        assert!(!cell.citations.is_empty());
        if cell.label.ends_with("custom_ratio") {
            assert_eq!(cell.provenance, ProvenanceClass::Derived);
            assert_eq!(cell.citations.len(), 2);
            assert!(matches!(cell.value.as_str(), "100/3" | "200/3"));
        } else {
            assert_eq!(cell.provenance, ProvenanceClass::Sourced);
            assert!(matches!(cell.value.as_str(), "0.85740" | "1.71480"));
        }
    }
    let promoted = terminal::promote_with_evidence(
        &db,
        &reference,
        thread,
        block.id,
        receipt::ReceiptActor {
            user_id: "test-analyst".into(),
            org_id: "test-org".into(),
        },
    )
    .unwrap();
    let receipt = promoted.artifact.receipt.as_ref().unwrap();
    let material = promoted.verification_document.as_deref().unwrap();
    assert_eq!(
        receipt::verify_document(receipt, &block.manifest.title, material.as_bytes()),
        receipt::ReceiptVerification::Match
    );
    assert!(
        receipt
            .entries
            .iter()
            .any(|entry| entry.value == "100/3" && entry.provenance == ProvenanceClass::Derived)
    );
    let reopened = terminal::list_promoted_views(&db, thread).unwrap();
    assert_eq!(reopened, vec![promoted]);
}

#[test]
fn saved_answer_mutations_cannot_be_reopened_or_exported() {
    let (_dir, db, reference, thread, block) = fixture();
    let saved = compose::build(&db, &reference, thread, block.id, None, false).unwrap();
    compose::verify_record(&saved, &block).unwrap();
    let mut altered = serde_json::to_value(&saved).unwrap();
    altered["answer"]["cells"][0]["value"] = "999999".into();
    let altered: SavedResearchAnswer = serde_json::from_value(altered).unwrap();
    assert!(
        compose::verify_record(&altered, &block)
            .unwrap_err()
            .contains("content changed")
    );
    db.with_connection(|c| {
        c.execute(
            "UPDATE research_answers SET payload=?2 WHERE id=?1",
            rusqlite::params![saved.id, serde_json::to_string(&altered).unwrap()],
        )
    })
    .unwrap();
    assert!(compose::build(&db, &reference, thread, block.id, None, false).is_err());
}
