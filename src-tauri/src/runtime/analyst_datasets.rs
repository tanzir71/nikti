//! Immutable, bounded analyst input in the private store. No provider inference.
use crate::{
    charts::dataset::{self, Dataset},
    contracts::{BBox, Citation, ProvenanceClass},
    index::database::Database,
    runtime::{
        terminal::{self, TerminalNextAction, TerminalOutput},
        threads,
    },
};
use chrono::{TimeZone, Utc};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use ts_rs::TS;
use uuid::Uuid;

pub const NOTE: &str = "Analyst CSV input: values have not been mapped to financial concepts or checked against independent sources. Citations identify data records after the header, not PDF pages. Empty cells are missing values, not zero.";

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ImportedDataset {
    pub id: String,
    pub document_id: String,
    pub file_name: String,
    pub content_hash: String,
    pub rows: u32,
    pub columns: u32,
    pub command: String,
}

struct Stored {
    id: String,
    thread_id: Uuid,
    document: String,
    scope: String,
    file: String,
    hash: String,
    bytes: Vec<u8>,
    imported_at: i64,
    actor: String,
}
fn hash(bytes: &[u8]) -> String {
    format!("sha256:{}", hex::encode(Sha256::digest(bytes)))
}
fn load(db: &Database, id: &str) -> Result<Stored, String> {
    db.with_connection(|c| c.query_row(
        "SELECT a.id,a.thread_id,a.document_id,a.scope,a.file_name,a.content_hash,a.source_bytes,a.imported_at,a.imported_by,d.content_hash FROM analyst_datasets a JOIN documents d ON d.id=a.document_id WHERE a.id=?1",
        [id], |r| {
            let digest: String = r.get(5)?;
            if digest != r.get::<_, String>(9)? { return Err(rusqlite::Error::InvalidQuery); }
            let thread_id = Uuid::parse_str(&r.get::<_, String>(1)?)
                .map_err(|_| rusqlite::Error::InvalidQuery)?;
            Ok(Stored { id:r.get(0)?,thread_id,document:r.get(2)?,scope:r.get(3)?,file:r.get(4)?,hash:digest,bytes:r.get(6)?,imported_at:r.get(7)?,actor:r.get(8)? })
        })).map_err(|e|format!("CSV source cannot be loaded: {e}"))
}
fn verified(source: &Stored) -> Result<Dataset, String> {
    if hash(&source.bytes) != source.hash {
        return Err("CSV source hash does not match the retained original".into());
    }
    dataset::parse_csv(&source.bytes)
}
fn metadata(source: &Stored, data: &Dataset) -> ImportedDataset {
    ImportedDataset {
        id: source.id.clone(),
        document_id: source.document.clone(),
        file_name: source.file.clone(),
        content_hash: source.hash.clone(),
        rows: data.rows.len() as u32,
        columns: data.columns.len() as u32,
        command: format!("{} DATASET {}", source.scope, source.id),
    }
}

