use super::{
    claim::ClaimAssertion,
    snapshot::{CheckSnapshot, EdgeSnapshot, SourceSnapshot, TextSnapshot},
    suite::{CheckSuite, OnUnmetRequirement, Scope, SuiteCheck},
};
use crate::{
    contracts::{FactClaim, Verdict},
    index::database::Database,
    models::store,
    sources::connector,
};
use std::collections::{BTreeMap, BTreeSet};

fn fact(model: &str, value: &str, period: &str, source: &str) -> FactClaim {
    let raw = connector::fixture(b"synthetic check source", "https://example.test/fixture");
    connector::claim(
        source,
        "entity".into(),
        model,
        period.into(),
        value.into(),
        "SAR".into(),
        Some("SAR".into()),
        format!("{source}:{model}:{period}"),
        connector::date("2026-09-30").unwrap(),
        connector::date("2026-10-01").unwrap(),
        &raw,
        BTreeMap::new(),
    )
}
fn fixture() -> (Database, CheckSnapshot) {
    let database = Database::open_in_memory().unwrap();
    let as_of = connector::date("2026-10-01").unwrap();
    let records = [
        ("income_statement.revenue", "100"),
        ("income_statement.cost_of_revenue", "60"),
        ("income_statement.gross_profit", "40"),
        ("balance_sheet.total_assets", "300"),
        ("balance_sheet.total_liabilities", "200"),
        ("balance_sheet.total_equity", "100"),
    ];
    let mut facts: Vec<_> = records
        .iter()
        .map(|(model, value)| {
            store::resolve_group(vec![fact(model, value, "2026Q3", "local_pdf")]).unwrap()
        })
        .collect();
    facts.push(
        store::resolve_group(vec![fact(
            "income_statement.revenue",
            "90",
            "2026Q2",
            "local_pdf",
        )])
        .unwrap(),
    );
    let mut citation = facts[0].claims[0].citation.clone();
    citation.document_id = "memo".into();
    citation.backend_record_id = "memo-record".into();
    let documents = BTreeSet::from([citation.document_id.clone()]);
    let texts = vec![TextSnapshot {
        document_id: citation.document_id.clone(),
        page: 0,
        text: "Revenue was 100.".into(),
    }];
    let assertions = vec![ClaimAssertion {
        entity_id: "entity".into(),
        model_id: "income_statement.revenue".into(),
        period: "2026Q3".into(),
        value: "100".into(),
        unit: Some("SAR".into()),
        scale: Some(0),
        source_span: "Revenue was 100.".into(),
        citation: citation.clone(),
    }];
    let snapshot = CheckSnapshot {
        currency_reviews: vec![],
        fx_rates: vec![],
        entities: BTreeSet::from(["entity".into()]),
        all_entities: BTreeSet::from(["entity".into(), "counterparty".into()]),
        facts,
        edges: vec![EdgeSnapshot {
            id: "edge".into(),
            src: "entity".into(),
            dst: "counterparty".into(),
            kind: "owns".into(),
            citation,
        }],
        sources: vec![SourceSnapshot {
            max_age_days: Some(95),
            id: "local_pdf".into(),
            as_of: Some(as_of),
            fetched_at: Some(as_of),
            error: None,
        }],
        adapters: BTreeMap::from([("workbook_portfolio".into(), "ok".into())]),
        documents,
        texts,
        assertions,
        as_of,
    };
    (database, snapshot)
}
fn run(
    database: &Database,
    snapshot: &CheckSnapshot,
    id: &str,
    params: &[(&str, &str)],
) -> super::engine::CheckRun {
    let suite = super::suite::validate(CheckSuite {
        suite_version: 1,
        id: "golden".into(),
        title: "Golden check fixture".into(),
        scope: Scope {
            portfolio: "entity".into(),
            periods: 4,
        },
        checks: vec![SuiteCheck {
            id: id.into(),
            params: params
                .iter()
                .map(|(k, v)| ((*k).into(), (*v).into()))
                .collect(),
        }],
        on_unmet_requirement: OnUnmetRequirement::BlindSpot,
    })
    .unwrap();
    super::engine::execute_snapshot(database, &suite, snapshot, None).unwrap()
}

