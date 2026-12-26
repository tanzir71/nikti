use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

use chrono::Utc;
use petgraph::{algo::tarjan_scc, graph::DiGraph, graph::NodeIndex};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{
    contracts::{
        BlindSpot, EvidenceRow, EvidenceTable, EvidenceValue, Finding, FindingLifecycle,
        ProvenanceClass, Severity,
    },
    graph::{ExtractionMethod, PortfolioGraph, RelationshipEdge, RelationshipKind},
};

#[path = "graph_inputs.rs"]
pub(crate) mod inputs;

/// Graph grouping and arithmetic semantics; also binds detector caches and saved runs.
pub const VERSION: u32 = 2;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DetectorResult {
    pub findings: Vec<Finding>,
    pub blind_spots: Vec<BlindSpot>,
}

pub trait Detector {
    type Params;

    fn id(&self) -> &'static str;
    fn run(&self, graph: &PortfolioGraph, params: &Self::Params) -> DetectorResult;
}

#[derive(Debug, Clone)]
pub struct CircularRevenueParams {
    pub period: Option<String>,
    pub minimum_total: Decimal,
    pub maximum_entities: usize,
    pub corroborated_fingerprints: BTreeSet<String>,
}

pub struct CircularRevenueDetector;

impl Detector for CircularRevenueDetector {
    type Params = CircularRevenueParams;

    fn id(&self) -> &'static str {
        "circular_revenue"
    }

    fn run(&self, graph: &PortfolioGraph, params: &Self::Params) -> DetectorResult {
        inputs::by_period(
            graph,
            params.period.as_deref(),
            self.id(),
            &[RelationshipKind::RevenueFrom],
            |period| {
                let scoped = CircularRevenueParams {
                    period: Some(period.into()),
                    ..params.clone()
                };
                circular(graph, &scoped)
            },
        )
    }
}

fn circular(graph: &PortfolioGraph, params: &CircularRevenueParams) -> DetectorResult {
    let (analysis_graph, node_ids) = revenue_graph(graph, params.period.as_deref());
    let mut findings = Vec::new();
    let mut blind_spots = Vec::new();

    for component in tarjan_scc(&analysis_graph) {
        if component.len() < 2 {
            continue;
        }
        let entity_ids: BTreeSet<String> = component
            .iter()
            .filter_map(|node| node_ids.get(node).cloned())
            .collect();
        if component.len() > params.maximum_entities {
            blind_spots.push(inputs::gap(
                CircularRevenueDetector.id(),
                format!(
                    "Revenue component exceeds the configured {}-entity analysis bound",
                    params.maximum_entities
                ),
                entity_ids.into_iter().collect(),
            ));
            continue;
        }
        let mut edges: Vec<&RelationshipEdge> = graph
            .edges
            .iter()
            .filter(|edge| {
                edge.kind == RelationshipKind::RevenueFrom
                    && period_matches(edge, params.period.as_deref())
                    && entity_ids.contains(&edge.src)
                    && entity_ids.contains(&edge.dst)
            })
            .collect();
        edges.sort_by(edge_order);

        let total = match inputs::exposure(&edges, params.minimum_total) {
            Ok(Some(total)) => total,
            Ok(None) => continue,
            Err(reason) => {
                blind_spots.push(inputs::gap(
                    CircularRevenueDetector.id(),
                    reason,
                    entity_ids.iter().cloned().collect(),
                ));
                continue;
            }
        };

        let entities: Vec<String> = entity_ids.into_iter().collect();
        let fingerprint = structural_fingerprint(CircularRevenueDetector.id(), &entities, &edges);
        let weakest_link = edges
            .iter()
            .map(|edge| edge.confidence)
            .fold(1.0_f32, f32::min);
        let contains_model_edge = edges
            .iter()
            .any(|edge| edge.extraction_method == ExtractionMethod::ModelExtracted);
        let severity =
            if params.corroborated_fingerprints.contains(&fingerprint) && !contains_model_edge {
                Severity::High
            } else {
                Severity::Medium
            };

        findings.push(Finding {
                id: finding_uuid(&fingerprint),
                fingerprint,
                detector: CircularRevenueDetector.id().into(),
                severity,
                lifecycle: FindingLifecycle::New,
                verdict: crate::contracts::Verdict::Confirmed,
                headline: format!(
                    "Circular revenue structure across {} entities",
                    entities.len()
                ),
                rule: format!("Directed revenue relationships in one reporting period form a strongly connected component at or above {} in the original unit and scale.", params.minimum_total),
                entities,
                evidence: evidence_table(&edges, "Tarjan strongly connected components over cited revenue relationships"),
                metrics: BTreeMap::from([
                    ("combined_exposure".into(), total.text()),
                    ("edge_count".into(), edges.len().to_string()),
                ]),
                interpretation: None,
                why_benign: vec![
                    "The structure may reflect a legitimate, disclosed supply chain.".into(),
                    "Group companies may trade with one another under ordinary commercial arrangements.".into(),
                ],
                weakest_link_confidence: weakest_link,
            });
    }

    findings.sort_by(|left, right| left.fingerprint.cmp(&right.fingerprint));
    blind_spots.sort_by(|left, right| {
        left.reason
            .cmp(&right.reason)
            .then_with(|| left.affected_entities.cmp(&right.affected_entities))
    });
    DetectorResult {
        findings,
        blind_spots,
    }
}

