use printpdf::{
    Actions, Codepoint, Color, ColorArray, Line, LinePoint, LinkAnnotation, Mm, Op, PaintMode,
    PdfFontHandle, Point, Pt, Rect, Rgb, TextItem, TextMatrix,
};
use std::collections::BTreeMap;

use super::{
    Fixed, TextAlign,
    chart_scene::{ChartScene, SceneAnnotation, SceneRect},
    font::{Direction, FontEngine, FontFace, ShapedRun},
    paginate::PlacedPage,
};

pub struct FontHandles {
    pub primary: PdfFontHandle,
    pub primary_bold: PdfFontHandle,
    pub fallback: PdfFontHandle,
    pub fallback_bold: PdfFontHandle,
}

impl FontHandles {
    fn for_face(&self, face: FontFace) -> &PdfFontHandle {
        match face {
            FontFace::Primary => &self.primary,
            FontFace::PrimaryBold => &self.primary_bold,
            FontFace::Fallback => &self.fallback,
            FontFace::FallbackBold => &self.fallback_bold,
        }
    }
}

pub fn paint_page(page: &PlacedPage, fonts: &mut FontEngine, font: &PdfFontHandle) -> Vec<Op> {
    paint_page_with_fonts(
        page,
        fonts,
        &FontHandles {
            primary: font.clone(),
            primary_bold: font.clone(),
            fallback: font.clone(),
            fallback_bold: font.clone(),
        },
    )
}

pub fn paint_page_with_fonts(
    page: &PlacedPage,
    fonts: &mut FontEngine,
    handles: &FontHandles,
) -> Vec<Op> {
    paint_page_with_handles_and_mapper(page, fonts, handles, None)
}

pub fn paint_page_with_mapper(
    page: &PlacedPage,
    fonts: &mut FontEngine,
    font: &PdfFontHandle,
    glyph_mapper: Option<&subsetter::GlyphRemapper>,
) -> Vec<Op> {
    paint_page_with_handles_and_mapper(
        page,
        fonts,
        &FontHandles {
            primary: font.clone(),
            primary_bold: font.clone(),
            fallback: font.clone(),
            fallback_bold: font.clone(),
        },
        glyph_mapper,
    )
}

