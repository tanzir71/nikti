use crate::contracts::{CellValue, SkillDataset};

use super::layout::{
    Fixed,
    chart_scene::{ChartScene, SceneAnnotation, SceneRect},
};

pub fn render(title: &str, dataset: &SkillDataset) -> String {
    if let Some(chart) = dataset.charts.first()
        && let Some(svg) = render_chart(chart)
    {
        return svg;
    }
    let row_height = 28_usize;
    let width = (dataset.columns.len().max(1) * 180).min(1440);
    let visible_rows = dataset.rows.len().min(80);
    let height = 86 + (visible_rows + 1) * row_height;
    let column_width = width / dataset.columns.len().max(1);
    let mut svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}" role="img" aria-label="{}"><rect width="100%" height="100%" fill="#111713"/><text x="16" y="28" fill="#f3f4f6" font-family="Arial,sans-serif" font-size="16" font-weight="600">{}</text><text x="16" y="50" fill="#8f9993" font-family="Arial,sans-serif" font-size="11">{}</text>"##,
        escape(title),
        escape(title),
        escape(&dataset.methodology)
    );
    for (column, spec) in dataset.columns.iter().enumerate() {
        let x = column * column_width;
        svg.push_str(&format!(
            r##"<rect x="{x}" y="64" width="{column_width}" height="{row_height}" fill="#24302c" stroke="#3b4741"/><text x="{}" y="82" fill="#d5dad7" font-family="Arial,sans-serif" font-size="11" font-weight="600">{}</text>"##,
            x + 8, escape(&spec.label)
        ));
    }
    for (row_index, row) in dataset.rows.iter().take(visible_rows).enumerate() {
        let y = 64 + (row_index + 1) * row_height;
        for (column, cell) in row.iter().take(dataset.columns.len()).enumerate() {
            let x = column * column_width;
            let fill = if row_index % 2 == 0 {
                "#151d18"
            } else {
                "#111713"
            };
            svg.push_str(&format!(
                r##"<rect x="{x}" y="{y}" width="{column_width}" height="{row_height}" fill="{fill}" stroke="#2b3530"/><text x="{}" y="{}" fill="#c3cbc6" font-family="Arial,sans-serif" font-size="10">{}</text>"##,
                x + 8, y + 18, escape(&truncate(cell_text(cell), 24))
            ));
        }
    }
    svg.push_str("</svg>");
    svg
}

