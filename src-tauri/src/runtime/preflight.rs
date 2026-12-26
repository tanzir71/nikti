use std::collections::BTreeMap;

use chrono::{TimeZone, Utc};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use ts_rs::TS;
use uuid::Uuid;

use crate::{
    contracts::RunFingerprint,
    index::database::Database,
    runtime::{
        run::{self, PersistedRun, RunError},
        threads,
    },
};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PreflightSummary {
    pub scope: String,
    pub portfolio_entities: u32,
    pub indexed_entities: u32,
    pub missing_filings: Vec<String>,
    pub unresolved_aliases: u32,
    pub unresolved_alias_names: Vec<String>,
    pub graph_edges: u64,
    pub relationship_types: u32,
    pub fact_records: u64,
    pub warnings: Vec<String>,
    #[ts(type = "string")]
    pub backend_as_of: chrono::DateTime<Utc>,
}

pub fn run_for_thread(database: &Database, thread_id: Uuid) -> Result<PersistedRun, RunError> {
    run_for_thread_with_suite(database, thread_id, None)
}

pub fn run_for_thread_with_suite(
    database: &Database,
    thread_id: Uuid,
    suite: Option<&crate::checks::suite::ValidatedSuite>,
) -> Result<PersistedRun, RunError> {
    let thread = threads::get(database, thread_id)
        .map_err(|error| RunError::StoredData(error.to_string()))?
        .ok_or(RunError::NotFound)?;
    let scope = suite
        .map(|s| s.manifest().scope.portfolio.as_str())
        .unwrap_or(&thread.scope);
    super::terminal::authorize_scope(database, &thread.scope, scope)
        .map_err(|e| RunError::StoredData(e.to_string()))?;
    let fingerprint = fingerprint(database)?;
    let mut definition = run::surveillance_definition(scope);
    if let Some(suite) = suite {
        definition
            .iter_mut()
            .find(|s| s.kind == run::RunStepKind::Check)
            .expect("surveillance definition includes checks")
            .input["suite"] = serde_json::to_value(suite.manifest())
            .map_err(|e| RunError::StoredData(e.to_string()))?;
    }
    let created = run::create(database, Some(thread_id), scope, &fingerprint, definition)?;

    let scope_step = created
        .steps
        .iter()
        .find(|step| step.kind == run::RunStepKind::Scope)
        .ok_or_else(|| RunError::StoredData("scope step is missing".into()))?;
    run::start_step(database, scope_step.id)?;
    run::complete_step(
        database,
        scope_step.id,
        &serde_json::json!({
            "threadId": thread.id,
            "scope": scope,
            "period": thread.period,
        }),
    )?;

    let preflight_step = run::next_runnable(database, created.id)?
        .filter(|step| step.kind == run::RunStepKind::Preflight)
        .ok_or_else(|| RunError::StoredData("preflight step is not runnable".into()))?;
    run::start_step(database, preflight_step.id)?;
    let summary = measure(database, scope, fingerprint.backend_as_of)?;
    let output =
        serde_json::to_value(&summary).map_err(|error| RunError::StoredData(error.to_string()))?;
    run::complete_step(database, preflight_step.id, &output)?;
    run::set_coverage(
        database,
        created.id,
        &serde_json::json!({
            "totalEntities": summary.portfolio_entities,
            "indexedEntities": summary.indexed_entities,
            "missingFilings": summary.missing_filings.len(),
            "unresolvedAliases": summary.unresolved_aliases,
        }),
    )?;
    run::get(database, created.id)?.ok_or(RunError::NotFound)
}

pub fn latest_for_thread(
    database: &Database,
    thread_id: Uuid,
) -> Result<Option<PersistedRun>, RunError> {
    let run_id = database.with_connection(|connection| {
        connection
            .query_row(
                "SELECT id FROM runs WHERE thread_id = ?1
                 ORDER BY created_at DESC, rowid DESC LIMIT 1",
                params![thread_id.to_string()],
                |row| row.get::<_, String>(0),
            )
            .optional()
    })?;
    run_id
        .map(|run_id| {
            let run_id = Uuid::parse_str(&run_id)
                .map_err(|error| RunError::StoredData(error.to_string()))?;
            run::get(database, run_id)?.ok_or(RunError::NotFound)
        })
        .transpose()
}

