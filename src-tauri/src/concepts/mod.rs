pub mod lexicon;
pub mod resolve;

use serde::{Deserialize, Serialize};
use std::sync::OnceLock;
use ts_rs::TS;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Concept {
    pub id: String,
    pub label_en: String,
    pub label_ar: String,
    pub chip_en: String,
    pub chip_ar: String,
    pub domain: String,
    pub synonyms_en: Vec<String>,
    pub synonyms_ar: Vec<String>,
    pub series: Vec<String>,
    pub headline: String,
    pub default_window: u32,
    pub min_periods: u8,
    #[serde(default)]
    pub related: Vec<String>,
    #[serde(default)]
    pub caveat_en: Option<String>,
    #[serde(default)]
    pub caveat_ar: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ConceptSummary {
    pub id: String,
    pub label_en: String,
    pub label_ar: String,
    pub chip_en: String,
    pub chip_ar: String,
    pub domain: String,
    pub headline: String,
    pub default_window: u32,
    pub min_periods: u8,
    pub related: Vec<String>,
}

impl From<&Concept> for ConceptSummary {
    fn from(value: &Concept) -> Self {
        Self {
            id: value.id.clone(),
            label_en: value.label_en.clone(),
            label_ar: value.label_ar.clone(),
            chip_en: value.chip_en.clone(),
            chip_ar: value.chip_ar.clone(),
            domain: value.domain.clone(),
            headline: value.headline.clone(),
            default_window: value.default_window,
            min_periods: value.min_periods,
            related: value.related.clone(),
        }
    }
}

pub fn catalogue() -> &'static [Concept] {
    static CATALOGUE: OnceLock<Vec<Concept>> = OnceLock::new();
    CATALOGUE.get_or_init(|| {
        let concepts: Vec<Concept> = serde_json::from_str(include_str!("saudi.json"))
            .expect("bundled Saudi concept catalogue must be valid");
        for concept in &concepts {
            assert!(!concept.label_en.is_empty() && !concept.label_ar.is_empty());
            assert!(concept.chip_en.chars().count() <= 24);
            assert!(concept.chip_ar.chars().count() <= 24);
            assert!(!concept.series.is_empty());
        }
        concepts
    })
}

pub fn get(id: &str) -> Option<&'static Concept> {
    catalogue().iter().find(|concept| concept.id == id)
}

pub fn summaries() -> Vec<ConceptSummary> {
    catalogue().iter().map(ConceptSummary::from).collect()
}