#[derive(Debug, Clone)]
pub struct CounterpartyConcentrationParams {
    pub period: Option<String>,
    pub threshold: Decimal,
}

pub struct CounterpartyConcentrationDetector;

impl Detector for CounterpartyConcentrationDetector {
    type Params = CounterpartyConcentrationParams;

    fn id(&self) -> &'static str {
        "counterparty_concentration"
    }

    fn run(&self, graph: &PortfolioGraph, params: &Self::Params) -> DetectorResult {
        inputs::by_period(
            graph,
            params.period.as_deref(),
            self.id(),
            &[
                RelationshipKind::RevenueFrom,
                RelationshipKind::ReceivableFrom,
            ],
            |period| {
                let scoped = CounterpartyConcentrationParams {
                    period: Some(period.into()),
                    ..params.clone()
                };
                concentration(graph, &scoped)
            },
        )
    }
}

fn concentration(
    graph: &PortfolioGraph,
    params: &CounterpartyConcentrationParams,
) -> DetectorResult {
    let mut by_source: BTreeMap<(String, RelationshipKind), Vec<&RelationshipEdge>> =
        BTreeMap::new();
    for edge in &graph.edges {
        if matches!(
            edge.kind,
            RelationshipKind::RevenueFrom | RelationshipKind::ReceivableFrom
        ) && period_matches(edge, params.period.as_deref())
        {
            by_source
                .entry((edge.src.clone(), edge.kind))
                .or_default()
                .push(edge);
        }
    }

    let mut findings = Vec::new();
    let mut blind_spots = Vec::new();
    for ((source, _kind), mut edges) in by_source {
        edges.sort_by(edge_order);
        let (largest_index, largest_value, total, share) =
            match inputs::concentration(&edges, params.threshold) {
                Ok(Some(values)) => values,
                Ok(None) => continue,
                Err(reason) => {
                    blind_spots.push(inputs::gap(
                        CounterpartyConcentrationDetector.id(),
                        reason,
                        vec![source.clone()],
                    ));
                    continue;
                }
            };
        let largest = edges[largest_index];
        let entities = vec![source.clone(), largest.dst.clone()];
        let evidence_edges = edges;
        let fingerprint = structural_fingerprint(
            CounterpartyConcentrationDetector.id(),
            &entities,
            &[largest],
        );
        findings.push(Finding {
                id: finding_uuid(&fingerprint),
                fingerprint,
                detector: CounterpartyConcentrationDetector.id().into(),
                severity: Severity::Medium,
                lifecycle: FindingLifecycle::New,
                verdict: crate::contracts::Verdict::Confirmed,
                headline: "Counterparty concentration above configured threshold".into(),
                rule: format!("Largest cited counterparty exposure divided by total cited exposure of the same relationship kind and period is at or above {}. Revenue flows and receivable stocks are assessed separately.", params.threshold),
                entities,
                evidence: evidence_table(&evidence_edges, "Exact counterparty share over cited relationship values"),
                metrics: BTreeMap::from([
                    ("largest_exposure".into(), largest_value.text()),
                    ("total_exposure".into(), total.text()),
                    ("share".into(), share.text()),
                ]),
                interpretation: None,
                why_benign: vec![
                    "The counterparty may be a stable anchor customer under a long-term contract.".into(),
                ],
                weakest_link_confidence: evidence_edges
                    .iter()
                    .map(|edge| edge.confidence)
                    .fold(1.0_f32, f32::min),
            });
    }
    findings.sort_by(|left, right| left.fingerprint.cmp(&right.fingerprint));
    DetectorResult {
        findings,
        blind_spots,
    }
}

