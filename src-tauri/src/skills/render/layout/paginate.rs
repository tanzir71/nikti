use std::collections::{BTreeSet, VecDeque};

use super::{
    Fixed, TextAlign,
    doc::Document,
    flow::{self, FlowItem, FlowKind},
};
use crate::contracts::ChartSpec;

const TOP_MM: i32 = 280;
const BOTTOM_MM: i32 = 18;
const FOOTNOTE_HEIGHT_MM: i32 = 5;
const LOOKAHEAD: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub enum FragmentKind {
    Header,
    Heading,
    Paragraph,
    TableHeader,
    TableRow,
    TableFooter,
    Callout,
    Figure,
    Chart,
    Toc,
    Footnote,
    Footer,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct PlacedFragment {
    pub block_id: String,
    pub page: u32,
    pub x: Fixed,
    pub y: Fixed,
    pub width: Fixed,
    pub height: Fixed,
    pub kind: FragmentKind,
    pub text: String,
    pub size_tenths: u16,
    pub align: TextAlign,
    pub link: Option<String>,
    pub chart: Option<ChartSpec>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct PlacedPage {
    pub number: u32,
    pub fragments: Vec<PlacedFragment>,
}

pub fn paginate(mut items: Vec<FlowItem>, document: &Document) -> Vec<PlacedPage> {
    if document.prefer_single_page && fit_brief(&mut items) {
        return place_pages(vec![items], document);
    }
    let mut reservations = Vec::<Fixed>::new();
    let mut pages = Vec::new();
    for _ in 0..3 {
        pages = split_pages(items.clone(), &reservations);
        let next = pages
            .iter()
            .map(|page| footnote_reservation(page))
            .collect::<Vec<_>>();
        if next == reservations {
            break;
        }
        reservations = next;
    }
    place_pages(pages, document)
}

// Try the ordinary layout first, then tighten whitespace, then section
// headings and leading. Never remove evidence, shrink body text, or split a
// wrapped row to make a brief fit. If it cannot fit, keep normal pagination.
fn fit_brief(items: &mut [FlowItem]) -> bool {
    if items.is_empty() || items.iter().any(|item| item.kind == FlowKind::PageBreak) {
        return false;
    }
    let available = Fixed::from_mm(TOP_MM - BOTTOM_MM) - footnote_reservation(items);
    // Fixed is a per-page unit. Its saturating sum can undercount a long
    // document, so accumulate the full document height in a wider type.
    let total: i64 = items.iter().map(|item| i64::from(item.height.raw())).sum();
    let needed = total - i64::from(available.raw());
    if needed <= 0 {
        return true;
    }
    for compact in [false, true] {
        let saving = |item: &FlowItem| {
            let min = match item.kind {
                FlowKind::Spacer if item.height <= Fixed::from_mm(3) => {
                    Fixed::from_mm_f32(if compact { 0.65 } else { 1.25 })
                }
                FlowKind::Heading if compact && item.block_id != "cover" => Fixed::from_mm(6),
                FlowKind::Paragraph if compact => Fixed::from_mm_f32(4.25),
                FlowKind::TableHeader | FlowKind::TableRow | FlowKind::TableFooter if compact => {
                    // Only take padding. Each additional wrapped line still gets 3.5 mm.
                    item.height - Fixed::from_mm_f32(0.5)
                }
                FlowKind::Chart if compact => Fixed::from_mm(48),
                _ => item.height,
            };
            i64::from((item.height - min).raw().max(0))
        };
        let budget: i64 = items.iter().map(saving).sum();
        if budget < needed {
            continue;
        }
        for item in items.iter_mut() {
            // Round up in fixed point so the last line always clears the notes.
            let reduction = (saving(item) * needed + budget - 1) / budget;
            item.height = item.height - Fixed::from_raw(reduction as i32);
            if compact && item.kind == FlowKind::Heading && item.block_id != "cover" {
                item.size_tenths = item.size_tenths.min(110);
            }
        }
        return true;
    }
    false
}

fn split_pages(items: Vec<FlowItem>, reservations: &[Fixed]) -> Vec<Vec<FlowItem>> {
    let mut queue = VecDeque::from(items);
    let mut pages = Vec::<Vec<FlowItem>>::new();
    let mut page = Vec::<FlowItem>::new();
    let mut deferred = Vec::<FlowItem>::new();
    let mut table_header: Option<FlowItem> = None;
    while let Some(item) = queue.pop_front() {
        if item.kind == FlowKind::PageBreak {
            finish_page(&mut pages, &mut page);
            start_page(&mut page, &mut deferred, &table_header, queue.front());
            continue;
        }
        if item.kind == FlowKind::TableHeader {
            table_header = Some(item.clone());
        } else if !matches!(
            item.kind,
            FlowKind::TableRow | FlowKind::TableFooter | FlowKind::Spacer
        ) {
            table_header = None;
        }
        let page_index = pages.len();
        let reserve = reservations.get(page_index).copied().unwrap_or(Fixed::ZERO);
        let capacity = Fixed::from_mm(TOP_MM - BOTTOM_MM) - reserve;
        let used = content_height(&page);
        let bundle = if item.kind == FlowKind::TableHeader {
            item.height
                + queue
                    .iter()
                    .take_while(|next| next.kind == FlowKind::TableRow)
                    .take(2)
                    .fold(Fixed::ZERO, |sum, row| sum + row.height)
        } else {
            item.height
        };
        if used + bundle <= capacity || page.is_empty() {
            page.push(item);
            continue;
        }
        if item.defer_once && !page.is_empty() {
            deferred.push(item);
            continue;
        }

        let split = choose_break(&page, capacity);
        let suffix = page.split_off(split);
        finish_page(&mut pages, &mut page);
        start_page(&mut page, &mut deferred, &table_header, Some(&item));
        queue.push_front(item);
        for moved in suffix.into_iter().rev() {
            queue.push_front(moved);
        }
    }
    if !deferred.is_empty() {
        finish_page(&mut pages, &mut page);
        page.append(&mut deferred);
    }
    finish_page(&mut pages, &mut page);
    if pages.is_empty() {
        pages.push(Vec::new());
    }
    pages
}

fn start_page(
    page: &mut Vec<FlowItem>,
    deferred: &mut Vec<FlowItem>,
    table_header: &Option<FlowItem>,
    next: Option<&FlowItem>,
) {
    page.append(deferred);
    if next.is_some_and(|item| matches!(item.kind, FlowKind::TableRow | FlowKind::TableFooter))
        && let Some(header) = table_header
        && !page.iter().any(|item| item.kind == FlowKind::TableHeader)
    {
        page.push(header.clone());
    }
}

fn finish_page(pages: &mut Vec<Vec<FlowItem>>, page: &mut Vec<FlowItem>) {
    while page
        .last()
        .is_some_and(|item| item.kind == FlowKind::Spacer)
    {
        page.pop();
    }
    if !page.is_empty() {
        pages.push(std::mem::take(page));
    }
}

fn choose_break(page: &[FlowItem], capacity: Fixed) -> usize {
    let first = page.len().saturating_sub(LOOKAHEAD).max(1);
    (first..=page.len())
        .map(|index| {
            let used = content_height(&page[..index]);
            let remaining = (capacity - used).raw().max(0) as i64;
            let item = &page[index - 1];
            let keep = if item.keep_with_next {
                1_000_000_i64
            } else {
                0
            };
            let score = remaining.saturating_mul(remaining)
                + i64::from(item.break_penalty.max(0)).saturating_mul(i64::from(Fixed::SCALE))
                + keep;
            (score, index)
        })
        .min_by_key(|(score, index)| (*score, *index))
        .map(|(_, index)| index)
        .unwrap_or(page.len())
}

fn content_height(items: &[FlowItem]) -> Fixed {
    items
        .iter()
        .fold(Fixed::ZERO, |sum, item| sum + item.height)
}

fn footnote_reservation(items: &[FlowItem]) -> Fixed {
    let count = items
        .iter()
        .flat_map(|item| item.footnotes.iter().copied())
        .collect::<BTreeSet<_>>()
        .len();
    if count == 0 {
        Fixed::ZERO
    } else {
        Fixed::from_mm(2 + count as i32 * FOOTNOTE_HEIGHT_MM)
    }
}

fn place_pages(pages: Vec<Vec<FlowItem>>, document: &Document) -> Vec<PlacedPage> {
    let x = Fixed::from_mm(16);
    let width = Fixed::from_mm(178);
    pages
        .into_iter()
        .enumerate()
        .map(|(page_index, items)| {
            let number = page_index as u32 + 1;
            let mut page = PlacedPage {
                number,
                fragments: Vec::new(),
            };
            let mut y = Fixed::from_mm(TOP_MM);
            for item in &items {
                y = y - item.height;
                if item.kind != FlowKind::Spacer {
                    push(&mut page, y, x, width, item);
                }
            }
            let notes = items
                .iter()
                .flat_map(|item| item.footnotes.iter().copied())
                .collect::<BTreeSet<_>>();
            let mut note_y = Fixed::from_mm(BOTTOM_MM);
            for number in notes {
                if let Some(text) = flow::footnote_text(document, number) {
                    page.fragments.push(PlacedFragment {
                        block_id: format!("footnote-{number}"),
                        page: page.number,
                        x,
                        y: note_y,
                        width,
                        height: Fixed::from_mm(FOOTNOTE_HEIGHT_MM),
                        kind: FragmentKind::Footnote,
                        text: format!("[{number}] {text}"),
                        size_tenths: 60,
                        align: TextAlign::Start,
                        link: document
                            .footnotes
                            .get(&number)
                            .and_then(|runs| super::doc::first_link(runs)),
                        chart: None,
                    });
                    note_y += Fixed::from_mm(FOOTNOTE_HEIGHT_MM);
                }
            }
            page
        })
        .collect()
}

fn push(page: &mut PlacedPage, y: Fixed, x: Fixed, width: Fixed, item: &FlowItem) {
    let kind = match item.kind {
        FlowKind::Heading => FragmentKind::Heading,
        FlowKind::Paragraph => FragmentKind::Paragraph,
        FlowKind::TableHeader => FragmentKind::TableHeader,
        FlowKind::TableRow => FragmentKind::TableRow,
        FlowKind::TableFooter => FragmentKind::TableFooter,
        FlowKind::Callout => FragmentKind::Callout,
        FlowKind::Figure => FragmentKind::Figure,
        FlowKind::Chart => FragmentKind::Chart,
        FlowKind::Toc => FragmentKind::Toc,
        FlowKind::Spacer | FlowKind::PageBreak => return,
    };
    let fragment =
        |text: String, offset: Fixed, fragment_width: Fixed, align: TextAlign| PlacedFragment {
            block_id: item.block_id.clone(),
            page: page.number,
            x: x + offset,
            y,
            width: fragment_width,
            height: item.height,
            kind,
            text,
            size_tenths: item.size_tenths,
            align,
            link: item.link.clone(),
            chart: item.chart.clone(),
        };
    if item.segments.is_empty() {
        page.fragments.push(fragment(
            item.text.clone(),
            Fixed::ZERO,
            width,
            TextAlign::Start,
        ));
    } else {
        page.fragments.extend(item.segments.iter().map(|segment| {
            fragment(
                segment.text.clone(),
                segment.x,
                segment.width,
                segment.align,
            )
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::super::doc::{Inline, TextStyle};
    use super::*;

    fn brief() -> Document {
        Document {
            title: "Memo".into(),
            prefer_single_page: true,
            context: String::new(),
            classification: "Internal".into(),
            run_label: None,
            blocks: Vec::new(),
            footnotes: [(
                1,
                vec![Inline::Link {
                    target: "https://example.org/filing.pdf".into(),
                    inlines: vec![Inline::Text {
                        text: "Filing, page 3".into(),
                        style: TextStyle::default(),
                    }],
                }],
            )]
            .into_iter()
            .collect(),
        }
    }

    fn line(index: usize) -> FlowItem {
        FlowItem {
            block_id: format!("line-{index}"),
            text: format!("Amount {index} [1]"),
            height: Fixed::from_mm_f32(5.5),
            size_tenths: 80,
            kind: FlowKind::Paragraph,
            segments: Vec::new(),
            link: None,
            chart: None,
            keep_with_next: false,
            break_penalty: 0,
            footnotes: vec![1],
            defer_once: false,
        }
    }

    #[test]
    fn small_overflow_keeps_all_lines_and_the_linked_note() {
        let items: Vec<_> = (0..49).map(line).collect();
        let mut document = brief();
        let pages = paginate(items.clone(), &document);
        assert_eq!(pages.len(), 1);
        let parts = &pages[0].fragments;
        assert_eq!(parts.len(), items.len() + 1);
        for (fragment, item) in parts.iter().zip(&items) {
            assert_eq!(fragment.text, item.text);
            assert_eq!(fragment.size_tenths, item.size_tenths);
            assert!(fragment.y >= Fixed::from_mm(BOTTOM_MM + FOOTNOTE_HEIGHT_MM + 2));
        }
        let note = parts.last().unwrap();
        assert_eq!(note.kind, FragmentKind::Footnote);
        assert_eq!(note.link.as_deref(), Some("https://example.org/filing.pdf"));
        document.prefer_single_page = false;
        assert_eq!(paginate(items, &document).len(), 2);
    }

    #[test]
    fn preserve_explicit_breaks_and_normal_spacing_when_a_brief_cannot_fit() {
        let mut items: Vec<_> = (0..100).map(line).collect();
        let original = items.clone();
        assert!(!fit_brief(&mut items));
        assert_eq!(items, original);
        let pages = paginate(items, &brief());
        assert!(pages.len() > 1);
        assert_eq!(
            pages
                .iter()
                .flat_map(|p| &p.fragments)
                .filter(|f| f.kind == FragmentKind::Paragraph)
                .count(),
            original.len()
        );
        let mut page_break = line(1);
        page_break.kind = FlowKind::PageBreak;
        assert_eq!(
            paginate(vec![line(0), page_break, line(2)], &brief()).len(),
            2
        );
    }
}
