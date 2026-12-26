use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[ts(export)]
pub enum SourceTier {
    A,
    B,
    C,
}

impl SourceTier {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::A => "A",
            Self::B => "B",
            Self::C => "C",
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalizedText {
    pub en: String,
    pub ar: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackHttpSpec {
    pub min_spacing_ms: u64,
    pub timeout_s: u64,
    pub max_bytes: usize,
    #[serde(default)]
    pub http1_only: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NsdpFileSpec {
    pub name: String,
    pub unit_currency: String,
    #[serde(default)]
    pub cadence: Option<String>,
    #[serde(default)]
    pub grace: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NsdpManifest {
    pub id: String,
    pub manifest_version: String,
    pub title: LocalizedText,
    pub publisher: LocalizedText,
    pub tier: SourceTier,
    pub base_url: String,
    pub cadence: String,
    pub grace: String,
    pub http: PackHttpSpec,
    pub files: Vec<NsdpFileSpec>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FacetColumnSpec {
    pub key: String,
    pub id_column: String,
    pub label_column: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DataSaudiMeasureSpec {
    pub name: String,
    pub label_en: String,
    pub label_ar: String,
    pub value_kind: String,
    pub unit: String,
    pub scale: i32,
    pub display_precision: u32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DataSaudiQuerySpec {
    pub cube: String,
    pub period_column: String,
    pub frequency: String,
    pub drilldowns: Vec<String>,
    pub measures: Vec<DataSaudiMeasureSpec>,
    #[serde(default)]
    pub facets: Vec<FacetColumnSpec>,
    pub limit: u32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DataSaudiManifest {
    pub id: String,
    pub manifest_version: String,
    pub title: LocalizedText,
    pub publisher: LocalizedText,
    pub tier: SourceTier,
    pub base_url: String,
    pub cadence: String,
    pub grace: String,
    pub http: PackHttpSpec,
    pub queries: Vec<DataSaudiQuerySpec>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegisterSpec {
    pub id: String,
    pub url: String,
    pub parser: String,
    #[serde(default)]
    pub category: Option<String>,
    pub tier: SourceTier,
    #[serde(default)]
    pub import_only: bool,
}
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegisterManifest {
    pub manifest_version: String,
    pub registries: Vec<RegisterSpec>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PinnedDocumentSpec {
    pub id: String,
    pub title_en: String,
    pub title_ar: String,
    pub url: String,
    #[serde(default)]
    pub canonical_url: Option<String>,
    pub issuer: String,
    pub language: String,
    #[serde(default)]
    pub version_date: Option<String>,
    pub import_only: bool,
}
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentManifest {
    pub manifest_version: String,
    pub listings: Vec<String>,
    pub pinned: Vec<PinnedDocumentSpec>,
    #[serde(default)]
    pub import_only_hosts: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CmaWorkbookSpec {
    pub title: String,
    pub max_bytes: usize,
    pub recipes: Vec<crate::opendata::connectors::saudi::cma_xlsx::SheetRecipe>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CmaManifest {
    pub manifest_version: String,
    pub source: String,
    pub tier: SourceTier,
    #[serde(default)]
    pub import_only: bool,
    pub listing_url: String,
    pub workbooks: Vec<CmaWorkbookSpec>,
}

pub fn nsdp() -> Result<NsdpManifest, String> {
    serde_json::from_str(include_str!("../manifests/saudi/nsdp.json"))
        .map_err(|error| format!("invalid bundled NSDP manifest: {error}"))
}

pub fn datasaudi() -> Result<DataSaudiManifest, String> {
    serde_json::from_str(include_str!("../manifests/saudi/datasaudi.json"))
        .map_err(|error| format!("invalid bundled DataSaudi manifest: {error}"))
}
pub fn registers() -> Result<RegisterManifest, String> {
    serde_json::from_str(include_str!("../manifests/saudi/registers.json"))
        .map_err(|error| format!("invalid bundled register manifest: {error}"))
}
pub fn documents() -> Result<DocumentManifest, String> {
    serde_json::from_str(include_str!("../manifests/saudi/documents.json"))
        .map_err(|error| format!("invalid bundled document manifest: {error}"))
}
pub fn cma() -> Result<CmaManifest, String> {
    serde_json::from_str(include_str!("../manifests/saudi/cma_opendata.json"))
        .map_err(|error| format!("invalid bundled CMA manifest: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_manifests_are_valid_and_curated() {
        let nsdp = nsdp().unwrap();
        assert_eq!(nsdp.files.len(), 24);
        assert!(nsdp.files.iter().any(|file| file.name.ends_with(".XML")));
        let datasaudi = datasaudi().unwrap();
        assert!(datasaudi.queries.len() >= 5);
        assert!(datasaudi.queries.iter().all(|query| query.limit <= 5_000));
        assert_eq!(registers().unwrap().registries.len(), 4);
        let documents = documents().unwrap();
        assert_eq!(documents.pinned.len(), 5);
        assert!(documents.pinned.iter().any(|document| document.import_only));
        let cma = cma().unwrap();
        assert!(
            cma.workbooks
                .iter()
                .all(|workbook| !workbook.recipes.is_empty())
        );
    }
}
