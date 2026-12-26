use chrono::TimeZone;

use super::*;
use crate::{
    contracts::{BBox, Citation},
    graph::{Entity, EntityKind},
};

fn fixture_graph(values: [&str; 3]) -> PortfolioGraph {
    let mut graph = PortfolioGraph::default();
    for id in ["alpha", "beta", "gamma"] {
        graph.add_entity(Entity {
            id: id.into(),
            kind: EntityKind::Company,
            canonical_name: id.into(),
            aliases: vec![],
            external_ids: BTreeMap::new(),
            in_portfolio: true,
        });
    }
    for (index, (src, dst)) in [("alpha", "beta"), ("beta", "gamma"), ("gamma", "alpha")]
        .into_iter()
        .enumerate()
    {
        graph
            .add_edge(RelationshipEdge {
                unavailable_reason: None,
                id: format!("edge-{index}"),
                src: src.into(),
                dst: dst.into(),
                kind: RelationshipKind::RevenueFrom,
                period: Some("FY2025".into()),
                value: Some(values[index].into()),
                unit: Some("SAR".into()),
                scale: Some(1),
                confidence: 1.0,
                extraction_method: ExtractionMethod::Deterministic,
                verbatim: None,
                citation: Citation {
                    document_id: format!("doc-{index}"),
                    backend_record_id: format!("record-{index}"),
                    page: 20 + index as u32,
                    bbox: BBox {
                        x1: 1.0,
                        y1: 2.0,
                        x2: 3.0,
                        y2: 4.0,
                    },
                    record_as_of: Utc.timestamp_opt(1_785_000_000, 0).unwrap(),
                },
            })
            .unwrap();
    }
    graph
}

fn params() -> CircularRevenueParams {
    CircularRevenueParams {
        period: Some("FY2025".into()),
        minimum_total: Decimal::from(1),
        maximum_entities: 8,
        corroborated_fingerprints: BTreeSet::new(),
    }
}

#[test]
fn circular_revenue_is_deterministic_and_evidence_complete() {
    let detector = CircularRevenueDetector;
    let first = detector.run(
        &fixture_graph(["84,200,000", "91,750,000", "77,300,000"]),
        &params(),
    );
    let second = detector.run(
        &fixture_graph(["84,200,000", "91,750,000", "77,300,000"]),
        &params(),
    );
    assert_eq!(first.findings, second.findings);
    assert_eq!(first.findings.len(), 1);
    let documents: BTreeSet<String> = first.findings[0]
        .evidence
        .rows()
        .map(|row| row.citation.document_id.clone())
        .collect();
    assert_eq!(
        documents,
        BTreeSet::from(["doc-0".into(), "doc-1".into(), "doc-2".into()])
    );
}

#[test]
fn finding_fingerprint_is_stable_when_values_change() {
    let detector = CircularRevenueDetector;
    let earlier = detector.run(&fixture_graph(["10", "20", "30"]), &params());
    let later = detector.run(&fixture_graph(["11", "25", "44"]), &params());
    assert_eq!(
        earlier.findings[0].fingerprint,
        later.findings[0].fingerprint
    );
    assert_ne!(earlier.findings[0].metrics, later.findings[0].metrics);
}

#[test]
fn structural_detector_language_stays_neutral() {
    let result = CircularRevenueDetector.run(&fixture_graph(["10", "20", "30"]), &params());
    let serialized = serde_json::to_string(&result.findings)
        .unwrap()
        .to_lowercase();
    for banned in ["fraud", "manipulation", "suspicious"] {
        assert!(!serialized.contains(banned), "found banned word {banned}");
    }
}

#[test]
fn model_extracted_edge_cannot_raise_finding_to_high() {
    let mut graph = fixture_graph(["10", "20", "30"]);
    graph.edges[0].extraction_method = ExtractionMethod::ModelExtracted;
    graph.edges[0].verbatim = Some("Revenue from Beta is disclosed in the note.".into());
    let detector = CircularRevenueDetector;
    let baseline = detector.run(&graph, &params());
    let fingerprint = baseline.findings[0].fingerprint.clone();
    let mut corroborated = params();
    corroborated.corroborated_fingerprints.insert(fingerprint);
    let result = detector.run(&graph, &corroborated);
    assert_eq!(result.findings[0].severity, Severity::Medium);
    assert!(
        result.findings[0]
            .evidence
            .rows()
            .any(|row| row.cells["Verbatim"].value.contains("Revenue from Beta"))
    );
}

