//! Pilot jobs have no implicit authority. A plan or an observation never
//! starts a job. Network authority is a single-use, exact-address receipt.
pub(crate) mod escape;
pub(crate) mod filings;
pub(crate) mod floating;
mod handback;
mod navigation;
pub(crate) mod planner;
mod read;
pub(crate) mod reading;
mod receipt;
pub(crate) use receipt::{Receipt, recover};
mod register;
mod search;
pub(crate) mod sheet;
pub(crate) mod status;
use crate::{AppState, Database, voice, workspace};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tauri::{Manager, State, WebviewWindow};
use url::Url;
use uuid::Uuid;
pub(crate) static RUN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn err(e: impl ToString) -> String {
    e.to_string()
}
fn digest(data: &[u8]) -> String {
    hex::encode(Sha256::digest(data))
}
pub(crate) fn panel(window: &WebviewWindow, state: &AppState) -> Result<(), String> {
    state.require_primary_workspace()?;
    if window.label() != "main" || !window.is_focused().map_err(err)? {
        return Err("Return to the Pilot panel.".into());
    }
    Ok(())
}
fn enabled(db: &Connection) -> rusqlite::Result<bool> {
    db.prepare("SELECT 1 FROM app_metadata WHERE key='pilot_enabled' AND value='true'")?
        .exists([])
}
pub(crate) fn ready(state: &AppState) -> Result<(), String> {
    state.require_primary_workspace()?;
    if !state
        .database
        .with_connection(|db| enabled(db))
        .map_err(err)?
    {
        return Err("Pilot is off. Enable Experimental in Settings to plan a job.".into());
    }
    Ok(())
}
fn site_allowed(db: &Connection, host: &str) -> rusqlite::Result<bool> {
    db.prepare("SELECT 1 FROM pilot_permissions WHERE host=?1")?
        .exists([host])
}

pub(crate) fn queue(db: &Connection, title: &str, run: &str) -> rusqlite::Result<String> {
    let id = Uuid::new_v4().to_string();
    db.execute(
        "INSERT INTO pilot_sessions(id,goal,url,phase,workflow,plan)
        VALUES(?1,?2,'','queued',?3,'[]')",
        params![id, format!("Fetch a filing for {title}"), run],
    )?;
    Ok(id)
}

