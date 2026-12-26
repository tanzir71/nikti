use std::io::Cursor;

use docx_rs::{
    AlignmentType, BreakType, Docx, Footnote, Hyperlink, HyperlinkType, LineSpacing,
    LineSpacingType, PageMargin, Paragraph, Pic, Run, RunFonts, Style, StyleType, Table, TableCell,
    TableLayoutType, TableOfContents, TableRow, WidthType,
};

use crate::contracts::SkillDataset;
use crate::documents::ComposedDocument;

use super::{
    layout::doc::{self, Block, Inline},
    theme,
};

pub fn render(title: &str, dataset: &SkillDataset) -> Result<Vec<u8>, String> {
    let semantic = doc::Document::from_dataset(title, dataset);
    render_semantic(&semantic, dataset)
}

pub fn render_document(document: &ComposedDocument) -> Result<Vec<u8>, String> {
    let dataset = document.as_dataset();
    let semantic = doc::Document::from_composed(document);
    render_semantic(&semantic, &dataset)
}

fn render_semantic(semantic: &doc::Document, dataset: &SkillDataset) -> Result<Vec<u8>, String> {
    let document = add_blocks(themed_document(), &semantic.blocks, &semantic, dataset)?;
    let mut bytes = Cursor::new(Vec::new());
    document
        .build()
        .pack(&mut bytes)
        .map_err(|error| error.to_string())?;
    Ok(bytes.into_inner())
}

fn themed_document() -> Docx {
    let fonts = RunFonts::new()
        .ascii("Aptos")
        .hi_ansi("Aptos")
        .east_asia("Aptos")
        .cs("Noto Sans Arabic");
    Docx::new()
        .page_size(11_906, 16_838)
        .page_margin(
            PageMargin::new()
                .top(1_020)
                .right(1_020)
                .bottom(907)
                .left(1_020)
                .header(510)
                .footer(454),
        )
        .default_fonts(fonts.clone())
        .default_size(19)
        .default_line_spacing(
            LineSpacing::new()
                .line_rule(LineSpacingType::Exact)
                .line(280),
        )
        .add_style(
            Style::new("Title", StyleType::Paragraph)
                .name("Title")
                .fonts(fonts.clone())
                .size(44)
                .bold()
                .color("16191A")
                .line_spacing(LineSpacing::new().after(160).line(520)),
        )
        .add_style(
            Style::new("Heading1", StyleType::Paragraph)
                .name("Heading 1")
                .fonts(fonts.clone())
                .size(22)
                .bold()
                .color("16191A")
                .line_spacing(LineSpacing::new().before(180).after(90).line(280)),
        )
        .add_style(
            Style::new("Heading2", StyleType::Paragraph)
                .name("Heading 2")
                .based_on("Heading1")
                .fonts(fonts.clone())
                .size(19)
                .line_spacing(LineSpacing::new().before(140).after(70).line(260)),
        )
        .add_style(
            Style::new("Heading3", StyleType::Paragraph)
                .name("Heading 3")
                .based_on("Heading2")
                .fonts(fonts.clone())
                .size(18),
        )
        .add_style(
            Style::new("TableHeader", StyleType::Paragraph)
                .name("Table Header")
                .fonts(fonts.clone())
                .size(15)
                .bold()
                .color("4A5257"),
        )
        .add_style(
            Style::new("TableText", StyleType::Paragraph)
                .name("Table Text")
                .fonts(fonts.clone())
                .size(17)
                .color("16191A"),
        )
        .add_style(
            Style::new("TableNumber", StyleType::Paragraph)
                .name("Table Number")
                .based_on("TableText")
                .fonts(fonts.clone())
                .align(AlignmentType::Right),
        )
        .add_style(
            Style::new("Caption", StyleType::Paragraph)
                .name("Caption")
                .fonts(fonts)
                .size(14)
                .color("5F676C"),
        )
}

