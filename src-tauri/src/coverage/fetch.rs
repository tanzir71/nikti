use std::{path::Path, time::Duration};

use chrono::{Duration as ChronoDuration, NaiveDate, Utc};
use rusqlite::params;
use sha2::{Digest, Sha256};
use tokio_util::sync::CancellationToken;

use crate::{
    coverage::{
        AccessBlock, CatalogueDataset, DatasetAccess, DatasetAnswer, DatasetFetchOutcome,
        HostState, ImportHint, ResourceOption, catalogue, lineage, profile, promotion,
        reachability, readers, search,
    },
    index::database::Database,
    sources::{connector::FetchPlan, http::HttpClient},
};

pub const MAX_RESOURCE_BYTES: usize = 50 * 1024 * 1024;

pub async fn fetch_dataset(
    database: &Database,
    http: &HttpClient,
    dataset_id: &str,
    resource_id: Option<&str>,
    offline: bool,
) -> Result<DatasetFetchOutcome, String> {
    if dataset_id.starts_with("cma_odl:") && !offline {
        let _ = super::sync::refresh_cma(database, http, false).await;
    }
    let dataset = catalogue::get(database, dataset_id)?
        .ok_or_else(|| format!("unknown catalogue dataset {dataset_id}"))?;
    if dataset.access == DatasetAccess::Paid {
        return Ok(blocked(&dataset, AccessBlock::Paid));
    }
    if let Some(resource_id) = resource_id
        && let Some(resource) = dataset
            .resources
            .iter()
            .find(|resource| resource.id == resource_id)
        && resource.format.eq_ignore_ascii_case("pdf")
    {
        return fetch_pdf_resource(database, http, &dataset, resource, offline).await;
    }
    let tabular = dataset
        .resources
        .iter()
        .filter(|resource| resource.tabular)
        .collect::<Vec<_>>();
    if tabular.is_empty() {
        if dataset.source_id == "cma_odl" {
            return Ok(blocked(&dataset, AccessBlock::Unreachable));
        }
        if let Some(resource) = dataset
            .resources
            .iter()
            .find(|resource| resource.format.eq_ignore_ascii_case("pdf"))
        {
            return fetch_pdf_resource(database, http, &dataset, resource, offline).await;
        }
        return Ok(DatasetFetchOutcome::NotTabular {
            library_document_id: None,
        });
    }
    let resource = match resource_id {
        Some(resource_id) => tabular
            .iter()
            .find(|resource| resource.id == resource_id)
            .copied()
            .ok_or_else(|| format!("dataset {dataset_id} has no tabular resource {resource_id}"))?,
        None if tabular.len() == 1 => tabular[0],
        None => {
            return Ok(DatasetFetchOutcome::NeedsChoice {
                resources: tabular
                    .iter()
                    .take(5)
                    .map(|resource| ResourceOption {
                        id: resource.id.clone(),
                        name: resource.name.clone(),
                        format: resource.format.clone(),
                        size: resource.size,
                    })
                    .collect(),
            });
        }
    };
    if resource
        .size
        .is_some_and(|size| size > MAX_RESOURCE_BYTES as u64)
    {
        return Ok(blocked(&dataset, AccessBlock::TooLarge));
    }
    if dataset.access == DatasetAccess::ImportOnly {
        return Ok(blocked(
            &dataset,
            access_block(database, &dataset, resource),
        ));
    }
    if offline {
        return Ok(blocked(&dataset, AccessBlock::Unreachable));
    }
    if let Some(block) = host_block(database, &resource.url)? {
        return Ok(blocked(&dataset, block));
    }
    let url = url::Url::parse(&resource.url).map_err(|error| error.to_string())?;
    let plan = FetchPlan {
        cache_key: resource.url.clone(),
        url: url.clone(),
        headers: Vec::new(),
        max_age: Duration::from_secs(24 * 60 * 60),
        force_refresh: true,
        offline,
    };
    let raw = match http
        .gather(
            &dataset.source_id,
            &plan,
            if dataset.source_id == "kapsarc" {
                Duration::from_secs(2)
            } else {
                Duration::from_millis(500)
            },
            &CancellationToken::new(),
        )
        .await
    {
        Ok(raw) => raw,
        Err(error) => {
            let message = error.to_string();
            let reason = classify_error(&message);
            if let Ok(url) = url::Url::parse(&resource.url) {
                if let Some(host) = url.host_str() {
                    let state = block_state(&reason);
                    let _ = reachability::record_state(
                        database,
                        host,
                        state,
                        &message,
                        &Utc::now().to_rfc3339(),
                        None,
                    );
                }
            }
            return Ok(blocked(&dataset, reason));
        }
    };
    if raw.warning.is_some() {
        return Ok(blocked(&dataset, AccessBlock::Unreachable));
    }
    if raw.bytes.len() > MAX_RESOURCE_BYTES {
        return Ok(blocked(&dataset, AccessBlock::TooLarge));
    }
    if expects_file(&resource.format) && looks_like_html(&raw.bytes, &raw.content_type) {
        if let Some(host) = url::Url::parse(&resource.url)
            .ok()
            .and_then(|url| url.host_str().map(str::to_owned))
        {
            let _ = reachability::record_state(
                database,
                &host,
                HostState::Challenge,
                "HTML returned where a data file was expected",
                &Utc::now().to_rfc3339(),
                None,
            );
        }
        return Ok(blocked(&dataset, AccessBlock::Challenge));
    }
    let result = profile_payload(
        database,
        &dataset,
        &resource.id,
        &resource.format,
        &raw.bytes,
        &raw.content_hash,
    )?;
    http.save_validated_cache(&dataset.source_id, &plan, &raw)
        .map_err(|error| error.to_string())?;
    Ok(result)
}

