use std::collections::BTreeMap;

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InsightKind {
    Trend,
    Extreme,
    Inflection,
    Comparison,
    Composition,
    Ratio,
    Threshold,
    Divergence,
    Reconciliation,
    Score,
    DistributionTest,
    Relationship,
    Finding,
    Gap,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Up,
    Down,
    Flat,
    NotApplicable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Polarity {
    Favourable,
    Unfavourable,
    Neutral,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InsightSeverity {
    High,
    Medium,
    Low,
    Info,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InsightSubject {
    pub entity: String,
    pub metrics: Vec<String>,
    pub periods: Vec<String>,
    pub peers: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DerivedValue {
    pub key: String,
    pub value: Decimal,
    pub scale: String,
    pub expression: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Insight {
    pub id: String,
    pub kind: InsightKind,
    pub subject: InsightSubject,
    pub values: BTreeMap<String, String>,
    pub derived: Vec<DerivedValue>,
    pub direction: Direction,
    pub polarity: Polarity,
    pub severity: InsightSeverity,
    pub materiality: Decimal,
    pub card_ids: Vec<String>,
    pub section: String,
}

impl Insight {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        kind: InsightKind,
        subject: InsightSubject,
        values: BTreeMap<String, String>,
        derived: Vec<DerivedValue>,
        direction: Direction,
        polarity: Polarity,
        severity: InsightSeverity,
        delta_percent: Option<Decimal>,
        breach_ratio: Option<Decimal>,
        card_ids: Vec<String>,
        section: impl Into<String>,
    ) -> Self {
        let section = section.into();
        let id_payload = serde_json::to_vec(&(kind, &subject, &section)).unwrap_or_default();
        let id = hex::encode(Sha256::digest(id_payload));
        Self {
            id,
            kind,
            subject,
            values,
            derived,
            direction,
            polarity,
            severity,
            materiality: materiality(severity, delta_percent, breach_ratio),
            card_ids,
            section,
        }
    }
}

pub fn materiality(
    severity: InsightSeverity,
    delta_percent: Option<Decimal>,
    breach_ratio: Option<Decimal>,
) -> Decimal {
    let severity_weight = match severity {
        InsightSeverity::High => Decimal::from(8),
        InsightSeverity::Medium => Decimal::from(5),
        InsightSeverity::Low => Decimal::from(2),
        InsightSeverity::Info => Decimal::ONE,
    };
    let delta_weight = delta_percent
        .unwrap_or(Decimal::ZERO)
        .abs()
        .checked_div(Decimal::from(5))
        .unwrap_or(Decimal::ZERO)
        .min(Decimal::from(3));
    let breach_weight = breach_ratio
        .unwrap_or(Decimal::ZERO)
        .abs()
        .min(Decimal::from(2));
    severity_weight + delta_weight + breach_weight
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn materiality_is_bounded_and_deterministic() {
        assert_eq!(
            materiality(
                InsightSeverity::High,
                Some(Decimal::from(100)),
                Some(Decimal::from(4))
            ),
            Decimal::from(13)
        );
    }
}
