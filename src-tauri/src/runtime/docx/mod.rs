//! Local DOCX evidence: immutable original bytes plus a labeled PDF text view.
mod read;
mod render;
#[cfg(test)]
mod tests;

use crate::{
    index::{
        database::Database,
        embedding::DeterministicLocalEmbedder,
        ingest::{ChunkInput, DocumentInput, ingest_document_with_metadata},
    },
    runtime::pdf::{ImportedPdf, PdfError},
};
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    path::Path,
};

pub const VIEW_NOTE: &str = "DOCX text view: page numbers and highlighted regions refer to reflowed text, not the original Word layout. The original DOCX is retained. Headers, footers, notes and comments follow the main text; formatting, automatic numbering and visual placement are not reproduced.";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Source {
    pub file_name: String,
    pub original_path: String,
    pub original_hash: String,
    pub view_path: String,
    pub view_hash: String,
    pub note: String,
}

fn hash(bytes: &[u8]) -> String {
    format!("sha256:{}", hex::encode(Sha256::digest(bytes)))
}

pub fn source(database: &Database, document: &str) -> Result<Option<Source>, PdfError> {
    let value: Option<String> = database.with_connection(|c| {
        c.query_row(
            "SELECT value FROM app_metadata WHERE key=?1",
            [format!("docx_source:{document}")],
            |r| r.get(0),
        )
        .optional()
    })?;
    value
        .map(|v| {
            serde_json::from_str(&v)
                .map_err(|e| PdfError::Invalid(format!("Invalid DOCX provenance: {e}")))
        })
        .transpose()
}

pub fn import_with_progress(
    database: &Database,
    root: &Path,
    file_name: &str,
    company: &str,
    bytes: &[u8],
    progress: impl FnMut(usize, usize),
) -> Result<ImportedPdf, PdfError> {
    if !file_name.to_ascii_lowercase().ends_with(".docx") {
        return Err(PdfError::Invalid(
            "Choose a DOCX and a portfolio company".into(),
        ));
    }
    let exists: bool = database.with_connection(|c| {
        c.query_row(
            "SELECT EXISTS(SELECT 1 FROM entities WHERE id=?1 AND in_portfolio=1)",
            [company],
            |r| r.get(0),
        )
    })?;
    if !company.is_empty() && !exists {
        return Err(PdfError::Invalid(
            "company must be an existing portfolio entity".into(),
        ));
    }
    if bytes.is_empty() || bytes.len() > read::MAX_ARCHIVE {
        return Err(PdfError::Invalid("DOCX must contain at most 32 MB".into()));
    }
    let digest = hex::encode(Sha256::digest(bytes));
    let identity =
        serde_json::to_vec(&(company, &digest)).map_err(|e| PdfError::Invalid(e.to_string()))?;
    let document_id = format!(
        "local-docx:{}",
        uuid::Uuid::new_v5(&uuid::Uuid::NAMESPACE_URL, &identity)
    );
    if let Some(saved) = source(database, &document_id)? {
        read_original(database, root, &document_id)?;
        crate::runtime::pdf::read_bytes(database, root, &document_id)?;
        let (page_count, chunks_indexed) = database.with_connection(|c| c.query_row(
            "SELECT page_count,(SELECT COUNT(*) FROM chunks WHERE document_id=?1) FROM documents WHERE id=?1",
            [&document_id], |r| Ok((r.get(0)?, r.get(1)?))))?;
        return Ok(ImportedPdf {
            document_id,
            company_id: company.into(),
            page_count,
            chunks_indexed,
            model_edges_queued: 0,
            relationship_extraction_message: saved.note,
        });
    }
    let orphaned: bool = database.with_connection(|c| {
        c.query_row(
            "SELECT EXISTS(SELECT 1 FROM documents WHERE id=?1)",
            [&document_id],
            |r| r.get(0),
        )
    })?;
    if orphaned {
        return Err(PdfError::Invalid("Stored DOCX evidence has lost its original/view provenance; restore the evidence backup before importing it again".into()));
    }
    let text = read::extract(bytes).map_err(PdfError::Invalid)?;
    let view = render::render(&text.paragraphs).map_err(PdfError::Invalid)?;
    let view_digest = hex::encode(Sha256::digest(&view.bytes));
    let original_path = format!("blobs/{}/{digest}.docx", &digest[..2]);
    let view_path = format!("blobs/{}/{view_digest}.docx-view-v1.pdf", &view_digest[..2]);
    let note = format!(
        "{VIEW_NOTE} {}",
        text.gaps.into_iter().collect::<Vec<_>>().join(" ")
    )
    .trim()
    .to_owned();
    let provenance = Source {
        file_name: safe_name(file_name),
        original_path: original_path.clone(),
        original_hash: hash(bytes),
        view_path: view_path.clone(),
        view_hash: hash(&view.bytes),
        note: note.clone(),
    };
    let metadata = vec![
        (
            format!("docx_source:{document_id}"),
            serde_json::to_string(&provenance).map_err(|e| PdfError::Invalid(e.to_string()))?,
        ),
        (format!("document_import:{document_id}"), note.clone()),
    ];
    let mut created = Vec::new();
    let store = (|| {
        if store_blob(root, &original_path, bytes)? {
            created.push(root.join(&original_path));
        }
        if store_blob(root, &view_path, &view.bytes)? {
            created.push(root.join(&view_path));
        }
        let input = DocumentInput {
            id: document_id.clone(),
            source: "local".into(),
            company_id: (!company.is_empty()).then(||company.into()),
            relative_path: Some(view_path),
            backend_record_id: Some(format!("local:{digest}")),
            raw_content: bytes.to_vec(),
            page_count: Some(view.page_count),
            fetched_at: chrono::Utc::now().timestamp(),
            chunks: view
                .chunks
                .iter()
                .map(|c| ChunkInput {
                    text: c.text.clone(),
                    page: Some(c.page),
                    bbox: Some(c.bbox.clone()),
                    section: Some("DOCX reflowed text view; original layout not reproduced".into()),
                    token_count: None,
                })
                .collect(),
        };
        ingest_document_with_metadata(
            database,
            &input,
            &DeterministicLocalEmbedder,
            &metadata,
            progress,
        )?;
        Ok::<_, PdfError>(())
    })();
    if let Err(error) = store {
        for path in created {
            let _ = std::fs::remove_file(path);
        }
        return Err(error);
    }
    Ok(ImportedPdf {
        document_id,
        company_id: company.into(),
        page_count: view.page_count,
        chunks_indexed: view.chunks.len() as u32,
        model_edges_queued: 0,
        relationship_extraction_message: note,
    })
}