async fn fetch_pdf_resource(
    database: &Database,
    http: &HttpClient,
    dataset: &CatalogueDataset,
    resource: &crate::coverage::CatalogueResource,
    offline: bool,
) -> Result<DatasetFetchOutcome, String> {
    if resource.size.is_some_and(|size| size > 32 * 1024 * 1024) {
        return Ok(blocked(dataset, AccessBlock::TooLarge));
    }
    if dataset.access == DatasetAccess::ImportOnly {
        return Ok(blocked(dataset, access_block(database, dataset, resource)));
    }
    if offline {
        return Ok(blocked(dataset, AccessBlock::Unreachable));
    }
    if let Some(block) = host_block(database, &resource.url)? {
        return Ok(blocked(dataset, block));
    }
    let url = url::Url::parse(&resource.url).map_err(|error| error.to_string())?;
    let plan = FetchPlan {
        cache_key: resource.url.clone(),
        url: url.clone(),
        headers: Vec::new(),
        max_age: Duration::from_secs(24 * 60 * 60),
        force_refresh: false,
        offline,
    };
    let raw = match http
        .gather(
            &dataset.source_id,
            &plan,
            if dataset.source_id == "kapsarc" {
                Duration::from_secs(2)
            } else {
                Duration::from_millis(500)
            },
            &CancellationToken::new(),
        )
        .await
    {
        Ok(raw) => raw,
        Err(error) => {
            let message = error.to_string();
            let reason = classify_error(&message);
            if let Some(host) = url.host_str() {
                let _ = reachability::record_state(
                    database,
                    host,
                    block_state(&reason),
                    &message,
                    &Utc::now().to_rfc3339(),
                    None,
                );
            }
            return Ok(blocked(dataset, reason));
        }
    };
    if raw.bytes.len() > 32 * 1024 * 1024 {
        return Ok(blocked(dataset, AccessBlock::TooLarge));
    }
    if looks_like_html(&raw.bytes, &raw.content_type) {
        if let Some(host) = url.host_str() {
            let _ = reachability::record_state(
                database,
                host,
                HostState::Challenge,
                "HTML returned where a PDF was expected",
                &Utc::now().to_rfc3339(),
                None,
            );
        }
        return Ok(blocked(dataset, AccessBlock::Challenge));
    }
    let pages = crate::library::ingest::pdf_text(&raw.bytes)?;
    let issuer = dataset
        .publisher_name_en
        .as_deref()
        .or(dataset.publisher_name_ar.as_deref())
        .or(dataset.publisher_id.as_deref())
        .unwrap_or("Official publisher");
    let language = match (dataset.title_en.is_some(), dataset.title_ar.is_some()) {
        (true, true) => "bilingual",
        (false, true) => "ar",
        _ => "en",
    };
    let metadata = crate::library::ingest::LibraryDocument {
        logical_id: &dataset.dataset_id,
        doc_type: "dataset_bulletin",
        issuer,
        period: dataset.time_coverage.as_deref(),
        language,
        url: &resource.url,
        canonical_url: Some(&resource.url),
        version_date: dataset.updated_at.as_deref(),
    };
    let document_id =
        crate::library::ingest::persist(database, &metadata, &raw.content_hash, &pages)?;
    Ok(DatasetFetchOutcome::NotTabular {
        library_document_id: Some(document_id),
    })
}

