use super::{GATE, err, registry, setting};
use crate::{AppState, Database, opendata};
use rusqlite::params;
use serde::Deserialize;
use serde_json::{Value, json};
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;

pub(super) fn reference() -> Result<&'static Database, String> {
    GATE.get()
        .map(|g| g.db.as_ref())
        .ok_or_else(|| "Reference database unavailable.".into())
}

fn log_rows(limit: i64) -> Result<Vec<Value>, String> {
    reference()?.with_connection(|db|{
        let mut q=db.prepare("SELECT requested_at,host,kind,tier,reason,bytes_sent,bytes_received,status,blocked_reason,duration_ms
          FROM network_log ORDER BY requested_at DESC,rowid DESC LIMIT ?1")?;
        let rows=q.query_map([limit],|r|Ok(json!({"at":r.get::<_,i64>(0)?,"host":r.get::<_,String>(1)?,
            "kind":r.get::<_,String>(2)?,"tier":r.get::<_,String>(3)?,"reason":r.get::<_,String>(4)?,
            "sent":r.get::<_,i64>(5)?,"received":r.get::<_,i64>(6)?,"status":r.get::<_,Option<i64>>(7)?,
            "blocked":r.get::<_,Option<String>>(8)?,"durationMs":r.get::<_,Option<i64>>(9)?})))?;
        rows.collect()
    }).map_err(err)
}

// Startup only needs the saved decision, without aggregating the network log.
#[tauri::command]
pub fn setup_started() -> bool {
    super::started()
}

#[tauri::command]
pub fn device_network() -> Result<Value, String> {
    let db = reference()?;
    let sources=registry::SOURCES.iter().filter(|s|s.public).map(|source|{
        let (licence,_,_,_)=registry::metadata(source.id);
        let enabled=opendata::source_enabled(db,source.id)?;
        let fetched:Option<i64>=db.with_connection(|conn|conn.query_row(
            "SELECT max(at) FROM (
                SELECT last_success_at AS at FROM sources WHERE id=?1
                UNION ALL SELECT last_success_at FROM pack_sources WHERE id=?1
                UNION ALL SELECT unixepoch(last_success_at) FROM catalogue_sources
                    WHERE id=CASE WHEN ?1='cma_open_data' THEN 'cma_odl' ELSE ?1 END
            )",[source.id],|r|r.get(0))).map_err(err)?;
        Ok(json!({"id":source.id,"name":source.display_name,"license":licence,"hosts":registry::allowed_hosts(source.id),
            "enabled":enabled,"fetched":fetched}))
    }).collect::<Result<Vec<_>,String>>()?;
    let (models, destinations) = db.with_connection(|conn| {
        let mut q = conn.prepare("SELECT host FROM egress_allowlist WHERE kind='model' AND enabled=1 ORDER BY host")?;
        let models = q.query_map([], |r| r.get::<_,String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
        // This summary must cover the whole local day, including rows older
        // than the 150 events retained in the visible list.
        let mut q = conn.prepare(
            "SELECT host, kind, tier, reason, count(*) FROM network_log WHERE
                requested_at>=unixepoch('now','localtime','start of day','utc') AND blocked_reason IS NULL
                AND NOT ((kind='model' AND tier='loopback') OR kind='public_data')
             GROUP BY host,kind,tier,reason ORDER BY max(requested_at) DESC")?;
        let destinations=q.query_map([], |row|Ok(json!({
            "host":row.get::<_,String>(0)?, "kind":row.get::<_,String>(1)?,
            "tier":row.get::<_,String>(2)?, "reason":row.get::<_,String>(3)?,
            "count":row.get::<_,i64>(4)?
        })))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok((models, destinations))
    }).map_err(err)?;
    let sip = if GATE.get().is_some_and(|gate| {
        gate.workspace.active_workspace() == crate::contracts::WorkspaceId::Primary
    }) {
        db.with_connection(|conn| super::sip::status(conn))
            .map_err(err)?
    } else {
        None
    };
    let skills = crate::skills::list();
    Ok(
        json!({"sip":sip,"sources":sources,"feeds":super::feeds::list()?,"models":models,"log":log_rows(150)?,"offline":opendata::offline(db)?,
        "started":super::started(),"saudi":super::saudi_enabled(),"contact":setting("sec_contact"),
        "private":destinations.is_empty(),"destinations":destinations,"skills":skills.len(),"withoutModel":skills.iter().filter(|s|!s.requires_inference).count()}),
    )
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Choices {
    offline: bool,
    sources: Vec<String>,
    saudi: bool,
    contact: Option<String>,
}

fn validate(choices: &Choices) -> Result<&str, String> {
    let contact = choices.contact.as_deref().unwrap_or("").trim();
    if choices.sources.iter().any(|id| id == "sec_edgar") || !contact.is_empty() {
        if contact.len() > 254
            || !contact.is_ascii()
            || contact.chars().any(|c| c.is_whitespace() || c.is_control())
            || !contact.split_once('@').is_some_and(|(name, host)| {
                !name.is_empty() && host.contains('.') && !host.contains('@')
            })
        {
            return Err(
                "Enter a contact email for SEC filings or turn off Company filings.".into(),
            );
        }
    }
    Ok(contact)
}

#[tauri::command]
pub fn configure_network(state: State<'_, AppState>, choices: Choices) -> Result<(), String> {
    state.require_primary_workspace()?;
    let contact = validate(&choices)?;
    reference()?.with_connection(|db|{
        let tx=db.transaction()?;
        for source in registry::SOURCES.iter().filter(|s|s.public){
            let enabled=choices.sources.iter().any(|id|id==source.id);
            tx.execute("INSERT INTO source_preferences(connector_id,enabled,updated_at) VALUES(?1,?2,unixepoch())
                ON CONFLICT(connector_id) DO UPDATE SET enabled=excluded.enabled,updated_at=excluded.updated_at",params![source.id,enabled])?;
            tx.execute("UPDATE egress_allowlist SET enabled=?2 WHERE owner=?1 AND kind='public_data'",params![source.id,enabled])?;
        }
        for (key,value) in [("offline",choices.offline.to_string()),("saudi_pack",choices.saudi.to_string()),
              ("sec_contact",contact.to_owned()),("setup_complete","true".to_owned())]{
            tx.execute("INSERT INTO open_data_settings(key,value,updated_at) VALUES(?1,?2,unixepoch())
              ON CONFLICT(key) DO UPDATE SET value=excluded.value,updated_at=excluded.updated_at",[key,&value])?;
        }
        tx.commit()
    }).map_err(err)
}

#[tauri::command]
pub fn model_host(
    state: State<'_, AppState>,
    address: String,
    confirmation: String,
    enabled: bool,
) -> Result<(), String> {
    state.require_primary_workspace()?;
    let url = url::Url::parse(&address).map_err(err)?;
    let host = url.host_str().ok_or("Enter the full model URL.")?;
    if url.scheme() != "https"
        || url.password().is_some()
        || !url.username().is_empty()
        || url.query().is_some()
        || url.fragment().is_some()
        || (enabled && confirmation.trim() != host)
    {
        return Err("Use HTTPS and type the exact host name to confirm.".into());
    }
    reference()?
        .with_connection(|db| {
            db.execute(
                "INSERT INTO egress_allowlist VALUES(?1,'model','model',?2)
        ON CONFLICT(host,kind,owner) DO UPDATE SET enabled=excluded.enabled",
                params![host, enabled],
            )
        })
        .map(|_| ())
        .map_err(err)
}

#[tauri::command]
pub async fn save_network_log(app: AppHandle) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let Some(file) = app
            .dialog()
            .file()
            .set_file_name(crate::brand::EGRESS_FILE)
            .blocking_save_file()
        else {
            return Ok(None);
        };
        let path = file.into_path().map_err(err)?;
        std::fs::write(
            &path,
            serde_json::to_vec_pretty(&log_rows(-1)?).map_err(err)?,
        )
        .map_err(err)?;
        Ok(Some(path.display().to_string()))
    })
    .await
    .map_err(err)?
}

#[tauri::command]
pub async fn discover_models() -> Result<Vec<Value>, String> {
    let mut providers = vec![];
    let client = super::builder()
        .timeout(std::time::Duration::from_secs(2))
        .build()
        .map_err(err)?;
    for (provider, base) in [
        ("LM Studio", "http://127.0.0.1:1234/v1"),
        ("Ollama", "http://127.0.0.1:11434/v1"),
    ] {
        let mut models = vec![];
        let mut found = false;
        if let Ok(mut response) = super::send(
            client.get(format!("{base}/models")),
            "model",
            "List local models",
        )
        .await
        {
            if response.status().is_success() {
                let mut bytes = Vec::new();
                while let Some(chunk) = response.chunk().await.map_err(err)? {
                    if bytes.len() + chunk.len() > 2_000_000 {
                        return Err("Model list too large".into());
                    }
                    bytes.extend_from_slice(&chunk);
                }
                if let Ok(data) = serde_json::from_slice::<Value>(&bytes) {
                    found = true;
                    if let Some(rows) = data["data"].as_array() {
                        for row in rows.iter().take(100) {
                            if let Some(id) = row["id"].as_str().filter(|s| {
                                !s.trim().is_empty()
                                    && s.len() <= 512
                                    && !s.chars().any(char::is_control)
                            }) && !models.iter().any(|m: &Value| m["id"].as_str() == Some(id))
                            {
                                let context = row["context_length"]
                                    .as_u64()
                                    .or_else(|| row["max_model_len"].as_u64());
                                models.push(json!({"id":id,"context":context}));
                            }
                        }
                    }
                }
            }
        }
        providers.push(json!({"provider":provider,"base":base,"found":found,"models":models}));
    }
    Ok(providers)
}

#[tauri::command]
pub fn disable_model(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    use tauri::Emitter;
    state.require_primary_workspace()?;
    state.inference.disable(&state.database)?;
    app.emit("inference-status-changed", state.inference.status())
        .map_err(err)
}

/// No timer, credentials, follow-up downloads or redirects.
#[tauri::command]
pub async fn check_for_updates(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    confirmed: bool,
) -> Result<String, String> {
    state.require_primary_workspace()?;
    if !confirmed || window.label() != "main" || !window.is_focused().map_err(err)? {
        return Err("Confirm the update check in Settings.".into());
    }
    let client = super::builder()
        .user_agent(crate::brand::USER_AGENT)
        .timeout(std::time::Duration::from_secs(12))
        .build()
        .map_err(err)?;
    let mut response = super::send(
        client.get(crate::brand::LATEST_RELEASE),
        "update",
        "Manual update check",
    )
    .await?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok("No public release is available.".into());
    }
    if !response.status().is_success() {
        return Err(format!("Update check returned {}.", response.status()));
    }
    let mut bytes = vec![];
    while let Some(chunk) = response.chunk().await.map_err(err)? {
        if bytes.len() + chunk.len() > 1024 * 1024 {
            return Err("Unexpected release response.".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    let data: Value = serde_json::from_slice(&bytes).map_err(err)?;
    let latest = data["tag_name"]
        .as_str()
        .filter(|s| {
            !s.is_empty()
                && s.len() < 80
                && s.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b".+-_".contains(&c))
        })
        .ok_or("No valid release tag found.")?;
    Ok(format!(
        "Latest release {latest} · Installed {}",
        env!("CARGO_PKG_VERSION")
    ))
}

/// Only Start reaches this command. No source preferences or completion
/// marker are committed until the user has a usable model or opts out.
#[tauri::command]
pub async fn setup_model(
    state: State<'_, AppState>,
    window: tauri::WebviewWindow,
    choices: Choices,
    mut input: crate::llm::preflight::LocalInferenceInput,
    accepted_context_length: Option<u64>,
) -> Result<Value, String> {
    use crate::llm::preflight::{InferenceManager, InferenceState};
    use tauri::{Emitter, Manager};
    state.require_primary_workspace()?;
    if window.label() != "main" || choices.offline || state.inference.configuration().managed {
        return Err("Choose an available local model or No model.".into());
    }
    validate(&choices)?;
    if super::started() && opendata::offline(reference()?)? {
        return Err("Turn off offline mode in Network before connecting a model.".into());
    }
    super::SETUP_PROBE
        .scope((), async {
            let mut servers = Vec::new();
            if matches!(input.provider_label.as_str(), "Ollama" | "LM Studio") {
                servers = discover_models().await?;
                let Some(found) = servers
                    .iter()
                    .find(|v| v["provider"].as_str() == Some(input.provider_label.as_str()))
                else {
                    return Err("Select an available local provider.".into());
                };
                let models = found["models"].as_array().ok_or("Missing models list.")?;
                if models.is_empty() {
                    return Ok(json!({"servers":servers,"status":null}));
                }
                input.base_url = found["base"]
                    .as_str()
                    .ok_or("Missing local server address.")?
                    .to_owned();
                if !models
                    .iter()
                    .any(|model| model["id"].as_str() == Some(input.model.as_str()))
                {
                    // Never substitute a different model for an explicit choice.
                    // With multiple installed models let the user choose before
                    // sending any test prompts to a model.
                    if models.len() > 1 || !input.model.is_empty() {
                        return Ok(json!({"servers":servers,"status":null,"chooseModel":true}));
                    }
                    input.model = models[0]["id"]
                        .as_str()
                        .ok_or("Model has no ID.")?
                        .to_owned();
                }
            }
            let status = InferenceManager::try_configuration(&state.database, &input).await?;
            let short = status.context_length.is_some_and(|length| length < 8192);
            if status.state == InferenceState::Ready
                && (!short || accepted_context_length == status.context_length)
            {
                state
                    .inference
                    .use_configuration(&state.database, input, &status)?;
                let _ = window
                    .app_handle()
                    .emit("inference-status-changed", &status);
            }
            Ok(json!({"servers":servers,"status":status}))
        })
        .await
}
