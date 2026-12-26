use rust_decimal::prelude::ToPrimitive;
use rust_xlsxwriter::{Chart, ChartType, Color, Format, FormatAlign, Formula, Workbook};

use crate::contracts::{AnswerChartKind, CellValue, SkillDataset};
use crate::documents::ComposedDocument;

use super::layout::{
    Fixed,
    chart_scene::{ChartScene, SceneRect, parse_decimal},
};

pub fn render(title: &str, dataset: &SkillDataset) -> Result<Vec<u8>, String> {
    render_internal(title, dataset, None)
}

pub fn render_document(document: &ComposedDocument) -> Result<Vec<u8>, String> {
    let dataset = document.as_dataset();
    render_internal(&document.masthead.title, &dataset, Some(document))
}

fn render_internal(
    title: &str,
    dataset: &SkillDataset,
    composed: Option<&ComposedDocument>,
) -> Result<Vec<u8>, String> {
    let mut workbook = Workbook::new();
    let header = Format::new()
        .set_bold()
        .set_font_color(Color::RGB(0x4A5257))
        .set_background_color(Color::RGB(0xF5F6F6))
        .set_align(FormatAlign::Left);
    let title_format = Format::new()
        .set_bold()
        .set_font_size(18)
        .set_font_color(Color::RGB(0x16191A));
    let number_format = Format::new()
        .set_num_format("#,##0.############")
        .set_align(FormatAlign::Right);
    if let Some(document) = composed {
        add_summary_sheet(
            &mut workbook,
            document,
            &header,
            &title_format,
            &number_format,
        )?;
    }
    {
        let worksheet = workbook.add_worksheet();
        worksheet
            .set_name(if composed.is_some() {
                "Data"
            } else {
                "Resolved data"
            })
            .map_err(|error| error.to_string())?;
        worksheet
            .write_string_with_format(0, 0, title, &title_format)
            .map_err(|error| error.to_string())?;
        for (column, spec) in dataset.columns.iter().enumerate() {
            worksheet
                .write_string_with_format(2, column as u16, &spec.label, &header)
                .map_err(|error| error.to_string())?;
            worksheet
                .set_column_width(column as u16, column_width(dataset, column))
                .map_err(|error| error.to_string())?;
        }
        for (offset, row) in dataset.rows.iter().enumerate() {
            for (column, cell) in row.iter().enumerate() {
                match cell {
                    CellValue::Exact { value, .. } => {
                        if let Some(value) = parse_decimal(value).and_then(|value| value.to_f64()) {
                            worksheet
                                .write_number_with_format(
                                    (offset + 3) as u32,
                                    column as u16,
                                    value,
                                    &number_format,
                                )
                                .map_err(|error| error.to_string())?;
                        } else {
                            worksheet
                                .write_string((offset + 3) as u32, column as u16, cell_text(cell))
                                .map_err(|error| error.to_string())?;
                        }
                    }
                    CellValue::Derived { value, expression } => {
                        let formula = Formula::new(expression).set_result(value);
                        worksheet
                            .write_formula_with_format(
                                (offset + 3) as u32,
                                column as u16,
                                formula,
                                &number_format,
                            )
                            .map_err(|error| error.to_string())?;
                    }
                    CellValue::Missing { .. } => {
                        worksheet
                            .write_string((offset + 3) as u32, column as u16, "—")
                            .map_err(|error| error.to_string())?;
                    }
                    CellValue::Text { value } => {
                        worksheet
                            .write_string((offset + 3) as u32, column as u16, value)
                            .map_err(|error| error.to_string())?;
                    }
                }
            }
        }
        if !dataset.columns.is_empty() {
            worksheet
                .autofilter(
                    2,
                    0,
                    dataset.rows.len() as u32 + 2,
                    dataset.columns.len() as u16 - 1,
                )
                .map_err(|error| error.to_string())?;
            worksheet
                .set_freeze_panes(3, 0)
                .map_err(|error| error.to_string())?;
        }
        let methodology_row = dataset.rows.len() as u32 + 5;
        worksheet
            .write_string_with_format(methodology_row, 0, "Method", &header)
            .map_err(|error| error.to_string())?;
        worksheet
            .write_string(methodology_row + 1, 0, &dataset.methodology)
            .map_err(|error| error.to_string())?;
        worksheet
            .set_row_height(methodology_row + 1, 42)
            .map_err(|error| error.to_string())?;
    }
    if let Some(document) = composed {
        add_composed_sources_sheet(&mut workbook, document, &header)?;
        add_gaps_sheet(&mut workbook, document, &header)?;
    } else {
        add_sources_sheet(&mut workbook, dataset, &header)?;
    }
    add_charts_sheet(&mut workbook, dataset, &header, &number_format)?;
    workbook.save_to_buffer().map_err(|error| error.to_string())
}