#[tauri::command]
pub fn pilot_options(window: WebviewWindow, state: State<'_, AppState>) -> Result<Value, String> {
    let can_plan = planner::available(&state);
    let floating = window.label() == "main" && window.get_webview_window(floating::LABEL).is_some();
    state.database.with_connection(|db|{
        let mut sites=db.prepare("SELECT host FROM pilot_permissions ORDER BY host")?;
        let mut jobs=db.prepare("SELECT id,goal FROM pilot_sessions WHERE phase='queued' ORDER BY created_at DESC LIMIT 20")?;
        let allowed=sites.query_map([],|r|r.get::<_,String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
        let queue=jobs.query_map([],|r|Ok(json!({"id":r.get::<_,String>(0)?,"goal":r.get::<_,String>(1)?})))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let on = enabled(db)?;
        let previews=if on {crate::mcp::browser::available(db)?} else {vec![]};
        let comparisons=if on {filings::recent(db)?} else {vec![]};
        let can_speak = on && voice::speaking::voices() > 0;
        Ok(json!({"enabled":on,"floating":floating,"canPlan":on && can_plan,"excel":cfg!(windows),"sites":allowed,"queue":queue,"previews":previews,
            "comparisons":comparisons,"canSpeak":can_speak,"spoken":can_speak && status::opted_in(db)?}))
    }).map_err(err)
}

#[tauri::command]
pub fn pilot_settings(
    window: WebviewWindow,
    state: State<'_, AppState>,
    on: bool,
    revoke: Option<String>,
    spoken: Option<bool>,
) -> Result<(), String> {
    panel(&window, &state)?;
    let _lock = RUN
        .try_lock()
        .map_err(|_| "Stop the current job before changing permissions.")?;
    state.database.with_connection(|db|{
        let tx=db.transaction()?;
        tx.execute("INSERT OR REPLACE INTO app_metadata(key,value) VALUES('pilot_enabled',?1)",[on.to_string()])?;
        if !on || spoken.is_some() {
            tx.execute("INSERT OR REPLACE INTO app_metadata(key,value) VALUES('pilot_spoken',?1)",
                [(on && spoken == Some(true)).to_string()])?;
        }
        if let Some(host)=revoke{tx.execute("DELETE FROM pilot_permissions WHERE host=?1",[host])?;}
        if !on{
            tx.execute("UPDATE pilot_sessions SET phase='stopped' WHERE phase IN ('read','choose','download','paused','working')",[])?;
        }
        tx.commit()
    }).map_err(err)?;
    if !on {
        escape::end(None);
        floating::dismiss(window.app_handle())?;
    }
    Ok(())
}

fn view(db: &Database, id: &str) -> Result<Value, String> {
    db.with_connection(|db|{
        let (goal,url,phase,plan,result,selected,failures):(String,String,String,String,Option<String>,Option<String>,i64)=db.query_row(
            "SELECT goal,url,phase,plan,result,selected,failures FROM pilot_sessions WHERE id=?1",[id],
            |r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?)))?;
        let approved=site_allowed(db,Url::parse(&url).ok().as_ref().and_then(Url::host_str).unwrap_or(""))?;
        let last_failure=if failures>0 {
            use rusqlite::OptionalExtension;
            db.query_row(
                "SELECT result FROM pilot_steps WHERE session_id=?1 AND target=?2
                 AND action=?3 AND observation_hash IS NULL AND result NOT LIKE 'Retrieval paused%'
                 ORDER BY id DESC LIMIT 1",
                params![id,selected.as_deref().unwrap_or(&url),if selected.is_some(){"download"}else{"read"}],
                |row| row.get::<_,String>(0),
            ).optional()?
        } else {None};
        let mut log=db.prepare("SELECT action,result FROM pilot_steps WHERE session_id=?1 ORDER BY id")?;
        let events=log.query_map([id],|r|Ok(json!({"action":r.get::<_,String>(0)?,"result":r.get::<_,String>(1)?})))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let plan = serde_json::from_str::<Value>(&plan).unwrap_or_default();
        let compare = plan.as_array().and_then(|steps|steps.last()).is_some_and(|last| last == planner::COMPARE);
        Ok(json!({"id":id,"goal":goal,"url":url,"phase":phase,"allowed":approved,"events":events,"failures":failures,"lastFailure":last_failure,
            "plan":plan,"comparisonRequested":compare,
            "result":result.and_then(|v|serde_json::from_str::<Value>(&v).ok()),"selected":selected}))
    }).map_err(err)
}

#[tauri::command]
pub async fn pilot_plan(
    window: WebviewWindow,
    state: State<'_, AppState>,
    goal: String,
    url: String,
    queued: Option<Uuid>,
    mode: Option<planner::Mode>,
) -> Result<Value, String> {
    floating::session_panel(&window, &state)?;
    ready(&state)?;
    let url = read::address(url.trim())?;
    let (phase, plan, suggested) =
        planner::plan(&state, goal.trim(), &url, mode.unwrap_or_default()).await?;
    let _lock = RUN.try_lock().map_err(|_| "Wait for the current step.")?;
    floating::session_panel(&window, &state)?;
    ready(&state)?;
    let id = queued.unwrap_or_else(Uuid::new_v4).to_string();
    state.database.with_connection(|conn|{
        let db = conn.transaction()?;
        let selected=(phase=="download").then_some(url.as_str());
        if queued.is_some(){
            if db.execute("UPDATE pilot_sessions SET url=?2,phase=?3,plan=?4,selected=?5,goal=?6 WHERE id=?1 AND phase='queued'",
                params![id,url.as_str(),phase,plan.to_string(),selected,goal])?!=1{return Err(rusqlite::Error::QueryReturnedNoRows);}
        }else{
            db.execute("INSERT INTO pilot_sessions(id,goal,url,phase,plan,selected) VALUES(?1,?2,?3,?4,?5,?6)",
                params![id,goal,url.as_str(),phase,plan.to_string(),selected])?;
        }
        if suggested {
            db.execute("INSERT INTO pilot_steps(session_id,action,target,result) VALUES(?1,'plan',?2,?3)",
                params![id,url.as_str(),"The on-device model suggested the plan type. Review the steps before allowing access."])?;
        }
        db.commit()
    }).map_err(err)?;
    let job = view(&state.database, &id)?;
    floating::track(window, state.database.clone(), id);
    Ok(job)
}