fn render_chart(chart: &crate::contracts::ChartSpec) -> Option<String> {
    const HEIGHT: f32 = 540.0;
    let scene = ChartScene::build(
        chart,
        SceneRect {
            x: Fixed::from_mm(72),
            y: Fixed::from_mm(74),
            width: Fixed::from_mm(860),
            height: Fixed::from_mm(402),
        },
    )?;
    let x = |value: Fixed| value.as_mm_f32();
    let y = |value: Fixed| HEIGHT - value.as_mm_f32();
    let mut svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="960" height="540" viewBox="0 0 960 540" role="img" aria-label="{}"><rect width="960" height="540" fill="#ffffff"/><text x="24" y="28" fill="#16191a" font-family="Arial,sans-serif" font-size="17" font-weight="600">{}</text><text x="24" y="48" fill="#4a5257" font-family="Arial,sans-serif" font-size="10">{}</text>"##,
        escape(chart.title()),
        escape(chart.title()),
        escape(&scene.subtitle)
    );
    for tick in &scene.ticks {
        let stroke = if tick.y == scene.zero_y {
            "#9aa1a6"
        } else {
            "#e3e6e7"
        };
        svg.push_str(&format!(
            r##"<line x1="{:.2}" y1="{:.2}" x2="{:.2}" y2="{:.2}" stroke="{stroke}" stroke-width="{}"/><text x="{:.2}" y="{:.2}" fill="#5f676c" font-family="Arial,sans-serif" font-size="10" text-anchor="end">{}</text>"##,
            x(scene.plot.x),
            y(tick.y),
            x(scene.plot.x + scene.plot.width),
            y(tick.y),
            if tick.y == scene.zero_y { 1.0 } else { 0.6 },
            x(scene.plot.x) - 8.0,
            y(tick.y) + 3.0,
            escape(&tick.label),
        ));
    }
    svg.push_str(&format!(
        r##"<line x1="{:.2}" y1="{:.2}" x2="{:.2}" y2="{:.2}" stroke="#9aa1a6"/>"##,
        x(scene.plot.x),
        y(scene.plot.y),
        x(scene.plot.x),
        y(scene.plot.y + scene.plot.height),
    ));
    for series in &scene.series {
        for bar in &series.bars {
            let color = color_hex(bar.color.light_rgb());
            let top = y(bar.rect.y + bar.rect.height);
            svg.push_str(&format!(
                r##"<rect x="{:.2}" y="{top:.2}" width="{:.2}" height="{:.2}" rx="2" fill="{color}"><title>{}: {}</title></rect>"##,
                x(bar.rect.x),
                bar.rect.width.as_mm_f32(),
                bar.rect.height.as_mm_f32(),
                escape(&bar.category),
                escape(&bar.exact),
            ));
            if bar.show_value {
                svg.push_str(&format!(
                    r##"<text x="{:.2}" y="{:.2}" fill="#16191a" font-family="Arial,sans-serif" font-size="10" text-anchor="middle">{}</text>"##,
                    x(bar.rect.x + bar.rect.width.half()),
                    if bar.value.is_sign_negative() { y(bar.rect.y) + 14.0 } else { top - 6.0 },
                    escape(&bar.exact),
                ));
            }
        }
        if series.points.len() >= 2 {
            svg.push_str(&format!(
                r##"<polyline fill="none" stroke="{}" stroke-width="2" points="{}"/>"##,
                color_hex(series.color.light_rgb()),
                series
                    .points
                    .iter()
                    .map(|point| format!("{:.2},{:.2}", x(point.x), y(point.y)))
                    .collect::<Vec<_>>()
                    .join(" "),
            ));
        }
        for point in &series.points {
            svg.push_str(&format!(
                r##"<circle cx="{:.2}" cy="{:.2}" r="4" fill="{}"><title>{}: {}</title></circle>"##,
                x(point.x),
                y(point.y),
                color_hex(series.color.light_rgb()),
                escape(&point.category),
                escape(&point.exact),
            ));
            if point.show_value {
                svg.push_str(&format!(
                    r##"<text x="{:.2}" y="{:.2}" fill="#16191a" font-family="Arial,sans-serif" font-size="10" text-anchor="middle">{}</text>"##,
                    x(point.x),
                    y(point.y) - 8.0,
                    escape(&point.exact),
                ));
            }
        }
    }
    for category in &scene.categories {
        svg.push_str(&format!(
            r##"<text x="{:.2}" y="{:.2}" fill="#5f676c" font-family="Arial,sans-serif" font-size="10" text-anchor="middle">{}</text>"##,
            x(category.x),
            y(scene.plot.y) + 22.0,
            escape(&truncate(&category.label, 18)),
        ));
    }
    for annotation in &scene.annotations {
        match annotation {
            SceneAnnotation::Point { x: ax, y: ay, label } => svg.push_str(&format!(
                r##"<circle cx="{:.2}" cy="{:.2}" r="5" fill="#b57b13"><title>{}</title></circle>"##,
                x(*ax), y(*ay), escape(label)
            )),
            SceneAnnotation::Vertical { x: ax, label } => svg.push_str(&format!(
                r##"<line x1="{:.2}" y1="{:.2}" x2="{:.2}" y2="{:.2}" stroke="#b57b13" stroke-dasharray="4 4"/><text x="{:.2}" y="{:.2}" fill="#9a6700" font-family="Arial,sans-serif" font-size="9">{}</text>"##,
                x(*ax), y(scene.plot.y + scene.plot.height), x(*ax), y(scene.plot.y), x(*ax) + 4.0, y(scene.plot.y + scene.plot.height) + 12.0, escape(label)
            )),
            SceneAnnotation::Horizontal { y: ay, label } => svg.push_str(&format!(
                r##"<line x1="{:.2}" y1="{:.2}" x2="{:.2}" y2="{:.2}" stroke="#b57b13" stroke-dasharray="4 4"/><text x="{:.2}" y="{:.2}" fill="#9a6700" font-family="Arial,sans-serif" font-size="9" text-anchor="end">{}</text>"##,
                x(scene.plot.x), y(*ay), x(scene.plot.x + scene.plot.width), y(*ay), x(scene.plot.x + scene.plot.width) - 4.0, y(*ay) - 4.0, escape(label)
            )),
        }
    }
    let mut legend_x = x(scene.plot.x);
    for item in &scene.legend {
        svg.push_str(&format!(
            r##"<rect x="{legend_x:.2}" y="54" width="10" height="10" fill="{}"/><text x="{:.2}" y="63" fill="#4a5257" font-family="Arial,sans-serif" font-size="9">{}</text>"##,
            color_hex(item.color.light_rgb()),
            legend_x + 14.0,
            escape(&item.label),
        ));
        legend_x += 28.0 + item.label.chars().count() as f32 * 6.0;
    }
    svg.push_str(&format!(
        r##"<text x="24" y="526" fill="#5f676c" font-family="Arial,sans-serif" font-size="9">{}</text>"##,
        escape(chart.source_note()),
    ));
    svg.push_str("</svg>");
    Some(svg)
}