fn measure(
    database: &Database,
    scope: &str,
    backend_as_of: chrono::DateTime<Utc>,
) -> Result<PreflightSummary, RunError> {
    let (
        portfolio_entities,
        indexed_entities,
        missing_filings,
        unresolved_alias_names,
        graph_edges,
        relationship_types,
        fact_records,
    ) = database.with_connection(|connection| {
        let portfolio_entities: i64 = connection.query_row(
            "SELECT COUNT(*) FROM entities WHERE in_portfolio = 1",
            [],
            |row| row.get(0),
        )?;
        let indexed_entities: i64 = connection.query_row(
            "SELECT COUNT(DISTINCT document.company_id)
                 FROM documents document
                 JOIN entities entity ON entity.id = document.company_id
                 WHERE document.indexed_at IS NOT NULL AND entity.in_portfolio = 1",
            [],
            |row| row.get(0),
        )?;
        let mut statement = connection.prepare(
            "SELECT entity.canonical_name
                 FROM entities entity
                 WHERE entity.in_portfolio = 1
                   AND NOT EXISTS (
                     SELECT 1 FROM documents document
                     WHERE document.company_id = entity.id AND document.indexed_at IS NOT NULL
                   )
                 ORDER BY entity.canonical_name COLLATE BINARY, entity.id COLLATE BINARY",
        )?;
        let missing_filings = statement
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        let mut unresolved_statement = connection.prepare(
            "SELECT alias FROM resolution_gaps
             ORDER BY normalized_alias COLLATE BINARY, alias COLLATE BINARY",
        )?;
        let unresolved_alias_names = unresolved_statement
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        let graph_edges: i64 =
            connection.query_row("SELECT COUNT(*) FROM edges", [], |row| row.get(0))?;
        let relationship_types: i64 =
            connection.query_row("SELECT COUNT(DISTINCT kind) FROM edges", [], |row| {
                row.get(0)
            })?;
        let fact_records: i64 =
            connection.query_row("SELECT COUNT(*) FROM facts_compat", [], |row| row.get(0))?;
        Ok((
            portfolio_entities,
            indexed_entities,
            missing_filings,
            unresolved_alias_names,
            graph_edges,
            relationship_types,
            fact_records,
        ))
    })?;
    let mut warnings = Vec::new();
    if portfolio_entities == 0 {
        warnings.push("No portfolio entities are available in the local graph.".into());
    }
    if !missing_filings.is_empty() {
        warnings.push(format!(
            "{} portfolio entities have no indexed filing; structural detection will be incomplete.",
            missing_filings.len()
        ));
    }
    if fact_records == 0 {
        warnings.push(
            "No derived financial facts are available; financial detectors cannot run yet.".into(),
        );
    }
    if !unresolved_alias_names.is_empty() {
        warnings.push(format!(
            "{} source names require an analyst alias decision before relationship coverage is complete.",
            unresolved_alias_names.len()
        ));
    }
    Ok(PreflightSummary {
        scope: scope.into(),
        portfolio_entities: portfolio_entities.try_into().unwrap_or(u32::MAX),
        indexed_entities: indexed_entities.try_into().unwrap_or(u32::MAX),
        missing_filings,
        unresolved_aliases: unresolved_alias_names.len().try_into().unwrap_or(u32::MAX),
        unresolved_alias_names,
        graph_edges: graph_edges.try_into().unwrap_or(u64::MAX),
        relationship_types: relationship_types.try_into().unwrap_or(u32::MAX),
        fact_records: fact_records.try_into().unwrap_or(u64::MAX),
        warnings,
        backend_as_of,
    })
}

