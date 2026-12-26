use chrono::TimeZone;

use super::*;
use crate::contracts::BBox;

fn fact(
    entity: &str,
    metric: FinancialMetric,
    period: &str,
    ordinal: i64,
    value: &str,
    page: u32,
) -> FinancialFact {
    FinancialFact {
        currency: Some("SAR".into()),
        basis: Some(crate::contracts::Basis::Consolidated),
        period_start: None,
        period_end: None,
        segment: None,
        unavailable_reason: None,
        id: format!("{entity}-{metric:?}-{period}"),
        entity_id: entity.into(),
        metric,
        period: period.into(),
        period_ordinal: ordinal,
        value: value.into(),
        unit: Some("SAR".into()),
        scale: Some(1),
        provenance: ProvenanceClass::Sourced,
        citation: Citation {
            document_id: format!("doc-{period}"),
            backend_record_id: format!("record-{entity}-{period}"),
            page,
            bbox: BBox {
                x1: 1.0,
                y1: 2.0,
                x2: 3.0,
                y2: 4.0,
            },
            record_as_of: Utc.timestamp_opt(1_785_000_000 + ordinal, 0).unwrap(),
        },
    }
}

#[test]
fn earnings_quality_requires_consecutive_divergence_and_cites_every_value() {
    let facts = vec![
        fact(
            "alpha",
            FinancialMetric::OperatingCashFlow,
            "FY2024",
            1,
            "20",
            30,
        ),
        fact("alpha", FinancialMetric::NetIncome, "FY2024", 1, "100", 31),
        fact(
            "alpha",
            FinancialMetric::OperatingCashFlow,
            "FY2025",
            2,
            "30",
            40,
        ),
        fact("alpha", FinancialMetric::NetIncome, "FY2025", 2, "120", 41),
    ];
    let result = EarningsQualityDetector.run(
        &facts,
        &EarningsQualityParams {
            minimum_consecutive_periods: 2,
            minimum_divergence_ratio: Decimal::new(5, 1),
        },
    );
    assert_eq!(result.findings.len(), 1);
    assert_eq!(result.findings[0].evidence.rows().count(), 2);
    assert!(result.findings[0].evidence.rows().all(|row| {
        row.cells
            .values()
            .all(|cell| !cell.citation.document_id.is_empty())
    }));
}

#[test]
fn receivables_growth_compares_exact_unrounded_values() {
    let facts = vec![
        fact(
            "alpha",
            FinancialMetric::Receivables,
            "FY2024",
            1,
            "1,000.00",
            10,
        ),
        fact(
            "alpha",
            FinancialMetric::Revenue,
            "FY2024",
            1,
            "10,000.00",
            11,
        ),
        fact(
            "alpha",
            FinancialMetric::Receivables,
            "FY2025",
            2,
            "1,800.00",
            20,
        ),
        fact(
            "alpha",
            FinancialMetric::Revenue,
            "FY2025",
            2,
            "10,500.00",
            21,
        ),
    ];
    let result = ReceivablesVsRevenueDetector.run(
        &facts,
        &ReceivablesVsRevenueParams {
            minimum_growth_gap: Decimal::new(2, 1),
        },
    );
    assert_eq!(result.findings.len(), 1);
    assert_eq!(result.findings[0].metrics["receivables_growth"], "0.8");
    assert_eq!(result.findings[0].metrics["revenue_growth"], "0.05");
    assert_eq!(
        result.findings[0].evidence.first.cells["Receivables"].value,
        "1,000.00"
    );
}

#[test]
fn financial_detector_output_uses_neutral_language() {
    let facts = vec![
        fact(
            "alpha",
            FinancialMetric::Receivables,
            "FY2024",
            1,
            "100",
            10,
        ),
        fact("alpha", FinancialMetric::Revenue, "FY2024", 1, "100", 11),
        fact(
            "alpha",
            FinancialMetric::Receivables,
            "FY2025",
            2,
            "200",
            20,
        ),
        fact("alpha", FinancialMetric::Revenue, "FY2025", 2, "110", 21),
    ];
    let result = ReceivablesVsRevenueDetector.run(
        &facts,
        &ReceivablesVsRevenueParams {
            minimum_growth_gap: Decimal::new(1, 1),
        },
    );
    let serialized = serde_json::to_string(&result.findings)
        .unwrap()
        .to_lowercase();
    for banned in ["fraud", "manipulation", "suspicious"] {
        assert!(!serialized.contains(banned));
    }
}

#[test]
fn missing_paired_facts_are_reported_as_blind_spots() {
    let facts = vec![fact(
        "alpha",
        FinancialMetric::Revenue,
        "FY2025",
        2,
        "110",
        21,
    )];
    let result = ReceivablesVsRevenueDetector.run(
        &facts,
        &ReceivablesVsRevenueParams {
            minimum_growth_gap: Decimal::new(1, 1),
        },
    );
    assert!(result.findings.is_empty());
    assert_eq!(result.blind_spots.len(), 1);
}

