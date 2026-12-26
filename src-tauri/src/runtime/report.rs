#[cfg(test)]
use std::io::Cursor;

#[cfg(test)]
use docx_rs::{Docx, Hyperlink, HyperlinkType, Paragraph, Run};
#[cfg(test)]
use printpdf::{
    Actions, ColorArray, LinkAnnotation, Mm, Op, ParsedFont, PdfDocument, PdfFontHandle, PdfPage,
    PdfSaveOptions, Point, Pt, Rect, TextItem,
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;
#[cfg(test)]
use url::Url;
use uuid::Uuid;

use crate::{
    contracts::{BlindSpot, DataGap, EvidenceRow, Finding, SkillDataset},
    index::database::{Database, DatabaseError},
    skills::render,
};

use super::{
    findings::{self, FindingStoreError},
    receipt::{self, ReceiptActor, VerificationReceipt},
    run::{self, PersistedRun, RunError, RunStepKind, StepStatus},
    surveillance,
    tools::{AgentRole, DocumentBlock, DocumentBuilder, ToolCall, ToolError},
    workbook::{self, WorkbookError},
};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ReportExport {
    pub title: String,
    pub docx: Vec<u8>,
    pub pdf: Vec<u8>,
    pub workbook: Vec<u8>,
    pub receipt: VerificationReceipt,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SavedReport {
    pub directory: String,
    pub files: Vec<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum ReportError {
    #[error(transparent)]
    Database(#[from] DatabaseError),
    #[error(transparent)]
    Run(#[from] RunError),
    #[error(transparent)]
    Findings(#[from] FindingStoreError),
    #[error(transparent)]
    Workbook(#[from] WorkbookError),
    #[error(transparent)]
    Tool(#[from] ToolError),
    #[error("report generation failed: {0}")]
    Render(String),
    #[error("report cannot be exported until review is complete")]
    ReviewIncomplete,
    #[error("report title must be 1-160 single-line characters")]
    InvalidTitle,
}

pub fn export_for_run(
    database: &Database,
    run_id: Uuid,
    title: &str,
    actor: ReceiptActor,
) -> Result<ReportExport, ReportError> {
    let export = build_for_run(database, run_id, title, actor)?;
    mark_exported(database, run_id, &export)?;
    Ok(export)
}

pub fn build_for_run(
    database: &Database,
    run_id: Uuid,
    title: &str,
    actor: ReceiptActor,
) -> Result<ReportExport, ReportError> {
    let title = title.trim();
    if title.is_empty() || title.len() > 160 || title.contains(['\0', '\r', '\n']) {
        return Err(ReportError::InvalidTitle);
    }
    let persisted = run::get(database, run_id)?.ok_or(RunError::NotFound)?;
    crate::models::export::require_resolved(database, &persisted.scope)
        .map_err(ReportError::Render)?;
    let review_complete = persisted
        .steps
        .iter()
        .any(|step| step.kind == RunStepKind::Review && step.status == StepStatus::Completed);
    if !review_complete {
        return Err(ReportError::ReviewIncomplete);
    }
    let export_step = persisted
        .steps
        .iter()
        .find(|step| step.kind == RunStepKind::Export)
        .ok_or(RunError::NotFound)?;
    if !matches!(
        export_step.status,
        StepStatus::Queued | StepStatus::Completed
    ) {
        return Err(ReportError::ReviewIncomplete);
    }

    if let Some(value) = super::run_integrity::completed(&persisted, RunStepKind::Reconcile) {
        let snapshot: super::run_integrity::ReconcileOutput = serde_json::from_value(value.clone())
            .map_err(|e| ReportError::Render(e.to_string()))?;
        if let Some(reason) = snapshot.export_block_reason {
            return Err(ReportError::Render(format!(
                "{reason} Rerun after resolving."
            )));
        }
        if snapshot
            .checks
            .currency_reviews
            .iter()
            .any(crate::models::currency_review::is_blocking)
        {
            return Err(ReportError::Render("Run snapshot contains unresolved currency comparisons. Resolve them and run again before exporting.".into()));
        }
        let unresolved: Vec<_> = snapshot
            .checks
            .facts
            .iter()
            .filter(|f| f.method == crate::contracts::ResolutionMethod::Unresolved)
            .map(|f| format!("{} / {} / {}", f.entity_id, f.model_id, f.period))
            .collect();
        if !unresolved.is_empty() {
            return Err(ReportError::Render(format!(
                "Run snapshot contains unresolved facts: {}. Resolve them and run again before exporting.",
                unresolved.join("; ")
            )));
        }
    }
    let findings = findings::list_for_run(database, run_id)?;
    let blind_spots = surveillance::summary(&persisted)
        .map(|summary| summary.blind_spots)
        .unwrap_or_default();
    let dataset = report_dataset(&persisted, &findings, &blind_spots)?;
    let docx = render::docx::render(title, &dataset).map_err(ReportError::Render)?;
    let mut pdf = render::pdf::render(title, &dataset).map_err(ReportError::Render)?;
    let workbook = render::xlsx::render(title, &dataset).map_err(ReportError::Render)?;
    let gaps = coverage_gap_count(&persisted);
    let mut receipt = receipt::project_findings_at(
        run_id,
        title,
        &[],
        actor,
        persisted.fingerprint.clone(),
        &findings,
        gaps,
        persisted.created_at,
    );
    receipt::enrich_for_run(database, &persisted, &findings, &mut receipt, gaps)
        .map_err(ReportError::Render)?;
    receipt::seal_pdf(&mut receipt, &mut pdf)
        .map_err(|error| ReportError::Render(error.to_string()))?;

    Ok(ReportExport {
        title: title.into(),
        docx,
        pdf,
        workbook,
        receipt,
    })
}

pub fn mark_exported(
    database: &Database,
    run_id: Uuid,
    export: &ReportExport,
) -> Result<(), ReportError> {
    let persisted = run::get(database, run_id)?.ok_or(RunError::NotFound)?;
    let export_step = persisted
        .steps
        .iter()
        .find(|step| step.kind == RunStepKind::Export)
        .ok_or(RunError::NotFound)?;
    if export_step.status == StepStatus::Completed {
        return Ok(());
    }
    if export_step.status != StepStatus::Queued {
        return Err(ReportError::ReviewIncomplete);
    }
    run::start_step(database, export_step.id)?;
    run::complete_step(
        database,
        export_step.id,
        &serde_json::json!({
            "docxBytes": export.docx.len(),
            "pdfBytes": export.pdf.len(),
            "workbookBytes": export.workbook.len(),
            "receiptVersion": export.receipt.receipt_version,
            "receiptDocumentHash": export.receipt.document.content_hash,
        }),
    )?;
    Ok(())
}

fn report_dataset(
    run: &PersistedRun,
    findings: &[Finding],
    blind_spots: &[BlindSpot],
) -> Result<SkillDataset, ToolError> {
    let mut calls = vec![ToolCall::EmitSection {
        heading: "Coverage".into(),
    }];
    calls.extend(
        blind_spots
            .iter()
            .cloned()
            .map(|blind_spot| ToolCall::EmitBlindSpot { blind_spot }),
    );
    calls.push(ToolCall::EmitSection {
        heading: "Findings".into(),
    });
    for finding in findings {
        let rows = std::iter::once(&finding.evidence.first)
            .chain(finding.evidence.rest.iter())
            .map(|row| evidence_row_text(row, &finding.evidence.columns))
            .collect();
        calls.push(ToolCall::EmitFinding {
            finding: Box::new(finding.clone()),
        });
        calls.push(ToolCall::BuildEvidenceTable {
            rows,
            columns: finding.evidence.columns.clone(),
        });
    }
    let mut document = DocumentBuilder::default();
    document.apply_model_response(AgentRole::Composer, "", calls)?;
    let audited_findings = document
        .blocks()
        .iter()
        .filter_map(|block| match block {
            DocumentBlock::Finding(finding) => Some(finding.clone()),
            _ => None,
        })
        .collect::<Vec<_>>();
    let audited_blind_spots = document
        .blocks()
        .iter()
        .filter_map(|block| match block {
            DocumentBlock::BlindSpot(blind_spot) => Some(blind_spot.clone()),
            _ => None,
        })
        .collect::<Vec<_>>();
    let mut dataset = workbook::findings_dataset(&audited_findings);
    dataset.methodology = format!(
        "Formal audited run report assembled through the role-gated document tool contract. Scope: {}. Snapshot: {}. {}",
        run.scope, run.fingerprint.index_snapshot, dataset.methodology
    );
    if let Some(value) = super::run_integrity::completed(run, RunStepKind::Reconcile)
        && let Ok(snapshot) =
            serde_json::from_value::<super::run_integrity::ReconcileOutput>(value.clone())
    {
        for review in &snapshot.checks.currency_reviews {
            dataset.methodology.push_str(&format!(
                " Currency reconciliation: {} / {} / {}. Evidence binding: {}. Status: {:?}. Selected claim: {}. Actor: {}. At: {}. Reason: {}.",
                review.entity_id,
                review.model_id,
                review.period,
                review.id,
                review.status,
                review.resolved_claim_id.as_deref().unwrap_or("none"),
                review.decided_by.as_deref().unwrap_or("automatic comparison"),
                review
                    .decided_at
                    .map(|time| time.to_rfc3339())
                    .unwrap_or_else(|| "none".into()),
                review.decision_reason.as_deref().unwrap_or(&review.reason),
            ));
            if let Some(comparison) = &review.currency_comparison {
                for claim in [&comparison.left, &comparison.right] {
                    dataset.methodology.push_str(&format!(
                        " Original claim {}: {} / {:?}; {} {}; unit {}; scale {}; as of {}.",
                        claim.id,
                        claim.source_id,
                        claim.authority,
                        claim.value,
                        claim.currency,
                        claim.unit.as_deref().unwrap_or("unspecified"),
                        claim
                            .scale
                            .map(|scale| scale.to_string())
                            .unwrap_or_else(|| "unspecified".into()),
                        claim.record_as_of.to_rfc3339(),
                    ));
                }
                if let Some(projection) = &comparison.projection {
                    dataset.methodology.push_str(&format!(
                        " {:?}; left {} EUR; right {} EUR; delta (left minus right) {} EUR; {}.",
                        projection.verdict,
                        projection.left_eur,
                        projection.right_eur,
                        projection.delta,
                        projection.methodology,
                    ));
                    for citation in &projection.citations {
                        dataset.methodology.push_str(&format!(
                            " Currency evidence: {}; record {}; page {}; as of {}.",
                            citation.document_id,
                            citation.backend_record_id,
                            citation.page,
                            citation.record_as_of.to_rfc3339(),
                        ));
                    }
                }
            }
        }
    }
    dataset
        .gaps
        .extend(audited_blind_spots.iter().map(|blind_spot| DataGap {
            key: format!("blind_spot:{}", blind_spot.detector),
            reason: format!(
                "{} (affected: {})",
                blind_spot.reason,
                blind_spot.affected_entities.join(", ")
            ),
        }));
    Ok(dataset)
}

fn evidence_row_text(row: &EvidenceRow, columns: &[String]) -> String {
    let values = columns
        .iter()
        .map(|column| {
            let value = row
                .cells
                .get(column)
                .map(|cell| cell.value.as_str())
                .unwrap_or("—");
            format!("{column}: {value}")
        })
        .collect::<Vec<_>>()
        .join(" · ");
    format!("{} — {values}", row.id)
}

#[cfg(test)]
#[derive(Debug, Clone)]
struct ReportLine {
    text: String,
    style: LineStyle,
    link: Option<String>,
}

#[cfg(test)]
#[derive(Debug, Clone, Copy)]
enum LineStyle {
    Heading,
    Subheading,
    Body,
    Muted,
}

#[cfg(test)]
fn report_lines(
    run: &PersistedRun,
    findings: &[Finding],
    blind_spots: &[BlindSpot],
) -> Vec<ReportLine> {
    let mut lines = vec![
        line(LineStyle::Body, format!("Scope: {}", run.scope)),
        line(LineStyle::Muted, format!("Run: {}", run.id)),
        line(
            LineStyle::Muted,
            format!("Snapshot: {}", run.fingerprint.index_snapshot),
        ),
        line(LineStyle::Subheading, "Coverage"),
        line(
            LineStyle::Body,
            format!(
                "Portfolio entities: {} | Indexed entities: {} | Missing filings: {} | Unresolved aliases: {}",
                coverage_value(run, "totalEntities"),
                coverage_value(run, "indexedEntities"),
                coverage_value(run, "missingFilings"),
                coverage_value(run, "unresolvedAliases"),
            ),
        ),
        line(LineStyle::Subheading, "Blind spots"),
    ];
    if blind_spots.is_empty() {
        lines.push(line(
            LineStyle::Muted,
            "No detector-reported blind spots. This is scoped to the indexed evidence, not an assurance of completeness.",
        ));
    } else {
        for blind_spot in blind_spots {
            lines.push(line(
                LineStyle::Body,
                format!(
                    "{}: {} (affected: {})",
                    blind_spot.detector,
                    blind_spot.reason,
                    blind_spot.affected_entities.join(", ")
                ),
            ));
        }
    }
    lines.push(line(LineStyle::Subheading, "Integrity checks"));
    match super::run_integrity::saved_check(run) {
        Ok(Some(checked)) => {
            let counts = crate::checks::engine::coverage(&checked.outcome.results);
            lines.push(line(LineStyle::Body, format!("Suite: {} / version 1 | Confirmed: {} | Contradicted: {} | Unsupported: {} | Not checked: {}",
                checked.suite_id, counts.confirmed, counts.contradicted, counts.unsupported, counts.not_checked)));
            lines.push(line(
                LineStyle::Muted,
                format!(
                    "Check snapshot: {} | As of: {}",
                    checked.snapshot_fingerprint, checked.as_of
                ),
            ));
        }
        _ => lines.push(line(
            LineStyle::Body,
            "Not checked: this stored run has no integrity suite execution.",
        )),
    }
    if let Some(value) = super::run_integrity::completed(run, RunStepKind::Reconcile) {
        if let Ok(snapshot) =
            serde_json::from_value::<super::run_integrity::ReconcileOutput>(value.clone())
        {
            for review in &snapshot.checks.currency_reviews {
                lines.push(line(
                    LineStyle::Subheading,
                    format!(
                        "Currency reconciliation: {} / {} / {}",
                        review.entity_id, review.model_id, review.period
                    ),
                ));
                lines.push(line(LineStyle::Muted,format!("Evidence binding: {} | Status: {:?} | Selected claim: {} | Actor: {} | At: {} | Reason: {}",review.id,review.status,review.resolved_claim_id.as_deref().unwrap_or("none"),review.decided_by.as_deref().unwrap_or("automatic comparison"),review.decided_at.map(|t|t.to_rfc3339()).unwrap_or_else(||"none".into()),review.decision_reason.as_deref().unwrap_or(&review.reason))));
                if let Some(comparison) = &review.currency_comparison {
                    for claim in [&comparison.left, &comparison.right] {
                        lines.push(line(LineStyle::Body,format!("Original claim {}: {} / {:?} | {} {} | Unit: {} | Scale: {} | As of: {}",claim.id,claim.source_id,claim.authority,claim.value,claim.currency,claim.unit.as_deref().unwrap_or("unspecified"),claim.scale.map(|s|s.to_string()).unwrap_or_else(||"unspecified".into()),claim.record_as_of.to_rfc3339())));
                    }
                    if let Some(projection) = &comparison.projection {
                        lines.push(line(LineStyle::Body,format!("{:?} | Left: {} EUR | Right: {} EUR | Delta (left minus right): {} EUR | {}",projection.verdict,projection.left_eur,projection.right_eur,projection.delta,projection.methodology)));
                        for citation in &projection.citations {
                            lines.push(ReportLine {
                                text: format!(
                                    "Currency evidence: {} | record {} | page {} | as of {}",
                                    citation.document_id,
                                    citation.backend_record_id,
                                    citation.page,
                                    citation.record_as_of.to_rfc3339()
                                ),
                                style: LineStyle::Muted,
                                link: Some(evidence_link(citation)),
                            });
                        }
                    } else {
                        lines.push(line(
                            LineStyle::Body,
                            format!(
                                "Not checked: {}",
                                comparison
                                    .not_checked_reason
                                    .as_deref()
                                    .unwrap_or(&review.reason)
                            ),
                        ));
                    }
                }
            }
            for fact in snapshot
                .checks
                .facts
                .iter()
                .filter(|f| f.decided_by.is_some())
            {
                let reason = fact
                    .disagreement
                    .as_ref()
                    .and_then(|d| d.decision_reason.as_deref())
                    .unwrap_or("Reason unavailable");
                lines.push(line(
                    LineStyle::Body,
                    format!(
                        "Analyst decision: {} / {} / {} | Actor: {} | At: {} | {}",
                        fact.entity_id,
                        fact.model_id,
                        fact.period,
                        fact.decided_by.as_deref().unwrap_or("unavailable"),
                        fact.decided_at
                            .map(|t| t.to_rfc3339())
                            .unwrap_or_else(|| "unavailable".into()),
                        reason
                    ),
                ));
            }
        }
    }
    lines.push(line(LineStyle::Subheading, "Findings"));
    if findings.is_empty() {
        lines.push(line(
            LineStyle::Muted,
            "No findings were produced for this scope and snapshot. This is not a clean-bill-of-health conclusion.",
        ));
    }
    for (index, finding) in findings.iter().enumerate() {
        lines.push(line(
            LineStyle::Heading,
            format!(
                "{}. {} [{} / {}]",
                index + 1,
                finding.headline,
                severity_text(finding.severity),
                lifecycle_text(finding.lifecycle),
            ),
        ));
        lines.push(line(
            LineStyle::Body,
            format!(
                "Detector: {} | Entities: {}",
                finding.detector,
                finding.entities.join(", ")
            ),
        ));
        lines.push(line(LineStyle::Body, format!("Rule: {}", finding.rule)));
        for (name, value) in &finding.metrics {
            lines.push(line(LineStyle::Body, format!("Metric {name}: {value}")));
        }
        match &finding.interpretation {
            Some(interpretation) => lines.push(line(
                LineStyle::Body,
                format!("Optional interpretation: {}", interpretation.as_str()),
            )),
            None => lines.push(line(
                LineStyle::Muted,
                "Optional interpretation unavailable; deterministic evidence is complete.",
            )),
        }
        for row in finding.evidence.rows() {
            for (column, cell) in &row.cells {
                lines.push(line(
                    LineStyle::Body,
                    format!(
                        "Evidence {} / {}: {} [{}]",
                        row.id,
                        column,
                        cell.value,
                        provenance_text(cell.provenance),
                    ),
                ));
            }
            let citation = &row.citation;
            let link = evidence_link(citation);
            lines.push(ReportLine {
                text: format!(
                    "Open source: {} | record {} | page {} | bbox {},{},{},{} | as of {}",
                    citation.document_id,
                    citation.backend_record_id,
                    citation.page,
                    citation.bbox.x1,
                    citation.bbox.y1,
                    citation.bbox.x2,
                    citation.bbox.y2,
                    citation.record_as_of.to_rfc3339(),
                ),
                style: LineStyle::Muted,
                link: Some(link),
            });
        }
    }
    lines
}

#[cfg(test)]
fn line(style: LineStyle, text: impl Into<String>) -> ReportLine {
    ReportLine {
        text: text.into(),
        style,
        link: None,
    }
}

#[cfg(test)]
fn render_docx(title: &str, lines: &[ReportLine]) -> Result<Vec<u8>, ReportError> {
    let mut document = Docx::new()
        .add_paragraph(Paragraph::new().add_run(Run::new().add_text(title).size(36).bold()));
    for item in lines {
        let run = match item.style {
            LineStyle::Heading => Run::new().add_text(&item.text).size(28).bold(),
            LineStyle::Subheading => Run::new().add_text(&item.text).size(26).bold(),
            LineStyle::Body => Run::new().add_text(&item.text).size(20),
            LineStyle::Muted => Run::new().add_text(&item.text).size(18).color("6B7280"),
        };
        let paragraph = if let Some(target) = &item.link {
            Paragraph::new().add_hyperlink(
                Hyperlink::new(target, HyperlinkType::External).add_run(run.color("168AAD")),
            )
        } else {
            Paragraph::new().add_run(run)
        };
        document = document.add_paragraph(paragraph);
    }
    let mut bytes = Cursor::new(Vec::new());
    document
        .build()
        .pack(&mut bytes)
        .map_err(|error| ReportError::Render(error.to_string()))?;
    Ok(bytes.into_inner())
}

#[cfg(test)]
fn render_pdf(title: &str, lines: &[ReportLine]) -> Result<Vec<u8>, ReportError> {
    const REPORT_FONT: &[u8] = include_bytes!("../../assets/fonts/IBMPlexSansArabic-Regular.ttf");
    let mut document = PdfDocument::new(title);
    let font = ParsedFont::from_bytes(REPORT_FONT, 0, &mut Vec::new())
        .ok_or_else(|| ReportError::Render("bundled report font could not be parsed".into()))?;
    let font = PdfFontHandle::External(document.add_font(&font));
    let mut writer = PdfReportWriter::new(font);
    writer.push(title, LineStyle::Heading, None);
    for item in lines {
        for wrapped in wrap_text(&item.text, 96) {
            writer.push(&wrapped, item.style, item.link.as_deref());
        }
    }
    let pages = writer.finish();
    document.with_pages(pages);
    let mut warnings = Vec::new();
    let bytes = document.save(&PdfSaveOptions::default(), &mut warnings);
    if !bytes.starts_with(b"%PDF-") {
        return Err(ReportError::Render(
            "PDF serializer returned invalid bytes".into(),
        ));
    }
    Ok(bytes)
}

#[cfg(test)]
struct PdfReportWriter {
    pages: Vec<PdfPage>,
    ops: Vec<Op>,
    y_mm: f32,
    font: PdfFontHandle,
}

#[cfg(test)]
impl PdfReportWriter {
    fn new(font: PdfFontHandle) -> Self {
        Self {
            pages: Vec::new(),
            ops: Vec::new(),
            y_mm: 280.0,
            font,
        }
    }

    fn push(&mut self, text: &str, style: LineStyle, link: Option<&str>) {
        let (size, spacing) = match style {
            LineStyle::Heading => (15.0, 9.0),
            LineStyle::Subheading => (13.0, 8.0),
            LineStyle::Body => (9.0, 5.8),
            LineStyle::Muted => (8.0, 5.2),
        };
        if self.y_mm < 18.0 {
            self.flush_page();
        }
        self.ops.extend([
            Op::StartTextSection,
            Op::SetTextCursor {
                pos: Point::new(Mm(18.0), Mm(self.y_mm)),
            },
            Op::SetFont {
                font: self.font.clone(),
                size: Pt(size),
            },
            Op::ShowText {
                items: vec![TextItem::Text(text.to_owned())],
            },
            Op::EndTextSection,
        ]);
        if let Some(target) = link {
            self.ops.push(Op::LinkAnnotation {
                link: LinkAnnotation::new(
                    Rect::from_xywh(
                        Mm(18.0).into(),
                        Mm(self.y_mm - 1.0).into(),
                        Mm(174.0).into(),
                        Mm(spacing).into(),
                    ),
                    Actions::uri(target.to_owned()),
                    None,
                    Some(ColorArray::Transparent),
                    None,
                ),
            });
        }
        self.y_mm -= spacing;
    }

    fn flush_page(&mut self) {
        if !self.ops.is_empty() {
            self.pages.push(PdfPage::new(
                Mm(210.0),
                Mm(297.0),
                std::mem::take(&mut self.ops),
            ));
        }
        self.y_mm = 280.0;
    }

    fn finish(mut self) -> Vec<PdfPage> {
        self.flush_page();
        self.pages
    }
}

#[cfg(test)]
fn wrap_text(value: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in value.split_whitespace() {
        let next_length =
            current.chars().count() + usize::from(!current.is_empty()) + word.chars().count();
        if next_length > width && !current.is_empty() {
            lines.push(std::mem::take(&mut current));
        }
        if !current.is_empty() {
            current.push(' ');
        }
        current.push_str(word);
    }
    if !current.is_empty() {
        lines.push(current);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

#[cfg(test)]
fn evidence_link(citation: &crate::contracts::Citation) -> String {
    let mut url = Url::parse(crate::brand::EVIDENCE_URL).expect("static deep-link URL is valid");
    url.query_pairs_mut()
        .append_pair("documentId", &citation.document_id)
        .append_pair("recordId", &citation.backend_record_id)
        .append_pair("page", &citation.page.to_string())
        .append_pair("x1", &citation.bbox.x1.to_string())
        .append_pair("y1", &citation.bbox.y1.to_string())
        .append_pair("x2", &citation.bbox.x2.to_string())
        .append_pair("y2", &citation.bbox.y2.to_string());
    url.into()
}

#[cfg(test)]
fn coverage_value(run: &PersistedRun, key: &str) -> String {
    run.coverage
        .get(key)
        .map(|value| match value {
            serde_json::Value::String(value) => value.clone(),
            other => other.to_string(),
        })
        .unwrap_or_else(|| "not checked".into())
}

fn coverage_gap_count(run: &PersistedRun) -> u32 {
    let preflight: u32 = ["missingFilings", "unresolvedAliases"]
        .iter()
        .filter_map(|key| run.coverage.get(*key)?.as_u64())
        .sum::<u64>()
        .try_into()
        .unwrap_or(u32::MAX);
    let gaps = surveillance::summary(run)
        .map(|s| s.blind_spots.len() as u32)
        .unwrap_or(0);
    preflight.saturating_add(gaps)
}

#[cfg(test)]
fn severity_text(value: crate::contracts::Severity) -> &'static str {
    match value {
        crate::contracts::Severity::High => "high",
        crate::contracts::Severity::Medium => "medium",
        crate::contracts::Severity::Low => "low",
    }
}

#[cfg(test)]
fn lifecycle_text(value: crate::contracts::FindingLifecycle) -> &'static str {
    match value {
        crate::contracts::FindingLifecycle::Escalated => "escalated",
        crate::contracts::FindingLifecycle::New => "new",
        crate::contracts::FindingLifecycle::Worsened => "worsened",
        crate::contracts::FindingLifecycle::Resolved => "resolved",
        crate::contracts::FindingLifecycle::Unchanged => "unchanged",
        crate::contracts::FindingLifecycle::Dismissed => "dismissed",
        crate::contracts::FindingLifecycle::ChangedAfterDismissal => "changed after dismissal",
    }
}

#[cfg(test)]
fn provenance_text(value: crate::contracts::ProvenanceClass) -> &'static str {
    match value {
        crate::contracts::ProvenanceClass::Sourced => "sourced",
        crate::contracts::ProvenanceClass::Analyst => "analyst",
        crate::contracts::ProvenanceClass::Composed => "composed",
        crate::contracts::ProvenanceClass::Derived => "derived",
    }
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeMap, io::Read};

    use chrono::Utc;

    use crate::contracts::{
        BBox, Citation, EvidenceRow, EvidenceTable, EvidenceValue, FindingLifecycle,
        ProvenanceClass, RunFingerprint, Severity,
    };

    use super::*;

    fn finding() -> Finding {
        let citation = Citation {
            document_id: "filing/acme 2025".into(),
            backend_record_id: "record-7".into(),
            page: 12,
            bbox: BBox {
                x1: 10.0,
                y1: 20.0,
                x2: 30.0,
                y2: 40.0,
            },
            record_as_of: Utc::now(),
        };
        Finding {
            id: Uuid::new_v4(),
            fingerprint: "sha256:finding".into(),
            detector: "earnings_quality".into(),
            severity: Severity::Medium,
            lifecycle: FindingLifecycle::New,
            verdict: crate::contracts::Verdict::Confirmed,
            headline: "Cash conversion diverged".into(),
            rule: "Three periods diverged".into(),
            entities: vec!["acme".into()],
            evidence: EvidenceTable {
                columns: vec!["Value".into()],
                first: EvidenceRow {
                    id: "row-1".into(),
                    cells: BTreeMap::from([(
                        "Value".into(),
                        EvidenceValue {
                            value: "88,400,000".into(),
                            provenance: ProvenanceClass::Sourced,
                            citation: citation.clone(),
                        },
                    )]),
                    citation,
                },
                rest: Vec::new(),
                methodology: "method".into(),
                as_of: Utc::now(),
            },
            metrics: BTreeMap::from([("ratio".into(), "1.42".into())]),
            interpretation: None,
            why_benign: Vec::new(),
            weakest_link_confidence: 1.0,
        }
    }

    fn run_record() -> PersistedRun {
        PersistedRun {
            id: Uuid::new_v4(),
            thread_id: None,
            status: crate::runtime::run::RunStatus::Running,
            scope: "Portfolio".into(),
            fingerprint: RunFingerprint {
                index_snapshot: "sha256:index".into(),
                model: None,
                served_provider: None,
                provider_tier: None,
                prompts_version: 1,
                adapters: BTreeMap::new(),
                backend_as_of: Utc::now(),
            },
            coverage: serde_json::json!({
                "totalEntities": 1,
                "indexedEntities": 1,
                "missingFilings": 0,
                "unresolvedAliases": 0,
            }),
            partial: false,
            created_at: Utc::now(),
            completed_at: None,
            steps: Vec::new(),
        }
    }

    #[test]
    fn evidence_rows_render_values_instead_of_rust_debug_output() {
        let finding = finding();
        assert_eq!(
            evidence_row_text(&finding.evidence.first, &finding.evidence.columns),
            "row-1 — Value: 88,400,000"
        );
    }

    #[test]
    fn deterministic_report_is_complete_without_optional_interpretation() {
        let lines = report_lines(&run_record(), &[finding()], &[]);
        let text = lines
            .iter()
            .map(|line| line.text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(text.contains("88,400,000"));
        assert!(text.contains("Optional interpretation unavailable"));
        assert!(text.contains("No detector-reported blind spots"));
        assert!(text.contains("page 12"));
    }

    #[test]
    fn docx_and_pdf_include_live_evidence_links() {
        let lines = report_lines(&run_record(), &[finding()], &[]);
        let docx = render_docx("Portfolio report", &lines).unwrap();
        let pdf = render_pdf("Portfolio report", &lines).unwrap();
        assert!(docx.starts_with(b"PK"));
        assert!(pdf.starts_with(b"%PDF-"));

        let mut archive = zip::ZipArchive::new(Cursor::new(docx)).unwrap();
        let mut relationships = String::new();
        archive
            .by_name("word/_rels/document.xml.rels")
            .unwrap()
            .read_to_string(&mut relationships)
            .unwrap();
        assert!(relationships.contains(concat!(crate::brand::product_id!(), "://evidence?")));
        assert!(
            pdf.windows(concat!(crate::brand::product_id!(), "://evidence?").as_bytes().len())
                .any(|window| window == concat!(crate::brand::product_id!(), "://evidence?").as_bytes())
        );
    }
}
