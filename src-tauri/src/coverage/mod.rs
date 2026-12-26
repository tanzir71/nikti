pub mod catalogue;
pub mod browser;
pub mod items;
pub mod connectors;
pub mod fetch;
pub mod lineage;
pub mod profile;
pub mod promotion;
pub mod reachability;
pub mod readers;
pub mod register;
pub mod government;
pub mod publications;
pub mod starter;
pub mod search;
pub mod sync;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawTable {
    pub sheet: Option<String>,
    pub rows: Vec<Vec<String>>,
    pub footnote_rows: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadTables {
    pub tables: Vec<RawTable>,
    pub hidden_sheets: Vec<String>,
    pub encoding: Option<String>,
}

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum CoverageLevel {
    L0,
    L1,
    L2,
    L3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum LicenceClass {
    Open,
    Attribution,
    NonCommercial,
    NoDerivatives,
    Restricted,
    Unknown,
}

impl LicenceClass {
    pub fn allows_export(self) -> bool {
        matches!(self, Self::Open | Self::Attribution)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DatasetAccess {
    Api,
    File,
    Page,
    ImportOnly,
    Paid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum HostState {
    Reachable,
    GeoFenced,
    Challenge,
    #[serde(rename = "waf_403")]
    Waf403,
    RobotsBlocked,
    RateLimited,
    DnsFail,
    TlsFail,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LocalisedText {
    pub en: String,
    pub ar: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SourceRoute {
    pub kind: String,
    pub url: String,
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ObservedReachability {
    pub date: String,
    pub from: String,
    pub state: HostState,
    pub evidence: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SourceRegisterEntry {
    pub id: String,
    pub name: LocalisedText,
    pub kind: String,
    pub domains: Vec<String>,
    pub hosts: Vec<String>,
    pub routes: Vec<SourceRoute>,
    #[serde(default)]
    pub via: Vec<String>,
    #[serde(alias = "robots_checked")]
    pub robots_checked: Option<String>,
    #[serde(alias = "robots_note")]
    pub robots_note: Option<String>,
    #[serde(alias = "terms_url")]
    pub terms_url: Option<String>,
    #[serde(alias = "terms_status")]
    pub terms_status: String,
    pub observed: ObservedReachability,
    #[serde(alias = "target_level")]
    pub target_level: String,
    pub priority: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CatalogueResource {
    pub id: String,
    pub name: String,
    pub format: String,
    pub url: String,
    pub size: Option<u64>,
    pub tabular: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CatalogueDataset {
    pub dataset_id: String,
    pub source_id: String,
    pub native_id: String,
    pub publisher_id: Option<String>,
    pub publisher_name_en: Option<String>,
    pub publisher_name_ar: Option<String>,
    pub title_en: Option<String>,
    pub title_ar: Option<String>,
    pub description_en: Option<String>,
    pub description_ar: Option<String>,
    pub categories: Vec<String>,
    pub tags: Vec<String>,
    pub frequency: String,
    pub time_coverage: Option<String>,
    pub updated_at: Option<String>,
    pub resources: Vec<CatalogueResource>,
    pub licence: Option<String>,
    pub licence_class: LicenceClass,
    pub access: DatasetAccess,
    pub level: CoverageLevel,
    pub first_seen_at: String,
    pub last_seen_at: String,
    pub removed_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CatalogueSearchHit {
    pub dataset: CatalogueDataset,
    pub score: f64,
    pub publisher_chain: String,
    pub host_state: HostState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct HostReachability {
    pub host: String,
    pub state: HostState,
    pub evidence: String,
    pub first_seen_at: String,
    pub last_checked_at: String,
    pub network_hint: Option<String>,
    pub consecutive_timeouts: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ResourceOption {
    pub id: String,
    pub name: String,
    pub format: String,
    pub size: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum AccessBlock {
    GeoFenced,
    Challenge,
    #[serde(rename = "waf_403")]
    Waf403,
    RobotsBlocked,
    RateLimited,
    LicenceRestricted,
    Paid,
    TooLarge,
    Unreachable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ImportHint {
    pub official_url: Option<String>,
    pub accepted_formats: Vec<String>,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(
    tag = "state",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum DatasetFetchOutcome {
    Ready {
        table_ids: Vec<String>,
        series: Vec<String>,
    },
    NeedsChoice {
        resources: Vec<ResourceOption>,
    },
    Blocked {
        reason: AccessBlock,
        import_hint: ImportHint,
    },
    NotTabular {
        library_document_id: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DatasetColumnKind {
    Period,
    HijriYear,
    Numeric,
    Dimension,
    FreeText,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DatasetColumnProfile {
    pub key: String,
    pub label_en: String,
    pub label_ar: Option<String>,
    pub kind: DatasetColumnKind,
    pub unit: String,
    pub scale: i32,
    pub base_period: Option<String>,
    pub nulls: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DatasetTableSummary {
    pub table_id: String,
    pub sheet: Option<String>,
    pub shape: String,
    pub n_rows: u64,
    pub n_cols: u64,
    pub period_range: Option<String>,
    pub columns: Vec<DatasetColumnProfile>,
    pub unparsed_rows: u64,
    pub preview_rows: Vec<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DatasetAnswer {
    pub dataset: CatalogueDataset,
    pub publisher_chain: String,
    pub tables: Vec<DatasetTableSummary>,
    pub stale: bool,
    pub imported: bool,
    pub export_allowed: bool,
    pub also_published_by: Vec<CatalogueDataset>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CoverageGroup {
    pub label: String,
    pub count: u32,
    pub datasets: Vec<CatalogueSearchHit>,
    pub more: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CoverageCard {
    pub topic: String,
    pub dataset_count: u32,
    pub publisher_count: u32,
    pub groups: Vec<CoverageGroup>,
    pub unreachable_hosts: Vec<HostReachability>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CatalogueSourceSummary {
    pub id: String,
    pub status: String,
    pub records: u32,
    pub last_attempt_at: Option<String>,
    pub last_success_at: Option<String>,
    pub message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CatalogueCategorySummary {
    pub label: String,
    pub count: u32,
    pub mapped: u32,
    pub downloaded: u32,
    pub available: u32,
    pub import_only: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CatalogueSyncOutcome {
    pub source_id: String,
    pub status: String,
    pub records: u32,
    pub message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DatasetLink {
    pub a: String,
    pub b: String,
    pub kind: String,
    pub evidence: String,
    pub confidence: f64,
    pub reviewed: bool,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PromotionCandidate {
    pub dataset_id: String,
    pub reason: String,
    pub uses: u32,
    pub first_used_at: String,
    pub last_used_at: String,
    pub note: Option<String>,
    pub eligible: bool,
}