fn earnings_case() -> Vec<FinancialFact> {
    let mut facts = Vec::new();
    for period in ["FY2024", "FY2025"] {
        facts.push(fact(
            "alpha",
            FinancialMetric::OperatingCashFlow,
            period,
            0,
            "20",
            1,
        ));
        facts.push(fact(
            "alpha",
            FinancialMetric::NetIncome,
            period,
            0,
            "100",
            2,
        ));
    }
    facts
}
fn earnings(facts: &[FinancialFact]) -> DetectorResult {
    EarningsQualityDetector.run(
        facts,
        &EarningsQualityParams {
            minimum_consecutive_periods: 2,
            minimum_divergence_ratio: Decimal::new(5, 1),
        },
    )
}
fn growth_case() -> Vec<FinancialFact> {
    vec![
        fact("alpha", FinancialMetric::Receivables, "FY2024", 0, "100", 1),
        fact("alpha", FinancialMetric::Revenue, "FY2024", 0, "100", 2),
        fact("alpha", FinancialMetric::Receivables, "FY2025", 0, "200", 3),
        fact("alpha", FinancialMetric::Revenue, "FY2025", 0, "110", 4),
    ]
}
fn growth(facts: &[FinancialFact]) -> DetectorResult {
    ReceivablesVsRevenueDetector.run(
        facts,
        &ReceivablesVsRevenueParams {
            minimum_growth_gap: Decimal::new(2, 1),
        },
    )
}
fn assert_gap(result: DetectorResult, reason: &str) {
    assert!(result.findings.is_empty());
    assert!(
        result.blind_spots.iter().any(|g| g
            .reason
            .to_ascii_lowercase()
            .contains(&reason.to_ascii_lowercase())),
        "{:?}",
        result.blind_spots
    );
}

#[test]
fn financial_dimensions_remain_distinct_and_input_order_never_selects_a_winner() {
    let mut all = Vec::new();
    for (currency, basis) in [
        ("USD", Basis::Consolidated),
        ("USD", Basis::Standalone),
        ("GBP", Basis::Consolidated),
    ] {
        let mut facts = earnings_case();
        for f in &mut facts {
            f.currency = Some(currency.into());
            f.unit = Some(currency.into());
            f.basis = Some(basis);
            f.id = format!("{}:{currency}:{basis:?}", f.id);
        }
        all.extend(facts);
    }
    let result = earnings(&all);
    assert_eq!(result.findings.len(), 3);
    assert!(result.blind_spots.is_empty());
    assert_eq!(
        result
            .findings
            .iter()
            .map(|f| &f.fingerprint)
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        3
    );
    all.reverse();
    assert_eq!(earnings(&all).findings, result.findings);
    let mut split = earnings_case();
    for f in &mut split {
        if f.metric == FinancialMetric::NetIncome {
            f.currency = Some("USD".into());
            f.unit = Some("USD".into());
        }
    }
    assert_gap(earnings(&split), "missing");
    let mut segments = earnings_case();
    for f in &mut segments {
        f.basis = Some(Basis::Segment);
        f.segment = Some(
            if f.metric == FinancialMetric::NetIncome {
                "retail"
            } else {
                "wholesale"
            }
            .into(),
        );
    }
    assert_gap(earnings(&segments), "missing");
}

#[test]
fn invalid_units_scales_basis_and_unavailable_sources_are_named_gaps() {
    for (case, reason) in [
        (0, "unit"),
        (1, "scale"),
        (2, "basis"),
        (3, "currency"),
        (4, "unavailable"),
        (5, "segment"),
        (6, "scale"),
    ] {
        let mut facts = earnings_case();
        match case {
            0 => facts[0].unit = Some("shares".into()),
            1 => facts[0].scale = None,
            2 => facts[0].basis = None,
            3 => facts[0].currency = None,
            4 => facts[0].unavailable_reason = Some("SEC fetch failed".into()),
            5 => facts[0].basis = Some(Basis::Segment),
            _ => facts[0].scale = Some(i32::MAX),
        }
        assert_gap(earnings(&facts), reason);
    }
    let mut serialized = serde_json::to_value(earnings_case()[0].clone()).unwrap();
    for key in [
        "currency",
        "basis",
        "period_start",
        "period_end",
        "segment",
        "unavailable_reason",
    ] {
        serialized.as_object_mut().unwrap().remove(key);
    }
    let legacy: FinancialFact = serde_json::from_value(serialized).unwrap();
    assert_gap(earnings(&[legacy]), "currency");
}