fn add_summary_sheet(
    workbook: &mut Workbook,
    document: &ComposedDocument,
    header: &Format,
    title: &Format,
    number: &Format,
) -> Result<(), String> {
    let worksheet = workbook.add_worksheet();
    worksheet
        .set_name("Summary")
        .map_err(|error| error.to_string())?;
    worksheet
        .write_string_with_format(0, 0, &document.masthead.title, title)
        .map_err(|error| error.to_string())?;
    worksheet
        .write_string(1, 0, &document.masthead.subtitle)
        .map_err(|error| error.to_string())?;
    for (index, item) in document.masthead.meta.iter().enumerate() {
        worksheet
            .write_string_with_format(3, index as u16, &item.label, header)
            .map_err(|error| error.to_string())?;
        worksheet
            .write_string(4, index as u16, &item.value)
            .map_err(|error| error.to_string())?;
        worksheet
            .set_column_width(index as u16, 24)
            .map_err(|error| error.to_string())?;
    }
    for (index, figure) in document.key_figures.iter().enumerate() {
        worksheet
            .write_string_with_format(7, index as u16, &figure.label, header)
            .map_err(|error| error.to_string())?;
        if let Some(value) = parse_decimal(&figure.value).and_then(|value| value.to_f64()) {
            worksheet
                .write_number_with_format(8, index as u16, value, number)
                .map_err(|error| error.to_string())?;
        } else {
            worksheet
                .write_string(8, index as u16, &figure.value)
                .map_err(|error| error.to_string())?;
        }
    }
    worksheet
        .write_string_with_format(11, 0, "Verification", header)
        .map_err(|error| error.to_string())?;
    worksheet
        .write_string(
            12,
            0,
            format!(
                "{} of {} claims verified · {} of {} cards cited · figures written by a model: none",
                document.verification.claims_verified,
                document.verification.claims_total,
                document.verification.cards_cited,
                document.verification.cards_total,
            ),
        )
        .map_err(|error| error.to_string())?;
    worksheet
        .write_string_with_format(14, 0, "Method", header)
        .map_err(|error| error.to_string())?;
    worksheet
        .write_string(15, 0, &document.method)
        .map_err(|error| error.to_string())?;
    worksheet
        .set_row_height(15, 42)
        .map_err(|error| error.to_string())?;
    Ok(())
}

fn add_composed_sources_sheet(
    workbook: &mut Workbook,
    document: &ComposedDocument,
    header: &Format,
) -> Result<(), String> {
    let worksheet = workbook.add_worksheet();
    worksheet
        .set_name("Sources")
        .map_err(|error| error.to_string())?;
    for (column, label) in [
        "Number",
        "Label",
        "Document",
        "Locator",
        "Retrieved",
        "Link",
        "Card ID",
    ]
    .iter()
    .enumerate()
    {
        worksheet
            .write_string_with_format(0, column as u16, *label, header)
            .map_err(|error| error.to_string())?;
    }
    for (index, source) in document.sources.iter().enumerate() {
        let row = index as u32 + 1;
        worksheet
            .write_number(row, 0, f64::from(source.number))
            .map_err(|error| error.to_string())?;
        worksheet
            .write_string(row, 1, &source.label)
            .map_err(|error| error.to_string())?;
        worksheet
            .write_string(row, 2, &source.document_title)
            .map_err(|error| error.to_string())?;
        worksheet
            .write_string(row, 3, &source.locator)
            .map_err(|error| error.to_string())?;
        worksheet
            .write_string(row, 4, source.retrieved_at.to_rfc3339())
            .map_err(|error| error.to_string())?;
        worksheet
            .write_string(row, 5, source.link.as_deref().unwrap_or("—"))
            .map_err(|error| error.to_string())?;
        worksheet
            .write_string(row, 6, &source.card_id)
            .map_err(|error| error.to_string())?;
    }
    for (column, width) in [10.0, 38.0, 28.0, 16.0, 24.0, 42.0, 22.0]
        .into_iter()
        .enumerate()
    {
        worksheet
            .set_column_width(column as u16, width)
            .map_err(|error| error.to_string())?;
    }
    worksheet
        .set_freeze_panes(1, 0)
        .map_err(|error| error.to_string())?;
    Ok(())
}

