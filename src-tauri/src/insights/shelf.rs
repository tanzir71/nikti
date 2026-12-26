use crate::{
    AppState,
    contracts::BBox,
    index::database::Database,
    runtime::{ocr, pdf, workbook},
};
use rusqlite::{OptionalExtension, params};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::path::Path;
use tauri::State;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShelfItem {
    id: String,
    title: String,
    company_id: Option<String>,
    company: String,
    kind: String,
    period: Option<String>,
    origin: String,
    added: Option<i64>,
    opens: u32,
    hash: String,
    pages: Option<i64>,
    page: Option<i64>,
    bbox: Option<BBox>,
    figure: Option<String>,
    sentence: String,
    magnitude: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Passage {
    document_id: String,
    page: i64,
    text: String,
    bbox: Option<BBox>,
}

#[derive(Serialize)]
pub struct Imported {
    pub id: String,
    pub existing: bool,
}

#[derive(Clone, Copy)]
pub(crate) enum ImportSource<'a> {
    Upload,
    CompanyPdf,
    WatchedFolder,
    Pilot(&'a crate::pilot::Receipt),
}

// A previously indexed hash alone cannot prove the duplicate is available
// in the Library. Compare the saved PDF with the bytes just approved by the
// user without reopening the database or allocating another whole PDF.
fn same_pdf(root: &Path, relative: &str, bytes: &[u8]) -> bool {
    use std::io::Read;
    let relative = Path::new(relative);
    if Database::ensure_relative_path(relative).is_err() {
        return false;
    }
    let Ok(root) = root.canonicalize() else {
        return false;
    };
    let Ok(path) = root.join(relative).canonicalize() else {
        return false;
    };
    if !path.starts_with(&root) || !path.is_file() {
        return false;
    }
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    let mut buffer = [0; 16 * 1024];
    for chunk in bytes.chunks(buffer.len()) {
        let data = &mut buffer[..chunk.len()];
        if file.read_exact(data).is_err() || data != chunk {
            return false;
        }
    }
    matches!(file.read(&mut buffer[..1]), Ok(0))
}

pub(crate) fn insert_file(
    database: &Database,
    root: &Path,
    title: &str,
    bytes: &[u8],
    company: Option<&str>,
    source: ImportSource<'_>,
    supplied: Option<(u32, Vec<pdf::PdfTextChunk>)>,
) -> Result<Imported, String> {
    if title.is_empty() || title.contains(['/', '\\', '\0']) || bytes.len() > 100 * 1024 * 1024 {
        return Err("Invalid file name or size.".into());
    }
    let (origin, assign) = match source {
        ImportSource::CompanyPdf => {
            let entity = company.ok_or("Select a company for the PDF.")?;
            if !title.to_ascii_lowercase().ends_with(".pdf") || !bytes.starts_with(b"%PDF-") {
                return Err("Choose a PDF for the selected company.".into());
            }
            database
                .with_connection(|db| {
                    db.query_row(
                        "SELECT id FROM entities WHERE id=?1 AND kind='company'",
                        [entity],
                        |r| r.get::<_, String>(0),
                    )
                })
                .map_err(|_| "The selected company is no longer available.")?;
            ("Upload", Some(entity))
        }
        ImportSource::Upload => ("Upload", None),
        ImportSource::WatchedFolder => ("Watched folder", None),
        ImportSource::Pilot(_) => ("Pilot", None),
    };
    let digest = hex::encode(Sha256::digest(bytes));
    let existing=database.with_connection(|db|{
        let tx=db.transaction()?;
        let id=tx.query_row(
            "SELECT id FROM documents WHERE content_hash=?1 OR content_hash='sha256:'||?1
             ORDER BY stale,CASE WHEN company_id=?2 THEN 0 WHEN company_id IS NULL THEN 1 ELSE 2 END,id LIMIT 1",
            params![digest,company],|r|r.get::<_,String>(0)).optional()?;
        let Some(id)=id else {return Ok(None)};
        if tx.execute("UPDATE library_files SET hidden=0 WHERE document_id=?1 AND hidden=1",[&id])?>0{
            tx.execute("UPDATE documents SET stale=0 WHERE id=?1",[&id])?;
        }
        if let Some(entity)=assign
            && !assign_existing_pdf(&tx,&id,entity)? {
            // The transaction drops without reviving a hidden, unrelated file.
            return Ok(Some(Err("This file is already saved elsewhere in the Library. Its company was left unchanged.".to_string())));
        }
        if let ImportSource::Pilot(receipt)=source {
            let path:Option<String>=tx.query_row("SELECT relative_path FROM documents WHERE id=?1",[&id],|r|r.get(0))?;
            if !path.is_some_and(|path|same_pdf(root,&path,bytes)) {
                return Ok(Some(Err("The saved copy of this PDF is missing or changed. Review its Library entry before retrying.".into())));
            }
            // Even a PDF already indexed as an attachment must have a Library
            // entry. Preserve any title, company and origin the user already set.
            tx.execute("INSERT OR IGNORE INTO library_files(document_id,title,origin,collection)
                VALUES(?1,?2,'Pilot','upload')",params![id,title])?;
            receipt.pdf(&tx,&id)?;
        }
        tx.commit()?;
        Ok(Some(Ok(Imported{id,existing:true})))
    }).map_err(|e|e.to_string())?;
    if let Some(existing) = existing {
        return existing;
    }
    let ext = title
        .rsplit('.')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let kind = if title.to_lowercase().contains("transcript") {
        "transcript"
    } else if company.is_some() && ext == "pdf" {
        "filing"
    } else {
        "upload"
    };
    let publish = |tx: &rusqlite::Transaction<'_>, id: &str| -> rusqlite::Result<()> {
        tx.execute(
            "INSERT INTO library_files(document_id,title,origin,collection) VALUES(?1,?2,?3,?4)
             ON CONFLICT(document_id) DO UPDATE SET hidden=0",
            params![id, title, origin, kind],
        )?;
        if let ImportSource::Pilot(receipt) = source {
            receipt.pdf(tx, id)?;
        }
        Ok(())
    };
    let mut needs_ocr = false;
    let id = match ext.as_str() {
        "xlsx" => {
            let portfolio = workbook::parse_portfolio(bytes, None).map_err(|e| e.to_string())?;
            let path = std::path::PathBuf::from("imports").join(format!("{digest}.xlsx"));
            std::fs::create_dir_all(root.join("imports")).map_err(|e| e.to_string())?;
            std::fs::write(root.join(&path), bytes).map_err(|e| e.to_string())?;
            workbook::persist_portfolio(database, &path, bytes, &portfolio)
                .map_err(|e| e.to_string())?
        }
        "docx" => {
            crate::runtime::docx::import_with_progress(
                database,
                root,
                title,
                company.unwrap_or(""),
                bytes,
                |_, _| {},
            )
            .map_err(|e| e.to_string())?
            .document_id
        }
        "pdf" => {
            let (page_count, chunks) = if let Some(content) = supplied {
                content
            } else {
                let doc = lopdf::Document::load_mem(bytes).map_err(|e| e.to_string())?;
                let pages = doc.get_pages();
                if pages.is_empty() || pages.len() > 10_000 {
                    return Err("PDF page count is outside the supported range.".into());
                }
                let mut chunks = Vec::new();
                let mut total = 0;
                for &page in pages.keys() {
                    if let Ok(text) = doc.extract_text(&[page]) {
                        if text.trim().is_empty() {
                            continue;
                        }
                        total += text.len();
                        if total > 10 * 1024 * 1024 {
                            return Err("Extracted PDF text exceeds 10 MB.".into());
                        }
                        chunks.push(pdf::PdfTextChunk {
                            page,
                            text,
                            bbox: BBox {
                                x1: 0.,
                                y1: 0.,
                                x2: 1.,
                                y2: 1.,
                            },
                        });
                    }
                }
                (pages.len() as u32, chunks)
            };
            needs_ocr = chunks.is_empty();
            let result = pdf::import_with_optional_company(
                database,
                root,
                title,
                company,
                bytes,
                page_count,
                chunks,
                |_, _| {},
                Some(&publish),
            );
            result.map_err(|e| e.to_string())?.document_id
        }
        _ => return Err("Choose a PDF, DOCX or XLSX file.".into()),
    };
    if needs_ocr
        && let Ok(use_pack) = ocr::prefers_pack(database)
        && let Ok(spans) =
            ocr::recognize_pdf(use_pack, bytes, &tokio_util::sync::CancellationToken::new())
    {
        // Keep the original file if recognition is unavailable. The reader
        // offers a retry after a language or engine pack is installed.
        let _ = ocr::persist_spans(database, &id, &digest, &spans);
    }
    if ext != "pdf" {
        database
            .with_connection(|db| {
                let tx = db.transaction()?;
                publish(&tx, &id)?;
                super::capture(&tx, &id)?;
                tx.commit()
            })
            .map_err(|e| e.to_string())?;
    }
    Ok(Imported {
        id,
        existing: false,
    })
}

// Only an explicit company PDF import can claim an unassigned upload.
// Folder watchers and general duplicate imports never assign a company.
fn assign_existing_pdf(
    tx: &rusqlite::Connection,
    id: &str,
    company: &str,
) -> rusqlite::Result<bool> {
    let saved: Option<Option<String>> = tx
        .query_row(
            "SELECT company_id FROM documents WHERE id=?1 AND source='local'
         AND id GLOB 'local-pdf:*' AND lower(relative_path) LIKE '%.pdf' AND stale=0",
            [id],
            |r| r.get(0),
        )
        .optional()?;
    match saved {
        None => return Ok(false),
        Some(Some(assigned)) => return Ok(assigned == company),
        Some(None) => {}
    }
    if tx.execute(
        "UPDATE documents SET company_id=?2 WHERE id=?1 AND company_id IS NULL
                AND EXISTS(SELECT 1 FROM entities WHERE id=?2 AND kind='company')",
        params![id, company],
    )? != 1
    {
        return Ok(false);
    }
    tx.execute(
        "UPDATE library_files SET collection='filing' WHERE document_id=?1 AND collection='upload'",
        [id],
    )?;
    tx.execute("UPDATE folder_receipts SET result='added',detail=NULL WHERE document_id=?1 AND result='review' AND undone_at IS NULL",[id])?;
    tx.execute("DELETE FROM file_insights WHERE document_id=?1", [id])?;
    super::capture(tx, id)?;
    Ok(true)
}

#[tauri::command]
pub async fn shelf_import(
    state: State<'_, AppState>,
    name: String,
    bytes: Vec<u8>,
    company: Option<String>,
    page_count: Option<u32>,
    chunks: Option<Vec<pdf::PdfTextChunk>>,
    assign_unlinked: Option<bool>,
) -> Result<Imported, String> {
    state.require_portfolio()?;
    let database = state.database.clone();
    let workspace = database.active_workspace();
    let root = crate::workspace::root().map_err(|e| e.to_string())?;
    let imported = tauri::async_runtime::spawn_blocking(move || {
        let _guard = super::IMPORT_LOCK.lock().map_err(|e| e.to_string())?;
        if database.active_workspace() != workspace {
            return Err("Workspace changed during import.".into());
        }
        let source = if assign_unlinked.unwrap_or(false) {
            ImportSource::CompanyPdf
        } else {
            ImportSource::Upload
        };
        insert_file(
            &database,
            &root,
            &name,
            &bytes,
            company.as_deref(),
            source,
            page_count.zip(chunks),
        )
    })
    .await
    .map_err(|e| e.to_string())??;
    if !imported.existing && workspace == state.database.active_workspace() {
        super::wording::refine(&state, &imported.id).await;
    }
    Ok(imported)
}

#[tauri::command]
pub fn shelf_list(state: State<'_, AppState>) -> Result<Vec<ShelfItem>, String> {
    state.database.with_connection(|db|{
        // Backfill earlier imports and sample documents only once.
        let mut pending=db.prepare("SELECT d.id FROM documents d LEFT JOIN file_insights f ON f.document_id=d.id
            WHERE d.stale=0 AND (f.content_hash IS NULL OR f.content_hash<>d.content_hash)")?;
        let ids=pending.query_map([],|r|r.get(0))?.collect::<rusqlite::Result<Vec<String>>>()?;
        drop(pending);
        if !ids.is_empty(){
            let tx=db.transaction()?;
            for id in ids {super::capture(&tx,&id)?;}
            tx.commit()?;
        }
        let mut q=db.prepare(
            "SELECT d.id,l.title,d.relative_path,d.company_id,coalesce(e.canonical_name,d.company_id,'Unassigned'),
             coalesce(l.collection,CASE WHEN d.company_id IS NOT NULL AND d.page_count>0 THEN 'filing' ELSE 'upload' END),
             CASE WHEN l.origin='Public source' THEN (SELECT max(period) FROM fact_claims WHERE source_document_id=d.id AND active=1)
                 ELSE (SELECT max(period) FROM facts WHERE source_document_id=d.id) END,coalesce(l.origin,'Upload'),
             coalesce(d.indexed_at,d.fetched_at),coalesce(l.opens,0),d.content_hash,d.page_count,
             f.page,f.bbox,f.figure,f.sentence,f.magnitude
             FROM documents d LEFT JOIN library_files l ON d.id=l.document_id
             LEFT JOIN entities e ON d.company_id=e.id JOIN file_insights f ON f.document_id=d.id
             WHERE d.stale=0 AND coalesce(l.hidden,0)=0 ORDER BY 9 DESC,d.id")?;
        q.query_map([],|r|{
            let id:String=r.get(0)?;
            let path:Option<String>=r.get(2)?;
            let title:Option<String>=r.get(1)?;
            Ok(ShelfItem{
                title:title.or_else(||path.and_then(|p|p.rsplit(['/', '\\']).next().map(str::to_owned))).unwrap_or_else(||id.clone()),
                id,company_id:r.get(3)?,company:r.get(4)?,kind:r.get(5)?,period:r.get(6)?,origin:r.get(7)?,added:r.get(8)?,opens:r.get(9)?,
                hash:r.get(10)?,pages:r.get(11)?,page:r.get(12)?,bbox:r.get::<_,Option<String>>(13)?.and_then(|v|serde_json::from_str(&v).ok()),
                figure:r.get(14)?,sentence:r.get(15)?,magnitude:r.get(16)?,
            })
        })?.collect()
    }).map_err(|e|e.to_string())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportStep {
    observation_hash: Option<String>,
    session: String,
    source: String,
    hash: String,
    action: String,
    target: String,
    result: String,
    at: i64,
}

#[derive(Serialize)]
pub struct ShelfReader {
    #[serde(rename = "browserPreview")]
    browser_preview: Option<serde_json::Value>,
    #[serde(rename = "canRecognize")]
    can_recognize: bool,
    #[serde(rename = "hasOcr")]
    has_ocr: bool,
    passages: Vec<Passage>,
    history: Vec<ImportStep>,
    #[serde(rename = "tableEvidence")]
    table_evidence: Option<serde_json::Value>,
}

#[tauri::command]
pub fn shelf_open(state: State<'_, AppState>, id: String) -> Result<ShelfReader, String> {
    reader_data(&state.database, id, true)
}

#[tauri::command]
pub async fn shelf_recognize(
    state: State<'_, AppState>,
    id: String,
) -> Result<ShelfReader, String> {
    state.require_portfolio()?;
    state.require_primary_workspace()?;
    let database = state.database.clone();
    let root = crate::workspace::root()?;
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = super::IMPORT_LOCK.lock().map_err(|e| e.to_string())?;
        let ensure_workspace = || {
            if database.active_workspace() != crate::contracts::WorkspaceId::Primary {
                return Err("Workspace changed during text recognition.".to_owned());
            }
            Ok(())
        };
        ensure_workspace()?;
        let expected = database
            .with_connection(|db| ocr::retry_hash(db, &id))
            .map_err(|e| e.to_string())?
            .ok_or_else(|| ocr::OcrError::Changed.to_string())?;
        let bytes = pdf::read_bytes(&database, &root, &id).map_err(|e| e.to_string())?;
        if expected != format!("sha256:{}", hex::encode(Sha256::digest(&bytes))) {
            return Err(ocr::OcrError::Changed.to_string());
        }
        let use_pack = ocr::prefers_pack(&database).map_err(|e| e.to_string())?;
        let spans = ocr::recognize_pdf(
            use_pack,
            &bytes,
            &tokio_util::sync::CancellationToken::new(),
        )
        .map_err(|e| e.to_string())?;
        ensure_workspace()?;
        ocr::persist_spans(&database, &id, &expected, &spans).map_err(|e| e.to_string())?;
        ensure_workspace()?;
        reader_data(&database, id, false)
    })
    .await
    .map_err(|e| e.to_string())?
}

fn reader_data(database: &Database, id: String, count_open: bool) -> Result<ShelfReader, String> {
    database.with_connection(|db| {
        let tx=db.transaction()?;
        let path: Option<String> = tx.query_row(
            "SELECT relative_path FROM documents WHERE id=?1 AND stale=0", [&id], |r|r.get(0))?;
        if count_open {
        let name=path.as_deref().and_then(|p|p.rsplit(['/', '\\']).next()).filter(|s| !s.is_empty()).unwrap_or(&id);
        tx.execute("INSERT INTO library_files(document_id,title,origin,collection,opens)
            SELECT id,?2,'Upload',CASE WHEN company_id IS NOT NULL AND page_count>0 THEN 'filing' ELSE 'upload' END,1
            FROM documents WHERE id=?1 ON CONFLICT(document_id) DO UPDATE SET opens=opens+1",params![id,name])?;
        }
        let can_recognize=database.active_workspace()==crate::contracts::WorkspaceId::Primary
            && ocr::retry_hash(&tx,&id)?.is_some();
        let has_ocr=tx.prepare("SELECT 1 FROM chunks WHERE document_id=?1 AND extraction_method='ocr'")?.exists([&id])?;
        let passages = {
            let mut q=tx.prepare("SELECT page,text,bbox FROM chunks WHERE document_id=?1 AND page>0
                AND (extraction_method<>'ocr' OR ocr_confidence>=0.8) ORDER BY page,ordinal LIMIT 500")?;
            q.query_map([&id],|r|Ok(Passage{document_id:id.clone(),page:r.get(0)?,text:r.get(1)?,
                bbox:r.get::<_,Option<String>>(2)?.and_then(|v|serde_json::from_str(&v).ok())}))?.collect::<rusqlite::Result<_>>()?
        };
        let history = {
            let mut q=tx.prepare("SELECT p.session_id,p.source_url,p.content_hash,s.action,s.target,s.result,s.at,s.observation_hash
                FROM pilot_documents p JOIN pilot_steps s ON s.session_id=p.session_id
                JOIN pilot_sessions a ON a.id=p.session_id WHERE p.document_id=?1
                ORDER BY a.created_at DESC,p.session_id,s.id")?;
            q.query_map([&id], |r|Ok(ImportStep{session:r.get(0)?,source:r.get(1)?,hash:r.get(2)?,
                action:r.get(3)?,target:r.get(4)?,result:r.get(5)?,at:r.get(6)?,observation_hash:r.get(7)?}))?.collect::<rusqlite::Result<_>>()?
        };
        let browser_preview=tx.query_row(
          "SELECT json_extract(s.result,'$.browserPreview') FROM pilot_documents p
           JOIN pilot_sessions s ON s.id=p.session_id
           WHERE p.document_id=?1 AND s.phase='done' AND json_extract(s.result,'$.documentId')=p.document_id
             AND json_type(s.result,'$.browserPreview')='object'
           ORDER BY s.created_at DESC,s.id LIMIT 1",
          [&id],|r|r.get::<_,String>(0)).optional()?
            .map(|raw|serde_json::from_str(&raw).map_err(crate::models::store::json_error)).transpose()?;
        let table_evidence=if id.starts_with("pilot/") {
            let raw:Option<String>=tx.query_row(
              "SELECT json_extract(s.result,'$.tableEvidence') FROM pilot_documents p JOIN pilot_sessions s ON s.id=p.session_id
               WHERE p.document_id=?1 AND s.phase='done' AND json_extract(s.result,'$.documentId')=p.document_id
                AND json_type(s.result,'$.tableEvidence')='object' LIMIT 1",
              [&id], |r|r.get(0)).optional()?;
            raw.map(|raw|serde_json::from_str(&raw).map_err(crate::models::store::json_error)).transpose()?
        } else { None };
        tx.commit()?;
        Ok(ShelfReader{browser_preview,can_recognize,has_ocr,passages,history,table_evidence})
    }).map_err(|e|e.to_string())
}

#[tauri::command]
pub fn shelf_search(state: State<'_, AppState>, query: String) -> Result<Vec<Passage>, String> {
    let tokens = query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| {
            s.len() > 1
                && ![
                    "what", "when", "were", "where", "the", "was", "and", "for", "how", "did",
                    "from",
                ]
                .contains(&s.to_lowercase().as_str())
        })
        .take(12)
        .map(|s| format!("\"{s}\""))
        .collect::<Vec<_>>();
    if tokens.is_empty() {
        return Ok(vec![]);
    }
    state.database.with_connection(|db|{
        let mut q=db.prepare(
            "SELECT c.document_id,c.page,snippet(chunks_fts,0,'','','…',30),c.bbox FROM chunks_fts
             JOIN chunks c ON chunks_fts.rowid=c.id JOIN documents d ON c.document_id=d.id
             LEFT JOIN library_files f ON f.document_id=d.id WHERE chunks_fts MATCH ?1 AND c.page>0 AND d.stale=0
             AND coalesce(f.hidden,0)=0 AND (c.extraction_method<>'ocr' OR c.ocr_confidence>=0.8)
             ORDER BY bm25(chunks_fts) LIMIT 40")?;
        q.query_map([tokens.join(" OR ")],|r|Ok(Passage{document_id:r.get(0)?,page:r.get(1)?,text:r.get(2)?,
            bbox:r.get::<_,Option<String>>(3)?.and_then(|v|serde_json::from_str(&v).ok())}))?.collect()
    }).map_err(|e|e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn duplicate_filings_only_claim_unassigned_copies_with_explicit_selection() {
        let db = Database::open_in_memory().unwrap();
        let bytes = b"%PDF-test";
        let hash = format!("sha256:{}", hex::encode(Sha256::digest(bytes)));
        db.with_connection(|c| {
            c.execute_batch("INSERT INTO entities(id,kind,canonical_name) VALUES('a','company','A'),('b','company','B')")?;
            c.execute("INSERT INTO documents(id,source,relative_path,content_hash)
                       VALUES('local-pdf:test','local','filing.pdf',?1)",[hash])?;
            c.execute_batch("INSERT INTO library_files(document_id,title,origin,collection)
                             VALUES('local-pdf:test','filing.pdf','Upload','upload')")?;
            Ok(())
        }).unwrap();
        let add = |company, source| {
            insert_file(
                &db,
                Path::new("."),
                "filing.pdf",
                bytes,
                Some(company),
                source,
                None,
            )
        };
        let owner = || {
            db.with_connection(|c| {
                c.query_row(
                    "SELECT company_id FROM documents WHERE id='local-pdf:test'",
                    [],
                    |r| r.get::<_, Option<String>>(0),
                )
            })
            .unwrap()
        };
        assert!(add("a", ImportSource::WatchedFolder).unwrap().existing);
        assert_eq!(owner(), None);
        assert!(add("b", ImportSource::CompanyPdf).unwrap().existing);
        assert!(add("a", ImportSource::CompanyPdf).is_err());
        assert_eq!(owner().as_deref(), Some("b"));
    }
}