pub fn read_original(
    database: &Database,
    root: &Path,
    document: &str,
) -> Result<(String, Vec<u8>), PdfError> {
    let saved =
        source(database, document)?.ok_or_else(|| PdfError::Unavailable(document.into()))?;
    let stored_hash: String = database.with_connection(|c| {
        c.query_row(
            "SELECT content_hash FROM documents WHERE id=?1",
            [document],
            |r| r.get(0),
        )
    })?;
    let bytes = read_blob(root, &saved.original_path, read::MAX_ARCHIVE)?;
    if hash(&bytes) != stored_hash || stored_hash != saved.original_hash {
        return Err(PdfError::Invalid(
            "Original DOCX content hash no longer matches its indexed evidence".into(),
        ));
    }
    Ok((safe_name(&saved.file_name), bytes))
}

pub fn verify_view(
    database: &Database,
    document: &str,
    path: &str,
    bytes: &[u8],
) -> Result<(), PdfError> {
    if document.starts_with("local-docx:") {
        let saved = source(database, document)?
            .ok_or_else(|| PdfError::Invalid("DOCX view provenance is missing".into()))?;
        if path.replace('\\', "/") != saved.view_path || hash(bytes) != saved.view_hash {
            return Err(PdfError::Invalid(
                "DOCX text-view hash no longer matches its citation geometry".into(),
            ));
        }
    }
    Ok(())
}

fn safe_name(name: &str) -> String {
    let leaf = name.rsplit(['/', '\\']).next().unwrap_or("source.docx");
    if leaf.chars().count() > 180
        || leaf
            .chars()
            .any(|c| c.is_control() || "<>:\"|?*".contains(c))
        || !leaf.to_ascii_lowercase().ends_with(".docx")
    {
        return "source.docx".into();
    }
    // Prefixing also avoids Windows reserved device names such as CON.docx.
    if leaf.to_ascii_lowercase().starts_with("original-") {
        leaf.into()
    } else {
        format!("original-{leaf}")
    }
}

fn read_blob(root: &Path, relative: &str, cap: usize) -> Result<Vec<u8>, PdfError> {
    Database::ensure_relative_path(Path::new(relative))?;
    let path = root.join(relative).canonicalize()?;
    if !path.starts_with(root.canonicalize()?) {
        return Err(PdfError::Invalid(
            "Evidence path escapes the application directory".into(),
        ));
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take((cap + 1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.len() > cap {
        return Err(PdfError::Invalid(
            "Stored evidence exceeds its import size limit".into(),
        ));
    }
    Ok(bytes)
}

fn store_blob(root: &Path, relative: &str, bytes: &[u8]) -> Result<bool, PdfError> {
    Database::ensure_relative_path(Path::new(relative))?;
    let path = root.join(relative);
    let parent = path
        .parent()
        .ok_or_else(|| PdfError::Invalid("Missing blob directory".into()))?;
    std::fs::create_dir_all(parent)?;
    if !parent.canonicalize()?.starts_with(root.canonicalize()?) {
        return Err(PdfError::Invalid(
            "Evidence path escapes the application directory".into(),
        ));
    }
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
    {
        Ok(mut file) => {
            if let Err(error) = file.write_all(bytes).and_then(|_| file.sync_all()) {
                drop(file);
                let _ = std::fs::remove_file(path);
                return Err(error.into());
            }
            Ok(true)
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            if read_blob(root, relative, bytes.len())? != bytes {
                return Err(PdfError::Invalid(
                    "An existing evidence blob has changed; import was stopped".into(),
                ));
            }
            Ok(false)
        }
        Err(e) => Err(e.into()),
    }
}
