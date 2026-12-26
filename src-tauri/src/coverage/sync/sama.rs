//! A manual refresh is limited to the registered statistics category pages.
//! Reuse the government's catalogue identities. Its broader discovery job
//! owns retirement, since this subset cannot prove a report was removed.
use crate::{
    coverage::{CatalogueSyncOutcome, catalogue, connectors::sama_portal, government},
    index::database::Database,
    sources::{connector::FetchPlan, http::HttpClient},
};
use rusqlite::params;
use std::{collections::BTreeSet, time::Duration};
use tokio_util::sync::CancellationToken;

const SOURCE: &str = "sama_stat";
const CATALOGUE: &str = "gov:sama";
static RUNNING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub async fn refresh_sama(
    database: &Database,
    http: &HttpClient,
    cancel: &CancellationToken,
) -> Result<CatalogueSyncOutcome, String> {
    let _running = RUNNING
        .try_lock()
        .map_err(|_| "The statistics catalogue is already refreshing.")?;
    if crate::opendata::offline(database)? || !crate::opendata::source_enabled(database, SOURCE)? {
        return Err("Connect and enable SAMA statistical tables before refreshing.".into());
    }
    let mut seen = BTreeSet::new();
    let mut completed = 0usize;
    let mut error = None;
    for category in sama_portal::CATEGORY_IDS {
        if cancel.is_cancelled() {
            return Err("Refresh stopped.".into());
        }
        match refresh_category(database, http, category, cancel).await {
            Ok(ids) => {
                seen.extend(ids);
                completed += 1;
            }
            Err(_) if cancel.is_cancelled() => return Err("Refresh stopped.".into()),
            Err(reason) => {
                error = Some(format!(
                    "Updated {completed} of {} category pages. Category {category} could not be read. {reason}",
                    sama_portal::CATEGORY_IDS.len()
                ));
                break;
            }
        }
    }
    database.with_connection(|db| {
        db.execute(
            "UPDATE sources SET last_success_at=CASE WHEN ?2 IS NULL THEN unixepoch() ELSE last_success_at END, last_error=?2 WHERE id=?1",
            params![SOURCE,error]
        )?;
        Ok(())
    }).map_err(|e|e.to_string())?;
    Ok(CatalogueSyncOutcome {
        source_id: SOURCE.to_owned(),
        status: (if error.is_none() {
            "ready"
        } else if completed == 0 {
            "failed"
        } else {
            "partial"
        })
        .into(),
        records: seen.len() as u32,
        message: error,
    })
}

async fn refresh_category(
    database: &Database,
    http: &HttpClient,
    category: u16,
    cancel: &CancellationToken,
) -> Result<Vec<String>, String> {
    let target = sama_portal::category_url(category)?;
    let url = url::Url::parse(&target).map_err(|e| e.to_string())?;
    let raw = government::gather_public_with_refresh(database, http, SOURCE, &target, cancel, true)
        .await?;
    let now = raw.fetched_at.to_rfc3339();
    let mut records = sama_portal::parse_category(&raw.bytes, category, &now)?;
    if records.is_empty() {
        return Err(
            "No statistical listings were recognised. Previous entries were retained.".into(),
        );
    }
    for record in &mut records {
        record.source_id = CATALOGUE.to_owned();
    }
    let plan = FetchPlan {
        url,
        cache_key: target.clone(),
        headers: vec![],
        max_age: Duration::from_secs(86400),
        force_refresh: true,
        offline: false,
    };
    http.save_validated_cache(SOURCE, &plan, &raw)
        .map_err(|e| e.to_string())?;
    database.with_connection(|db|{
        db.execute("INSERT OR IGNORE INTO catalogue_sources(id,status) VALUES(?1,'idle')",[CATALOGUE])?;
        db.execute("INSERT OR IGNORE INTO opendata_snapshots(sha256,connector_id,url,status,content_type,byte_len,payload,retrieved_at,origin)
        VALUES(?1,?2,?3,200,?4,?5,?6,?7,'network')",
            params![raw.content_hash,SOURCE,raw.url,raw.content_type,raw.bytes.len() as i64,raw.bytes,raw.fetched_at.timestamp()])?;
        Ok(())
    }).map_err(|e|e.to_string())?;
    catalogue::persist_page(
        database,
        CATALOGUE,
        &target,
        &raw.content_hash,
        &now,
        &records,
    )?;
    Ok(records.into_iter().map(|item| item.dataset_id).collect())
}
