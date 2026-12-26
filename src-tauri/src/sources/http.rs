//! Only this stage can use the network. It sends no portfolio or auth state.
use super::connector::{ConnectorError, FetchPlan, RawPayload};
use crate::index::database::Database;
use chrono::{DateTime, Utc};
use futures_util::StreamExt;
use rusqlite::{OptionalExtension, params};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    sync::{Arc, OnceLock},
    time::{Duration, Instant},
};
use tokio::sync::{Mutex, Semaphore};
use tokio_util::sync::CancellationToken;

const MAX_RESPONSE_BYTES: usize = 50 * 1024 * 1024;
type HostGates = Mutex<BTreeMap<String, Arc<Mutex<Instant>>>>;
static PUBLIC_REQUESTS: OnceLock<Arc<Semaphore>> = OnceLock::new();
static PUBLIC_HOSTS: OnceLock<Arc<HostGates>> = OnceLock::new();
enum CachedResponse {
    Missing,
    Verified(RawPayload),
    Rejected(&'static str),
}

pub(super) fn verify_payload(raw: &RawPayload) -> Result<(), ConnectorError> {
    if raw.bytes.len() > MAX_RESPONSE_BYTES {
        return Err(ConnectorError::Unavailable(
            "Public response exceeds the bounded cache size".into(),
        ));
    }
    if hex::encode(Sha256::digest(&raw.bytes)) != raw.content_hash {
        return Err(ConnectorError::Unavailable(
            "Public response bytes do not match their SHA-256 hash".into(),
        ));
    }
    Ok(())
}
pub struct HttpClient {
    client: reqwest::Client,
    database: Arc<Database>,
    workspace: Option<Arc<Database>>,
    global: Arc<Semaphore>,
    hosts: Arc<HostGates>,
}

impl HttpClient {
    fn save_immutable_snapshot(
        &self,
        source: &str,
        raw: &RawPayload,
        status: Option<u16>,
    ) -> Result<(), ConnectorError> {
        verify_payload(raw)?;
        self.database.with_connection(|connection| {
            connection.execute(
                "INSERT OR IGNORE INTO opendata_snapshots(sha256,connector_id,url,status,content_type,byte_len,payload,retrieved_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
                params![raw.content_hash, source, raw.url, status, raw.content_type, raw.bytes.len() as i64, raw.bytes, raw.fetched_at.timestamp()],
            ).map(|_| ())
        }).map_err(|error| ConnectorError::Storage(error.to_string()))
    }
    pub fn save_validated_cache(
        &self,
        source: &str,
        plan: &FetchPlan,
        raw: &RawPayload,
    ) -> Result<(), ConnectorError> {
        let source = super::registry::canonical_id(source);
        verify_payload(raw)?;
        self.database.with_connection(|connection| connection.execute("INSERT INTO response_cache(source_id,cache_key,payload,content_hash,etag,content_type,fetched_at) VALUES(?1,?2,?3,?4,?5,?6,?7) ON CONFLICT(source_id,cache_key) DO UPDATE SET payload=excluded.payload,content_hash=excluded.content_hash,etag=excluded.etag,content_type=excluded.content_type,fetched_at=excluded.fetched_at",params![source,plan.cache_key,raw.bytes,raw.content_hash,raw.etag,raw.content_type,raw.fetched_at.timestamp()]).map(|_| ())).map_err(|e|ConnectorError::Storage(e.to_string()))
    }
    pub fn new(database: Arc<Database>) -> Result<Self, ConnectorError> {
        let client = crate::egress::builder()
            .timeout(Duration::from_secs(30))
            .redirect(reqwest::redirect::Policy::none())
            .https_only(true)
            .user_agent(crate::brand::USER_AGENT)
            .build()
            .map_err(|_| ConnectorError::Unavailable("HTTP client initialization failed".into()))?;
        Ok(Self {
            client,
            database,
            workspace: None,
            global: PUBLIC_REQUESTS.get_or_init(|| Arc::new(Semaphore::new(4))).clone(),
            hosts: PUBLIC_HOSTS.get_or_init(|| Arc::new(Mutex::new(BTreeMap::new()))).clone(),
        })
    }

    pub(crate) fn for_workspace(database: Arc<Database>, workspace: Arc<Database>) -> Result<Self, ConnectorError> {
        let mut client = Self::new(database)?;
        client.workspace = Some(workspace);
        Ok(client)
    }

    // Re-evaluate on every attempt, including retries queued before a workspace switch.
    pub(crate) fn offline(&self) -> bool {
        self.workspace.as_ref().is_some_and(|workspace| {
            workspace.active_workspace() == crate::contracts::WorkspaceId::Sample
        }) || crate::opendata::offline(&self.database).unwrap_or(true)
    }

