//! Bounded OOXML reading. No relationship target is opened or executed.
use quick_xml::{NsReader, events::Event, name::ResolveResult};
use std::{
    collections::BTreeSet,
    io::{Cursor, Read},
};

pub const MAX_ARCHIVE: usize = 32 * 1024 * 1024;
const MAX_XML: usize = 8 * 1024 * 1024;
const MAX_TEXT: usize = 2 * 1024 * 1024;
pub struct Text {
    pub paragraphs: Vec<String>,
    pub gaps: BTreeSet<String>,
}

pub fn extract(bytes: &[u8]) -> Result<Text, String> {
    if bytes.is_empty() || bytes.len() > MAX_ARCHIVE {
        return Err("DOCX must contain at most 32 MB".into());
    }
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|e| format!("Invalid DOCX archive: {e}"))?;
    if archive.len() > 2048 {
        return Err("DOCX has more than 2048 archive entries".into());
    }
    let mut names = BTreeSet::new();
    for index in 0..archive.len() {
        let entry = archive.by_index(index).map_err(|e| e.to_string())?;
        if entry.enclosed_name().is_none() {
            return Err("DOCX contains an unsafe archive path".into());
        }
        if !names.insert(entry.name().to_owned()) {
            return Err("DOCX contains ambiguous duplicate archive paths".into());
        }
        if entry
            .name()
            .to_ascii_lowercase()
            .ends_with("vbaproject.bin")
        {
            return Err("Macro-enabled documents are not supported as DOCX evidence".into());
        }
    }
    if !names.contains("[Content_Types].xml") || !names.contains("word/document.xml") {
        return Err("Archive is not a Word DOCX document".into());
    }
    let mut result = Text {
        paragraphs: vec![],
        gaps: BTreeSet::new(),
    };
    if names.iter().any(|n| {
        n.starts_with("word/charts/")
            || n.starts_with("word/embeddings/")
            || n.starts_with("word/media/")
    }) {
        result.gaps.insert("Embedded images, charts and objects are retained in the original DOCX but are not interpreted as text evidence.".into());
    }
    let mut parts = vec!["word/document.xml".to_owned()];
    parts.extend(names.into_iter().filter(|name| {
        name != "word/document.xml"
            && name.starts_with("word/")
            && name.ends_with(".xml")
            && ["header", "footer", "footnotes", "endnotes", "comments"]
                .iter()
                .any(|kind| name.strip_prefix("word/").unwrap_or("").starts_with(kind))
    }));
    let mut xml_total = 0usize;
    for name in parts {
        let entry = archive.by_name(&name).map_err(|e| e.to_string())?;
        if entry.size() > MAX_XML as u64 {
            return Err("DOCX XML exceeds the 8 MB expansion limit".into());
        }
        let mut xml = Vec::new();
        entry
            .take((MAX_XML + 1) as u64)
            .read_to_end(&mut xml)
            .map_err(|e| e.to_string())?;
        xml_total = xml_total
            .checked_add(xml.len())
            .ok_or("DOCX size overflow")?;
        if xml_total > MAX_XML {
            return Err("DOCX XML exceeds the 8 MB expansion limit".into());
        }
        parse(&xml, &mut result)?;
    }
    if result.paragraphs.is_empty() {
        return Err(
            "DOCX has no readable text; image-only evidence requires OCR before verification"
                .into(),
        );
    }
    Ok(result)
}

