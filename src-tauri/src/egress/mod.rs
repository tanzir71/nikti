//! One policy boundary for requests, including model probes and redirects.
//! Log host, purpose, status, byte counts and SIP duration. Never log payloads.
mod external;
pub use external::*;
mod feeds;
pub use feeds::*;
mod settings;
pub(crate) mod sip;
use crate::{
    Database,
    contracts::WorkspaceId,
    llm::policy::{ProviderTier, derive_provider_tier},
    sources::registry,
};
use bytes::Bytes;
use futures_util::{Stream, StreamExt};
use reqwest::{RequestBuilder, Url};
use rusqlite::{Connection, OptionalExtension, params};
pub use settings::*;
use std::sync::{Arc, OnceLock};
use uuid::Uuid;

pub(crate) struct Gate {
    db: Arc<Database>,
    workspace: Arc<Database>,
}
static GATE: OnceLock<Gate> = OnceLock::new();

// Only the explicit first-run Start operation may probe a local model while
// setup is incomplete. A background job cannot inherit this permission.
tokio::task_local! {
    static SETUP_PROBE: ();
    static APPROVED_PACK_FILE: (Url,&'static str);
    static PUBLIC_REQUESTS: std::cell::Cell<u32>;
}

// Measure only network attempts made by this operation, excluding cache
// reads, blocked requests and concurrent background tasks.
pub(crate) async fn count_public_requests<T>(
    work: impl std::future::Future<Output = T>,
) -> (T, u32) {
    PUBLIC_REQUESTS
        .scope(std::cell::Cell::new(0), async {
            let result = work.await;
            (result, PUBLIC_REQUESTS.with(std::cell::Cell::get))
        })
        .await
}

pub(crate) fn install(db: Arc<Database>, workspace: Arc<Database>) -> Result<(), String> {
    GATE.set(Gate { db, workspace })
        .map_err(|_| "Network policy is already configured.".into())
}
pub(crate) fn builder() -> reqwest::ClientBuilder {
    reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
}

fn err(e: impl ToString) -> String {
    e.to_string()
}

pub(crate) fn seed(db: &Connection) -> rusqlite::Result<()> {
    feeds::seed(db)?;
    for source in registry::SOURCES.iter().filter(|s| s.public) {
        for host in registry::allowed_hosts(source.id) {
            db.execute("INSERT OR IGNORE INTO egress_allowlist(host,kind,owner,enabled)
                VALUES(?1,'public_data',?2,coalesce((SELECT enabled FROM source_preferences WHERE connector_id=?2),0))",
                [*host,source.id])?;
        }
    }
    Ok(())
}

pub(crate) fn setting(key: &str) -> Option<String> {
    GATE.get()?
        .db
        .with_connection(|db| {
            db.query_row(
                "SELECT value FROM open_data_settings WHERE key=?1",
                [key],
                |r| r.get(0),
            )
            .optional()
        })
        .ok()
        .flatten()
}

pub(crate) fn started() -> bool {
    setting("setup_complete").as_deref() == Some("true")
}
pub(crate) fn saudi_enabled() -> bool {
    setting("saudi_pack").as_deref() == Some("true")
}
pub(crate) fn approved_model(host: &str) -> bool {
    GATE.get().is_some_and(|g| {
        g.db.with_connection(|db| {
            db.prepare(
                "SELECT 1 FROM egress_allowlist WHERE kind='model' AND enabled=1 AND host=?1",
            )?
            .exists([host])
        })
        .unwrap_or(false)
    })
}

fn tier(url: &Url, kind: &str) -> &'static str {
    if kind == "external" {
        return "external";
    }
    if kind != "model" {
        return "public";
    }
    let host = url.host_str().unwrap_or("");
    if host == "localhost"
        || host
            .trim_matches(['[', ']'])
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
    {
        "loopback"
    } else if derive_provider_tier(url) == ProviderTier::Local {
        "private"
    } else {
        "cloud"
    }
}

