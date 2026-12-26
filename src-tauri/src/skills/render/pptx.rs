use std::io::{Cursor, Write};

use rust_decimal::prelude::ToPrimitive;
use rust_xlsxwriter::Workbook;
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

use crate::contracts::{AnswerChartKind, CellValue, ChartSpec, DatasetColumn, SkillDataset};
use crate::documents::{ComposedDocument, DocBlock, Run, figure_free_headline, run_text};

use super::layout::{
    Fixed,
    chart_scene::{ChartScene, SceneRect},
};

const SLIDE_WIDTH: i64 = 12_192_000;
const SLIDE_HEIGHT: i64 = 6_858_000;
const CREATED_AT: &str = "2026-01-01T00:00:00Z";

/// Render a deterministic, editable OOXML presentation. The deck uses native
/// text boxes rather than screenshots so values remain searchable and can be
/// copied into committee material without rasterisation.
pub fn render(title: &str, dataset: &SkillDataset) -> Result<Vec<u8>, String> {
    let slides = build_slides(title, dataset)?;
    render_package(title, slides)
}

pub fn render_document(document: &ComposedDocument) -> Result<Vec<u8>, String> {
    let slides = build_document_slides(document)?;
    render_package(&document.masthead.title, slides)
}

fn render_package(title: &str, slides: Vec<SlidePart>) -> Result<Vec<u8>, String> {
    let chart_count = slides.iter().filter(|slide| slide.chart.is_some()).count();
    let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .last_modified_time(zip::DateTime::default());

    write_part(
        &mut archive,
        "[Content_Types].xml",
        &content_types(slides.len(), chart_count),
        options,
    )?;
    write_part(&mut archive, "_rels/.rels", PACKAGE_RELS, options)?;
    write_part(
        &mut archive,
        "docProps/app.xml",
        &app_properties(slides.len()),
        options,
    )?;
    write_part(
        &mut archive,
        "docProps/core.xml",
        &core_properties(title),
        options,
    )?;
    write_part(
        &mut archive,
        "ppt/presentation.xml",
        &presentation(slides.len()),
        options,
    )?;
    write_part(
        &mut archive,
        "ppt/_rels/presentation.xml.rels",
        &presentation_relationships(slides.len()),
        options,
    )?;
    write_part(
        &mut archive,
        "ppt/presProps.xml",
        PRESENTATION_PROPERTIES,
        options,
    )?;
    write_part(&mut archive, "ppt/viewProps.xml", VIEW_PROPERTIES, options)?;
    write_part(&mut archive, "ppt/tableStyles.xml", TABLE_STYLES, options)?;
    write_part(
        &mut archive,
        "ppt/slideMasters/slideMaster1.xml",
        SLIDE_MASTER,
        options,
    )?;
    write_part(
        &mut archive,
        "ppt/slideMasters/_rels/slideMaster1.xml.rels",
        SLIDE_MASTER_RELS,
        options,
    )?;
    write_part(
        &mut archive,
        "ppt/slideLayouts/slideLayout1.xml",
        SLIDE_LAYOUT,
        options,
    )?;
    write_part(
        &mut archive,
        "ppt/slideLayouts/_rels/slideLayout1.xml.rels",
        SLIDE_LAYOUT_RELS,
        options,
    )?;
    write_part(&mut archive, "ppt/theme/theme1.xml", THEME, options)?;
    for (index, slide) in slides.iter().enumerate() {
        write_part(
            &mut archive,
            &format!("ppt/slides/slide{}.xml", index + 1),
            &slide.xml,
            options,
        )?;
        write_part(
            &mut archive,
            &format!("ppt/slides/_rels/slide{}.xml.rels", index + 1),
            &slide.relationships,
            options,
        )?;
        if let Some(chart) = &slide.chart {
            write_part(
                &mut archive,
                &format!("ppt/charts/chart{}.xml", chart.index),
                &chart.xml,
                options,
            )?;
            write_part(
                &mut archive,
                &format!("ppt/charts/_rels/chart{}.xml.rels", chart.index),
                &chart_relationships(chart.index),
                options,
            )?;
            write_binary_part(
                &mut archive,
                &format!(
                    "ppt/embeddings/Microsoft_Excel_Worksheet{}.xlsx",
                    chart.index
                ),
                &chart.workbook,
                options,
            )?;
        }
    }
    archive
        .finish()
        .map(|cursor| cursor.into_inner())
        .map_err(|error| error.to_string())
}

struct SlidePart {
    xml: String,
    relationships: String,
    chart: Option<ChartPart>,
}

struct ChartPart {
    index: usize,
    xml: String,
    workbook: Vec<u8>,
}

fn write_part(
    archive: &mut ZipWriter<Cursor<Vec<u8>>>,
    name: &str,
    body: &str,
    options: SimpleFileOptions,
) -> Result<(), String> {
    archive
        .start_file(name, options)
        .map_err(|error| error.to_string())?;
    archive
        .write_all(body.as_bytes())
        .map_err(|error| error.to_string())
}

fn write_binary_part(
    archive: &mut ZipWriter<Cursor<Vec<u8>>>,
    name: &str,
    body: &[u8],
    options: SimpleFileOptions,
) -> Result<(), String> {
    archive
        .start_file(name, options)
        .map_err(|error| error.to_string())?;
    archive.write_all(body).map_err(|error| error.to_string())
}

