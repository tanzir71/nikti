use super::*;
use crate::{
    checks::{
        snapshot,
        suite::{self, CheckSuite, OnUnmetRequirement, Scope, SuiteCheck},
    },
    contracts::{ComposedText, RunFingerprint, Severity},
    sources::connector,
};
use chrono::Duration;
use serde_json::json;

fn fixture() -> (Database, CheckSnapshot) {
    let db = Database::open_in_memory().unwrap();
    let scope = Scope {
        portfolio: "entity".into(),
        periods: 4,
    };
    let date = connector::date("2026-09-01").unwrap();
    let mut snapshot = snapshot::load(&db, &scope, date).unwrap();
    snapshot.entities.insert("entity".into());
    snapshot.all_entities = snapshot.entities.clone();
    let raw = connector::fixture(b"synthetic DIFF evidence", "https://example.test/diff");
    for (model, value) in [
        ("income_statement.revenue", "100.001"),
        ("income_statement.cost_of_revenue", "60.000"),
        ("income_statement.gross_profit", "40.003"),
        ("balance_sheet.total_assets", "300.004"),
        ("balance_sheet.total_liabilities", "200.000"),
        ("balance_sheet.total_equity", "100.000"),
    ] {
        snapshot.facts.push(
            store::resolve_group(vec![connector::claim(
                "local_pdf",
                "entity".into(),
                model,
                "2026Q2".into(),
                value.into(),
                "USD".into(),
                Some("USD".into()),
                model.into(),
                date,
                date,
                &raw,
                BTreeMap::new(),
            )])
            .unwrap(),
        );
    }
    snapshot.sources = vec![SourceSnapshot {
        id: "local_pdf".into(),
        as_of: Some(date),
        fetched_at: Some(date),
        error: None,
        max_age_days: Some(2),
    }];
    snapshot
        .adapters
        .insert("workbook_portfolio".into(), "ok".into());
    (db, snapshot)
}

fn checked(
    db: &Database,
    snapshot: &CheckSnapshot,
    checks: &[&str],
    owner: Option<Uuid>,
) -> CheckRun {
    let suite = suite::validate(CheckSuite {
        suite_version: 1,
        id: "diff_fixture".into(),
        title: "Synthetic run comparison".into(),
        scope: Scope {
            portfolio: "entity".into(),
            periods: 4,
        },
        checks: checks
            .iter()
            .map(|id| SuiteCheck {
                id: (*id).into(),
                params: BTreeMap::new(),
            })
            .collect(),
        on_unmet_requirement: OnUnmetRequirement::BlindSpot,
    })
    .unwrap();
    engine::execute_snapshot(db, &suite, snapshot, owner).unwrap()
}

fn replace(snapshot: &mut CheckSnapshot, model: &str, value: &str) {
    let fact = snapshot
        .facts
        .iter_mut()
        .find(|f| f.model_id == model)
        .unwrap();
    let mut claim = fact.claims[0].clone();
    claim.value = value.into();
    claim.citation.document_id = format!("revised-{}", claim.citation.document_id);
    *fact = store::resolve_group(vec![claim]).unwrap();
}

fn change<'a>(
    output: &'a TerminalOutput,
    kind: &str,
    reference: &str,
) -> &'a BTreeMap<String, String> {
    output
        .rows
        .iter()
        .find(|r| r["kind"] == kind && r["reference"].contains(reference))
        .unwrap()
}

