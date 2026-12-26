use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::contracts::{
    DocumentDepth, DocumentTemplateId, EvidenceKind, FollowUpAction, SkillDataset,
};

use super::blueprints::{BlueprintNode, Requirement, for_template};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlannedNodeState {
    Ready,
    Partial,
    Stub,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedNode {
    pub id: String,
    pub number: String,
    pub title: String,
    pub state: PlannedNodeState,
    pub producers: Vec<String>,
    pub slot_count: u32,
    pub would_contain: String,
    pub unlock: Option<FollowUpAction>,
    pub children: Vec<PlannedNode>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentPlan {
    pub template: DocumentTemplateId,
    pub depth: DocumentDepth,
    pub nodes: Vec<PlannedNode>,
    pub estimated_pages_min: u32,
    pub estimated_pages_max: u32,
    pub ready: u32,
    pub partial: u32,
    pub stub: u32,
    pub fingerprint: String,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct CoverageProbe {
    pub evidence: usize,
    pub facts: usize,
    pub periods: usize,
    pub findings: usize,
    pub documents: usize,
    pub sources: usize,
    pub independent_values: usize,
    pub charts: usize,
    pub gaps: usize,
    pub quotes: usize,
    pub relationships: usize,
    pub rows: usize,
    pub peers: usize,
    pub public_context: bool,
}

impl CoverageProbe {
    pub fn from_dataset(dataset: &SkillDataset) -> Self {
        let periods = dataset
            .provenance
            .iter()
            .filter_map(|card| card.series_key.as_ref().map(|key| key.period.clone()))
            .collect::<BTreeSet<_>>()
            .len();
        let documents = dataset
            .provenance
            .iter()
            .filter_map(|card| {
                card.citation
                    .as_ref()
                    .map(|citation| citation.document_id.clone())
            })
            .collect::<BTreeSet<_>>()
            .len();
        let sources = dataset
            .provenance
            .iter()
            .map(|card| format!("{:?}", card.source_kind))
            .collect::<BTreeSet<_>>()
            .len();
        Self {
            evidence: dataset.provenance.len(),
            facts: dataset
                .provenance
                .iter()
                .filter(|card| card.kind == EvidenceKind::Fact)
                .count(),
            periods,
            findings: dataset
                .provenance
                .iter()
                .filter(|card| card.kind == EvidenceKind::Finding)
                .count(),
            documents,
            sources,
            independent_values: dataset.rows.iter().flatten().count(),
            charts: dataset.charts.len(),
            gaps: dataset.gaps.len(),
            quotes: dataset
                .provenance
                .iter()
                .filter(|card| card.kind == EvidenceKind::Chunk)
                .count(),
            relationships: dataset
                .provenance
                .iter()
                .filter(|card| card.kind == EvidenceKind::Edge)
                .count(),
            rows: dataset.rows.len(),
            peers: dataset
                .provenance
                .iter()
                .filter_map(|card| card.series_key.as_ref().map(|key| key.entity_id.clone()))
                .collect::<BTreeSet<_>>()
                .len()
                .saturating_sub(1),
            public_context: dataset.provenance.iter().any(|card| {
                format!("{:?}", card.source_kind)
                    .to_ascii_lowercase()
                    .contains("public")
            }),
        }
    }
}

pub fn compile(
    template: DocumentTemplateId,
    depth: DocumentDepth,
    probe: CoverageProbe,
) -> DocumentPlan {
    let nodes = compile_nodes(for_template(template), template, depth, probe, "");
    let mut counts = [0_u32; 3];
    count_states(&nodes, &mut counts);
    let (estimated_pages_min, estimated_pages_max) = page_range(depth, &nodes);
    let payload = serde_json::to_vec(&(template, depth, &nodes)).unwrap_or_default();
    let fingerprint = hex::encode(Sha256::digest(payload));
    DocumentPlan {
        template,
        depth,
        nodes,
        estimated_pages_min,
        estimated_pages_max,
        ready: counts[0],
        partial: counts[1],
        stub: counts[2],
        fingerprint,
    }
}

fn compile_nodes(
    blueprint: &[BlueprintNode],
    template: DocumentTemplateId,
    depth: DocumentDepth,
    probe: CoverageProbe,
    parent_number: &str,
) -> Vec<PlannedNode> {
    blueprint
        .iter()
        .filter(|node| depth_rank(depth) >= depth_rank(node.min_depth))
        .filter(|node| {
            !(omit_when_unavailable(template, node.id)
                && requirement_state(node.requires, probe) != PlannedNodeState::Ready)
        })
        .enumerate()
        .map(|(index, node)| {
            let number = if parent_number.is_empty() {
                (index + 1).to_string()
            } else {
                format!("{parent_number}.{}", index + 1)
            };
            let state = requirement_state(node.requires, probe);
            let children = if depth_rank(depth) >= depth_rank(DocumentDepth::Full) {
                compile_nodes(node.children, template, depth, probe, &number)
            } else {
                Vec::new()
            };
            PlannedNode {
                id: node.id.into(),
                number,
                title: node.title.into(),
                state,
                producers: node
                    .producers
                    .iter()
                    .map(|producer| (*producer).into())
                    .collect(),
                slot_count: node.slots.len() as u32,
                would_contain: node.stub.would_contain.into(),
                unlock: (state != PlannedNodeState::Ready).then(|| FollowUpAction::Ask {
                    text: node.stub.unlock.into(),
                    frame: None,
                }),
                children,
            }
        })
        .collect()
}

fn requirement_state(requirements: &[Requirement], probe: CoverageProbe) -> PlannedNodeState {
    if requirements.is_empty() {
        return PlannedNodeState::Ready;
    }
    let satisfied = requirements
        .iter()
        .filter(|requirement| requirement_met(**requirement, probe))
        .count();
    if satisfied == requirements.len() {
        PlannedNodeState::Ready
    } else if satisfied > 0 || (probe.evidence > 0 && !requirements.is_empty()) {
        PlannedNodeState::Partial
    } else {
        PlannedNodeState::Stub
    }
}

fn requirement_met(requirement: Requirement, probe: CoverageProbe) -> bool {
    match requirement {
        Requirement::AnyEvidence => probe.evidence > 0,
        Requirement::Facts { min_periods } => {
            probe.facts > 0 && probe.periods >= min_periods as usize
        }
        Requirement::Findings => probe.findings > 0,
        Requirement::Documents { min } => probe.documents >= min as usize,
        Requirement::Sources { min } => probe.sources >= min as usize,
        Requirement::IndependentValues { min } => probe.independent_values >= min as usize,
        Requirement::Charts => probe.charts > 0,
        Requirement::Gaps => probe.gaps > 0,
        Requirement::Quotes => probe.quotes > 0,
        Requirement::Relationships => probe.relationships > 0,
        Requirement::Rows => probe.rows > 0,
        Requirement::Peers => probe.peers > 0,
        Requirement::PublicContext => probe.public_context,
    }
}

fn omit_when_unavailable(template: DocumentTemplateId, node_id: &str) -> bool {
    use DocumentTemplateId as T;
    matches!(
        (template, node_id),
        (
            T::InvestmentMemo,
            "main-series" | "risk-flags" | "source-notes" | "relationships" | "data-gaps"
        ) | (
            T::CreditMemo,
            "main-series" | "risk-flags" | "relationships" | "data-gaps"
        ) | (T::IcPaper, "charts")
            | (T::CompanyBrief, "main-series" | "recent-filings" | "flags")
            | (T::PortfolioOnePager, "concentration" | "flags")
            | (T::SurveillanceReport, "dismissals" | "data-gaps")
            | (T::CheckReport, "differences")
            | (T::MarketBrief, "charts")
            | (T::BoardDeck, "charts" | "flags")
            | (T::DataAppendix, "charts" | "data-gaps")
    )
}

fn page_range(depth: DocumentDepth, nodes: &[PlannedNode]) -> (u32, u32) {
    let count = flattened_count(nodes) as u32;
    match depth {
        DocumentDepth::Brief => (1, 4),
        DocumentDepth::Standard => (8.min(count.max(1)), 15.max(count)),
        DocumentDepth::Full => (20.min(count.max(1)), 40.max(count)),
        DocumentDepth::Exhaustive => (40.min(count.max(1)), 60.max(count.saturating_mul(2))),
    }
}

fn depth_rank(depth: DocumentDepth) -> u8 {
    match depth {
        DocumentDepth::Brief => 0,
        DocumentDepth::Standard => 1,
        DocumentDepth::Full => 2,
        DocumentDepth::Exhaustive => 3,
    }
}

fn flattened_count(nodes: &[PlannedNode]) -> usize {
    nodes
        .iter()
        .map(|node| 1 + flattened_count(&node.children))
        .sum()
}

fn count_states(nodes: &[PlannedNode], counts: &mut [u32; 3]) {
    for node in nodes {
        match node.state {
            PlannedNodeState::Ready => counts[0] += 1,
            PlannedNodeState::Partial => counts[1] += 1,
            PlannedNodeState::Stub => counts[2] += 1,
        }
        count_states(&node.children, counts);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_integrity_plan_keeps_every_node_and_exposes_unlocks() {
        let plan = compile(
            DocumentTemplateId::IntegrityReview,
            DocumentDepth::Full,
            CoverageProbe::default(),
        );
        assert_eq!(plan.nodes.len(), 17);
        assert!(
            plan.nodes
                .iter()
                .any(|node| node.id == "market" && node.state == PlannedNodeState::Stub)
        );
        let market = plan.nodes.iter().find(|node| node.id == "market").unwrap();
        assert!(matches!(
            market.unlock.as_ref(),
            Some(FollowUpAction::Ask { text, .. }) if text == "Refresh Saudi data"
        ));
        assert!(
            plan.nodes
                .iter()
                .filter(|node| node.id.starts_with("appendix."))
                .count()
                == 6
        );
        assert!(plan.nodes.iter().any(|node| node.unlock.is_some()));
    }
}
