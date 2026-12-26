use super::*;
use crate::{
    contracts::ResolutionMethod,
    sources::{
        connector::{self, Connector, SourceQuery},
        connectors::sec_edgar::SecEdgar,
        sync,
    },
};

fn fixture() -> (Database, Database) {
    let db = Database::open_in_memory().unwrap();
    let reference = Database::open_reference_in_memory().unwrap();
    db.with_connection(|c| c.execute("INSERT INTO entities(id,kind,canonical_name,in_portfolio) VALUES('private','company','Apple private',1),('second','company','Second',1)",[])).unwrap();
    let raw=connector::fixture(br#"{"cik":320193,"entityName":"Apple Inc.","facts":{"us-gaap":{"Revenues":{"units":{"USD":[{"val":100,"start":"2025-01-01","end":"2025-12-31","accn":"filing-a","filed":"2026-02-01","form":"10-K"}]}}}}}"#, "https://data.sec.gov/api/xbrl/companyfacts/CIK0000320193.json");
    let query = SourceQuery {
        start_date: None,
        end_date: None,
        entity: Some("0000320193".into()),
        force_refresh: false,
        offline: true,
    };
    let claims = SecEdgar.normalise(&raw, raw.fetched_at).unwrap();
    sync::persist(
        &reference,
        &SecEdgar,
        &SecEdgar.plan(&query).unwrap(),
        &raw,
        &claims,
    )
    .unwrap();
    (db, reference)
}
fn input(entity: &str) -> ReferenceLinkInput {
    ReferenceLinkInput {
        entity_id: entity.into(),
        public_id: "SEC:0000320193".into(),
        reason: "Reviewed corporate identifier against the portfolio record".into(),
    }
}

#[test]
fn shared_exchange_rates_report_reference_failure_without_an_identity_link() {
    use crate::sources::connectors::ecb_fx::{EcbFx, URL};
    let (db, reference) = fixture();
    let raw = connector::fixture(include_bytes!("../../fixtures/public/ecb-daily.xml"), URL);
    let query = SourceQuery {
        start_date: None,
        end_date: None,
        entity: None,
        force_refresh: false,
        offline: true,
    };
    let claims = EcbFx.normalise(&raw, raw.fetched_at).unwrap();
    sync::persist(
        &reference,
        &EcbFx,
        &EcbFx.plan(&query).unwrap(),
        &raw,
        &claims,
    )
    .unwrap();
    refresh(&db, &reference).unwrap();
    assert!(list(&db).unwrap().is_empty());
    let error = decide(
        &db,
        &reference,
        ReferenceLinkInput {
            public_id: "FX:EUR/GBP".into(),
            ..input("private")
        },
        "local-user",
    )
    .unwrap_err();
    assert!(error.contains("reference dimensions"));
    unavailable(&db, "Reference store unavailable").unwrap();
    let error: String = db
        .with_connection(|c| {
            c.query_row(
                "SELECT last_error FROM sources WHERE id='ecb_fx'",
                [],
                |r| r.get(0),
            )
        })
        .unwrap();
    assert_eq!(error, "Reference store unavailable");
}

#[test]
fn explicit_identity_copies_conflicting_evidence_without_mutating_public_data() {
    let (db, reference) = fixture();
    assert_eq!(refresh(&db, &reference).unwrap(), 0);
    assert!(
        decide(
            &db,
            &reference,
            ReferenceLinkInput {
                public_id: "Apple".into(),
                ..input("private")
            },
            "local-user"
        )
        .is_err()
    );
    let original = reference.with_connection(|c| store::claims(c)).unwrap()[0].clone();
    let mut local = original.clone();
    local.id = "local-claim".into();
    local.source_id = "local_pdf".into();
    local.adapter_id = "workbook_portfolio".into();
    local.entity_id = "private".into();
    local.value = "101".into();
    local.citation.document_id = "board".into();
    local.citation.backend_record_id = "board-record".into();
    db.with_connection(|c| {
        c.execute(
            "INSERT INTO documents(id,source,content_hash) VALUES('board','local','board-hash')",
            [],
        )?;
        store::persist_claim(c, &local)
    })
    .unwrap();
    let link = decide(&db, &reference, input("private"), "local-user").unwrap();
    let claims = db.with_connection(|c| store::claims(c)).unwrap();
    assert_eq!(claims.len(), 2);
    let fact = store::resolve_group(claims.clone()).unwrap();
    assert_eq!(fact.method, ResolutionMethod::Unresolved);
    let copied = claims.iter().find(|c| c.source_id == "sec_edgar").unwrap();
    assert_eq!(copied.extra["identity_decision"], link.id);
    assert_eq!(copied.value, "100");
    assert_eq!(
        reference.with_connection(|c| store::claims(c)).unwrap(),
        vec![original.clone()]
    );
    assert_ne!(copied.citation.document_id, original.citation.document_id);
    let disagreement = super::super::decisions::list(&db, None).unwrap().remove(0);
    super::super::decisions::decide(
        &db,
        &super::super::decisions::ResolutionDecision {
            disagreement_id: disagreement.id,
            selected_claim_id: Some(copied.id.clone()),
            reason: "Confirmed the filing against the reported basis".into(),
        },
        "local-user",
    )
    .unwrap();
    let revisions = db
        .with_connection(|c| {
            c.query_row("SELECT COUNT(*) FROM fact_claim_versions", [], |r| {
                r.get::<_, u32>(0)
            })
        })
        .unwrap();
    refresh(&db, &reference).unwrap();
    db.with_connection(|c| {
        assert_eq!(
            c.query_row("SELECT COUNT(*) FROM fact_claim_versions", [], |r| r
                .get::<_, u32>(0))?,
            revisions
        );
        assert_eq!(
            c.query_row(
                "SELECT method FROM resolved_facts WHERE entity_id='private'",
                [],
                |r| r.get::<_, String>(0)
            )?,
            "analyst_decision"
        );
        assert_eq!(
            c.query_row(
                "SELECT content_hash FROM documents WHERE id=?1",
                [&copied.citation.document_id],
                |r| r.get::<_, String>(0)
            )?,
            copied.extra["reference_content_hash"]
        );
        Ok(())
    })
    .unwrap();
}

#[test]
fn relinking_retires_old_mapping_keeps_journal_and_rolls_back_invalid_decision() {
    let (db, reference) = fixture();
    decide(&db, &reference, input("private"), "local-user").unwrap();
    decide(&db, &reference, input("second"), "local-user").unwrap();
    assert_eq!(current(&db).unwrap()[0].entity_id, "second");
    assert_eq!(list(&db).unwrap().len(), 2);
    assert!(decide(&db, &reference, input("unknown"), "local-user").is_err());
    assert_eq!(list(&db).unwrap().len(), 2);
    db.with_connection(|c| {
        assert_eq!(store::claims(c)?[0].entity_id, "second");
        assert_eq!(
            c.query_row("SELECT COUNT(*) FROM fact_claims WHERE active=0", [], |r| r
                .get::<_, u32>(0))?,
            1
        );
        Ok(())
    })
    .unwrap();
    unavailable(&db, "Reference store unavailable").unwrap();
    assert!(
        crate::sources::coverage::freshness_map(&db, Utc::now())
            .unwrap()
            .iter()
            .any(|s| s.source.id == "sec_edgar")
    );
}
