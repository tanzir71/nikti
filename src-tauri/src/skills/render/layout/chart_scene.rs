use std::{collections::BTreeMap, str::FromStr};

use rust_decimal::{
    Decimal,
    prelude::{FromPrimitive, ToPrimitive},
};

use crate::contracts::{AnswerChartKind, ChartSpec};

use super::Fixed;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SceneRect {
    pub x: Fixed,
    pub y: Fixed,
    pub width: Fixed,
    pub height: Fixed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SceneColor {
    Accent,
    PriorPeriod,
    Series(usize),
    Annotation,
}

impl SceneColor {
    pub fn light_rgb(self) -> [u8; 3] {
        const PALETTE: [[u8; 3]; 6] = [
            [11, 138, 98],
            [74, 58, 167],
            [237, 161, 0],
            [232, 123, 164],
            [42, 120, 214],
            [235, 104, 52],
        ];
        match self {
            Self::Accent => crate::skills::render::theme::PRINT_ACCENT_MARK_RGB,
            Self::PriorPeriod => crate::skills::render::theme::PRINT_PRIOR_PERIOD_RGB,
            Self::Series(index) => PALETTE[index.min(PALETTE.len() - 1)],
            Self::Annotation => [181, 123, 19],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneTick {
    pub value: Decimal,
    pub label: String,
    pub y: Fixed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneCategory {
    pub label: String,
    pub x: Fixed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScenePoint {
    pub x: Fixed,
    pub y: Fixed,
    pub value: Decimal,
    pub exact: String,
    pub category: String,
    pub show_value: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneBar {
    pub rect: SceneRect,
    pub value: Decimal,
    pub exact: String,
    pub category: String,
    pub color: SceneColor,
    pub show_value: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneSeries {
    pub id: String,
    pub label: String,
    pub color: SceneColor,
    pub bars: Vec<SceneBar>,
    pub points: Vec<ScenePoint>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneLegendItem {
    pub label: String,
    pub color: SceneColor,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SceneAnnotation {
    Vertical { x: Fixed, label: String },
    Horizontal { y: Fixed, label: String },
    Point { x: Fixed, y: Fixed, label: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChartScene {
    pub plot: SceneRect,
    pub minimum: Decimal,
    pub maximum: Decimal,
    pub zero_y: Fixed,
    pub ticks: Vec<SceneTick>,
    pub categories: Vec<SceneCategory>,
    pub series: Vec<SceneSeries>,
    pub legend: Vec<SceneLegendItem>,
    pub annotations: Vec<SceneAnnotation>,
    pub bars: bool,
    pub subtitle: String,
}

impl ChartScene {
    pub fn build(chart: &ChartSpec, plot: SceneRect) -> Option<Self> {
        let categories = ordered_categories(chart);
        if categories.is_empty() {
            return None;
        }
        let bars = is_bar_kind(chart.kind());
        let stacked = chart.kind() == AnswerChartKind::StackedBar;
        let values = chart
            .series()
            .iter()
            .flat_map(|series| series.points.iter())
            .filter_map(|point| point.y.as_deref())
            .filter_map(parse_decimal)
            .collect::<Vec<_>>();
        let (minimum, maximum) = if stacked {
            stacked_bounds(chart, &categories).or_else(|| chart_bounds(&values))?
        } else {
            chart_bounds(&values)?
        };
        let range = maximum - minimum;
        let value_y = |value: Decimal| {
            let ratio = ((value - minimum) / range).to_f32().unwrap_or(0.0);
            plot.y + Fixed::from_mm_f32(plot.height.as_mm_f32() * ratio)
        };
        let zero_y = value_y(Decimal::ZERO);
        let ticks = nice_ticks(minimum, maximum)
            .into_iter()
            .map(|value| SceneTick {
                label: format_tick(value),
                y: value_y(value),
                value,
            })
            .collect();
        let category_scenes = categories
            .iter()
            .enumerate()
            .map(|(index, category)| SceneCategory {
                label: category.label.clone(),
                x: plot.x
                    + Fixed::from_mm_f32(
                        plot.width.as_mm_f32() * band_center(index, categories.len()),
                    ),
            })
            .collect::<Vec<_>>();
        let bar_series_count = chart
            .series()
            .iter()
            .filter(|series| is_bar_kind(series.kind_override.unwrap_or(chart.kind())))
            .count()
            .max(1);
        let total_bars = if bars {
            chart
                .series()
                .iter()
                .flat_map(|series| &series.points)
                .filter(|point| point.y.as_deref().and_then(parse_decimal).is_some())
                .count()
        } else {
            0
        };
        let band_width = plot.width.as_mm_f32() / categories.len().max(1) as f32;
        let group_width = band_width * 0.68;
        let bar_width = if stacked {
            group_width
        } else {
            group_width / bar_series_count as f32
        };
        let mut positive_stacks = vec![Decimal::ZERO; categories.len()];
        let mut negative_stacks = vec![Decimal::ZERO; categories.len()];
        let mut bar_series_index = 0_usize;
        let mut scene_series = Vec::new();
        for (series_index, series) in chart.series().iter().enumerate() {
            let kind = series.kind_override.unwrap_or(chart.kind());
            let series_is_bar = is_bar_kind(kind);
            let mut bars_out = Vec::new();
            let mut points_out = Vec::new();
            for point in &series.points {
                let Some(value) = point.y.as_deref().and_then(parse_decimal) else {
                    continue;
                };
                let Some(category_index) = categories
                    .iter()
                    .position(|category| category.label == point.x)
                else {
                    continue;
                };
                let center = category_scenes[category_index].x;
                if series_is_bar {
                    let (x, start, end) = if stacked {
                        let stack = if value >= Decimal::ZERO {
                            &mut positive_stacks[category_index]
                        } else {
                            &mut negative_stacks[category_index]
                        };
                        let start = *stack;
                        *stack += value;
                        (center, start, *stack)
                    } else {
                        let group_left = center.as_mm_f32() - group_width / 2.0;
                        let x = group_left + bar_width * (bar_series_index as f32 + 0.5);
                        (Fixed::from_mm_f32(x), Decimal::ZERO, value)
                    };
                    let start_y = value_y(start);
                    let end_y = value_y(end);
                    let color =
                        if chart.series().len() == 1 && category_index + 1 < categories.len() {
                            SceneColor::PriorPeriod
                        } else if chart.series().len() == 1 {
                            SceneColor::Accent
                        } else {
                            SceneColor::Series(series_index)
                        };
                    bars_out.push(SceneBar {
                        rect: SceneRect {
                            x: x - Fixed::from_mm_f32(bar_width * 0.45),
                            y: start_y.min(end_y),
                            width: Fixed::from_mm_f32((bar_width * 0.9).max(0.4)),
                            height: (end_y - start_y).abs().max(Fixed::from_mm_f32(0.2)),
                        },
                        value,
                        exact: point.y.clone().unwrap_or_default(),
                        category: point.x.clone(),
                        color,
                        show_value: total_bars <= 8,
                    });
                } else {
                    points_out.push(ScenePoint {
                        x: center,
                        y: value_y(value),
                        value,
                        exact: point.y.clone().unwrap_or_default(),
                        category: point.x.clone(),
                        show_value: false,
                    });
                }
            }
            if let Some(last) = points_out.last_mut() {
                last.show_value = true;
            }
            scene_series.push(SceneSeries {
                id: series.id.clone(),
                label: series.label.clone(),
                color: SceneColor::Series(series_index),
                bars: bars_out,
                points: points_out,
            });
            if series_is_bar && !stacked {
                bar_series_index += 1;
            }
        }
        let annotations = chart
            .annotations()
            .iter()
            .filter_map(|annotation| {
                let x = annotation.x.as_deref().and_then(|label| {
                    category_scenes
                        .iter()
                        .find(|category| category.label == label)
                        .map(|category| category.x)
                });
                let y = annotation.y.as_deref().and_then(parse_decimal).map(value_y);
                match (x, y) {
                    (Some(x), Some(y)) => Some(SceneAnnotation::Point {
                        x,
                        y,
                        label: annotation.label.clone(),
                    }),
                    (Some(x), None) => Some(SceneAnnotation::Vertical {
                        x,
                        label: annotation.label.clone(),
                    }),
                    (None, Some(y)) => Some(SceneAnnotation::Horizontal {
                        y,
                        label: annotation.label.clone(),
                    }),
                    (None, None) => None,
                }
            })
            .collect();
        let legend = (chart.series().len() >= 2)
            .then(|| {
                chart
                    .series()
                    .iter()
                    .enumerate()
                    .map(|(index, series)| SceneLegendItem {
                        label: series.label.clone(),
                        color: SceneColor::Series(index),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let unit = chart
            .y()
            .first()
            .and_then(|axis| axis.unit.as_deref())
            .unwrap_or("Value");
        let subtitle = chart.subtitle().map_or_else(
            || {
                if bars {
                    format!("{unit} · bars start at zero")
                } else {
                    unit.to_owned()
                }
            },
            str::to_owned,
        );
        Some(Self {
            plot,
            minimum,
            maximum,
            zero_y,
            ticks,
            categories: category_scenes,
            series: scene_series,
            legend,
            annotations,
            bars,
            subtitle,
        })
    }
}

fn ordered_categories(chart: &ChartSpec) -> Vec<Category> {
    let mut categories = BTreeMap::<(i64, String), Category>::new();
    for point in chart.series().iter().flat_map(|series| &series.points) {
        categories
            .entry((point.x_ordinal, point.x.clone()))
            .or_insert_with(|| Category {
                label: point.x.clone(),
            });
    }
    categories.into_values().collect()
}

#[derive(Debug, Clone)]
struct Category {
    label: String,
}

fn is_bar_kind(kind: AnswerChartKind) -> bool {
    matches!(
        kind,
        AnswerChartKind::Bar | AnswerChartKind::GroupedBar | AnswerChartKind::StackedBar
    )
}

fn stacked_bounds(chart: &ChartSpec, categories: &[Category]) -> Option<(Decimal, Decimal)> {
    let mut positives = vec![Decimal::ZERO; categories.len()];
    let mut negatives = vec![Decimal::ZERO; categories.len()];
    for series in chart.series() {
        for point in &series.points {
            let value = point.y.as_deref().and_then(parse_decimal)?;
            let index = categories
                .iter()
                .position(|category| category.label == point.x)?;
            if value >= Decimal::ZERO {
                positives[index] += value;
            } else {
                negatives[index] += value;
            }
        }
    }
    chart_bounds(&positives.into_iter().chain(negatives).collect::<Vec<_>>())
}

fn chart_bounds(values: &[Decimal]) -> Option<(Decimal, Decimal)> {
    let raw_minimum = values.iter().copied().min()?.min(Decimal::ZERO);
    let raw_maximum = values.iter().copied().max()?.max(Decimal::ZERO);
    let step = nice_step(raw_maximum - raw_minimum);
    let minimum = (raw_minimum / step).floor() * step;
    let mut maximum = (raw_maximum / step).ceil() * step;
    if maximum == minimum {
        maximum = minimum + step;
    }
    Some((minimum, maximum))
}

fn band_center(index: usize, count: usize) -> f32 {
    (index as f32 + 0.5) / count.max(1) as f32
}

fn nice_ticks(minimum: Decimal, maximum: Decimal) -> Vec<Decimal> {
    let step = nice_step(maximum - minimum);
    let mut tick = minimum;
    let mut ticks = Vec::new();
    while tick <= maximum && ticks.len() < 12 {
        ticks.push(tick);
        tick += step;
    }
    ticks
}

fn nice_step(range: Decimal) -> Decimal {
    let approximate = (range / Decimal::from(4)).to_f64().unwrap_or(1.0).abs();
    let magnitude = 10_f64.powf(approximate.max(f64::MIN_POSITIVE).log10().floor());
    let normalized = approximate / magnitude;
    let factor = if normalized <= 1.0 {
        1.0
    } else if normalized <= 2.0 {
        2.0
    } else if normalized <= 2.5 {
        2.5
    } else if normalized <= 5.0 {
        5.0
    } else {
        10.0
    };
    Decimal::from_f64(factor * magnitude).unwrap_or(Decimal::ONE)
}

fn format_tick(value: Decimal) -> String {
    let normalized = value.normalize().to_string();
    let (sign, unsigned) = normalized
        .strip_prefix('-')
        .map_or(("", normalized.as_str()), |value| ("-", value));
    let (whole, fraction) = unsigned
        .split_once('.')
        .map_or((unsigned, None), |(whole, fraction)| {
            (whole, Some(fraction))
        });
    let mut grouped = String::new();
    for (index, character) in whole.chars().rev().enumerate() {
        if index > 0 && index % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(character);
    }
    let whole = grouped.chars().rev().collect::<String>();
    fraction.map_or_else(
        || format!("{sign}{whole}"),
        |fraction| format!("{sign}{whole}.{fraction}"),
    )
}

pub fn parse_decimal(value: &str) -> Option<Decimal> {
    let trimmed = value.trim();
    let parenthesized = trimmed.starts_with('(');
    let start = trimmed
        .char_indices()
        .find(|(_, character)| character.is_ascii_digit() || matches!(character, '+' | '-'))?
        .0;
    let numeric = trimmed[start..]
        .chars()
        .take_while(|character| {
            character.is_ascii_digit() || matches!(character, '+' | '-' | '.' | ',')
        })
        .collect::<String>()
        .replace(',', "");
    let parsed = Decimal::from_str(&numeric).ok()?;
    Some(if parenthesized { -parsed.abs() } else { parsed })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contracts::{AxisSpec, DataPoint, NumberFormat, SeriesSpec};

    fn chart(kind: AnswerChartKind, series: Vec<SeriesSpec>) -> ChartSpec {
        ChartSpec::new(
            "scene".into(),
            kind,
            "Scene".into(),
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
            series,
            NumberFormat {
                unit: Some("SAR".into()),
                decimals: None,
                preserve_exact: true,
            },
            "verified".into(),
            Vec::new(),
        )
    }

    fn series(id: &str, values: &[(&str, &str)]) -> SeriesSpec {
        SeriesSpec {
            id: id.into(),
            label: id.into(),
            points: values
                .iter()
                .enumerate()
                .map(|(index, (x, y))| DataPoint {
                    x: (*x).into(),
                    x_ordinal: index as i64,
                    y: Some((*y).into()),
                    card_id: None,
                })
                .collect(),
            kind_override: None,
            axis: 0,
        }
    }

    #[test]
    fn bars_are_band_centred_zero_based_and_inside_the_plot() {
        let scene = ChartScene::build(
            &chart(
                AnswerChartKind::Bar,
                vec![series("Revenue", &[("2024", "10"), ("2025", "20")])],
            ),
            SceneRect {
                x: Fixed::from_mm(10),
                y: Fixed::from_mm(8),
                width: Fixed::from_mm(100),
                height: Fixed::from_mm(50),
            },
        )
        .unwrap();
        assert_eq!(scene.minimum, Decimal::ZERO);
        assert_eq!(scene.zero_y, scene.plot.y);
        assert_eq!(scene.categories[0].x, Fixed::from_mm(35));
        assert_eq!(scene.categories[1].x, Fixed::from_mm(85));
        for bar in &scene.series[0].bars {
            assert!(bar.rect.x >= scene.plot.x);
            assert!(bar.rect.x + bar.rect.width <= scene.plot.x + scene.plot.width);
        }
        assert_eq!(scene.series[0].bars[0].color, SceneColor::PriorPeriod);
        assert_eq!(scene.series[0].bars[1].color, SceneColor::Accent);
    }

    #[test]
    fn grouped_series_share_categories_without_overlapping() {
        let scene = ChartScene::build(
            &chart(
                AnswerChartKind::GroupedBar,
                vec![
                    series("A", &[("2024", "10"), ("2025", "20")]),
                    series("B", &[("2024", "15"), ("2025", "25")]),
                ],
            ),
            SceneRect {
                x: Fixed::ZERO,
                y: Fixed::ZERO,
                width: Fixed::from_mm(100),
                height: Fixed::from_mm(50),
            },
        )
        .unwrap();
        let first = &scene.series[0].bars[0].rect;
        let second = &scene.series[1].bars[0].rect;
        assert!(first.x + first.width <= second.x);
        assert_eq!(scene.legend.len(), 2);
    }

    #[test]
    fn stacked_bounds_include_the_stack_total() {
        let scene = ChartScene::build(
            &chart(
                AnswerChartKind::StackedBar,
                vec![
                    series("A", &[("2024", "60")]),
                    series("B", &[("2024", "70")]),
                ],
            ),
            SceneRect {
                x: Fixed::ZERO,
                y: Fixed::ZERO,
                width: Fixed::from_mm(100),
                height: Fixed::from_mm(50),
            },
        )
        .unwrap();
        assert!(scene.maximum >= Decimal::from(130));
        assert!(scene.series[1].bars[0].rect.y > scene.zero_y);
    }
}