#[tauri::command]
pub fn pilot_choice(
    window: WebviewWindow,
    state: State<'_, AppState>,
    id: Uuid,
    index: usize,
    reviewed_url: String,
) -> Result<Value, String> {
    floating::session_owner(&window, &state, id)?;
    ready(&state)?;
    let _lock = RUN.try_lock().map_err(|_| "Wait for the current step.")?;
    let id = id.to_string();
    let job = view(&state.database, &id)?;
    let route = navigation::choose(&job, index, &reviewed_url)?;
    navigation::stage(&state.database, &id, &job, route)
}

#[tauri::command]
pub fn pilot_search(
    window: WebviewWindow,
    state: State<'_, AppState>,
    id: Uuid,
    term: String,
    source_hash: String,
) -> Result<Value, String> {
    floating::session_owner(&window, &state, id)?;
    ready(&state)?;
    let _lock = RUN.try_lock().map_err(|_| "Wait for the current step.")?;
    let id = id.to_string();
    let job = view(&state.database, &id)?;
    if job["result"]["sourceHash"] != source_hash.as_str() {
        return Err("The page changed. Review the search again.".into());
    }
    let route = navigation::search_route(&job, term.trim())?;
    navigation::stage(&state.database, &id, &job, route)
}

#[tauri::command]
pub fn pilot_back(
    window: WebviewWindow,
    state: State<'_, AppState>,
    id: Uuid,
) -> Result<Value, String> {
    floating::session_owner(&window, &state, id)?;
    ready(&state)?;
    let _lock = RUN.try_lock().map_err(|_| "Wait for the current step.")?;
    let id = id.to_string();
    let job = view(&state.database, &id)?;
    let route = navigation::previous(&job)?;
    navigation::stage(&state.database, &id, &job, route)
}

pub(crate) fn authorized(db: &Database, approval: &str, url: &Url) -> bool {
    db.with_connection(|conn| {
        Ok(enabled(conn)?
            && conn
                .prepare(
                    "SELECT 1 FROM pilot_approvals a JOIN pilot_sessions s ON s.id=a.session_id
         WHERE a.id=?1 AND a.url=?2 AND a.consumed=0 AND s.phase='working'
         AND a.url=CASE a.action WHEN 'download' THEN s.selected ELSE s.url END
         AND (a.decision='once' OR (a.action='read' AND a.decision='always'))",
                )?
                .exists(params![approval, url.as_str()])?)
    })
    .unwrap_or(false)
}

