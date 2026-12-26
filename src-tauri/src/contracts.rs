use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use regex::Regex;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use uuid::Uuid;

pub mod integrity;
pub use crate::research::ResearchAnswer;
pub use integrity::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Severity {
    High,
    Medium,
    Low,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema, TS,
)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Verdict {
    Confirmed,
    Contradicted,
    Unsupported,
    NotChecked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ProvenanceClass {
    Sourced,
    Analyst,
    Composed,
    Derived,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[ts(export)]
pub struct BBox {
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Citation {
    #[serde(alias = "document_id")]
    pub document_id: String,
    #[serde(alias = "backend_record_id")]
    pub backend_record_id: String,
    pub page: u32,
    pub bbox: BBox,
    #[serde(alias = "record_as_of")]
    #[ts(type = "string")]
    pub record_as_of: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[ts(export)]
pub struct EvidenceValue {
    pub value: String,
    pub provenance: ProvenanceClass,
    pub citation: Citation,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[ts(export)]
pub struct EvidenceRow {
    pub id: String,
    pub cells: BTreeMap<String, EvidenceValue>,
    pub citation: Citation,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[ts(export)]
pub struct EvidenceTable {
    pub columns: Vec<String>,
    pub first: EvidenceRow,
    pub rest: Vec<EvidenceRow>,
    pub methodology: String,
    #[ts(type = "string")]
    pub as_of: DateTime<Utc>,
}

impl EvidenceTable {
    pub fn rows(&self) -> impl Iterator<Item = &EvidenceRow> {
        std::iter::once(&self.first).chain(self.rest.iter())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema, TS)]
#[ts(export)]
pub struct ComposedText(String);

impl<'de> Deserialize<'de> for ComposedText {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        Self::new(value).map_err(serde::de::Error::custom)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ComposedTextError {
    #[error("model-composed text must not contain numeric literals")]
    NumericLiteral,
}

impl ComposedText {
    pub fn new(value: impl Into<String>) -> Result<Self, ComposedTextError> {
        let value = value.into();
        // Digits embedded in an identifier such as the verified value
        // placeholder `V10` are not a model-authored figure. Requiring a
        // non-letter/non-digit left boundary prevents matching the second
        // digit of a multi-digit placeholder while still rejecting values.
        let numeric_literal = Regex::new(r"(?:^|[^\p{L}\d])[-+]?\d[\d,.%]*(?:$|[^\p{L}])")
            .expect("numeric literal regex is valid");
        if numeric_literal.is_match(&value) {
            return Err(ComposedTextError::NumericLiteral);
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Keeps untrusted model text inside the grounding pipeline until `verify` has
    /// had a chance to reject it. This is intentionally crate-private: callers
    /// outside the verifier must use `new` and satisfy the numeric-literal guard.
    pub(crate) fn unverified(value: impl Into<String>) -> Self {
        Self(value.into())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum EvidenceKind {
    Fact,
    Chunk,
    Edge,
    Finding,
    PublicObservation,
    LibraryPassage,
    RegisterEntry,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SourceKind {
    LocalDocument,
    Derived,
    PublicDataset,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SeriesKey {
    pub entity_id: String,
    pub entity_name: String,
    pub metric: String,
    pub period: String,
    pub period_ordinal: i64,
    pub unit: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum EntityOrigin {
    Catalogue,
    PublicCandidate,
    Evidence,
    User,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct EntityRef {
    pub id: Option<String>,
    pub name: String,
    pub origin: EntityOrigin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SlotSource {
    Typed,
    Carried,
    Evidence,
    Pinned,
    Model,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Slot<T> {
    pub value: T,
    pub source: SlotSource,
    pub turn: Uuid,
    pub salience: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS, Default)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct SubjectState {
    pub entities: Vec<Slot<EntityRef>>,
    pub metrics: Vec<Slot<String>>,
    pub periods: Vec<Slot<String>>,
    pub countries: Vec<Slot<String>>,
    pub concepts: Vec<Slot<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FocusState {
    pub message_id: Uuid,
    pub cited_card_ids: Vec<String>,
    pub series: Vec<SeriesKey>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(
    tag = "state",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum TurnOutcome {
    Answered { cards: usize },
    Gap,
    General,
    Clarified,
    Error,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TurnDigest {
    pub user_message_id: Uuid,
    pub resolved_text: String,
    pub mode: QuestionMode,
    pub outcome: TurnOutcome,
    pub claims: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ThreadState {
    pub version: u32,
    pub subject: SubjectState,
    pub focus: Option<FocusState>,
    pub turns: Vec<TurnDigest>,
    pub pins: SubjectState,
}

impl Default for ThreadState {
    fn default() -> Self {
        Self {
            version: 0,
            subject: SubjectState::default(),
            focus: None,
            turns: Vec::new(),
            pins: SubjectState::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct EvidenceCard {
    pub id: String,
    pub kind: EvidenceKind,
    pub label: String,
    pub summary: String,
    pub values: BTreeMap<String, String>,
    pub series_key: Option<SeriesKey>,
    pub citation: Option<Citation>,
    pub source_kind: SourceKind,
    #[ts(type = "string")]
    pub as_of: DateTime<Utc>,
    pub confidence: f32,
    pub used_by: Vec<Uuid>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum AnswerChartKind {
    Line,
    Bar,
    GroupedBar,
    StackedBar,
    Area,
    Scatter,
    Waterfall,
    Combo,
    Donut,
    Bullet,
    Heatmap,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AxisSpec {
    pub id: String,
    pub label: String,
    pub unit: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Annotation {
    pub label: String,
    pub x: Option<String>,
    pub y: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PaletteRef {
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct NumberFormat {
    pub unit: Option<String>,
    pub decimals: Option<u8>,
    pub preserve_exact: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DataPoint {
    pub x: String,
    pub x_ordinal: i64,
    pub y: Option<String>,
    pub card_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SeriesSpec {
    pub id: String,
    pub label: String,
    pub points: Vec<DataPoint>,
    pub kind_override: Option<AnswerChartKind>,
    pub axis: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ChartSpec {
    id: String,
    supersedes: Option<String>,
    kind: AnswerChartKind,
    title: String,
    subtitle: Option<String>,
    x: AxisSpec,
    y: Vec<AxisSpec>,
    series: Vec<SeriesSpec>,
    annotations: Vec<Annotation>,
    palette: PaletteRef,
    number_format: NumberFormat,
    source_note: String,
    card_ids: Vec<String>,
}

impl ChartSpec {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        id: String,
        kind: AnswerChartKind,
        title: String,
        x: AxisSpec,
        y: Vec<AxisSpec>,
        series: Vec<SeriesSpec>,
        number_format: NumberFormat,
        source_note: String,
        card_ids: Vec<String>,
    ) -> Self {
        Self {
            id,
            supersedes: None,
            kind,
            title,
            subtitle: None,
            x,
            y,
            series,
            annotations: Vec::new(),
            palette: PaletteRef {
                name: "default_workspace".into(),
            },
            number_format,
            source_note,
            card_ids,
        }
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn kind(&self) -> AnswerChartKind {
        self.kind
    }

    pub fn supersedes(&self) -> Option<&str> {
        self.supersedes.as_deref()
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn subtitle(&self) -> Option<&str> {
        self.subtitle.as_deref()
    }

    pub fn source_note(&self) -> &str {
        &self.source_note
    }

    pub fn x(&self) -> &AxisSpec {
        &self.x
    }

    pub fn y(&self) -> &[AxisSpec] {
        &self.y
    }

    pub fn card_ids(&self) -> &[String] {
        &self.card_ids
    }

    pub fn annotations(&self) -> &[Annotation] {
        &self.annotations
    }

    pub(crate) fn with_annotations(mut self, annotations: Vec<Annotation>) -> Self {
        self.annotations = annotations;
        self
    }

    pub(crate) fn with_kind(mut self, kind: AnswerChartKind) -> Self {
        self.kind = kind;
        self
    }

    pub(crate) fn set_supersedes(&mut self, chart_id: Option<String>) {
        self.supersedes = chart_id;
    }

    pub fn series(&self) -> &[SeriesSpec] {
        &self.series
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct GroundedClaim {
    pub text: ComposedText,
    pub card_ids: Vec<String>,
    pub figures: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS, Default)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct GroundingCoverage {
    pub cards_offered: u32,
    pub cards_cited: u32,
    pub claims_accepted: u32,
    pub claims_rejected: u32,
    pub rejection_reasons: Vec<String>,
    pub chart_hint_overridden: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct GroundedAnswer {
    pub claims: Vec<GroundedClaim>,
    pub cards: Vec<EvidenceCard>,
    pub charts: Vec<ChartSpec>,
    pub unsupported: Vec<String>,
    pub coverage: GroundingCoverage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ArtifactKind {
    Docx,
    Xlsx,
    Pdf,
    Png,
    Svg,
    Pptx,
    Markdown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DocumentTemplateId {
    IntegrityReview,
    InvestmentMemo,
    CreditMemo,
    IcPaper,
    CompanyBrief,
    PortfolioOnePager,
    SurveillanceReport,
    RedFlagChecklist,
    CheckReport,
    MarketBrief,
    BoardDeck,
    DataAppendix,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum DocumentScope {
    Thread,
    Message { message_id: Uuid },
    TerminalBlock { block_id: Uuid },
    Artifact { artifact_id: Uuid },
    Run { run_id: Uuid },
    Pasted { document_id: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DocumentDepth {
    Brief,
    Standard,
    Full,
    Exhaustive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DocumentLanguage {
    En,
    Ar,
    Bilingual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DocumentPaper {
    A4,
    Letter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DeckTheme {
    Light,
    Dark,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DocumentOptions {
    pub paper: DocumentPaper,
    pub language: DocumentLanguage,
    pub deck_theme: DeckTheme,
    pub classification: String,
    pub include_appendix: bool,
    pub sample: bool,
    pub depth: DocumentDepth,
    #[serde(default)]
    pub entity_id: Option<String>,
    #[serde(default)]
    pub peers: Vec<String>,
    #[serde(default)]
    pub period_start: Option<String>,
    #[serde(default)]
    pub period_end: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SectionKind {
    Peers,
    Trend,
    Relationships,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(
    tag = "change",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum DocumentChange {
    SwitchTemplate { template: DocumentTemplateId },
    SetOptions { options: DocumentOptions },
    AddSection { section: SectionKind },
    AddSummary,
    Shorten,
    SetDepth { depth: DocumentDepth },
    RefreshSection { node_id: String },
    EnrichWording { node_id: Option<String> },
    Export { kind: ArtifactKind },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum FollowUpCategory {
    Deepen,
    Compare,
    Verify,
    Visualize,
    Produce,
    Monitor,
    Unblock,
    Explore,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum FollowUpCost {
    Instant,
    Local,
    Network,
    Model,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum Surface {
    Coverage { entity_id: Option<String> },
    Evidence { card_id: String },
    Sources,
    Catalogue,
    Explore { category: Option<String> },
    SampleWorkspace,
    PasteTable,
    WatchlistEditor,
    PeerPicker { entity_id: String },
    EntityBoard { entity_id: String },
    IdeaSheet { entity_id: Option<String> },
    NewsList { entity_id: String },
    CreateReport { entity_id: Option<String> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum WorkspaceId {
    Primary,
    Sample,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WorkspaceState {
    pub id: WorkspaceId,
    pub sample_available: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum RetryMode {
    Same,
    DeterministicOnly,
    AsGeneral,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum FollowUpAction {
    Ask {
        text: String,
        #[serde(deserialize_with = "deserialize_optional_intent_frame")]
        frame: Option<IntentFrame>,
    },
    Terminal {
        command: String,
    },
    RunSkill {
        skill_id: String,
        request: String,
        params: serde_json::Value,
    },
    ComposeDocument {
        template: DocumentTemplateId,
        scope: DocumentScope,
        formats: Vec<ArtifactKind>,
    },
    ReviseDocument {
        artifact_id: Uuid,
        change: DocumentChange,
    },
    Next {
        action: crate::opendata::NextAction,
    },
    FetchDataset {
        dataset_id: String,
    },
    Surveillance {
        step: SurveillanceAction,
    },
    Open {
        surface: Surface,
    },
    Retry {
        message_id: Uuid,
        mode: RetryMode,
    },
}

// The tagged action buffers nested JSON numbers; reparse the frame so
// arbitrary-precision numbers can deserialize into its f32 confidence.
fn deserialize_optional_intent_frame<'de, D>(
    deserializer: D,
) -> Result<Option<IntentFrame>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Option::<serde_json::Value>::deserialize(deserializer)?
        .map(serde_json::from_value)
        .transpose()
        .map_err(serde::de::Error::custom)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(
    tag = "state",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum FollowUpReadiness {
    Ready {
        expected: Option<String>,
    },
    Unlockable {
        needs: String,
        unlock: Box<FollowUpAction>,
    },
    NeedsModel,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FollowUp {
    pub id: String,
    pub label: String,
    pub detail: String,
    pub category: FollowUpCategory,
    pub action: FollowUpAction,
    pub readiness: FollowUpReadiness,
    pub cost: FollowUpCost,
    pub template_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum FollowUpAnchor {
    Message { message_id: Uuid },
    TerminalBlock { block_id: Uuid },
    RunStep { step_id: Uuid },
    Artifact { artifact_id: Uuid },
    Start,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum FollowUpEvent {
    Shown,
    Clicked,
    Edited,
    Dismissed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum ActionOutcome {
    Turn {
        turn: Box<ConversationTurn>,
    },
    Terminal {
        block: crate::runtime::terminal::TerminalBlock,
    },
    PlanToConfirm {
        plan: SkillPlan,
    },
    Artifacts {
        artifacts: Vec<Artifact>,
    },
    Run {
        #[schemars(with = "serde_json::Value")]
        run: crate::runtime::run::PersistedRun,
    },
    Navigate {
        surface: Surface,
    },
    Next {
        action: crate::opendata::NextAction,
    },
    DatasetFetched {
        outcome: crate::coverage::DatasetFetchOutcome,
    },
    Unavailable {
        message: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ArtifactSummary {
    pub id: Uuid,
    pub message_id: Option<Uuid>,
    pub skill_id: String,
    pub kind: ArtifactKind,
    pub title: String,
    pub byte_len: u64,
    /// Open resolver gaps are carried in the lightweight thread index so the
    /// Workbench honesty surface does not need to hydrate every artifact.
    pub gaps: Vec<DataGap>,
    #[ts(type = "string")]
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SkillCategory {
    Extraction,
    Analysis,
    Surveillance,
    Research,
    Deliverable,
    Automation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Maturity {
    Stable,
    Beta,
    Experimental,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ParamKind {
    Entity,
    Peers,
    Period,
    Threshold,
    Metric,
    Text,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ParamSpec {
    pub id: String,
    pub label: String,
    pub kind: ParamKind,
    pub required: bool,
    pub hint: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum Requirement {
    EntityFacts { min_periods: u8 },
    Peers { min: u8 },
    Documents { min: u8 },
    Workbook,
    Edges { kinds: Vec<String> },
    Findings,
    VerifiedCards { min: u8 },
    Model,
    Online,
    Pack { concept: String, min_periods: u8 },
    Library { doc_type: String },
    Register { registry_id: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SkillManifest {
    pub id: String,
    pub title: String,
    pub description: String,
    pub category: SkillCategory,
    pub keywords: Vec<String>,
    pub outputs: Vec<ArtifactKind>,
    pub requires: Vec<Requirement>,
    pub requires_inference: bool,
    pub narrates: bool,
    pub example_prompt: String,
    pub maturity: Maturity,
    pub params: Vec<ParamSpec>,
    pub shares_engine_with: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Intent {
    Lookup,
    Compare,
    Trend,
    Relationships,
    Screen,
    DocumentQuestion,
    RunSkill,
    Surveillance,
    Concept,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum MetricId {
    Revenue,
    NetIncome,
    TotalAssets,
    CashFlow,
    GdpCurrentUsd,
    GdpGrowthReal,
    InflationCpi,
    PolicyRate,
    FxRate,
    LegalIdentity,
    ParentRelationship,
    SanctionsStatus,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct IntentFrame {
    pub intent: Intent,
    pub entities: Vec<String>,
    pub metrics: Vec<MetricId>,
    #[serde(default)]
    pub concepts: Vec<String>,
    pub periods: Vec<String>,
    pub countries: Vec<String>,
    pub skill: Option<String>,
    pub sources: Vec<String>,
    pub confidence: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum CarriedSlotKind {
    Entity,
    Metric,
    Period,
    Country,
    Concept,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CarriedSlot {
    pub kind: CarriedSlotKind,
    pub value: String,
    pub source: SlotSource,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum RouteHint {
    Research,
    Concept { id: String },
    Playbook { id: String },
    Macro,
    General,
    Clarify,
    Meta,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ResolvedTurn {
    pub original: String,
    pub standalone: String,
    pub frame: IntentFrame,
    pub carried: Vec<CarriedSlot>,
    pub route_hint: RouteHint,
    pub confidence: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ContextBlockKind {
    System,
    ThreadState,
    Evidence,
    DerivedFacts,
    PriorClaims,
    RecentTurns,
    DocumentBrief,
    Candidates,
    Question,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ContextBlockTrace {
    pub kind: ContextBlockKind,
    pub tokens: usize,
    pub kept: usize,
    pub dropped: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ContextTrace {
    pub site: String,
    pub prompt_id: String,
    pub prompt_version: u16,
    pub budget: usize,
    pub counted: usize,
    pub blocks: Vec<ContextBlockTrace>,
    pub resolved_text: String,
    pub carried: Vec<CarriedSlot>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ThreadContextView {
    pub state: ThreadState,
    pub latest_resolution: Option<ResolvedTurn>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MessageContextDetails {
    pub resolution: Option<ResolvedTurn>,
    pub trace: Option<ContextTrace>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SurveillanceAction {
    Preflight,
    Detect,
    Review,
    Export,
    Replay,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum QuestionMode {
    Discovery,
    General,
    Research,
    Clarification,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DiscoveryKind {
    Companies,
    Sources,
    Capabilities,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ResponseContext {
    pub mode: QuestionMode,
    pub discovery: Option<DiscoveryKind>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ResearchCompany {
    pub id: String,
    pub name: String,
    pub cached: bool,
    pub status: String,
    pub checked_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ResearchCompanyPage {
    pub total: u32,
    pub cached: u32,
    pub matched: u32,
    pub offset: u32,
    pub limit: u32,
    pub companies: Vec<ResearchCompany>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(
    tag = "route",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum RoutedInput {
    Terminal {
        parsed: crate::runtime::terminal::ParsedTerminalCommand,
    },
    Skill {
        plan: SkillPlan,
    },
    SkillChoice {
        selection: SkillSelection,
    },
    Surveillance {
        action: SurveillanceAction,
    },
    Coverage {
        card: crate::coverage::CoverageCard,
    },
    Dataset {
        hit: crate::coverage::CatalogueSearchHit,
    },
    DatasetChoice {
        hits: Vec<crate::coverage::CatalogueSearchHit>,
    },
    Question {
        frame: IntentFrame,
        mode: QuestionMode,
        discovery: Option<DiscoveryKind>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SkillSelection {
    pub skill_id: Option<String>,
    pub confidence: f32,
    pub alternatives: Vec<String>,
    pub requires_confirmation: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SkillPlan {
    pub id: Uuid,
    pub thread_id: Uuid,
    pub skill_id: String,
    pub request: String,
    pub summary: String,
    pub parameters: serde_json::Value,
    pub outputs: Vec<ArtifactKind>,
    #[ts(type = "string")]
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DatasetColumn {
    pub id: String,
    pub label: String,
    pub unit: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum CellValue {
    Exact {
        value: String,
        card_id: Option<String>,
    },
    Derived {
        value: String,
        expression: String,
    },
    Missing {
        reason: String,
    },
    Text {
        value: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DataGap {
    pub key: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SkillDataset {
    pub columns: Vec<DatasetColumn>,
    pub rows: Vec<Vec<CellValue>>,
    pub provenance: Vec<EvidenceCard>,
    pub gaps: Vec<DataGap>,
    pub charts: Vec<ChartSpec>,
    #[ts(type = "string")]
    pub computed_at: DateTime<Utc>,
    pub methodology: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Artifact {
    pub id: Uuid,
    pub thread_id: Uuid,
    pub message_id: Option<Uuid>,
    pub skill_id: String,
    pub kind: ArtifactKind,
    pub title: String,
    #[ts(type = "string")]
    pub path: std::path::PathBuf,
    pub byte_len: u64,
    pub thumbnail: Option<Vec<u8>>,
    pub dataset: SkillDataset,
    pub plan: SkillPlan,
    #[ts(type = "string")]
    pub created_at: DateTime<Utc>,
}

impl From<&Artifact> for ArtifactSummary {
    fn from(artifact: &Artifact) -> Self {
        Self {
            id: artifact.id,
            message_id: artifact.message_id,
            skill_id: artifact.skill_id.clone(),
            kind: artifact.kind,
            title: artifact.title.clone(),
            byte_len: artifact.byte_len,
            gaps: artifact.dataset.gaps.clone(),
            created_at: artifact.created_at,
        }
    }
}

/// Converts the financial period spellings used by adapters into a stable
/// sortable key. Ambiguous or unsupported spellings return `None` and are not
/// eligible for time-series charting.
pub fn canonical_period_ordinal(period: &str) -> Option<i64> {
    let normalized = period
        .trim()
        .to_ascii_uppercase()
        .replace(['-', '_', '/'], " ");
    let tokens = normalized.split_whitespace().collect::<Vec<_>>();
    let year = tokens
        .iter()
        .find_map(|token| token.strip_prefix("FY").filter(|rest| rest.len() == 4))
        .or_else(|| {
            tokens
                .iter()
                .copied()
                .find(|token| token.len() == 4 && token.bytes().all(|byte| byte.is_ascii_digit()))
        })?
        .parse::<i64>()
        .ok()?;
    let rank = tokens
        .iter()
        .find_map(|token| match *token {
            "Q1" => Some(3),
            "Q2" => Some(6),
            "Q3" => Some(9),
            "Q4" => Some(12),
            "H1" => Some(6),
            "H2" => Some(12),
            _ => None,
        })
        .unwrap_or(15);
    Some(year.saturating_mul(16).saturating_add(rank))
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[ts(export)]
pub struct BlindSpot {
    pub detector: String,
    pub reason: String,
    pub affected_entities: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum FindingLifecycle {
    Escalated,
    New,
    Worsened,
    Resolved,
    Unchanged,
    Dismissed,
    ChangedAfterDismissal,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[ts(export)]
pub struct Finding {
    pub id: Uuid,
    pub fingerprint: String,
    pub detector: String,
    pub severity: Severity,
    pub lifecycle: FindingLifecycle,
    #[serde(default = "confirmed_verdict")]
    pub verdict: Verdict,
    pub headline: String,
    pub rule: String,
    pub entities: Vec<String>,
    pub evidence: EvidenceTable,
    pub metrics: BTreeMap<String, String>,
    pub interpretation: Option<ComposedText>,
    pub why_benign: Vec<String>,
    pub weakest_link_confidence: f32,
}

fn confirmed_verdict() -> Verdict {
    Verdict::Confirmed
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[ts(export)]
pub struct Coverage {
    pub total: u32,
    pub confirmed: u32,
    pub contradicted: u32,
    pub unsupported: u32,
    pub not_checked: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[ts(export)]
pub struct RunFingerprint {
    pub index_snapshot: String,
    pub model: Option<String>,
    pub served_provider: Option<String>,
    pub provider_tier: Option<String>,
    pub prompts_version: u32,
    pub adapters: BTreeMap<String, String>,
    #[ts(type = "string")]
    pub backend_as_of: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ThreadKind {
    Surveillance,
    Terminal,
    View,
    Review,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[ts(export)]
pub struct ThreadSummary {
    pub id: Uuid,
    pub title: String,
    pub kind: ThreadKind,
    pub pinned: bool,
    pub scope: String,
    pub period: Option<String>,
    #[ts(type = "string")]
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ThreadMessageRole {
    User,
    Assistant,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ThreadMessage {
    pub id: Uuid,
    pub thread_id: Uuid,
    pub role: ThreadMessageRole,
    pub content: String,
    #[serde(default)]
    pub grounding: Option<GroundedAnswer>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub response_context: Option<ResponseContext>,
    #[serde(default)]
    pub follow_ups: Vec<FollowUp>,
    #[serde(default)]
    pub via_follow_up: bool,
    #[ts(type = "string")]
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ConversationTurn {
    pub user: ThreadMessage,
    pub assistant: ThreadMessage,
    pub source_count: usize,
    pub data_freshness: Vec<DataFreshness>,
    pub warning: Option<String>,
    pub grounding: Option<GroundedAnswer>,
    pub artifacts: Vec<ArtifactSummary>,
    pub follow_ups: Vec<FollowUp>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DataFreshness {
    pub company_name: String,
    pub cache_available: bool,
    pub checked_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct NewThreadInput {
    pub title: String,
    pub kind: ThreadKind,
    pub scope: String,
    pub period: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verdicts_remain_distinct() {
        let values = [
            Verdict::Confirmed,
            Verdict::Contradicted,
            Verdict::Unsupported,
            Verdict::NotChecked,
        ];
        let encoded: Vec<String> = values
            .iter()
            .map(|value| serde_json::to_string(value).unwrap())
            .collect();
        assert_eq!(
            encoded,
            [
                "\"confirmed\"",
                "\"contradicted\"",
                "\"unsupported\"",
                "\"not_checked\""
            ]
        );
    }

    #[test]
    fn composed_text_rejects_figures() {
        assert!(ComposedText::new("Dependency increased materially.").is_ok());
        assert!(ComposedText::new("The exact difference is {V10}.").is_ok());
        assert_eq!(
            ComposedText::new("Dependency increased by 14%.").unwrap_err(),
            ComposedTextError::NumericLiteral
        );
        assert!(serde_json::from_str::<ComposedText>("\"Revenue rose 14%.\"").is_err());
    }

    #[test]
    fn composed_text_numeric_rejection_under_seeded_unicode_fuzz() {
        let alphabets = ['0', '٠', '۰', '०', '০', '０'];
        let boundaries = [" ", "\n", "\t", "—", "(", ":", "\u{200b}"];
        let mut state = 0x51a7_23f9_u64;
        for _ in 0..512 {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            let zero = alphabets[(state as usize >> 8) % alphabets.len()] as u32;
            let digit = char::from_u32(zero + (state % 10) as u32).unwrap();
            let boundary = boundaries[(state as usize >> 16) % boundaries.len()];
            let text = format!("ملاحظة{boundary}+{digit}.{digit}%{boundary}পরিবর্তন");
            assert!(
                ComposedText::new(&text).is_err(),
                "accepted figure: {text:?}"
            );
            assert!(
                serde_json::from_str::<ComposedText>(&serde_json::to_string(&text).unwrap())
                    .is_err()
            );
        }
    }

    #[test]
    fn canonical_periods_have_a_total_order() {
        assert!(canonical_period_ordinal("FY2023") < canonical_period_ordinal("FY2024"));
        assert!(canonical_period_ordinal("Q1 2024") < canonical_period_ordinal("Q4 2024"));
        assert_eq!(
            canonical_period_ordinal("2024 H1"),
            canonical_period_ordinal("H1/2024")
        );
        assert_eq!(canonical_period_ordinal("TTM"), None);
    }
}