fn paint_page_with_handles_and_mapper(
    page: &PlacedPage,
    fonts: &mut FontEngine,
    handles: &FontHandles,
    glyph_mapper: Option<&subsetter::GlyphRemapper>,
) -> Vec<Op> {
    let mut operations = Vec::new();
    let mut mcid = 0_i64;
    if page.number == 1
        && page
            .fragments
            .iter()
            .any(|fragment| fragment.block_id == "cover")
    {
        let mut brand = Rect::from_xywh(
            Mm(0.0).into_pt(),
            Mm(295.6).into_pt(),
            Mm(210.0).into_pt(),
            Mm(1.4).into_pt(),
        );
        brand.mode = Some(PaintMode::Fill);
        operations.push(Op::SaveGraphicsState);
        operations.push(Op::SetFillColor {
            col: rgb(crate::skills::render::theme::PRINT_ACCENT_MARK_RGB),
        });
        operations.push(Op::DrawPolygon {
            polygon: brand.to_polygon(),
        });
        operations.push(Op::RestoreGraphicsState);
    }
    for fragment in &page.fragments {
        if fragment.text.is_empty() {
            continue;
        }
        if fragment.kind == super::paginate::FragmentKind::Callout {
            let mut background = Rect::from_xywh(
                Mm((fragment.x - Fixed::from_mm(1)).as_mm_f32()).into_pt(),
                Mm((fragment.y - Fixed::from_mm(1)).as_mm_f32()).into_pt(),
                Mm((fragment.width + Fixed::from_mm(2)).as_mm_f32()).into_pt(),
                Mm((fragment.height + Fixed::from_mm(2)).as_mm_f32()).into_pt(),
            );
            background.mode = Some(PaintMode::Fill);
            operations.push(Op::SaveGraphicsState);
            operations.push(Op::SetFillColor {
                col: rgb([255, 248, 230]),
            });
            operations.push(Op::DrawPolygon {
                polygon: background.to_polygon(),
            });
            operations.push(Op::SetOutlineColor {
                col: rgb([237, 161, 0]),
            });
            operations.push(Op::SetOutlineThickness { pt: Pt(1.2) });
            operations.push(Op::DrawLine {
                line: vector_line(&[
                    (
                        fragment.x - Fixed::from_mm(1),
                        fragment.y - Fixed::from_mm(1),
                    ),
                    (
                        fragment.x - Fixed::from_mm(1),
                        fragment.y + fragment.height + Fixed::from_mm(1),
                    ),
                ]),
            });
            operations.push(Op::RestoreGraphicsState);
        }
        let mut properties = BTreeMap::new();
        properties.insert("MCID".to_owned(), printpdf::DictItem::Int(mcid));
        operations.push(Op::BeginMarkedContentWithProperties {
            tag: match fragment.kind {
                super::paginate::FragmentKind::Heading => "H1",
                super::paginate::FragmentKind::Paragraph
                | super::paginate::FragmentKind::Callout
                | super::paginate::FragmentKind::Toc
                | super::paginate::FragmentKind::Footnote => "P",
                super::paginate::FragmentKind::TableHeader => "TH",
                super::paginate::FragmentKind::TableRow
                | super::paginate::FragmentKind::TableFooter => "TD",
                super::paginate::FragmentKind::Chart | super::paginate::FragmentKind::Figure => {
                    "Figure"
                }
                super::paginate::FragmentKind::Header | super::paginate::FragmentKind::Footer => {
                    "Artifact"
                }
            }
            .into(),
            properties: printpdf::DictItem::Dict { map: properties },
        });
        mcid += 1;
        if let Some(chart) = &fragment.chart {
            paint_chart(
                &mut operations,
                fragment,
                chart,
                fonts,
                handles,
                glyph_mapper,
            );
        }
        let is_table = matches!(
            fragment.kind,
            super::paginate::FragmentKind::TableHeader
                | super::paginate::FragmentKind::TableRow
                | super::paginate::FragmentKind::TableFooter
        );
        if is_table {
            let header = fragment.kind == super::paginate::FragmentKind::TableHeader;
            operations.push(Op::SaveGraphicsState);
            operations.push(Op::SetOutlineColor {
                col: rgb(if header {
                    crate::skills::render::theme::PRINT_RULE_STRONG_RGB
                } else {
                    crate::skills::render::theme::PRINT_RULE_RGB
                }),
            });
            operations.push(Op::SetOutlineThickness {
                pt: Pt(if header { 0.75 } else { 0.25 }),
            });
            operations.push(Op::DrawLine {
                line: vector_line(&[
                    (fragment.x, fragment.y),
                    (fragment.x + fragment.width, fragment.y),
                ]),
            });
            operations.push(Op::RestoreGraphicsState);
        }
        let inset = if is_table {
            Fixed::from_mm(2)
        } else {
            Fixed::ZERO
        };
        let content_x = fragment.x + inset;
        let content_width = fragment.width - inset - inset;
        operations.push(Op::StartTextSection);
        operations.push(Op::SetFillColor {
            col: rgb(
                if fragment.kind == super::paginate::FragmentKind::TableHeader {
                    crate::skills::render::theme::PRINT_INK2_RGB
                } else {
                    crate::skills::render::theme::PRINT_INK_RGB
                },
            ),
        });
        let text_lines = if is_table {
            fragment.text.split('\n').collect::<Vec<_>>()
        } else {
            vec![fragment.text.as_str()]
        };
        let bold = matches!(
            fragment.kind,
            super::paginate::FragmentKind::Heading
                | super::paginate::FragmentKind::TableHeader
                | super::paginate::FragmentKind::Chart
        );
        for (index, text) in text_lines.iter().enumerate() {
            let line = if bold {
                fonts.shape_line_bold(text, fragment.size_tenths)
            } else {
                fonts.shape_line(text, fragment.size_tenths)
            };
            let line_x = match fragment.align {
                TextAlign::Start if line.base_direction == Direction::Rtl => {
                    content_x + (content_width - line.width)
                }
                TextAlign::Start => content_x,
                TextAlign::Center => content_x + (content_width - line.width).half(),
                TextAlign::End => content_x + (content_width - line.width),
            };
            let baseline = if fragment.chart.is_some() {
                fragment.y + fragment.height - Fixed::from_mm(6)
            } else if is_table {
                fragment.y
                    + Fixed::from_mm_f32(1.2)
                    + Fixed::from_mm_f32((text_lines.len().saturating_sub(index + 1) as f32) * 3.5)
            } else {
                fragment.y
            };
            for run in &line.runs {
                paint_run(
                    &mut operations,
                    run,
                    handles,
                    line_x + run.visual_offset,
                    baseline,
                    glyph_mapper,
                );
            }
        }
        operations.push(Op::EndTextSection);
        if let Some(target) = &fragment.link {
            operations.push(Op::LinkAnnotation {
                link: LinkAnnotation::new(
                    Rect::from_xywh(
                        Mm(fragment.x.as_mm_f32()).into_pt(),
                        Mm(fragment.y.as_mm_f32()).into_pt(),
                        Mm(fragment.width.as_mm_f32()).into_pt(),
                        Mm(fragment.height.as_mm_f32()).into_pt(),
                    ),
                    Actions::uri(target.clone()),
                    None,
                    Some(ColorArray::Transparent),
                    None,
                ),
            });
        }
        operations.push(Op::EndMarkedContentWithProperties);
    }
    operations
}