#[derive(Debug, Clone)]
pub struct ContagionParams {
    pub period: Option<String>,
    pub minimum_exposure: Decimal,
}

pub struct ContagionDetector;

impl Detector for ContagionDetector {
    type Params = ContagionParams;

    fn id(&self) -> &'static str {
        "contagion_exposure"
    }

    fn run(&self, graph: &PortfolioGraph, params: &Self::Params) -> DetectorResult {
        inputs::by_period(
            graph,
            params.period.as_deref(),
            self.id(),
            &[RelationshipKind::RevenueFrom],
            |period| {
                let scoped = ContagionParams {
                    period: Some(period.into()),
                    ..params.clone()
                };
                contagion(graph, &scoped)
            },
        )
    }
}

fn contagion(graph: &PortfolioGraph, params: &ContagionParams) -> DetectorResult {
    let revenue_edges: Vec<&RelationshipEdge> = graph
        .edges
        .iter()
        .filter(|edge| {
            edge.kind == RelationshipKind::RevenueFrom
                && period_matches(edge, params.period.as_deref())
        })
        .collect();
    let mut findings = Vec::new();
    let mut blind_spots = Vec::new();

    for failed_entity in graph.entities.keys() {
        let mut queue = VecDeque::from([failed_entity.clone()]);
        let mut visited = BTreeSet::from([failed_entity.clone()]);
        let mut affected_edges = Vec::new();
        while let Some(dependency) = queue.pop_front() {
            for edge in revenue_edges.iter().filter(|edge| edge.dst == dependency) {
                if visited.insert(edge.src.clone()) {
                    queue.push_back(edge.src.clone());
                }
                affected_edges.push(*edge);
            }
        }
        affected_edges.sort_by(edge_order);
        if affected_edges.is_empty() {
            continue;
        }
        let total = match inputs::exposure(&affected_edges, params.minimum_exposure) {
            Ok(Some(total)) => total,
            Ok(None) => continue,
            Err(reason) => {
                blind_spots.push(inputs::gap(
                    ContagionDetector.id(),
                    reason,
                    visited.into_iter().collect(),
                ));
                continue;
            }
        };
        let entities: Vec<String> = visited.into_iter().collect();
        let fingerprint = structural_fingerprint(
            &format!("{}:{failed_entity}", ContagionDetector.id()),
            &entities,
            &affected_edges,
        );
        findings.push(Finding {
                id: finding_uuid(&fingerprint),
                fingerprint,
                detector: ContagionDetector.id().into(),
                severity: Severity::Medium,
                lifecycle: FindingLifecycle::New,
                verdict: crate::contracts::Verdict::Confirmed,
                headline: format!("Dependency path from {failed_entity} reaches other portfolio entities"),
                rule: format!("Traverse reverse revenue dependencies within one reporting period; cited relationship totals are at or above {} in the original unit and scale. Reachability is structural exposure, not an estimated loss.", params.minimum_exposure),
                entities,
                evidence: evidence_table(&affected_edges, "Reverse reachability over cited revenue relationships"),
                metrics: BTreeMap::from([
                    ("combined_exposure".into(), total.text()),
                    ("affected_relationships".into(), affected_edges.len().to_string()),
                ]),
                interpretation: None,
                why_benign: vec![
                    "Affected entities may have contractual protections or substitute counterparties not represented in the indexed data.".into(),
                ],
                weakest_link_confidence: affected_edges
                    .iter()
                    .map(|edge| edge.confidence)
                    .fold(1.0_f32, f32::min),
            });
    }
    findings.sort_by(|left, right| left.fingerprint.cmp(&right.fingerprint));
    DetectorResult {
        findings,
        blind_spots,
    }
}

