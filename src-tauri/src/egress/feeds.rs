//! Optional, user-initiated lookups. Never cache a keyed URL or a raw response.
use super::{err, settings::reference};
use crate::{AppState, brand};
use keyring::Entry;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use tauri::State;
use url::Url;
use uuid::Uuid;

struct Feed {
    id: &'static str,
    name: &'static str,
    host: &'static str,
    field: &'static str,
}

const FEEDS: &[Feed] = &[
    Feed {
        id: "fred",
        name: "FRED",
        host: "api.stlouisfed.org",
        field: "Series ID",
    },
    Feed {
        id: "companies_house",
        name: "UK Companies House",
        host: "api.company-information.service.gov.uk",
        field: "Company number",
    },
    Feed {
        id: "edinet",
        name: "EDINET, Japan",
        host: "api.edinet-fsa.go.jp",
        field: "Filing date (YYYY-MM-DD)",
    },
    Feed {
        id: "alpha_vantage",
        name: "Alpha Vantage",
        host: "www.alphavantage.co",
        field: "Ticker",
    },
];

static LOOKUP: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub(super) fn seed(db: &Connection) -> rusqlite::Result<()> {
    for feed in FEEDS {
        db.execute(
            "INSERT OR IGNORE INTO egress_allowlist(host,kind,owner,enabled)
            VALUES(?1,'public_data',?2,0)",
            params![feed.host, feed.id],
        )?;
    }
    Ok(())
}

fn spec(id: &str) -> Result<&'static Feed, String> {
    FEEDS
        .iter()
        .find(|f| f.id == id)
        .ok_or("Unknown keyed source.".into())
}

fn credential(feed: &Feed, handle: &str) -> Result<Entry, String> {
    let handle = Uuid::parse_str(handle).map_err(|_| "Invalid credential reference.")?;
    Entry::new(
        &format!("{}.sources.{}", brand::ID, feed.id),
        &handle.to_string(),
    )
    .map_err(|_| "Operating system credential storage is unavailable.".to_owned())
}

fn reference_id(feed: &Feed) -> Result<Option<String>, String> {
    reference()?
        .with_connection(|db| {
            db.query_row(
                "SELECT handle FROM source_keys WHERE owner=?1",
                [feed.id],
                |r| r.get(0),
            )
            .optional()
        })
        .map_err(err)
}

pub(super) fn permits(owner: &str, url: &Url) -> Result<bool, String> {
    let Ok(feed) = spec(owner) else {
        return Ok(false);
    };
    if url.host_str() != Some(feed.host) || url.port().is_some() || url.scheme() != "https" {
        return Ok(false);
    }
    reference()?
        .with_connection(|db| {
            db.prepare(
                "SELECT 1 FROM egress_allowlist a JOIN source_keys k ON k.owner=a.owner
        WHERE a.owner=?1 AND host=?2 AND enabled=1 AND kind='public_data'",
            )?
            .exists(params![owner, feed.host])
        })
        .map_err(err)
}

pub(super) fn list() -> Result<Vec<Value>, String> {
    reference()?.with_connection(|db|{
        let mut q=db.prepare("SELECT a.enabled,k.handle IS NOT NULL,k.last_success FROM egress_allowlist a
            LEFT JOIN source_keys k ON k.owner=a.owner WHERE a.owner=?1 AND a.host=?2 AND a.kind='public_data'")?;
        FEEDS.iter().map(|feed|q.query_row(params![feed.id,feed.host],|r|Ok(json!({
            "id":feed.id,"name":feed.name,"host":feed.host,"field":feed.field,
            "enabled":r.get::<_,bool>(0)?,"saved":r.get::<_,bool>(1)?,"last":r.get::<_,Option<i64>>(2)?
        })))).collect()
    }).map_err(err)
}

fn remove(entry: &Entry) -> Result<(), String> {
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(_) => Err("Could not remove the saved key.".into()),
    }
}

#[tauri::command]
pub async fn source_key(
    state: State<'_, AppState>,
    owner: String,
    operation: String,
    secret: Option<String>,
) -> Result<(), String> {
    state.require_primary_workspace()?;
    let feed = spec(&owner)?;
    let _lock = LOOKUP
        .try_lock()
        .map_err(|_| "Another source operation is in progress.")?;
    tauri::async_runtime::spawn_blocking(move || {
        let previous = reference_id(feed)?;
        let handle = previous
            .clone()
            .unwrap_or_else(|| Uuid::new_v4().to_string());
        match operation.as_str() {
            "save" => {
                let key = secret
                    .filter(|v| {
                        (8..=512).contains(&v.len())
                            && v.bytes().all(|b| b.is_ascii_graphic() && b != b':')
                    })
                    .ok_or("Enter a valid provider key.")?;
                credential(feed, &handle)?
                    .set_password(&key)
                    .map_err(|_| "The operating system could not save this key.")?;
            }
            "remove" => {
                if previous.is_some() {
                    remove(&credential(feed, &handle)?)?;
                }
            }
            "enable" if previous.is_some() => (),
            "disable" => (),
            _ => return Err("Save a key before enabling this source.".into()),
        }
        let result = reference()?
            .with_connection(|db| {
                let tx = db.transaction()?;
                if operation == "save" {
                    tx.execute(
                        "INSERT INTO source_keys(owner,handle) VALUES(?1,?2)
                    ON CONFLICT(owner) DO UPDATE SET handle=excluded.handle",
                        params![feed.id, handle],
                    )?;
                } else if operation == "remove" {
                    tx.execute("DELETE FROM source_keys WHERE owner=?1", [feed.id])?;
                }
                tx.execute(
                    "UPDATE egress_allowlist SET enabled=?2 WHERE owner=?1 AND kind='public_data'",
                    params![feed.id, operation == "enable"],
                )?;
                tx.commit()
            })
            .map_err(err);
        if result.is_err() && operation == "save" && previous.is_none() {
            let _ = remove(&credential(feed, &handle)?);
        }
        result
    })
    .await
    .map_err(err)?
}

