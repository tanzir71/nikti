//! A local preview may synthesize only the immutable opening for a saved
//! plan. It has no transport or recording capability.
use super::{Plan, err, guard};
use crate::AppState;
use tauri::{State, WebviewWindow, ipc::Response};
use uuid::Uuid;

pub(super) use crate::voice::speaking::{selected, voices};

pub(super) fn profile(state: &AppState) -> Result<serde_json::Value, String> {
    if state.database.active_workspace() != crate::contracts::WorkspaceId::Primary {
        return Ok(serde_json::Value::Null);
    }
    let count = voices();
    let voice = state
        .database
        .with_connection(|db| selected(db, count))
        .map_err(err)?;
    Ok(serde_json::json!({"index":voice,"count":count}))
}

fn focus(window: &WebviewWindow, state: &AppState) -> Result<(), String> {
    state.require_primary_workspace()?;
    if window.label() != "main" || !window.is_focused().map_err(err)? {
        return Err("Return to the call plan.".into());
    }
    Ok(())
}

#[tauri::command]
pub fn call_choose_voice(
    window: WebviewWindow,
    state: State<'_, AppState>,
    index: u32,
) -> Result<(), String> {
    focus(&window, &state)?;
    if index >= voices() {
        return Err("Choose a built-in synthetic voice.".into());
    }
    state
        .database
        .with_connection(|db| {
            db.execute(
                "INSERT OR REPLACE INTO app_metadata(key,value) VALUES('agent_voice',?1)",
                [index.to_string()],
            )
        })
        .map(|_| ())
        .map_err(err)
}

fn opening(state: &AppState, id: Uuid, expected: &str, index: u32) -> Result<String, String> {
    let count = voices();
    if count == 0 {
        return Err("Install the speaking voice pack first.".into());
    }
    let (encoded,voice)=state.database.with_connection(|db|{
        let raw=db.query_row(
            "SELECT plan FROM calls WHERE id=?1 AND kind='agent' AND status='planned' AND started_at IS NULL",
            [id.to_string()],|row|row.get::<_,String>(0)
        )?;
        Ok((raw,selected(db,count)?))
    }).map_err(|_|"Reopen the saved call plan.")?;
    let plan: Plan = serde_json::from_str(&encoded).map_err(err)?;
    if guard::number(&plan.callback).is_none()
        || plan.analyst.chars().any(char::is_control)
        || plan.analyst.len() > 120
    {
        return Err("Check the callback number and analyst name before previewing.".into());
    }
    let line = guard::opening(&plan);
    if line != expected || voice != index {
        return Err("The plan or voice changed. Reopen the call plan.".into());
    }
    Ok(line)
}

#[cfg(feature = "agent-voice")]
fn synthesize(index: u32, line: &str) -> Result<Vec<u8>, String> {
    use crate::{
        voice::{self, Speech},
        workspace,
    };
    let dir = workspace::root()?.join("models/agent-voice");
    let model = voice::speaking::Kokoro::load(&dir, index as i32)?;
    let pcm = model.render(line)?;
    Ok(voice::speaking::wave(pcm))
}
#[cfg(not(feature = "agent-voice"))]
fn synthesize(_: u32, _: &str) -> Result<Vec<u8>, String> {
    Err("This build has no speaking voice.".into())
}

#[tauri::command]
pub async fn call_opening_preview(
    window: WebviewWindow,
    state: State<'_, AppState>,
    id: Uuid,
    index: u32,
    expected: String,
) -> Result<Response, String> {
    static PREVIEW: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _guard = PREVIEW
        .try_lock()
        .map_err(|_| "A preview is already being prepared.")?;
    focus(&window, &state)?;
    let line = opening(&state, id, &expected, index)?;
    let bytes = tauri::async_runtime::spawn_blocking(move || synthesize(index, &line))
        .await
        .map_err(err)??;
    focus(&window, &state)?;
    opening(&state, id, &expected, index)?;
    Ok(Response::new(bytes))
}