#[test]
fn saved_check_diff_has_exact_deltas_source_ages_missing_checks_and_stable_findings() {
    let (db, a) = fixture();
    let first = checked(
        &db,
        &a,
        &["statement_footing", "cross_foot", "adapter_shape_stable"],
        None,
    );
    let mut b = a.clone();
    b.as_of += Duration::days(3);
    replace(&mut b, "income_statement.gross_profit", "40.005");
    let second = checked(
        &db,
        &b,
        &["statement_footing", "cross_foot", "unit_scale_coherence"],
        None,
    );
    let diff = query(&db, "entity", &first.id, &second.id).unwrap();
    assert_eq!(change(&diff, "fact", "gross_profit")["delta"], "0.002");
    assert_eq!(
        change(&diff, "source", "local_pdf")["change"],
        "newly_stale"
    );
    assert!(change(&diff, "source", "local_pdf")["detail"].contains("limit 2 days"));
    assert_eq!(
        change(&diff, "check", "adapter_shape_stable")["change"],
        "not_run_in_b"
    );
    assert_eq!(
        change(&diff, "check", "unit_scale_coherence")["change"],
        "not_run_in_a"
    );
    let findings: Vec<_> = diff
        .rows
        .iter()
        .filter(|r| r["kind"] == "finding")
        .collect();
    assert_eq!(findings.len(), 2);
    assert!(findings.iter().any(|r| r["change"] == "worsened"));
    assert!(findings.iter().any(|r| r["change"] == "unchanged"));
    for row in findings {
        assert_eq!(row["before_fingerprint"], row["after_fingerprint"]);
    }
    let index = diff.rows.iter().position(|r| r["kind"] == "fact").unwrap();
    assert_eq!(diff.row_citations[index].len(), 2);
    // Both later source edits and replay leave the historical answer intact.
    db.with_connection(|c| {
        c.execute(
            "UPDATE sources SET last_as_of=0,last_error='later failure'",
            [],
        )
    })
    .unwrap();
    let replay = engine::replay(&db, &first.id).unwrap();
    assert_eq!(first.outcome, replay.outcome);
    assert_eq!(
        serde_json::to_value(&diff).unwrap(),
        serde_json::to_value(query(&db, "entity", &first.id, &second.id).unwrap()).unwrap()
    );
}

#[test]
fn missing_check_or_failed_source_cannot_resolve_a_check_finding_and_legacy_ids_still_match() {
    let (db, a) = fixture();
    let mut first = checked(&db, &a, &["statement_footing", "cross_foot"], None);
    // Actual old persisted fingerprints hashed the complete CheckResult.
    for finding in &mut first.outcome.findings {
        let result = first
            .outcome
            .results
            .iter()
            .find(|c| engine::finding_key(c, &a) == finding.fingerprint)
            .unwrap();
        finding.fingerprint = hex::encode(Sha256::digest(serde_json::to_vec(result).unwrap()));
    }
    db.with_connection(|c| {
        c.execute(
            "UPDATE check_runs SET outcome=?2 WHERE id=?1",
            rusqlite::params![first.id, serde_json::to_string(&first).unwrap()],
        )
    })
    .unwrap();
    let mut b = a.clone();
    replace(&mut b, "income_statement.gross_profit", "40.001");
    let second = checked(&db, &b, &["statement_footing", "cross_foot"], None);
    let output = query(&db, "entity", &first.id, &second.id).unwrap();
    assert_eq!(
        output
            .rows
            .iter()
            .filter(|r| r["kind"] == "finding" && r["change"] == "resolved")
            .count(),
        1
    );
    assert_eq!(
        output
            .rows
            .iter()
            .filter(|r| r["kind"] == "finding" && r["change"] == "unchanged")
            .count(),
        1
    );
    let missing = checked(&db, &b, &[], None);
    let output = query(&db, "entity", &first.id, &missing.id).unwrap();
    assert!(
        output
            .rows
            .iter()
            .filter(|r| r["kind"] == "finding")
            .all(|r| r["change"] == "not_checked" && r["detail"].contains("was not run"))
    );
    b.sources[0].error = Some("source drift".into());
    let failed = checked(&db, &b, &["statement_footing", "cross_foot"], None);
    let output = query(&db, "entity", &first.id, &failed.id).unwrap();
    assert!(
        output
            .rows
            .iter()
            .filter(|r| r["kind"] == "finding")
            .all(|r| r["change"] == "not_checked" && r["detail"].contains("source drift"))
    );
}