fn paint_chart(
    operations: &mut Vec<Op>,
    fragment: &super::paginate::PlacedFragment,
    chart: &crate::contracts::ChartSpec,
    fonts: &mut FontEngine,
    handles: &FontHandles,
    glyph_mapper: Option<&subsetter::GlyphRemapper>,
) {
    let Some(scene) = ChartScene::build(
        chart,
        SceneRect {
            x: fragment.x + Fixed::from_mm(12),
            y: fragment.y + Fixed::from_mm(8),
            width: fragment.width - Fixed::from_mm(20),
            height: fragment.height - Fixed::from_mm(22),
        },
    ) else {
        return;
    };
    operations.push(Op::SaveGraphicsState);
    operations.push(Op::SetOutlineColor {
        col: rgb(crate::skills::render::theme::PRINT_RULE_STRONG_RGB),
    });
    operations.push(Op::SetOutlineThickness { pt: Pt(0.5) });
    operations.push(Op::DrawLine {
        line: vector_line(&[
            (scene.plot.x, scene.plot.y + scene.plot.height),
            (scene.plot.x, scene.plot.y),
        ]),
    });
    operations.push(Op::DrawLine {
        line: vector_line(&[
            (scene.plot.x, scene.zero_y),
            (scene.plot.x + scene.plot.width, scene.zero_y),
        ]),
    });
    paint_label(
        operations,
        fonts,
        handles,
        &scene.subtitle,
        fragment.x,
        fragment.y + fragment.height - Fixed::from_mm(10),
        60,
        TextAlign::Start,
        glyph_mapper,
    );
    for tick in &scene.ticks {
        if tick.y != scene.zero_y {
            operations.push(Op::SetOutlineColor {
                col: rgb(crate::skills::render::theme::PRINT_RULE_RGB),
            });
            operations.push(Op::SetOutlineThickness { pt: Pt(0.25) });
            operations.push(Op::DrawLine {
                line: vector_line(&[
                    (scene.plot.x, tick.y),
                    (scene.plot.x + scene.plot.width, tick.y),
                ]),
            });
        }
        paint_label(
            operations,
            fonts,
            handles,
            &tick.label,
            scene.plot.x - Fixed::from_mm(2),
            tick.y - Fixed::from_mm_f32(0.8),
            60,
            TextAlign::End,
            glyph_mapper,
        );
    }
    for series in &scene.series {
        for bar in &series.bars {
            operations.push(Op::SetFillColor {
                col: rgb(bar.color.light_rgb()),
            });
            let mut rectangle = Rect::from_xywh(
                Mm(bar.rect.x.as_mm_f32()).into_pt(),
                Mm(bar.rect.y.as_mm_f32()).into_pt(),
                Mm(bar.rect.width.as_mm_f32()).into_pt(),
                Mm(bar.rect.height.as_mm_f32()).into_pt(),
            );
            rectangle.mode = Some(PaintMode::Fill);
            operations.push(Op::DrawPolygon {
                polygon: rectangle.to_polygon(),
            });
            if bar.show_value {
                paint_label(
                    operations,
                    fonts,
                    handles,
                    &bar.exact,
                    bar.rect.x + bar.rect.width.half(),
                    if bar.value.is_sign_negative() {
                        bar.rect.y - Fixed::from_mm(3)
                    } else {
                        bar.rect.y + bar.rect.height + Fixed::from_mm_f32(1.5)
                    },
                    60,
                    TextAlign::Center,
                    glyph_mapper,
                );
            }
        }
        if series.points.len() >= 2 {
            operations.push(Op::SetOutlineColor {
                col: rgb(series.color.light_rgb()),
            });
            operations.push(Op::SetOutlineThickness { pt: Pt(1.25) });
            operations.push(Op::DrawLine {
                line: vector_line(
                    &series
                        .points
                        .iter()
                        .map(|point| (point.x, point.y))
                        .collect::<Vec<_>>(),
                ),
            });
        }
        for point in &series.points {
            if point.show_value {
                paint_label(
                    operations,
                    fonts,
                    handles,
                    &point.exact,
                    point.x,
                    point.y + Fixed::from_mm_f32(1.5),
                    60,
                    TextAlign::Center,
                    glyph_mapper,
                );
            }
        }
    }
    for category in &scene.categories {
        paint_label(
            operations,
            fonts,
            handles,
            &category.label,
            category.x,
            fragment.y + Fixed::from_mm(2),
            60,
            TextAlign::Center,
            glyph_mapper,
        );
    }
    paint_chart_annotations(operations, &scene, fonts, handles, glyph_mapper);
    let mut legend_x = scene.plot.x;
    for item in &scene.legend {
        let mut swatch = Rect::from_xywh(
            Mm(legend_x.as_mm_f32()).into_pt(),
            Mm((scene.plot.y + scene.plot.height + Fixed::from_mm(1)).as_mm_f32()).into_pt(),
            Mm(2.0).into_pt(),
            Mm(2.0).into_pt(),
        );
        swatch.mode = Some(PaintMode::Fill);
        operations.push(Op::SetFillColor {
            col: rgb(item.color.light_rgb()),
        });
        operations.push(Op::DrawPolygon {
            polygon: swatch.to_polygon(),
        });
        paint_label(
            operations,
            fonts,
            handles,
            &item.label,
            legend_x + Fixed::from_mm(3),
            scene.plot.y + scene.plot.height + Fixed::from_mm(1),
            55,
            TextAlign::Start,
            glyph_mapper,
        );
        legend_x += Fixed::from_mm_f32(5.0 + item.label.chars().count() as f32 * 1.4);
    }
    operations.push(Op::RestoreGraphicsState);
}