pub fn import_dataset_file(
    database: &Database,
    dataset_id: &str,
    resource_id: Option<&str>,
    path: &Path,
) -> Result<DatasetFetchOutcome, String> {
    if !path.is_file() {
        return Err("The selected dataset import is not a file".into());
    }
    let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
    if bytes.is_empty() || bytes.len() > MAX_RESOURCE_BYTES {
        return Err("Imported datasets must be between 1 byte and 50 MB".into());
    }
    let dataset = catalogue::get(database, dataset_id)?
        .ok_or_else(|| format!("unknown catalogue dataset {dataset_id}"))?;
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("The imported file name is invalid")?;
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let sha256 = hex::encode(Sha256::digest(&bytes));
    if extension == "pdf" {
        let pages = crate::library::ingest::pdf_text(&bytes)?;
        let import_url = format!("user-import://{}", file_name.replace(' ', "%20"));
        let issuer = dataset
            .publisher_name_en
            .as_deref()
            .or(dataset.publisher_name_ar.as_deref())
            .or(dataset.publisher_id.as_deref())
            .unwrap_or("Official publisher");
        let metadata = crate::library::ingest::LibraryDocument {
            logical_id: &dataset.dataset_id,
            doc_type: "dataset_bulletin",
            issuer,
            period: dataset.time_coverage.as_deref(),
            language: if dataset.title_ar.is_some() {
                "bilingual"
            } else {
                "en"
            },
            url: &import_url,
            canonical_url: dataset
                .resources
                .first()
                .map(|resource| resource.url.as_str()),
            version_date: dataset.updated_at.as_deref(),
        };
        let document_id = crate::library::ingest::persist(database, &metadata, &sha256, &pages)?;
        return Ok(DatasetFetchOutcome::NotTabular {
            library_document_id: Some(document_id),
        });
    }
    let resource =
        resource_id.and_then(|id| dataset.resources.iter().find(|resource| resource.id == id));
    let format = if extension.is_empty() {
        resource.map_or("", |resource| resource.format.as_str())
    } else {
        extension.as_str()
    };
    let resource_id = resource_id
        .map(str::to_owned)
        .or_else(|| resource.map(|resource| resource.id.clone()))
        .unwrap_or_else(|| format!("import:{file_name}"));
    database
        .with_connection(|connection| {
            connection.execute(
                "INSERT OR IGNORE INTO opendata_snapshots(
                   sha256,connector_id,url,status,content_type,byte_len,payload,retrieved_at,origin
                 ) VALUES(?1,?2,?3,NULL,?4,?5,?6,unixepoch(),'user_import')",
                params![
                    sha256,
                    dataset.source_id,
                    format!("user-import://{}", file_name.replace(' ', "%20")),
                    content_type(format),
                    bytes.len() as i64,
                    bytes,
                ],
            )?;
            Ok(())
        })
        .map_err(|error| error.to_string())?;
    profile_payload(database, &dataset, &resource_id, format, &bytes, &sha256)
}