fn revenue_graph(
    graph: &PortfolioGraph,
    period: Option<&str>,
) -> (DiGraph<(), ()>, HashMap<NodeIndex, String>) {
    let mut analysis_graph = DiGraph::new();
    let mut by_id = BTreeMap::new();
    let mut node_ids = HashMap::new();
    for entity_id in graph.entities.keys() {
        let node = analysis_graph.add_node(());
        by_id.insert(entity_id.clone(), node);
        node_ids.insert(node, entity_id.clone());
    }
    for edge in &graph.edges {
        if edge.kind != RelationshipKind::RevenueFrom || !period_matches(edge, period) {
            continue;
        }
        if let (Some(src), Some(dst)) = (by_id.get(&edge.src), by_id.get(&edge.dst)) {
            analysis_graph.add_edge(*src, *dst, ());
        }
    }
    (analysis_graph, node_ids)
}

fn period_matches(edge: &RelationshipEdge, period: Option<&str>) -> bool {
    period.is_none_or(|expected| edge.period.as_deref() == Some(expected))
}

fn edge_order(left: &&RelationshipEdge, right: &&RelationshipEdge) -> std::cmp::Ordering {
    left.src
        .cmp(&right.src)
        .then_with(|| left.dst.cmp(&right.dst))
        .then_with(|| left.period.cmp(&right.period))
        .then_with(|| left.id.cmp(&right.id))
}

fn structural_fingerprint(
    detector: &str,
    entities: &[String],
    edges: &[&RelationshipEdge],
) -> String {
    let mut sorted_entities = entities.to_vec();
    sorted_entities.sort();
    let mut structure = edges
        .iter()
        .map(|edge| {
            (
                &edge.src,
                &edge.dst,
                edge.kind,
                &edge.period,
                &edge.unit,
                edge.scale,
            )
        })
        .collect::<Vec<_>>();
    structure.sort();
    structure.dedup();
    let bytes = serde_json::to_vec(&(detector, VERSION, sorted_entities, structure))
        .expect("Graph structural identity contains only serializable primitives");
    format!("sha256:{}", hex::encode(Sha256::digest(bytes)))
}

fn finding_uuid(fingerprint: &str) -> Uuid {
    Uuid::new_v5(&Uuid::NAMESPACE_URL, fingerprint.as_bytes())
}

fn evidence_table(edges: &[&RelationshipEdge], methodology: &str) -> EvidenceTable {
    let rows: Vec<EvidenceRow> = edges
        .iter()
        .map(|edge| {
            let citation = edge.citation.clone();
            let value = |value: String| EvidenceValue {
                value,
                provenance: ProvenanceClass::Sourced,
                citation: citation.clone(),
            };
            EvidenceRow {
                id: edge.id.clone(),
                cells: BTreeMap::from([
                    ("From".into(), value(edge.src.clone())),
                    ("To".into(), value(edge.dst.clone())),
                    (
                        "Period".into(),
                        value(edge.period.clone().unwrap_or_default()),
                    ),
                    (
                        "Value".into(),
                        value(edge.value.clone().unwrap_or_default()),
                    ),
                    ("Unit".into(), value(edge.unit.clone().unwrap_or_default())),
                    (
                        "Scale".into(),
                        value(
                            edge.scale
                                .map(|scale| scale.to_string())
                                .unwrap_or_default(),
                        ),
                    ),
                    ("Relationship".into(), value(edge.kind.as_str().into())),
                    (
                        "Extraction".into(),
                        value(match edge.extraction_method {
                            ExtractionMethod::Deterministic => "deterministic".into(),
                            ExtractionMethod::ModelExtracted => "model_extracted".into(),
                            ExtractionMethod::AnalystConfirmed => "analyst_confirmed".into(),
                        }),
                    ),
                    (
                        "Verbatim".into(),
                        value(edge.verbatim.clone().unwrap_or_default()),
                    ),
                ]),
                citation,
            }
        })
        .collect();
    let first = rows
        .first()
        .cloned()
        .expect("detectors only build evidence tables with at least one row");
    let as_of = rows
        .iter()
        .map(|row| row.citation.record_as_of)
        .max()
        .unwrap_or_else(Utc::now);
    EvidenceTable {
        columns: vec![
            "From".into(),
            "To".into(),
            "Period".into(),
            "Value".into(),
            "Unit".into(),
            "Scale".into(),
            "Relationship".into(),
            "Extraction".into(),
            "Verbatim".into(),
        ],
        first,
        rest: rows.into_iter().skip(1).collect(),
        methodology: inputs::methodology(methodology, edges),
        as_of,
    }
}

#[cfg(test)]
#[path = "graph_detector_tests.rs"]
mod tests;