#[test]
fn declared_requirements_are_enforced_without_assuming_income_statement_data() {
    use super::Check;
    let (db, mut snapshot) = fixture();
    snapshot.facts = [
        ("cash_flow.beginning_cash", "90"),
        ("cash_flow.net_change_in_cash", "10"),
        ("cash_flow.ending_cash", "100"),
    ]
    .into_iter()
    .map(|(model, value)| {
        store::resolve_group(vec![fact(model, value, "2026Q3", "local_pdf")]).unwrap()
    })
    .collect();
    let checked = run(&db, &snapshot, "statement_footing", &[]);
    assert!(
        checked
            .outcome
            .results
            .iter()
            .any(
                |r| r.subject.model_id.as_deref() == Some("cash_flow.ending_cash")
                    && r.verdict == Verdict::Confirmed
            )
    );
    snapshot.facts.clear();
    let missing = run(&db, &snapshot, "statement_footing", &[]);
    assert_eq!(missing.outcome.results[0].verdict, Verdict::NotChecked);
    assert!(
        missing.outcome.results[0]
            .not_checked_reason
            .as_ref()
            .unwrap()
            .contains("subtotal")
    );
    assert!(!missing.outcome.blind_spots.is_empty());
    assert!(
        super::registry::CHECKS
            .iter()
            .all(|check| !check.requires().is_empty())
    );
}
#[test]
fn footing_and_crossfoot_report_exact_one_unit_delta() {
    for (id, model) in [
        ("statement_footing", "income_statement.gross_profit"),
        ("cross_foot", "balance_sheet.total_assets"),
    ] {
        let (database, mut snapshot) = fixture();
        let good = run(&database, &snapshot, id, &[("tolerance", "0")]);
        assert!(
            good.outcome
                .results
                .iter()
                .any(|r| r.verdict == Verdict::Confirmed)
        );
        let total = snapshot
            .facts
            .iter_mut()
            .find(|f| f.model_id == model)
            .unwrap();
        let value = (total
            .value
            .as_ref()
            .unwrap()
            .parse::<rust_decimal::Decimal>()
            .unwrap()
            + rust_decimal::Decimal::ONE)
            .to_string();
        total.value = Some(value.clone());
        total.claims[0].value = value;
        let bad = run(&database, &snapshot, id, &[("tolerance", "0")]);
        assert!(
            bad.outcome
                .results
                .iter()
                .any(|r| r.verdict == Verdict::Contradicted && r.delta.as_deref() == Some("1"))
        );
        assert!(!bad.outcome.findings.is_empty());
    }
}
#[test]
fn missing_footing_component_is_never_zero() {
    let (database, mut snapshot) = fixture();
    snapshot
        .facts
        .retain(|f| f.model_id != "income_statement.cost_of_revenue");
    let checked = run(&database, &snapshot, "statement_footing", &[]);
    assert!(checked.outcome.results.iter().any(|r| {
        r.not_checked_reason
            .as_ref()
            .is_some_and(|s| s.contains("not zero"))
    }));
}

#[test]
fn footing_retains_subdecimal_differences_and_names_arithmetic_bounds() {
    let (db, mut snapshot) = fixture();
    let tiny = "0.0000000000000000000000000001";
    let set = |snapshot: &mut CheckSnapshot, total: &str, left: &str, right: &str| {
        snapshot.facts = [
            ("balance_sheet.total_assets", total),
            ("balance_sheet.total_liabilities", left),
            ("balance_sheet.total_equity", right),
        ]
        .into_iter()
        .map(|(model, value)| {
            store::resolve_group(vec![fact(model, value, "2026Q3", "local_pdf")]).unwrap()
        })
        .collect();
    };
    set(&mut snapshot, "1000000000", "1000000000", tiny);
    let checked = run(&db, &snapshot, "cross_foot", &[]);
    let result = &checked.outcome.results[0];
    assert_eq!(result.check_version, "2");
    assert_eq!(result.verdict, Verdict::Contradicted);
    assert_eq!(result.delta, Some(format!("-{tiny}")));
    assert_eq!(
        result.expected.as_deref(),
        Some("1000000000.0000000000000000000000000001")
    );
    assert_eq!(result.citations.len(), 3);
    assert_eq!(
        run(&db, &snapshot, "cross_foot", &[("tolerance", tiny)])
            .outcome
            .results[0]
            .verdict,
        Verdict::Confirmed
    );
    let maximum = rust_decimal::Decimal::MAX.to_string();
    set(&mut snapshot, &maximum, &maximum, &maximum);
    let checked = run(&db, &snapshot, "cross_foot", &[]);
    assert_eq!(checked.outcome.results[0].verdict, Verdict::Contradicted);
    assert_eq!(
        checked.outcome.results[0].delta,
        Some(format!("-{maximum}"))
    );
    set(&mut snapshot, &maximum, &maximum, tiny);
    let checked = run(&db, &snapshot, "cross_foot", &[]);
    assert_eq!(checked.outcome.results[0].verdict, Verdict::NotChecked);
    assert!(
        checked.outcome.results[0]
            .not_checked_reason
            .as_deref()
            .unwrap()
            .contains("bounds")
    );
    set(&mut snapshot, "100", "1,00", "0");
    let checked = run(&db, &snapshot, "cross_foot", &[]);
    assert_eq!(checked.outcome.results[0].verdict, Verdict::NotChecked);
}

