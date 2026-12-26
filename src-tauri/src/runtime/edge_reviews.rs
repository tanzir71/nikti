use std::collections::BTreeMap;

use chrono::{DateTime, TimeZone, Utc};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use ts_rs::TS;

use crate::{
    contracts::{BBox, Citation},
    graph::RelationshipEdge,
    index::database::{Database, DatabaseError},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum EdgeReviewOutcome {
    Confirmed,
    Rejected,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ModelEdgeReview {
    pub review_key: String,
    pub edge_id: i64,
    pub source_id: String,
    pub source_name: String,
    pub target_id: String,
    pub target_name: String,
    pub kind: String,
    pub period: Option<String>,
    pub value: Option<String>,
    pub unit: Option<String>,
    pub confidence: f32,
    pub verbatim: String,
    pub citation: Citation,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct EdgeReviewDecision {
    pub review_key: String,
    pub outcome: EdgeReviewOutcome,
    pub decided_by: String,
    #[ts(type = "string")]
    pub decided_at: DateTime<Utc>,
}

#[derive(Debug, thiserror::Error)]
pub enum EdgeReviewError {
    #[error(transparent)]
    Database(#[from] DatabaseError),
    #[error("model-extracted edge review was not found")]
    NotFound,
    #[error("stored model-extracted edge was invalid: {0}")]
    Invalid(String),
}

pub fn pending(database: &Database) -> Result<Vec<ModelEdgeReview>, EdgeReviewError> {
    let records = database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT edge.id, edge.src, src.canonical_name, edge.dst, dst.canonical_name,
                    edge.kind, edge.period, edge.value, edge.unit, edge.confidence,
                    edge.verbatim, edge.backend_record_id, edge.source_document_id,
                    edge.source_page, edge.source_bbox, edge.fetched_at
             FROM edges edge
             JOIN entities src ON src.id = edge.src
             JOIN entities dst ON dst.id = edge.dst
             WHERE edge.extraction_method = 'model_extracted'
             ORDER BY edge.fetched_at, edge.source_document_id COLLATE BINARY,
                      edge.source_page, edge.id",
        )?;
        statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, Option<String>>(6)?,
                    row.get::<_, Option<String>>(7)?,
                    row.get::<_, Option<String>>(8)?,
                    row.get::<_, f32>(9)?,
                    row.get::<_, Option<String>>(10)?,
                    row.get::<_, String>(11)?,
                    row.get::<_, String>(12)?,
                    row.get::<_, u32>(13)?,
                    row.get::<_, String>(14)?,
                    row.get::<_, i64>(15)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()
    })?;
    records
        .into_iter()
        .map(
            |(
                edge_id,
                source_id,
                source_name,
                target_id,
                target_name,
                kind,
                period,
                value,
                unit,
                confidence,
                verbatim,
                backend_record_id,
                document_id,
                page,
                bbox,
                fetched_at,
            )| {
                let verbatim = verbatim
                    .filter(|value| !value.trim().is_empty())
                    .ok_or_else(|| {
                        EdgeReviewError::Invalid(format!(
                            "edge {edge_id} did not carry verbatim source text"
                        ))
                    })?;
                let citation = Citation {
                    document_id,
                    backend_record_id,
                    page,
                    bbox: serde_json::from_str::<BBox>(&bbox)
                        .map_err(|error| EdgeReviewError::Invalid(error.to_string()))?,
                    record_as_of: Utc.timestamp_opt(fetched_at, 0).single().ok_or_else(|| {
                        EdgeReviewError::Invalid(format!(
                            "edge {edge_id} had an invalid source timestamp"
                        ))
                    })?,
                };
                let review_key = review_key_parts(
                    &source_id,
                    &target_id,
                    &kind,
                    period.as_deref(),
                    &verbatim,
                    &citation,
                );
                Ok(ModelEdgeReview {
                    review_key,
                    edge_id,
                    source_id,
                    source_name,
                    target_id,
                    target_name,
                    kind,
                    period,
                    value,
                    unit,
                    confidence,
                    verbatim,
                    citation,
                })
            },
        )
        .collect()
}

pub fn decide(
    database: &Database,
    review_key: &str,
    outcome: EdgeReviewOutcome,
    decided_by: &str,
) -> Result<EdgeReviewDecision, EdgeReviewError> {
    validate_identifier(review_key, "review key")?;
    validate_identifier(decided_by, "review actor")?;
    if let Some(stored) = stored_decision(database, review_key)? {
        return Ok(stored);
    }
    let review = pending(database)?
        .into_iter()
        .find(|review| review.review_key == review_key)
        .ok_or(EdgeReviewError::NotFound)?;
    let decision = EdgeReviewDecision {
        review_key: review_key.into(),
        outcome,
        decided_by: decided_by.trim().into(),
        decided_at: Utc
            .timestamp_opt(Utc::now().timestamp(), 0)
            .single()
            .expect("current timestamp is valid"),
    };
    database.with_connection(|connection| {
        let transaction = connection.transaction()?;
        match outcome {
            EdgeReviewOutcome::Confirmed => {
                let changed = transaction.execute(
                    "UPDATE edges SET extraction_method = 'analyst_confirmed'
                     WHERE id = ?1 AND extraction_method = 'model_extracted'",
                    params![review.edge_id],
                )?;
                if changed != 1 {
                    return Err(rusqlite::Error::QueryReturnedNoRows);
                }
            }
            EdgeReviewOutcome::Rejected => {
                let changed = transaction.execute(
                    "DELETE FROM edges WHERE id = ?1 AND extraction_method = 'model_extracted'",
                    params![review.edge_id],
                )?;
                if changed != 1 {
                    return Err(rusqlite::Error::QueryReturnedNoRows);
                }
            }
        }
        transaction.execute(
            "INSERT INTO edge_review_decisions (
                review_key, decision, decided_by, decided_at, verbatim
             ) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                decision.review_key,
                outcome_name(outcome),
                decision.decided_by,
                decision.decided_at.timestamp(),
                review.verbatim,
            ],
        )?;
        transaction.commit()
    })?;
    Ok(decision)
}

