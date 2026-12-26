use std::collections::{BTreeMap, HashMap};

use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::index::{
    database::{Database, DatabaseError},
    ingest::{EMBEDDING_DIMENSIONS, f32_blob},
};

const RRF_K: f64 = 60.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SearchHit {
    pub chunk_id: i64,
    pub document_id: String,
    pub text: String,
    pub page: Option<u32>,
    pub bbox: Option<String>,
    pub fused_score: f64,
    pub lexical_rank: Option<usize>,
    pub vector_rank: Option<usize>,
}

#[derive(Debug, thiserror::Error)]
pub enum SearchError {
    #[error(transparent)]
    Database(#[from] DatabaseError),
    #[error("query embedding had {actual} dimensions; expected {expected}")]
    Dimensions { actual: usize, expected: usize },
}

pub fn hybrid_search(
    database: &Database,
    query: &str,
    query_embedding: &[f32],
    limit: usize,
) -> Result<Vec<SearchHit>, SearchError> {
    search(database, query, query_embedding, limit, None)
}

pub fn hybrid_search_document(
    database: &Database,
    query: &str,
    query_embedding: &[f32],
    limit: usize,
    document_id: &str,
) -> Result<Vec<SearchHit>, SearchError> {
    search(database, query, query_embedding, limit, Some(document_id))
}

fn search(
    database: &Database,
    query: &str,
    query_embedding: &[f32],
    limit: usize,
    document_id: Option<&str>,
) -> Result<Vec<SearchHit>, SearchError> {
    if query_embedding.len() != EMBEDDING_DIMENSIONS {
        return Err(SearchError::Dimensions {
            actual: query_embedding.len(),
            expected: EMBEDDING_DIMENSIONS,
        });
    }
    let candidate_limit = limit.max(1).saturating_mul(5).min(50);
    let lexical_query = literal_fts_query(query);

    let lexical = database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT c.id
             FROM chunks_fts f
             JOIN chunks c ON c.id = f.rowid
             WHERE chunks_fts MATCH ?1 AND (?3 IS NULL OR c.document_id=?3)
             ORDER BY bm25(chunks_fts), c.id COLLATE BINARY
             LIMIT ?2",
        )?;
        statement
            .query_map(
                params![lexical_query, candidate_limit as i64, document_id],
                |row| row.get::<_, i64>(0),
            )?
            .collect::<Result<Vec<_>, _>>()
    })?;

    let vector: Vec<i64> = database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT chunk_id, distance
             FROM chunks_vec
             WHERE embedding MATCH ?1 AND k = ?2
             ORDER BY distance",
        )?;
        let mut rows = statement
            .query_map(
                params![f32_blob(query_embedding), candidate_limit as i64],
                |row| Ok((row.get::<_, i64>(0)?, row.get::<_, f64>(1)?)),
            )?
            .collect::<Result<Vec<_>, _>>()?;
        rows.sort_by(|left, right| {
            left.1
                .total_cmp(&right.1)
                .then_with(|| left.0.cmp(&right.0))
        });
        Ok(rows.into_iter().map(|(chunk_id, _)| chunk_id).collect())
    })?;

    let mut ranks: BTreeMap<i64, (Option<usize>, Option<usize>, f64)> = BTreeMap::new();
    for (rank, chunk_id) in lexical.iter().enumerate() {
        let entry = ranks.entry(*chunk_id).or_insert((None, None, 0.0));
        entry.0 = Some(rank + 1);
        entry.2 += 1.0 / (RRF_K + rank as f64 + 1.0);
    }
    for (rank, chunk_id) in vector.iter().enumerate() {
        let entry = ranks.entry(*chunk_id).or_insert((None, None, 0.0));
        entry.1 = Some(rank + 1);
        entry.2 += 1.0 / (RRF_K + rank as f64 + 1.0);
    }

    let ids: Vec<i64> = ranks.keys().copied().collect();
    let records = load_chunks(database, &ids)?;
    let mut hits: Vec<SearchHit> = ranks
        .into_iter()
        .filter_map(|(chunk_id, (lexical_rank, vector_rank, fused_score))| {
            records
                .get(&chunk_id)
                .filter(|record| document_id.is_none_or(|id| record.0 == id))
                .map(|record| SearchHit {
                    chunk_id,
                    document_id: record.0.clone(),
                    text: record.1.clone(),
                    page: record.2,
                    bbox: record.3.clone(),
                    fused_score,
                    lexical_rank,
                    vector_rank,
                })
        })
        .collect();
    hits.sort_by(|left, right| {
        right
            .fused_score
            .total_cmp(&left.fused_score)
            .then_with(|| left.chunk_id.cmp(&right.chunk_id))
    });
    hits.truncate(limit);
    Ok(hits)
}

fn literal_fts_query(query: &str) -> String {
    format!("\"{}\"", query.replace('"', "\"\""))
}

type ChunkRecord = (String, String, Option<u32>, Option<String>);

fn load_chunks(
    database: &Database,
    ids: &[i64],
) -> Result<HashMap<i64, ChunkRecord>, DatabaseError> {
    database.with_connection(|connection| {
        let mut records = HashMap::new();
        let mut statement = connection.prepare(
            "SELECT document_id, text, page, bbox
             FROM chunks
             WHERE id = ?1
               AND (extraction_method <> 'ocr'
                    OR ocr_confidence >= ?2)",
        )?;
        for id in ids {
            let record = statement
                .query_row(
                    rusqlite::params![id, crate::runtime::ocr::MIN_GROUNDING_CONFIDENCE],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
                )
                .optional()?;
            if let Some(record) = record {
                records.insert(*id, record);
            }
        }
        Ok(records)
    })
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicUsize;

    use super::*;
    use crate::index::ingest::{ChunkInput, DocumentInput, Embedder, ingest_document};

    struct FixtureEmbedder {
        calls: AtomicUsize,
    }

    impl Embedder for FixtureEmbedder {
        fn model_id(&self) -> &str {
            "fixture-vectors"
        }

        fn embed(&self, text: &str) -> Result<Vec<f32>, String> {
            self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let mut vector = vec![0.0; EMBEDDING_DIMENSIONS];
            vector[0] = if text.contains("narrative") { 1.0 } else { 0.1 };
            Ok(vector)
        }
    }

    #[test]
    fn hybrid_retrieval_recovers_exact_identifiers_vector_search_misses() {
        let database = Database::open_in_memory().unwrap();
        let embedder = FixtureEmbedder {
            calls: AtomicUsize::new(0),
        };
        for (id, text) in [
            ("identifier", "Facility CR-77891 FY2025 covenant"),
            ("narrative", "general narrative about company performance"),
        ] {
            ingest_document(
                &database,
                &DocumentInput {
                    id: id.into(),
                    source: "local".into(),
                    company_id: Some("acme".into()),
                    relative_path: None,
                    backend_record_id: Some(format!("record-{id}")),
                    raw_content: text.as_bytes().to_vec(),
                    page_count: Some(1),
                    fetched_at: 1,
                    chunks: vec![ChunkInput {
                        text: text.into(),
                        page: Some(1),
                        bbox: None,
                        section: None,
                        token_count: None,
                    }],
                },
                &embedder,
            )
            .unwrap();
        }

        let mut query_vector = vec![0.0; EMBEDDING_DIMENSIONS];
        query_vector[0] = 1.0;
        let results = hybrid_search(&database, "CR-77891", &query_vector, 2).unwrap();
        assert_eq!(results[0].document_id, "identifier");
        assert_eq!(results[0].lexical_rank, Some(1));
    }
}