fn build_slides(title: &str, dataset: &SkillDataset) -> Result<Vec<SlidePart>, String> {
    let mut slides = vec![plain_slide(title_slide(title, &dataset.methodology, 1))];
    if dataset.rows.is_empty() {
        slides.push(plain_slide(content_slide(
            "Resolved result",
            &["No resolved rows were available.".into()],
            "",
            slides.len() + 1,
        )));
    } else {
        for (page, rows) in dataset.rows.chunks(8).enumerate() {
            let heading = if page == 0 {
                "Resolved data".to_owned()
            } else {
                format!("Resolved data (continued {})", page + 1)
            };
            slides.push(plain_slide(data_table_slide(
                &heading,
                dataset,
                rows,
                "Exact local values · gaps remain explicit",
                slides.len() + 1,
            )));
        }
    }
    let mut chart_index = 0_usize;
    for chart in &dataset.charts {
        let slide_number = slides.len() + 1;
        if let Some(scene) = ChartScene::build(
            chart,
            SceneRect {
                x: Fixed::ZERO,
                y: Fixed::ZERO,
                width: Fixed::from_mm_f32(160.0),
                height: Fixed::from_mm_f32(80.0),
            },
        ) {
            chart_index += 1;
            slides.push(chart_slide(chart, &scene, chart_index, slide_number)?);
        } else {
            slides.push(plain_slide(content_slide(
                chart.title(),
                &["No numeric chart values were available.".into()],
                chart.source_note(),
                slide_number,
            )));
        }
    }
    if !dataset.gaps.is_empty() {
        slides.push(plain_slide(content_slide(
            "Open data gaps",
            &dataset
                .gaps
                .iter()
                .map(|gap| format!("{} — {}", gap.key, gap.reason))
                .collect::<Vec<_>>(),
            "No missing value has been estimated.",
            slides.len() + 1,
        )));
    }
    Ok(slides)
}

fn build_document_slides(document: &ComposedDocument) -> Result<Vec<SlidePart>, String> {
    let headline = document
        .sections
        .iter()
        .find(|section| section.id == "summary" || section.id == "executive-summary")
        .and_then(|section| section.blocks.first())
        .map(block_text)
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| document.masthead.subtitle.clone());
    let mut slides = vec![plain_slide(title_slide(
        &document.masthead.title,
        &truncate(&figure_free_headline(&[Run::text(headline)]), 120),
        1,
    ))];
    if !document.key_figures.is_empty() {
        let dataset = SkillDataset {
            columns: document
                .key_figures
                .iter()
                .enumerate()
                .map(|(index, figure)| DatasetColumn {
                    id: format!("key_figure_{}", index + 1),
                    label: figure.label.clone(),
                    unit: figure.unit.clone(),
                })
                .collect(),
            rows: vec![
                document
                    .key_figures
                    .iter()
                    .map(|figure| CellValue::Exact {
                        value: figure.value.clone(),
                        card_id: None,
                    })
                    .collect(),
            ],
            provenance: Vec::new(),
            gaps: Vec::new(),
            charts: Vec::new(),
            computed_at: document
                .sources
                .iter()
                .map(|source| source.retrieved_at)
                .max()
                .unwrap_or(chrono::DateTime::<chrono::Utc>::UNIX_EPOCH),
            methodology: document.method.clone(),
        };
        slides.push(plain_slide(data_table_slide(
            "Key figures",
            &dataset,
            &dataset.rows,
            "Exact values · source numbering is preserved in the report",
            slides.len() + 1,
        )));
    }
    let charts = document
        .sections
        .iter()
        .flat_map(|section| &section.blocks)
        .filter_map(|block| match block {
            DocBlock::Chart(chart) => Some(chart),
            _ => None,
        })
        .take(3)
        .collect::<Vec<_>>();
    let mut chart_index = 0_usize;
    for chart in charts {
        if let Some(scene) = ChartScene::build(
            chart,
            SceneRect {
                x: Fixed::ZERO,
                y: Fixed::ZERO,
                width: Fixed::from_mm_f32(160.0),
                height: Fixed::from_mm_f32(80.0),
            },
        ) {
            chart_index += 1;
            slides.push(chart_slide(chart, &scene, chart_index, slides.len() + 1)?);
        }
    }
    if !document.findings.is_empty() {
        let lines = document
            .findings
            .iter()
            .take(8)
            .map(|finding| format!("{:?} · {}", finding.severity, run_text(&finding.runs)))
            .collect::<Vec<_>>();
        slides.push(plain_slide(content_slide(
            "Flags",
            &lines,
            "Ranked from verified finding cards",
            slides.len() + 1,
        )));
    }
    if let Some(section) = document
        .sections
        .iter()
        .find(|section| section.id == "open-questions")
    {
        let lines = section
            .blocks
            .iter()
            .flat_map(block_lines)
            .take(10)
            .collect::<Vec<_>>();
        if !lines.is_empty() {
            slides.push(plain_slide(content_slide(
                "Open questions",
                &lines,
                "Analyst inputs and unresolved evidence only",
                slides.len() + 1,
            )));
        }
    }
    for (page, sources) in document.sources.chunks(8).enumerate() {
        let dataset = SkillDataset {
            columns: vec![
                DatasetColumn {
                    id: "number".into(),
                    label: "No.".into(),
                    unit: None,
                },
                DatasetColumn {
                    id: "source".into(),
                    label: "Source".into(),
                    unit: None,
                },
                DatasetColumn {
                    id: "locator".into(),
                    label: "Locator".into(),
                    unit: None,
                },
            ],
            rows: sources
                .iter()
                .map(|source| {
                    vec![
                        CellValue::Exact {
                            value: source.number.to_string(),
                            card_id: Some(source.card_id.clone()),
                        },
                        CellValue::Text {
                            value: source.label.clone(),
                        },
                        CellValue::Text {
                            value: source.locator.clone(),
                        },
                    ]
                })
                .collect(),
            provenance: Vec::new(),
            gaps: Vec::new(),
            charts: Vec::new(),
            computed_at: chrono::DateTime::<chrono::Utc>::UNIX_EPOCH,
            methodology: document.method.clone(),
        };
        let heading = if page == 0 {
            "Sources".into()
        } else {
            format!("Sources (continued {})", page + 1)
        };
        slides.push(plain_slide(data_table_slide(
            &heading,
            &dataset,
            &dataset.rows,
            "Full source links and card identifiers remain in the artifact record",
            slides.len() + 1,
        )));
    }
    Ok(slides)
}

