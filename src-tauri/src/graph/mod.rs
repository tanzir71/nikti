pub mod resolution;
pub mod lanes;
pub mod sanctions;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::contracts::Citation;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntityKind {
    Company,
    Person,
    Sector,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entity {
    pub id: String,
    pub kind: EntityKind,
    pub canonical_name: String,
    pub aliases: Vec<String>,
    pub external_ids: BTreeMap<String, String>,
    pub in_portfolio: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelationshipKind {
    RevenueFrom,
    ReceivableFrom,
    PayableTo,
    CounterpartyIn,
    Owns,
    DirectorOf,
    Guarantees,
    #[serde(rename = "entity.parent")]
    DirectAccountingParent,
    #[serde(rename = "entity.ultimate_parent")]
    UltimateAccountingParent,
}

impl RelationshipKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::RevenueFrom => "revenue_from",
            Self::ReceivableFrom => "receivable_from",
            Self::PayableTo => "payable_to",
            Self::CounterpartyIn => "counterparty_in",
            Self::Owns => "owns",
            Self::DirectorOf => "director_of",
            Self::Guarantees => "guarantees",
            Self::DirectAccountingParent => "entity.parent",
            Self::UltimateAccountingParent => "entity.ultimate_parent",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExtractionMethod {
    Deterministic,
    ModelExtracted,
    AnalystConfirmed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RelationshipEdge {
    pub id: String,
    pub src: String,
    pub dst: String,
    pub kind: RelationshipKind,
    pub period: Option<String>,
    pub value: Option<String>,
    pub unit: Option<String>,
    pub scale: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unavailable_reason: Option<String>,
    pub confidence: f32,
    pub extraction_method: ExtractionMethod,
    pub verbatim: Option<String>,
    pub citation: Citation,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PortfolioGraph {
    pub entities: BTreeMap<String, Entity>,
    pub edges: Vec<RelationshipEdge>,
}

impl PortfolioGraph {
    pub fn add_entity(&mut self, entity: Entity) {
        self.entities.insert(entity.id.clone(), entity);
    }

    pub fn add_edge(&mut self, edge: RelationshipEdge) -> Result<(), GraphError> {
        if !self.entities.contains_key(&edge.src) {
            return Err(GraphError::UnknownEntity(edge.src));
        }
        if !self.entities.contains_key(&edge.dst) {
            return Err(GraphError::UnknownEntity(edge.dst));
        }
        if edge.extraction_method == ExtractionMethod::ModelExtracted
            && edge
                .verbatim
                .as_deref()
                .is_none_or(|verbatim| verbatim.trim().is_empty())
        {
            return Err(GraphError::ModelEdgeMissingVerbatim(edge.id));
        }
        let same_relationship = |candidate: &RelationshipEdge| {
            candidate.src == edge.src
                && candidate.dst == edge.dst
                && candidate.kind == edge.kind
                && candidate.period == edge.period
        };
        if edge.extraction_method == ExtractionMethod::ModelExtracted
            && self.edges.iter().any(|candidate| {
                same_relationship(candidate)
                    && candidate.extraction_method != ExtractionMethod::ModelExtracted
            })
        {
            return Ok(());
        }
        if edge.extraction_method != ExtractionMethod::ModelExtracted {
            self.edges.retain(|candidate| {
                !(same_relationship(candidate)
                    && candidate.extraction_method == ExtractionMethod::ModelExtracted)
            });
        }
        self.edges.push(edge);
        self.edges.sort_by(|left, right| {
            left.kind
                .cmp(&right.kind)
                .then_with(|| left.src.cmp(&right.src))
                .then_with(|| left.dst.cmp(&right.dst))
                .then_with(|| left.period.cmp(&right.period))
                .then_with(|| left.id.cmp(&right.id))
        });
        Ok(())
    }
}

#[derive(Debug, thiserror::Error)]
pub enum GraphError {
    #[error("relationship references unknown entity {0}")]
    UnknownEntity(String),
    #[error("model-extracted relationship {0} is missing verbatim source text")]
    ModelEdgeMissingVerbatim(String),
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use crate::contracts::BBox;

    use super::*;

    fn graph() -> PortfolioGraph {
        let mut graph = PortfolioGraph::default();
        for id in ["alpha", "beta"] {
            graph.add_entity(Entity {
                id: id.into(),
                kind: EntityKind::Company,
                canonical_name: id.into(),
                aliases: Vec::new(),
                external_ids: BTreeMap::new(),
                in_portfolio: true,
            });
        }
        graph
    }

    fn edge(id: &str, method: ExtractionMethod, verbatim: Option<&str>) -> RelationshipEdge {
        RelationshipEdge {
            unavailable_reason: None,
            id: id.into(),
            src: "alpha".into(),
            dst: "beta".into(),
            kind: RelationshipKind::RevenueFrom,
            period: Some("FY2025".into()),
            value: Some("100".into()),
            unit: Some("SARm".into()),
            scale: None,
            confidence: 0.8,
            extraction_method: method,
            verbatim: verbatim.map(str::to_owned),
            citation: Citation {
                document_id: "doc-1".into(),
                backend_record_id: id.into(),
                page: 3,
                bbox: BBox {
                    x1: 1.0,
                    y1: 2.0,
                    x2: 3.0,
                    y2: 4.0,
                },
                record_as_of: Utc::now(),
            },
        }
    }

    #[test]
    fn model_edges_require_verbatim_and_never_outrank_deterministic_edges() {
        let mut graph = graph();
        assert!(matches!(
            graph.add_edge(edge(
                "model-invalid",
                ExtractionMethod::ModelExtracted,
                None
            )),
            Err(GraphError::ModelEdgeMissingVerbatim(_))
        ));
        graph
            .add_edge(edge(
                "model",
                ExtractionMethod::ModelExtracted,
                Some("Alpha disclosed revenue from Beta."),
            ))
            .unwrap();
        graph
            .add_edge(edge("deterministic", ExtractionMethod::Deterministic, None))
            .unwrap();
        assert_eq!(graph.edges.len(), 1);
        assert_eq!(graph.edges[0].id, "deterministic");

        graph
            .add_edge(edge(
                "later-model",
                ExtractionMethod::ModelExtracted,
                Some("A duplicate prose statement."),
            ))
            .unwrap();
        assert_eq!(graph.edges.len(), 1);
        assert_eq!(graph.edges[0].id, "deterministic");
    }
}