fn paint_chart_annotations(
    operations: &mut Vec<Op>,
    scene: &ChartScene,
    fonts: &mut FontEngine,
    handles: &FontHandles,
    glyph_mapper: Option<&subsetter::GlyphRemapper>,
) {
    operations.push(Op::SetOutlineColor {
        col: rgb([181, 123, 19]),
    });
    operations.push(Op::SetFillColor {
        col: rgb([181, 123, 19]),
    });
    operations.push(Op::SetOutlineThickness { pt: Pt(0.75) });
    for annotation in &scene.annotations {
        let (points, x, y, align, label) = match annotation {
            SceneAnnotation::Vertical { x, label } => (
                vec![(*x, scene.plot.y), (*x, scene.plot.y + scene.plot.height)],
                *x + Fixed::from_mm(1),
                scene.plot.y + scene.plot.height - Fixed::from_mm(3),
                TextAlign::Start,
                label,
            ),
            SceneAnnotation::Horizontal { y, label } => (
                vec![(scene.plot.x, *y), (scene.plot.x + scene.plot.width, *y)],
                scene.plot.x + scene.plot.width - Fixed::from_mm(1),
                *y + Fixed::from_mm(1),
                TextAlign::End,
                label,
            ),
            SceneAnnotation::Point { x, y, label } => (
                vec![(*x - Fixed::from_mm(1), *y), (*x + Fixed::from_mm(1), *y)],
                *x,
                *y + Fixed::from_mm_f32(1.5),
                TextAlign::Center,
                label,
            ),
        };
        operations.push(Op::DrawLine {
            line: vector_line(&points),
        });
        paint_label(
            operations,
            fonts,
            handles,
            label,
            x,
            y,
            55,
            align,
            glyph_mapper,
        );
    }
}