fn add_gaps_sheet(
    workbook: &mut Workbook,
    document: &ComposedDocument,
    header: &Format,
) -> Result<(), String> {
    if document.gaps.is_empty() {
        return Ok(());
    }
    let worksheet = workbook.add_worksheet();
    worksheet
        .set_name("Gaps")
        .map_err(|error| error.to_string())?;
    for (column, label) in ["Item", "Reason", "How to resolve"].iter().enumerate() {
        worksheet
            .write_string_with_format(0, column as u16, *label, header)
            .map_err(|error| error.to_string())?;
    }
    for (index, gap) in document.gaps.iter().enumerate() {
        let row = index as u32 + 1;
        worksheet
            .write_string(row, 0, &gap.item)
            .map_err(|error| error.to_string())?;
        worksheet
            .write_string(row, 1, &gap.reason)
            .map_err(|error| error.to_string())?;
        worksheet
            .write_string(
                row,
                2,
                gap.resolve.as_deref().unwrap_or("Analyst review required"),
            )
            .map_err(|error| error.to_string())?;
    }
    for (column, width) in [28.0, 42.0, 42.0].into_iter().enumerate() {
        worksheet
            .set_column_width(column as u16, width)
            .map_err(|error| error.to_string())?;
    }
    worksheet
        .set_freeze_panes(1, 0)
        .map_err(|error| error.to_string())?;
    Ok(())
}

fn column_width(dataset: &SkillDataset, column: usize) -> f64 {
    let header = dataset
        .columns
        .get(column)
        .map_or(8, |spec| spec.label.chars().count());
    let body = dataset
        .rows
        .iter()
        .filter_map(|row| row.get(column))
        .map(|cell| cell_text(cell).chars().count())
        .max()
        .unwrap_or(0);
    (header.max(body) as f64 + 2.0).clamp(10.0, 42.0)
}

fn add_sources_sheet(
    workbook: &mut Workbook,
    dataset: &SkillDataset,
    header: &Format,
) -> Result<(), String> {
    let worksheet = workbook.add_worksheet();
    worksheet
        .set_name("Sources")
        .map_err(|error| error.to_string())?;
    for (column, label) in ["Label", "Document", "Page", "Retrieved", "Card ID"]
        .iter()
        .enumerate()
    {
        worksheet
            .write_string_with_format(0, column as u16, *label, header)
            .map_err(|error| error.to_string())?;
    }
    for (row, card) in dataset.provenance.iter().enumerate() {
        let row = row as u32 + 1;
        worksheet
            .write_string(row, 0, &card.label)
            .map_err(|error| error.to_string())?;
        worksheet
            .write_string(
                row,
                1,
                card.citation
                    .as_ref()
                    .map_or("—", |citation| citation.document_id.as_str()),
            )
            .map_err(|error| error.to_string())?;
        if let Some(citation) = &card.citation {
            worksheet
                .write_number(row, 2, f64::from(citation.page))
                .map_err(|error| error.to_string())?;
            worksheet
                .write_string(row, 3, citation.record_as_of.to_rfc3339())
                .map_err(|error| error.to_string())?;
        }
        worksheet
            .write_string(row, 4, &card.id)
            .map_err(|error| error.to_string())?;
    }
    for (column, width) in [32.0, 28.0, 10.0, 24.0, 22.0].into_iter().enumerate() {
        worksheet
            .set_column_width(column as u16, width)
            .map_err(|error| error.to_string())?;
    }
    worksheet
        .set_freeze_panes(1, 0)
        .map_err(|error| error.to_string())?;
    Ok(())
}

fn add_charts_sheet(
    workbook: &mut Workbook,
    dataset: &SkillDataset,
    header: &Format,
    number: &Format,
) -> Result<(), String> {
    if dataset.charts.is_empty() {
        return Ok(());
    }
    let worksheet = workbook.add_worksheet();
    worksheet
        .set_name("Charts")
        .map_err(|error| error.to_string())?;
    let mut start_row = 0_u32;
    for spec in &dataset.charts {
        let Some(scene) = ChartScene::build(
            spec,
            SceneRect {
                x: Fixed::ZERO,
                y: Fixed::ZERO,
                width: Fixed::from_mm(100),
                height: Fixed::from_mm(50),
            },
        ) else {
            continue;
        };
        worksheet
            .write_string_with_format(start_row, 0, spec.title(), header)
            .map_err(|error| error.to_string())?;
        worksheet
            .write_string_with_format(start_row + 1, 0, spec.x().label.as_str(), header)
            .map_err(|error| error.to_string())?;
        for (index, series) in scene.series.iter().enumerate() {
            worksheet
                .write_string_with_format(start_row + 1, index as u16 + 1, &series.label, header)
                .map_err(|error| error.to_string())?;
        }
        for (index, category) in scene.categories.iter().enumerate() {
            let row = start_row + index as u32 + 2;
            worksheet
                .write_string(row, 0, &category.label)
                .map_err(|error| error.to_string())?;
            for (series_index, series) in scene.series.iter().enumerate() {
                let value = series
                    .bars
                    .iter()
                    .find(|bar| bar.category == category.label)
                    .map(|bar| bar.value)
                    .or_else(|| {
                        series
                            .points
                            .iter()
                            .find(|point| point.category == category.label)
                            .map(|point| point.value)
                    });
                if let Some(value) = value.and_then(|value| value.to_f64()) {
                    worksheet
                        .write_number_with_format(row, series_index as u16 + 1, value, number)
                        .map_err(|error| error.to_string())?;
                }
            }
        }
        let chart_type = match spec.kind() {
            AnswerChartKind::Bar | AnswerChartKind::GroupedBar => ChartType::Column,
            AnswerChartKind::StackedBar => ChartType::ColumnStacked,
            AnswerChartKind::Area => ChartType::Area,
            AnswerChartKind::Scatter => ChartType::ScatterStraight,
            _ => ChartType::Line,
        };
        let mut chart = Chart::new(chart_type);
        let first_data_row = start_row + 2;
        let last_data_row = first_data_row + scene.categories.len().saturating_sub(1) as u32;
        for (series_index, _) in scene.series.iter().enumerate() {
            chart
                .add_series()
                .set_categories(("Charts", first_data_row, 0, last_data_row, 0))
                .set_values((
                    "Charts",
                    first_data_row,
                    series_index as u16 + 1,
                    last_data_row,
                    series_index as u16 + 1,
                ))
                .set_name(("Charts", start_row + 1, series_index as u16 + 1));
        }
        chart.title().set_name(spec.title());
        chart.x_axis().set_name(&spec.x().label);
        if let Some(axis) = spec.y().first() {
            chart
                .y_axis()
                .set_name(axis.unit.as_deref().unwrap_or(&axis.label));
        }
        worksheet
            .insert_chart(start_row, scene.series.len() as u16 + 3, &chart)
            .map_err(|error| error.to_string())?;
        start_row += scene.categories.len().max(15) as u32 + 4;
    }
    Ok(())
}