pub fn import(
    db: &Database,
    thread_id: Uuid,
    file: &str,
    bytes: &[u8],
) -> Result<ImportedDataset, String> {
    let data = dataset::parse_csv(bytes)?;
    let name = file.rsplit(['/', '\\']).next().unwrap_or_default();
    if name.len() > 240
        || !name.to_ascii_lowercase().ends_with(".csv")
        || name.chars().any(char::is_control)
    {
        return Err("Choose a CSV file with a valid file name".into());
    }
    let thread = threads::get(db, thread_id)
        .map_err(|e| e.to_string())?
        .ok_or("CSV destination thread does not exist")?;
    let scope = terminal::terminal_symbol(&thread.scope);
    let digest = hash(bytes);
    let existing: Option<String> = db
        .with_connection(|c| {
            c.query_row(
                "SELECT id FROM analyst_datasets WHERE thread_id=?1 AND content_hash=?2",
                params![thread_id.to_string(), digest],
                |r| r.get(0),
            )
            .optional()
        })
        .map_err(|e| e.to_string())?;
    if let Some(id) = existing {
        let source = load(db, &id)?;
        return Ok(metadata(&source, &verified(&source)?));
    }
    let id = Uuid::new_v4().to_string();
    let document = format!("analyst-csv:{id}");
    // This is a local import identity, never a claim of authenticated authorship.
    let source = Stored {
        id,
        thread_id,
        document,
        scope,
        file: name.into(),
        hash: digest,
        bytes: bytes.into(),
        imported_at: Utc::now().timestamp(),
        actor: "local-user (unverified)".into(),
    };
    db.with_connection(|c| {
        let tx=c.transaction()?;
        tx.execute("INSERT INTO documents(id,source,content_hash,backend_record_id,fetched_at) VALUES (?1,'local',?2,?3,?4)",params![source.document,source.hash,format!("analyst-csv:{}",source.id),source.imported_at])?;
        tx.execute("INSERT INTO analyst_datasets(id,thread_id,scope,document_id,file_name,source_bytes,content_hash,imported_by,imported_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",params![source.id,thread_id.to_string(),source.scope,source.document,source.file,source.bytes,source.hash,source.actor,source.imported_at])?;
        tx.commit()
    }).map_err(|e|e.to_string())?;
    Ok(metadata(&source, &data))
}

fn citation(source: &Stored, index: usize) -> Result<Citation, String> {
    Ok(Citation {
        document_id: source.document.clone(),
        backend_record_id: format!("analyst-csv:{}:record:{}", source.id, index + 1),
        page: (index + 1) as u32,
        bbox: BBox {
            x1: 0.,
            y1: 0.,
            x2: 0.,
            y2: 0.,
        },
        record_as_of: Utc
            .timestamp_opt(source.imported_at, 0)
            .single()
            .ok_or("Invalid CSV import time")?,
    })
}
pub fn query(
    db: &Database,
    thread_id: Uuid,
    thread_scope: &str,
    scope: &str,
    id: &str,
) -> Result<TerminalOutput, String> {
    terminal::authorize_scope(db, thread_scope, scope).map_err(|e| e.to_string())?;
    let source = load(db, id)?;
    // A UUID never grants access to a dataset from another thread scope.
    if source.thread_id != thread_id
        || source.scope != terminal::terminal_symbol(thread_scope)
        || source.scope != scope
    {
        return Err("CSV dataset belongs to a different scope".into());
    }
    let data = verified(&source)?;
    let mut output = TerminalOutput::empty(NOTE, TerminalNextAction::AdjustQuery);
    output.message = format!(
        "{} · {} analyst records · imported by {}",
        source.file,
        data.rows.len(),
        source.actor
    );
    output.row_citations = (0..data.rows.len())
        .map(|i| citation(&source, i).map(|c| vec![c]))
        .collect::<Result<_, _>>()?;
    output.column_provenance = data
        .columns
        .iter()
        .map(|c| (c.clone(), ProvenanceClass::Analyst))
        .collect();
    output.column_labels = data.labels;
    output.columns = data.columns;
    output.rows = data.rows;
    output.next_action = None;
    Ok(output)
}

/// A cited record is reconstructed from the hash-verified original, including
/// its original headers. Quoted multiline fields remain one CSV record.
pub fn excerpt(db: &Database, cited: &Citation) -> Result<Option<String>, String> {
    let Some(id) = cited.document_id.strip_prefix("analyst-csv:") else {
        return Ok(None);
    };
    let source = load(db, id)?;
    let data = verified(&source)?;
    let index = cited.page.checked_sub(1).ok_or("Invalid CSV record")? as usize;
    let row = data.rows.get(index).ok_or("CSV record is out of range")?;
    if citation(&source, index)? != *cited {
        return Err("CSV citation does not match the retained source record".into());
    }
    let mut writer = csv::Writer::from_writer(Vec::new());
    writer
        .write_record(data.columns.iter().map(|c| &data.labels[c]))
        .map_err(|e| e.to_string())?;
    writer
        .write_record(data.columns.iter().map(|c| &row[c]))
        .map_err(|e| e.to_string())?;
    let bytes = writer.into_inner().map_err(|e| e.to_string())?;
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests;