fn vector_line(points: &[(Fixed, Fixed)]) -> Line {
    Line {
        points: points
            .iter()
            .map(|(x, y)| LinePoint {
                p: Point::new(Mm(x.as_mm_f32()), Mm(y.as_mm_f32())),
                bezier: false,
            })
            .collect(),
        is_closed: false,
    }
}

fn rgb(components: [u8; 3]) -> Color {
    Color::Rgb(Rgb::new(
        f32::from(components[0]) / 255.0,
        f32::from(components[1]) / 255.0,
        f32::from(components[2]) / 255.0,
        None,
    ))
}

#[allow(clippy::too_many_arguments)]
fn paint_label(
    operations: &mut Vec<Op>,
    fonts: &mut FontEngine,
    handles: &FontHandles,
    text: &str,
    x: Fixed,
    baseline: Fixed,
    size_tenths: u16,
    align: TextAlign,
    glyph_mapper: Option<&subsetter::GlyphRemapper>,
) {
    let line = fonts.shape_line(text, size_tenths);
    let left = match align {
        TextAlign::Start if line.base_direction == Direction::Rtl => x - line.width,
        TextAlign::Start => x,
        TextAlign::Center => x - line.width.half(),
        TextAlign::End => x - line.width,
    };
    operations.push(Op::StartTextSection);
    operations.push(Op::SetFillColor {
        col: rgb(crate::skills::render::theme::PRINT_MUTED_RGB),
    });
    for run in &line.runs {
        paint_run(
            operations,
            run,
            handles,
            left + run.visual_offset,
            baseline,
            glyph_mapper,
        );
    }
    operations.push(Op::EndTextSection);
}