#[test]
fn changed_units_and_unresolved_values_never_produce_a_numeric_delta() {
    let (db, a) = fixture();
    let first = checked(&db, &a, &[], None);
    let mut b = a.clone();
    b.facts[0].scale = Some(6);
    b.facts[1].value = None;
    b.facts[1].method = crate::contracts::ResolutionMethod::Unresolved;
    let second = checked(&db, &b, &[], None);
    let output = query(&db, "entity", &first.id, &second.id).unwrap();
    assert!(change(&output, "fact", "revenue /")["delta"].is_empty());
    assert!(change(&output, "fact", "cost_of_revenue")["delta"].is_empty());
    assert!(change(&output, "fact", "cost_of_revenue")["detail"].contains("unresolved"));
}

fn detector_finding(db: &Database, snapshot: &CheckSnapshot, identity: &str) -> Finding {
    let mut finding = checked(db, snapshot, &["statement_footing", "cross_foot"], None)
        .outcome
        .findings
        .remove(0);
    finding.detector = "synthetic_detector".into();
    finding.fingerprint = identity.into();
    finding.id = Uuid::new_v4();
    finding
}

// Build complete synthetic persisted workflows through the real run DAG. The
// comparison must read these saved outputs, never the mutable findings table.
fn workflow(
    db: &Database,
    snapshot: &CheckSnapshot,
    detection: serde_json::Value,
    sync: serde_json::Value,
    review: bool,
) -> (Uuid, String) {
    let fingerprint = RunFingerprint {
        index_snapshot: "synthetic DIFF workflow".into(),
        model: None,
        served_provider: None,
        provider_tier: None,
        prompts_version: 1,
        adapters: BTreeMap::new(),
        backend_as_of: snapshot.as_of,
    };
    let run = run::create(
        db,
        None,
        "entity",
        &fingerprint,
        run::surveillance_definition("entity"),
    )
    .unwrap();
    let mut check_id = String::new();
    while let Some(step) = run::next_runnable(db, run.id).unwrap() {
        if step.kind == run::RunStepKind::Export
            || (!review && step.kind == run::RunStepKind::Review)
        {
            break;
        }
        let value = match step.kind {
            run::RunStepKind::Detect => detection.clone(),
            run::RunStepKind::Sync => sync.clone(),
            run::RunStepKind::Check => {
                let checked = checked(db, snapshot, &[], Some(run.id));
                check_id = checked.id.clone();
                serde_json::to_value(checked).unwrap()
            }
            _ => json!({"syntheticFixture":true}),
        };
        run::start_step(db, step.id).unwrap();
        run::complete_step(db, step.id, &value).unwrap();
    }
    (run.id, check_id)
}

fn detector_output(
    findings: Vec<Finding>,
    checked: bool,
    gaps: Vec<BlindSpot>,
) -> serde_json::Value {
    let mut value = json!({"findings":findings,"blindSpots":gaps});
    if checked {
        value["detectorsChecked"] = json!(["synthetic_detector"]);
    }
    value
}

