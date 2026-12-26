use hayro::{
    RenderCache, RenderSettings, hayro_interpret::InterpreterSettings, hayro_syntax::Pdf,
    render as render_pdf, vello_cpu::color::palette::css::WHITE,
};

use crate::contracts::SkillDataset;

pub fn render_chart(chart: &crate::contracts::ChartSpec) -> Result<Vec<u8>, String> {
    let bytes = super::pdf::render_chart(chart)?;
    let document = Pdf::new(bytes).map_err(|error| format!("chart PDF parse failed: {error:?}"))?;
    let page = document
        .pages()
        .first()
        .ok_or_else(|| "chart PDF did not contain a page".to_owned())?;
    let pixmap = render_pdf(
        page,
        &RenderCache::new(),
        &InterpreterSettings::default(),
        &RenderSettings {
            x_scale: 2.0,
            y_scale: 2.0,
            bg_color: WHITE,
            ..RenderSettings::default()
        },
    );
    pixmap
        .into_png()
        .map_err(|error| format!("chart PNG serialization failed: {error}"))
}

pub fn render_pdf_thumbnail(bytes: &[u8], width: u16) -> Result<Vec<u8>, String> {
    let document = Pdf::new(bytes.to_vec())
        .map_err(|error| format!("document PDF parse failed: {error:?}"))?;
    let page = document
        .pages()
        .first()
        .ok_or_else(|| "document PDF did not contain a page".to_owned())?;
    let (page_width, page_height) = page.render_dimensions();
    if page_width <= 0.0 || page_height <= 0.0 {
        return Err("document PDF has invalid page dimensions".into());
    }
    let scale = f32::from(width) / page_width;
    let height = (page_height * scale).ceil().clamp(1.0, f32::from(u16::MAX)) as u16;
    let pixmap = render_pdf(
        page,
        &RenderCache::new(),
        &InterpreterSettings::default(),
        &RenderSettings {
            x_scale: scale,
            y_scale: scale,
            width: Some(width),
            height: Some(height),
            bg_color: WHITE,
        },
    );
    pixmap
        .into_png()
        .map_err(|error| format!("document thumbnail serialization failed: {error}"))
}

pub fn render(dataset: &SkillDataset) -> Result<Vec<u8>, String> {
    let chart = dataset
        .charts
        .first()
        .ok_or_else(|| "a PNG chart requires at least one verified ChartSpec".to_owned())?;
    render_chart(chart)
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;
    use crate::contracts::{
        AnswerChartKind, AxisSpec, ChartSpec, DataPoint, NumberFormat, SeriesSpec,
    };

    #[test]
    fn chart_png_is_light_and_twice_density() {
        let chart = ChartSpec::new(
            "png-chart".into(),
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
                        y: Some("100".into()),
                        card_id: None,
                    },
                    DataPoint {
                        x: "FY2025".into(),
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
            "Verified source".into(),
            Vec::new(),
        );
        let bytes = render_chart(&chart).unwrap();
        let decoder = png::Decoder::new(Cursor::new(bytes));
        let reader = decoder.read_info().unwrap();
        let info = reader.info();
        assert_eq!((info.width, info.height), (1_600, 560));
        assert_eq!(info.color_type, png::ColorType::Rgba);
    }

    #[test]
    fn document_thumbnail_is_320_pixels_wide() {
        let dataset = SkillDataset {
            columns: Vec::new(),
            rows: Vec::new(),
            provenance: Vec::new(),
            gaps: Vec::new(),
            charts: Vec::new(),
            computed_at: chrono::DateTime::<chrono::Utc>::UNIX_EPOCH,
            methodology: "Deterministic thumbnail fixture".into(),
        };
        let pdf = super::super::pdf::render("Thumbnail fixture", &dataset).unwrap();
        let bytes = render_pdf_thumbnail(&pdf, 320).unwrap();
        let decoder = png::Decoder::new(Cursor::new(bytes));
        let reader = decoder.read_info().unwrap();
        assert_eq!(reader.info().width, 320);
        assert!(reader.info().height > 320);
    }
}
