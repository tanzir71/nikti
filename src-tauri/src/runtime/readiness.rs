//! Cheap local readiness queries. This module must never fetch data.
use rusqlite::OptionalExtension;
use serde::Serialize;
use ts_rs::TS;

use crate::{index::database::Database, llm::preflight::InferenceStatus};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DatabaseHealth {
    pub healthy: bool,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Readiness {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reference_http_error: Option<String>,
    pub portfolio_database: DatabaseHealth,
    pub reference_database: DatabaseHealth,
    pub entity_count: Option<u32>,
    pub fact_count: Option<u32>,
    pub unmapped_fact_count: Option<u32>,
    pub indexed_document_count: Option<u32>,
    pub last_successful_sync_as_of: Option<String>,
    pub last_completed_detection_run: Option<String>,
    pub inference: InferenceStatus,
}

pub fn snapshot(
    database: &Database,
    reference_database: DatabaseHealth,
    inference: InferenceStatus,
) -> Readiness {
    let mut result = Readiness {
        reference_http_error: None,
        portfolio_database: DatabaseHealth {
            healthy: true,
            reason: None,
        },
        reference_database,
        entity_count: None,
        fact_count: None,
        unmapped_fact_count: None,
        indexed_document_count: None,
        last_successful_sync_as_of: None,
        last_completed_detection_run: None,
        inference,
    };
    let counts = database.with_connection(|connection| {
        let entities = connection.query_row(
            "SELECT COUNT(*) FROM entities WHERE in_portfolio = 1",
            [],
            |row| row.get::<_, u32>(0),
        )?;
        let facts =
            connection.query_row("SELECT (SELECT COUNT(*) FROM fact_claims WHERE active=1) + (SELECT COUNT(*) FROM facts_compat fact WHERE NOT EXISTS (SELECT 1 FROM fact_claims claim WHERE claim.id=fact.id))", [], |row| row.get::<_, u32>(0))?;
        let unmapped = connection.query_row("SELECT COUNT(*) FROM fact_claims_unmapped", [], |row| row.get::<_, u32>(0))?;
        let documents = connection.query_row(
            "SELECT COUNT(DISTINCT document_id) FROM chunks",
            [],
            |row| row.get::<_, u32>(0),
        )?;
        let sync = connection
            .query_row(
                "SELECT value FROM app_metadata WHERE key = 'last_successful_sync_as_of'",
                [],
                |row| row.get::<_, String>(0),
            )
            .optional()?;
        let detection = connection
            .query_row(
                "SELECT run.id FROM runs run WHERE EXISTS (
               SELECT 1 FROM run_steps step WHERE step.run_id = run.id
                 AND step.kind = 'review' AND step.status = 'completed'
             ) AND EXISTS (
               SELECT 1 FROM run_steps step WHERE step.run_id = run.id
                 AND step.kind = 'detect' AND step.status = 'completed'
             ) ORDER BY run.created_at DESC, run.id COLLATE BINARY DESC LIMIT 1",
                [],
                |row| row.get::<_, String>(0),
            )
            .optional()?;
        Ok((entities, facts, unmapped, documents, sync, detection))
    });
    match counts {
        Ok((entities, facts, unmapped, documents, sync, detection)) => {
            result.entity_count = Some(entities);
            result.fact_count = Some(facts);
            result.unmapped_fact_count = Some(unmapped);
            result.indexed_document_count = Some(documents);
            result.last_successful_sync_as_of = sync;
            result.last_completed_detection_run = detection;
        }
        Err(error) => {
            result.portfolio_database = DatabaseHealth {
                healthy: false,
                reason: Some(error.to_string()),
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::llm::preflight::InferenceManager;

    #[test]
    fn fresh_profile_exposes_missing_configuration_without_network_access() {
        let db = Database::open_in_memory().unwrap();
        let status = snapshot(
            &db,
            DatabaseHealth {
                healthy: false,
                reason: Some("Reference database is not initialized".into()),
            },
            InferenceManager::from_environment().status(),
        );
        assert_eq!(status.entity_count, Some(0));
        assert_eq!(status.fact_count, Some(0));
        assert_eq!(status.indexed_document_count, Some(0));
        assert!(status.last_completed_detection_run.is_none());
        assert!(status.last_successful_sync_as_of.is_none());
        assert!(status.portfolio_database.healthy);
        assert!(!status.reference_database.healthy);
    }
}
