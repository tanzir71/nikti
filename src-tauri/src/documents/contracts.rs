use chrono::{DateTime, TimeZone, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::contracts::{
    CellValue, ChartSpec, DataGap, DatasetColumn, DocumentOptions, DocumentTemplateId,
    FollowUpAction, Severity, SkillDataset,
};

use super::{
    insights::Insight,
    realise::{RealisedSentence, RealisedSlot},
};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComposedDocument {
    pub template: DocumentTemplateId,
    pub options: DocumentOptions,
    pub masthead: Masthead,
    pub key_figures: Vec<KeyFigure>,
    pub verification: VerificationSummary,
    pub sections: Vec<DocSection>,
    pub figures: Vec<FigureRef>,
    pub tables: Vec<TableRef>,
    pub findings: Vec<FindingLine>,
    #[serde(default)]
    pub insights: Vec<Insight>,
    pub slots: Vec<SlotRecord>,
    pub job_id: Option<Uuid>,
    pub sources: Vec<SourceEntry>,
    pub gaps: Vec<GapEntry>,
    pub method: String,
    pub composition_notes: Vec<String>,
    pub fingerprint: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentArtifactInfo {
    pub artifact_id: Uuid,
    pub job_id: Option<Uuid>,
    pub template: DocumentTemplateId,
    pub options: DocumentOptions,
    pub version: u32,
    pub fingerprint: String,
    pub citation_count: u32,
    pub claims_dropped: u32,
    pub open_questions: u32,
    pub page_count: Option<u32>,
    pub composition_notes: Vec<String>,
    pub sections: Vec<DocumentSectionInfo>,
    pub versions: Vec<DocumentVersionInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentSectionInfo {
    pub number: String,
    pub id: String,
    pub title: String,
    pub state: SectionState,
    pub origin: SlotOrigin,
    pub enrichable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentVersionInfo {
    pub artifact_id: Uuid,
    pub parent_artifact_id: Option<Uuid>,
    pub version: u32,
    pub template: String,
    pub kind: crate::contracts::ArtifactKind,
    pub fingerprint: String,
    pub values_changed: u32,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentParagraphChange {
    pub slot_id: String,
    pub section: String,
    pub before: String,
    pub after: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentParagraphDiff {
    pub from_artifact_id: Uuid,
    pub to_artifact_id: Uuid,
    pub values_changed: u32,
    pub changes: Vec<DocumentParagraphChange>,
}

impl ComposedDocument {
    /// Compatibility view for renderers that have not yet moved to the
    /// composed block tree. It deliberately excludes `composition_notes`.
    pub fn as_dataset(&self) -> SkillDataset {
        let mut charts = Vec::new();
        let mut candidate_tables = Vec::new();
        collect_renderables(&self.sections, &mut charts, &mut candidate_tables);
        let table = candidate_tables
            .iter()
            .find(|table| table.id != "sources" && table.id != "data-gaps")
            .copied();
        let (columns, rows) = table.map_or_else(
            || (Vec::new(), Vec::new()),
            |table| {
                (
                    table
                        .columns
                        .iter()
                        .enumerate()
                        .map(|(index, column)| DatasetColumn {
                            id: format!("column_{}", index + 1),
                            label: column.label.clone(),
                            unit: None,
                        })
                        .collect(),
                    table
                        .rows
                        .iter()
                        .map(|row| row.cells.iter().map(|runs| cell_value(runs)).collect())
                        .collect(),
                )
            },
        );
        SkillDataset {
            columns,
            rows,
            provenance: Vec::new(),
            gaps: self
                .gaps
                .iter()
                .map(|gap| DataGap {
                    key: gap.item.clone(),
                    reason: gap.reason.clone(),
                })
                .collect(),
            charts,
            computed_at: self
                .sources
                .iter()
                .map(|source| source.retrieved_at)
                .max()
                .unwrap_or_else(|| {
                    Utc.timestamp_opt(0, 0)
                        .single()
                        .expect("Unix epoch is valid")
                }),
            methodology: self.method.clone(),
        }
    }
}

fn collect_renderables<'a>(
    sections: &'a [DocSection],
    charts: &mut Vec<ChartSpec>,
    tables: &mut Vec<&'a DocTable>,
) {
    for section in sections {
        for block in &section.blocks {
            match block {
                DocBlock::Chart(chart) => charts.push(chart.clone()),
                DocBlock::Table(table) => tables.push(table),
                _ => {}
            }
        }
        collect_renderables(&section.children, charts, tables);
    }
}

fn cell_value(runs: &[Run]) -> CellValue {
    if let [Run::Value { exact, .. }] = runs {
        return CellValue::Exact {
            value: exact.clone(),
            card_id: None,
        };
    }
    CellValue::Text {
        value: run_text(runs),
    }
}

pub fn run_text(runs: &[Run]) -> String {
    runs.iter()
        .map(|run| match run {
            Run::Text { text, .. } => text.clone(),
            Run::Cite { number } => format!("[{number}]"),
            Run::Value { exact, cite } => {
                cite.map_or_else(|| exact.clone(), |number| format!("{exact} [{number}]"))
            }
        })
        .collect::<String>()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Masthead {
    pub eyebrow: String,
    pub title: String,
    pub title_ar: Option<String>,
    pub subtitle: String,
    pub meta: Vec<MetaItem>,
    pub status: DocStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MetaItem {
    pub label: String,
    pub value: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DocStatus {
    DraftForAnalystReview,
    Verified,
    Partial,
    Sample,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyFigure {
    pub label: String,
    pub value: String,
    pub unit: Option<String>,
    pub period: Option<String>,
    pub cite: Option<u32>,
    pub status: Option<Severity>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VerificationSummary {
    pub claims_verified: u32,
    pub claims_total: u32,
    pub cards_cited: u32,
    pub cards_total: u32,
    pub claims_dropped: u32,
    pub figures_by_model: u32,
    pub model: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocSection {
    pub number: String,
    pub id: String,
    pub title: String,
    pub state: SectionState,
    pub blocks: Vec<DocBlock>,
    pub children: Vec<DocSection>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SectionState {
    Filled,
    Partial,
    Stub,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FigureRef {
    pub number: String,
    pub title: String,
    pub anchor: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TableRef {
    pub number: String,
    pub title: String,
    pub anchor: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FindingLine {
    pub severity: Severity,
    pub title: String,
    pub runs: Vec<Run>,
    pub section_ref: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SlotRecord {
    pub id: String,
    pub section: String,
    pub purpose: String,
    pub insight_ids: Vec<String>,
    pub origin: SlotOrigin,
    pub rejection_reasons: Vec<String>,
    #[serde(default)]
    pub draft: Option<RealisedSlot>,
    #[serde(default)]
    pub final_slot: Option<RealisedSlot>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlotOrigin {
    Deterministic,
    Enriched,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceEntry {
    pub number: u32,
    pub label: String,
    pub document_title: String,
    pub locator: String,
    pub retrieved_at: DateTime<Utc>,
    pub link: Option<String>,
    pub card_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GapEntry {
    pub item: String,
    pub reason: String,
    pub resolve: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "block",
    content = "content",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum DocBlock {
    Paragraph(Vec<Run>),
    NarrativeSlot {
        slot_id: String,
        sentences: Vec<RealisedSentence>,
    },
    Claims(Vec<ClaimLine>),
    Table(DocTable),
    Chart(ChartSpec),
    Flags(Vec<FlagLine>),
    Callout {
        kind: CalloutKind,
        title: String,
        items: Vec<Vec<Run>>,
    },
    Quote {
        text: String,
        locator: String,
        cite: u32,
    },
    KeyValues(Vec<(String, Vec<Run>)>),
    Scorecard(Vec<ScoreRow>),
    Stub {
        title: String,
        would_contain: String,
        unlock: FollowUpAction,
    },
    PageBreak,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum Run {
    Text { text: String, emphasis: Emphasis },
    Cite { number: u32 },
    Value { exact: String, cite: Option<u32> },
}

impl Run {
    pub fn text(text: impl Into<String>) -> Self {
        Self::Text {
            text: text.into(),
            emphasis: Emphasis::None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Emphasis {
    None,
    Strong,
    Italic,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClaimLine {
    pub runs: Vec<Run>,
    pub card_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocTable {
    pub id: String,
    pub title: String,
    pub columns: Vec<DocColumn>,
    pub rows: Vec<DocRow>,
    pub footnote: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocColumn {
    pub label: String,
    pub kind: DocColumnKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DocColumnKind {
    Text,
    Number,
    Period,
    Source,
    Verdict,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocRow {
    pub cells: Vec<Vec<Run>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FlagLine {
    pub severity: Severity,
    pub runs: Vec<Run>,
    pub cites: Vec<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CalloutKind {
    Note,
    Warning,
    DataGap,
    Verification,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScoreRow {
    pub area: String,
    pub band: ScoreBand,
    pub basis: Vec<Run>,
    pub section_ref: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScoreBand {
    Strong,
    Watch,
    Concern,
    NotAssessed,
}