#[test]
fn reconciliation_rejects_false_decimal_agreement_and_keeps_exact_extreme_spread() {
    let (db, mut snapshot) = fixture();
    for (left, right) in [
        ("1,00", "100"),
        ("1.00000000000000000000000000001", "1"),
        ("garbled", "garbled"),
    ] {
        let resolved = store::resolve_group(vec![
            fact("income_statement.revenue", left, "2026Q3", "local_pdf"),
            fact("income_statement.revenue", right, "2026Q3", "sec_edgar"),
        ])
        .unwrap();
        assert_eq!(
            resolved.method,
            crate::contracts::ResolutionMethod::Unresolved
        );
        assert_eq!(
            resolved.disagreement.as_ref().unwrap().reason,
            "not_comparable"
        );
        snapshot.facts = vec![resolved];
        assert_eq!(
            run(
                &db,
                &snapshot,
                "model_cross_source",
                &[("model_id", "income_statement.revenue")]
            )
            .outcome
            .results[0]
                .verdict,
            Verdict::NotChecked
        );
    }
    let maximum = rust_decimal::Decimal::MAX.to_string();
    let negative = format!("-{maximum}");
    let resolved = store::resolve_group(vec![
        fact("income_statement.revenue", &maximum, "2026Q3", "local_pdf"),
        fact("income_statement.revenue", &negative, "2026Q3", "sec_edgar"),
    ])
    .unwrap();
    assert_eq!(
        resolved.disagreement.as_ref().unwrap().spread.as_deref(),
        Some("158456325028528675187087900670")
    );
    snapshot.facts = vec![resolved];
    assert_eq!(
        run(
            &db,
            &snapshot,
            "model_cross_source",
            &[("model_id", "income_statement.revenue")]
        )
        .outcome
        .results[0]
            .verdict,
        Verdict::Contradicted
    );
}
#[test]
fn source_disagreement_uses_full_spread_and_independent_origins() {
    let (database, mut snapshot) = fixture();
    let first = fact("income_statement.revenue", "100", "2026Q3", "local_pdf");
    let second = fact("income_statement.revenue", "100", "2026Q3", "sec_edgar");
    snapshot.facts = vec![store::resolve_group(vec![first.clone(), second.clone()]).unwrap()];
    assert_eq!(
        run(
            &database,
            &snapshot,
            "model_cross_source",
            &[("model_id", "income_statement.revenue")]
        )
        .outcome
        .results[0]
            .verdict,
        Verdict::Confirmed
    );
    let mut second = second;
    second.value = "130".into();
    let third = fact("income_statement.revenue", "50", "2026Q3", "analyst");
    snapshot.facts = vec![store::resolve_group(vec![first, second, third]).unwrap()];
    assert_eq!(
        snapshot.facts[0]
            .disagreement
            .as_ref()
            .unwrap()
            .spread
            .as_deref(),
        Some("80")
    );
    assert!(snapshot.facts[0].value.is_none());
    assert_eq!(
        run(
            &database,
            &snapshot,
            "model_cross_source",
            &[("model_id", "income_statement.revenue")]
        )
        .outcome
        .results[0]
            .verdict,
        Verdict::Contradicted
    );
    for claim in &mut snapshot.facts[0].claims {
        claim
            .extra
            .insert("origin_source_id".into(), "same_original_filing".into());
    }
    assert_eq!(
        run(
            &database,
            &snapshot,
            "model_cross_source",
            &[("model_id", "income_statement.revenue")]
        )
        .outcome
        .results[0]
            .verdict,
        Verdict::NotChecked
    );
}
#[test]
fn coherence_continuity_graph_and_adapter_each_detect_their_failure() {
    let (database, base) = fixture();
    for id in [
        "unit_scale_coherence",
        "period_continuity",
        "referential_integrity",
        "adapter_shape_stable",
    ] {
        let good = run(&database, &base, id, &[]);
        assert!(
            good.outcome
                .results
                .iter()
                .any(|r| r.verdict == Verdict::Confirmed),
            "{id}"
        );
        let mut bad = base.clone();
        match id {
            "unit_scale_coherence" => bad.facts.last_mut().unwrap().claims[0].scale = Some(6),
            "period_continuity" => bad.facts.last_mut().unwrap().period = "2024Q2".into(),
            "referential_integrity" => bad
                .all_entities
                .remove("counterparty")
                .then_some(())
                .unwrap(),
            "adapter_shape_stable" => {
                bad.adapters
                    .insert("workbook_portfolio".into(), "shape_drift".into());
            }
            _ => unreachable!(),
        }
        let checked = run(&database, &bad, id, &[]);
        assert!(
            checked
                .outcome
                .results
                .iter()
                .any(|r| matches!(r.verdict, Verdict::Contradicted | Verdict::NotChecked)),
            "{id}"
        );
        if id != "adapter_shape_stable" {
            assert!(
                checked
                    .outcome
                    .results
                    .iter()
                    .any(|r| r.verdict == Verdict::Contradicted),
                "{id}"
            );
        }
    }
}
#[test]
fn staleness_filing_freshness_and_missing_coverage_are_visible() {
    let (database, mut snapshot) = fixture();
    for id in ["source_staleness", "filing_freshness"] {
        assert!(
            run(&database, &snapshot, id, &[])
                .outcome
                .results
                .iter()
                .all(|r| r.verdict == Verdict::Confirmed)
        );
        let mut stale = snapshot.clone();
        stale.as_of = connector::date("2028-01-01").unwrap();
        assert!(
            run(&database, &stale, id, &[])
                .outcome
                .results
                .iter()
                .any(|r| r.verdict == Verdict::Contradicted)
        );
    }
    let incomplete = run(&database, &snapshot, "coverage_completeness", &[]);
    assert!(
        incomplete
            .outcome
            .results
            .iter()
            .any(|r| r.verdict == Verdict::NotChecked)
    );
    for model in crate::sources::registry::ALL_FINANCIAL_MODELS {
        if !snapshot.facts.iter().any(|f| f.model_id == *model) {
            snapshot
                .facts
                .push(store::resolve_group(vec![fact(model, "1", "2026Q3", "local_pdf")]).unwrap());
        }
    }
    assert!(
        run(&database, &snapshot, "coverage_completeness", &[])
            .outcome
            .results
            .iter()
            .all(|r| r.verdict == Verdict::Confirmed)
    );
    snapshot.sources[0].error = Some("Network offline; cached snapshot".into());
    assert!(
        run(&database, &snapshot, "statement_footing", &[])
            .outcome
            .results
            .iter()
            .all(|r| r.verdict == Verdict::NotChecked)
    );
}
#[test]
fn document_extraction_is_verbatim_and_does_not_judge() {
    let (database, mut snapshot) = fixture();
    assert_eq!(
        run(&database, &snapshot, "document_claims", &[])
            .outcome
            .results[0]
            .verdict,
        Verdict::Confirmed
    );
    snapshot.assertions[0].value = "101".into();
    snapshot.assertions[0].source_span = "Revenue was 101.".into();
    snapshot.texts[0].text = "Revenue was 101.".into();
    assert_eq!(
        run(&database, &snapshot, "document_claims", &[])
            .outcome
            .results[0]
            .verdict,
        Verdict::Contradicted
    );
    snapshot.assertions[0].citation.page = 2;
    assert_eq!(
        run(&database, &snapshot, "document_claims", &[])
            .outcome
            .results[0]
            .verdict,
        Verdict::NotChecked
    );
}