fn all_results(graph: &PortfolioGraph) -> Vec<DetectorResult> {
    vec![
        CircularRevenueDetector.run(graph, &params()),
        CounterpartyConcentrationDetector.run(
            graph,
            &CounterpartyConcentrationParams {
                period: Some("FY2025".into()),
                threshold: Decimal::new(4, 1),
            },
        ),
        ContagionDetector.run(
            graph,
            &ContagionParams {
                period: Some("FY2025".into()),
                minimum_exposure: Decimal::ZERO,
            },
        ),
    ]
}

fn fanout() -> PortfolioGraph {
    let mut graph = fixture_graph(["2", "1", "0"]);
    graph.edges.truncate(2);
    graph.edges[1].src = "alpha".into();
    graph.edges[1].dst = "gamma".into();
    graph
}

#[test]
fn graph_dimensions_missing_values_and_unavailable_evidence_are_named_gaps() {
    for scenario in 0..9 {
        let mut graph = fixture_graph(["10", "20", "30"]);
        for edge in &mut graph.edges {
            match scenario {
                0 => edge.unit = None,
                1 => edge.scale = None,
                2 => edge.scale = Some(29),
                3 => edge.unit = Some("SARm".into()),
                4 => edge.value = None,
                5 => edge.value = Some("1,2".into()),
                6 => edge.value = Some("-2".into()),
                7 => edge.unavailable_reason = Some("provider request failed".into()),
                _ => edge.citation.document_id.clear(),
            }
        }
        for result in all_results(&graph) {
            assert!(result.findings.is_empty(), "scenario {scenario}");
            assert!(!result.blind_spots.is_empty(), "scenario {scenario}");
            assert!(result.blind_spots.iter().all(|gap| !gap.reason.is_empty()));
        }
    }
    for scale in [false, true] {
        let mut graph = fixture_graph(["10", "20", "30"]);
        if scale {
            graph.edges[0].scale = Some(6);
        } else {
            graph.edges[0].unit = Some("USD".into());
        }
        for result in [all_results(&graph).remove(0), all_results(&graph).remove(2)] {
            assert!(result.findings.is_empty());
            assert!(
                result
                    .blind_spots
                    .iter()
                    .any(|g| g.reason.contains("do not convert"))
            );
        }
        let mut graph = fanout();
        if scale {
            graph.edges[0].scale = Some(6);
        } else {
            graph.edges[0].unit = Some("USD".into());
        }
        let result = all_results(&graph).remove(1);
        assert!(result.findings.is_empty());
        assert!(result.blind_spots[0].reason.contains("do not convert"));
    }
}

#[test]
fn graph_periods_and_stock_flow_kinds_are_separate() {
    let mut graph = fixture_graph(["10", "20", "30"]);
    graph.edges[0].period = Some("FY2024".into());
    let mut circular = params();
    circular.period = None;
    assert!(
        CircularRevenueDetector
            .run(&graph, &circular)
            .findings
            .is_empty()
    );
    let result = ContagionDetector.run(
        &graph,
        &ContagionParams {
            period: None,
            minimum_exposure: Decimal::ZERO,
        },
    );
    assert!(!result.findings.is_empty());
    for finding in result.findings {
        let periods = finding
            .evidence
            .rows()
            .map(|r| &r.cells["Period"].value)
            .collect::<BTreeSet<_>>();
        assert_eq!(periods.len(), 1);
        assert_ne!(finding.metrics["combined_exposure"], "60");
    }
    let mut graph = fanout();
    graph.edges[1].kind = RelationshipKind::ReceivableFrom;
    let result = all_results(&graph).remove(1);
    assert_eq!(result.findings.len(), 2);
    assert!(result.findings.iter().all(|f| f.metrics["share"] == "1"));
    assert_ne!(
        result.findings[0].fingerprint,
        result.findings[1].fingerprint
    );
    graph.edges[0].period = None;
    let result = all_results(&graph).remove(1);
    assert_eq!(result.findings.len(), 1);
    assert!(
        result
            .blind_spots
            .iter()
            .any(|g| g.reason.contains("without a reporting period"))
    );
}

#[test]
fn concentration_keeps_repeating_share_exact_at_the_threshold() {
    let graph = fanout();
    let run = |threshold| {
        CounterpartyConcentrationDetector.run(
            &graph,
            &CounterpartyConcentrationParams {
                period: None,
                threshold: Decimal::from_str_exact(threshold).unwrap(),
            },
        )
    };
    assert!(run("0.6666666666666666666666666667").findings.is_empty());
    let result = run("0.6666666666666666666666666666");
    assert_eq!(result.findings.len(), 1);
    assert_eq!(result.findings[0].metrics["share"], "2/3");
    assert_eq!(result.findings[0].metrics["total_exposure"], "3");
    assert_eq!(result.findings[0].evidence.rows().count(), 2);
    assert!(
        result.findings[0]
            .evidence
            .methodology
            .contains("fractions")
    );
}

