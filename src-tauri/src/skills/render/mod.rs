pub mod docx;
pub mod layout;
pub mod pdf;
pub mod png;
pub mod pptx;
pub mod svg;
pub mod theme;
pub mod xlsx;

use crate::contracts::{ArtifactKind, SkillDataset};
use crate::documents::{ComposedDocument, DocBlock, run_text};

pub fn render(kind: ArtifactKind, document: &ComposedDocument) -> Result<Vec<u8>, String> {
    if document.verification.figures_by_model != 0 {
        return Err("Remove model-written numbers before rendering.".into());
    }
    let dataset = document.as_dataset();
    let title = &document.masthead.title;
    match kind {
        ArtifactKind::Docx => docx::render_document(document),
        ArtifactKind::Xlsx => xlsx::render_document(document),
        ArtifactKind::Pdf => pdf::render_document(document),
        ArtifactKind::Png => png::render(&dataset),
        ArtifactKind::Svg => Ok(svg::render(title, &dataset).into_bytes()),
        ArtifactKind::Markdown => Ok(markdown_document(document).into_bytes()),
        ArtifactKind::Pptx => pptx::render_document(document),
    }
}

/// Compatibility entry point for chart previews and legacy runtime exports.
/// Deliverable skill artifacts compose a `ComposedDocument` first.
pub fn render_dataset(
    kind: ArtifactKind,
    title: &str,
    dataset: &SkillDataset,
) -> Result<Vec<u8>, String> {
    match kind {
        ArtifactKind::Docx => docx::render(title, dataset),
        ArtifactKind::Xlsx => xlsx::render(title, dataset),
        ArtifactKind::Pdf => pdf::render(title, dataset),
        ArtifactKind::Png => png::render(dataset),
        ArtifactKind::Svg => Ok(svg::render(title, dataset).into_bytes()),
        ArtifactKind::Markdown => Ok(markdown(title, dataset).into_bytes()),
        ArtifactKind::Pptx => pptx::render(title, dataset),
    }
}

fn markdown_document(document: &ComposedDocument) -> String {
    let mut output = format!(
        "# {}\n\n{}\n\n",
        document.masthead.title, document.masthead.subtitle
    );
    for section in &document.sections {
        output.push_str(&format!("## {} {}\n\n", section.number, section.title));
        for block in &section.blocks {
            markdown_block(&mut output, block);
        }
    }
    output
}

fn markdown_block(output: &mut String, block: &DocBlock) {
    match block {
        DocBlock::Paragraph(runs) => output.push_str(&format!("{}\n\n", run_text(runs))),
        DocBlock::NarrativeSlot { sentences, .. } => {
            for sentence in sentences {
                output.push_str(&sentence.text);
                output.push_str("\n\n");
            }
        }
        DocBlock::Claims(claims) => {
            for claim in claims {
                output.push_str(&format!("- {}\n", run_text(&claim.runs)));
            }
            output.push('\n');
        }
        DocBlock::Table(table) => {
            output.push('|');
            for column in &table.columns {
                output.push_str(&format!(" {} |", escape_markdown(&column.label)));
            }
            output.push_str("\n|");
            for _ in &table.columns {
                output.push_str(" --- |");
            }
            output.push('\n');
            for row in &table.rows {
                output.push('|');
                for cell in &row.cells {
                    output.push_str(&format!(" {} |", escape_markdown(&run_text(cell))));
                }
                output.push('\n');
            }
            output.push('\n');
        }
        DocBlock::Chart(chart) => output.push_str(&format!(
            "**Figure: {}.** {}\n\n",
            chart.title(),
            chart.source_note()
        )),
        DocBlock::Flags(flags) => {
            for flag in flags {
                output.push_str(&format!(
                    "- **{:?}:** {}\n",
                    flag.severity,
                    run_text(&flag.runs)
                ));
            }
            output.push('\n');
        }
        DocBlock::Callout { title, items, .. } => {
            output.push_str(&format!("> **{title}**\n>\n"));
            for item in items {
                output.push_str(&format!("> - {}\n", run_text(item)));
            }
            output.push('\n');
        }
        DocBlock::Quote {
            text,
            locator,
            cite,
        } => {
            output.push_str(&format!("> {text}\n>\n> {locator} [{cite}]\n\n"));
        }
        DocBlock::KeyValues(values) => {
            for (label, runs) in values {
                output.push_str(&format!("- **{label}:** {}\n", run_text(runs)));
            }
            output.push('\n');
        }
        DocBlock::Scorecard(rows) => {
            for row in rows {
                output.push_str(&format!(
                    "- **{} — {:?}:** {} (§{})\n",
                    row.area,
                    row.band,
                    run_text(&row.basis),
                    row.section_ref
                ));
            }
            output.push('\n');
        }
        DocBlock::Stub {
            title,
            would_contain,
            ..
        } => output.push_str(&format!(
            "**{title} — evidence needed.** {would_contain}\n\n"
        )),
        DocBlock::PageBreak => {
            output.push_str("\n<div style=\"page-break-after: always\"></div>\n\n")
        }
    }
}

fn markdown(title: &str, dataset: &SkillDataset) -> String {
    let mut output = format!("# {title}\n\n{}\n\n", dataset.methodology);
    output.push('|');
    for column in &dataset.columns {
        output.push(' ');
        output.push_str(&escape_markdown(&column.label));
        output.push_str(" |");
    }
    output.push('\n');
    output.push('|');
    for _ in &dataset.columns {
        output.push_str(" --- |");
    }
    output.push('\n');
    for row in &dataset.rows {
        output.push('|');
        for cell in row {
            output.push(' ');
            output.push_str(&escape_markdown(cell_text(cell)));
            output.push_str(" |");
        }
        output.push('\n');
    }
    output
}

fn cell_text(cell: &crate::contracts::CellValue) -> &str {
    match cell {
        crate::contracts::CellValue::Exact { value, .. }
        | crate::contracts::CellValue::Derived { value, .. }
        | crate::contracts::CellValue::Text { value } => value,
        crate::contracts::CellValue::Missing { reason } => reason,
    }
}

fn escape_markdown(value: &str) -> String {
    value.replace('|', "\\|").replace('\n', " ")
}