#[tauri::command]
pub async fn pilot_decide(
    window: WebviewWindow,
    state: State<'_, AppState>,
    id: Uuid,
    action: String,
    reviewed_url: String,
    decision: String,
    preview: Option<crate::mcp::browser::Selection>,
    dark: Option<bool>,
) -> Result<Value, String> {
    floating::session_owner(&window, &state, id)?;
    let _running = RUN
        .try_lock()
        .map_err(|_| "Another Pilot job is running.")?;
    ready(&state)?;
    let id = id.to_string();
    let db = state.database.clone();
    let job = view(&db, &id)?;
    if job["phase"] != action
        || !matches!(action.as_str(), "read" | "download")
        || !matches!(decision.as_str(), "once" | "always" | "deny")
        || (action == "download" && decision == "always")
        || (preview.is_some() && (action != "read" || decision != "once"))
    {
        return Err("Return to the current approval card.".into());
    }
    let term = job["result"]["pendingTerm"].as_str();
    let sheet = sheet::reviewed(&job, &action, &decision, preview.is_some())?;
    let url = if let Some(sheet) = &sheet {
        sheet.target()?
    } else if let Some(term) = term {
        if action != "read"
            || decision == "always"
            || (decision != "deny" && !preview.as_ref().is_some_and(|p| p.page))
        {
            return Err("A register search needs a separate page approval.".into());
        }
        let destination = search::proposed(&job["result"], term)?;
        if job["url"] != destination.as_str() {
            return Err("Review the proposed search again.".into());
        }
        destination
    } else {
        read::address(
            job[if action == "read" { "url" } else { "selected" }]
                .as_str()
                .ok_or("Choose a document.")?,
        )?
    };
    if url.as_str() != reviewed_url {
        return Err("The destination changed. Review the current address.".into());
    }
    let receipt = Uuid::new_v4().to_string();
    let denied = decision == "deny";
    db.with_connection(|conn| {
        let tx = conn.transaction()?;
        if tx.execute(
            "UPDATE pilot_sessions SET phase=?3 WHERE id=?1 AND phase=?2 AND
               (CASE WHEN ?2='download' THEN selected ELSE url END)=?4",
            params![
                id,
                action,
                if denied { "stopped" } else { "working" },
                url.as_str()
            ],
        )? != 1
        {
            return Err(rusqlite::Error::QueryReturnedNoRows);
        }
        tx.execute(
            "INSERT INTO pilot_approvals(id,session_id,action,url,decision) VALUES(?1,?2,?3,?4,?5)",
            params![receipt, id, action, url.as_str(), decision],
        )?;
        if denied {
            tx.execute("UPDATE pilot_approvals SET consumed=1 WHERE id=?1",[&receipt])?;
            tx.execute("INSERT INTO pilot_steps(session_id,action,target,result) VALUES(?1,'stopped',?2,'Declined in the Pilot panel.')",
                params![id,url.as_str()])?;
        } else {
            let permission = if action == "download" {
                "Approved one PDF download to the Library."
            } else if sheet.is_some() {
                "Approved one read of the selected Excel range."
            } else if term.is_some() {
                "Approved one search on the public register."
            } else if decision == "always" {
                "Approved reading this site. Each download still needs approval."
            } else {
                "Approved one read of this page."
            };
            tx.execute(
                "INSERT INTO pilot_steps(session_id,action,target,result) VALUES(?1,'approval',?2,?3)",
                params![id,url.as_str(),permission],
            )?;
        }
        if !denied && sheet.is_some() && job["result"]["sheet"]["scroll"] == true {
            tx.execute(
                "INSERT INTO pilot_steps(session_id,action,target,result) VALUES(?1,'scroll approval',?2,?3)",
                params![id, url.as_str(), "Approved scrolling to the range endpoints for this read."],
            )?;
        }
        if !denied && sheet.is_some() && job["result"]["sheet"]["image"] == true {
            tx.execute(
                "INSERT INTO pilot_steps(session_id,action,target,result) VALUES(?1,'preview approval',?2,?3)",
                params![id, url.as_str(), "Approved one range image and a local Windows OCR comparison."],
            )?;
        }
        if let Some(choice) = &preview {
            if choice.command_hash.len() != 64
                || !crate::mcp::browser::available(&tx)?.iter().any(|v| {
                    v["id"] == choice.id.to_string()
                        && v["commandHash"] == choice.command_hash.as_str()
                        && (!choice.page || v["canReadPage"] == true)
                })
            {
                return Err(rusqlite::Error::QueryReturnedNoRows);
            }
            tx.execute(
                "INSERT INTO pilot_steps(session_id,action,target,result)
            VALUES(?1,'preview approval',?2,?3)",
                params![
                    id,
                    url.as_str(),
                    format!(
                        "One isolated {} approved for Playwright {} · {}",
                        if term.is_some() {
                            "public search"
                        } else if choice.page {
                            "page view"
                        } else {
                            "extract preview"
                        },
                        choice.id,
                        choice.command_hash
                    )
                ],
            )?;
        }
        if decision == "always" {
            tx.execute(
                "INSERT OR IGNORE INTO pilot_permissions(host) VALUES(?1)",
                [url.host_str()],
            )?;
        }
        tx.commit()
    })
    .map_err(err)?;
    if denied {
        floating::finish(&id);
        return view(&db, &id);
    }
    let outcome = read::retrieve(
        db.clone(),
        &id,
        &url,
        &receipt,
        &action,
        &job,
        preview,
        sheet.map(|selection| (selection, dark.unwrap_or(false))),
    )
    .await;
    if let Err(reason) = outcome {
        db.with_connection(|conn| {
            let tx = conn.transaction()?;
            tx.execute(
                "UPDATE pilot_approvals SET consumed=1 WHERE id=?1",
                [receipt],
            )?;
            // A pause already returned control and logged the interruption.
            if tx.execute(
                "UPDATE pilot_sessions SET failures=failures+1,
                    phase=CASE WHEN failures>=1 OR ?3 THEN 'blocked' ELSE ?2 END
                    WHERE id=?1 AND phase IN ('working','importing')",
                params![id, action, reason.starts_with("This step needs you")],
            )? == 1
            {
                tx.execute(
                    "INSERT INTO pilot_steps(session_id,action,target,result) VALUES(?1,?2,?3,?4)",
                    params![id, action, url.as_str(), reason],
                )?;
            }
            tx.commit()
        })
        .map_err(err)?;
    }
    let result = view(&db, &id)?;
    if matches!(
        result["phase"].as_str(),
        Some("done" | "blocked" | "stopped")
    ) {
        floating::finish(&id);
    }
    Ok(result)
}

