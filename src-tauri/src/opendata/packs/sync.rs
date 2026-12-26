use std::{collections::BTreeMap, str::FromStr, time::Duration};

use chrono::Utc;
use rusqlite::params;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};
use tokio_util::sync::CancellationToken;
use ts_rs::TS;

use crate::{
    index::database::Database,
    opendata::connectors::saudi::{challenge, datasaudi, gov_docs, nsdp, register_html, robots},
    sources::{connector::FetchPlan, http::HttpClient},
};

use super::{
    manifest::{self, SourceTier},
    readiness, reconcile,
    store::{self, PackSourceStatus},
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PackSyncOutcome {
    pub source_id: String,
    pub status: PackSourceStatus,
    pub files_or_queries: u32,
    pub observations_added: u32,
    pub revisions: u32,
    pub failures: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PackSyncSummary {
    pub outcomes: Vec<PackSyncOutcome>,
    pub completed_at: i64,
}

pub async fn refresh(
    app: Option<&AppHandle>,
    database: &Database,
    http: &HttpClient,
    source_id: Option<&str>,
    force_refresh: bool,
    cancel: &CancellationToken,
) -> Result<PackSyncSummary, String> {
    let mut outcomes = Vec::new();
    if source_id.is_none() || source_id == Some("p0") || source_id == Some("nsdp_sdmx") {
        outcomes.push(sync_nsdp(database, http, force_refresh, cancel).await);
    }
    if !cancel.is_cancelled()
        && (source_id.is_none() || source_id == Some("p0") || source_id == Some("datasaudi"))
    {
        outcomes.push(sync_datasaudi(database, http, force_refresh, cancel).await);
    }
    if !cancel.is_cancelled() && (source_id.is_none() || source_id == Some("saudi_registers")) {
        outcomes.push(sync_registers(database, http, force_refresh, cancel).await);
    }
    if !cancel.is_cancelled() && (source_id.is_none() || source_id == Some("saudi_documents")) {
        outcomes.push(sync_documents(database, http, force_refresh, cancel).await);
    }
    derive_all(database)?;
    reconcile_all(database)?;
    readiness::recompute(database)?;
    crate::coverage::sync::seed_prepared(database)?;
    let summary = PackSyncSummary {
        outcomes,
        completed_at: Utc::now().timestamp(),
    };
    if let Some(app) = app {
        let _ = app.emit("pack-updated", &summary);
    }
    Ok(summary)
}

async fn sync_registers(
    database: &Database,
    http: &HttpClient,
    force_refresh: bool,
    cancel: &CancellationToken,
) -> PackSyncOutcome {
    let manifest = match manifest::registers() {
        Ok(value) => value,
        Err(error) => return failed_outcome("saudi_registers", PackSourceStatus::Drifted, error),
    };
    let source = "saudi_registers";
    let _ = store::mark_source(
        database,
        source,
        &manifest.manifest_version,
        SourceTier::A,
        PackSourceStatus::Syncing,
        None,
        None,
    );
    let mut successes = 0usize;
    let mut inserted = 0usize;
    let mut failures = Vec::new();
    for registry in &manifest.registries {
        if registry.import_only {
            continue;
        }
        if cancel.is_cancelled() {
            failures.push("Sync cancelled".into());
            break;
        }
        let Ok(url) = url::Url::parse(&registry.url) else {
            failures.push(format!("{} has an invalid URL", registry.id));
            continue;
        };
        if let Some(error) =
            explicit_robots_denial(http, source, &registry.url, vec![url.clone()], cancel).await
        {
            failures.push(format!("{}: {error}", registry.id));
            continue;
        }
        let plan = FetchPlan {
            cache_key: url.as_str().into(),
            url,
            headers: Vec::new(),
            max_age: Duration::from_secs(6 * 60 * 60),
            force_refresh,
            offline: false,
        };
        let raw = match http
            .gather(source, &plan, Duration::from_millis(1000), cancel)
            .await
        {
            Ok(value) => value,
            Err(error) => {
                failures.push(format!("{}: {error}", registry.id));
                continue;
            }
        };
        let parsed = if registry.parser == "table" {
            register_html::parse_table(&raw.bytes)
        } else {
            register_html::parse_list(
                &raw.bytes,
                registry.category.as_deref().unwrap_or("licensed entity"),
            )
        };
        match parsed.and_then(|entries| {
            register_html::persist(database, &registry.id, &raw.content_hash, &entries)
        }) {
            Ok(count) => {
                successes += 1;
                inserted += count
            }
            Err(error) => failures.push(format!("{}: {error}", registry.id)),
        }
    }
    let status = finish_source(
        database,
        source,
        &manifest.manifest_version,
        SourceTier::A,
        successes,
        &failures,
        cancel.is_cancelled(),
    );
    PackSyncOutcome {
        source_id: source.into(),
        status,
        files_or_queries: successes as u32,
        observations_added: inserted as u32,
        revisions: 0,
        failures,
    }
}

async fn sync_documents(
    database: &Database,
    http: &HttpClient,
    force_refresh: bool,
    cancel: &CancellationToken,
) -> PackSyncOutcome {
    let manifest = match manifest::documents() {
        Ok(value) => value,
        Err(error) => return failed_outcome("saudi_documents", PackSourceStatus::Drifted, error),
    };
    let source = "saudi_documents";
    let _ = store::mark_source(
        database,
        source,
        &manifest.manifest_version,
        SourceTier::A,
        PackSourceStatus::Syncing,
        None,
        None,
    );
    let mut discovered = Vec::<gov_docs::GovernmentDocumentLink>::new();
    let mut failures = Vec::new();
    for listing in &manifest.listings {
        if cancel.is_cancelled() {
            break;
        }
        let Ok(url) = url::Url::parse(listing) else {
            failures.push(format!("invalid document listing {listing}"));
            continue;
        };
        if let Some(error) =
            explicit_robots_denial(http, source, listing, vec![url.clone()], cancel).await
        {
            failures.push(error);
            continue;
        }
        let plan = FetchPlan {
            cache_key: url.as_str().into(),
            url,
            headers: Vec::new(),
            max_age: Duration::from_secs(24 * 60 * 60),
            force_refresh,
            offline: false,
        };
        match http
            .gather(source, &plan, Duration::from_millis(1000), cancel)
            .await
            .and_then(|raw| {
                gov_docs::discover(listing, &raw.bytes)
                    .map_err(crate::sources::connector::ConnectorError::ShapeDrift)
            }) {
            Ok(mut links) => {
                links.sort_by(|left, right| {
                    right
                        .period
                        .cmp(&left.period)
                        .then_with(|| right.url.cmp(&left.url))
                });
                discovered.extend(links.into_iter().take(1));
            }
            Err(error) => failures.push(format!("{listing}: {error}")),
        }
    }
    for pinned in manifest.pinned.iter().filter(|item| !item.import_only) {
        discovered.push(gov_docs::GovernmentDocumentLink {
            url: pinned.url.clone(),
            title: pinned.title_en.clone(),
            doc_type: if pinned.id.contains("companies_law") {
                "law".into()
            } else {
                "regulation".into()
            },
            period: None,
            language: pinned.language.clone(),
        });
    }
    discovered.sort_by(|left, right| left.url.cmp(&right.url));
    discovered.dedup_by(|left, right| left.url == right.url);
    let mut successes = 0usize;
    let mut passages = 0usize;
    for link in discovered.into_iter().take(8) {
        if cancel.is_cancelled() {
            break;
        }
        let Ok(url) = url::Url::parse(&link.url) else {
            failures.push(format!("invalid document URL {}", link.url));
            continue;
        };
        if let Some(error) =
            explicit_robots_denial(http, source, &link.url, vec![url.clone()], cancel).await
        {
            failures.push(format!("{}: {error}", link.title));
            continue;
        }
        let plan = FetchPlan {
            cache_key: url.as_str().into(),
            url,
            headers: Vec::new(),
            max_age: Duration::from_secs(24 * 60 * 60),
            force_refresh,
            offline: false,
        };
        let raw = match http
            .gather(source, &plan, Duration::from_millis(1000), cancel)
            .await
        {
            Ok(value) => value,
            Err(error) => {
                failures.push(format!("{}: {error}", link.title));
                continue;
            }
        };
        if let Some(blocked) = challenge::detect(&raw.content_type, &raw.bytes, true) {
            failures.push(format!("{} returned {blocked:?}", link.title));
            continue;
        }
        let pages = match crate::library::ingest::pdf_text(&raw.bytes) {
            Ok(value) => value,
            Err(error) => {
                failures.push(format!("{}: {error}", link.title));
                continue;
            }
        };
        let logical_id =
            uuid::Uuid::new_v5(&uuid::Uuid::NAMESPACE_URL, link.url.as_bytes()).to_string();
        let pinned = manifest.pinned.iter().find(|item| item.url == link.url);
        let issuer = pinned.map_or_else(
            || {
                if link.url.contains("mof.gov.sa") {
                    "Ministry of Finance"
                } else {
                    "Saudi government"
                }
            },
            |item| item.issuer.as_str(),
        );
        let metadata = crate::library::ingest::LibraryDocument {
            logical_id: &logical_id,
            doc_type: &link.doc_type,
            issuer,
            period: link.period.as_deref(),
            language: &link.language,
            url: &link.url,
            canonical_url: pinned.and_then(|item| item.canonical_url.as_deref()),
            version_date: pinned
                .and_then(|item| item.version_date.as_deref())
                .or(link.period.as_deref()),
        };
        match crate::library::ingest::persist(database, &metadata, &raw.content_hash, &pages) {
            Ok(_) => {
                successes += 1;
                passages += pages.len()
            }
            Err(error) => failures.push(format!("{}: {error}", link.title)),
        }
    }
    let status = finish_source(
        database,
        source,
        &manifest.manifest_version,
        SourceTier::A,
        successes,
        &failures,
        cancel.is_cancelled(),
    );
    PackSyncOutcome {
        source_id: source.into(),
        status,
        files_or_queries: successes as u32,
        observations_added: passages as u32,
        revisions: 0,
        failures,
    }
}

pub fn needs_launch_refresh(database: &Database) -> bool {
    database
        .with_connection(|connection| {
            connection.query_row(
                "SELECT COUNT(*) < 2 FROM pack_sources
         WHERE id IN ('nsdp_sdmx','datasaudi')
           AND status IN ('ready','stale')
           AND last_success_at>=?1",
                [Utc::now().timestamp() - 24 * 60 * 60],
                |row| row.get::<_, bool>(0),
            )
        })
        .unwrap_or(true)
}

pub fn rebuild(database: &Database) -> Result<(), String> {
    derive_all(database)?;
    reconcile_all(database)?;
    readiness::recompute(database)
}

async fn sync_nsdp(
    database: &Database,
    http: &HttpClient,
    force_refresh: bool,
    cancel: &CancellationToken,
) -> PackSyncOutcome {
    let manifest = match manifest::nsdp() {
        Ok(manifest) => manifest,
        Err(error) => return failed_outcome("nsdp_sdmx", PackSourceStatus::Drifted, error),
    };
    if let Some(error) = explicit_robots_denial(
        http,
        &manifest.id,
        &manifest.base_url,
        manifest
            .files
            .iter()
            .filter_map(|file| nsdp_url(&manifest.base_url, &file.name).ok())
            .collect(),
        cancel,
    )
    .await
    {
        let _ = store::mark_source(
            database,
            &manifest.id,
            &manifest.manifest_version,
            manifest.tier,
            PackSourceStatus::Disabled,
            None,
            Some(&error),
        );
        return failed_outcome(&manifest.id, PackSourceStatus::Disabled, error);
    }
    let _ = store::mark_source(
        database,
        &manifest.id,
        &manifest.manifest_version,
        manifest.tier,
        PackSourceStatus::Syncing,
        None,
        None,
    );
    let mut observations_added = 0usize;
    let mut revisions = 0usize;
    let mut successes = 0usize;
    let mut failures = Vec::new();
    for file in &manifest.files {
        if cancel.is_cancelled() {
            failures.push("Sync cancelled".into());
            break;
        }
        let url = match nsdp_url(&manifest.base_url, &file.name) {
            Ok(url) => url,
            Err(error) => {
                failures.push(format!("{}: {error}", file.name));
                continue;
            }
        };
        let plan = FetchPlan {
            cache_key: url.as_str().to_owned(),
            url,
            headers: Vec::new(),
            max_age: Duration::from_secs(6 * 60 * 60),
            force_refresh,
            offline: false,
        };
        let raw = match http
            .gather(
                &manifest.id,
                &plan,
                Duration::from_millis(manifest.http.min_spacing_ms),
                cancel,
            )
            .await
        {
            Ok(raw) => raw,
            Err(error) => {
                failures.push(format!("{}: {error}", file.name));
                continue;
            }
        };
        if let Some(warning) = &raw.warning {
            failures.push(format!("{}: {warning}", file.name));
            continue;
        }
        match nsdp::parse(
            &raw.bytes,
            &raw.content_hash,
            file,
            &manifest.cadence,
            &manifest.grace,
        )
        .and_then(|parsed| {
            store::persist(
                database,
                &manifest.id,
                &manifest.manifest_version,
                manifest.tier,
                parsed.publisher_as_of.as_deref(),
                &parsed.series,
                &parsed.observations,
            )
        }) {
            Ok((inserted, revised)) => {
                successes += 1;
                observations_added += inserted;
                revisions += revised;
            }
            Err(error) => failures.push(format!("{}: {error}", file.name)),
        }
    }
    let status = finish_source(
        database,
        &manifest.id,
        &manifest.manifest_version,
        manifest.tier,
        successes,
        &failures,
        cancel.is_cancelled(),
    );
    PackSyncOutcome {
        source_id: manifest.id,
        status,
        files_or_queries: successes as u32,
        observations_added: observations_added as u32,
        revisions: revisions as u32,
        failures,
    }
}

async fn sync_datasaudi(
    database: &Database,
    http: &HttpClient,
    force_refresh: bool,
    cancel: &CancellationToken,
) -> PackSyncOutcome {
    let manifest = match manifest::datasaudi() {
        Ok(manifest) => manifest,
        Err(error) => return failed_outcome("datasaudi", PackSourceStatus::Drifted, error),
    };
    if let Some(error) = explicit_robots_denial(
        http,
        &manifest.id,
        &manifest.base_url,
        manifest
            .queries
            .iter()
            .filter_map(|query| datasaudi::query_url(&manifest, query).ok())
            .collect(),
        cancel,
    )
    .await
    {
        let _ = store::mark_source(
            database,
            &manifest.id,
            &manifest.manifest_version,
            manifest.tier,
            PackSourceStatus::Disabled,
            None,
            Some(&error),
        );
        return failed_outcome(&manifest.id, PackSourceStatus::Disabled, error);
    }
    let _ = store::mark_source(
        database,
        &manifest.id,
        &manifest.manifest_version,
        manifest.tier,
        PackSourceStatus::Syncing,
        None,
        None,
    );
    let mut observations_added = 0usize;
    let mut revisions = 0usize;
    let mut successes = 0usize;
    let mut failures = Vec::new();
    for query in &manifest.queries {
        if cancel.is_cancelled() {
            failures.push("Sync cancelled".into());
            break;
        }
        let url = match datasaudi::query_url(&manifest, query) {
            Ok(url) => url,
            Err(error) => {
                failures.push(format!("{}: {error}", query.cube));
                continue;
            }
        };
        let plan = FetchPlan {
            cache_key: url.as_str().to_owned(),
            url,
            headers: Vec::new(),
            max_age: Duration::from_secs(6 * 60 * 60),
            force_refresh,
            offline: false,
        };
        let raw = match http
            .gather(
                &manifest.id,
                &plan,
                Duration::from_millis(manifest.http.min_spacing_ms),
                cancel,
            )
            .await
        {
            Ok(raw) => raw,
            Err(error) => {
                failures.push(format!("{}: {error}", query.cube));
                continue;
            }
        };
        if let Some(warning) = &raw.warning {
            failures.push(format!("{}: {warning}", query.cube));
            continue;
        }
        match datasaudi::parse(&raw.bytes, &raw.content_hash, &manifest, query).and_then(|parsed| {
            store::persist(
                database,
                &manifest.id,
                &manifest.manifest_version,
                manifest.tier,
                parsed.publisher_as_of.as_deref(),
                &parsed.series,
                &parsed.observations,
            )
        }) {
            Ok((inserted, revised)) => {
                successes += 1;
                observations_added += inserted;
                revisions += revised;
            }
            Err(error) => failures.push(format!("{}: {error}", query.cube)),
        }
    }
    let status = finish_source(
        database,
        &manifest.id,
        &manifest.manifest_version,
        manifest.tier,
        successes,
        &failures,
        cancel.is_cancelled(),
    );
    PackSyncOutcome {
        source_id: manifest.id,
        status,
        files_or_queries: successes as u32,
        observations_added: observations_added as u32,
        revisions: revisions as u32,
        failures,
    }
}

async fn explicit_robots_denial(
    http: &HttpClient,
    source_id: &str,
    base_url: &str,
    urls: Vec<url::Url>,
    cancel: &CancellationToken,
) -> Option<String> {
    let mut robots_url = url::Url::parse(base_url).ok()?;
    robots_url.set_path("/robots.txt");
    robots_url.set_query(None);
    let plan = FetchPlan {
        cache_key: robots_url.as_str().to_owned(),
        url: robots_url,
        headers: Vec::new(),
        max_age: Duration::from_secs(24 * 60 * 60),
        force_refresh: false,
        offline: false,
    };
    let raw = http
        .gather(source_id, &plan, Duration::from_millis(250), cancel)
        .await
        .ok()?;
    let body = String::from_utf8(raw.bytes).ok()?;
    urls.into_iter().find_map(|url| {
        (!robots::path_allowed(&body, url.path())).then(|| {
            format!("robots.txt disallows {}; this source is disabled until the manifest or host policy changes", url.path())
        })
    })
}

fn nsdp_url(base: &str, file: &str) -> Result<url::Url, String> {
    let mut url = url::Url::parse(base).map_err(|error| error.to_string())?;
    url.path_segments_mut()
        .map_err(|_| "NSDP base URL cannot be a base".to_owned())?
        .push(file);
    Ok(url)
}

fn outcome_status(successes: usize, failures: &[String]) -> PackSourceStatus {
    if successes > 0 && !failures.is_empty() {
        PackSourceStatus::Stale
    } else if successes > 0 {
        PackSourceStatus::Ready
    } else if failures
        .iter()
        .any(|failure| failure.to_ascii_lowercase().contains("challenge"))
    {
        PackSourceStatus::Blocked
    } else {
        PackSourceStatus::Unreachable
    }
}

fn finish_source(
    database: &Database,
    id: &str,
    version: &str,
    tier: SourceTier,
    successes: usize,
    failures: &[String],
    stopped: bool,
) -> PackSourceStatus {
    let (status, message) = if stopped {
        (
            PackSourceStatus::Stale,
            Some("Refresh stopped. Saved items remain available.".to_owned()),
        )
    } else {
        (outcome_status(successes, failures), (!failures.is_empty()).then(|| {
            format!("{} item(s) could not be refreshed. Previous data for those items is still available.", failures.len())
        }))
    };
    let _ = store::mark_source(
        database,
        id,
        version,
        tier,
        status,
        None,
        message.as_deref(),
    );
    status
}

fn failed_outcome(source_id: &str, status: PackSourceStatus, error: String) -> PackSyncOutcome {
    PackSyncOutcome {
        source_id: source_id.into(),
        status,
        files_or_queries: 0,
        observations_added: 0,
        revisions: 0,
        failures: vec![error],
    }
}

fn derive_all(database: &Database) -> Result<(), String> {
    let epoch = Utc::now().timestamp();
    let series = database.with_connection(|connection| {
        let mut statement = connection.prepare("SELECT series_id,value_kind FROM pack_series WHERE value_kind IN ('index','amount') ORDER BY series_id")?;
        statement.query_map([], |row| Ok((row.get::<_,String>(0)?, row.get::<_,String>(1)?)))?.collect::<Result<Vec<_>,_>>()
    }).map_err(|error| error.to_string())?;
    for (series_id, _) in series {
        let points = store::points(database, &series_id, 20_000)?;
        let values = points
            .iter()
            .map(|point| (point.period.clone(), point.value.clone()))
            .collect::<BTreeMap<_, _>>();
        for (period, value) in &values {
            let Some(prior_period) = super::period::year_earlier(period) else {
                continue;
            };
            let Some(prior) = values.get(&prior_period) else {
                continue;
            };
            let Ok(derived) = super::derive::yoy(value, prior) else {
                continue;
            };
            let inputs = serde_json::to_string(&[
                serde_json::json!({"series_id":series_id,"period":period,"value":value}),
                serde_json::json!({"series_id":series_id,"period":prior_period,"value":prior}),
            ])
            .map_err(|error| error.to_string())?;
            database.with_connection(|connection| connection.execute(
                "INSERT OR IGNORE INTO pack_derived(series_id,period,kind,value,formula,inputs_json,epoch) VALUES(?1,?2,'yoy',?3,'(x_t / x_t-1y - 1) * 100',?4,?5)",
                params![series_id,period,derived.to_string(),inputs,epoch],
            ).map(|_| ())).map_err(|error| error.to_string())?;
        }
    }
    derive_debt_total(database, epoch)
}

fn derive_debt_total(database: &Database, epoch: i64) -> Result<(), String> {
    const DOMESTIC: &str = "nsdp:CGD_Saudi_Arabia:SAU_CGD_TDD_XDC:Q";
    const FOREIGN: &str = "nsdp:CGD_Saudi_Arabia:SAU_CGD_TDF_XDC:Q";
    let domestic = store::points(database, DOMESTIC, 100)?
        .into_iter()
        .map(|point| (point.period, point.value))
        .collect::<BTreeMap<_, _>>();
    let foreign = store::points(database, FOREIGN, 100)?
        .into_iter()
        .map(|point| (point.period, point.value))
        .collect::<BTreeMap<_, _>>();
    for (period, domestic_value) in domestic {
        let Some(foreign_value) = foreign.get(&period) else {
            continue;
        };
        let total = Decimal::from_str(&domestic_value).map_err(|error| error.to_string())?
            + Decimal::from_str(foreign_value).map_err(|error| error.to_string())?;
        let inputs = serde_json::to_string(&[
            serde_json::json!({"series_id":DOMESTIC,"period":period,"value":domestic_value}),
            serde_json::json!({"series_id":FOREIGN,"period":period,"value":foreign_value}),
        ])
        .map_err(|error| error.to_string())?;
        database.with_connection(|connection| connection.execute(
            "INSERT OR IGNORE INTO pack_derived(series_id,period,kind,value,formula,inputs_json,epoch) VALUES('derived:gov_debt_total',?1,'sum',?2,'SAU_CGD_TDD_XDC + SAU_CGD_TDF_XDC',?3,?4)",
            params![period,total.to_string(),inputs,epoch],
        ).map(|_| ())).map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn reconcile_all(database: &Database) -> Result<(), String> {
    for (concept, left, right, precision) in [
        (
            "repo_rate",
            "nsdp:Interest Rates:FIRA_PA:M",
            "datasaudi:sama_interest_rates_month:Repo Rate",
            2,
        ),
        (
            "reverse_repo_rate",
            "nsdp:Interest Rates:FPOLM_PA:M",
            "datasaudi:sama_interest_rates_month:Reverse Repo Rate",
            2,
        ),
        (
            "trade_balance",
            "nsdp:MET_Saudi_Arabia:TB_XDC:M",
            "datasaudi:gastat_trade_balance:Trade Balance",
            0,
        ),
    ] {
        reconcile_series(database, concept, left, right, precision)?;
    }
    reconcile_inflation(database)
}

fn reconcile_series(
    database: &Database,
    concept: &str,
    left: &str,
    right: &str,
    precision: u32,
) -> Result<(), String> {
    let left_values = store::points(database, left, 20_000)?
        .into_iter()
        .map(|point| (point.period, point.value))
        .collect::<BTreeMap<_, _>>();
    let right_values = store::points(database, right, 20_000)?
        .into_iter()
        .map(|point| (point.period, point.value))
        .collect::<BTreeMap<_, _>>();
    for (period, left_value) in left_values {
        if let Some(right_value) = right_values.get(&period) {
            reconcile::save(
                database,
                concept,
                &period,
                left,
                &left_value,
                right,
                right_value,
                precision,
            )?;
        }
    }
    Ok(())
}

fn reconcile_inflation(database: &Database) -> Result<(), String> {
    const NSDP: &str = "nsdp:CPI_Saudi_Arabia:PCPI_IX:M";
    const DS: &str = "datasaudi:gastat_inflation:Inflation rate:main_division=1";
    let published = store::points(database, DS, 20_000)?
        .into_iter()
        .map(|point| (point.period, point.value))
        .collect::<BTreeMap<_, _>>();
    let derived = database.with_connection(|connection| {
        let mut statement = connection.prepare("SELECT period,value FROM pack_derived WHERE series_id=?1 AND kind='yoy' AND epoch=(SELECT MAX(epoch) FROM pack_derived WHERE series_id=?1 AND kind='yoy')")?;
        statement.query_map([NSDP], |row| Ok((row.get::<_,String>(0)?, row.get::<_,String>(1)?)))?.collect::<Result<BTreeMap<_,_>,_>>()
    }).map_err(|error| error.to_string())?;
    for (period, value) in derived {
        if let Some(published_value) = published.get(&period) {
            reconcile::save(
                database,
                "inflation_cpi",
                &period,
                &format!("derived:yoy:{NSDP}"),
                &value,
                DS,
                published_value,
                2,
            )?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nsdp_file_names_are_url_encoded() {
        let url = nsdp_url(
            "https://mof.gov.sa/en/NSDP/SDMX/",
            "Balance of Payments.xml",
        )
        .unwrap();
        assert!(url.as_str().contains("Balance%20of%20Payments.xml"));
    }
}
