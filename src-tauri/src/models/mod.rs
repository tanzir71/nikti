pub mod currency;
pub mod currency_review;
pub mod decisions;
#[path = "currency_value.rs"]
pub(crate) mod exact_value;
pub mod export;
pub mod reference_aliases;
mod reference_hierarchy;
pub mod reference_links;
pub mod registry;
pub mod statements;
pub mod store;

use serde::Serialize;

pub type ModelId = &'static str;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ValueKind {
    Money,
    Ratio,
    Count,
    Text,
    Date,
}
impl ValueKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Money => "money",
            Self::Ratio => "ratio",
            Self::Count => "count",
            Self::Text => "text",
            Self::Date => "date",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Dimension {
    Entity,
    Period,
    Basis,
    Currency,
    Restatement,
}

#[derive(Debug, Clone, Serialize)]
pub struct StandardModel {
    pub id: ModelId,
    pub family: &'static str,
    pub label: &'static str,
    pub value_kind: ValueKind,
    pub unit_required: bool,
    pub dimensions: &'static [Dimension],
    pub aliases: &'static [&'static str],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdapterCoverage {
    pub parsed: usize,
    pub skipped: usize,
    pub gaps: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct DerivedFact {
    pub backend_record_id: String,
    pub company_id: String,
    pub metric: String,
    pub period: String,
    pub value: String,
    pub unit: Option<String>,
    pub scale: Option<i32>,
    pub citation: crate::contracts::Citation,
}
