use super::*;
use crate::{contracts::Verdict, models::store};
use std::sync::Arc;
const LEI: &str = "HWUPKR0MPOU8FGXBT394";
const ROOT: &[u8] = include_bytes!("../../fixtures/public/gleif-lei.json");
const PAGES: [&[u8]; 4] = [
    include_bytes!("../../fixtures/public/gleif-children-page1.json"),
    include_bytes!("../../fixtures/public/gleif-children-page2.json"),
    include_bytes!("../../fixtures/public/gleif-children-page3.json"),
    include_bytes!("../../fixtures/public/gleif-children-page4.json"),
];
fn query(offline: bool) -> SourceQuery {
    SourceQuery {
        start_date: None,
        end_date: None,
        entity: Some(format!("LEI:{LEI}")),
        force_refresh: false,
        offline,
    }
}
fn builder() -> Builder {
    let plan = Gleif.plan(&query(false)).unwrap();
    let raw = connector::fixture(ROOT, plan.url.as_str());
    Builder::new(&query(false), plan, raw).unwrap()
}
fn push(b: &mut Builder, bytes: &[u8]) -> Result<(), ConnectorError> {
    let plan = b.next_plan()?.unwrap();
    let raw = connector::fixture(bytes, plan.url.as_str());
    b.push(plan, raw)
}
fn recorded() -> Collection {
    let mut b = builder();
    for bytes in PAGES {
        push(&mut b, bytes).unwrap();
    }
    b.finish().unwrap()
}
fn changed(bytes: &[u8], edit: impl FnOnce(&mut Value)) -> Vec<u8> {
    let mut v: Value = serde_json::from_slice(bytes).unwrap();
    edit(&mut v);
    serde_json::to_vec(&v).unwrap()
}
fn empty() -> Collection {
    let root = changed(ROOT, |v| {
        v["data"]["relationships"]["direct-children"]["data"] = json!([])
    });
    let plan = Gleif.plan(&query(false)).unwrap();
    let raw = connector::fixture(&root, plan.url.as_str());
    let mut b = Builder::new(&query(false), plan, raw).unwrap();
    let page = changed(PAGES[0], |v| {
        v["data"] = json!([]);
        v["meta"]["pagination"] =
            json!({"currentPage":1,"perPage":2,"total":0,"lastPage":1,"from":null,"to":null});
        v["links"].as_object_mut().unwrap().remove("next");
    });
    push(&mut b, &page).unwrap();
    b.finish().unwrap()
}

#[tokio::test]
async fn all_recorded_pages_commit_with_original_citations_and_offline_replay() {
    let db = Arc::new(Database::open_reference_in_memory().unwrap());
    let collection = recorded();
    assert_eq!(collection.count, 26); // Two identity claims and three per child.
    assert_eq!(collection.pages.len(), 5);
    collection.persist(&db).unwrap();
    let claims = db.with_connection(|c| store::claims(c)).unwrap();
    assert_eq!(
        claims
            .iter()
            .filter(|c| c.model_id == "entity.parent")
            .count(),
        8
    );
    for claim in &claims {
        let page = collection
            .pages
            .iter()
            .find(|p| claim.citation.document_id == format!("gleif:{}", p.raw.content_hash))
            .unwrap();
        assert_eq!(claim.extra["source_url"], page.raw.url);
        assert!(
            !claim
                .extra
                .get("coverage_gaps")
                .is_some_and(|s| s.contains(CHILD_PAGE_GAP))
        );
        let manifest_claim = claims
            .iter()
            .find(|c| c.id == claim.extra["collection_manifest_claim"])
            .unwrap();
        let bindings: Value =
            serde_json::from_str(&manifest_claim.extra["hierarchy_collection"]).unwrap();
        assert_eq!(bindings["pages"].as_array().unwrap().len(), 5);
        assert_eq!(bindings["children"], 8);
    }
    db.with_connection(|c| {
        assert_eq!(
            c.query_row("SELECT COUNT(*) FROM edges", [], |r| r.get::<_, u32>(0))?,
            8
        );
        assert_eq!(
            c.query_row("SELECT COUNT(*) FROM response_cache", [], |r| r
                .get::<_, u32>(0))?,
            5
        );
        assert_eq!(
            c.query_row(
                "SELECT canonical_name FROM entities WHERE id='LEI:2549008YU9EOMHFUA249'",
                [],
                |r| r.get::<_, String>(0)
            )?,
            "APPLE OPERATIONS INDIA PRIVATE LIMITED"
        );
        Ok(())
    })
    .unwrap();
    let http = HttpClient::new(db.clone()).unwrap();
    let offline = sync::run_source(&db, &http, "gleif", &query(true), &CancellationToken::new())
        .await
        .unwrap();
    assert!(offline.cache_hit);
    assert_eq!(offline.claim_count, 26);
    assert_eq!(offline.check.verdict, Verdict::NotChecked);
    assert!(
        offline
            .check
            .not_checked_reason
            .as_ref()
            .unwrap()
            .contains("offline")
    );
    assert_eq!(db.with_connection(|c| store::claims(c)).unwrap(), claims);
    let cancelled = CancellationToken::new();
    cancelled.cancel();
    let stopped = sync::run_source(&db, &http, "gleif", &query(false), &cancelled)
        .await
        .unwrap();
    assert_eq!(stopped.check.verdict, Verdict::NotChecked);
    assert!(
        stopped
            .check
            .not_checked_reason
            .as_ref()
            .unwrap()
            .contains("cancelled")
    );
    assert_eq!(db.with_connection(|c| store::claims(c)).unwrap(), claims);
}