fn block_text(block: &DocBlock) -> String {
    block_lines(block).collect::<Vec<_>>().join(" ")
}

fn block_lines(block: &DocBlock) -> Box<dyn Iterator<Item = String> + '_> {
    match block {
        DocBlock::Paragraph(runs) => Box::new(std::iter::once(run_text(runs))),
        DocBlock::NarrativeSlot { sentences, .. } => {
            Box::new(sentences.iter().map(|sentence| sentence.text.clone()))
        }
        DocBlock::Claims(claims) => Box::new(claims.iter().map(|claim| run_text(&claim.runs))),
        DocBlock::Flags(flags) => Box::new(flags.iter().map(|flag| run_text(&flag.runs))),
        DocBlock::Callout { items, .. } => Box::new(items.iter().map(|runs| run_text(runs))),
        DocBlock::Quote { text, locator, .. } => {
            Box::new(std::iter::once(format!("{text} — {locator}")))
        }
        DocBlock::KeyValues(values) => Box::new(
            values
                .iter()
                .map(|(label, runs)| format!("{label}: {}", run_text(runs))),
        ),
        DocBlock::Scorecard(rows) => Box::new(
            rows.iter()
                .map(|row| format!("{} · {:?}: {}", row.area, row.band, run_text(&row.basis))),
        ),
        DocBlock::Stub {
            title,
            would_contain,
            ..
        } => Box::new(std::iter::once(format!("{title}: {would_contain}"))),
        DocBlock::Table(_) | DocBlock::Chart(_) | DocBlock::PageBreak => {
            Box::new(std::iter::empty())
        }
    }
}

fn plain_slide(xml: String) -> SlidePart {
    SlidePart {
        xml,
        relationships: slide_relationships(None),
        chart: None,
    }
}

fn title_slide(title: &str, subtitle: &str, slide_number: usize) -> String {
    slide_xml(&[
        solid_rect(2, 0, 0, SLIDE_WIDTH, 50_400, "00D991"),
        text_box(
            3, 760_000, 1_650_000, 10_650_000, 1_450_000, title, 2_800, true, "16191A",
        ),
        text_box(
            4, 760_000, 3_100_000, 10_650_000, 1_200_000, subtitle, 1_250, false, "4A5257",
        ),
        text_box(
            5,
            760_000,
            5_750_000,
            8_500_000,
            420_000,
            concat!(crate::brand::product_name!(), " · VERIFIED LOCAL DATA"),
            850,
            true,
            "00754F",
        ),
        text_box(
            6,
            10_900_000,
            5_750_000,
            500_000,
            420_000,
            &slide_number.to_string(),
            750,
            false,
            "5F676C",
        ),
    ])
}

fn content_slide(title: &str, lines: &[String], footer: &str, slide_number: usize) -> String {
    let mut shapes = vec![
        solid_rect(2, 0, 0, SLIDE_WIDTH, 50_400, "00D991"),
        text_box(
            3, 620_000, 350_000, 10_950_000, 700_000, title, 2_000, true, "16191A",
        ),
        line_shape(4, 620_000, 1_080_000, 10_950_000, "9AA1A6"),
    ];
    let body = lines
        .iter()
        .take(12)
        .map(|line| truncate(line, 170))
        .collect::<Vec<_>>()
        .join("\n");
    shapes.push(text_box(
        5, 720_000, 1_280_000, 10_750_000, 4_650_000, &body, 1_000, false, "16191A",
    ));
    shapes.extend(footer_shapes(8, footer, slide_number));
    slide_xml(&shapes)
}

fn data_table_slide(
    title: &str,
    dataset: &SkillDataset,
    rows: &[Vec<CellValue>],
    footer: &str,
    slide_number: usize,
) -> String {
    let mut shapes = vec![
        solid_rect(2, 0, 0, SLIDE_WIDTH, 50_400, "00D991"),
        text_box(
            3, 620_000, 350_000, 10_950_000, 700_000, title, 2_000, true, "16191A",
        ),
        line_shape(4, 620_000, 1_080_000, 10_950_000, "9AA1A6"),
        table_shape(5, 720_000, 1_300_000, 10_750_000, 4_650_000, dataset, rows),
    ];
    shapes.extend(footer_shapes(8, footer, slide_number));
    slide_xml(&shapes)
}

fn chart_slide(
    chart: &ChartSpec,
    scene: &ChartScene,
    chart_index: usize,
    slide_number: usize,
) -> Result<SlidePart, String> {
    let mut shapes = vec![
        solid_rect(2, 0, 0, SLIDE_WIDTH, 50_400, "00D991"),
        text_box(
            3,
            620_000,
            280_000,
            10_950_000,
            760_000,
            &truncate(chart.title(), 70),
            1_900,
            true,
            "16191A",
        ),
        line_shape(4, 620_000, 1_080_000, 10_950_000, "9AA1A6"),
        native_chart_shape(5, 620_000, 1_300_000, 7_650_000, 4_650_000),
        callout_panel(
            6,
            8_500_000,
            1_480_000,
            3_000_000,
            3_000_000,
            "WHAT THE EVIDENCE SAYS",
            "The chart preserves exact values from verified local evidence.",
        ),
    ];
    shapes.extend(footer_shapes(8, chart.source_note(), slide_number));
    Ok(SlidePart {
        xml: slide_xml(&shapes),
        relationships: slide_relationships(Some(chart_index)),
        chart: Some(ChartPart {
            index: chart_index,
            xml: chart_xml(chart, scene),
            workbook: chart_workbook(scene)?,
        }),
    })
}