#[tauri::command]
pub fn pilot_resume(
    window: WebviewWindow,
    state: State<'_, AppState>,
    id: Uuid,
) -> Result<Value, String> {
    floating::session_owner(&window, &state, id)?;
    let _running = RUN
        .try_lock()
        .map_err(|_| "Wait for the last request to finish.")?;
    ready(&state)?;
    let id = id.to_string();
    state
        .database
        .with_connection(|db| {
            db.execute(
                "UPDATE pilot_sessions SET phase=CASE WHEN selected IS NOT NULL THEN 'download'
            WHEN json_extract(result,'$.source')=url AND json_type(result,'$.links')='array' THEN 'choose' ELSE 'read' END WHERE id=?1 AND phase='paused'",
                [&id],
            )
        })
        .map_err(err)?;
    view(&state.database, &id)
}

#[tauri::command]
pub fn pilot_pause(state: State<'_, AppState>, id: Uuid, stop: bool) -> Result<Value, String> {
    let id = id.to_string();
    return_control(&state.database, &id, stop)?;
    view(&state.database, &id)
}

fn return_control(db: &Database, id: &str, stop: bool) -> Result<(), String> {
    db.with_connection(|db|{
        let tx=db.transaction()?;
        let phase=if stop{"stopped"}else{"paused"};
        let changed=tx.execute("UPDATE pilot_sessions SET phase=?2 WHERE id=?1 AND (phase IN ('read','download','working','choose') OR (phase='paused' AND ?2='stopped'))",
            params![id,phase])?;
        if changed>0{
            tx.execute("UPDATE pilot_approvals SET consumed=1 WHERE session_id=?1",[id])?;
            tx.execute("INSERT INTO pilot_steps(session_id,action,target,result) VALUES(?1,?2,'Panel','Control returned to you')",params![id,phase])?;
        }
        tx.commit()
    }).map_err(err)?;
    if stop {
        floating::finish(id);
    }
    Ok(())
}

#[tauri::command]
pub async fn pilot_dictate(state: State<'_, AppState>, pcm: Vec<i16>) -> Result<String, String> {
    ready(&state)?;
    if pcm.is_empty() || pcm.len() > voice::SAMPLE_RATE * 30 {
        return Err("Hold to speak for up to 30 seconds.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let engine = voice::load(&workspace::root()?.join("models/voice"), 1)?;
        engine.recognition.text(
            &pcm.iter()
                .map(|v| f32::from(*v) / 32768.)
                .collect::<Vec<_>>(),
        )
    })
    .await
    .map_err(err)?
}