fn policy(url: &Url, kind: &str, owner: &str) -> Result<(), String> {
    let host = url.host_str().ok_or("Missing request host")?;
    let Some(gate) = GATE.get() else {
        #[cfg(test)]
        if matches!(host, "127.0.0.1" | "localhost" | "[::1]") {
            return Ok(());
        }
        return Err("No network policy available".into());
    };
    let setup_probe = kind == "model"
        && derive_provider_tier(url) == ProviderTier::Local
        && SETUP_PROBE.try_with(|_| ()).is_ok();
    let configured = started();
    if !configured && !setup_probe {
        return Err("Finish first run before connecting".into());
    }
    if gate.workspace.active_workspace() == WorkspaceId::Sample {
        return Err("Sample workspace".into());
    }
    // A missing preference is offline by default. Only the local model
    // trial explicitly started in the setup form can run before it exists.
    // An existing offline preference still blocks every request.
    if crate::opendata::offline(&gate.db)? {
        let initial_trial = !configured
            && setup_probe
            && gate
                .db
                .with_connection(|db| {
                    db.query_row(
                        "SELECT NOT EXISTS(SELECT 1 FROM open_data_settings WHERE key='offline')",
                        [],
                        |r| r.get::<_, bool>(0),
                    )
                })
                .map_err(err)?;
        if !initial_trial {
            return Err("Offline mode".into());
        }
    }
    if url.password().is_some() || !url.username().is_empty() {
        return Err("Credentials in the address are not allowed".into());
    }
    if kind == "model" {
        if matches!(url.scheme(), "http" | "https")
            && derive_provider_tier(url) == ProviderTier::Local
        {
            return Ok(());
        }
        if url.scheme() == "https" && approved_model(host) {
            return Ok(());
        }
        return Err("Model host needs confirmation".into());
    }
    if kind == "external" && matches!(url.scheme(), "http" | "https") {
        return Ok(());
    }
    if kind == "update"
        && owner == "Manual update check"
        && url.as_str() == crate::brand::LATEST_RELEASE
    {
        return Ok(());
    }
    if kind == "model_pack"
        && url.scheme() == "https"
        && APPROVED_PACK_FILE
            .try_with(|(approved, purpose)| url == approved && owner == *purpose)
            .unwrap_or_default()
    {
        return Ok(());
    }
    if kind == "pilot" && crate::pilot::authorized(&gate.workspace, owner, url) {
        return Ok(());
    }
    if kind != "public_data" || url.scheme() != "https" {
        return Err("Not on the list".into());
    }
    if owner.starts_with("gov:") {
        if saudi_enabled() && crate::coverage::government::host_allowed(&gate.db, owner, host) {
            return Ok(());
        }
        return Err("Government source is not enabled".into());
    }
    if feeds::permits(owner, url)? {
        return Ok(());
    }
    if !registry::host_allowed(owner, host) {
        return Err("Not on the list".into());
    }
    let source = registry::canonical_id(owner);
    let allowed=gate.db.with_connection(|db|{
        let mut q=db.prepare("SELECT host FROM egress_allowlist WHERE owner=?1 AND kind='public_data' AND enabled=1")?;
        let patterns=q.query_map([source],|r|r.get::<_,String>(0))?;
        for pattern in patterns{
            let pattern=pattern?;
            if pattern==host||pattern.strip_prefix("*.").is_some_and(|s|host==s||host.ends_with(&format!(".{s}"))) {return Ok(true);}
        }
        Ok(false)
    }).map_err(err)?;
    if !allowed {
        return Err("Source or host is disabled".into());
    }
    Ok(())
}

