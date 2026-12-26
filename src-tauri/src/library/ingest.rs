use chrono::Utc;
use rusqlite::{OptionalExtension, params};

use crate::index::database::Database;

pub struct LibraryDocument<'a> {
    pub logical_id: &'a str,
    pub doc_type: &'a str,
    pub issuer: &'a str,
    pub period: Option<&'a str>,
    pub language: &'a str,
    pub url: &'a str,
    pub canonical_url: Option<&'a str>,
    pub version_date: Option<&'a str>,
}

pub fn pdf_text(bytes: &[u8]) -> Result<Vec<(u32, String)>, String> {
    if bytes.is_empty() || bytes.len() > 32 * 1024 * 1024 || !bytes.starts_with(b"%PDF-") {
        return Err("government document must be a PDF no larger than 32 MB".into());
    }
    let document = lopdf::Document::load_mem(bytes)
        .map_err(|error| format!("could not parse government PDF: {error}"))?;
    let mut pages = Vec::new();
    for page in document.get_pages().keys().copied().take(10_000) {
        let text = document
            .extract_text(&[page])
            .unwrap_or_default()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if !text.is_empty() {
            pages.push((page, text));
        }
    }
    if pages.is_empty() {
        return Err(
            "government PDF had no extractable text; import a searchable or OCRed copy".into(),
        );
    }
    Ok(pages)
}

pub fn persist(
    database: &Database,
    metadata: &LibraryDocument<'_>,
    snapshot_sha256: &str,
    pages: &[(u32, String)],
) -> Result<String, String> {
    let document_id = format!(
        "library:{}:{}",
        metadata.logical_id,
        &snapshot_sha256[..snapshot_sha256.len().min(16)]
    );
    database.with_connection(|connection|{
        let transaction=connection.transaction()?;
        let supersedes=transaction.query_row("SELECT document_id FROM library_meta WHERE pack_id=?1 ORDER BY rowid DESC LIMIT 1",[metadata.logical_id],|row|row.get::<_,String>(0)).optional()?;
        transaction.execute("INSERT OR IGNORE INTO library_meta(document_id,pack_id,doc_type,issuer,period,language,url,canonical_url,sha256,version_date,supersedes) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",params![document_id,metadata.logical_id,metadata.doc_type,metadata.issuer,metadata.period,metadata.language,metadata.url,metadata.canonical_url,snapshot_sha256,metadata.version_date,supersedes])?;
        for (index,(page,text)) in pages.iter().enumerate(){
            let anchor=super::anchors::detect(text,*page);
            let section_label=metadata.doc_type.ends_with("_sections").then(||format!("Section {page}"));
            if let Some(anchor)=&anchor{transaction.execute("INSERT OR IGNORE INTO library_anchors(document_id,kind,label,page,bbox,ord) VALUES(?1,?2,?3,?4,NULL,?5)",params![document_id,anchor.kind,anchor.label,anchor.page,anchor.ordinal])?;}
            transaction.execute("INSERT OR IGNORE INTO library_passages(document_id,ordinal,text,page,bbox,anchor_kind,anchor_label,snapshot_sha256) VALUES(?1,?2,?3,?4,NULL,?5,?6,?7)",params![document_id,index as i64,text,page,anchor.as_ref().map(|value|value.kind.as_str()).or(section_label.as_ref().map(|_|"section")),anchor.as_ref().map(|value|value.label.as_str()).or(section_label.as_deref()),snapshot_sha256])?;
        }
        transaction.commit()
    }).map_err(|error|error.to_string())?;
    Ok(document_id)
}

pub fn today() -> String {
    Utc::now().date_naive().to_string()
}