fn slide_xml(shapes: &[String]) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:cSld name="{product}"><p:bg><p:bgPr><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill><a:effectLst/></p:bgPr></p:bg><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>{}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>"#,
        shapes.join(""),
        product = crate::brand::NAME
    )
}

fn footer_shapes(first_id: u32, footer: &str, slide_number: usize) -> Vec<String> {
    vec![
        text_box(
            first_id,
            720_000,
            6_120_000,
            9_650_000,
            320_000,
            &format!("CONFIDENTIAL · {}", truncate(footer, 135)),
            650,
            false,
            "5F676C",
        ),
        text_box(
            first_id + 1,
            10_900_000,
            6_120_000,
            500_000,
            320_000,
            &slide_number.to_string(),
            700,
            true,
            "5F676C",
        ),
    ]
}

#[allow(clippy::too_many_arguments)]
fn solid_rect(id: u32, x: i64, y: i64, width: i64, height: i64, color: &str) -> String {
    format!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="Accent {id}"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{width}" cy="{height}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="{color}"/></a:solidFill><a:ln><a:noFill/></a:ln></p:spPr></p:sp>"#
    )
}

#[allow(clippy::too_many_arguments)]
fn callout_panel(
    id: u32,
    x: i64,
    y: i64,
    width: i64,
    height: i64,
    eyebrow: &str,
    body: &str,
) -> String {
    format!(
        "{}{}{}",
        solid_rect(id, x, y, width, height, "F5F6F6"),
        text_box(
            id + 1,
            x + 250_000,
            y + 280_000,
            width - 500_000,
            400_000,
            eyebrow,
            700,
            true,
            "00754F",
        ),
        text_box(
            id + 2,
            x + 250_000,
            y + 850_000,
            width - 500_000,
            height - 1_100_000,
            body,
            950,
            false,
            "16191A",
        )
    )
}