pub(crate) fn review_key(edge: &RelationshipEdge) -> Result<String, EdgeReviewError> {
    let verbatim = edge
        .verbatim
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| {
            EdgeReviewError::Invalid(format!("edge {} has no verbatim text", edge.id))
        })?;
    Ok(review_key_parts(
        &edge.src,
        &edge.dst,
        edge.kind.as_str(),
        edge.period.as_deref(),
        verbatim,
        &edge.citation,
    ))
}

pub(crate) fn decision_map(
    database: &Database,
) -> Result<BTreeMap<String, EdgeReviewOutcome>, EdgeReviewError> {
    database
        .with_connection(|connection| {
            let mut statement = connection.prepare(
                "SELECT review_key, decision FROM edge_review_decisions
                 ORDER BY review_key COLLATE BINARY",
            )?;
            statement
                .query_map([], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                })?
                .collect::<Result<Vec<_>, _>>()
        })?
        .into_iter()
        .map(|(key, value)| parse_outcome(&value).map(|outcome| (key, outcome)))
        .collect()
}

fn stored_decision(
    database: &Database,
    review_key: &str,
) -> Result<Option<EdgeReviewDecision>, EdgeReviewError> {
    let stored = database.with_connection(|connection| {
        connection
            .query_row(
                "SELECT decision, decided_by, decided_at
                 FROM edge_review_decisions WHERE review_key = ?1",
                params![review_key],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, i64>(2)?,
                    ))
                },
            )
            .optional()
    })?;
    stored
        .map(|(outcome, decided_by, decided_at)| {
            Ok(EdgeReviewDecision {
                review_key: review_key.into(),
                outcome: parse_outcome(&outcome)?,
                decided_by,
                decided_at: Utc.timestamp_opt(decided_at, 0).single().ok_or_else(|| {
                    EdgeReviewError::Invalid("review decision timestamp was invalid".into())
                })?,
            })
        })
        .transpose()
}

fn review_key_parts(
    source_id: &str,
    target_id: &str,
    kind: &str,
    period: Option<&str>,
    verbatim: &str,
    citation: &Citation,
) -> String {
    let payload = serde_json::json!({
        "sourceId": source_id,
        "targetId": target_id,
        "kind": kind,
        "period": period,
        "verbatim": verbatim,
        "backendRecordId": citation.backend_record_id,
        "documentId": citation.document_id,
        "page": citation.page,
        "bbox": citation.bbox,
    });
    format!(
        "sha256:{}",
        hex::encode(Sha256::digest(
            serde_json::to_vec(&payload).expect("review key payload is serializable")
        ))
    )
}