#[test]
fn full_workflow_diff_uses_saved_detector_evidence_including_all_lifecycles() {
    let (db, a) = fixture();
    let original = detector_finding(&db, &a, "unchanged");
    let mut changed = original.clone();
    changed.fingerprint = "changed".into();
    let mut escalated = original.clone();
    escalated.fingerprint = "escalated".into();
    let mut removed = original.clone();
    removed.fingerprint = "removed".into();
    let first = workflow(
        &db,
        &a,
        detector_output(
            vec![
                original.clone(),
                changed.clone(),
                escalated.clone(),
                removed,
            ],
            true,
            vec![],
        ),
        json!({"sources":[],"blindSpots":[]}),
        true,
    );
    let mut b = a.clone();
    b.as_of += Duration::days(1);
    let mut unchanged = original.clone();
    unchanged.id = Uuid::new_v4();
    unchanged.evidence.as_of = b.as_of;
    unchanged.lifecycle = FindingLifecycle::Dismissed;
    unchanged.interpretation = Some(ComposedText::new("An optional interpretation").unwrap());
    changed.metrics.insert("amount".into(), "0.002".into());
    escalated.severity = Severity::High;
    let mut added = original;
    added.fingerprint = "added".into();
    let second = workflow(
        &db,
        &b,
        detector_output(vec![unchanged, changed, escalated, added], true, vec![]),
        json!({"sources":[],"blindSpots":[]}),
        true,
    );
    let output = query(&db, "entity", &first.0.to_string(), &second.0.to_string()).unwrap();
    for (id, expected) in [
        ("unchanged", "unchanged"),
        ("changed", "worsened"),
        ("escalated", "escalated"),
        ("removed", "resolved"),
        ("added", "new"),
    ] {
        assert_eq!(
            output
                .rows
                .iter()
                .find(|r| r["reference"] == format!("detector:{id}"))
                .unwrap()["change"],
            expected
        );
    }
    assert_eq!(
        serde_json::to_value(&output).unwrap(),
        serde_json::to_value(query(&db, "entity", &first.1, &second.1).unwrap()).unwrap()
    );
    // A mutable Rank/dismissal record cannot affect a historical DIFF.
    crate::runtime::findings::persist_for_run(&db, second.0, vec![]).unwrap();
    assert_eq!(
        serde_json::to_value(&output).unwrap(),
        serde_json::to_value(query(&db, "entity", &first.1, &second.1).unwrap()).unwrap()
    );
    assert!(
        query(&db, "denied", &first.1, &second.1)
            .unwrap_err()
            .contains("scope")
    );
    let incomplete = workflow(
        &db,
        &b,
        detector_output(vec![], true, vec![]),
        json!({"sources":[],"blindSpots":[]}),
        false,
    );
    assert!(
        query(&db, "entity", &first.1, &incomplete.1)
            .unwrap_err()
            .contains("Review")
    );
}

#[test]
fn missing_detector_manifest_blind_spots_source_errors_and_scope_loss_prevent_false_resolution() {
    let (db, a) = fixture();
    let finding = detector_finding(&db, &a, "former");
    let first = workflow(
        &db,
        &a,
        detector_output(vec![finding], true, vec![]),
        json!({"sources":[],"blindSpots":[]}),
        true,
    );
    for case in [
        "legacy manifest",
        "detector gap",
        "sync gap",
        "source error",
        "entity missing",
        "input missing",
        "period changed",
    ] {
        let mut b = a.clone();
        let gaps = if case == "detector gap" {
            vec![BlindSpot {
                detector: "synthetic_detector".into(),
                reason: "paired periods missing".into(),
                affected_entities: vec!["entity".into()],
            }]
        } else {
            vec![]
        };
        let sync = if case == "sync gap" {
            json!({"sources":[],"blindSpots":[{"detector":"sync/local_pdf","reason":"network unavailable","affected_entities":[]}]})
        } else {
            json!({"sources":[],"blindSpots":[]})
        };
        if case == "source error" {
            b.sources[0].error = Some("corrupt response".into());
        }
        if case == "entity missing" {
            b.entities.clear();
        }
        if case == "input missing" {
            b.facts.clear();
        }
        let mut detection = detector_output(vec![], case != "legacy manifest", gaps);
        if case == "period changed" {
            detection["period"] = json!("2026Q3");
        }
        let second = workflow(&db, &b, detection, sync, true);
        let output = query(&db, "entity", &first.1, &second.1).unwrap();
        assert_eq!(
            change(&output, "finding", "former")["change"],
            "not_checked",
            "{case}"
        );
        assert!(!change(&output, "finding", "former")["detail"].is_empty());
    }
}