fn cell_text(cell: &CellValue) -> &str {
    match cell {
        CellValue::Exact { value, .. }
        | CellValue::Derived { value, .. }
        | CellValue::Text { value } => value,
        CellValue::Missing { reason } => reason,
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Read};

    use chrono::Utc;

    use super::*;
    use crate::contracts::{
        AnswerChartKind, AxisSpec, ChartSpec, DataPoint, DatasetColumn, NumberFormat, SeriesSpec,
        SkillDataset,
    };

    #[test]
    fn derived_cells_are_real_excel_formulas_with_exact_cached_results() {
        let dataset = SkillDataset {
            columns: vec![DatasetColumn {
                id: "delta".into(),
                label: "Delta".into(),
                unit: None,
            }],
            rows: vec![vec![CellValue::Derived {
                value: "7".into(),
                expression: "4183000-4182993".into(),
            }]],
            provenance: Vec::new(),
            gaps: Vec::new(),
            charts: Vec::new(),
            computed_at: Utc::now(),
            methodology: "Exact decimal subtraction".into(),
        };
        let bytes = render("Formula fixture", &dataset).unwrap();
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut worksheet = String::new();
        archive
            .by_name("xl/worksheets/sheet1.xml")
            .unwrap()
            .read_to_string(&mut worksheet)
            .unwrap();
        assert!(worksheet.contains("<f>4183000-4182993</f>"));
        assert!(worksheet.contains("<v>7</v>"));
    }

    #[test]
    fn exact_values_are_numeric_and_chart_specs_become_native_charts() {
        let chart = ChartSpec::new(
            "chart-native".into(),
            AnswerChartKind::Bar,
            "Revenue".into(),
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
                        x: "FY2024".into(),
                        x_ordinal: 1,
                        y: Some("1,250 SAR".into()),
                        card_id: None,
                    },
                    DataPoint {
                        x: "FY2025".into(),
                        x_ordinal: 2,
                        y: Some("1,500 SAR".into()),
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
            "Verified source".into(),
            Vec::new(),
        );
        let dataset = SkillDataset {
            columns: vec![DatasetColumn {
                id: "value".into(),
                label: "Exact value".into(),
                unit: Some("SAR".into()),
            }],
            rows: vec![vec![CellValue::Exact {
                value: "1,250 SAR".into(),
                card_id: None,
            }]],
            provenance: Vec::new(),
            gaps: Vec::new(),
            charts: vec![chart],
            computed_at: Utc::now(),
            methodology: "Exact values stay typed".into(),
        };
        let bytes = render("Native workbook", &dataset).unwrap();
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut worksheet = String::new();
        archive
            .by_name("xl/worksheets/sheet1.xml")
            .unwrap()
            .read_to_string(&mut worksheet)
            .unwrap();
        assert!(worksheet.contains("<v>1250</v>"));
        assert!(worksheet.contains("<autoFilter"));
        assert!(worksheet.contains("<pane"));
        assert!((0..archive.len()).any(|index| {
            archive
                .by_index(index)
                .is_ok_and(|file| file.name().starts_with("xl/charts/chart"))
        }));
    }
}