pub fn answer(database: &Database, dataset_id: &str) -> Result<DatasetAnswer, String> {
    let dataset = catalogue::get(database, dataset_id)?
        .ok_or_else(|| format!("unknown catalogue dataset {dataset_id}"))?;
    let imported = database
        .with_connection(|connection| {
            connection.query_row(
                "SELECT EXISTS(
                       SELECT 1 FROM dataset_tables table_row
                       JOIN opendata_snapshots snapshot ON snapshot.sha256=table_row.snapshot_sha256
                       WHERE table_row.dataset_id=?1 AND snapshot.origin='user_import'
                     ) OR EXISTS(
                       SELECT 1 FROM pack_current p JOIN pack_series s ON s.series_id=p.series_id
                       JOIN opendata_snapshots snapshot ON snapshot.sha256=p.snapshot_sha256
                       WHERE snapshot.origin='user_import' AND
                       ((?2='nsdp' AND s.source_id='nsdp_sdmx' AND s.series_id=?3) OR
                        (?2='datasaudi' AND s.source_id='datasaudi' AND substr(s.series_id,1,length('datasaudi:' || ?3 || ':'))='datasaudi:' || ?3 || ':'))
                     )",
                params![dataset_id,dataset.source_id,dataset.native_id],
                |row| row.get::<_, bool>(0),
            )
        })
        .map_err(|error| error.to_string())?;
    let mut tables = profile::summaries(database, dataset_id)?;
    tables.retain(|table| table.n_rows > 0);
    // Downloaded/imported sheets and current prepared series are independent
    // usable copies. An older workbook must not hide refreshed observations.
    for prepared in super::browser::prepared_tables(database, &dataset)? {
        if !tables
            .iter()
            .any(|table| table.table_id == prepared.table_id)
        {
            tables.push(prepared);
        }
    }
    let pack_stale = if dataset.source_id == "nsdp" || dataset.source_id == "datasaudi" {
        let source = if dataset.source_id == "nsdp" {
            "nsdp_sdmx"
        } else {
            "datasaudi"
        };
        crate::opendata::packs::store::statuses(database)?
            .into_iter()
            .find(|pack| pack.id == source)
            .is_some_and(|pack| pack.status != crate::opendata::packs::PackSourceStatus::Ready)
    } else {
        false
    };
    Ok(DatasetAnswer {
        publisher_chain: search::publisher_chain(&dataset),
        tables,
        stale: stale(&dataset) || pack_stale,
        imported,
        export_allowed: dataset.licence_class.allows_export(),
        also_published_by: lineage::confirmed_for(database, dataset_id)?,
        dataset,
    })
}

pub fn pin(database: &Database, dataset_id: &str) -> Result<(), String> {
    if catalogue::get(database, dataset_id)?.is_none() {
        return Err(format!("unknown catalogue dataset {dataset_id}"));
    }
    database
        .with_connection(|connection| {
            connection.execute(
                "INSERT OR IGNORE INTO pinned_datasets(dataset_id,pinned_at) VALUES(?1,?2)",
                params![dataset_id, Utc::now().to_rfc3339()],
            )?;
            Ok(())
        })
        .map_err(|error| error.to_string())
}

pub fn export_appendix(database: &Database, dataset_id: &str, path: &Path) -> Result<(), String> {
    let answer = answer(database, dataset_id)?;
    if !answer.export_allowed {
        return Err("This dataset's licence does not allow document or appendix export".into());
    }
    if path.extension().and_then(|value| value.to_str()) != Some("json") {
        return Err("Dataset appendices must be saved as a .json file".into());
    }
    let bytes = serde_json::to_vec_pretty(&answer).map_err(|error| error.to_string())?;
    std::fs::write(path, bytes).map_err(|error| error.to_string())
}