#[test]
fn duplicates_and_ambiguous_periods_do_not_overwrite_input_buckets() {
    let mut duplicated = earnings_case();
    let mut duplicate = duplicated[0].clone();
    duplicate.id = "independent-duplicate".into();
    duplicated.push(duplicate);
    assert_gap(earnings(&duplicated), "Duplicate");
    let mut duplicate = earnings_case()[0].clone();
    duplicate.id = "equivalent-period-label".into();
    duplicate.period = "2024".into();
    let mut aliases = earnings_case();
    aliases.push(duplicate);
    assert_gap(earnings(&aliases), "Duplicate");
    let mut ambiguous = earnings_case();
    ambiguous[0].period = "snapshot 2024".into();
    assert_gap(earnings(&ambiguous), "ambiguous");
    let mut mixed = earnings_case();
    for f in &mut mixed {
        if f.period == "FY2025" {
            f.period = "2024Q1".into();
        }
    }
    assert_gap(earnings(&mixed), "at least");
    let mut quarterly = earnings_case();
    for f in &mut quarterly {
        f.period = if f.period == "FY2024" {
            "Q4 2025"
        } else {
            "2026Q1"
        }
        .into();
    }
    let result = earnings(&quarterly);
    assert_eq!(result.findings.len(), 1);
    assert!(result.blind_spots.is_empty());
    for f in &mut quarterly {
        if f.period == "2026Q1" {
            f.period = "2026Q2".into();
        }
    }
    assert_gap(earnings(&quarterly), "not consecutive");
}

#[test]
fn original_scales_must_match_without_conversion_and_source_strings_remain_exact() {
    let mut facts = earnings_case();
    for f in &mut facts {
        f.scale = Some(6);
    }
    facts[0].value = "20.000000".into();
    let output = earnings(&facts);
    assert_eq!(output.findings.len(), 1);
    assert_eq!(
        output.findings[0].metrics["maximum_divergence_ratio"],
        "0.8"
    );
    assert_eq!(
        output.findings[0].evidence.first.cells["Operating cash flow"].value,
        "20.000000"
    );
    assert_eq!(
        output.findings[0].evidence.first.cells["Operating cash flow scale"].value,
        "6"
    );
    facts[1].value = "100000000".into();
    facts[1].scale = Some(0);
    assert_gap(earnings(&facts), "scales differ");
    let mut facts = growth_case();
    facts[2].value = "0.002".into();
    facts[2].scale = Some(6);
    assert_gap(growth(&facts), "scales differ");
}

#[test]
fn repeating_ratios_do_not_round_across_materiality_thresholds() {
    let mut facts = earnings_case();
    for f in &mut facts {
        f.scale = Some(0);
        f.value = if f.metric == FinancialMetric::OperatingCashFlow {
            "1"
        } else {
            "3"
        }
        .into();
    }
    let above = Decimal::from_str_exact("0.6666666666666666666666666667").unwrap();
    let below = Decimal::from_str_exact("0.6666666666666666666666666666").unwrap();
    let run = |threshold| {
        EarningsQualityDetector.run(
            &facts,
            &EarningsQualityParams {
                minimum_consecutive_periods: 2,
                minimum_divergence_ratio: threshold,
            },
        )
    };
    let quiet = run(above);
    assert!(quiet.findings.is_empty());
    assert!(quiet.blind_spots.is_empty());
    let result = run(below);
    assert_eq!(
        result.findings[0].metrics["maximum_divergence_ratio"],
        "2/3"
    );
    assert_eq!(
        result.findings[0].evidence.first.cells["Divergence ratio"].value,
        "2/3"
    );
    let mut facts = growth_case();
    for f in &mut facts {
        f.scale = Some(0);
        f.value = "3".into();
    }
    facts[2].value = "4".into();
    let run = |threshold| {
        ReceivablesVsRevenueDetector.run(
            &facts,
            &ReceivablesVsRevenueParams {
                minimum_growth_gap: Decimal::from_str_exact(threshold).unwrap(),
            },
        )
    };
    assert!(run("0.3333333333333333333333333334").findings.is_empty());
    assert_eq!(
        run("0.3333333333333333333333333333").findings[0].metrics["growth_gap"],
        "1/3"
    );
}

#[test]
fn arithmetic_bounds_malformed_literals_and_zero_baselines_never_panic_or_pass() {
    for value in ["1,2", "1.00000000000000000000000000001", "NaN"] {
        let mut facts = earnings_case();
        facts[0].value = value.into();
        assert_gap(earnings(&facts), "Source value");
    }
    let mut facts = earnings_case();
    facts[0].value = Decimal::MAX.to_string();
    facts[1].value = "0.0000000000000000000000000001".into();
    assert_gap(earnings(&facts), "bounds");
    let mut facts = earnings_case();
    facts[1].value = "0".into();
    assert_gap(earnings(&facts), "zero");
    let mut facts = growth_case();
    facts[0].value = "0".into();
    assert_gap(growth(&facts), "zero");
}

