use std::path::Path;

use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{
    contracts::BBox,
    index::database::{Database, DatabaseError},
};

pub const EMBEDDING_DIMENSIONS: usize = 768;

pub trait Embedder {
    fn model_id(&self) -> &str;
    fn embed(&self, text: &str) -> Result<Vec<f32>, String>;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChunkInput {
    pub text: String,
    pub page: Option<u32>,
    pub bbox: Option<BBox>,
    pub section: Option<String>,
    pub token_count: Option<u32>,
}

#[derive(Debug, Clone)]
pub struct DocumentInput {
    pub id: String,
    pub source: String,
    pub company_id: Option<String>,
    pub relative_path: Option<String>,
    pub backend_record_id: Option<String>,
    pub raw_content: Vec<u8>,
    pub page_count: Option<u32>,
    pub fetched_at: i64,
    pub chunks: Vec<ChunkInput>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IngestOutcome {
    Unchanged,
    Indexed {
        chunks: usize,
        embedding_calls: usize,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum IngestError {
    #[error(transparent)]
    Database(#[from] DatabaseError),
    #[error("unsupported document source: {0}")]
    InvalidSource(String),
    #[error("embedding failed: {0}")]
    Embedding(String),
    #[error("embedding had {actual} dimensions; expected {expected}")]
    EmbeddingDimensions { actual: usize, expected: usize },
    #[error("serialization failed: {0}")]
    Serialization(#[from] serde_json::Error),
}

pub fn ingest_document(
    database: &Database,
    document: &DocumentInput,
    embedder: &impl Embedder,
) -> Result<IngestOutcome, IngestError> {
    ingest_document_with_progress(database, document, embedder, |_, _| {})
}

pub fn ingest_document_with_progress(
    database: &Database,
    document: &DocumentInput,
    embedder: &impl Embedder,
    progress: impl FnMut(usize, usize),
) -> Result<IngestOutcome, IngestError> {
    ingest_document_with_metadata(database, document, embedder, &[], progress)
}

/// Save import provenance in the same transaction as its searchable evidence.
pub fn ingest_document_with_metadata(
    database: &Database,
    document: &DocumentInput,
    embedder: &impl Embedder,
    metadata: &[(String, String)],
    progress: impl FnMut(usize, usize),
) -> Result<IngestOutcome, IngestError> {
    ingest_document_with_publication(database, document, embedder, metadata, progress, None)
}

/// The publisher runs inside the index transaction and must use only that
/// connection. It cannot expose a Library entry before its text is searchable.
pub(crate) type PublishDocument<'a> =
    dyn Fn(&rusqlite::Transaction<'_>, &str) -> rusqlite::Result<()> + 'a;

pub(crate) fn ingest_document_with_publication(
    database: &Database,
    document: &DocumentInput,
    embedder: &impl Embedder,
    metadata: &[(String, String)],
    mut progress: impl FnMut(usize, usize),
    publish: Option<&PublishDocument<'_>>,
) -> Result<IngestOutcome, IngestError> {
    if document.source != "local" {
        return Err(IngestError::InvalidSource(document.source.clone()));
    }
    if let Some(relative_path) = &document.relative_path {
        Database::ensure_relative_path(Path::new(relative_path))?;
    }

    let content_hash = format!(
        "sha256:{}",
        hex::encode(Sha256::digest(&document.raw_content))
    );
    let unchanged = database.with_connection(|connection| {
        let stored_hash = connection
            .query_row(
                "SELECT content_hash FROM documents WHERE id = ?1",
                [&document.id],
                |row| row.get::<_, String>(0),
            )
            .optional()?;
        let stored_model = connection
            .query_row(
                "SELECT value FROM app_metadata WHERE key = 'embedding_model'",
                [],
                |row| row.get::<_, String>(0),
            )
            .optional()?;
        let unchanged = stored_hash.as_deref() == Some(&content_hash)
            && stored_model.as_deref() == Some(embedder.model_id());
        if unchanged && let Some(publish) = publish {
            let tx = connection.transaction()?;
            publish(&tx, &document.id)?;
            crate::insights::capture(&tx, &document.id)?;
            tx.commit()?;
        }
        Ok(unchanged)
    })?;

    if unchanged {
        return Ok(IngestOutcome::Unchanged);
    }

    let mut embedded = Vec::with_capacity(document.chunks.len());
    let mut serialized_bboxes = Vec::with_capacity(document.chunks.len());
    progress(0, document.chunks.len());
    for chunk in &document.chunks {
        let embedding = embedder
            .embed(&chunk.text)
            .map_err(IngestError::Embedding)?;
        if embedding.len() != EMBEDDING_DIMENSIONS {
            return Err(IngestError::EmbeddingDimensions {
                actual: embedding.len(),
                expected: EMBEDDING_DIMENSIONS,
            });
        }
        embedded.push(embedding);
        serialized_bboxes.push(chunk.bbox.as_ref().map(serde_json::to_string).transpose()?);
        progress(embedded.len(), document.chunks.len());
    }

    database.with_connection(|connection| {
        let transaction = connection.transaction()?;
        transaction.execute(
            "INSERT INTO app_metadata(key, value) VALUES ('embedding_model', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [embedder.model_id()],
        )?;
        transaction.execute(
            "INSERT INTO documents(
                id, source, company_id, relative_path, backend_record_id, content_hash,
                page_count, indexed_at, fetched_at, stale
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, unixepoch(), ?8, 0)
             ON CONFLICT(id) DO UPDATE SET
                source = excluded.source,
                company_id = excluded.company_id,
                relative_path = excluded.relative_path,
                backend_record_id = excluded.backend_record_id,
                content_hash = excluded.content_hash,
                page_count = excluded.page_count,
                indexed_at = excluded.indexed_at,
                fetched_at = excluded.fetched_at,
                stale = 0",
            params![
                document.id,
                document.source,
                document.company_id,
                document.relative_path,
                document.backend_record_id,
                content_hash,
                document.page_count,
                document.fetched_at,
            ],
        )?;

        let old_chunk_ids = {
            let mut statement =
                transaction.prepare("SELECT id FROM chunks WHERE document_id = ?1")?;
            statement
                .query_map([&document.id], |row| row.get::<_, i64>(0))?
                .collect::<Result<Vec<_>, _>>()?
        };
        for chunk_id in old_chunk_ids {
            transaction.execute("DELETE FROM chunks_vec WHERE chunk_id = ?1", [chunk_id])?;
        }
        transaction.execute("DELETE FROM chunks WHERE document_id = ?1", [&document.id])?;

        for (ordinal, ((chunk, embedding), serialized_bbox)) in document
            .chunks
            .iter()
            .zip(&embedded)
            .zip(&serialized_bboxes)
            .enumerate()
        {
            let chunk_hash = format!(
                "sha256:{}",
                hex::encode(Sha256::digest(chunk.text.as_bytes()))
            );
            transaction.execute(
                "INSERT INTO chunks(
                    document_id, ordinal, text, page, bbox, section, token_count, content_hash
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    document.id,
                    ordinal as i64,
                    chunk.text,
                    chunk.page,
                    serialized_bbox,
                    chunk.section,
                    chunk.token_count,
                    chunk_hash,
                ],
            )?;
            let chunk_id = transaction.last_insert_rowid();
            transaction.execute(
                "INSERT INTO chunks_vec(chunk_id, embedding) VALUES (?1, ?2)",
                params![chunk_id, f32_blob(embedding)],
            )?;
        }
        for (key, value) in metadata {
            transaction.execute(
                "INSERT INTO app_metadata(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
                params![key,value],
            )?;
        }
        if let Some(publish) = publish {
            publish(&transaction, &document.id)?;
        }
        crate::insights::capture(&transaction, &document.id)?;
        transaction.execute("UPDATE data_epoch SET value = value + 1 WHERE id = 1", [])?;
        transaction.commit()?;
        Ok(())
    })?;

    Ok(IngestOutcome::Indexed {
        chunks: document.chunks.len(),
        embedding_calls: embedded.len(),
    })
}

pub(crate) fn f32_blob(values: &[f32]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_ne_bytes())
        .collect()
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    struct CountingEmbedder {
        calls: AtomicUsize,
    }

    impl Embedder for CountingEmbedder {
        fn model_id(&self) -> &str {
            "fixture-768-v1"
        }

        fn embed(&self, _text: &str) -> Result<Vec<f32>, String> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            Ok(vec![0.0; EMBEDDING_DIMENSIONS])
        }
    }

    fn fixture_document() -> DocumentInput {
        DocumentInput {
            id: "doc-1".into(),
            source: "local".into(),
            company_id: Some("acme".into()),
            relative_path: Some("blobs/acme/annual-report.pdf".into()),
            backend_record_id: Some("record-1".into()),
            raw_content: b"ACME FY2025 total assets".to_vec(),
            page_count: Some(1),
            fetched_at: 1_785_000_000,
            chunks: vec![ChunkInput {
                text: "ACME FY2025 total assets".into(),
                page: Some(1),
                bbox: Some(BBox {
                    x1: 1.0,
                    y1: 2.0,
                    x2: 3.0,
                    y2: 4.0,
                }),
                section: Some("Statement of financial position".into()),
                token_count: Some(5),
            }],
        }
    }

    #[test]
    fn unchanged_reindex_performs_zero_embedding_calls() {
        let database = Database::open_in_memory().unwrap();
        let embedder = CountingEmbedder {
            calls: AtomicUsize::new(0),
        };
        let document = fixture_document();

        let first = ingest_document(&database, &document, &embedder).unwrap();
        assert_eq!(
            first,
            IngestOutcome::Indexed {
                chunks: 1,
                embedding_calls: 1
            }
        );
        assert_eq!(embedder.calls.load(Ordering::SeqCst), 1);

        let second = ingest_document(&database, &document, &embedder).unwrap();
        assert_eq!(second, IngestOutcome::Unchanged);
        assert_eq!(embedder.calls.load(Ordering::SeqCst), 1);
        let epoch = database
            .with_connection(|connection| {
                connection.query_row("SELECT value FROM data_epoch WHERE id = 1", [], |row| {
                    row.get::<_, i64>(0)
                })
            })
            .unwrap();
        assert_eq!(epoch, 1, "unchanged imports must not stale follow-ups");
    }

    #[test]
    fn changed_ingest_reports_bounded_embedding_progress() {
        let database = Database::open_in_memory().unwrap();
        let embedder = CountingEmbedder {
            calls: AtomicUsize::new(0),
        };
        let mut progress = Vec::new();
        ingest_document_with_progress(
            &database,
            &fixture_document(),
            &embedder,
            |current, total| progress.push((current, total)),
        )
        .unwrap();
        assert_eq!(progress, [(0, 1), (1, 1)]);
    }
}