#[test]
fn old_snapshots_without_saved_threshold_never_assume_todays_registry_value() {
    let (db, mut a) = fixture();
    a.sources[0].max_age_days = None;
    let first = checked(&db, &a, &[], None);
    let mut b = a.clone();
    b.sources[0].max_age_days = Some(2);
    b.as_of += Duration::days(3);
    let second = checked(&db, &b, &[], None);
    let output = query(&db, "entity", &first.id, &second.id).unwrap();
    assert_eq!(
        change(&output, "source", "local_pdf")["before"],
        "not_checked"
    );
    assert!(change(&output, "source", "local_pdf")["detail"].contains("did not preserve"));
    let encoded = serde_json::to_value(&a).unwrap();
    assert!(encoded["sources"][0].get("max_age_days").is_none());
    assert_eq!(a, serde_json::from_value(encoded).unwrap());
}

#[test]
fn financial_currencies_and_bases_keep_distinct_finding_identities() {
    let (db, mut a) = fixture();
    let original = a.facts.clone();
    for (currency, basis) in [
        ("EUR", crate::contracts::Basis::Consolidated),
        ("USD", crate::contracts::Basis::Standalone),
    ] {
        for fact in &original {
            let mut claim = fact.claims[0].clone();
            claim.currency = currency.into();
            claim.unit = Some(currency.into());
            claim.basis = basis;
            let dimension = format!("{currency}-{}", tag(&basis));
            claim.id.push_str(&dimension);
            claim.citation.document_id.push_str(&dimension);
            a.facts.push(store::resolve_group(vec![claim]).unwrap());
        }
    }
    let first = checked(&db, &a, &["cross_foot"], None);
    assert_eq!(first.outcome.findings.len(), 3);
    assert_eq!(
        first
            .outcome
            .findings
            .iter()
            .map(|f| &f.fingerprint)
            .collect::<BTreeSet<_>>()
            .len(),
        3
    );
    let mut b = a.clone();
    let euro = b
        .facts
        .iter_mut()
        .find(|f| f.model_id == "balance_sheet.total_assets" && f.currency == "EUR")
        .unwrap();
    let mut claim = euro.claims[0].clone();
    claim.value = "300.006".into();
    *euro = store::resolve_group(vec![claim]).unwrap();
    let second = checked(&db, &b, &["cross_foot"], None);
    let output = query(&db, "entity", &first.id, &second.id).unwrap();
    assert_eq!(
        output
            .rows
            .iter()
            .filter(|r| r["kind"] == "finding" && r["change"] == "worsened")
            .count(),
        1
    );
    assert_eq!(
        output
            .rows
            .iter()
            .filter(|r| r["kind"] == "finding" && r["change"] == "unchanged")
            .count(),
        2
    );
}

#[test]
fn freshness_replay_uses_frozen_threshold_and_rejects_subday_future_dates() {
    let (db, mut a) = fixture();
    a.as_of += Duration::days(3);
    let first = checked(&db, &a, &["source_staleness"], None);
    assert_eq!(first.outcome.results[0].expected.as_deref(), Some("2"));
    assert_eq!(first.outcome.results[0].verdict, Verdict::Contradicted);
    assert_eq!(
        first.outcome,
        engine::replay(&db, &first.id).unwrap().outcome
    );
    let mut b = a.clone();
    b.sources[0].as_of = Some(b.as_of + Duration::hours(1));
    let second = checked(&db, &b, &["source_staleness"], None);
    assert_eq!(second.outcome.results[0].verdict, Verdict::NotChecked);
    let output = query(&db, "entity", &first.id, &second.id).unwrap();
    assert_eq!(
        change(&output, "source", "local_pdf")["after"],
        "not_checked"
    );
    assert!(change(&output, "source", "local_pdf")["detail"].contains("later than"));
}

