use std::collections::BTreeMap;

use super::{
    Fixed, TextAlign,
    doc::{self, Align, Block, Document},
    font::FontEngine,
    items, linebreak, table,
};
use crate::contracts::ChartSpec;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlowSegment {
    pub text: String,
    pub x: Fixed,
    pub width: Fixed,
    pub align: TextAlign,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlowItem {
    pub block_id: String,
    pub text: String,
    pub height: Fixed,
    pub size_tenths: u16,
    pub kind: FlowKind,
    pub segments: Vec<FlowSegment>,
    pub link: Option<String>,
    pub chart: Option<ChartSpec>,
    pub keep_with_next: bool,
    pub break_penalty: i32,
    pub footnotes: Vec<u32>,
    pub defer_once: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlowKind {
    Heading,
    Paragraph,
    TableHeader,
    TableRow,
    TableFooter,
    Callout,
    Figure,
    Chart,
    Toc,
    Spacer,
    PageBreak,
}

pub fn flow(document: &Document, fonts: &mut FontEngine) -> Vec<FlowItem> {
    flow_resolved(document, &BTreeMap::new(), fonts)
}

pub fn flow_resolved(
    document: &Document,
    pages: &BTreeMap<String, u32>,
    fonts: &mut FontEngine,
) -> Vec<FlowItem> {
    let mut output = Vec::new();
    let mut ordinal = 0_u32;
    flow_blocks(
        &document.blocks,
        document,
        pages,
        fonts,
        &mut ordinal,
        &mut output,
        false,
    );
    output
}

pub fn resolve_toc_pages(
    items: &mut [FlowItem],
    document: &Document,
    pages: &BTreeMap<String, u32>,
) {
    let headings = document.headings().into_iter().collect::<BTreeMap<_, _>>();
    for item in items.iter_mut().filter(|item| item.kind == FlowKind::Toc) {
        let Some(id) = item.block_id.strip_prefix("toc-") else {
            continue;
        };
        let Some(label) = headings.get(id) else {
            continue;
        };
        let page = pages
            .get(id)
            .map(u32::to_string)
            .unwrap_or_else(|| "?".into());
        item.text = format!("{label}  ···  {page}");
    }
}

fn flow_blocks(
    blocks: &[Block],
    document: &Document,
    pages: &BTreeMap<String, u32>,
    fonts: &mut FontEngine,
    ordinal: &mut u32,
    output: &mut Vec<FlowItem>,
    keep_together: bool,
) {
    for block in blocks {
        *ordinal += 1;
        let generated_id = format!("block-{ordinal}");
        match block {
            Block::Heading { level, inlines, id } => {
                let mut heading = item(
                    id,
                    &doc::inline_text(inlines, pages),
                    if *level == 1 { 150 } else { 120 },
                    if *level == 1 { 9.0 } else { 7.0 },
                    FlowKind::Heading,
                );
                heading.keep_with_next = true;
                heading.footnotes = doc::footnote_numbers(inlines);
                output.push(heading);
                output.push(item(&generated_id, "", 10, 3.0, FlowKind::Spacer));
            }
            Block::Paragraph { inlines, style } => {
                let text = doc::inline_text(inlines, pages);
                let lines = break_lines(&text, 80, fonts);
                let line_count = lines.len();
                for (line_index, line) in lines.into_iter().enumerate() {
                    let mut paragraph = item(&generated_id, &line, 80, 5.5, FlowKind::Paragraph);
                    paragraph.link = doc::first_link(inlines);
                    paragraph.footnotes = doc::footnote_numbers(inlines);
                    paragraph.keep_with_next =
                        style.keep_with_next || (keep_together && line_index + 1 < line_count);
                    paragraph.break_penalty = if line_index == 0 {
                        style.orphan_penalty
                    } else if line_index + 2 >= line_count {
                        style.widow_penalty
                    } else {
                        0
                    };
                    paragraph.segments = align_segment(&paragraph.text, style.align);
                    output.push(paragraph);
                }
                output.push(item(
                    &generated_id,
                    "",
                    10,
                    style.space_after.as_mm_f32().max(0.5),
                    FlowKind::Spacer,
                ));
            }
            Block::Table(table_block) => {
                let laid_out = table::layout(table_block, Fixed::from_mm(178), 80, fonts);
                if !table_block.header_rows.is_empty() {
                    output.push(table_item(
                        &generated_id,
                        &laid_out.header,
                        90,
                        6.5,
                        FlowKind::TableHeader,
                    ));
                }
                for (row_index, row) in laid_out.rows.iter().enumerate() {
                    let mut row_item = table_item(&generated_id, row, 80, 5.5, FlowKind::TableRow);
                    row_item.keep_with_next = keep_together
                        || (row_index + 1 < table_block.style.keep_header_with_rows as usize);
                    output.push(row_item);
                }
                for row in &laid_out.footers {
                    output.push(table_item(
                        &generated_id,
                        row,
                        80,
                        5.5,
                        FlowKind::TableFooter,
                    ));
                }
                output.push(item(&generated_id, "", 10, 3.0, FlowKind::Spacer));
            }
            Block::Figure { image, caption, .. } => {
                let mut figure = item(
                    &image.id,
                    &format!("{} — {}", image.alt, doc::inline_text(caption, pages)),
                    90,
                    70.0,
                    FlowKind::Figure,
                );
                figure.defer_once = true;
                output.push(figure);
            }
            Block::Chart { spec, caption } => {
                let mut chart_item = item(spec.id(), spec.title(), 100, 55.0, FlowKind::Chart);
                chart_item.chart = Some(spec.clone());
                chart_item.defer_once = true;
                output.push(chart_item);
                for line in break_lines(&doc::inline_text(caption, pages), 70, fonts) {
                    output.push(item(&generated_id, &line, 70, 4.5, FlowKind::Paragraph));
                }
                output.push(item(&generated_id, "", 10, 3.0, FlowKind::Spacer));
            }
            Block::Callout { blocks, .. } => {
                let start = output.len();
                flow_blocks(
                    blocks,
                    document,
                    pages,
                    fonts,
                    ordinal,
                    output,
                    keep_together,
                );
                for item in &mut output[start..] {
                    if item.kind == FlowKind::Paragraph {
                        item.kind = FlowKind::Callout;
                    }
                }
            }
            Block::List {
                ordered,
                items: list_items,
            } => {
                for (index, blocks) in list_items.iter().enumerate() {
                    let marker = if *ordered {
                        format!("{}. ", index + 1)
                    } else {
                        "• ".into()
                    };
                    let start = output.len();
                    flow_blocks(
                        blocks,
                        document,
                        pages,
                        fonts,
                        ordinal,
                        output,
                        keep_together,
                    );
                    if let Some(first) = output[start..]
                        .iter_mut()
                        .find(|item| !item.text.is_empty())
                    {
                        first.text.insert_str(0, &marker);
                    }
                    if let Some(last) = output[start..]
                        .iter_mut()
                        .rev()
                        .find(|item| item.kind != FlowKind::Spacer)
                    {
                        last.break_penalty = last.break_penalty.saturating_add(150);
                    }
                }
            }
            Block::Spacer(height) => output.push(item(
                &generated_id,
                "",
                10,
                height.as_mm_f32(),
                FlowKind::Spacer,
            )),
            Block::PageBreak => output.push(item(&generated_id, "", 10, 0.0, FlowKind::PageBreak)),
            Block::KeepTogether(blocks) => {
                let start = output.len();
                flow_blocks(blocks, document, pages, fonts, ordinal, output, true);
                let last = output.len().saturating_sub(1);
                for (index, item) in output[start..].iter_mut().enumerate() {
                    item.keep_with_next = start + index < last;
                }
            }
            Block::TocPlaceholder => {
                for (id, label) in document.headings() {
                    let page = pages
                        .get(&id)
                        .map(u32::to_string)
                        .unwrap_or_else(|| "?".into());
                    output.push(item(
                        &format!("toc-{id}"),
                        &format!("{label}  ···  {page}"),
                        80,
                        5.5,
                        FlowKind::Toc,
                    ));
                }
            }
        }
    }
}

fn align_segment(text: &str, align: Align) -> Vec<FlowSegment> {
    if matches!(align, Align::Start | Align::Left | Align::Justify) {
        return Vec::new();
    }
    vec![FlowSegment {
        text: text.into(),
        x: Fixed::ZERO,
        width: Fixed::from_mm(178),
        align: match align {
            Align::Center => TextAlign::Center,
            _ => TextAlign::End,
        },
    }]
}

fn item(block_id: &str, text: &str, size_tenths: u16, height_mm: f32, kind: FlowKind) -> FlowItem {
    FlowItem {
        block_id: block_id.into(),
        text: text.into(),
        height: Fixed::from_mm_f32(height_mm),
        size_tenths,
        kind,
        segments: Vec::new(),
        link: None,
        chart: None,
        keep_with_next: false,
        break_penalty: 0,
        footnotes: Vec::new(),
        defer_once: false,
    }
}

fn table_item(
    block_id: &str,
    cells: &[table::CellLayout],
    size_tenths: u16,
    height_mm: f32,
    kind: FlowKind,
) -> FlowItem {
    let line_count = cells
        .iter()
        .map(|cell| cell.lines.len())
        .max()
        .unwrap_or(1)
        .max(1);
    let height_mm = height_mm + (line_count.saturating_sub(1) as f32 * 3.5);
    let mut result = item(
        block_id,
        &cells
            .iter()
            .map(|cell| cell.lines.join(" "))
            .collect::<Vec<_>>()
            .join(" | "),
        size_tenths,
        height_mm,
        kind,
    );
    result.segments = cells
        .iter()
        .map(|cell| FlowSegment {
            text: cell
                .lines
                .iter()
                .map(String::as_str)
                .chain(std::iter::repeat("").take(line_count.saturating_sub(cell.lines.len())))
                .collect::<Vec<_>>()
                .join("\n"),
            x: cell.x,
            width: cell.width,
            align: cell.align,
        })
        .collect();
    result
}

fn break_lines(value: &str, size_tenths: u16, fonts: &mut FontEngine) -> Vec<String> {
    let mut lines = Vec::new();
    for explicit in value.split('\n') {
        lines.extend(
            linebreak::total_fit(
                &items::paragraph(explicit, size_tenths, fonts),
                Fixed::from_mm(178),
            )
            .lines,
        );
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

pub fn footnote_text(document: &Document, number: u32) -> Option<String> {
    document
        .footnotes
        .get(&number)
        .map(|inlines| doc::inline_text(inlines, &BTreeMap::new()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrapped_table_cells_increase_the_row_height_and_keep_lines() {
        let cells = vec![
            table::CellLayout {
                text: "First line second line".into(),
                lines: vec!["First line".into(), "second line".into()],
                x: Fixed::ZERO,
                width: Fixed::from_mm(80),
                align: TextAlign::Start,
                numeric: false,
            },
            table::CellLayout {
                text: "FY2024".into(),
                lines: vec!["FY2024".into()],
                x: Fixed::from_mm(80),
                width: Fixed::from_mm(40),
                align: TextAlign::Start,
                numeric: false,
            },
        ];

        let row = table_item("row", &cells, 80, 5.5, FlowKind::TableRow);
        assert_eq!(row.height, Fixed::from_mm(9));
        assert_eq!(row.segments[0].text, "First line\nsecond line");
        assert_eq!(row.segments[1].text, "FY2024\n");
    }
}