fn paint_run(
    operations: &mut Vec<Op>,
    run: &ShapedRun,
    fonts: &FontHandles,
    left: Fixed,
    baseline: Fixed,
    glyph_mapper: Option<&subsetter::GlyphRemapper>,
) {
    operations.push(Op::SetFont {
        font: fonts.for_face(run.face).clone(),
        size: Pt(run.size_tenths as f32 / 10.0),
    });
    let mut pen = match run.direction {
        Direction::Ltr => left,
        Direction::Rtl => left + run.width,
    };
    for glyph in &run.glyphs {
        let glyph_x = match run.direction {
            Direction::Ltr => {
                let value = pen + glyph.x_offset;
                pen += glyph.x_advance;
                value
            }
            Direction::Rtl => {
                pen = pen - glyph.x_advance;
                pen + glyph.x_offset
            }
        };
        operations.push(Op::SetTextMatrix {
            matrix: TextMatrix::Translate(
                Mm(glyph_x.as_mm_f32()).into_pt(),
                Mm((baseline + glyph.y_offset).as_mm_f32()).into_pt(),
            ),
        });
        operations.push(Op::ShowText {
            items: vec![TextItem::GlyphIds(vec![Codepoint::with_cid(
                glyph_mapper
                    .and_then(|mapper| mapper.get(glyph.glyph_id))
                    .unwrap_or(glyph.glyph_id),
                0.0,
                glyph.extraction_text.clone(),
            )])],
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contracts::{
        AnswerChartKind, AxisSpec, ChartSpec, DataPoint, NumberFormat, SeriesSpec,
    };
    use crate::skills::render::layout::{FragmentKind, PlacedFragment};

    #[test]
    fn rtl_glyphs_are_painted_as_positioned_glyph_ids() {
        let mut fonts = FontEngine::bundled().unwrap();
        let font = PdfFontHandle::Builtin(printpdf::BuiltinFont::Helvetica);
        let page = PlacedPage {
            number: 1,
            fragments: vec![PlacedFragment {
                block_id: "rtl".into(),
                page: 1,
                x: Fixed::from_mm(16),
                y: Fixed::from_mm(250),
                width: Fixed::from_mm(178),
                height: Fixed::from_mm(8),
                kind: FragmentKind::Paragraph,
                text: "صافي الربح 123".into(),
                size_tenths: 100,
                align: TextAlign::Start,
                link: Some(format!(
                    "{}?documentId=doc&page=1",
                    crate::brand::EVIDENCE_URL
                )),
                chart: None,
            }],
        };
        let operations = paint_page(&page, &mut fonts, &font);
        let glyphs = operations
            .iter()
            .filter(|operation| matches!(operation, Op::ShowText { items } if matches!(items.as_slice(), [TextItem::GlyphIds(_)])))
            .count();
        assert!(glyphs > 0);
        assert!(!operations
            .iter()
            .any(|operation| matches!(operation, Op::ShowText { items } if items.iter().any(|item| matches!(item, TextItem::Text(_))))));
        assert!(operations.iter().any(|operation| matches!(
            operation,
            Op::LinkAnnotation { link }
                if matches!(&link.actions, Actions::Uri(target) if target.starts_with(crate::brand::EVIDENCE_URL))
                    && link.color == ColorArray::Transparent
        )));
    }

    #[test]
    fn print_tables_use_horizontal_rules_without_dark_cell_boxes() {
        let page = PlacedPage {
            number: 1,
            fragments: vec![PlacedFragment {
                block_id: "table".into(),
                page: 1,
                x: Fixed::from_mm(16),
                y: Fixed::from_mm(240),
                width: Fixed::from_mm(80),
                height: Fixed::from_mm(7),
                kind: FragmentKind::TableHeader,
                text: "Metric".into(),
                size_tenths: 90,
                align: TextAlign::Start,
                link: None,
                chart: None,
            }],
        };
        let mut fonts = FontEngine::bundled().unwrap();
        let font = PdfFontHandle::Builtin(printpdf::BuiltinFont::Helvetica);
        let operations = paint_page(&page, &mut fonts, &font);
        assert!(
            operations
                .iter()
                .any(|operation| matches!(operation, Op::DrawLine { .. }))
        );
        assert!(
            !operations
                .iter()
                .any(|operation| matches!(operation, Op::DrawPolygon { .. }))
        );
    }

    #[test]
    fn chart_specs_are_painted_as_vectors() {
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
                        y: Some("100.000".into()),
                        card_id: None,
                    },
                    DataPoint {
                        x: "FY2024".into(),
                        x_ordinal: 2,
                        y: Some("125.000".into()),
                        card_id: None,
                    },
                ],
                kind_override: None,
                axis: 0,
            }],
            NumberFormat {
                unit: Some("SAR".into()),
                decimals: Some(3),
                preserve_exact: true,
            },
            "Verified local facts".into(),
            Vec::new(),
        );
        let page = PlacedPage {
            number: 1,
            fragments: vec![PlacedFragment {
                block_id: "chart-1".into(),
                page: 1,
                x: Fixed::from_mm(16),
                y: Fixed::from_mm(180),
                width: Fixed::from_mm(178),
                height: Fixed::from_mm(70),
                kind: FragmentKind::Chart,
                text: chart.title().into(),
                size_tenths: 100,
                align: TextAlign::Start,
                link: None,
                chart: Some(chart),
            }],
        };
        let mut fonts = FontEngine::bundled().unwrap();
        let font = PdfFontHandle::Builtin(printpdf::BuiltinFont::Helvetica);
        let operations = paint_page(&page, &mut fonts, &font);
        assert!(
            operations
                .iter()
                .filter(|operation| matches!(operation, Op::DrawLine { .. }))
                .count()
                >= 2
        );
        assert!(
            !operations
                .iter()
                .any(|operation| matches!(operation, Op::UseXobject { .. }))
        );
    }
}