#[test]
fn ranked_findings_remain_not_checked_through_gaps_and_resolve_only_after_complete_recheck() {
    use crate::runtime::findings;
    let (db, snapshot) = fixture();
    let original = detector_finding(&db, &snapshot, "persistent-warning");
    let thread = Uuid::new_v4();
    let persist = |output: serde_json::Value| {
        let input: Vec<Finding> = serde_json::from_value(output["findings"].clone()).unwrap();
        let (id, _) = workflow(
            &db,
            &snapshot,
            output,
            json!({"sources":[],"blindSpots":[]}),
            true,
        );
        db.with_connection(|c| {
            c.execute(
                "UPDATE runs SET thread_id=?2 WHERE id=?1",
                rusqlite::params![id.to_string(), thread.to_string()],
            )
        })
        .unwrap();
        (id, findings::persist_for_run(&db, id, input).unwrap())
    };
    let (_, first) = persist(detector_output(vec![original.clone()], true, vec![]));
    assert_eq!(first[0].lifecycle, FindingLifecycle::New);
    findings::add_note(
        &db,
        &original.fingerprint,
        None,
        "Review source coverage before resolving",
        "analyst",
    )
    .unwrap();
    let (_, gap) = persist(detector_output(
        vec![],
        true,
        vec![BlindSpot {
            detector: "synthetic_detector".into(),
            reason: "Financial units are incompatible".into(),
            affected_entities: vec!["entity".into()],
        }],
    ));
    assert_eq!(gap[0].verdict, Verdict::NotChecked);
    assert_eq!(gap[0].lifecycle, FindingLifecycle::Unchanged);
    assert!(gap[0].rule.contains("Financial units"));
    assert_eq!(gap[0].evidence, original.evidence);
    let (_, unknown) = persist(detector_output(vec![], false, vec![]));
    assert_eq!(unknown[0].verdict, Verdict::NotChecked);
    assert_eq!(unknown[0].headline.matches("Not checked:").count(), 1);
    let (_, complete) = persist(detector_output(vec![], true, vec![]));
    assert_eq!(complete[0].lifecycle, FindingLifecycle::Resolved);
    assert_eq!(complete[0].headline, original.headline);
    assert_eq!(
        findings::notes(&db, &original.fingerprint).unwrap().len(),
        1
    );
}

#[test]
fn changed_detector_versions_do_not_establish_resolution_in_diff_or_rank() {
    use crate::runtime::findings;
    let (db, snapshot) = fixture();
    let original = detector_finding(&db, &snapshot, "method-warning");
    let thread = Uuid::new_v4();
    let persist = |mut output: serde_json::Value, version: u32| {
        output["detectorVersions"] = json!({"synthetic_detector":version});
        let input: Vec<Finding> = serde_json::from_value(output["findings"].clone()).unwrap();
        let (id, check) = workflow(
            &db,
            &snapshot,
            output,
            json!({"sources":[],"blindSpots":[]}),
            true,
        );
        db.with_connection(|c| {
            c.execute(
                "UPDATE runs SET thread_id=?2 WHERE id=?1",
                rusqlite::params![id.to_string(), thread.to_string()],
            )
        })
        .unwrap();
        (
            id,
            check,
            findings::persist_for_run(&db, id, input).unwrap(),
        )
    };
    let first = persist(detector_output(vec![original], true, vec![]), 1);
    let second = persist(detector_output(vec![], true, vec![]), 2);
    assert_eq!(second.2[0].verdict, Verdict::NotChecked);
    assert!(second.2[0].rule.contains("methodology changed"));
    let comparison = query(&db, "entity", &first.1, &second.1).unwrap();
    let row = comparison
        .rows
        .iter()
        .find(|r| r["reference"] == "detector:method-warning")
        .unwrap();
    assert_eq!(row["change"], "not_checked");
}

