use super::*;
use crate::sources::{
    connector::{self, Connector, SourceQuery},
    connectors::gleif::Gleif,
    sync,
};

fn fixture() -> (Database, Database, String) {
    let db = Database::open_in_memory().unwrap();
    db.with_connection(|c|c.execute("INSERT INTO entities(id,kind,canonical_name,in_portfolio) VALUES('private:internal-only','company','Portfolio entity',1),('other','company','Other entity',1)",[])).unwrap();
    let reference = Database::open_reference_in_memory().unwrap();
    let mut payload: serde_json::Value =
        serde_json::from_slice(include_bytes!("../../../fixtures/public/gleif-lei.json")).unwrap();
    payload["data"]["attributes"]["entity"]["otherNames"] =
        serde_json::json!([{"name":"Synthetic legal alias","type":"PREVIOUS_LEGAL_NAME"}]);
    let query = SourceQuery {
        start_date: None,
        end_date: None,
        entity: Some("HWUPKR0MPOU8FGXBT394".into()),
        force_refresh: false,
        offline: true,
    };
    let plan = Gleif.plan(&query).unwrap();
    let raw = connector::fixture(&serde_json::to_vec(&payload).unwrap(), plan.url.as_str());
    let claims = Gleif.normalise(&raw, raw.fetched_at).unwrap();
    sync::persist(&reference, &Gleif, &plan, &raw, &claims).unwrap();
    let id = list(&reference)
        .unwrap()
        .into_iter()
        .find(|a| a.alias == "Synthetic legal alias")
        .unwrap()
        .id;
    (db, reference, id)
}

fn link(db: &Database, reference: &Database) {
    super::super::reference_links::decide(
        db,
        reference,
        super::super::reference_links::ReferenceLinkInput {
            entity_id: "private:internal-only".into(),
            public_id: "LEI:HWUPKR0MPOU8FGXBT394".into(),
            reason: "Verified the public identifier".into(),
        },
        "local-user",
    )
    .unwrap();
}

#[test]
fn public_alias_review_requires_explicit_link_and_adoption_for_portfolio_resolution() {
    let (db, reference, id) = fixture();
    assert!(review(&reference, &id, true, " ", "local-user").is_err());
    assert!(adopt(&db, &reference, &id, "Reviewed", "local-user").is_err());
    review(
        &reference,
        &id,
        true,
        "Legal-name evidence reviewed",
        "local-user",
    )
    .unwrap();
    assert!(review(&reference, &id, false, "Changed mind", "local-user").is_err());
    assert!(
        adopt(&db, &reference, &id, "Reviewed", "local-user")
            .unwrap_err()
            .contains("identity link")
    );
    link(&db, &reference);
    assert!(
        crate::graph::resolution::export_alias_table(&db)
            .unwrap()
            .decisions
            .is_empty()
    );
    assert_eq!(
        adopt(
            &db,
            &reference,
            &id,
            "Use the verified portfolio identity",
            "local-user"
        )
        .unwrap(),
        "private:internal-only"
    );
    let decisions = crate::graph::resolution::export_alias_table(&db)
        .unwrap()
        .decisions;
    assert_eq!(decisions[0].alias, "Synthetic legal alias");
    assert_eq!(decisions[0].decided_by, "local-user");
    reference
        .with_connection(|c| {
            let count: u32 = c.query_row(
                "SELECT COUNT(*) FROM app_metadata WHERE value LIKE '%private:internal-only%'",
                [],
                |r| r.get(0),
            )?;
            assert_eq!(count, 0);
            Ok(())
        })
        .unwrap();
    db.with_connection(|c| {
        let reason:String=c.query_row("SELECT json_extract(value,'$.reason') FROM app_metadata WHERE key LIKE 'reference_alias_adoption:%'",[],|r|r.get(0))?;
        assert_eq!(reason,"Use the verified portfolio identity");
        Ok(())
    }).unwrap();
}

#[test]
fn rejection_and_conflicting_private_decisions_cannot_be_silently_adopted() {
    let (db, reference, id) = fixture();
    review(&reference, &id, false, "Wrong identity", "local-user").unwrap();
    assert!(adopt(&db, &reference, &id, "Reviewed", "local-user").is_err());
    assert_eq!(
        list(&reference)
            .unwrap()
            .iter()
            .find(|a| a.id == id)
            .unwrap()
            .status,
        "rejected"
    );
    let (db, reference, id) = fixture();
    review(&reference, &id, true, "Verified", "local-user").unwrap();
    link(&db, &reference);
    crate::graph::resolution::persist_alias(
        &db,
        crate::graph::resolution::AliasDecision {
            alias: "Synthetic legal alias".into(),
            entity_id: "other".into(),
            decided_by: "earlier-analyst".into(),
            decided_at: 1,
        },
    )
    .unwrap();
    assert!(
        adopt(&db, &reference, &id, "Reviewed", "local-user")
            .unwrap_err()
            .contains("already points")
    );
    assert_eq!(
        crate::graph::resolution::export_alias_table(&db)
            .unwrap()
            .decisions[0]
            .entity_id,
        "other"
    );
}
