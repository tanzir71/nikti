use futures_util::future::join_all;
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};
use tokio_util::sync::CancellationToken;
use ts_rs::TS;
use uuid::Uuid;

pub mod connectors;
pub mod packs;

use crate::{
    contracts::{IntentFrame, MetricId},
    index::database::Database,
    sources::{connector::SourceQuery, http::HttpClient, registry, sync},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum FetchStatus {
    Queued,
    CacheHit,
    Fetching,
    Ok,
    Empty,
    Failed,
    Skipped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FetchReceipt {
    pub source: String,
    pub status: FetchStatus,
    pub rows: u32,
    pub as_of: Option<String>,
    pub message: Option<String>,
    pub licence: String,
    pub attribution: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct EntityCandidate {
    pub id: String,
    pub name: String,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(
    tag = "action",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum NextAction {
    AttachFiling,
    ImportWorkbook,
    EnableSource { connector_id: String },
    ConfirmEntity { candidates: Vec<EntityCandidate> },
    RunSkill { skill_id: String },
    AskAsGeneral,
    Rephrase { suggestion: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FetchReport {
    pub frame: IntentFrame,
    pub receipts: Vec<FetchReceipt>,
    pub next_actions: Vec<NextAction>,
    pub offline: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SourceOverview {
    pub id: String,
    pub title: String,
    pub capability: String,
    pub status: String,
    pub enabled: bool,
    pub last_fetch: Option<i64>,
    pub cache_bytes: u64,
    pub licence: String,
    pub attribution: String,
    pub auth: String,
    pub privacy: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PublicEgressEntry {
    pub id: String,
    pub source: String,
    pub host: String,
    pub url: String,
    pub status: Option<u16>,
    pub bytes: u64,
    pub cache_hit: bool,
    pub outcome: String,
    pub error: Option<String>,
    pub requested_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PublicSnapshot {
    pub document_id: String,
    pub source: String,
    pub url: String,
    pub content_type: String,
    pub body: String,
    pub retrieved_at: i64,
}

pub fn snapshot(database: &Database, document_id: &str) -> Result<Option<PublicSnapshot>, String> {
    let (source, hash) = document_id
        .split_once(':')
        .ok_or_else(|| "Public snapshot identifier is invalid".to_owned())?;
    database.with_connection(|connection| {
        connection.query_row(
            "SELECT connector_id,url,content_type,payload,retrieved_at FROM opendata_snapshots WHERE sha256=?1 AND connector_id=?2",
            params![hash, source],
            |row| {
                let bytes: Vec<u8> = row.get(3)?;
                Ok(PublicSnapshot {
                    document_id: document_id.into(), source: row.get(0)?, url: row.get(1)?,
                    content_type: row.get(2)?, body: String::from_utf8_lossy(&bytes).into_owned(), retrieved_at: row.get(4)?,
                })
            },
        ).optional()
    }).map_err(|error| error.to_string())
}

// Events carry the same message ID as the saved report. The ordinal keeps
// simultaneous requests to the same connector separate until final aggregation.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct FetchProgress<'a> {
    message_id: Uuid,
    ordinal: usize,
    receipt: &'a FetchReceipt,
}

pub async fn fetch(
    app: &AppHandle,
    source_database: &Database,
    report_database: &Database,
    http: &HttpClient,
    message_id: Uuid,
    frame: IntentFrame,
    no_external_fetch: bool,
    cancel: &CancellationToken,
) -> Result<FetchReport, String> {
    let global_offline = offline(source_database)?;
    let offline = global_offline || no_external_fetch;
    let calls = plan(&frame);
    let mut planned_sources = calls
        .iter()
        .map(|(source, _)| source.clone())
        .collect::<Vec<_>>();
    planned_sources.sort();
    planned_sources.dedup();
    let mut receipts = local_receipts(report_database, &frame)?;
    let publish = |ordinal:usize, receipt:&FetchReceipt| {
        let _ = app.emit("conversation-fetch", FetchProgress { message_id, ordinal, receipt });
    };
    for (ordinal, (source,_)) in calls.iter().enumerate() {
        publish(ordinal,&receipt(source, FetchStatus::Queued, 0, None));
    }
    let futures = calls.into_iter().enumerate().map(|(ordinal,(source, mut query))| async move {
        let enabled = source_enabled(source_database, &source).unwrap_or(false);
        let completed = if offline || !enabled {
            receipt(&source,FetchStatus::Skipped,0,Some(if offline {
                "offline".into()
            } else { "disabled".into() }))
        } else {
            query.offline = false;
            publish(ordinal,&receipt(&source,FetchStatus::Fetching,0,None));
            match sync::run_source(source_database,http,&source,&query,cancel).await {
                Ok(result) => {
                    let error=result.check.not_checked_reason.clone();
                    let status=if error.is_some() {
                        FetchStatus::Failed
                    } else if result.claim_count==0 {
                        FetchStatus::Empty
                    } else if result.cache_hit {
                        FetchStatus::CacheHit
                    } else { FetchStatus::Ok };
                    let mut completed=receipt(&source,status,result.claim_count,error);
                    completed.as_of=latest_as_of(source_database,&source);
                    completed
                }
                Err(error)=>receipt(&source,FetchStatus::Failed,0,Some(error.to_string())),
            }
        };
        publish(ordinal,&completed);
        completed
    });
    let completed = join_all(futures).await;
    receipts.extend(
        planned_sources
            .into_iter()
            .filter_map(|source| merge_receipts(&source, &completed)),
    );
    let any_rows = receipts.iter().any(|receipt| receipt.rows > 0);
    let mut next_actions = Vec::new();
    if !any_rows {
        next_actions.extend([NextAction::AttachFiling, NextAction::ImportWorkbook]);
        if receipts
            .iter()
            .any(|receipt| receipt.status == FetchStatus::Skipped)
        {
            if let Some(source) = receipts
                .iter()
                .find(|receipt| receipt.message.as_deref() == Some("disabled"))
            {
                next_actions.push(NextAction::EnableSource {
                    connector_id: source.source.clone(),
                });
            }
        }
        if frame.entities.is_empty() {
            next_actions.push(NextAction::Rephrase {
                suggestion: "Choose an entity, metric, and period".into(),
            });
        }
    }
    let report = FetchReport {
        frame,
        receipts,
        next_actions,
        offline,
    };
    report_database.with_connection(|connection| {
        connection.execute(
            "INSERT INTO thread_message_fetch_reports(message_id,report_json,created_at) VALUES(?1,?2,unixepoch()) ON CONFLICT(message_id) DO UPDATE SET report_json=excluded.report_json,created_at=excluded.created_at",
            params![message_id.to_string(), serde_json::to_string(&report).map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?],
        ).map(|_| ())
    }).map_err(|error| error.to_string())?;
    Ok(report)
}

pub fn report(database: &Database, message_id: Uuid) -> Result<Option<FetchReport>, String> {
    database
        .with_connection(|connection| {
            connection
                .query_row(
                    "SELECT report_json FROM thread_message_fetch_reports WHERE message_id=?1",
                    [message_id.to_string()],
                    |row| row.get::<_, String>(0),
                )
                .optional()
        })
        .map_err(|error| error.to_string())?
        .map(|value| serde_json::from_str(&value).map_err(|error| error.to_string()))
        .transpose()
}

pub fn rebind_report(database: &Database, from: Uuid, to: Uuid) -> Result<(), String> {
    database
        .with_connection(|connection| {
            connection
                .execute(
                    "UPDATE thread_message_fetch_reports SET message_id=?2 WHERE message_id=?1",
                    params![from.to_string(), to.to_string()],
                )
                .map(|_| ())
        })
        .map_err(|error| error.to_string())
}

pub fn list_sources(database: &Database) -> Result<Vec<SourceOverview>, String> {
    registry::SOURCES.iter().filter(|source| source.public).map(|source| {
        let (licence, attribution, capability, privacy) = registry::metadata(source.id);
        let (last_fetch, cache_bytes, last_error, enabled) = database.with_connection(|connection| {
            let last_fetch = connection.query_row("SELECT MAX(requested_at) FROM fetch_log WHERE source_id=?1", [source.id], |row| row.get::<_, Option<i64>>(0))?;
            let cache_bytes = connection.query_row("SELECT COALESCE(SUM(byte_len),0) FROM opendata_snapshots WHERE connector_id=?1", [source.id], |row| row.get::<_, i64>(0))?;
            let last_error = connection.query_row("SELECT last_error FROM sources WHERE id=?1", [source.id], |row| row.get::<_, Option<String>>(0)).optional()?.flatten();
            let enabled = connection.query_row("SELECT enabled FROM source_preferences WHERE connector_id=?1", [source.id], |row| row.get::<_, bool>(0)).optional()?.unwrap_or(source.id != "opensanctions");
            Ok((last_fetch, cache_bytes, last_error, enabled))
        }).map_err(|error| error.to_string())?;
        Ok(SourceOverview {
            id: source.id.into(), title: source.display_name.into(), capability: capability.into(),
            status: if !enabled { "disabled" } else if last_error.is_some() { "degraded" } else if last_fetch.is_some() { "ok" } else { "ready" }.into(),
            enabled, last_fetch, cache_bytes: cache_bytes.max(0) as u64, licence: licence.into(), attribution: attribution.into(),
            auth: if source.credentials.is_empty() { "none".into() } else { "key required".into() }, privacy: privacy.into(),
        })
    }).collect()
}

pub fn list_egress(database: &Database) -> Result<Vec<PublicEgressEntry>, String> {
    database.with_connection(|connection| {
        let mut statement = connection.prepare("SELECT id,source_id,url_host,url,status,bytes,cache_hit,outcome,error_code,requested_at FROM fetch_log ORDER BY requested_at DESC,id DESC LIMIT 500")?;
        statement.query_map([], |row| Ok(PublicEgressEntry {
            id: row.get(0)?, source: row.get(1)?, host: row.get(2)?, url: row.get(3)?, status: row.get(4)?,
            bytes: row.get::<_, i64>(5)?.max(0) as u64, cache_hit: row.get(6)?, outcome: row.get(7)?, error: row.get(8)?, requested_at: row.get(9)?,
        }))?.collect::<Result<Vec<_>, _>>()
    }).map_err(|error| error.to_string())
}

pub fn set_source_enabled(database: &Database, source: &str, enabled: bool) -> Result<(), String> {
    if registry::SOURCES
        .iter()
        .all(|item| item.id != source || !item.public)
    {
        return Err("unknown public source".into());
    }
    if source=="sec_edgar" && enabled && crate::sources::connectors::sec_edgar::user_agent().is_err(){
        return Err("Add an SEC contact in Settings before enabling Company filings.".into());
    }
    database.with_connection(|connection|{
        let tx=connection.transaction()?;
        tx.execute("INSERT INTO source_preferences(connector_id,enabled,updated_at) VALUES(?1,?2,unixepoch())
            ON CONFLICT(connector_id) DO UPDATE SET enabled=excluded.enabled,updated_at=excluded.updated_at",params![source,enabled])?;
        tx.execute("UPDATE egress_allowlist SET enabled=?2 WHERE owner=?1 AND kind='public_data'",params![source,enabled])?;
        tx.commit()
    }).map_err(|e|e.to_string())
}

pub fn set_offline(database: &Database, value: bool) -> Result<(), String> {
    database.with_connection(|connection| connection.execute(
        "INSERT INTO open_data_settings(key,value,updated_at) VALUES('offline',?1,unixepoch()) ON CONFLICT(key) DO UPDATE SET value=excluded.value,updated_at=excluded.updated_at",
        [if value { "true" } else { "false" }],
    ).map(|_| ())).map_err(|error| error.to_string())
}

pub fn offline(database: &Database) -> Result<bool, String> {
    database
        .with_connection(|connection| {
            connection
                .query_row(
                    "SELECT value FROM open_data_settings WHERE key='offline'",
                    [],
                    |row| row.get::<_, String>(0),
                )
                .optional()
        })
        .map_err(|error| error.to_string())
        .map(|value| value.as_deref() != Some("false"))
}

pub(crate) fn source_enabled(database: &Database, source: &str) -> Result<bool, String> {
    database
        .with_connection(|connection| {
            connection
                .query_row(
                    "SELECT enabled FROM source_preferences WHERE connector_id=?1",
                    [source],
                    |row| row.get::<_, bool>(0),
                )
                .optional()
        })
        .map_err(|error| error.to_string())
        .map(|value| value.unwrap_or(false))
}

fn plan(frame: &IntentFrame) -> Vec<(String, SourceQuery)> {
    let years = frame
        .periods
        .iter()
        .filter_map(|period| {
            period
                .chars()
                .filter(char::is_ascii_digit)
                .collect::<String>()
                .parse::<u32>()
                .ok()
        })
        .collect::<Vec<_>>();
    let start_date = years.iter().min().map(ToString::to_string);
    let end_date = years.iter().max().map(ToString::to_string);
    let mut calls = Vec::new();
    for source in &frame.sources {
        match source.as_str() {
            "worldbank" | "imf" => {
                for country in &frame.countries {
                    for metric in &frame.metrics {
                        if let Some(metric) = public_metric(*metric) {
                            calls.push((
                                source.clone(),
                                SourceQuery {
                                    entity: Some(format!("{country}:{metric}")),
                                    start_date: start_date.clone(),
                                    end_date: end_date.clone(),
                                    force_refresh: false,
                                    offline: false,
                                },
                            ));
                        }
                    }
                }
            }
            "wikidata" => {
                for entity in &frame.entities {
                    calls.push((source.clone(), query(Some(entity.clone()))));
                }
            }
            "gleif" => {
                for entity in &frame.entities {
                    calls.push((source.clone(), query(Some(entity.clone()))));
                }
            }
            "sec_edgar" => {
                for entity in &frame.entities {
                    let ticker = match entity.as_str() {
                        "Apple" => "AAPL",
                        "Microsoft" => "MSFT",
                        other => other,
                    };
                    calls.push((source.clone(), query(Some(ticker.into()))));
                }
            }
            "ecb_fx" => calls.push((source.clone(), query(Some("USD".into())))),
            "ofac" | "un_sanctions" => calls.push((source.clone(), query(None))),
            _ => {}
        }
    }
    calls
}

fn query(entity: Option<String>) -> SourceQuery {
    SourceQuery {
        entity,
        start_date: None,
        end_date: None,
        force_refresh: false,
        offline: false,
    }
}

fn public_metric(metric: MetricId) -> Option<&'static str> {
    match metric {
        MetricId::GdpCurrentUsd => Some("gdp_current_usd"),
        MetricId::GdpGrowthReal => Some("gdp_growth_real"),
        MetricId::InflationCpi => Some("inflation_cpi"),
        MetricId::PolicyRate => Some("policy_rate"),
        _ => None,
    }
}

fn receipt(source: &str, status: FetchStatus, rows: u32, message: Option<String>) -> FetchReceipt {
    let (licence, attribution, _, _) = registry::metadata(source);
    FetchReceipt {
        source: source.into(),
        status,
        rows,
        as_of: None,
        message,
        licence: licence.into(),
        attribution: attribution.into(),
    }
}

fn latest_as_of(database: &Database, source: &str) -> Option<String> {
    database
        .with_connection(|connection| {
            connection.query_row(
                "SELECT MAX(record_as_of) FROM fact_claims WHERE source_id=?1 AND active=1",
                [source],
                |row| row.get::<_, Option<i64>>(0),
            )
        })
        .ok()
        .flatten()
        .and_then(|timestamp| chrono::DateTime::from_timestamp(timestamp, 0))
        .map(|value| value.to_rfc3339())
}

fn merge_receipts(source: &str, completed: &[FetchReceipt]) -> Option<FetchReceipt> {
    let matches = completed
        .iter()
        .filter(|receipt| receipt.source == source)
        .collect::<Vec<_>>();
    let first = matches.first()?;
    let rows = matches.iter().map(|receipt| receipt.rows).sum();
    let status = if matches
        .iter()
        .any(|receipt| matches!(receipt.status, FetchStatus::Ok))
    {
        FetchStatus::Ok
    } else if matches
        .iter()
        .any(|receipt| matches!(receipt.status, FetchStatus::CacheHit))
    {
        FetchStatus::CacheHit
    } else if matches
        .iter()
        .all(|receipt| matches!(receipt.status, FetchStatus::Skipped))
    {
        FetchStatus::Skipped
    } else if matches
        .iter()
        .all(|receipt| matches!(receipt.status, FetchStatus::Empty))
    {
        FetchStatus::Empty
    } else {
        FetchStatus::Failed
    };
    let mut messages = matches
        .iter()
        .filter_map(|receipt| receipt.message.clone())
        .collect::<Vec<_>>();
    messages.sort();
    messages.dedup();
    Some(FetchReceipt {
        source: source.into(),
        status,
        rows,
        as_of: matches
            .iter()
            .filter_map(|receipt| receipt.as_of.clone())
            .max(),
        message: (!messages.is_empty()).then(|| messages.join("; ")),
        licence: first.licence.clone(),
        attribution: first.attribution.clone(),
    })
}

fn local_receipts(database: &Database, frame: &IntentFrame) -> Result<Vec<FetchReceipt>, String> {
    if frame.intent == crate::contracts::Intent::Concept {
        return Ok(Vec::new());
    }
    let records = database.with_connection(|connection| {
        let mut statement = connection.prepare("SELECT entity.canonical_name,claim.model_id,claim.period,claim.source_id,claim.record_as_of FROM fact_claims claim JOIN entities entity ON entity.id=claim.entity_id WHERE claim.active=1")?;
        statement.query_map([], |row| Ok((row.get::<_,String>(0)?,row.get::<_,String>(1)?,row.get::<_,String>(2)?,row.get::<_,String>(3)?,row.get::<_,i64>(4)?)))?.collect::<Result<Vec<_>,_>>()
    }).map_err(|error| error.to_string())?;
    let matches_frame = |name: &str, model: &str, period: &str| {
        (frame.entities.is_empty()
            || frame.entities.iter().any(|entity| {
                name.to_lowercase().contains(&entity.to_lowercase())
                    || entity.to_lowercase().contains(&name.to_lowercase())
            }))
            && (frame.metrics.is_empty()
                || frame.metrics.iter().any(|metric| {
                    metric_models(*metric)
                        .iter()
                        .any(|candidate| *candidate == model)
                }))
            && (frame.periods.is_empty()
                || frame
                    .periods
                    .iter()
                    .any(|requested| period.contains(requested.trim_start_matches("FY"))))
    };
    let mut output = Vec::new();
    for source in frame
        .sources
        .iter()
        .filter(|source| source.as_str() == "local")
    {
        let filtered = records
            .iter()
            .filter(|(name, model, period, _, _)| matches_frame(name, model, period))
            .collect::<Vec<_>>();
        let mut item = receipt(
            source,
            if filtered.is_empty() {
                FetchStatus::Empty
            } else {
                FetchStatus::Ok
            },
            filtered.len() as u32,
            filtered
                .is_empty()
                .then(|| "No matching local evidence".into()),
        );
        item.as_of = filtered
            .iter()
            .map(|(_, _, _, _, timestamp)| *timestamp)
            .max()
            .and_then(|timestamp| chrono::DateTime::from_timestamp(timestamp, 0))
            .map(|value| value.to_rfc3339());
        output.push(item);
    }
    Ok(output)
}

fn metric_models(metric: MetricId) -> &'static [&'static str] {
    match metric {
        MetricId::Revenue => &["income_statement.revenue"],
        MetricId::NetIncome => &["income_statement.net_income"],
        MetricId::TotalAssets => &["balance_sheet.total_assets"],
        MetricId::CashFlow => &["cash_flow.net_cash_flow"],
        MetricId::GdpCurrentUsd => &["macro.gdp_current_usd"],
        MetricId::GdpGrowthReal => &["macro.gdp_growth_real"],
        MetricId::InflationCpi => &["macro.inflation_cpi"],
        MetricId::PolicyRate => &["macro.policy_rate"],
        MetricId::FxRate => &["fx.reference_rate"],
        MetricId::LegalIdentity => &["entity.lei", "entity.legal_name"],
        MetricId::ParentRelationship => &["entity.parent", "entity.ultimate_parent"],
        MetricId::SanctionsStatus => &["sanctions.designation"],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contracts::{Intent, IntentFrame};
    #[test]
    fn macro_frame_plans_both_official_sources() {
        let calls = plan(&IntentFrame {
            intent: Intent::Trend,
            entities: vec![],
            metrics: vec![MetricId::GdpGrowthReal],
            concepts: vec![],
            periods: vec!["2019".into(), "2024".into()],
            countries: vec!["SAU".into()],
            skill: None,
            sources: vec!["worldbank".into(), "imf".into()],
            confidence: 1.0,
        });
        assert_eq!(calls.len(), 2);
        assert!(
            calls
                .iter()
                .all(|(_, query)| query.start_date.as_deref() == Some("2019")
                    && query.end_date.as_deref() == Some("2024"))
        );
    }
    #[test]
    fn snapshot_table_rejects_deletion() {
        let database = Database::open_reference_in_memory().unwrap();
        database.with_connection(|connection| connection.execute("INSERT INTO opendata_snapshots(sha256,connector_id,url,status,content_type,byte_len,payload,retrieved_at,origin) VALUES('a','worldbank','https://api.worldbank.org',200,'application/json',2,x'7B7D',0,'network')", [])).unwrap();
        let deleted = database
            .with_connection(|connection| connection.execute("DELETE FROM opendata_snapshots", []));
        assert!(deleted.is_err());
    }
    #[test]
    fn multi_entity_receipts_are_aggregated_by_source() {
        let receipts = [
            receipt("sec_edgar", FetchStatus::Ok, 4, None),
            receipt(
                "sec_edgar",
                FetchStatus::Empty,
                0,
                Some("Microsoft not found".into()),
            ),
        ];
        let merged = merge_receipts("sec_edgar", &receipts).unwrap();
        assert_eq!(merged.status, FetchStatus::Ok);
        assert_eq!(merged.rows, 4);
        assert_eq!(merged.message.as_deref(), Some("Microsoft not found"));
    }
}
