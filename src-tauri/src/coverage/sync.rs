use std::{collections::BTreeSet, path::Path, time::Duration};

use chrono::Utc;
use rusqlite::params;
use sha2::{Digest, Sha256};
use tokio_util::sync::CancellationToken;

use crate::{
    coverage::{
        CatalogueDataset, CatalogueSourceSummary, CatalogueSyncOutcome, catalogue, connectors,
    },
    index::database::Database,
    sources::{connector::FetchPlan, http::HttpClient},
};

mod sama;
pub use sama::refresh_sama;

const DATASAUDI_CUBES: &str = "https://api.datasaudi.sa/tesseract/cubes";

pub fn seed_static(database: &Database) -> Result<(), String> {
    let now = Utc::now().date_naive().to_string();
    if catalogue::get(database, "cma_odl:workbook-1")?.is_none_or(|record| {
        record
            .resources
            .iter()
            .any(|resource| resource.tabular && resource.url == connectors::cma_odl::LISTING_URL)
    }) {
        persist_bundled(
            database,
            "cma_odl",
            "workbook-register",
            &connectors::cma_odl::catalogue(&now),
            &now,
        )?;
    }
    persist_bundled(
        database,
        "gastat_pubs",
        "statistics-areas",
        &connectors::gastat_pubs::area_index(&now),
        &now,
    )?;
    for record in connectors::intl_indicators::source_index(&now) {
        persist_bundled(
            database,
            &record.source_id,
            "saudi-indicator-list",
            std::slice::from_ref(&record),
            &now,
        )?;
    }
    seed_prepared(database)?;
    // Historical audit outcomes are not this device's current reachability.
    // Keep genuine attempts and cached content, but migrate the old seeded
    // failures when no attempt was ever recorded. Discovery rechecks due routes.
    for (source, legacy_status, legacy_message) in [
        (
            "odp",
            "unreachable",
            "Not reachable from this network. Import an official catalogue export.",
        ),
        (
            "kapsarc",
            "blocked",
            "The portal's robots policy blocks automated API catalogue access; import a catalogue export.",
        ),
    ] {
        database
            .with_connection(|connection| {
                connection.execute(
                    "INSERT OR IGNORE INTO catalogue_sources(id,status,records)
                     VALUES(?1,'idle',0)",
                    [source],
                )?;
                connection.execute(
                    "UPDATE catalogue_sources SET status='idle',message=NULL
                     WHERE id=?1 AND last_attempt_at IS NULL AND last_success_at IS NULL
                       AND status=?2 AND message=?3",
                    params![source, legacy_status, legacy_message],
                )?;
                Ok(())
            })
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

pub fn seed_prepared(database: &Database) -> Result<(), String> {
    let now = Utc::now().to_rfc3339();
    let nsdp = connectors::nsdp::from_pack_series(database, &now)?;
    if !nsdp.is_empty() {
        persist_bundled(database, "nsdp", "pack-series", &nsdp, &now)?;
    }
    let groups=database.with_connection(|connection| {
        let mut statement=connection.prepare("SELECT series_id,label_en,label_ar,publisher,publisher_ar,MIN(first_period),MAX(last_period)
          FROM pack_series WHERE source_id='datasaudi' AND series_id LIKE 'datasaudi:%' GROUP BY substr(series_id,1,instr(substr(series_id,11),':')+9)")?;
        statement.query_map([],|row|Ok((row.get::<_,String>(0)?,row.get::<_,String>(1)?,row.get::<_,Option<String>>(2)?,row.get::<_,String>(3)?,row.get::<_,Option<String>>(4)?,row.get::<_,Option<String>>(5)?,row.get::<_,Option<String>>(6)?)))?.collect::<Result<Vec<_>,_>>()
    }).map_err(|error|error.to_string())?;
    let mut records = Vec::new();
    for (series, label, label_ar, publisher, publisher_ar, first, last) in groups {
        let Some(cube) = series
            .strip_prefix("datasaudi:")
            .and_then(|value| value.split(':').next())
        else {
            continue;
        };
        let mut record = if let Some(record) =
            catalogue::get(database, &format!("datasaudi:{cube}"))?
        {
            record
        } else {
            connectors::datasaudi_catalogue::parse(&serde_json::to_vec(&serde_json::json!({"cubes":[{"name":cube,"annotations":{"table_en":label,"table_ar":label_ar,"source_name":publisher,"source_name_ar":publisher_ar}}]})).map_err(|error|error.to_string())?,&now)?.remove(0)
        };
        record.level = super::CoverageLevel::L3;
        record.time_coverage = first
            .zip(last)
            .map(|(first, last)| format!("{first}–{last}"));
        records.push(record);
    }
    if !records.is_empty() {
        persist_bundled(database, "datasaudi", "prepared-series", &records, &now)?;
    }
    Ok(())
}

pub async fn refresh_cma(
    database: &Database,
    http: &HttpClient,
    offline: bool,
) -> Result<CatalogueSyncOutcome, String> {
    refresh_cma_with_cancel(database, http, offline, &CancellationToken::new()).await
}

pub(crate) async fn refresh_cma_with_cancel(
    database: &Database,
    http: &HttpClient,
    offline: bool,
    cancel: &CancellationToken,
) -> Result<CatalogueSyncOutcome, String> {
    if offline {
        return Err("Turn off offline mode before checking the official catalogue".into());
    }
    let now = Utc::now().to_rfc3339();
    catalogue::begin_sync(database, "cma_odl", &now)?;
    let plan = FetchPlan {
        url: url::Url::parse(connectors::cma_odl::LISTING_URL)
            .map_err(|error| error.to_string())?,
        headers: Vec::new(),
        cache_key: connectors::cma_odl::LISTING_URL.into(),
        max_age: Duration::from_secs(86400),
        force_refresh: true,
        offline,
    };
    let result = async {
        let raw = http
            .gather("cma_odl", &plan, Duration::from_millis(500), cancel)
            .await
            .map_err(|error| error.to_string())?;
        if let Some(warning) = &raw.warning {
            return Err(warning.clone());
        }
        let records = connectors::cma_odl::parse_listing(&raw.bytes, &now)?;
        super::reachability::record_state(
            database,
            "cma.gov.sa",
            super::HostState::Reachable,
            "Official open-data library returned workbook links",
            &now,
            None,
        )?;
        catalogue::persist_page(
            database,
            "cma_odl",
            "workbooks",
            &raw.content_hash,
            &now,
            &records,
        )?;
        catalogue::complete_sync(
            database,
            "cma_odl",
            &records
                .iter()
                .map(|record| record.dataset_id.clone())
                .collect(),
            &now,
        )?;
        Ok::<_, String>(records.len())
    }
    .await;
    match result {
        Ok(count) => Ok(CatalogueSyncOutcome {
            source_id: "cma_odl".into(),
            status: "ready".into(),
            records: count as u32,
            message: None,
        }),
        Err(_) if cancel.is_cancelled() => {
            catalogue::fail_sync(database, "cma_odl", "partial", "Refresh stopped.", &now)?;
            Err("Refresh stopped.".into())
        }
        Err(error) => {
            catalogue::fail_sync(database, "cma_odl", "failed", &error, &now)?;
            Ok(CatalogueSyncOutcome {
                source_id: "cma_odl".into(),
                status: "failed".into(),
                records: catalogue::list(database, Some("cma_odl"), false, 2000)?.len() as u32,
                message: Some(error),
            })
        }
    }
}

pub async fn refresh_datasaudi(
    database: &Database,
    http: &HttpClient,
    force: bool,
    offline: bool,
) -> Result<CatalogueSyncOutcome, String> {
    refresh_datasaudi_with_cancel(database, http, force, offline, &CancellationToken::new()).await
}

pub(crate) async fn refresh_datasaudi_with_cancel(
    database: &Database,
    http: &HttpClient,
    force: bool,
    offline: bool,
    cancel: &CancellationToken,
) -> Result<CatalogueSyncOutcome, String> {
    let now = Utc::now().to_rfc3339();
    catalogue::begin_sync(database, "datasaudi", &now)?;
    let plan = FetchPlan {
        url: url::Url::parse(DATASAUDI_CUBES).expect("constant DataSaudi URL"),
        headers: Vec::new(),
        cache_key: DATASAUDI_CUBES.into(),
        max_age: Duration::from_secs(24 * 60 * 60),
        force_refresh: force,
        offline,
    };
    let raw = match http
        .gather("datasaudi", &plan, Duration::from_millis(500), cancel)
        .await
    {
        Ok(raw) => raw,
        Err(_) if cancel.is_cancelled() => {
            catalogue::fail_sync(database, "datasaudi", "partial", "Refresh stopped.", &now)?;
            return Err("Refresh stopped.".into());
        }
        Err(error) => {
            let message = error.to_string();
            catalogue::fail_sync(database, "datasaudi", "unreachable", &message, &now)?;
            return Ok(CatalogueSyncOutcome {
                source_id: "datasaudi".into(),
                status: "unreachable".into(),
                records: 0,
                message: Some(message),
            });
        }
    };
    if let Some(warning) = &raw.warning {
        catalogue::fail_sync(database, "datasaudi", "failed", warning, &now)?;
        return Ok(CatalogueSyncOutcome {
            source_id: "datasaudi".into(),
            status: "failed".into(),
            records: catalogue::list(database, Some("datasaudi"), false, 2000)?.len() as u32,
            message: Some(warning.clone()),
        });
    }
    let records = match connectors::datasaudi_catalogue::parse(&raw.bytes, &now) {
        Ok(records) => records,
        Err(error) => {
            catalogue::fail_sync(database, "datasaudi", "failed", &error, &now)?;
            return Ok(CatalogueSyncOutcome {
                source_id: "datasaudi".into(),
                status: "failed".into(),
                records: catalogue::list(database, Some("datasaudi"), false, 2000)?.len() as u32,
                message: Some(error),
            });
        }
    };
    super::reachability::record_state(
        database,
        "api.datasaudi.sa",
        super::HostState::Reachable,
        "Official metadata parsed successfully",
        &now,
        None,
    )?;
    catalogue::persist_page(
        database,
        "datasaudi",
        "cubes",
        &raw.content_hash,
        &now,
        &records,
    )?;
    let seen = records
        .iter()
        .map(|record| record.dataset_id.clone())
        .collect::<BTreeSet<_>>();
    catalogue::complete_sync(database, "datasaudi", &seen, &now)?;
    seed_prepared(database)?;
    Ok(CatalogueSyncOutcome {
        source_id: "datasaudi".into(),
        status: "ready".into(),
        records: records.len() as u32,
        message: None,
    })
}

pub fn import_catalogue_file(
    database: &Database,
    source_id: &str,
    path: &Path,
) -> Result<CatalogueSyncOutcome, String> {
    if !path.is_file() {
        return Err("The selected catalogue import is not a file".into());
    }
    let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
    if bytes.is_empty() || bytes.len() > 50 * 1024 * 1024 {
        return Err("Catalogue imports must be between 1 byte and 50 MB".into());
    }
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("The imported file name is invalid")?;
    let now = Utc::now().to_rfc3339();
    let hash = hex::encode(Sha256::digest(&bytes));
    let content_type = path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("html"))
        .then_some("text/html")
        .unwrap_or("application/json");
    database
        .with_connection(|connection| {
            connection.execute(
                "INSERT OR IGNORE INTO opendata_snapshots(
                   sha256,connector_id,url,status,content_type,byte_len,payload,retrieved_at,origin
                 ) VALUES(?1,?2,?3,NULL,?4,?5,?6,unixepoch(),'user_import')",
                params![
                    hash,
                    source_id,
                    format!("user-import://{}", file_name.replace(' ', "%20")),
                    content_type,
                    bytes.len() as i64,
                    bytes,
                ],
            )?;
            Ok(())
        })
        .map_err(|error| error.to_string())?;
    let records = match source_id {
        "datasaudi" => connectors::datasaudi_catalogue::parse(&bytes, &now)?,
        "kapsarc" => connectors::kapsarc::parse_page(&bytes, &now, false)?,
        "odp" => connectors::odp::parse_import(&bytes, &now)?,
        "gastat_pubs" => {
            let area = path
                .file_stem()
                .and_then(|name| name.to_str())
                .unwrap_or("imported-area");
            connectors::gastat_pubs::parse_area(&bytes, area, area, area, &now)?
        }
        other => return Err(format!("catalogue imports for {other} are not supported")),
    };
    catalogue::begin_sync(database, source_id, &now)?;
    catalogue::persist_page(database, source_id, file_name, &hash, &now, &records)?;
    let seen = records
        .iter()
        .map(|record| record.dataset_id.clone())
        .collect::<BTreeSet<_>>();
    catalogue::complete_sync(database, source_id, &seen, &now)?;
    Ok(CatalogueSyncOutcome {
        source_id: source_id.into(),
        status: "ready".into(),
        records: records.len() as u32,
        message: Some(format!("Imported {file_name}")),
    })
}

pub fn statuses(database: &Database) -> Result<Vec<CatalogueSourceSummary>, String> {
    database
        .with_connection(|connection| {
            let mut statement = connection.prepare(
                "SELECT id,status,COALESCE(records,0),last_attempt_at,last_success_at,message
                 FROM catalogue_sources ORDER BY id",
            )?;
            statement
                .query_map([], |row| {
                    Ok(CatalogueSourceSummary {
                        id: row.get(0)?,
                        status: row.get(1)?,
                        records: row.get::<_, i64>(2)? as u32,
                        last_attempt_at: row.get(3)?,
                        last_success_at: row.get(4)?,
                        message: row.get(5)?,
                    })
                })?
                .collect()
        })
        .map_err(|error| error.to_string())
}

fn persist_bundled(
    database: &Database,
    source_id: &str,
    page_key: &str,
    records: &[CatalogueDataset],
    now: &str,
) -> Result<(), String> {
    let payload = serde_json::to_vec(records).map_err(|error| error.to_string())?;
    let hash = hex::encode(Sha256::digest(&payload));
    database
        .with_connection(|connection| {
            connection.execute(
                "INSERT OR IGNORE INTO opendata_snapshots(
                   sha256,connector_id,url,status,content_type,byte_len,payload,retrieved_at,origin
                 ) VALUES(?1,?2,?3,NULL,'application/json',?4,?5,unixepoch(),'bundled_seed')",
                params![
                    hash,
                    source_id,
                    format!("bundled://coverage/{source_id}/{page_key}"),
                    payload.len() as i64,
                    payload,
                ],
            )?;
            Ok(())
        })
        .map_err(|error| error.to_string())?;
    database
        .with_connection(|connection| {
            connection
                .execute(
                    "INSERT OR IGNORE INTO catalogue_sources(id,status) VALUES(?1,'idle')",
                    [source_id],
                )
                .map(|_| ())
        })
        .map_err(|error| error.to_string())?;
    catalogue::persist_page(database, source_id, page_key, &hash, now, records)?;
    database.with_connection(|connection|connection.execute("UPDATE catalogue_sources SET records=(SELECT COUNT(*) FROM dataset_catalogue WHERE source_id=?1 AND removed_at IS NULL) WHERE id=?1",[source_id]).map(|_|())).map_err(|error|error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unattempted_portals_have_no_current_failure_or_device_check() {
        let database = Database::open_reference_in_memory().unwrap();
        seed_static(&database).unwrap();
        seed_static(&database).unwrap();
        let portals = statuses(&database)
            .unwrap()
            .into_iter()
            .filter(|source| matches!(source.id.as_str(), "odp" | "kapsarc"))
            .collect::<Vec<_>>();
        assert_eq!(portals.len(), 2);
        for source in portals {
            assert_eq!(source.status, "idle");
            assert!(source.message.is_none());
            assert!(source.last_attempt_at.is_none());
            assert!(source.last_success_at.is_none());
        }
        database
            .with_connection(|connection| {
                assert_eq!(
                    connection.query_row("SELECT COUNT(*) FROM fetch_log", [], |row| row
                        .get::<_, i64>(0))?,
                    0
                );
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn legacy_audit_migration_keeps_catalogue_counts_and_checkpoints() {
        let database = Database::open_reference_in_memory().unwrap();
        database.with_connection(|connection| {
            connection.execute("INSERT INTO catalogue_sources(id,status,message,records,checkpoint) VALUES('odp','unreachable','Not reachable from this network. Import an official catalogue export.',17,'archive-page-3')",[])?;
            connection.execute("INSERT INTO catalogue_sources(id,status,message,records,checkpoint) VALUES('kapsarc','blocked',?1,21,'archive-page-9')",["The portal's robots policy blocks automated API catalogue access; import a catalogue export."])?;
            Ok(())
        }).unwrap();
        seed_static(&database).unwrap();
        database.with_connection(|connection| {
            for (id,count,checkpoint) in [("odp",17,"archive-page-3"),("kapsarc",21,"archive-page-9")] {
                let state=connection.query_row("SELECT status,message,records,checkpoint,last_attempt_at FROM catalogue_sources WHERE id=?1",[id],|row|Ok((row.get::<_,String>(0)?,row.get::<_,Option<String>>(1)?,row.get::<_,i64>(2)?,row.get::<_,String>(3)?,row.get::<_,Option<String>>(4)?)))?;
                assert_eq!(state,("idle".into(),None,count,checkpoint.into(),None));
            }
            Ok(())
        }).unwrap();
    }

    #[test]
    fn genuine_attempts_and_previous_usable_copies_survive_static_seeding() {
        let database = Database::open_reference_in_memory().unwrap();
        let dataset=connectors::odp::parse_import(br#"{"id":"fixture-health","titleEn":"TEST FIXTURE Health","resources":[{"id":"fixture-csv","url":"https://open.data.gov.sa/fixture-only.csv","format":"csv"}]}"#,"2026-07-01").unwrap().remove(0);
        let payload = b"Year,Value\n2025,1.2300\n";
        let hash = hex::encode(Sha256::digest(payload));
        database.with_connection(|connection| {
            connection.execute("INSERT INTO catalogue_sources(id,status,last_attempt_at,last_success_at,message,records,checkpoint) VALUES('odp','unreachable','2026-10-06','2026-07-01','TEST FIXTURE HTTP 503',1,'retry-page-4')",[])?;
            // Even a matching legacy message must stay if an actual device
            // attempt was recorded; migration cannot reconstruct its outcome.
            connection.execute("INSERT INTO catalogue_sources(id,status,last_attempt_at,message) VALUES('kapsarc','blocked','2026-10-06',?1)",["The portal's robots policy blocks automated API catalogue access; import a catalogue export."])?;
            connection.execute("INSERT INTO opendata_snapshots(sha256,connector_id,url,status,content_type,byte_len,payload,retrieved_at,origin) VALUES(?1,'odp','https://open.data.gov.sa/fixture-only.csv',200,'text/csv',?2,?3,1,'network')",params![hash,payload.len() as i64,payload.as_slice()])?;
            Ok(())
        }).unwrap();
        catalogue::persist_page(
            &database,
            "odp",
            "fixture-page",
            &hash,
            "2026-07-01",
            std::slice::from_ref(&dataset),
        )
        .unwrap();
        super::super::profile::profile_and_store(
            &database,
            &dataset,
            "fixture-csv",
            &hash,
            super::super::readers::read("csv", payload).unwrap(),
            "2026-07-01",
        )
        .unwrap();
        let before = statuses(&database).unwrap();
        seed_static(&database).unwrap();
        seed_static(&database).unwrap();
        for prior in before
            .into_iter()
            .filter(|source| matches!(source.id.as_str(), "odp" | "kapsarc"))
        {
            let after = statuses(&database)
                .unwrap()
                .into_iter()
                .find(|source| source.id == prior.id)
                .unwrap();
            assert_eq!(
                serde_json::to_value(after).unwrap(),
                serde_json::to_value(prior).unwrap()
            );
        }
        let answer = super::super::fetch::answer(&database, &dataset.dataset_id).unwrap();
        assert!(!answer.tables.is_empty());
        let rows = super::super::browser::rows(
            &database,
            &dataset.dataset_id,
            &answer.tables[0].table_id,
            0,
            5,
        )
        .unwrap();
        assert!(rows.rows.iter().flatten().any(|value| value == "1.2300"));
        assert!(
            rows.origins
                .iter()
                .all(|origin| origin.snapshot_sha256 == hash)
        );
    }
}