fn parse(xml: &[u8], result: &mut Text) -> Result<(), String> {
    let mut reader = NsReader::from_reader(xml);
    let mut paragraphs: Vec<String> = vec![];
    let (mut depth, mut text_at, mut excluded_at) = (0usize, None, None);
    let mut total = result.paragraphs.iter().map(String::len).sum::<usize>();
    loop {
        let (ns, event) = reader
            .read_resolved_event()
            .map_err(|e| format!("Invalid DOCX XML: {e}"))?;
        let word = matches!(ns, ResolveResult::Bound(ref ns) if ns.as_ref() == b"http://schemas.openxmlformats.org/wordprocessingml/2006/main" || ns.as_ref() == b"http://purl.oclc.org/ooxml/wordprocessingml/main");
        if matches!(event, Event::Start(_) | Event::Empty(_)) {
            if matches!(ns, ResolveResult::Bound(ref n) if n.as_ref() == b"http://schemas.openxmlformats.org/officeDocument/2006/math" || n.as_ref() == b"http://purl.oclc.org/ooxml/officeDocument/math")
            {
                result.gaps.insert("Office Math equations are retained in the original DOCX but are not interpreted as text claims.".into());
            }
            if matches!(ns, ResolveResult::Bound(ref n) if n.as_ref() == b"http://schemas.openxmlformats.org/markup-compatibility/2006")
            {
                result.gaps.insert("Alternate content representations are present; their display selection is not inferred and may repeat text in the text view.".into());
            }
        }
        match event {
            Event::Start(ref element) => {
                depth += 1;
                if depth > 128 {
                    return Err("DOCX XML nesting exceeds 128 levels".into());
                }
                if !word {
                    continue;
                }
                match element.local_name().as_ref() {
                    b"del" | b"moveFrom" => {
                        if excluded_at.is_none() {
                            excluded_at = Some(depth);
                        }
                        result.gaps.insert("Tracked revisions are present: inserted text is displayed; deleted and moved-from text is excluded. Review revisions in the original DOCX.".into());
                    }
                    b"ins" | b"moveTo" => {
                        result.gaps.insert("Tracked revisions are present: inserted text is displayed; deleted and moved-from text is excluded. Review revisions in the original DOCX.".into());
                    }
                    b"p" if excluded_at.is_none() => paragraphs.push(String::new()),
                    b"t" if excluded_at.is_none() => text_at = Some(depth),
                    b"tbl" => {
                        result.gaps.insert("Table cell text is indexed in document order; table layout and merged-cell meaning are not inferred.".into());
                    }
                    b"fldSimple" | b"instrText" => {
                        result.gaps.insert("Field results are retained as saved in the DOCX; formulas and external links are not recalculated.".into());
                    }
                    b"drawing" | b"pict" | b"object" | b"altChunk" => {
                        result.gaps.insert("Embedded or floating content may require inspection of the original DOCX; visual placement is not reproduced in the text view.".into());
                    }
                    _ => {}
                }
            }
            Event::Empty(ref element) if word && excluded_at.is_none() => {
                match element.local_name().as_ref() {
                    b"tab" => append(&mut paragraphs, "\t", &mut total)?,
                    b"br" | b"cr" => append(&mut paragraphs, "\n", &mut total)?,
                    b"fldChar" => {
                        result.gaps.insert("Field results are retained as saved in the DOCX; formulas and external links are not recalculated.".into());
                    }
                    b"drawing" | b"pict" | b"object" | b"altChunk" => {
                        result.gaps.insert("Embedded or floating content may require inspection of the original DOCX; visual placement is not reproduced in the text view.".into());
                    }
                    _ => {}
                }
            }
            Event::Text(text) if text_at.is_some() && excluded_at.is_none() => {
                append(
                    &mut paragraphs,
                    &text
                        .xml_content(quick_xml::XmlVersion::Implicit1_0)
                        .map_err(|e| e.to_string())?,
                    &mut total,
                )?;
            }
            Event::CData(text) if text_at.is_some() && excluded_at.is_none() => {
                append(
                    &mut paragraphs,
                    &text.decode().map_err(|e| e.to_string())?,
                    &mut total,
                )?;
            }
            Event::GeneralRef(reference) if text_at.is_some() && excluded_at.is_none() => {
                let token = format!("&{};", reference.decode().map_err(|e| e.to_string())?);
                let value = quick_xml::escape::unescape(&token).map_err(|e| e.to_string())?;
                append(&mut paragraphs, &value, &mut total)?;
            }
            Event::End(ref element) => {
                if text_at == Some(depth) {
                    text_at = None;
                }
                if word && element.local_name().as_ref() == b"p" && excluded_at.is_none() {
                    let text = paragraphs.pop().ok_or("Unbalanced DOCX paragraphs")?;
                    if !text.trim().is_empty() {
                        result.paragraphs.push(text);
                    }
                    if result.paragraphs.len() > 10_000 {
                        return Err("DOCX exceeds 10000 text paragraphs".into());
                    }
                }
                if excluded_at == Some(depth) {
                    excluded_at = None;
                }
                depth = depth.checked_sub(1).ok_or("Unbalanced DOCX XML")?;
            }
            Event::DocType(_) => {
                return Err("DOCX XML document types and custom entities are forbidden".into());
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if depth != 0 || !paragraphs.is_empty() {
        return Err("Incomplete DOCX XML".into());
    }
    Ok(())
}

fn append(paragraphs: &mut [String], value: &str, total: &mut usize) -> Result<(), String> {
    let Some(paragraph) = paragraphs.last_mut() else {
        return Err("DOCX text has no paragraph location".into());
    };
    *total = total
        .checked_add(value.len())
        .ok_or("DOCX text size overflow")?;
    if *total > MAX_TEXT || paragraph.len() + value.len() > 65_536 {
        return Err("DOCX text exceeds 2 MB or a paragraph exceeds 64 KB".into());
    }
    paragraph.push_str(value);
    Ok(())
}
