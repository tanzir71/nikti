use crate::{
    checks::{
        engine,
        suite::{self, CheckSuite, OnUnmetRequirement, Scope, SuiteCheck},
    },
    contracts::{FactClaim, NewThreadInput, ResolutionMethod, ThreadKind, Verdict},
    graph::RelationshipKind,
    index::database::Database,
    models::{
        decisions,
        reference_links::{self, ReferenceLinkInput},
        store,
    },
    runtime::{run, run_integrity, terminal, threads},
    sources::{
        connector::{self, Connector, SourceQuery},
        connectors::gleif::Gleif,
        sync,
    },
};
use std::collections::BTreeMap;
const PARENT: &str = "LEI:HWUPKR0MPOU8FGXBT394";
const CHILD: &str = "LEI:2549008YU9EOMHFUA249";

fn link(
    db: &Database,
    reference: &Database,
    public_id: &str,
    entity_id: &str,
) -> reference_links::ReferenceLink {
    reference_links::decide(
        db,
        reference,
        ReferenceLinkInput {
            public_id: public_id.into(),
            entity_id: entity_id.into(),
            reason: "Reviewed the public identifier against company records".into(),
        },
        "analyst",
    )
    .unwrap()
}
fn claims(db: &Database) -> Vec<FactClaim> {
    db.with_connection(|c| store::claims(c)).unwrap()
}
fn edge(db: &Database) -> Option<(i64, String, String, String)> {
    use rusqlite::OptionalExtension;
    db.with_connection(|c| c.query_row("SELECT id,src,dst,kind FROM edges WHERE backend_record_id LIKE 'reference-hierarchy:%'", [], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).optional()).unwrap()
}
fn suite() -> suite::ValidatedSuite {
    suite::validate(CheckSuite {
        suite_version: 1,
        id: "parent_review".into(),
        title: "Parent review".into(),
        scope: Scope {
            portfolio: "Child".into(),
            periods: 1,
        },
        checks: vec![SuiteCheck {
            id: "model_cross_source".into(),
            params: BTreeMap::from([("model_id".into(), "entity.parent".into())]),
        }],
        on_unmet_requirement: OnUnmetRequirement::BlindSpot,
    })
    .unwrap()
}