fn validate_identifier(value: &str, label: &str) -> Result<(), EdgeReviewError> {
    if value.trim().is_empty() || value.chars().count() > 300 || value.contains(['\0', '\r', '\n'])
    {
        return Err(EdgeReviewError::Invalid(format!("{label} was invalid")));
    }
    Ok(())
}

fn outcome_name(outcome: EdgeReviewOutcome) -> &'static str {
    match outcome {
        EdgeReviewOutcome::Confirmed => "confirmed",
        EdgeReviewOutcome::Rejected => "rejected",
    }
}

fn parse_outcome(value: &str) -> Result<EdgeReviewOutcome, EdgeReviewError> {
    match value {
        "confirmed" => Ok(EdgeReviewOutcome::Confirmed),
        "rejected" => Ok(EdgeReviewOutcome::Rejected),
        _ => Err(EdgeReviewError::Invalid(format!(
            "unsupported review decision {value}"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seed(database: &Database, backend_record_id: &str) {
        database
            .with_connection(|connection| {
                connection.execute(
                    "INSERT INTO entities (id, kind, canonical_name, in_portfolio)
                     VALUES ('alpha', 'company', 'Alpha', 1),
                            ('beta', 'company', 'Beta', 1)",
                    [],
                )?;
                connection.execute(
                    "INSERT INTO documents (
                        id, source, company_id, backend_record_id, content_hash, fetched_at
                     ) VALUES ('doc-1', 'local', 'alpha', 'doc-record', 'sha256:doc', 100)",
                    [],
                )?;
                connection.execute(
                    "INSERT INTO edges (
                        src, dst, kind, period, value, unit, confidence, extraction_method,
                        verbatim, backend_record_id, source_document_id, source_page,
                        source_bbox, fetched_at, adapter_id, adapter_version
                     ) VALUES (
                        'alpha', 'beta', 'revenue_from', 'FY2025', NULL, NULL, 0.82,
                        'model_extracted', 'Alpha disclosed revenue from Beta.', ?1,
                        'doc-1', 3, '{\"x1\":1,\"y1\":2,\"x2\":3,\"y2\":4}', 100,
                        'prose-relations', '1'
                     )",
                    params![backend_record_id],
                )?;
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn confirming_promotes_the_edge_and_the_decision_survives_the_queue() {
        let database = Database::open_in_memory().unwrap();
        seed(&database, "record-confirm");
        let review = pending(&database).unwrap().pop().unwrap();
        let decision = decide(
            &database,
            &review.review_key,
            EdgeReviewOutcome::Confirmed,
            "analyst-1",
        )
        .unwrap();
        assert_eq!(decision.outcome, EdgeReviewOutcome::Confirmed);
        assert!(pending(&database).unwrap().is_empty());
        let method: String = database
            .with_connection(|connection| {
                connection.query_row("SELECT extraction_method FROM edges", [], |row| row.get(0))
            })
            .unwrap();
        assert_eq!(method, "analyst_confirmed");
        assert_eq!(
            decide(
                &database,
                &review.review_key,
                EdgeReviewOutcome::Confirmed,
                "analyst-1",
            )
            .unwrap(),
            decision
        );
    }

    #[test]
    fn rejecting_removes_the_edge_but_keeps_a_durable_decision() {
        let database = Database::open_in_memory().unwrap();
        seed(&database, "record-reject");
        let review = pending(&database).unwrap().pop().unwrap();
        decide(
            &database,
            &review.review_key,
            EdgeReviewOutcome::Rejected,
            "analyst-1",
        )
        .unwrap();
        let count: i64 = database
            .with_connection(|connection| {
                connection.query_row("SELECT COUNT(*) FROM edges", [], |row| row.get(0))
            })
            .unwrap();
        assert_eq!(count, 0);
        assert_eq!(
            decision_map(&database).unwrap()[&review.review_key],
            EdgeReviewOutcome::Rejected
        );
    }
}