    fn cached(&self, source: &str, plan: &FetchPlan) -> Result<CachedResponse, ConnectorError> {
        self.database.with_connection(|connection| {
            // Do not materialize an oversized cached BLOB, even if its database
            // metadata has been damaged. Invalid bytes never supply an ETag.
            connection.query_row("SELECT CASE WHEN length(payload)<=?3 THEN payload ELSE NULL END, content_hash, etag, content_type, fetched_at FROM response_cache WHERE source_id=?1 AND cache_key=?2", params![source,plan.cache_key,MAX_RESPONSE_BYTES as i64], |row| {
                let Some(bytes): Option<Vec<u8>> = row.get(0)? else { return Ok(CachedResponse::Rejected("Cached public response exceeds the bounded size")); };
                let content_hash: String = row.get(1)?;
                if hex::encode(Sha256::digest(&bytes)) != content_hash {
                    return Ok(CachedResponse::Rejected("Cached public response bytes do not match their SHA-256 hash"));
                }
                let timestamp: i64 = row.get(4)?;
                let Some(fetched_at) = DateTime::from_timestamp(timestamp,0) else { return Ok(CachedResponse::Rejected("Cached public response has an invalid timestamp")); };
                Ok(CachedResponse::Verified(RawPayload { bytes, url: plan.url.to_string(), content_hash, etag: row.get(2)?,
                    content_type: row.get(3)?, fetched_at, cache_hit: true, warning: None }))
            }).optional().map(|v|v.unwrap_or(CachedResponse::Missing))
        }).map_err(|e| ConnectorError::Storage(e.to_string()))
    }

    fn log(
        &self,
        source: &str,
        plan: &FetchPlan,
        status: Option<u16>,
        bytes: usize,
        hit: bool,
        outcome: &str,
        error: Option<&str>,
    ) -> Result<(), ConnectorError> {
        self.database.with_connection(|connection| {
            let outcome = if outcome.starts_with("offline") { "offline" } else if status == Some(429) { "rate_limited" } else if error.is_some() { "error" } else { "ok" };
            connection.execute("INSERT INTO fetch_log(id,source_id,url_host,status,bytes,cache_hit,outcome,error_code,requested_at,url) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)", params![uuid::Uuid::new_v4().to_string(),source,plan.url.host_str().unwrap_or(""),status,bytes as i64,hit,outcome,error,Utc::now().timestamp(),plan.url.origin().ascii_serialization()]).map(|_| ())
        }).map_err(|e| ConnectorError::Storage(e.to_string()))
    }

    pub async fn gather(
        &self,
        source: &str,
        plan: &FetchPlan,
        interval: Duration,
        cancel: &CancellationToken,
    ) -> Result<RawPayload, ConnectorError> {
        let source = super::registry::canonical_id(source);
        let result = self.gather_inner(source, plan, interval, cancel, 0).await;
        if matches!(result, Err(ConnectorError::Cancelled)) {
            self.log(
                source,
                plan,
                None,
                0,
                false,
                "unavailable",
                Some("cancelled"),
            )?;
        }
        result
    }