#[allow(clippy::too_many_arguments)]
fn table_shape(
    id: u32,
    x: i64,
    y: i64,
    width: i64,
    height: i64,
    dataset: &SkillDataset,
    rows: &[Vec<CellValue>],
) -> String {
    let column_count = dataset.columns.len().max(1);
    let column_width = width / column_count as i64;
    let grid = (0..column_count)
        .map(|_| format!(r#"<a:gridCol w="{column_width}"/>"#))
        .collect::<String>();
    let header_cells = if dataset.columns.is_empty() {
        table_cell("Result", true, false)
    } else {
        dataset
            .columns
            .iter()
            .map(|column| table_cell(&column.label, true, false))
            .collect::<String>()
    };
    let row_height = (height / (rows.len() + 1).max(1) as i64).min(520_000);
    let mut table_rows = format!(r#"<a:tr h="{row_height}">{header_cells}</a:tr>"#);
    for row in rows {
        let cells = (0..column_count)
            .map(|column| {
                row.get(column).map_or_else(
                    || table_cell("—", false, false),
                    |cell| table_cell(&cell_text(cell), false, cell_is_numeric(cell)),
                )
            })
            .collect::<String>();
        table_rows.push_str(&format!(r#"<a:tr h="{row_height}">{cells}</a:tr>"#));
    }
    format!(
        r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="{id}" name="Resolved data table"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{width}" cy="{height}"/></p:xfrm><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/table"><a:tbl><a:tblPr firstRow="1" bandRow="0"><a:tableStyleId>{{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}}</a:tableStyleId></a:tblPr><a:tblGrid>{grid}</a:tblGrid>{table_rows}</a:tbl></a:graphicData></a:graphic></p:graphicFrame>"#
    )
}

fn table_cell(text: &str, header: bool, numeric: bool) -> String {
    let fill = if header { "F5F6F6" } else { "FFFFFF" };
    let color = if header { "16191A" } else { "303638" };
    let size = if header { 850 } else { 800 };
    let align = if numeric { "r" } else { "l" };
    let weight = if header { 1 } else { 0 };
    let bottom = if header { "16191A" } else { "D8DCDE" };
    let bottom_width = if header { 19_050 } else { 6_350 };
    format!(
        r#"<a:tc><a:txBody><a:bodyPr wrap="square" lIns="100000" tIns="70000" rIns="100000" bIns="70000"><a:normAutofit fontScale="85000" lnSpcReduction="10000"/></a:bodyPr><a:lstStyle/><a:p><a:pPr algn="{align}"/><a:r><a:rPr lang="en-US" sz="{size}" b="{weight}" dirty="0"><a:solidFill><a:srgbClr val="{color}"/></a:solidFill><a:latin typeface="Aptos"/><a:cs typeface="Noto Sans Arabic"/></a:rPr><a:t>{}</a:t></a:r><a:endParaRPr lang="en-US" sz="{size}"/></a:p></a:txBody><a:tcPr><a:solidFill><a:srgbClr val="{fill}"/></a:solidFill><a:lnL><a:noFill/></a:lnL><a:lnR><a:noFill/></a:lnR><a:lnT><a:noFill/></a:lnT><a:lnB w="{bottom_width}"><a:solidFill><a:srgbClr val="{bottom}"/></a:solidFill></a:lnB></a:tcPr></a:tc>"#,
        xml_escape(text)
    )
}

fn cell_is_numeric(cell: &CellValue) -> bool {
    match cell {
        CellValue::Exact { value, .. } | CellValue::Derived { value, .. } => {
            value.replace(',', "").parse::<f64>().is_ok()
        }
        CellValue::Text { .. } | CellValue::Missing { .. } => false,
    }
}

#[allow(clippy::too_many_arguments)]
fn native_chart_shape(id: u32, x: i64, y: i64, width: i64, height: i64) -> String {
    format!(
        r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="{id}" name="Editable chart"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{width}" cy="{height}"/></p:xfrm><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" r:id="rId2"/></a:graphicData></a:graphic></p:graphicFrame>"#
    )
}

fn chart_workbook(scene: &ChartScene) -> Result<Vec<u8>, String> {
    let mut workbook = Workbook::new();
    let worksheet = workbook.add_worksheet();
    worksheet
        .set_name("Chart Data")
        .map_err(|error| error.to_string())?;
    worksheet
        .write_string(0, 0, "Category")
        .map_err(|error| error.to_string())?;
    for (series_index, series) in scene.series.iter().enumerate() {
        worksheet
            .write_string(0, series_index as u16 + 1, &series.label)
            .map_err(|error| error.to_string())?;
    }
    for (category_index, category) in scene.categories.iter().enumerate() {
        worksheet
            .write_string(category_index as u32 + 1, 0, &category.label)
            .map_err(|error| error.to_string())?;
        for (series_index, series) in scene.series.iter().enumerate() {
            if let Some(value) = scene_value(series, &category.label) {
                worksheet
                    .write_number(category_index as u32 + 1, series_index as u16 + 1, value.0)
                    .map_err(|error| error.to_string())?;
            }
        }
    }
    workbook.save_to_buffer().map_err(|error| error.to_string())
}

fn scene_value<'a>(
    series: &'a super::layout::chart_scene::SceneSeries,
    category: &str,
) -> Option<(f64, &'a str)> {
    series
        .bars
        .iter()
        .find(|bar| bar.category == category)
        .and_then(|bar| bar.value.to_f64().map(|value| (value, bar.exact.as_str())))
        .or_else(|| {
            series
                .points
                .iter()
                .find(|point| point.category == category)
                .and_then(|point| {
                    point
                        .value
                        .to_f64()
                        .map(|value| (value, point.exact.as_str()))
                })
        })
}

fn chart_xml(chart: &ChartSpec, scene: &ChartScene) -> String {
    let series = scene
        .series
        .iter()
        .enumerate()
        .map(|(index, series)| chart_series_xml(index, series, scene, chart.kind()))
        .collect::<String>();
    let chart_node = if scene.bars {
        let grouping = if chart.kind() == AnswerChartKind::StackedBar {
            "stacked"
        } else {
            "clustered"
        };
        format!(
            r#"<c:barChart><c:barDir val="col"/><c:grouping val="{grouping}"/><c:varyColors val="0"/>{series}<c:dLbls><c:showLegendKey val="0"/><c:showVal val="0"/><c:showCatName val="0"/><c:showSerName val="0"/></c:dLbls><c:gapWidth val="70"/><c:overlap val="{}"/><c:axId val="48650112"/><c:axId val="48672768"/></c:barChart>"#,
            if grouping == "stacked" { "100" } else { "0" }
        )
    } else {
        format!(
            r#"<c:lineChart><c:grouping val="standard"/><c:varyColors val="0"/>{series}<c:marker val="1"/><c:smooth val="0"/><c:axId val="48650112"/><c:axId val="48672768"/></c:lineChart>"#
        )
    };
    let min = scene.minimum.normalize().to_string();
    let max = scene.maximum.normalize().to_string();
    format!(
        r##"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><c:date1904 val="0"/><c:lang val="en-US"/><c:roundedCorners val="0"/><c:chart><c:autoTitleDeleted val="1"/><c:plotArea><c:layout/>{chart_node}<c:catAx><c:axId val="48650112"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="b"/><c:numFmt formatCode="General" sourceLinked="1"/><c:majorTickMark val="none"/><c:minorTickMark val="none"/><c:tickLblPos val="nextTo"/><c:spPr><a:ln><a:solidFill><a:srgbClr val="9AA1A6"/></a:solidFill></a:ln></c:spPr><c:txPr>{}</c:txPr><c:crossAx val="48672768"/><c:crosses val="autoZero"/><c:auto val="1"/><c:lblAlgn val="ctr"/><c:lblOffset val="100"/><c:noMultiLvlLbl val="0"/></c:catAx><c:valAx><c:axId val="48672768"/><c:scaling><c:orientation val="minMax"/><c:max val="{max}"/><c:min val="{min}"/></c:scaling><c:delete val="0"/><c:axPos val="l"/><c:majorGridlines><c:spPr><a:ln w="6350"><a:solidFill><a:srgbClr val="D8DCDE"/></a:solidFill></a:ln></c:spPr></c:majorGridlines><c:numFmt formatCode="#,##0.############" sourceLinked="0"/><c:majorTickMark val="none"/><c:minorTickMark val="none"/><c:tickLblPos val="nextTo"/><c:spPr><a:ln><a:solidFill><a:srgbClr val="9AA1A6"/></a:solidFill></a:ln></c:spPr><c:txPr>{}</c:txPr><c:crossAx val="48650112"/><c:crossesAt val="0"/><c:crossBetween val="between"/></c:valAx></c:plotArea><c:legend><c:legendPos val="b"/><c:layout/><c:overlay val="0"/><c:txPr>{}</c:txPr></c:legend><c:plotVisOnly val="1"/><c:dispBlanksAs val="gap"/><c:showDLblsOverMax val="0"/></c:chart><c:externalData r:id="rId1"><c:autoUpdate val="0"/></c:externalData></c:chartSpace>"##,
        chart_text_properties(850),
        chart_text_properties(850),
        chart_text_properties(800),
    )
}

fn chart_series_xml(
    index: usize,
    series: &super::layout::chart_scene::SceneSeries,
    scene: &ChartScene,
    kind: AnswerChartKind,
) -> String {
    let column = excel_column(index + 2);
    let last_row = scene.categories.len() + 1;
    let category_cache = scene
        .categories
        .iter()
        .enumerate()
        .map(|(point_index, category)| {
            format!(
                r#"<c:pt idx="{point_index}"><c:v>{}</c:v></c:pt>"#,
                xml_escape(&category.label)
            )
        })
        .collect::<String>();
    let mut number_cache = String::new();
    let mut labels = String::new();
    for (point_index, category) in scene.categories.iter().enumerate() {
        if let Some((value, exact)) = scene_value(series, &category.label) {
            number_cache.push_str(&format!(
                r#"<c:pt idx="{point_index}"><c:v>{value}</c:v></c:pt>"#
            ));
            labels.push_str(&format!(
                r#"<c:dLbl><c:idx val="{point_index}"/><c:tx><c:rich><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang="en-US" sz="800" b="0"><a:solidFill><a:srgbClr val="303638"/></a:solidFill><a:latin typeface="Aptos"/><a:cs typeface="Noto Sans Arabic"/></a:rPr><a:t>{}</a:t></a:r></a:p></c:rich></c:tx><c:dLblPos val="{}"/><c:showLegendKey val="0"/><c:showVal val="0"/><c:showCatName val="0"/><c:showSerName val="0"/></c:dLbl>"#,
                xml_escape(exact),
                if matches!(kind, AnswerChartKind::Bar | AnswerChartKind::GroupedBar | AnswerChartKind::StackedBar) { "outEnd" } else { "t" }
            ));
        }
    }
    let [red, green, blue] = series.color.light_rgb();
    let color = format!("{red:02X}{green:02X}{blue:02X}");
    let styling = if matches!(
        kind,
        AnswerChartKind::Bar | AnswerChartKind::GroupedBar | AnswerChartKind::StackedBar
    ) {
        format!(
            r#"<c:spPr><a:solidFill><a:srgbClr val="{color}"/></a:solidFill><a:ln><a:noFill/></a:ln></c:spPr>"#
        )
    } else {
        format!(
            r#"<c:spPr><a:noFill/><a:ln w="28575"><a:solidFill><a:srgbClr val="{color}"/></a:solidFill></a:ln></c:spPr><c:marker><c:symbol val="circle"/><c:size val="5"/><c:spPr><a:solidFill><a:srgbClr val="{color}"/></a:solidFill><a:ln><a:solidFill><a:srgbClr val="{color}"/></a:solidFill></a:ln></c:spPr></c:marker>"#
        )
    };
    format!(
        r#"<c:ser><c:idx val="{index}"/><c:order val="{index}"/><c:tx><c:strRef><c:f>'Chart Data'!${column}$1</c:f><c:strCache><c:ptCount val="1"/><c:pt idx="0"><c:v>{}</c:v></c:pt></c:strCache></c:strRef></c:tx>{styling}<c:dLbls>{labels}<c:showLegendKey val="0"/><c:showVal val="0"/><c:showCatName val="0"/><c:showSerName val="0"/></c:dLbls><c:cat><c:strRef><c:f>'Chart Data'!$A$2:$A${last_row}</c:f><c:strCache><c:ptCount val="{}"/>{category_cache}</c:strCache></c:strRef></c:cat><c:val><c:numRef><c:f>'Chart Data'!${column}$2:${column}${last_row}</c:f><c:numCache><c:formatCode>General</c:formatCode><c:ptCount val="{}"/>{number_cache}</c:numCache></c:numRef></c:val><c:smooth val="0"/></c:ser>"#,
        xml_escape(&series.label),
        scene.categories.len(),
        scene.categories.len(),
    )
}

fn chart_text_properties(size: u32) -> String {
    format!(
        r#"<a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr sz="{size}"><a:solidFill><a:srgbClr val="4A5257"/></a:solidFill><a:latin typeface="Aptos"/><a:cs typeface="Noto Sans Arabic"/></a:defRPr></a:pPr><a:endParaRPr lang="en-US"/></a:p>"#
    )
}

fn excel_column(mut column: usize) -> String {
    let mut output = String::new();
    while column > 0 {
        let remainder = (column - 1) % 26;
        output.insert(0, (b'A' + remainder as u8) as char);
        column = (column - 1) / 26;
    }
    output
}

fn slide_relationships(chart_index: Option<usize>) -> String {
    let chart = chart_index.map_or_else(String::new, |index| {
        format!(r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart" Target="../charts/chart{index}.xml"/>"#)
    });
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/>{chart}</Relationships>"#
    )
}

fn chart_relationships(index: usize) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/package" Target="../embeddings/Microsoft_Excel_Worksheet{index}.xlsx"/></Relationships>"#
    )
}

#[allow(clippy::too_many_arguments)]
fn text_box(
    id: u32,
    x: i64,
    y: i64,
    width: i64,
    height: i64,
    text: &str,
    size: u32,
    bold: bool,
    color: &str,
) -> String {
    let paragraphs = text
        .lines()
        .map(|line| {
            format!(
                r#"<a:p><a:pPr marL="0" indent="0"/><a:r><a:rPr lang="en-US" sz="{size}" b="{}" dirty="0"><a:solidFill><a:srgbClr val="{color}"/></a:solidFill><a:latin typeface="Aptos"/><a:cs typeface="Noto Sans Arabic"/></a:rPr><a:t>{}</a:t></a:r><a:endParaRPr lang="en-US" sz="{size}"/></a:p>"#,
                u8::from(bold),
                xml_escape(line)
            )
        })
        .collect::<String>();
    format!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="Text {id}"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{width}" cy="{height}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/><a:ln><a:noFill/></a:ln></p:spPr><p:txBody><a:bodyPr wrap="square" lIns="0" tIns="0" rIns="0" bIns="0" anchor="t"/><a:lstStyle/>{paragraphs}</p:txBody></p:sp>"#
    )
}

fn line_shape(id: u32, x: i64, y: i64, width: i64, color: &str) -> String {
    format!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="Rule {id}"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{width}" cy="0"/></a:xfrm><a:prstGeom prst="line"><a:avLst/></a:prstGeom><a:ln w="12700"><a:solidFill><a:srgbClr val="{color}"/></a:solidFill></a:ln></p:spPr></p:sp>"#
    )
}