fn add_blocks(
    mut output: Docx,
    blocks: &[Block],
    semantic: &doc::Document,
    dataset: &SkillDataset,
) -> Result<Docx, String> {
    for block in blocks {
        output = match block {
            Block::Heading { level, inlines, id } => {
                let bookmark = stable_bookmark_id(id);
                let style = if id == "cover" {
                    "Title".to_owned()
                } else {
                    format!("Heading{}", (*level).clamp(1, 3))
                };
                output.add_paragraph(
                    paragraph_from_inlines(inlines, semantic)
                        .style(&style)
                        .keep_next(true)
                        .add_bookmark_start(bookmark, id)
                        .add_bookmark_end(bookmark),
                )
            }
            Block::Paragraph { inlines, .. } => {
                output.add_paragraph(paragraph_from_inlines(inlines, semantic))
            }
            Block::Table(table) => {
                let column_count = table.columns.len().max(1);
                let cell_width = 5_000 / column_count;
                let header = TableRow::new(
                    table
                        .columns
                        .iter()
                        .map(|column| {
                            TableCell::new()
                                .width(cell_width, WidthType::Pct)
                                .add_paragraph(
                                    Paragraph::new()
                                        .style("TableHeader")
                                        .add_run(Run::new().add_text(&column.header)),
                                )
                        })
                        .collect(),
                )
                .cant_split();
                let rows = std::iter::once(header)
                    .chain(table.body_rows.iter().chain(&table.footer_rows).map(|row| {
                        TableRow::new(
                            row.cells
                                .iter()
                                .enumerate()
                                .map(|(index, value)| {
                                    let numeric = table.columns.get(index).is_some_and(|column| {
                                        matches!(column.align, doc::Align::End | doc::Align::Right)
                                    });
                                    TableCell::new()
                                        .width(cell_width, WidthType::Pct)
                                        .add_paragraph(
                                            Paragraph::new()
                                                .style(if numeric {
                                                    "TableNumber"
                                                } else {
                                                    "TableText"
                                                })
                                                .add_run(Run::new().add_text(value)),
                                        )
                                })
                                .collect(),
                        )
                        .cant_split()
                    }))
                    .collect();
                output.add_table(
                    Table::new(rows)
                        .width(5_000, WidthType::Pct)
                        .layout(TableLayoutType::Fixed)
                        .clear_all_border(),
                )
            }
            Block::Figure { image, caption, .. } => output
                .add_paragraph(Paragraph::new().add_run(Run::new().add_text(&image.alt).bold()))
                .add_paragraph(paragraph_from_inlines(caption, semantic)),
            Block::Chart { spec, caption } => {
                let mut chart_dataset = dataset.clone();
                chart_dataset.charts = vec![spec.clone()];
                let image = super::png::render(&chart_dataset)?;
                let picture = Pic::new(&image).size(600 * 9_525, 338 * 9_525);
                output
                    .add_paragraph(
                        Paragraph::new()
                            .style("Heading2")
                            .keep_next(true)
                            .add_run(Run::new().add_text(spec.title())),
                    )
                    .add_paragraph(Paragraph::new().add_run(Run::new().add_image(picture)))
                    .add_paragraph(paragraph_from_inlines(caption, semantic).style("Caption"))
            }
            Block::Callout { blocks, .. } | Block::KeepTogether(blocks) => {
                add_blocks(output, blocks, semantic, dataset)?
            }
            Block::List { ordered, items } => {
                let mut current = output;
                for (index, item) in items.iter().enumerate() {
                    current = current.add_paragraph(Paragraph::new().add_run(Run::new().add_text(
                        if *ordered {
                            format!("{}. ", index + 1)
                        } else {
                            "• ".into()
                        },
                    )));
                    current = add_blocks(current, item, semantic, dataset)?;
                }
                current
            }
            Block::Spacer(_) => output.add_paragraph(Paragraph::new()),
            Block::PageBreak => output
                .add_paragraph(Paragraph::new().add_run(Run::new().add_break(BreakType::Page))),
            Block::TocPlaceholder => output
                .add_table_of_contents(TableOfContents::new().heading_styles_range(1, 3).auto()),
        };
    }
    Ok(output)
}

fn paragraph_from_inlines(inlines: &[Inline], semantic: &doc::Document) -> Paragraph {
    let mut paragraph = Paragraph::new();
    for inline in inlines {
        paragraph = match inline {
            Inline::Text { text, style } => {
                let mut run = Run::new().add_text(text);
                if style.bold {
                    run = run.bold();
                }
                if style.italic {
                    run = run.italic();
                }
                paragraph.add_run(run)
            }
            Inline::FootnoteRef { number } => {
                let content = semantic
                    .footnotes
                    .get(number)
                    .map(|value| doc::inline_text(value, &std::collections::BTreeMap::new()))
                    .unwrap_or_else(|| "Footnote content unavailable".into());
                let mut footnote = Footnote::new();
                let footnote =
                    footnote.add_content(Paragraph::new().add_run(Run::new().add_text(content)));
                paragraph.add_run(Run::new().add_footnote_reference(footnote))
            }
            Inline::Link { inlines, target } => paragraph.add_hyperlink(
                Hyperlink::new(target, HyperlinkType::External).add_run(
                    Run::new()
                        .add_text(doc::inline_text(
                            inlines,
                            &std::collections::BTreeMap::new(),
                        ))
                        .color(theme::ACCENT_HEX),
                ),
            ),
            Inline::PageRef { target_id } => {
                paragraph.add_run(Run::new().add_text(format!("see {target_id}")))
            }
            Inline::LineBreak => paragraph.add_run(Run::new().add_break(BreakType::TextWrapping)),
        };
    }
    paragraph
}