#[test]
fn missing_graph_contributions_do_not_resolve_saved_findings() {
    use crate::{
        graph::{
            Entity, EntityKind, ExtractionMethod, PortfolioGraph, RelationshipEdge,
            RelationshipKind,
        },
        runtime::detectors::{CircularRevenueDetector, CircularRevenueParams, Detector},
    };
    let (db, mut snapshot) = fixture();
    let mut graph = PortfolioGraph::default();
    for id in ["entity", "beta", "gamma"] {
        snapshot.all_entities.insert(id.into());
        graph.add_entity(Entity {
            id: id.into(),
            kind: EntityKind::Company,
            canonical_name: id.into(),
            aliases: vec![],
            external_ids: BTreeMap::new(),
            in_portfolio: true,
        });
    }
    for (index, (src, dst)) in [("entity", "beta"), ("beta", "gamma"), ("gamma", "entity")]
        .into_iter()
        .enumerate()
    {
        let mut citation = snapshot.facts[0].claims[0].citation.clone();
        citation.document_id = format!("graph-doc-{index}");
        citation.backend_record_id = format!("graph-record-{index}");
        graph
            .add_edge(RelationshipEdge {
                id: format!("edge-{index}"),
                src: src.into(),
                dst: dst.into(),
                kind: RelationshipKind::RevenueFrom,
                period: Some("FY2025".into()),
                value: Some("10".into()),
                unit: Some("SAR".into()),
                scale: Some(0),
                confidence: 1.0,
                extraction_method: ExtractionMethod::Deterministic,
                verbatim: None,
                citation,
                unavailable_reason: None,
            })
            .unwrap();
    }
    let finding = CircularRevenueDetector
        .run(
            &graph,
            &CircularRevenueParams {
                period: Some("FY2025".into()),
                minimum_total: Decimal::ONE,
                maximum_entities: 8,
                corroborated_fingerprints: BTreeSet::new(),
            },
        )
        .findings
        .remove(0);
    let persist = |findings: Vec<Finding>, graph: Option<&PortfolioGraph>| {
        let output = json!({"findings":findings,"blindSpots":[],"detectorsChecked":["circular_revenue"],"detectorVersions":{"circular_revenue":2},"period":"FY2025"});
        let (id, check) = workflow(
            &db,
            &snapshot,
            output,
            json!({"sources":[],"blindSpots":[]}),
            true,
        );
        if let Some(graph) = graph {
            let step = run::get(&db, id)
                .unwrap()
                .unwrap()
                .steps
                .into_iter()
                .find(|s| s.kind == run::RunStepKind::Reconcile)
                .unwrap();
            db.with_connection(|c| {
                c.execute(
                    "UPDATE run_steps SET output=?2 WHERE id=?1",
                    rusqlite::params![step.id.to_string(), json!({"graph":graph}).to_string()],
                )
            })
            .unwrap();
        }
        (id, check)
    };
    let first = persist(vec![finding.clone()], Some(&graph));
    for scenario in 0..8 {
        let mut changed = graph.clone();
        for edge in &mut changed.edges {
            edge.value = Some("0".into());
        }
        match scenario {
            0 => {
                changed.edges.pop();
            }
            1 => changed.edges[0].scale = Some(6),
            2 => changed.edges[0].period = Some("FY2026".into()),
            3 => changed.edges[0].unavailable_reason = Some("paused source".into()),
            4 => changed.edges[0].value = None,
            5 => changed.edges.push(changed.edges[0].clone()),
            _ => (),
        }
        let current = persist(vec![], (scenario != 6).then_some(&changed));
        let reason = resolution_reason(&db, first.0, current.0, &finding);
        assert_eq!(
            reason.is_none(),
            scenario == 7,
            "scenario {scenario}: {reason:?}"
        );
        let output = query(&db, "entity", &first.1, &current.1).unwrap();
        let row = output.rows.iter().find(|r| r["kind"] == "finding").unwrap();
        assert_eq!(
            row["change"],
            if scenario == 7 {
                "resolved"
            } else {
                "not_checked"
            }
        );
    }
}
