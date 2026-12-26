use chrono::{DateTime, TimeZone, Utc};
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use uuid::Uuid;

use crate::index::database::{Database, DatabaseError};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct EgressLogEntry {
    pub id: String,
    #[ts(type = "string")]
    pub timestamp: DateTime<Utc>,
    pub call_site: String,
    pub data_class: String,
    pub provider: String,
    pub served_model: Option<String>,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub run_id: Option<String>,
    pub estimated_cost_usd: Option<String>,
    pub outcome: String,
    pub error_code: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EgressLogExport {
    pub format_version: u32,
    pub exported_at: DateTime<Utc>,
    pub entries: Vec<EgressLogEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct EgressSummary {
    pub run_id: Option<Uuid>,
    pub total_calls: u32,
    pub completed_calls: u32,
    pub failed_calls: u32,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub estimated_cost_usd: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum EgressAuditError {
    #[error(transparent)]
    Database(#[from] DatabaseError),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error("stored egress timestamp was invalid")]
    InvalidTimestamp,
    #[error("stored egress accounting value was invalid")]
    InvalidAccounting,
}

pub fn list(database: &Database) -> Result<Vec<EgressLogEntry>, EgressAuditError> {
    let stored = database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT id, timestamp, call_site, data_class, provider, served_model,
                    input_tokens, output_tokens, run_id, estimated_cost_usd,
                    outcome, error_code
             FROM egress_log ORDER BY timestamp, id COLLATE BINARY",
        )?;
        statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, Option<String>>(5)?,
                    row.get::<_, Option<i64>>(6)?,
                    row.get::<_, Option<i64>>(7)?,
                    row.get::<_, Option<String>>(8)?,
                    row.get::<_, Option<String>>(9)?,
                    row.get::<_, String>(10)?,
                    row.get::<_, Option<String>>(11)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()
    })?;
    stored
        .into_iter()
        .map(
            |(
                id,
                timestamp,
                call_site,
                data_class,
                provider,
                served_model,
                input,
                output,
                run_id,
                estimated_cost_usd,
                outcome,
                error_code,
            )| {
                Ok(EgressLogEntry {
                    id,
                    timestamp: Utc
                        .timestamp_opt(timestamp, 0)
                        .single()
                        .ok_or(EgressAuditError::InvalidTimestamp)?,
                    call_site,
                    data_class,
                    provider,
                    served_model,
                    input_tokens: input.and_then(|value| value.try_into().ok()),
                    output_tokens: output.and_then(|value| value.try_into().ok()),
                    run_id,
                    estimated_cost_usd,
                    outcome,
                    error_code,
                })
            },
        )
        .collect()
}

pub fn export_json(database: &Database) -> Result<Vec<u8>, EgressAuditError> {
    Ok(serde_json::to_vec_pretty(&EgressLogExport {
        format_version: 2,
        exported_at: Utc::now(),
        entries: list(database)?,
    })?)
}

pub fn summary(
    database: &Database,
    run_id: Option<Uuid>,
) -> Result<EgressSummary, EgressAuditError> {
    let run_key = run_id.map(|value| value.to_string());
    let rows = database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT outcome, input_tokens, output_tokens, estimated_cost_usd
             FROM egress_log
             WHERE ?1 IS NULL OR run_id = ?1
             ORDER BY timestamp, id COLLATE BINARY",
        )?;
        statement
            .query_map([run_key], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<i64>>(1)?,
                    row.get::<_, Option<i64>>(2)?,
                    row.get::<_, Option<String>>(3)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()
    })?;
    let mut completed_calls = 0_u32;
    let mut failed_calls = 0_u32;
    let mut input_tokens = 0_u64;
    let mut output_tokens = 0_u64;
    let mut estimated_cost = rust_decimal::Decimal::ZERO;
    let mut has_cost = false;
    for (outcome, input, output, cost) in &rows {
        match outcome.as_str() {
            "completed" => completed_calls = completed_calls.saturating_add(1),
            "failed" => failed_calls = failed_calls.saturating_add(1),
            "started" => {}
            _ => return Err(EgressAuditError::InvalidAccounting),
        }
        if let Some(input) = input {
            input_tokens = input_tokens.saturating_add(
                (*input)
                    .try_into()
                    .map_err(|_| EgressAuditError::InvalidAccounting)?,
            );
        }
        if let Some(output) = output {
            output_tokens = output_tokens.saturating_add(
                (*output)
                    .try_into()
                    .map_err(|_| EgressAuditError::InvalidAccounting)?,
            );
        }
        if let Some(cost) = cost {
            let parsed = cost
                .parse::<rust_decimal::Decimal>()
                .map_err(|_| EgressAuditError::InvalidAccounting)?;
            estimated_cost += parsed;
            has_cost = true;
        }
    }
    Ok(EgressSummary {
        run_id,
        total_calls: rows.len().try_into().unwrap_or(u32::MAX),
        completed_calls,
        failed_calls,
        input_tokens,
        output_tokens,
        estimated_cost_usd: has_cost.then(|| estimated_cost.normalize().to_string()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_contains_metadata_only_and_never_prompt_or_document_content() {
        let database = Database::open_in_memory().unwrap();
        database
            .with_connection(|connection| {
                connection.execute(
                    "INSERT INTO runs (
                        id, status, scope, fingerprint, coverage, created_at, partial
                     ) VALUES ('run-1', 'queued', 'Portfolio', '{}', '{}', 100, 0)",
                    [],
                )?;
                connection.execute(
                    "INSERT INTO egress_log (
                        id, timestamp, call_site, data_class, provider, served_model,
                        input_tokens, output_tokens, run_id, estimated_cost_usd,
                        outcome, error_code
                     ) VALUES (
                        'call-1', 100, 'finding_narration', 'pseudonymized',
                        'provider-a', 'model-a', 12, 4, 'run-1', '0.00042',
                        'completed', NULL
                     )",
                    [],
                )?;
                Ok(())
            })
            .unwrap();
        let bytes = export_json(&database).unwrap();
        let text = String::from_utf8(bytes).unwrap();
        assert!(text.contains("finding_narration"));
        assert!(text.contains("inputTokens"));
        assert!(text.contains("0.00042"));
        assert!(text.contains("run-1"));
        assert!(!text.contains("prompt"));
        assert!(!text.contains("documentText"));
        assert!(!text.contains("response"));
    }

    #[test]
    fn summary_adds_exact_decimal_costs_without_floating_point() {
        let database = Database::open_in_memory().unwrap();
        database
            .with_connection(|connection| {
                for (id, cost) in [("one", "0.0000001"), ("two", "0.0000002")] {
                    connection.execute(
                        "INSERT INTO egress_log (
                            id, timestamp, call_site, data_class, provider,
                            input_tokens, output_tokens, estimated_cost_usd, outcome
                         ) VALUES (?1, 1, 'provider_preflight', 'pseudonymized',
                                   'cloud', 10, 2, ?2, 'completed')",
                        rusqlite::params![id, cost],
                    )?;
                }
                Ok(())
            })
            .unwrap();
        let summary = summary(&database, None).unwrap();
        assert_eq!(summary.total_calls, 2);
        assert_eq!(summary.input_tokens, 20);
        assert_eq!(summary.estimated_cost_usd.as_deref(), Some("0.0000003"));
    }
}