fn log(
    url: &Url,
    kind: &str,
    reason: &str,
    bytes: usize,
    blocked: Option<&str>,
) -> Result<String, String> {
    let id = Uuid::new_v4().to_string();
    if let Some(gate) = GATE.get() {
        gate.db.with_connection(|db|db.execute("INSERT INTO network_log(id,requested_at,host,kind,tier,reason,bytes_sent,blocked_reason)
            VALUES(?1,unixepoch(),?2,?3,?4,?5,?6,?7)",params![id,url.host_str().unwrap_or(""),kind,tier(url,kind),reason,bytes,blocked])).map_err(err)?;
    }
    Ok(id)
}

pub(crate) fn refused(url: &Url, owner: &str, reason: &str) {
    let _ = log(url, "public_data", owner, 0, Some(reason));
}

pub(crate) fn before_lookup(url: &Url, source: &str) -> Result<(), String> {
    policy(url, "public_data", source).inspect_err(|reason| refused(url, source, reason))
}

pub(crate) fn public_file_url(raw: &str) -> Option<Url> {
    if raw.len() > 2048 || raw.chars().any(char::is_control) {
        return None;
    }
    let url = Url::parse(raw).ok()?;
    let domain = url.domain()?;
    (url.scheme() == "https"
        && crate::coverage::government::public_host(domain)
        && !domain.ends_with('.')
        && !domain.ends_with(".localhost")
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none())
    .then_some(url)
}

pub(crate) async fn pack_get(file: crate::model_packs::ApprovedFile) -> Result<Response, String> {
    // One exact URL for this GET only. No lasting permission for the host,
    // for a redirected request, or for tasks spawned concurrently.
    let (url, purpose) = file.into_request();
    APPROVED_PACK_FILE
        .scope(
            (url.clone(), purpose),
            pinned_get(&url, "model_pack", purpose, 1800),
        )
        .await
}

pub(crate) async fn pilot_get(url: &Url, approval: &str) -> Result<Response, String> {
    pinned_get(url, "pilot", approval, 25).await
}

async fn pinned_get(
    url: &Url,
    kind: &str,
    approval: &str,
    timeout: u64,
) -> Result<Response, String> {
    let reason = if kind == "pilot" {
        "Retrieval"
    } else {
        approval
    };
    if let Err(error) = policy(url, kind, approval) {
        log(url, kind, reason, 0, Some(&error))?;
        return Err(error);
    }
    let host = url.host_str().ok_or("Invalid public address")?;
    let addresses = crate::coverage::government::verify_public_dns(host)
        .await
        .inspect_err(|error| {
            let _ = log(url, kind, reason, 0, Some(error));
        })?;
    let client = builder()
        .timeout(std::time::Duration::from_secs(timeout))
        .read_timeout(std::time::Duration::from_secs(25))
        .resolve_to_addrs(host, &addresses)
        .build()
        .map_err(err)?;
    send(client.get(url.clone()), kind, approval).await
}

struct Transfer {
    id: String,
    status: u16,
    bytes: usize,
}
impl Drop for Transfer {
    fn drop(&mut self) {
        if let Some(gate) = GATE.get() {
            let _ = gate.db.with_connection(|db| {
                db.execute(
                    "UPDATE network_log SET status=?2,bytes_received=?3 WHERE id=?1",
                    params![self.id, self.status, self.bytes],
                )
            });
        }
    }
}

pub(crate) struct Response {
    inner: reqwest::Response,
    transfer: Transfer,
}
impl Response {
    pub fn status(&self) -> reqwest::StatusCode {
        self.inner.status()
    }
    pub fn content_length(&self) -> Option<u64> {
        self.inner.content_length()
    }
    pub fn headers(&self) -> &reqwest::header::HeaderMap {
        self.inner.headers()
    }
    pub async fn bytes(self) -> Result<Bytes, reqwest::Error> {
        let mut meter = self.transfer;
        let data = self.inner.bytes().await?;
        meter.bytes = data.len();
        Ok(data)
    }
    pub async fn chunk(&mut self) -> Result<Option<Bytes>, reqwest::Error> {
        let next = self.inner.chunk().await?;
        if let Some(bytes) = &next {
            self.transfer.bytes += bytes.len();
        }
        Ok(next)
    }
    pub fn bytes_stream(self) -> impl Stream<Item = Result<Bytes, reqwest::Error>> + Unpin {
        let mut meter = self.transfer;
        Box::pin(self.inner.bytes_stream().inspect(move |part| {
            if let Ok(bytes) = part {
                meter.bytes += bytes.len();
            }
        }))
    }
}

pub(crate) async fn send(
    builder: RequestBuilder,
    kind: &str,
    owner: &str,
) -> Result<Response, String> {
    if kind == "external" {
        return Err("External links require a native opening decision.".into());
    }
    let (client, request) = builder.build_split();
    let mut request = request.map_err(|_| "Could not prepare request")?;
    let url = request.url();
    if let Err(reason) = policy(url, kind, owner) {
        log(
            url,
            kind,
            if kind == "pilot" { "Retrieval" } else { owner },
            0,
            Some(&reason),
        )?;
        return Err(reason);
    }
    // Count request target and payload, never log either. Do not forward
    // contact details or bearer headers across source redirects.
    let sent = url.path().len()
        + url.query().map_or(0, |q| q.len() + 1)
        + request
            .body()
            .and_then(|body| body.as_bytes())
            .map_or(0, |b| b.len());
    let id = log(
        url,
        kind,
        if kind == "pilot" { "Retrieval" } else { owner },
        sent,
        None,
    )?;
    let mut transfer = Transfer {
        id,
        status: 0,
        bytes: 0,
    };
    if kind == "public_data" && owner == "sec_edgar" {
        let agent = crate::sources::connectors::sec_edgar::user_agent().map_err(err)?;
        request.headers_mut().insert(
            reqwest::header::USER_AGENT,
            agent.parse().map_err(|_| "Invalid contact")?,
        );
    }
    if kind == "public_data" {
        let _ = PUBLIC_REQUESTS.try_with(|n| n.set(n.get().saturating_add(1)));
    }
    let response = client
        .execute(request)
        .await
        .map_err(|e| e.without_url().to_string())?;
    transfer.status = response.status().as_u16();
    Ok(Response {
        inner: response,
        transfer,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn all_http_clients_are_gated() {
        fn scan(path: &std::path::Path) {
            for entry in std::fs::read_dir(path).unwrap() {
                let file = entry.unwrap().path();
                if file.is_dir() {
                    if file.file_name().unwrap() != "egress" {
                        scan(&file);
                    }
                } else if file.extension().is_some_and(|ext| ext == "rs") {
                    let text = std::fs::read_to_string(&file).unwrap();
                    for needle in [
                        "reqwest::Client::builder",
                        "reqwest::Client::new",
                        "reqwest::blocking::Client::",
                        "reqwest::get(",
                        ".open_url(",
                    ] {
                        assert!(
                            !text.contains(needle),
                            "Use the egress gate in {}",
                            file.display()
                        );
                    }
                }
            }
        }
        scan(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"));
    }
}

/// External servers own their network access. Log launch permission separately
/// from traffic observed by this process and never log paths or arguments.
pub(crate) fn mcp_start(preview:bool) -> Result<(), String> {
    let gate = GATE.get().ok_or("No network policy available.")?;
    let denied = !started()
        || crate::opendata::offline(&gate.db)?
        || gate.workspace.active_workspace() == WorkspaceId::Sample;
    gate.db.with_connection(|db|db.execute("INSERT INTO network_log(id,requested_at,host,kind,tier,reason,bytes_sent,blocked_reason)
        VALUES(?1,unixepoch(),'local process','mcp','local',?3,0,?2)",
        params![Uuid::new_v4().to_string(),denied.then_some("Offline or sample workspace"),if preview {"Isolated public preview"} else {"MCP tool discovery"}])).map_err(err)?;
    if denied {
        return Err("External servers are disabled in this workspace or while offline.".into());
    }
    Ok(())
}
