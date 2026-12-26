//! Reflowed text evidence, with coordinates in the PDF viewer's top-left space.
use crate::{contracts::BBox, runtime::pdf::PdfTextChunk};
use printpdf::{
    Mm, Op, ParsedFont, PdfDocument, PdfFontHandle, PdfPage, PdfSaveOptions, Point, Pt, TextItem,
};

const WIDTH: f32 = 595.276;
const HEIGHT: f32 = 841.89;
const LEFT: f32 = 42.0;
const TOP: f32 = 75.0;
const LEADING: f32 = 16.0;
const SIZE: f32 = 10.0;
const PAGE_LINES: usize = 44;
const FONT: &[u8] = include_bytes!("../../../assets/fonts/IBMPlexSansArabic-Regular.ttf");

pub struct View {
    pub bytes: Vec<u8>,
    pub chunks: Vec<PdfTextChunk>,
    pub page_count: u32,
}

pub fn render(paragraphs: &[String]) -> Result<View, String> {
    let font = ParsedFont::from_bytes(FONT, 0, &mut Vec::new())
        .ok_or("Cannot load the bundled evidence font")?;
    let mut pdf = PdfDocument::new("DOCX text view - original layout is not reproduced");
    let handle = PdfFontHandle::External(pdf.add_font(&font));
    let mut pages = Vec::new();
    let mut ops = header(&handle);
    let mut line_number = 0usize;
    let mut chunks = Vec::new();
    for paragraph in paragraphs {
        let lines = wrap(paragraph, &font)?;
        let mut offset = 0;
        while offset < lines.len() {
            if line_number == PAGE_LINES {
                pages.push(PdfPage::new(Mm(210.0), Mm(297.0), std::mem::take(&mut ops)));
                if pages.len() >= 1000 {
                    return Err("DOCX text view exceeds 1000 pages".into());
                }
                ops = header(&handle);
                line_number = 0;
            }
            let count = (PAGE_LINES - line_number).min(lines.len() - offset);
            let first = line_number;
            let mut text = String::new();
            for line in &lines[offset..offset + count] {
                text.push_str(line);
                let displayed = line.trim_end_matches(['\n', '\r']).replace('\t', "    ");
                ops.extend(text_ops(
                    &handle,
                    &displayed,
                    TOP + line_number as f32 * LEADING,
                    SIZE,
                ));
                line_number += 1;
            }
            chunks.push(PdfTextChunk {
                page: pages.len() as u32 + 1,
                text,
                bbox: BBox {
                    x1: f64::from(LEFT - 2.0),
                    y1: f64::from(TOP + first as f32 * LEADING - SIZE - 3.0),
                    x2: f64::from(WIDTH - LEFT + 2.0),
                    y2: f64::from(TOP + (line_number - 1) as f32 * LEADING + 5.0),
                },
            });
            offset += count;
        }
        // Leave a line between paragraphs without creating empty evidence chunks.
        line_number = (line_number + 1).min(PAGE_LINES);
    }
    pages.push(PdfPage::new(Mm(210.0), Mm(297.0), ops));
    let page_count = pages.len() as u32;
    pdf.with_pages(pages);
    let bytes = pdf.save(&PdfSaveOptions::default(), &mut Vec::new());
    if !bytes.starts_with(b"%PDF-") || bytes.len() > 100 * 1024 * 1024 {
        return Err("DOCX text view could not be rendered within the PDF size limit".into());
    }
    Ok(View {
        bytes,
        chunks,
        page_count,
    })
}

fn header(font: &PdfFontHandle) -> Vec<Op> {
    text_ops(
        font,
        "DOCX text view - original layout is not reproduced",
        38.0,
        8.0,
    )
}
fn text_ops(font: &PdfFontHandle, text: &str, top: f32, size: f32) -> Vec<Op> {
    vec![
        Op::StartTextSection,
        Op::SetTextCursor {
            pos: Point {
                x: Pt(LEFT),
                y: Pt(HEIGHT - top),
            },
        },
        Op::SetFont {
            font: font.clone(),
            size: Pt(size),
        },
        Op::ShowText {
            items: vec![TextItem::Text(text.into())],
        },
        Op::EndTextSection,
    ]
}

/// Slices concatenate back to the original paragraph, including spaces and run
/// joins. Wrapping changes geometry only, never a stored assertion's characters.
fn wrap<'a>(text: &'a str, font: &ParsedFont) -> Result<Vec<&'a str>, String> {
    let mut lines = Vec::new();
    let mut start = 0;
    while start < text.len() {
        let mut width = 0.0;
        let mut end = start;
        let mut boundary = None;
        for (relative, ch) in text[start..].char_indices() {
            let position = start + relative;
            if ch == '\n' || ch == '\r' {
                end = position + ch.len_utf8();
                break;
            }
            let glyph = font.lookup_glyph_index(if ch == '\t' { ' ' as u32 } else { ch as u32 })
                .ok_or_else(|| format!("DOCX text view cannot display character U+{:04X}; export the source as PDF with embedded fonts", ch as u32))?;
            let advance = font.get_horizontal_advance(glyph) as f32 * SIZE
                / font.pdf_font_metrics.units_per_em as f32
                * if ch == '\t' { 4.0 } else { 1.0 };
            if width + advance > WIDTH - LEFT * 2.0 - 8.0 && end > start {
                if let Some(space) = boundary {
                    end = space;
                }
                break;
            }
            width += advance;
            end = position + ch.len_utf8();
            if ch.is_whitespace() {
                boundary = Some(end);
            }
        }
        if end == start {
            return Err("DOCX text could not be laid out".into());
        }
        lines.push(&text[start..end]);
        start = end;
    }
    Ok(lines)
}