    async fn gather_inner(
        &self,
        source: &str,
        plan: &FetchPlan,
        interval: Duration,
        cancel: &CancellationToken,
        redirects: usize,
    ) -> Result<RawPayload, ConnectorError> {
        // The manual statistics catalogue uses its own allowlist entry and
        // shares the government listing safeguards, including redirect checks.
        let government = source.starts_with("gov:") || source == "sama_stat";
        let interval = if government { interval.max(Duration::from_secs(1)) } else { interval };
        let host = plan
            .url
            .host_str()
            .ok_or_else(|| ConnectorError::Query("missing URL host".into()))?;
        if !super::registry::host_allowed(source, host)
            && !crate::coverage::government::host_allowed(&self.database, source, host) {
            crate::egress::refused(&plan.url,source,"Not on the list");
            return Err(ConnectorError::Query(format!(
                "host {host} is not allowlisted for connector {source}"
            )));
        }
        if cancel.is_cancelled() {
            return Err(ConnectorError::Cancelled);
        }
        let offline = plan.offline || self.offline();
        let (cached, rejected) = match self.cached(source, plan)? {
            CachedResponse::Missing => (None, None),
            CachedResponse::Verified(raw) => (Some(raw), None),
            CachedResponse::Rejected(reason) => {
                self.log(
                    source,
                    plan,
                    None,
                    0,
                    false,
                    "unavailable",
                    Some("cache_integrity"),
                )?;
                if offline {
                    return Err(ConnectorError::Unavailable(format!(
                        "{reason}; offline replay was not performed"
                    )));
                }
                // Preserve prior claims and the rejected cache for diagnosis.
                // Only a successfully normalized fresh response replaces it.
                (None, Some(reason))
            }
        };
        if let Some(mut raw) = cached.clone() {
            let age = Utc::now()
                .signed_duration_since(raw.fetched_at)
                .num_seconds()
                .max(0) as u64;
            if offline || (!plan.force_refresh && age <= plan.max_age.as_secs()) {
                if offline {
                    raw.warning = Some("Network offline; cached snapshot was not refreshed".into());
                }
                self.log(
                    source,
                    plan,
                    None,
                    0,
                    true,
                    if offline {
                        "offline_cache"
                    } else {
                        "cache"
                    },
                    None,
                )?;
                return Ok(raw);
            }
        }
        if offline {
            crate::egress::refused(&plan.url,source,"Offline mode");
            self.log(source, plan, None, 0, false, "offline", Some("offline"))?;
            return Err(ConnectorError::Unavailable(
                "Network offline; no cached snapshot".into(),
            ));
        }
        let request_client = if government {
            if self.offline() {
                self.log(source, plan, None, 0, false, "offline", Some("offline"))?;
                return Err(ConnectorError::Unavailable("Offline mode prevents new requests".into()));
            }
            crate::egress::before_lookup(&plan.url,source).map_err(ConnectorError::Query)?;
            let addresses = crate::coverage::government::verify_public_dns(host).await.map_err(ConnectorError::Query)?;
            if plan.url.path() != "/robots.txt" {
                Box::pin(crate::coverage::government::check_robots(&self.database, self, source, &plan.url, cancel)).await
                    .map_err(ConnectorError::Unavailable)?;
            }
            // Pin the validated addresses for this request: a second DNS lookup
            // must not turn an evidenced public host into a private-network fetch.
            crate::egress::builder().timeout(Duration::from_secs(30))
                .redirect(reqwest::redirect::Policy::none()).https_only(true)
                .no_proxy().resolve_to_addrs(host, &addresses)
                .user_agent(crate::brand::USER_AGENT)
                .build().map_err(|_| ConnectorError::Unavailable("Public HTTP client initialization failed".into()))?
        } else { self.client.clone() };
        let permit = tokio::select! { _ = cancel.cancelled() => return Err(ConnectorError::Cancelled), permit = self.global.acquire() => permit.map_err(|_| ConnectorError::Cancelled)? };
        let host = host.to_owned();
        let gate = self
            .hosts
            .lock()
            .await
            .entry(host)
            .or_insert_with(|| Arc::new(Mutex::new(Instant::now())))
            .clone();
        let mut next = tokio::select! { _ = cancel.cancelled() => return Err(ConnectorError::Cancelled), gate = gate.lock() => gate };
        let mut failure = "Request failed".to_owned();
        for attempt in 0..3u32 {
            let delay = next.saturating_duration_since(Instant::now());
            tokio::select! { _ = cancel.cancelled() => return Err(ConnectorError::Cancelled), _ = tokio::time::sleep(delay) => {} }
            if self.offline() {
                self.log(source, plan, None, 0, false, "offline", Some("offline"))?;
                return Err(ConnectorError::Unavailable("Offline mode prevents new requests".into()));
            }
            let mut request = request_client.get(plan.url.clone());
            for (key, value) in &plan.headers {
                request = request.header(*key, value);
            }
            if let Some(etag) = cached.as_ref().and_then(|r| r.etag.as_ref()) {
                request = request.header(reqwest::header::IF_NONE_MATCH, etag);
            }
            let response = tokio::select! { _ = cancel.cancelled() => return Err(ConnectorError::Cancelled), r = crate::egress::send(request,"public_data",source) => r };
            *next = Instant::now() + interval;
            match response {
                Ok(response) => {
                    let status = response.status().as_u16();
                    if response.status().is_redirection() && status != 304 {
                        let destination = response.headers().get(reqwest::header::LOCATION)
                            .and_then(|value| value.to_str().ok())
                            .and_then(|value| plan.url.join(value).ok());
                        if let Some(destination) = destination.filter(|url| {
                            redirects < 5 && url.scheme() == "https" && url.username().is_empty()
                            && url.password().is_none() && url.port().is_none_or(|port| port == 443)
                            && !(government && plan.url.path()=="/robots.txt" && url.path()!="/robots.txt")
                            && url.host_str().is_some_and(|host| super::registry::host_allowed(source, host)
                                || crate::coverage::government::host_allowed(&self.database, source, host))
                        }) {
                            self.log(source, plan, Some(status), 0, false, "redirect", None)?;
                            let redirected = FetchPlan { url: destination.clone(), cache_key: destination.to_string(),
                                headers: Vec::new(), max_age: plan.max_age, force_refresh: plan.force_refresh, offline: plan.offline };
                            drop(next); drop(permit);
                            return Box::pin(self.gather_inner(source, &redirected, interval, cancel, redirects + 1)).await;
                        }
                        failure = "Redirect target is not verified for this publisher, or exceeds the redirect limit".into();
                        self.log(source, plan, Some(status), 0, false, "unavailable", Some("redirect_not_allowed"))?;
                        break;
                    } else if status == 304 {
                        if let Some(mut raw) = cached.clone() {
                            raw.fetched_at = Utc::now();
                            self.log(source, plan, Some(status), 0, true, "not_modified", None)?;
                            return Ok(raw);
                        }
                        failure = "HTTP 304 without a cached response".into();
                        self.log(
                            source,
                            plan,
                            Some(status),
                            0,
                            false,
                            "unavailable",
                            Some("missing_cache"),
                        )?;
                    } else if response.status().is_success() {
                        let etag = response
                            .headers()
                            .get(reqwest::header::ETAG)
                            .and_then(|h| h.to_str().ok())
                            .map(str::to_owned);
                        let content_type = response
                            .headers()
                            .get(reqwest::header::CONTENT_TYPE)
                            .and_then(|h| h.to_str().ok())
                            .unwrap_or("application/octet-stream")
                            .to_owned();
                        let mut bytes = Vec::new();
                        let mut stream = response.bytes_stream();
                        let mut stream_error = false;
                        loop {
                            let chunk = tokio::select! { _=cancel.cancelled()=>return Err(ConnectorError::Cancelled), chunk=stream.next()=>chunk };
                            match chunk {
                                Some(Ok(chunk))
                                    if bytes.len() + chunk.len() <= MAX_RESPONSE_BYTES =>
                                {
                                    bytes.extend_from_slice(&chunk)
                                }
                                Some(_) => {
                                    stream_error = true;
                                    break;
                                }
                                None => break,
                            }
                        }
                        if !stream_error {
                            self.log(
                                source,
                                plan,
                                Some(status),
                                bytes.len(),
                                false,
                                "fetched",
                                None,
                            )?;
                            let raw = RawPayload {
                                content_hash: hex::encode(Sha256::digest(&bytes)),
                                bytes,
                                url: plan.url.to_string(),
                                etag,
                                content_type,
                                fetched_at: Utc::now(),
                                cache_hit: false,
                                warning: None,
                            };
                            self.save_immutable_snapshot(source, &raw, Some(status))?;
                            return Ok(raw);
                        }
                        failure = "Response incomplete or exceeds the bounded download size".into();
                        self.log(
                            source,
                            plan,
                            Some(status),
                            bytes.len(),
                            false,
                            "unavailable",
                            Some("response_bound_or_stream"),
                        )?;
                    } else {
                        failure = format!("HTTP {status}");
                        self.log(
                            source,
                            plan,
                            Some(status),
                            0,
                            false,
                            "unavailable",
                            Some("http_status"),
                        )?;
                        if status != 429 && status < 500 {
                            break;
                        }
                        if source == "gdelt_doc" && status == 429 && attempt < 2 {
                            *next = Instant::now()
                                + Duration::from_secs(if attempt == 0 { 10 } else { 20 });
                        }
                        if let Some(seconds) = response
                            .headers()
                            .get(reqwest::header::RETRY_AFTER)
                            .and_then(|h| h.to_str().ok())
                            .and_then(|h| h.parse::<u64>().ok())
                        {
                            if seconds > 30 {
                                break;
                            }
                            *next = (*next)
                                .max(Instant::now() + Duration::from_secs(seconds).max(interval));
                        }
                    }
                }
                Err(_) => {
                    failure = "Network request failed or timed out".into();
                    self.log(source, plan, None, 0, false, "unavailable", Some("network"))?;
                }
            }
            let jitter = (u128::from_le_bytes(*uuid::Uuid::new_v4().as_bytes()) % 251) as u64;
            *next = (*next)
                .max(Instant::now() + Duration::from_millis((1u64 << attempt) * 500 + jitter));
        }
        drop(next);
        drop(permit);
        if let Some(mut raw) = cached {
            raw.warning = Some(format!("{failure}; using cached snapshot"));
            return Ok(raw);
        }
        Err(ConnectorError::Unavailable(match rejected {
            Some(reason) => {
                format!("{reason}; {failure}; no verified cached response is available")
            }
            None => failure,
        }))
    }
}

#[cfg(test)]
#[path = "http_tests.rs"]
mod tests;