#[test]
fn pagination_rejects_incomplete_inconsistent_and_hostile_collections() {
    for (path, value) in [
        ("/links/next", json!("https://evil.example/steal")),
        (
            "/links/next",
            json!(format!(
                "https://api.gleif.org/api/v1/lei-records/{LEI}/direct-children?page[number]=1"
            )),
        ),
        ("/links/next", Value::Null),
        (
            "/meta/goldenCopy/publishDate",
            json!("2026-09-10T00:00:00Z"),
        ),
        ("/meta/pagination/total", json!(6401)),
        ("/meta/pagination/perPage", json!(0)),
        ("/meta/pagination/lastPage", json!(65)),
        ("/data/0/id", json!(LEI)),
    ] {
        let bytes = changed(PAGES[0], |v| *v.pointer_mut(path).unwrap() = value);
        assert!(push(&mut builder(), &bytes).is_err(), "{path}");
    }
    for suffix in [
        "?page[number]=2&filter=x",
        "?page[number]=2&page[number]=2",
        "?page[number]=3",
        "?page[number]=2#fragment",
    ] {
        assert!(
            child_plan(
                &format!("https://api.gleif.org/api/v1/lei-records/{LEI}/direct-children{suffix}"),
                LEI,
                &query(false),
                2
            )
            .is_err()
        );
    }
    let mut b = builder();
    push(&mut b, PAGES[0]).unwrap();
    assert!(b.finish().is_err());
    let first: Value = serde_json::from_slice(PAGES[0]).unwrap();
    let duplicate = changed(PAGES[1], |v| v["data"][0] = first["data"][0].clone());
    let mut b = builder();
    push(&mut b, PAGES[0]).unwrap();
    assert!(push(&mut b, &duplicate).is_err());
    let mut b = builder();
    b.bytes = MAX_BYTES;
    assert!(push(&mut b, PAGES[0]).is_err());
}