fn cell_text(cell: &CellValue) -> String {
    match cell {
        CellValue::Exact { value, .. }
        | CellValue::Derived { value, .. }
        | CellValue::Text { value } => value.clone(),
        CellValue::Missing { .. } => "—".into(),
    }
}

fn truncate(value: &str, limit: usize) -> String {
    let mut output = value.chars().take(limit).collect::<String>();
    if value.chars().count() > limit {
        output.push('…');
    }
    output
}

fn xml_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn content_types(slides: usize, charts: usize) -> String {
    let overrides = (1..=slides)
        .map(|index| format!(r#"<Override PartName="/ppt/slides/slide{index}.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/>"#))
        .collect::<String>();
    let chart_overrides = (1..=charts)
        .map(|index| format!(r#"<Override PartName="/ppt/charts/chart{index}.xml" ContentType="application/vnd.openxmlformats-officedocument.drawingml.chart+xml"/>"#))
        .collect::<String>();
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="xlsx" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"/><Override PartName="/ppt/presentation.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/><Override PartName="/ppt/slideMasters/slideMaster1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml"/><Override PartName="/ppt/slideLayouts/slideLayout1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml"/><Override PartName="/ppt/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/><Override PartName="/ppt/presProps.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presProps+xml"/><Override PartName="/ppt/viewProps.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.viewProps+xml"/><Override PartName="/ppt/tableStyles.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.tableStyles+xml"/><Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/><Override PartName="/docProps/app.xml" ContentType="application/vnd.openxmlformats-officedocument.extended-properties+xml"/>{overrides}{chart_overrides}</Types>"#
    )
}

fn presentation(slides: usize) -> String {
    let ids = (1..=slides)
        .map(|index| format!(r#"<p:sldId id="{}" r:id="rId{}"/>"#, 255 + index, index + 4))
        .collect::<String>();
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><p:presentation xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst><p:sldIdLst>{ids}</p:sldIdLst><p:sldSz cx="{SLIDE_WIDTH}" cy="{SLIDE_HEIGHT}" type="screen16x9"/><p:notesSz cx="6858000" cy="9144000"/><p:defaultTextStyle/></p:presentation>"#
    )
}

fn presentation_relationships(slides: usize) -> String {
    let slide_rels = (1..=slides)
        .map(|index| format!(r#"<Relationship Id="rId{}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide{index}.xml"/>"#, index + 4))
        .collect::<String>();
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="slideMasters/slideMaster1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/presProps" Target="presProps.xml"/><Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/viewProps" Target="viewProps.xml"/><Relationship Id="rId4" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/tableStyles" Target="tableStyles.xml"/>{slide_rels}</Relationships>"#
    )
}

fn core_properties(title: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:dcterms="http://purl.org/dc/terms/" xmlns:dcmitype="http://purl.org/dc/dcmitype/" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"><dc:title>{}</dc:title><dc:creator>{product}</dc:creator><cp:lastModifiedBy>{product}</cp:lastModifiedBy><dcterms:created xsi:type="dcterms:W3CDTF">{CREATED_AT}</dcterms:created><dcterms:modified xsi:type="dcterms:W3CDTF">{CREATED_AT}</dcterms:modified></cp:coreProperties>"#,
        xml_escape(title),
        product = crate::brand::NAME
    )
}

fn app_properties(slides: usize) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties" xmlns:vt="http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes"><Application>{product}</Application><PresentationFormat>Widescreen</PresentationFormat><Slides>{slides}</Slides><Company>{product}</Company><AppVersion>1.0</AppVersion></Properties>"#,
        product = crate::brand::NAME
    )
}

const PACKAGE_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="ppt/presentation.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/><Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties" Target="docProps/app.xml"/></Relationships>"#;
const PRESENTATION_PROPERTIES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><p:presentationPr xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"/>"#;
const VIEW_PROPERTIES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><p:viewPr xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:normalViewPr/><p:slideViewPr/><p:notesTextViewPr/><p:gridSpacing cx="72008" cy="72008"/></p:viewPr>"#;
const TABLE_STYLES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><a:tblStyleLst xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" def="{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}"/>"#;
const SLIDE_MASTER_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="../theme/theme1.xml"/></Relationships>"#;
const SLIDE_LAYOUT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="../slideMasters/slideMaster1.xml"/></Relationships>"#;
const SLIDE_MASTER: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><p:sldMaster xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr></p:spTree></p:cSld><p:clrMap accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" bg1="lt1" bg2="lt2" folHlink="folHlink" hlink="hlink" tx1="dk1" tx2="dk2"/><p:sldLayoutIdLst><p:sldLayoutId id="1" r:id="rId1"/></p:sldLayoutIdLst><p:txStyles><p:titleStyle/><p:bodyStyle/><p:otherStyle/></p:txStyles></p:sldMaster>"#;
const SLIDE_LAYOUT: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><p:sldLayout xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" type="blank" preserve="1"><p:cSld name="Blank"><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr></p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>"#;
const THEME: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name=""#,
    crate::brand::product_name!(),
    r#" Print"><a:themeElements><a:clrScheme name=""#,
    crate::brand::product_name!(),
    r#" Print"><a:dk1><a:srgbClr val="16191A"/></a:dk1><a:lt1><a:srgbClr val="FFFFFF"/></a:lt1><a:dk2><a:srgbClr val="303638"/></a:dk2><a:lt2><a:srgbClr val="F5F6F6"/></a:lt2><a:accent1><a:srgbClr val="0B8A62"/></a:accent1><a:accent2><a:srgbClr val="4A3AA7"/></a:accent2><a:accent3><a:srgbClr val="EDA100"/></a:accent3><a:accent4><a:srgbClr val="E87BA4"/></a:accent4><a:accent5><a:srgbClr val="2A78D6"/></a:accent5><a:accent6><a:srgbClr val="EB6834"/></a:accent6><a:hlink><a:srgbClr val="00754F"/></a:hlink><a:folHlink><a:srgbClr val="4A3AA7"/></a:folHlink></a:clrScheme><a:fontScheme name="Aptos and Noto Sans Arabic"><a:majorFont><a:latin typeface="Aptos Display"/><a:ea typeface=""/><a:cs typeface="Noto Sans Arabic"/><a:font script="Arab" typeface="Noto Sans Arabic"/></a:majorFont><a:minorFont><a:latin typeface="Aptos"/><a:ea typeface=""/><a:cs typeface="Noto Sans Arabic"/><a:font script="Arab" typeface="Noto Sans Arabic"/></a:minorFont></a:fontScheme><a:fmtScheme name=""#,
    crate::brand::product_name!(),
    r#" Print"><a:fillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:fillStyleLst><a:lnStyleLst><a:ln w="12700"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln></a:lnStyleLst><a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst><a:bgFillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>"#
);

#[cfg(test)]
mod tests {
    use std::io::Read;

    use chrono::Utc;

    use super::*;
    use crate::contracts::{
        AnswerChartKind, AxisSpec, ChartSpec, DataPoint, DatasetColumn, NumberFormat, SeriesSpec,
        SkillDataset,
    };

    #[test]
    fn pptx_is_a_deterministic_editable_ooxml_package() {
        let dataset = SkillDataset {
            columns: vec![DatasetColumn {
                id: "metric".into(),
                label: "Metric".into(),
                unit: None,
            }],
            rows: vec![vec![CellValue::Exact {
                value: "125".into(),
                card_id: None,
            }]],
            provenance: Vec::new(),
            gaps: Vec::new(),
            charts: Vec::new(),
            computed_at: Utc::now(),
            methodology: "Resolved locally".into(),
        };
        let first = render("Board pack", &dataset).unwrap();
        let second = render("Board pack", &dataset).unwrap();
        assert_eq!(first, second);
        assert!(first.starts_with(b"PK"));
        let mut package = zip::ZipArchive::new(Cursor::new(first)).unwrap();
        let mut slide = String::new();
        package
            .by_name("ppt/slides/slide2.xml")
            .unwrap()
            .read_to_string(&mut slide)
            .unwrap();
        assert!(slide.contains("125"));
        assert!(slide.contains("Exact local values"));
        assert!(slide.contains("<a:tbl>"));
        assert!(slide.contains(r#"<a:srgbClr val="FFFFFF"/>"#));
        assert!(!slide.contains("  ·  "));
    }

    #[test]
    fn pptx_chart_is_native_editable_and_preserves_exact_labels() {
        let chart = ChartSpec::new(
            "revenue".into(),
            AnswerChartKind::Bar,
            "Verified revenue".into(),
            AxisSpec {
                id: "period".into(),
                label: "Period".into(),
                unit: None,
            },
            vec![AxisSpec {
                id: "revenue".into(),
                label: "Revenue".into(),
                unit: Some("SARm".into()),
            }],
            vec![SeriesSpec {
                id: "revenue".into(),
                label: "Revenue".into(),
                points: vec![
                    DataPoint {
                        x: "FY2023".into(),
                        x_ordinal: 0,
                        y: Some("118,402".into()),
                        card_id: Some("card-1".into()),
                    },
                    DataPoint {
                        x: "FY2024".into(),
                        x_ordinal: 1,
                        y: Some("125000".into()),
                        card_id: Some("card-2".into()),
                    },
                ],
                kind_override: None,
                axis: 0,
            }],
            NumberFormat {
                unit: Some("SARm".into()),
                decimals: Some(0),
                preserve_exact: true,
            },
            "Annual report, page 41".into(),
            vec!["card-1".into(), "card-2".into()],
        );
        let dataset = SkillDataset {
            columns: Vec::new(),
            rows: Vec::new(),
            provenance: Vec::new(),
            gaps: Vec::new(),
            charts: vec![chart],
            computed_at: Utc::now(),
            methodology: "Resolved locally".into(),
        };
        let bytes = render("Board pack", &dataset).unwrap();
        let mut package = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut content_types = String::new();
        package
            .by_name("[Content_Types].xml")
            .unwrap()
            .read_to_string(&mut content_types)
            .unwrap();
        assert!(content_types.contains("drawingml.chart+xml"));
        let mut chart_xml = String::new();
        package
            .by_name("ppt/charts/chart1.xml")
            .unwrap()
            .read_to_string(&mut chart_xml)
            .unwrap();
        assert!(chart_xml.contains("<c:barChart>"));
        assert!(chart_xml.contains("<c:numCache>"));
        assert!(chart_xml.contains("118,402"));
        assert!(chart_xml.contains(r#"<c:crossesAt val="0"/>"#));
        let mut workbook = Vec::new();
        package
            .by_name("ppt/embeddings/Microsoft_Excel_Worksheet1.xlsx")
            .unwrap()
            .read_to_end(&mut workbook)
            .unwrap();
        assert!(workbook.starts_with(b"PK"));
    }
}