#[test]
fn graph_calculations_are_bounded_and_never_round_or_panic() {
    let graph = fixture_graph([
        "79228162514264337593543950335",
        "79228162514264337593543950335",
        "0",
    ]);
    let circular = all_results(&graph).remove(0);
    assert_eq!(
        circular.findings[0].metrics["combined_exposure"],
        "158456325028528675187087900670"
    );
    let mut graph = fixture_graph([
        "79228162514264337593543950335",
        "0.0000000000000000000000000001",
        "0",
    ]);
    assert!(
        all_results(&graph)[0].blind_spots[0]
            .reason
            .contains("bounds")
    );
    assert!(all_results(&graph)[2].findings.is_empty());
    graph.edges.truncate(2);
    graph.edges[1].src = "alpha".into();
    graph.edges[1].dst = "gamma".into();
    let result = all_results(&graph).remove(1);
    assert!(result.findings.is_empty());
    assert!(result.blind_spots[0].reason.contains("bounds"));
    for malformed in ["NaN", "1_000", "1e3", "1.00000000000000000000000000001"] {
        graph.edges[0].value = Some(malformed.into());
        assert!(!all_results(&graph)[1].blind_spots.is_empty());
    }
    for edge in &mut graph.edges {
        edge.value = Some("0".into());
    }
    assert!(
        all_results(&graph)[1].blind_spots[0]
            .reason
            .contains("zero")
    );
}

#[test]
fn duplicate_relationships_are_not_summed_or_overwritten() {
    let mut graph = fixture_graph(["10", "20", "30"]);
    let mut duplicate = graph.edges[0].clone();
    duplicate.id = "duplicate-source".into();
    graph.add_edge(duplicate).unwrap();
    for result in all_results(&graph) {
        assert!(
            result
                .blind_spots
                .iter()
                .any(|g| g.reason.contains("Duplicate relationship"))
        );
        assert!(!result.findings.iter().any(|f| {
            f.entities.first().is_some_and(|entity| entity == "alpha")
                && f.detector == "counterparty_concentration"
        }));
    }
}

#[test]
fn graph_evidence_preserves_original_scale_and_dimension_identity() {
    let graph = fixture_graph(["10.00000", "20", "30"]);
    let first = all_results(&graph);
    assert!(
        first[0].findings[0]
            .evidence
            .rows()
            .any(|r| r.cells["Value"].value == "10.00000")
    );
    assert!(
        first[0].findings[0]
            .evidence
            .rows()
            .all(|r| r.cells["Scale"].value == "1")
    );
    let mut reversed = graph.clone();
    reversed.edges.reverse();
    assert_eq!(first, all_results(&reversed));
    for scenario in 0..3 {
        let mut changed = graph.clone();
        for edge in &mut changed.edges {
            match scenario {
                0 => edge.unit = Some("USD".into()),
                1 => edge.scale = Some(6),
                _ => edge.period = Some("FY2026".into()),
            }
        }
        let mut params = params();
        params.period = None;
        let result = CircularRevenueDetector.run(&changed, &params);
        assert_ne!(
            first[0].findings[0].fingerprint,
            result.findings[0].fingerprint
        );
    }
    let encoded = serde_json::to_value(&graph).unwrap();
    assert!(encoded["edges"][0].get("unavailable_reason").is_none());
    assert_eq!(
        graph,
        serde_json::from_value::<PortfolioGraph>(encoded).unwrap()
    );
}

#[test]
fn graph_empty_scopes_invalid_parameters_and_bounded_components_are_visible() {
    assert!(
        all_results(&PortfolioGraph::default())
            .iter()
            .all(|r| !r.blind_spots.is_empty())
    );
    let graph = fixture_graph(["10", "20", "30"]);
    let mut limited = params();
    limited.maximum_entities = 2;
    assert!(
        CircularRevenueDetector.run(&graph, &limited).blind_spots[0]
            .reason
            .contains("bound")
    );
    limited = params();
    limited.minimum_total = Decimal::NEGATIVE_ONE;
    assert!(
        !CircularRevenueDetector
            .run(&graph, &limited)
            .blind_spots
            .is_empty()
    );
    let result = CounterpartyConcentrationDetector.run(
        &graph,
        &CounterpartyConcentrationParams {
            period: None,
            threshold: Decimal::from(2),
        },
    );
    assert!(result.findings.is_empty());
    assert!(
        result.blind_spots[0]
            .reason
            .contains("between zero and one")
    );
}