#[test]
fn private_hierarchy_retains_and_verifies_the_complete_collection_binding() {
    use crate::models::reference_links::{self, ReferenceLinkInput};
    let reference = Database::open_reference_in_memory().unwrap();
    recorded().persist(&reference).unwrap();
    let db = Database::open_in_memory().unwrap();
    db.with_connection(|c|c.execute("INSERT INTO entities(id,kind,canonical_name,in_portfolio) VALUES('private-child','company','Child',1),('private-parent','company','Parent',1)",[])).unwrap();
    for (public_id, entity_id) in [
        (format!("LEI:{LEI}"), "private-parent"),
        ("LEI:2549008YU9EOMHFUA249".into(), "private-child"),
    ] {
        reference_links::decide(
            &db,
            &reference,
            ReferenceLinkInput {
                public_id,
                entity_id: entity_id.into(),
                reason: "Synthetic reviewed identity".into(),
            },
            "analyst",
        )
        .unwrap();
    }
    let before = db.with_connection(|c| store::claims(c)).unwrap();
    let parent = before
        .iter()
        .find(|c| c.model_id == "entity.parent")
        .unwrap();
    assert_eq!(parent.value, "private-parent");
    let id = &parent.extra["collection_manifest_id"];
    let manifest: String = db
        .with_connection(|c| {
            c.query_row("SELECT value FROM app_metadata WHERE key=?1", [id], |r| {
                r.get(0)
            })
        })
        .unwrap();
    assert_eq!(
        format!(
            "gleif-collection:{}",
            hex::encode(Sha256::digest(manifest.as_bytes()))
        ),
        *id
    );
    assert_eq!(
        serde_json::from_str::<Value>(&manifest).unwrap()["pages"]
            .as_array()
            .unwrap()
            .len(),
        5
    );
    assert!(
        !reference
            .with_connection(|c| store::claims(c))
            .unwrap()
            .iter()
            .any(|c| c.entity_id.starts_with("private-") || c.value.starts_with("private-"))
    );
    reference
        .with_connection(|c| {
            c.execute(
                "UPDATE app_metadata SET value='altered manifest' WHERE key=?1",
                [id],
            )
        })
        .unwrap();
    assert!(
        reference_links::refresh(&db, &reference)
            .unwrap_err()
            .contains("manifest hash")
    );
    assert_eq!(db.with_connection(|c| store::claims(c)).unwrap(), before);
}

#[tokio::test]
async fn failed_refresh_and_storage_fault_keep_last_complete_collection_then_empty_retires_children()
 {
    let db = Arc::new(Database::open_reference_in_memory().unwrap());
    let collection = recorded();
    collection.persist(&db).unwrap();
    let before = db.with_connection(|c| store::claims(c)).unwrap();
    // A missing later cached page cannot commit any partial replacement.
    db.with_connection(|c| {
        c.execute(
            "DELETE FROM response_cache WHERE cache_key=?1",
            [&collection.pages[3].plan.cache_key],
        )
    })
    .unwrap();
    let http = HttpClient::new(db.clone()).unwrap();
    let failed = sync::run_source(&db, &http, "gleif", &query(true), &CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(failed.check.verdict, Verdict::NotChecked);
    assert_eq!(failed.claim_count, 0);
    assert_eq!(db.with_connection(|c| store::claims(c)).unwrap(), before);
    db.with_connection(|c|c.execute_batch("CREATE TRIGGER test_collection_fault BEFORE INSERT ON response_cache WHEN NEW.cache_key LIKE '%/direct-children' BEGIN SELECT RAISE(ABORT,'synthetic storage fault'); END;")).unwrap();
    let empty = empty();
    assert!(empty.persist(&db).is_err());
    assert_eq!(db.with_connection(|c| store::claims(c)).unwrap(), before);
    db.with_connection(|c| c.execute_batch("DROP TRIGGER test_collection_fault;"))
        .unwrap();
    empty.persist(&db).unwrap();
    let remaining = db.with_connection(|c| store::claims(c)).unwrap();
    assert_eq!(remaining.len(), 2);
    db.with_connection(|c| {
        assert_eq!(
            c.query_row("SELECT COUNT(*) FROM edges", [], |r| r.get::<_, u32>(0))?,
            0
        );
        assert!(
            c.query_row("SELECT COUNT(*) FROM fact_claim_versions", [], |r| r
                .get::<_, u32>(0))?
                >= before.len() as u32
        );
        let error: Option<String> =
            c.query_row("SELECT last_error FROM sources WHERE id='gleif'", [], |r| {
                r.get(0)
            })?;
        assert!(error.is_none());
        Ok(())
    })
    .unwrap();
    let replay = sync::run_source(&db, &http, "gleif", &query(true), &CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(replay.claim_count, 2);
    assert_eq!(replay.check.verdict, Verdict::NotChecked);
}
