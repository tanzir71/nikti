use chrono::Utc;
use rusqlite::{OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::index::database::Database;

use super::manifest::SourceTier;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum PackSourceStatus {
    Ready,
    Stale,
    Syncing,
    Unreachable,
    Blocked,
    Drifted,
    Disabled,
}

impl PackSourceStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Stale => "stale",
            Self::Syncing => "syncing",
            Self::Unreachable => "unreachable",
            Self::Blocked => "blocked",
            Self::Drifted => "drifted",
            Self::Disabled => "disabled",
        }
    }

    fn parse(value: &str) -> Self {
        match value {
            "ready" => Self::Ready,
            "stale" => Self::Stale,
            "syncing" => Self::Syncing,
            "unreachable" => Self::Unreachable,
            "blocked" => Self::Blocked,
            "drifted" => Self::Drifted,
            "disabled" => Self::Disabled,
            _ => Self::Unreachable,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PackStatus {
    pub id: String,
    pub title_en: String,
    pub title_ar: String,
    pub tier: SourceTier,
    pub status: PackSourceStatus,
    pub last_attempt_at: Option<i64>,
    pub last_success_at: Option<i64>,
    pub publisher_as_of: Option<String>,
    pub message: Option<String>,
    pub series_count: u32,
    pub observation_count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeriesInput {
    pub series_id: String,
    pub source_id: String,
    pub label_en: String,
    pub label_ar: Option<String>,
    pub freq: String,
    pub value_kind: String,
    pub unit: Option<String>,
    pub scale: i32,
    pub base_period: Option<String>,
    pub display_precision: u32,
    pub publisher: String,
    pub publisher_ar: Option<String>,
    pub aggregator: Option<String>,
    pub publisher_link: Option<String>,
    pub facets_json: String,
    pub notes_json: String,
    pub cadence: String,
    pub grace: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObservationInput {
    pub series_id: String,
    pub period: String,
    pub value: String,
    pub snapshot_sha256: String,
    pub locator: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredPoint {
    pub period: String,
    pub value: String,
    pub snapshot_sha256: String,
    pub locator: String,
}

pub fn mark_source(
    database: &Database,
    source_id: &str,
    manifest_version: &str,
    tier: SourceTier,
    status: PackSourceStatus,
    publisher_as_of: Option<&str>,
    message: Option<&str>,
) -> Result<(), String> {
    let now = Utc::now().timestamp();
    database
        .with_connection(|connection| {
            connection.execute(
                "INSERT INTO pack_sources(id,manifest_version,tier,status,last_attempt_at,last_success_at,publisher_as_of,message)
                 VALUES(?1,?2,?3,?4,?5,CASE WHEN ?4='ready' THEN ?5 ELSE NULL END,?6,?7)
                 ON CONFLICT(id) DO UPDATE SET
                   manifest_version=excluded.manifest_version,tier=excluded.tier,status=excluded.status,
                   last_attempt_at=excluded.last_attempt_at,
                   last_success_at=CASE WHEN excluded.status='ready' THEN excluded.last_attempt_at ELSE pack_sources.last_success_at END,
                   publisher_as_of=COALESCE(excluded.publisher_as_of,pack_sources.publisher_as_of),message=excluded.message",
                params![source_id, manifest_version, tier.as_str(), status.as_str(), now, publisher_as_of, message],
            )?;
            Ok(())
        })
        .map_err(|error| error.to_string())
}

pub fn persist(
    database: &Database,
    source_id: &str,
    manifest_version: &str,
    tier: SourceTier,
    publisher_as_of: Option<&str>,
    series: &[SeriesInput],
    observations: &[ObservationInput],
) -> Result<(usize, usize), String> {
    let now = Utc::now().timestamp();
    database
        .with_connection(|connection| {
            let transaction = connection.transaction()?;
            transaction.execute(
                "INSERT INTO pack_sources(id,manifest_version,tier,status,last_attempt_at,last_success_at,publisher_as_of,message)
                 VALUES(?1,?2,?3,'ready',?4,?4,?5,NULL)
                 ON CONFLICT(id) DO UPDATE SET manifest_version=excluded.manifest_version,tier=excluded.tier,status='ready',
                   last_attempt_at=excluded.last_attempt_at,last_success_at=excluded.last_success_at,
                   publisher_as_of=COALESCE(excluded.publisher_as_of,pack_sources.publisher_as_of),message=NULL",
                params![source_id, manifest_version, tier.as_str(), now, publisher_as_of],
            )?;
            for input in series {
                upsert_series(&transaction, input)?;
            }
            let mut inserted = 0usize;
            let mut revisions = 0usize;
            for input in observations {
                let current = transaction
                    .query_row(
                        "SELECT value,snapshot_sha256 FROM pack_current WHERE series_id=?1 AND period=?2",
                        params![input.series_id, input.period],
                        |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
                    )
                    .optional()?;
                let changed = transaction.execute(
                    "INSERT OR IGNORE INTO pack_observations(series_id,period,value,snapshot_sha256,locator,first_seen_at)
                     VALUES(?1,?2,?3,?4,?5,?6)",
                    params![input.series_id, input.period, input.value, input.snapshot_sha256, input.locator, now],
                )?;
                if changed == 0 {
                    continue;
                }
                inserted += 1;
                if let Some((old_value, old_snapshot)) = current.filter(|(value, _)| value != &input.value) {
                    revisions += transaction.execute(
                        "INSERT OR IGNORE INTO pack_revisions(series_id,period,old_value,new_value,old_snapshot,new_snapshot,detected_at)
                         VALUES(?1,?2,?3,?4,?5,?6,?7)",
                        params![input.series_id, input.period, old_value, input.value, old_snapshot, input.snapshot_sha256, now],
                    )?;
                }
            }
            for input in series {
                transaction.execute(
                    "UPDATE pack_series SET
                       first_period=(SELECT period FROM pack_current WHERE series_id=?1 ORDER BY period ASC LIMIT 1),
                       last_period=(SELECT period FROM pack_current WHERE series_id=?1 ORDER BY period DESC LIMIT 1)
                     WHERE series_id=?1",
                    [&input.series_id],
                )?;
            }
            transaction.commit()?;
            Ok((inserted, revisions))
        })
        .map_err(|error| error.to_string())
}

fn upsert_series(transaction: &Transaction<'_>, input: &SeriesInput) -> rusqlite::Result<()> {
    transaction.execute(
        "INSERT INTO pack_series(series_id,source_id,label_en,label_ar,freq,value_kind,unit,scale,base_period,display_precision,publisher,publisher_ar,aggregator,publisher_link,facets_json,notes_json,cadence,grace)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18)
         ON CONFLICT(series_id) DO UPDATE SET source_id=excluded.source_id,label_en=excluded.label_en,label_ar=excluded.label_ar,
           freq=excluded.freq,value_kind=excluded.value_kind,unit=excluded.unit,scale=excluded.scale,base_period=excluded.base_period,
           display_precision=excluded.display_precision,publisher=excluded.publisher,publisher_ar=excluded.publisher_ar,
           aggregator=excluded.aggregator,publisher_link=excluded.publisher_link,facets_json=excluded.facets_json,
           notes_json=excluded.notes_json,cadence=excluded.cadence,grace=excluded.grace",
        params![
            input.series_id, input.source_id, input.label_en, input.label_ar, input.freq,
            input.value_kind, input.unit, input.scale, input.base_period, input.display_precision,
            input.publisher, input.publisher_ar, input.aggregator, input.publisher_link,
            input.facets_json, input.notes_json, input.cadence, input.grace
        ],
    )?;
    Ok(())
}

pub fn points(
    database: &Database,
    series_id: &str,
    limit: usize,
) -> Result<Vec<StoredPoint>, String> {
    database
        .with_connection(|connection| {
            let mut statement = connection.prepare(
                "SELECT period,value,snapshot_sha256,locator FROM pack_current
                 WHERE series_id=?1 ORDER BY period DESC LIMIT ?2",
            )?;
            statement
                .query_map(params![series_id, limit as i64], |row| {
                    Ok(StoredPoint {
                        period: row.get(0)?,
                        value: row.get(1)?,
                        snapshot_sha256: row.get(2)?,
                        locator: row.get(3)?,
                    })
                })?
                .collect()
        })
        .map_err(|error| error.to_string())
}

pub fn statuses(database: &Database) -> Result<Vec<PackStatus>, String> {
    let manifests = [
        (
            "nsdp_sdmx",
            "Saudi statistics (NSDP)",
            "الإحصاءات السعودية (NSDP)",
        ),
        ("datasaudi", "DataSaudi", "بيانات السعودية"),
        (
            "cma_open_data",
            "CMA open data",
            "البيانات المفتوحة لهيئة السوق المالية",
        ),
        ("saudi_registers", "Government registers", "السجلات الحكومية"),
        (
            "saudi_documents",
            "Government documents",
            "الوثائق الحكومية",
        ),
    ];
    database
        .with_connection(|connection| {
            manifests
                .into_iter()
                .map(|(id, title_en, title_ar)| {
                    connection
                        .query_row(
                            "SELECT COALESCE(tier,'A'),COALESCE(status,'unreachable'),last_attempt_at,last_success_at,publisher_as_of,message,
                               CASE requested.id
                                 WHEN 'saudi_documents' THEN (SELECT COUNT(*) FROM library_meta)
                                 WHEN 'saudi_registers' THEN (SELECT COUNT(DISTINCT registry_id) FROM registry_entries)
                                 ELSE (SELECT COUNT(*) FROM pack_series WHERE source_id=requested.id)
                               END,
                               CASE requested.id
                                 WHEN 'saudi_documents' THEN (SELECT COUNT(*) FROM library_passages)
                                 WHEN 'saudi_registers' THEN (SELECT COUNT(*) FROM registry_entries)
                                 ELSE (SELECT COUNT(*) FROM pack_current observation JOIN pack_series series ON series.series_id=observation.series_id WHERE series.source_id=requested.id)
                               END
                             FROM (SELECT ?1 AS id) requested LEFT JOIN pack_sources ON pack_sources.id=requested.id",
                            [id],
                            |row| {
                                let tier: String = row.get(0)?;
                                let status: String = row.get(1)?;
                                let mut value = PackStatus {
                                    id: id.into(), title_en: title_en.into(), title_ar: title_ar.into(),
                                    tier: match tier.as_str() { "A" => SourceTier::A, "B" => SourceTier::B, _ => SourceTier::C },
                                    status: PackSourceStatus::parse(&status), last_attempt_at: row.get(2)?,
                                    last_success_at: row.get(3)?, publisher_as_of: row.get(4)?, message: row.get(5)?,
                                    series_count: row.get::<_, i64>(6)? as u32, observation_count: row.get::<_, i64>(7)? as u32,
                                };
                                if value.status == PackSourceStatus::Ready && value.publisher_as_of.as_deref().is_some_and(source_period_stale) { value.status=PackSourceStatus::Stale; }
                                Ok(value)
                            },
                        )
                        .optional()
                        .map(|status| status.unwrap_or(PackStatus {
                            id: id.into(), title_en: title_en.into(), title_ar: title_ar.into(), tier: SourceTier::A,
                            status: PackSourceStatus::Unreachable, last_attempt_at: None, last_success_at: None,
                            publisher_as_of: None, message: Some("Not synced yet".into()), series_count: 0, observation_count: 0,
                        }))
                })
                .collect()
        })
        .map_err(|error| error.to_string())
}

fn source_period_stale(value: &str) -> bool {
    use chrono::Datelike;
    let now = Utc::now().date_naive();
    let Some(year) = value.get(..4).and_then(|value| value.parse::<i64>().ok()) else {
        return false;
    };
    if let Some(quarter) = value
        .split("-Q")
        .nth(1)
        .and_then(|value| value.get(..1))
        .and_then(|value| value.parse::<i64>().ok())
    {
        return (i64::from(now.year()) * 4 + i64::from(now.month0() / 3 + 1))
            - (year * 4 + quarter)
            > 2;
    }
    if let Some(month) = value.get(5..7).and_then(|value| value.parse::<i64>().ok()) {
        return (i64::from(now.year()) * 12 + i64::from(now.month())) - (year * 12 + month) > 2;
    }
    i64::from(now.year()) - year > 1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn insert_snapshot(database: &Database, hash: &str) {
        database.with_connection(|connection| connection.execute(
            "INSERT INTO opendata_snapshots(sha256,connector_id,url,status,content_type,byte_len,payload,retrieved_at) VALUES(?1,'nsdp_sdmx','https://mof.gov.sa/test',200,'application/xml',2,x'7B7D',1)", [hash]
        )).unwrap();
    }

    fn series() -> SeriesInput {
        SeriesInput {
            series_id: "nsdp:CPI_Saudi_Arabia:PCPI_IX:M".into(),
            source_id: "nsdp_sdmx".into(),
            label_en: "CPI".into(),
            label_ar: None,
            freq: "M".into(),
            value_kind: "index".into(),
            unit: Some("index".into()),
            scale: 0,
            base_period: Some("2023".into()),
            display_precision: 1,
            publisher: "Saudi NSDP".into(),
            publisher_ar: None,
            aggregator: None,
            publisher_link: None,
            facets_json: "{}".into(),
            notes_json: "[]".into(),
            cadence: "P1M".into(),
            grace: "P21D".into(),
        }
    }

    #[test]
    fn observations_append_and_revisions_are_preserved() {
        let database = Database::open_in_memory().unwrap();
        insert_snapshot(&database, "a");
        insert_snapshot(&database, "b");
        let first = ObservationInput {
            series_id: series().series_id,
            period: "2026-08".into(),
            value: "105.7".into(),
            snapshot_sha256: "a".into(),
            locator: "PCPI_IX/2026-08".into(),
        };
        persist(
            &database,
            "nsdp_sdmx",
            "1",
            SourceTier::A,
            None,
            &[series()],
            &[first],
        )
        .unwrap();
        let revised = ObservationInput {
            series_id: series().series_id,
            period: "2026-08".into(),
            value: "105.8".into(),
            snapshot_sha256: "b".into(),
            locator: "PCPI_IX/2026-08".into(),
        };
        persist(
            &database,
            "nsdp_sdmx",
            "1",
            SourceTier::A,
            None,
            &[series()],
            &[revised],
        )
        .unwrap();
        let (observations, revisions): (i64, i64) = database
            .with_connection(|connection| {
                Ok((
                    connection.query_row("SELECT COUNT(*) FROM pack_observations", [], |row| {
                        row.get(0)
                    })?,
                    connection
                        .query_row("SELECT COUNT(*) FROM pack_revisions", [], |row| row.get(0))?,
                ))
            })
            .unwrap();
        assert_eq!((observations, revisions), (2, 1));
        assert_eq!(
            points(&database, &series().series_id, 1).unwrap()[0].value,
            "105.8"
        );
        assert!(
            database
                .with_connection(
                    |connection| connection.execute("DELETE FROM pack_observations", [])
                )
                .is_err()
        );
    }
}
