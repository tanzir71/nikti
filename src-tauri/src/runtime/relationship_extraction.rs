use std::collections::BTreeMap;

use chrono::{TimeZone, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio_util::sync::CancellationToken;

use crate::{
    contracts::{BBox, Citation},
    graph::{
        Entity, EntityKind, ExtractionMethod, RelationshipEdge, RelationshipKind,
        resolution::{
            AliasDecision, EntityResolver, Resolution, ResolutionError, ResolutionStoreError,
            record_resolution_gap,
        },
    },
    index::database::{Database, DatabaseError},
    llm::{
        client::ChatMessage,
        policy::{CallSite, DataClass},
        preflight::{InferenceManager, InferenceState},
        prompts,
    },
};

use super::edge_reviews::{self, EdgeReviewError, EdgeReviewOutcome};

const TOOL_NAME: &str = "emit_explicit_relationships";
const ADAPTER_ID: &str = "local_model_relationship";
const ADAPTER_VERSION: &str = "2";
const MAX_CHUNK_BYTES: usize = 700;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RelationshipExtractionOutcome {
    pub available: bool,
    pub calls_attempted: u32,
    pub edges_queued: u32,
    pub gaps_recorded: u32,
    pub discarded_outputs: u32,
    pub message: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum ExtractedKind {
    RevenueFrom,
    ReceivableFrom,
    PayableTo,
    CounterpartyIn,
    Owns,
    Guarantees,
}

impl From<ExtractedKind> for RelationshipKind {
    fn from(value: ExtractedKind) -> Self {
        match value {
            ExtractedKind::RevenueFrom => Self::RevenueFrom,
            ExtractedKind::ReceivableFrom => Self::ReceivableFrom,
            ExtractedKind::PayableTo => Self::PayableTo,
            ExtractedKind::CounterpartyIn => Self::CounterpartyIn,
            ExtractedKind::Owns => Self::Owns,
            ExtractedKind::Guarantees => Self::Guarantees,
        }
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ExtractedRelationship {
    kind: ExtractedKind,
    counterparty_verbatim: String,
    verbatim: String,
    confidence: f32,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ExtractionToolArguments {
    present: bool,
    kind: ExtractedKind,
    counterparty_verbatim: String,
    verbatim: String,
}

#[derive(Debug)]
struct SourceChunk {
    id: i64,
    document_id: String,
    company_id: String,
    backend_record_id: String,
    text: String,
    page: u32,
    bbox: BBox,
    fetched_at: i64,
}

#[derive(Debug, thiserror::Error)]
pub enum RelationshipExtractionError {
    #[error(transparent)]
    Database(#[from] DatabaseError),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Resolution(#[from] ResolutionStoreError),
    #[error(transparent)]
    Resolver(#[from] ResolutionError),
    #[error(transparent)]
    Review(#[from] EdgeReviewError),
    #[error("stored relationship extraction source was invalid: {0}")]
    InvalidSource(String),
}

pub async fn extract_document(
    database: &Database,
    inference: &InferenceManager,
    document_id: &str,
    cancellation: &CancellationToken,
    mut progress: impl FnMut(usize, usize),
) -> Result<RelationshipExtractionOutcome, RelationshipExtractionError> {
    let status = inference.status();
    if status.state != InferenceState::Ready {
        return Ok(RelationshipExtractionOutcome {
            available: false,
            calls_attempted: 0,
            edges_queued: 0,
            gaps_recorded: 0,
            discarded_outputs: 0,
            message: format!(
                "Model-assisted relationship extraction is unavailable; deterministic relationships remain active. {}",
                status.message
            ),
        });
    }
    use crate::index::ingest::Embedder;
    let query = "related parties counterparty ownership guarantees receivables";
    let vector = crate::index::embedding::DeterministicLocalEmbedder
        .embed(query)
        .map_err(RelationshipExtractionError::InvalidSource)?;
    let selected =
        crate::index::search::hybrid_search_document(database, query, &vector, 12, document_id)
            .map_err(|e| RelationshipExtractionError::InvalidSource(e.to_string()))?;
    let chunks: Vec<_> = load_chunks(database, document_id)?
        .into_iter()
        .filter(|chunk| selected.iter().any(|hit| hit.chunk_id == chunk.id))
        .collect();
    let resolver = load_resolver(database)?;
    let total = chunks.len();
    progress(0, total);
    let mut calls_attempted = 0_u32;
    let mut discarded_outputs = 0_u32;
    let mut gaps = BTreeMap::<String, Vec<String>>::new();
    let mut candidates = Vec::new();

    for (index, chunk) in chunks.iter().enumerate() {
        if cancellation.is_cancelled() {
            return Ok(RelationshipExtractionOutcome {
                available: false,
                calls_attempted,
                edges_queued: 0,
                gaps_recorded: 0,
                discarded_outputs,
                message: "Relationship extraction was cancelled; the prior graph was preserved."
                    .into(),
            });
        }
        progress(index, total);
        let text = crate::llm::harness::excerpt(&chunk.text, MAX_CHUNK_BYTES);
        if text.trim().chars().count() < 20 {
            progress(index + 1, total);
            continue;
        }
        calls_attempted = calls_attempted.saturating_add(1);
        let completion = match inference
            .execute_required_tool::<ExtractionToolArguments>(
                database,
                None,
                CallSite::RelationshipExtraction,
                DataClass::Confidential,
                vec![
                    ChatMessage {
                        role: "system".into(),
                        content: prompts::RELATIONSHIP_EXTRACTION.system.into(),
                    },
                    ChatMessage {
                        role: "user".into(),
                        content: format!(
                            "Filing company token: SOURCE_COMPANY\nDocument text:\n<document>{text}</document>"
                        ),
                    },
                ],
                TOOL_NAME,
                "Locate one explicit relationship with exact source spans.",
                cancellation,
            )
            .await
        {
            Ok(completion) => completion,
            Err(error) => {
                return Ok(RelationshipExtractionOutcome {
                    available: false,
                    calls_attempted,
                    edges_queued: 0,
                    gaps_recorded: 0,
                    discarded_outputs,
                    message: format!(
                        "Relationship extraction failed loudly ({error}); the prior graph was preserved."
                    ),
                });
            }
        };
        if completion.output.present {
            let extracted = ExtractedRelationship {
                kind: completion.output.kind,
                counterparty_verbatim: completion.output.counterparty_verbatim,
                verbatim: completion.output.verbatim,
                confidence: 0.5,
            };
            match candidate(chunk, &text, extracted, &resolver) {
                CandidateResult::Edge(edge) => candidates.push(edge),
                CandidateResult::Gap { alias, candidates } => {
                    gaps.entry(alias).or_insert(candidates);
                }
                CandidateResult::Discarded => {
                    discarded_outputs = discarded_outputs.saturating_add(1);
                }
            }
        }
        progress(index + 1, total);
    }

    candidates.sort_by(|left, right| {
        left.src
            .cmp(&right.src)
            .then_with(|| left.dst.cmp(&right.dst))
            .then_with(|| left.kind.cmp(&right.kind))
            .then_with(|| left.citation.page.cmp(&right.citation.page))
            .then_with(|| left.verbatim.cmp(&right.verbatim))
    });
    candidates.dedup_by(|left, right| {
        left.src == right.src
            && left.dst == right.dst
            && left.kind == right.kind
            && left.verbatim == right.verbatim
            && left.citation == right.citation
    });
    let edges_queued = persist_candidates(database, document_id, &candidates)?;
    for (alias, candidate_ids) in &gaps {
        record_resolution_gap(
            database,
            alias,
            &format!("model_relationship:{document_id}"),
            candidate_ids,
        )?;
    }
    let gaps_recorded = gaps.len().try_into().unwrap_or(u32::MAX);
    Ok(RelationshipExtractionOutcome {
        available: true,
        calls_attempted,
        edges_queued,
        gaps_recorded,
        discarded_outputs,
        message: format!(
            "Queued {edges_queued} explicit relationship(s) for review; {gaps_recorded} unresolved names. Only one relationship per retrieved excerpt is examined; remaining document content is not checked."
        ),
    })
}

#[allow(clippy::large_enum_variant)]
enum CandidateResult {
    Edge(RelationshipEdge),
    Gap {
        alias: String,
        candidates: Vec<String>,
    },
    Discarded,
}

fn candidate(
    chunk: &SourceChunk,
    supplied_text: &str,
    extracted: ExtractedRelationship,
    resolver: &EntityResolver,
) -> CandidateResult {
    let alias = extracted.counterparty_verbatim.trim();
    let verbatim = extracted.verbatim.trim();
    if alias.is_empty()
        || verbatim.is_empty()
        || alias.chars().count() > 240
        || verbatim.chars().count() > 2_000
        || !supplied_text.contains(alias)
        || !supplied_text.contains(verbatim)
        || !verbatim.contains(alias)
        || !extracted.confidence.is_finite()
        || !(0.0..=1.0).contains(&extracted.confidence)
    {
        return CandidateResult::Discarded;
    }
    let (dst, resolution_confidence) = match resolver.resolve(alias, &BTreeMap::new()) {
        Resolution::Exact {
            entity_id,
            confidence,
        } => (entity_id, confidence),
        Resolution::AnalystConfirmed { entity_id } => (entity_id, 1.0),
        Resolution::Ambiguous { candidates } => {
            return CandidateResult::Gap {
                alias: alias.into(),
                candidates,
            };
        }
        Resolution::Unresolved => {
            return CandidateResult::Gap {
                alias: alias.into(),
                candidates: Vec::new(),
            };
        }
    };
    if dst == chunk.company_id {
        return CandidateResult::Discarded;
    }
    let kind = RelationshipKind::from(extracted.kind);
    let identity = serde_json::json!({
        "document": chunk.document_id,
        "chunk": chunk.id,
        "src": chunk.company_id,
        "dst": dst,
        "kind": kind.as_str(),
        "verbatim": verbatim,
    });
    let id = format!(
        "model:{}",
        hex::encode(Sha256::digest(
            serde_json::to_vec(&identity).expect("edge identity is serializable")
        ))
    );
    CandidateResult::Edge(RelationshipEdge {
        unavailable_reason: None,
        id,
        src: chunk.company_id.clone(),
        dst,
        kind,
        period: None,
        value: None,
        unit: None,
        scale: None,
        confidence: extracted.confidence.min(resolution_confidence),
        extraction_method: ExtractionMethod::ModelExtracted,
        verbatim: Some(verbatim.into()),
        citation: Citation {
            document_id: chunk.document_id.clone(),
            backend_record_id: chunk.backend_record_id.clone(),
            page: chunk.page,
            bbox: chunk.bbox.clone(),
            record_as_of: Utc
                .timestamp_opt(chunk.fetched_at, 0)
                .single()
                .unwrap_or_else(Utc::now),
        },
    })
}

fn persist_candidates(
    database: &Database,
    document_id: &str,
    candidates: &[RelationshipEdge],
) -> Result<u32, RelationshipExtractionError> {
    let decisions = edge_reviews::decision_map(database)?;
    database
        .with_connection(|connection| {
            let transaction = connection.transaction()?;
            transaction.execute(
                "DELETE FROM edges
             WHERE source_document_id = ?1 AND adapter_id = ?2
               AND extraction_method = 'model_extracted'",
                rusqlite::params![document_id, ADAPTER_ID],
            )?;
            let mut queued = 0_u32;
            for edge in candidates {
                let review_key = edge_reviews::review_key(edge)
                    .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
                let method = match decisions.get(&review_key) {
                    Some(EdgeReviewOutcome::Rejected) => continue,
                    Some(EdgeReviewOutcome::Confirmed) => "analyst_confirmed",
                    None => "model_extracted",
                };
                let authoritative: i64 = transaction.query_row(
                    "SELECT COUNT(*) FROM edges
                 WHERE src = ?1 AND dst = ?2 AND kind = ?3
                   AND period IS NULL AND extraction_method != 'model_extracted'",
                    rusqlite::params![edge.src, edge.dst, edge.kind.as_str()],
                    |row| row.get(0),
                )?;
                if authoritative > 0 {
                    continue;
                }
                let backend_record_id = format!("model-edge:{}", edge.id);
                let exists: i64 = transaction.query_row(
                    "SELECT COUNT(*) FROM edges
                 WHERE adapter_id = ?1 AND adapter_version = ?2
                   AND backend_record_id = ?3",
                    rusqlite::params![ADAPTER_ID, ADAPTER_VERSION, backend_record_id],
                    |row| row.get(0),
                )?;
                if exists > 0 {
                    continue;
                }
                transaction.execute(
                    "INSERT INTO edges (
                    src, dst, kind, period, value, unit, scale, confidence,
                    extraction_method, verbatim, backend_record_id, source_document_id,
                    source_page, source_bbox, fetched_at, adapter_id, adapter_version
                 ) VALUES (?1, ?2, ?3, NULL, NULL, NULL, NULL, ?4, ?5, ?6, ?7,
                           ?8, ?9, ?10, ?11, ?12, ?13)",
                    rusqlite::params![
                        edge.src,
                        edge.dst,
                        edge.kind.as_str(),
                        edge.confidence,
                        method,
                        edge.verbatim,
                        backend_record_id,
                        edge.citation.document_id,
                        edge.citation.page,
                        serde_json::to_string(&edge.citation.bbox).map_err(|error| {
                            rusqlite::Error::ToSqlConversionFailure(Box::new(error))
                        })?,
                        edge.citation.record_as_of.timestamp(),
                        ADAPTER_ID,
                        ADAPTER_VERSION,
                    ],
                )?;
                if method == "model_extracted" {
                    queued = queued.saturating_add(1);
                }
            }
            transaction.commit()?;
            Ok(queued)
        })
        .map_err(Into::into)
}

fn load_chunks(
    database: &Database,
    document_id: &str,
) -> Result<Vec<SourceChunk>, RelationshipExtractionError> {
    let stored = database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT chunk.id, chunk.document_id, document.company_id,
                    document.backend_record_id, chunk.text, chunk.page, chunk.bbox,
                    document.fetched_at
             FROM chunks chunk
             JOIN documents document ON document.id = chunk.document_id
             WHERE chunk.document_id = ?1
             ORDER BY chunk.ordinal, chunk.id",
        )?;
        statement
            .query_map([document_id], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, Option<u32>>(5)?,
                    row.get::<_, Option<String>>(6)?,
                    row.get::<_, Option<i64>>(7)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()
    })?;
    stored
        .into_iter()
        .map(
            |(id, document_id, company_id, backend_record_id, text, page, bbox, fetched_at)| {
                Ok(SourceChunk {
                    id,
                    document_id,
                    company_id: company_id.ok_or_else(|| {
                        RelationshipExtractionError::InvalidSource(
                            "document had no filing company".into(),
                        )
                    })?,
                    backend_record_id: backend_record_id.ok_or_else(|| {
                        RelationshipExtractionError::InvalidSource(
                            "document had no backend record ID".into(),
                        )
                    })?,
                    text,
                    page: page.ok_or_else(|| {
                        RelationshipExtractionError::InvalidSource("chunk had no page".into())
                    })?,
                    bbox: serde_json::from_str(&bbox.ok_or_else(|| {
                        RelationshipExtractionError::InvalidSource("chunk had no bbox".into())
                    })?)?,
                    fetched_at: fetched_at.ok_or_else(|| {
                        RelationshipExtractionError::InvalidSource(
                            "document had no source timestamp".into(),
                        )
                    })?,
                })
            },
        )
        .collect()
}

fn load_resolver(database: &Database) -> Result<EntityResolver, RelationshipExtractionError> {
    let stored = database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT id, kind, canonical_name, aliases, external_ids, in_portfolio
             FROM entities ORDER BY id COLLATE BINARY",
        )?;
        statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, bool>(5)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()
    })?;
    let mut entities = Vec::new();
    for (id, kind, canonical_name, aliases, external_ids, in_portfolio) in stored {
        entities.push(Entity {
            id,
            kind: match kind.as_str() {
                "company" => EntityKind::Company,
                "person" => EntityKind::Person,
                "sector" => EntityKind::Sector,
                other => {
                    return Err(RelationshipExtractionError::InvalidSource(format!(
                        "unsupported entity kind {other}"
                    )));
                }
            },
            canonical_name,
            aliases: serde_json::from_str(&aliases)?,
            external_ids: serde_json::from_str(&external_ids)?,
            in_portfolio,
        });
    }
    let mut resolver = EntityResolver::new(entities);
    let decisions = database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT alias, entity_id, decided_by, decided_at
             FROM alias_decisions ORDER BY normalized_alias COLLATE BINARY",
        )?;
        statement
            .query_map([], |row| {
                Ok(AliasDecision {
                    alias: row.get(0)?,
                    entity_id: row.get(1)?,
                    decided_by: row.get(2)?,
                    decided_at: row.get(3)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()
    })?;
    for decision in decisions {
        resolver.merge_alias(decision)?;
    }
    Ok(resolver)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source_chunk() -> SourceChunk {
        SourceChunk {
            id: 7,
            document_id: "doc-1".into(),
            company_id: "alpha".into(),
            backend_record_id: "record-1".into(),
            text: "Alpha reports revenue from Beta Industries under the supply agreement.".into(),
            page: 4,
            bbox: BBox {
                x1: 1.0,
                y1: 2.0,
                x2: 3.0,
                y2: 4.0,
            },
            fetched_at: 100,
        }
    }

    fn resolver() -> EntityResolver {
        EntityResolver::new([
            Entity {
                id: "alpha".into(),
                kind: EntityKind::Company,
                canonical_name: "Alpha".into(),
                aliases: Vec::new(),
                external_ids: BTreeMap::new(),
                in_portfolio: true,
            },
            Entity {
                id: "beta".into(),
                kind: EntityKind::Company,
                canonical_name: "Beta Industries".into(),
                aliases: Vec::new(),
                external_ids: BTreeMap::new(),
                in_portfolio: true,
            },
        ])
    }

    #[test]
    fn model_edge_requires_exact_verbatim_and_never_accepts_an_amount() {
        let chunk = source_chunk();
        let CandidateResult::Edge(edge) = candidate(
            &chunk,
            &chunk.text,
            ExtractedRelationship {
                kind: ExtractedKind::RevenueFrom,
                counterparty_verbatim: "Beta Industries".into(),
                verbatim: chunk.text.clone(),
                confidence: 0.8,
            },
            &resolver(),
        ) else {
            panic!("expected an exact model edge")
        };
        assert_eq!(edge.dst, "beta");
        assert_eq!(edge.value, None);
        assert_eq!(edge.citation.page, 4);
        assert_eq!(edge.verbatim.as_deref(), Some(chunk.text.as_str()));

        assert!(matches!(
            candidate(
                &chunk,
                &chunk.text,
                ExtractedRelationship {
                    kind: ExtractedKind::RevenueFrom,
                    counterparty_verbatim: "Invented Company".into(),
                    verbatim: "Invented Company supplied Alpha.".into(),
                    confidence: 1.0,
                },
                &resolver(),
            ),
            CandidateResult::Discarded
        ));
    }

    #[test]
    fn persisted_model_edge_enters_review_queue_and_deterministic_edge_outranks_it() {
        let database = Database::open_in_memory().unwrap();
        database
            .with_connection(|connection| {
                connection.execute(
                    "INSERT INTO entities (id, kind, canonical_name, in_portfolio)
                     VALUES ('alpha', 'company', 'Alpha', 1),
                            ('beta', 'company', 'Beta Industries', 1)",
                    [],
                )?;
                connection.execute(
                    "INSERT INTO documents (
                        id, source, company_id, backend_record_id, content_hash, fetched_at
                     ) VALUES ('doc-1', 'local', 'alpha', 'record-1', 'hash', 100)",
                    [],
                )?;
                Ok(())
            })
            .unwrap();
        let chunk = source_chunk();
        let CandidateResult::Edge(edge) = candidate(
            &chunk,
            &chunk.text,
            ExtractedRelationship {
                kind: ExtractedKind::RevenueFrom,
                counterparty_verbatim: "Beta Industries".into(),
                verbatim: chunk.text.clone(),
                confidence: 0.8,
            },
            &resolver(),
        ) else {
            panic!("expected edge")
        };
        assert_eq!(
            persist_candidates(&database, "doc-1", std::slice::from_ref(&edge)).unwrap(),
            1
        );
        assert_eq!(edge_reviews::pending(&database).unwrap().len(), 1);

        database
            .with_connection(|connection| {
                connection.execute(
                    "INSERT INTO edges (
                        src, dst, kind, confidence, extraction_method, backend_record_id,
                        source_document_id, source_page, source_bbox, fetched_at
                     ) VALUES (
                        'alpha', 'beta', 'revenue_from', 1.0, 'deterministic',
                        'deterministic-1', 'doc-1', 4, ?1, 100
                     )",
                    [serde_json::to_string(&chunk.bbox).unwrap()],
                )?;
                Ok(())
            })
            .unwrap();
        assert_eq!(persist_candidates(&database, "doc-1", &[edge]).unwrap(), 0);
        assert!(edge_reviews::pending(&database).unwrap().is_empty());
    }
}