#[test]
fn accounting_hierarchy_requires_both_identities_and_survives_dag_replay() {
    let db = Database::open_in_memory().unwrap();
    let reference = Database::open_reference_in_memory().unwrap();
    db.with_connection(|c| c.execute("INSERT INTO entities(id,kind,canonical_name,in_portfolio) VALUES('child','company','Child',1),('parent','company','Parent',1),('third','company','Third',1)",[])).unwrap();
    let query = SourceQuery {
        start_date: None,
        end_date: None,
        entity: Some(PARENT.into()),
        force_refresh: false,
        offline: true,
    };
    let plan = Gleif.plan(&query).unwrap();
    let mut raw = connector::fixture(
        include_bytes!("../../fixtures/public/gleif-lei.json"),
        plan.url.as_str(),
    );
    raw.fetched_at += chrono::Duration::hours(6);
    let original = Gleif.normalise(&raw, raw.fetched_at).unwrap();
    sync::persist(&reference, &Gleif, &plan, &raw, &original).unwrap();
    let public_before = claims(&reference);
    // Independent accounting evidence uses a confirmed private company identity.
    let mut internal = original
        .iter()
        .find(|c| c.entity_id == CHILD)
        .unwrap()
        .clone();
    internal.id = "internal-parent".into();
    internal.entity_id = "child".into();
    internal.source_id = "local_pdf".into();
    internal.adapter_id = "workbook_portfolio".into();
    internal.value = "parent".into();
    internal.extra.clear();
    internal.citation.document_id = "board".into();
    db.with_connection(|c| {
        c.execute("INSERT INTO documents(id,source,company_id,content_hash) VALUES('board','local','child','board-hash')",[])?;
        store::persist_claim(c,&internal)
    }).unwrap();
    let child_decision = link(&db, &reference, CHILD, "child");
    let imported = claims(&db)
        .into_iter()
        .find(|c| c.source_id == "gleif")
        .unwrap();
    assert_eq!(imported.value, PARENT);
    assert!(imported.extra["unmet_identity_link"].contains("no confirmed"));
    assert!(edge(&db).is_none());
    let unresolved = store::resolve_group(claims(&db)).unwrap();
    assert_eq!(unresolved.method, ResolutionMethod::Unresolved);
    assert_eq!(
        unresolved.disagreement.as_ref().unwrap().reason,
        "identity_link"
    );
    assert!(
        decisions::decide(
            &db,
            &decisions::ResolutionDecision {
                disagreement_id: unresolved.disagreement.unwrap().id,
                selected_claim_id: Some(imported.id.clone()),
                reason: "Try selecting unmapped evidence".into(),
            },
            "analyst"
        )
        .unwrap_err()
        .contains("no confirmed")
    );
    let unchecked = engine::execute(&db, &suite(), raw.fetched_at, None).unwrap();
    assert_eq!(unchecked.outcome.results[0].verdict, Verdict::NotChecked);
    assert!(
        unchecked.outcome.results[0]
            .not_checked_reason
            .as_deref()
            .unwrap()
            .contains("identity link")
    );

    let parent_decision = link(&db, &reference, PARENT, "parent");
    let imported = claims(&db)
        .into_iter()
        .find(|c| c.entity_id == "child" && c.source_id == "gleif")
        .unwrap();
    assert_eq!(imported.value, "parent");
    assert_eq!(imported.extra["reference_original_value"], PARENT);
    assert_eq!(imported.extra["identity_decision"], child_decision.id);
    assert_eq!(
        imported.extra["reference_parent_identity_decision"],
        parent_decision.id
    );
    let first_edge = edge(&db).unwrap();
    assert_eq!(
        (&first_edge.1, &first_edge.2, &first_edge.3),
        (
            &"child".to_string(),
            &"parent".to_string(),
            &"entity.parent".to_string()
        )
    );
    reference_links::refresh(&db, &reference).unwrap();
    assert_eq!(edge(&db).unwrap(), first_edge);
    assert_eq!(reference_links::list(&db).unwrap().len(), 2);
    let checked = engine::execute(&db, &suite(), raw.fetched_at, None).unwrap();
    assert_eq!(checked.outcome.results[0].verdict, Verdict::Confirmed);
    assert_eq!(checked.outcome.results[0].citations.len(), 2);
    // An unrelated ownership observation is retained and remains a different kind.
    db.with_connection(|c| {
        c.execute("INSERT INTO edges(src,dst,kind,period,confidence,extraction_method,backend_record_id,source_document_id,source_page,source_bbox,fetched_at) SELECT src,dst,'owns',period,confidence,extraction_method,'internal-ownership',source_document_id,source_page,source_bbox,fetched_at FROM edges",[])?;
        c.execute("INSERT INTO check_suites(id,version,payload,created_at,updated_at) VALUES('parent_review',1,?1,0,0)",[serde_json::to_string(suite().manifest()).unwrap()])
    }).unwrap();
    let thread = threads::create(
        &db,
        NewThreadInput {
            title: "Hierarchy review".into(),
            kind: ThreadKind::Terminal,
            scope: "Child".into(),
            period: None,
        },
    )
    .unwrap();
    let command = "Child CHECK parent_review";
    let prepared = terminal::prepare_check_run(&db, thread.id, command).unwrap();
    terminal::execute_prepared_check(&db, thread.id, command, command, prepared.id).unwrap();
    let workflow = run::get(&db, prepared.id).unwrap().unwrap();
    let frozen: run_integrity::ReconcileOutput = serde_json::from_value(
        run_integrity::completed(&workflow, run::RunStepKind::Reconcile)
            .unwrap()
            .clone(),
    )
    .unwrap();
    let graph_citation = &frozen
        .graph
        .edges
        .iter()
        .find(|e| e.kind == RelationshipKind::DirectAccountingParent)
        .unwrap()
        .citation;
    assert_eq!(graph_citation, &imported.citation);
    let snapshot_citation = &frozen
        .checks
        .edges
        .iter()
        .find(|e| e.kind == "entity.parent")
        .unwrap()
        .citation;
    assert_eq!(snapshot_citation, &imported.citation);
    let details = crate::commands::inspect_citation(&db, graph_citation, false).unwrap();
    assert_eq!(details.source_id.as_deref(), Some("gleif"));
    assert_eq!(details.source_url.as_deref(), Some(plan.url.as_str()));
    let counterparties =
        terminal::execute_and_persist(&db, thread.id, "Child CP", "Child CP").unwrap();
    let index = counterparties
        .output
        .rows
        .iter()
        .position(|r| r["relationship"] == "entity.parent")
        .unwrap();
    assert_eq!(
        counterparties.output.row_citations[index],
        vec![imported.citation.clone()]
    );
    assert!(
        frozen
            .graph
            .edges
            .iter()
            .any(|e| e.kind == RelationshipKind::DirectAccountingParent
                && e.src == "child"
                && e.dst == "parent")
    );
    assert!(
        frozen
            .graph
            .edges
            .iter()
            .any(|e| e.kind == RelationshipKind::Owns)
    );

    link(&db, &reference, PARENT, "third");
    let relinked = edge(&db).unwrap();
    assert_eq!(relinked.0, first_edge.0);
    assert_eq!(relinked.2, "third");
    let conflict = engine::execute(&db, &suite(), raw.fetched_at, None).unwrap();
    assert_eq!(conflict.outcome.results[0].verdict, Verdict::Contradicted);
    assert!(
        frozen
            .graph
            .edges
            .iter()
            .any(|e| e.kind == RelationshipKind::DirectAccountingParent && e.dst == "parent")
    );
    // Self-parent mapping is not a valid graph relationship or a comparable claim.
    link(&db, &reference, PARENT, "child");
    assert!(edge(&db).is_none());
    assert!(claims(&db).iter().any(|c| {
        c.extra
            .get("unmet_identity_link")
            .is_some_and(|s| s.contains("same portfolio identity"))
    }));
    db.with_connection(|c| {
        assert_eq!(
            c.query_row("SELECT COUNT(*) FROM edges WHERE kind='owns'", [], |r| r
                .get::<_, u32>(0))?,
            1
        );
        Ok(())
    })
    .unwrap();
    assert_eq!(claims(&reference), public_before);
    // Refresh removes retired relationships but preserves version history and runs.
    reference
        .with_connection(|c| {
            c.execute(
                "UPDATE fact_claims SET active=0 WHERE model_id='entity.parent'",
                [],
            )
        })
        .unwrap();
    reference_links::refresh(&db, &reference).unwrap();
    assert!(
        !claims(&db)
            .iter()
            .any(|c| c.source_id == "gleif" && c.model_id == "entity.parent")
    );
    assert!(run::get(&db, prepared.id).unwrap().is_some());
}