fn stable_bookmark_id(id: &str) -> usize {
    id.bytes().fold(17_usize, |hash, byte| {
        hash.wrapping_mul(31).wrapping_add(byte as usize)
    })
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Read};

    use chrono::Utc;
    use printpdf::{PdfDocument, PdfParseOptions};
    use zip::ZipArchive;

    use super::*;
    use crate::contracts::{
        AnswerChartKind, AxisSpec, ChartSpec, DataPoint, NumberFormat, SeriesSpec,
    };

    #[test]
    fn docx_and_pdf_share_the_semantic_tree_and_figure_set() {
        let chart = ChartSpec::new(
            "chart-1".into(),
            AnswerChartKind::Line,
            "Revenue trend".into(),
            AxisSpec {
                id: "period".into(),
                label: "Period".into(),
                unit: None,
            },
            vec![AxisSpec {
                id: "value".into(),
                label: "Revenue".into(),
                unit: Some("SAR".into()),
            }],
            vec![SeriesSpec {
                id: "revenue".into(),
                label: "Revenue".into(),
                points: vec![
                    DataPoint {
                        x: "FY2023".into(),
                        x_ordinal: 1,
                        y: Some("100".into()),
                        card_id: None,
                    },
                    DataPoint {
                        x: "FY2024".into(),
                        x_ordinal: 2,
                        y: Some("125".into()),
                        card_id: None,
                    },
                ],
                kind_override: None,
                axis: 0,
            }],
            NumberFormat {
                unit: Some("SAR".into()),
                decimals: None,
                preserve_exact: true,
            },
            "Verified local facts".into(),
            Vec::new(),
        );
        let dataset = SkillDataset {
            columns: Vec::new(),
            rows: Vec::new(),
            provenance: Vec::new(),
            gaps: Vec::new(),
            charts: vec![chart],
            computed_at: Utc::now(),
            methodology: "Deterministic chart fixture".into(),
        };
        let bytes = render("Report", &dataset).unwrap();
        let mut archive = ZipArchive::new(Cursor::new(bytes)).unwrap();
        let media = (0..archive.len())
            .filter_map(|index| {
                archive
                    .by_index(index)
                    .ok()
                    .map(|file| file.name().to_owned())
            })
            .filter(|name| name.starts_with("word/media/"))
            .collect::<Vec<_>>();
        assert!(media.len() >= dataset.charts.len());
        let mut xml = String::new();
        archive
            .by_name("word/document.xml")
            .unwrap()
            .read_to_string(&mut xml)
            .unwrap();
        assert!(xml.contains("Revenue trend"));
        assert!(xml.contains("Deterministic chart fixture"));
        assert!(
            !xml.contains("TOC"),
            "a short report must not spend a page on a contents field"
        );
        let mut styles = String::new();
        archive
            .by_name("word/styles.xml")
            .unwrap()
            .read_to_string(&mut styles)
            .unwrap();
        for style in [
            "Title",
            "Heading1",
            "Heading2",
            "TableHeader",
            "TableNumber",
            "Caption",
        ] {
            assert!(
                styles.contains(&format!(r#"w:styleId="{style}""#)),
                "missing declared Word style {style}"
            );
        }
        assert!(styles.contains(r#"w:ascii="Aptos""#));
        assert!(styles.contains(r#"w:cs="Noto Sans Arabic""#));
        let pdf = super::super::pdf::render("Report", &dataset).unwrap();
        let parsed =
            PdfDocument::parse(&pdf, &PdfParseOptions::default(), &mut Vec::new()).unwrap();
        let pdf_text = parsed
            .extract_text()
            .into_iter()
            .flatten()
            .collect::<String>();
        let docx_figures = dataset
            .charts
            .iter()
            .filter(|chart| xml.contains(chart.title()))
            .map(|chart| chart.id())
            .collect::<Vec<_>>();
        let pdf_figures = dataset
            .charts
            .iter()
            .filter(|chart| pdf_text.contains(chart.title()))
            .map(|chart| chart.id())
            .collect::<Vec<_>>();
        assert_eq!(docx_figures, pdf_figures);
    }
}