pub async fn refresh_pinned(
    database: &Database,
    http: &HttpClient,
    offline: bool,
) -> Result<usize, String> {
    let ids = database
        .with_connection(|connection| {
            let mut statement = connection
                .prepare("SELECT dataset_id FROM pinned_datasets ORDER BY pinned_at,dataset_id")?;
            statement
                .query_map([], |row| row.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|error| error.to_string())?;
    let mut refreshed = 0usize;
    for dataset_id in ids {
        let result = fetch_dataset(database, http, &dataset_id, None, offline).await;
        let now = Utc::now().to_rfc3339();
        let error = match &result {
            Ok(DatasetFetchOutcome::Ready { .. } | DatasetFetchOutcome::NotTabular { .. }) => {
                refreshed += 1;
                None
            }
            Ok(DatasetFetchOutcome::Blocked { reason, .. }) => Some(format!("{reason:?}")),
            Ok(DatasetFetchOutcome::NeedsChoice { .. }) => {
                Some("resource choice required".to_owned())
            }
            Err(error) => Some(error.clone()),
        };
        database
            .with_connection(|connection| {
                connection.execute(
                    "UPDATE pinned_datasets SET last_refresh_at=?2,last_error=?3 WHERE dataset_id=?1",
                    params![dataset_id, now, error],
                )?;
                Ok(())
            })
            .map_err(|error| error.to_string())?;
    }
    Ok(refreshed)
}

fn profile_payload(
    database: &Database,
    dataset: &CatalogueDataset,
    resource_id: &str,
    format: &str,
    bytes: &[u8],
    snapshot_sha256: &str,
) -> Result<DatasetFetchOutcome, String> {
    let read = readers::read(format, bytes)?;
    if !read.tables.iter().any(|table| {
        table
            .rows
            .iter()
            .skip(1)
            .any(|row| row.iter().any(|cell| !cell.trim().is_empty()))
    }) {
        return Err("The resource contained no data rows. Any stored copy is unchanged.".into());
    }
    let outcome = profile::profile_and_store(
        database,
        dataset,
        resource_id,
        snapshot_sha256,
        read,
        &Utc::now().to_rfc3339(),
    )?;
    promotion::record_fetch(database, &dataset.dataset_id)?;
    Ok(DatasetFetchOutcome::Ready {
        table_ids: outcome
            .tables
            .into_iter()
            .map(|table| table.table_id)
            .collect(),
        series: outcome.series_ids,
    })
}

fn access_block(
    database: &Database,
    dataset: &CatalogueDataset,
    resource: &crate::coverage::CatalogueResource,
) -> AccessBlock {
    host_block(database, &resource.url)
        .ok()
        .flatten()
        .or_else(|| {
            crate::coverage::register::entries()
                .iter()
                .find(|entry| entry.id == dataset.source_id)
                .and_then(|entry| state_block(entry.observed.state))
        })
        .unwrap_or(AccessBlock::Unreachable)
}

fn host_block(database: &Database, resource_url: &str) -> Result<Option<AccessBlock>, String> {
    let Some(host) = url::Url::parse(resource_url)
        .ok()
        .and_then(|url| url.host_str().map(str::to_owned))
    else {
        return Ok(Some(AccessBlock::Unreachable));
    };
    Ok(reachability::get(database, &host)?.and_then(|row| state_block(row.state)))
}

fn state_block(state: HostState) -> Option<AccessBlock> {
    match state {
        HostState::Reachable | HostState::Unknown => None,
        HostState::GeoFenced => Some(AccessBlock::GeoFenced),
        HostState::Challenge => Some(AccessBlock::Challenge),
        HostState::Waf403 => Some(AccessBlock::Waf403),
        HostState::RobotsBlocked => Some(AccessBlock::RobotsBlocked),
        HostState::RateLimited => Some(AccessBlock::RateLimited),
        HostState::DnsFail | HostState::TlsFail => Some(AccessBlock::Unreachable),
    }
}

fn classify_error(error: &str) -> AccessBlock {
    let lower = error.to_lowercase();
    if lower.contains("429") || lower.contains("rate") {
        AccessBlock::RateLimited
    } else if lower.contains("403") || lower.contains("access denied") {
        AccessBlock::Waf403
    } else if lower.contains("too large") || lower.contains("bounded cache size") {
        AccessBlock::TooLarge
    } else {
        AccessBlock::Unreachable
    }
}

fn block_state(block: &AccessBlock) -> HostState {
    match block {
        AccessBlock::GeoFenced => HostState::GeoFenced,
        AccessBlock::Challenge => HostState::Challenge,
        AccessBlock::Waf403 => HostState::Waf403,
        AccessBlock::RobotsBlocked => HostState::RobotsBlocked,
        AccessBlock::RateLimited => HostState::RateLimited,
        _ => HostState::Unknown,
    }
}

fn blocked(dataset: &CatalogueDataset, reason: AccessBlock) -> DatasetFetchOutcome {
    let official_url = dataset
        .resources
        .iter()
        .find(|resource| resource.format == "page")
        .or_else(|| dataset.resources.first())
        .map(|resource| resource.url.clone());
    let accepted_formats = dataset
        .resources
        .iter()
        .filter(|resource| resource.tabular)
        .map(|resource| resource.format.to_lowercase())
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    let message = match reason {
        AccessBlock::GeoFenced => {
            "This site didn't respond from your network. It may only answer from inside Saudi Arabia."
        }
        AccessBlock::Challenge | AccessBlock::Waf403 => {
            "This site blocks automated downloads. Open the official page, download the file, then import it here."
        }
        AccessBlock::RobotsBlocked => {
            "This site asks automated tools not to read this section. You can import an official file."
        }
        AccessBlock::RateLimited => {
            "The official site is busy. Try again later or import a downloaded file."
        }
        AccessBlock::LicenceRestricted => {
            "The dataset can be viewed, but its licence prevents this operation."
        }
        AccessBlock::Paid => "This dataset is available by subscription.",
        AccessBlock::TooLarge => {
            "This resource is too large to preview safely. Open the official page instead."
        }
        AccessBlock::Unreachable => {
            "The official resource is not reachable. You can import a downloaded file."
        }
    };
    DatasetFetchOutcome::Blocked {
        reason,
        import_hint: ImportHint {
            official_url,
            accepted_formats,
            message: message.into(),
        },
    }
}

fn expects_file(format: &str) -> bool {
    !matches!(format.to_lowercase().as_str(), "page" | "html")
}

fn looks_like_html(bytes: &[u8], content_type: &str) -> bool {
    content_type.to_lowercase().contains("text/html")
        || std::str::from_utf8(bytes.get(..bytes.len().min(512)).unwrap_or(bytes)).is_ok_and(
            |value| {
                let lower = value.trim_start().to_lowercase();
                lower.starts_with("<!doctype html") || lower.starts_with("<html")
            },
        )
}

fn content_type(format: &str) -> &'static str {
    match format.to_lowercase().as_str() {
        "csv" | "tsv" | "txt" => "text/csv",
        "json" => "application/json",
        "xml" | "sdmx" | "sdmx-xml" => "application/xml",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "xls" => "application/vnd.ms-excel",
        _ => "application/octet-stream",
    }
}

fn stale(dataset: &CatalogueDataset) -> bool {
    let Some(updated) = dataset.updated_at.as_deref() else {
        return false;
    };
    let Ok(updated) = NaiveDate::parse_from_str(updated.get(..10).unwrap_or(updated), "%Y-%m-%d")
    else {
        return false;
    };
    let days = match dataset.frequency.as_str() {
        "daily" => 2,
        "weekly" => 14,
        "monthly" => 62,
        "quarterly" => 186,
        "yearly" => 730,
        _ => return false,
    };
    updated < Utc::now().date_naive() - ChronoDuration::days(days)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coverage::{CatalogueResource, CoverageLevel, LicenceClass};

    #[test]
    fn restricted_licences_are_viewable_but_never_exportable() {
        let mut dataset = fixture_dataset();
        dataset.licence_class = LicenceClass::NonCommercial;
        let database = Database::open_reference_in_memory().unwrap();
        database.with_connection(|connection| connection.execute(
            "INSERT INTO opendata_snapshots(sha256,connector_id,url,status,content_type,byte_len,payload,retrieved_at,origin)
             VALUES('catalogue','kapsarc','user-import://catalogue',NULL,'application/json',2,x'7B7D',1,'user_import')", [],
        )).unwrap();
        catalogue::begin_sync(&database, "kapsarc", "2026-10-05").unwrap();
        catalogue::persist_page(
            &database,
            "kapsarc",
            "fixture",
            "catalogue",
            "2026-10-05",
            &[dataset],
        )
        .unwrap();
        let answer = answer(&database, "kapsarc:test").unwrap();
        assert!(!answer.export_allowed);
        let directory = tempfile::tempdir().unwrap();
        assert!(
            export_appendix(
                &database,
                "kapsarc:test",
                &directory.path().join("appendix.json")
            )
            .is_err()
        );
        pin(&database, "kapsarc:test").unwrap();
        let pinned = database
            .with_connection(|connection| {
                connection.query_row(
                    "SELECT count(*) FROM pinned_datasets WHERE dataset_id='kapsarc:test'",
                    [],
                    |row| row.get::<_, i64>(0),
                )
            })
            .unwrap();
        assert_eq!(pinned, 1);
    }

    fn fixture_dataset() -> CatalogueDataset {
        CatalogueDataset {
            dataset_id: "kapsarc:test".into(),
            source_id: "kapsarc".into(),
            native_id: "test".into(),
            publisher_id: Some("sama".into()),
            publisher_name_en: Some("SAMA".into()),
            publisher_name_ar: None,
            title_en: Some("Test".into()),
            title_ar: None,
            description_en: None,
            description_ar: None,
            categories: Vec::new(),
            tags: Vec::new(),
            frequency: "monthly".into(),
            time_coverage: None,
            updated_at: None,
            resources: vec![CatalogueResource {
                id: "csv".into(),
                name: "CSV".into(),
                format: "csv".into(),
                url: "https://datasource.kapsarc.org/test.csv".into(),
                size: None,
                tabular: true,
            }],
            licence: Some("CC BY-NC-ND".into()),
            licence_class: LicenceClass::NonCommercial,
            access: DatasetAccess::ImportOnly,
            level: CoverageLevel::L1,
            first_seen_at: "2026-10-05".into(),
            last_seen_at: "2026-10-05".into(),
            removed_at: None,
        }
    }
}