pub(crate) fn fingerprint(database: &Database) -> Result<RunFingerprint, RunError> {
    let (documents, adapters, backend_as_of) = database.with_connection(|connection| {
        let mut document_statement = connection.prepare(
            "SELECT id, content_hash, COALESCE(etag, '') FROM documents ORDER BY id COLLATE BINARY",
        )?;
        let documents = document_statement
            .query_map([], |row| {
                Ok(format!(
                    "{}|{}|{}",
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let mut adapter_statement = connection.prepare(
            "SELECT adapter_id, version, contract_hash FROM adapter_contracts
             ORDER BY adapter_id COLLATE BINARY, version COLLATE BINARY",
        )?;
        let adapters = adapter_statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    format!("{}:{}", row.get::<_, String>(1)?, row.get::<_, String>(2)?),
                ))
            })?
            .collect::<Result<BTreeMap<_, _>, _>>()?;
        let backend_as_of: Option<i64> = connection.query_row(
            "SELECT MAX(value) FROM (
                SELECT fetched_at AS value FROM documents WHERE fetched_at IS NOT NULL
                UNION ALL SELECT fetched_at FROM fact_claims WHERE active = 1
                UNION ALL SELECT fetched_at FROM edges
             )",
            [],
            |row| row.get(0),
        )?;
        Ok((documents, adapters, backend_as_of))
    })?;
    let source = documents.join("\n");
    let index_snapshot = format!("sha256:{}", hex::encode(Sha256::digest(source.as_bytes())));
    let backend_as_of = backend_as_of
        .and_then(|timestamp| Utc.timestamp_opt(timestamp, 0).single())
        .unwrap_or_else(Utc::now);
    Ok(RunFingerprint {
        index_snapshot,
        model: None,
        served_provider: None,
        provider_tier: None,
        prompts_version: 1,
        adapters,
        backend_as_of,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preflight_is_local_deterministic_and_persisted_before_detection() {
        let database = Database::open_in_memory().unwrap();
        let thread = threads::create(
            &database,
            crate::contracts::NewThreadInput {
                title: "Cycle watch".into(),
                kind: crate::contracts::ThreadKind::Surveillance,
                scope: "Northern Portfolio".into(),
                period: Some("FY2025".into()),
            },
        )
        .unwrap();
        database
            .with_connection(|connection| {
                connection.execute(
                    "INSERT INTO entities (id, kind, canonical_name, in_portfolio)
                     VALUES ('alpha', 'company', 'Alpha Co', 1),
                            ('beta', 'company', 'Beta Co', 1),
                            ('gamma', 'company', 'Gamma Co', 0)",
                    [],
                )?;
                connection.execute(
                    "INSERT INTO documents (
                        id, source, company_id, content_hash, indexed_at, fetched_at
                     ) VALUES ('doc-alpha', 'local', 'alpha', 'hash-a', 1, 1785000000)",
                    [],
                )?;
                connection.execute(
                    "INSERT INTO documents (
                        id, source, company_id, content_hash, indexed_at, fetched_at
                     ) VALUES ('doc-gamma', 'local', 'gamma', 'hash-g', 1, 1785000000)",
                    [],
                )?;
                Ok(())
            })
            .unwrap();
        crate::graph::resolution::record_resolution_gap(
            &database,
            "شركة بيتا",
            "fixture",
            &["beta".into()],
        )
        .unwrap();
        let run = run_for_thread(&database, thread.id).unwrap();
        let preflight = run
            .steps
            .iter()
            .find(|step| step.kind == run::RunStepKind::Preflight)
            .unwrap();
        assert_eq!(preflight.status, run::StepStatus::Completed);
        let summary: PreflightSummary =
            serde_json::from_value(preflight.output.clone().unwrap()).unwrap();
        assert_eq!(summary.portfolio_entities, 2);
        assert_eq!(summary.indexed_entities, 1);
        assert_eq!(summary.missing_filings, vec!["Beta Co"]);
        assert_eq!(summary.unresolved_aliases, 1);
        assert_eq!(summary.unresolved_alias_names, vec!["شركة بيتا"]);
        assert_eq!(
            run::next_runnable(&database, run.id).unwrap().unwrap().kind,
            run::RunStepKind::Sync
        );
    }
}