fn color_hex(color: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", color[0], color[1], color[2])
}

fn cell_text(cell: &CellValue) -> &str {
    match cell {
        CellValue::Exact { value, .. }
        | CellValue::Derived { value, .. }
        | CellValue::Text { value } => value,
        CellValue::Missing { reason } => reason,
    }
}

fn truncate(value: &str, max: usize) -> String {
    let mut chars = value.chars();
    let prefix = chars.by_ref().take(max).collect::<String>();
    if chars.next().is_some() {
        format!("{prefix}…")
    } else {
        prefix
    }
}

fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contracts::{
        Annotation, AnswerChartKind, AxisSpec, ChartSpec, DataPoint, NumberFormat, SeriesSpec,
    };
    use chrono::Utc;

    #[test]
    fn escapes_untrusted_cells() {
        let dataset = SkillDataset {
            columns: Vec::new(),
            rows: vec![vec![CellValue::Text {
                value: "<script>".into(),
            }]],
            provenance: Vec::new(),
            gaps: Vec::new(),
            charts: Vec::new(),
            computed_at: Utc::now(),
            methodology: "safe & local".into(),
        };
        let output = render("Title", &dataset);
        assert!(!output.contains("<script>"));
        assert!(output.contains("safe &amp; local"));
    }

    #[test]
    fn chart_svg_paints_deterministic_annotation_lines() {
        let chart = ChartSpec::new(
            "chart-annotation".into(),
            AnswerChartKind::Line,
            "Annotated trend".into(),
            AxisSpec {
                id: "period".into(),
                label: "Period".into(),
                unit: None,
            },
            vec![AxisSpec {
                id: "value".into(),
                label: "Value".into(),
                unit: Some("SAR".into()),
            }],
            vec![SeriesSpec {
                id: "value".into(),
                label: "Value".into(),
                points: vec![
                    DataPoint {
                        x: "FY2023".into(),
                        x_ordinal: 1,
                        y: Some("10 SAR".into()),
                        card_id: None,
                    },
                    DataPoint {
                        x: "FY2024".into(),
                        x_ordinal: 2,
                        y: Some("20 SAR".into()),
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
            "2 sources".into(),
            Vec::new(),
        )
        .with_annotations(vec![Annotation {
            label: "Target".into(),
            x: None,
            y: Some("15 SAR".into()),
        }]);
        let dataset = SkillDataset {
            columns: Vec::new(),
            rows: Vec::new(),
            provenance: Vec::new(),
            gaps: Vec::new(),
            charts: vec![chart],
            computed_at: Utc::now(),
            methodology: "exact".into(),
        };
        let output = render("Annotated", &dataset);
        assert!(output.contains("stroke-dasharray=\"4 4\""));
        assert!(output.contains(">Target</text>"));
    }
}