#[test]
fn explicit_flow_intervals_pair_with_closing_stocks_without_guessing_fiscal_dates() {
    let mut facts = growth_case();
    for f in &mut facts {
        let year = if f.period == "FY2024" { "2024" } else { "2025" };
        let end = format!("{year}-12-31");
        if f.metric == FinancialMetric::Receivables {
            f.period = end;
        } else {
            f.period = format!("{year}-01-01/{end}");
        }
    }
    let result = growth(&facts);
    assert_eq!(result.findings.len(), 1);
    assert!(result.blind_spots.is_empty());
    let mut metadata = facts.clone();
    for f in &mut metadata {
        if f.metric == FinancialMetric::Revenue {
            let (s, e) = f.period.split_once('/').unwrap();
            f.period_start = Some(s.into());
            f.period_end = Some(e.into());
            f.period = "source fiscal label".into();
        }
    }
    assert_eq!(growth(&metadata).findings.len(), 1);
    metadata[3].period = "2025-02-01/2025-12-31".into();
    assert_gap(growth(&metadata), "conflicts");
    facts[2].period = "2025-12-30".into();
    assert_gap(growth(&facts), "missing");
    let mut flows = earnings_case();
    for f in &mut flows {
        f.period = if f.period == "FY2024" {
            "2025-10-01/2025-12-31"
        } else {
            "2026-01-01/2026-03-31"
        }
        .into();
    }
    assert_eq!(earnings(&flows).findings.len(), 1);
}

#[test]
fn canonical_loader_keeps_currency_basis_periods_source_dates_and_failure_state() {
    use crate::{
        index::database::Database, models::store, runtime::surveillance, sources::connector,
    };
    let db = Database::open_in_memory().unwrap();
    let raw = connector::fixture(
        b"synthetic financial dimensional evidence",
        "https://example.test/financial",
    );
    let as_of = raw.fetched_at - chrono::Duration::days(5);
    let mut expected = Vec::new();
    db.with_connection(|c|{
        c.execute("INSERT INTO entities(id,kind,canonical_name,in_portfolio) VALUES('alpha','company','Alpha',1)",[])?;
        for (currency,basis) in [("SAR",Basis::Consolidated),("USD",Basis::Standalone)] {
            for period in ["2024-01-01/2024-12-31","2025-01-01/2025-12-31"] {
                for (metric,value) in [(FinancialMetric::OperatingCashFlow,"20"),(FinancialMetric::NetIncome,"100")] {
                    let mut claim=connector::claim("sec_edgar","alpha".into(),metric.model_id(),period.into(),value.into(),currency.into(),Some(currency.into()),format!("{metric:?}:{period}:{currency}"),as_of,raw.fetched_at,&raw,BTreeMap::new());
                    claim.basis=basis;let (s,e)=period.split_once('/').unwrap();claim.extra.extend([("start".into(),s.into()),("end".into(),e.into())]);
                    c.execute("INSERT OR IGNORE INTO documents(id,source,content_hash) VALUES(?1,'local','synthetic')",[&claim.citation.document_id])?;store::persist_claim(c,&claim)?;expected.push(claim);
                }
            }
        }
        store::refresh_resolutions(c,raw.fetched_at.timestamp())
    }).unwrap();
    let loaded = surveillance::load_financial_facts(&db).unwrap();
    assert_eq!(loaded.len(), 8);
    assert_eq!(earnings(&loaded).findings.len(), 2);
    for f in &loaded {
        let claim = expected.iter().find(|c| c.id == f.id).unwrap();
        assert_eq!(f.currency.as_deref(), Some(claim.currency.as_str()));
        assert_eq!(f.basis, Some(claim.basis));
        assert_eq!(f.citation.record_as_of, as_of);
        assert_eq!(f.period_start, claim.extra.get("start").cloned());
    }
    db.with_connection(|c|c.execute("UPDATE sources SET last_error='Shape drift: missing observations' WHERE id='sec_edgar'",[])).unwrap();
    assert_gap(
        earnings(&surveillance::load_financial_facts(&db).unwrap()),
        "Shape drift",
    );
    db.with_connection(|c|{c.execute("UPDATE sources SET last_error=NULL WHERE id='sec_edgar'",[])?;c.execute("INSERT INTO adapter_contracts(adapter_id,version,contract_hash,last_checked_at,status) VALUES('sec_edgar','1','synthetic',0,'paused')",[])}).unwrap();
    assert_gap(
        earnings(&surveillance::load_financial_facts(&db).unwrap()),
        "paused",
    );
}
