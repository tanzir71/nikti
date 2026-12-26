use super::{
    Fixed, TextAlign,
    doc::{Align, ColumnWidth, TableBlock},
    font::FontEngine,
};

const HORIZONTAL_PADDING_MM: i32 = 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellLayout {
    pub text: String,
    pub lines: Vec<String>,
    pub x: Fixed,
    pub width: Fixed,
    pub align: TextAlign,
    pub numeric: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableLayout {
    pub header: Vec<CellLayout>,
    pub rows: Vec<Vec<CellLayout>>,
    pub footers: Vec<Vec<CellLayout>>,
    pub warnings: Vec<String>,
}

pub fn layout(
    table: &TableBlock,
    available: Fixed,
    size_tenths: u16,
    fonts: &mut FontEngine,
) -> TableLayout {
    let count = table.columns.len();
    if count == 0 {
        return TableLayout {
            header: Vec::new(),
            rows: Vec::new(),
            footers: Vec::new(),
            warnings: Vec::new(),
        };
    }
    let padding = Fixed::from_mm(HORIZONTAL_PADDING_MM);
    let mut minimums = vec![padding; count];
    let mut maximums = vec![padding; count];
    for column in 0..count {
        let numeric = matches!(table.columns[column].width, ColumnWidth::Numeric);
        for value in std::iter::once(
            table
                .columns
                .get(column)
                .map(|column| column.header.as_str())
                .unwrap_or(""),
        )
        .chain(
            table
                .body_rows
                .iter()
                .chain(&table.footer_rows)
                .map(|row| row.cells.get(column).map(String::as_str).unwrap_or("")),
        ) {
            let maximum = fonts.measure(value, size_tenths) + padding;
            maximums[column] = maximums[column].max(maximum);
            let minimum = if numeric {
                maximum
            } else {
                value
                    .split_whitespace()
                    .map(|word| fonts.measure(word, size_tenths) + padding)
                    .max()
                    .unwrap_or(padding)
            };
            minimums[column] = minimums[column].max(minimum);
        }
    }

    let minimum_total = minimums
        .iter()
        .copied()
        .fold(Fixed::ZERO, |sum, width| sum + width);
    let mut widths = minimums.clone();
    let mut warnings = Vec::new();
    if minimum_total <= available {
        let extra = available - minimum_total;
        let flex = maximums
            .iter()
            .zip(&minimums)
            .enumerate()
            .map(|(index, (maximum, minimum))| {
                if matches!(
                    table.columns[index].width,
                    ColumnWidth::Numeric | ColumnWidth::Fixed(_)
                ) {
                    Fixed::ZERO
                } else {
                    (*maximum - *minimum).max(Fixed::from_mm(1))
                }
            })
            .collect::<Vec<_>>();
        let flex_total = flex.iter().map(|width| i64::from(width.raw())).sum::<i64>();
        if flex_total > 0 {
            for (index, weight) in flex.iter().enumerate() {
                widths[index] +=
                    Fixed::from_ratio(i64::from(extra.raw()) * i64::from(weight.raw()), flex_total);
            }
        }
    } else {
        warnings.push("table minimum content width exceeds the content box".into());
    }

    let used = widths
        .iter()
        .copied()
        .fold(Fixed::ZERO, |sum, width| sum + width);
    if used <= available
        && let Some(last) = widths.last_mut()
    {
        *last += available - used;
    }
    let mut offsets = Vec::with_capacity(count);
    let mut x = Fixed::ZERO;
    for width in &widths {
        offsets.push(x);
        x += *width;
    }
    let mut make_cells = |values: &[String]| {
        (0..count)
            .map(|column| {
                let numeric = matches!(table.columns[column].width, ColumnWidth::Numeric);
                let text = values.get(column).cloned().unwrap_or_default();
                let lines = if numeric || should_keep_on_one_line(&table.columns[column].header) {
                    vec![text.clone()]
                } else {
                    wrap(&text, widths[column] - padding, size_tenths, fonts)
                };
                CellLayout {
                    text,
                    lines,
                    x: offsets[column],
                    width: widths[column],
                    align: match table.columns[column].align {
                        Align::Right | Align::End => TextAlign::End,
                        Align::Center => TextAlign::Center,
                        _ if numeric => TextAlign::End,
                        _ => TextAlign::Start,
                    },
                    numeric,
                }
            })
            .collect::<Vec<_>>()
    };
    TableLayout {
        header: make_cells(
            &table
                .columns
                .iter()
                .map(|column| column.header.clone())
                .collect::<Vec<_>>(),
        ),
        rows: table
            .body_rows
            .iter()
            .map(|row| make_cells(&row.cells))
            .collect(),
        footers: table
            .footer_rows
            .iter()
            .map(|row| make_cells(&row.cells))
            .collect(),
        warnings,
    }
}

fn should_keep_on_one_line(header: &str) -> bool {
    let header = header.trim().to_ascii_lowercase();
    ["period", "date", "status", "verdict"]
        .iter()
        .any(|label| header == *label || header.ends_with(&format!(" {label}")))
}

fn wrap(value: &str, width: Fixed, size_tenths: u16, fonts: &mut FontEngine) -> Vec<String> {
    let mut lines = Vec::new();
    for explicit in value.split('\n') {
        let mut current = String::new();
        for word in explicit.split_whitespace() {
            let chunks = split_to_width(word, width, size_tenths, fonts);
            for (index, chunk) in chunks.into_iter().enumerate() {
                let separator = if index == 0 && !current.is_empty() {
                    " "
                } else {
                    ""
                };
                let candidate = format!("{current}{separator}{chunk}");
                if current.is_empty() || fonts.measure(&candidate, size_tenths) <= width {
                    current = candidate;
                } else {
                    lines.push(std::mem::take(&mut current));
                    current = chunk;
                }
            }
        }
        lines.push(current);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

fn split_to_width(
    word: &str,
    width: Fixed,
    size_tenths: u16,
    fonts: &mut FontEngine,
) -> Vec<String> {
    if fonts.measure(word, size_tenths) <= width {
        return vec![word.to_owned()];
    }
    let mut chunks = Vec::new();
    let mut current = String::new();
    for character in word.chars() {
        let candidate = format!("{current}{character}");
        if !current.is_empty() && fonts.measure(&candidate, size_tenths) > width {
            chunks.push(std::mem::take(&mut current));
        }
        current.push(character);
    }
    if !current.is_empty() {
        chunks.push(current);
    }
    chunks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numeric_columns_are_never_shrunk_below_their_longest_value() {
        let mut fonts = FontEngine::bundled().unwrap();
        let table = TableBlock {
            columns: vec![
                crate::skills::render::layout::doc::ColumnSpec {
                    header: "Metric".into(),
                    width: ColumnWidth::Auto,
                    align: Align::Start,
                    unit: None,
                    format: crate::contracts::NumberFormat {
                        unit: None,
                        decimals: None,
                        preserve_exact: true,
                    },
                },
                crate::skills::render::layout::doc::ColumnSpec {
                    header: "Exact value".into(),
                    width: ColumnWidth::Numeric,
                    align: Align::End,
                    unit: None,
                    format: crate::contracts::NumberFormat {
                        unit: None,
                        decimals: None,
                        preserve_exact: true,
                    },
                },
            ],
            header_rows: vec![],
            body_rows: vec![
                crate::skills::render::layout::doc::Row {
                    cells: vec!["Revenue".into(), "1234567890.123456".into()],
                    breakable: false,
                },
                crate::skills::render::layout::doc::Row {
                    cells: vec!["Net income".into(), "-9.2500".into()],
                    breakable: false,
                },
            ],
            footer_rows: vec![],
            style: crate::skills::render::layout::doc::TableStyle::default(),
        };
        let result = layout(&table, Fixed::from_mm(178), 80, &mut fonts);
        let numeric = &result.rows[0][1];
        assert_eq!(numeric.align, TextAlign::End);
        assert!(numeric.width >= fonts.measure("1234567890.123456", 80) + Fixed::from_mm(4));
        assert_eq!(
            result
                .header
                .iter()
                .map(|cell| cell.width)
                .fold(Fixed::ZERO, |sum, width| sum + width),
            Fixed::from_mm(178)
        );
    }

    #[test]
    fn prose_cells_wrap_within_their_allocated_width() {
        let mut fonts = FontEngine::bundled().unwrap();
        let table = TableBlock {
            columns: vec![
                crate::skills::render::layout::doc::ColumnSpec {
                    header: "Finding".into(),
                    width: ColumnWidth::Auto,
                    align: Align::Start,
                    unit: None,
                    format: crate::contracts::NumberFormat {
                        unit: None,
                        decimals: None,
                        preserve_exact: true,
                    },
                },
                crate::skills::render::layout::doc::ColumnSpec {
                    header: "Period".into(),
                    width: ColumnWidth::Auto,
                    align: Align::Start,
                    unit: None,
                    format: crate::contracts::NumberFormat {
                        unit: None,
                        decimals: None,
                        preserve_exact: true,
                    },
                },
            ],
            header_rows: vec![],
            body_rows: vec![crate::skills::render::layout::doc::Row {
                cells: vec![
                    "Refinancing of a facility maturing in the next financial year".into(),
                    "FY2024".into(),
                ],
                breakable: false,
            }],
            footer_rows: vec![],
            style: crate::skills::render::layout::doc::TableStyle::default(),
        };

        let result = layout(&table, Fixed::from_mm(80), 80, &mut fonts);
        assert!(result.rows[0][0].lines.len() > 1);
        assert_eq!(result.rows[0][1].lines, ["FY2024"]);
        assert!(
            result.rows[0][0]
                .lines
                .iter()
                .all(|line| fonts.measure(line, 80) <= result.rows[0][0].width - Fixed::from_mm(4))
        );
    }
}