fn preview(feed: &Feed, data: &Value) -> Result<Vec<Vec<String>>, String> {
    let row = |v: &Value, fields: &[&str]| {
        fields
            .iter()
            .filter_map(|f| v[*f].as_str())
            .map(|v| v.chars().take(180).collect::<String>())
            .collect::<Vec<_>>()
    };
    let rows = match feed.id {
        "fred" => data["observations"]
            .as_array()
            .into_iter()
            .flatten()
            .take(12)
            .map(|v| row(v, &["date", "value"]))
            .collect(),
        "companies_house" => vec![row(
            data,
            &[
                "company_number",
                "company_name",
                "company_status",
                "date_of_creation",
            ],
        )],
        "alpha_vantage" => vec![row(
            &data["Global Quote"],
            &["01. symbol", "07. latest trading day", "05. price"],
        )],
        _ => data["results"]
            .as_array()
            .into_iter()
            .flatten()
            .take(30)
            .map(|v| row(v, &["docID", "filerName", "docDescription"]))
            .collect(),
    };
    if rows.iter().all(Vec::is_empty) {
        return Err("No matching records. Check the key, query and provider limits.".into());
    }
    Ok(rows)
}

#[tauri::command]
pub async fn lookup_feed(
    state: State<'_, AppState>,
    owner: String,
    term: String,
) -> Result<Vec<Vec<String>>, String> {
    state.require_primary_workspace()?;
    let _lock = LOOKUP
        .try_lock()
        .map_err(|_| "Another source operation is in progress.")?;
    let feed = spec(&owner)?;
    let term = term.trim();
    if term.is_empty()
        || term.len() > 40
        || !term
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
        || (feed.id == "edinet" && chrono::NaiveDate::parse_from_str(term, "%Y-%m-%d").is_err())
        || (feed.id == "companies_house" && !term.bytes().all(|b| b.is_ascii_alphanumeric()))
    {
        return Err(format!("Check the {}.", feed.field));
    }
    let mut url = Url::parse(&format!("https://{}/", feed.host)).map_err(err)?;
    super::before_lookup(&url, feed.id)?;
    let key = tauri::async_runtime::spawn_blocking(move || {
        let handle = reference_id(feed)?.ok_or("Save a key first.")?;
        credential(feed, &handle)?
            .get_password()
            .map_err(|_| "Unlock your credential store or replace the saved key.".to_owned())
    })
    .await
    .map_err(err)??;
    let client = super::builder()
        .user_agent(brand::USER_AGENT)
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(err)?;
    let request = match feed.id {
        "companies_house" => {
            url.set_path(&format!("/company/{term}"));
            client.get(url).basic_auth(&key, Some(""))
        }
        "fred" => {
            url.set_path("/fred/series/observations");
            url.query_pairs_mut().extend_pairs([
                ("series_id", term),
                ("sort_order", "desc"),
                ("limit", "12"),
                ("file_type", "json"),
                ("api_key", key.as_str()),
            ]);
            client.get(url)
        }
        "edinet" => {
            url.set_path("/api/v2/documents.json");
            url.query_pairs_mut().extend_pairs([
                ("date", term),
                ("type", "2"),
                ("Subscription-Key", key.as_str()),
            ]);
            client.get(url)
        }
        "alpha_vantage" => {
            url.set_path("/query");
            url.query_pairs_mut().extend_pairs([
                ("function", "GLOBAL_QUOTE"),
                ("symbol", term),
                ("apikey", key.as_str()),
            ]);
            client.get(url)
        }
        _ => return Err("Unknown source.".into()),
    };
    let mut response = super::send(request, "public_data", feed.id)
        .await
        .map_err(|_| "Source request failed. Review the network log.")?;
    if !response.status().is_success() {
        return Err(format!("{} returned {}.", feed.name, response.status()));
    }
    let mut bytes = vec![];
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "Interrupted source response.")?
    {
        if bytes.len() + chunk.len() > 8 * 1024 * 1024 {
            return Err("Source response is too large.".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    let parsed: Value =
        serde_json::from_slice(&bytes).map_err(|_| "Unexpected provider response.")?;
    let rows = preview(feed, &parsed)?;
    if rows.iter().flatten().any(|s| s.contains(&key)) {
        return Err("Provider returned sensitive data.".into());
    }
    reference()?
        .with_connection(|db| {
            db.execute(
                "UPDATE source_keys SET last_success=unixepoch() WHERE owner=?1",
                [feed.id],
            )
        })
        .map_err(err)?;
    Ok(rows)
}
