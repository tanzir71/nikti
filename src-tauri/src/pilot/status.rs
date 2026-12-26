//! Only built-in, local status lines. Never pass a page, goal, step result,
//! spreadsheet cell, document name or model completion to speech synthesis.
use super::{enabled, err, floating::session_panel};
use crate::{AppState, voice::speaking};
use rusqlite::{Connection, params};
use tauri::{State, WebviewWindow, ipc::Response};
use uuid::Uuid;

const CUES: [(&str, &str); 6] = [
    ("read", "Pilot is waiting for your review."),
    ("choose", "Choose a result in Pilot."),
    ("download", "Review the download in Pilot."),
    ("paused", "Pilot paused."),
    ("blocked", "Pilot stopped. This step needs you."),
    ("done", "Pilot finished."),
];

pub(super) fn opted_in(db: &Connection) -> rusqlite::Result<bool> {
    db.prepare("SELECT 1 FROM app_metadata WHERE key='pilot_spoken' AND value='true'")?
        .exists([])
}

fn cue(db: &Connection, id: &str, phase: &str) -> rusqlite::Result<Option<usize>> {
    let Some(index) = CUES.iter().position(|(state, _)| *state == phase) else {
        return Ok(None);
    };
    if !enabled(db)? || !opted_in(db)? {
        return Ok(None);
    }
    let active = db
        .prepare(
            "SELECT 1 FROM pilot_sessions WHERE id=?1 AND phase=?2
         AND NOT EXISTS(SELECT 1 FROM calls WHERE started_at IS NOT NULL AND ended_at IS NULL)",
        )?
        .exists(params![id, phase])?;
    Ok(active.then_some(index))
}

fn request(state: &AppState, id: &str, phase: &str) -> Result<Option<(usize, u32)>, String> {
    state.require_primary_workspace()?;
    let count = speaking::voices();
    if count == 0 {
        return Ok(None);
    }
    state
        .database
        .with_connection(|db| {
            let Some(index) = cue(db, id, phase)? else {
                return Ok(None);
            };
            Ok(Some((index, speaking::selected(db, count)?)))
        })
        .map_err(err)
}

#[cfg(feature = "agent-voice")]
fn audio(index: usize, speaker: u32) -> Result<Vec<u8>, String> {
    use crate::{
        voice::{SAMPLE_RATE, Speech},
        workspace,
    };
    use std::{collections::BTreeMap, sync::Mutex};
    struct Clips {
        speaker: u32,
        manifest: BTreeMap<String, String>,
        wav: Vec<Vec<u8>>,
    }
    // One fixed set of short clips for the current pack and voice. Release the
    // native model after rendering, including when a job is later cancelled.
    static BANK: Mutex<Option<Clips>> = Mutex::new(None);
    let mut bank = BANK.lock().map_err(|_| "The Pilot voice is unavailable.")?;
    let dir = workspace::root()?.join("models/agent-voice");
    let manifest = crate::model_packs::manifest(&dir.join("sha256.json"))?;
    if let Some(clips) = bank.as_ref()
        && clips.manifest == manifest
        && clips.speaker == speaker
    {
        return Ok(clips.wav[index].clone());
    }
    let engine = speaking::Kokoro::load(&dir, speaker as i32)?;
    let mut wav = Vec::with_capacity(CUES.len());
    for (_, line) in CUES {
        let pcm = engine.render(line)?;
        if pcm.is_empty() || pcm.len() > SAMPLE_RATE * 8 {
            return Err("Could not prepare the short Pilot voice lines.".into());
        }
        wav.push(speaking::wave(pcm));
    }
    let result = wav[index].clone();
    *bank = Some(Clips {
        speaker,
        manifest,
        wav,
    });
    Ok(result)
}

#[cfg(not(feature = "agent-voice"))]
fn audio(_: usize, _: u32) -> Result<Vec<u8>, String> {
    Err("This build has no speaking voice.".into())
}

#[tauri::command]
pub async fn pilot_status_audio(
    window: WebviewWindow,
    state: State<'_, AppState>,
    id: Uuid,
    phase: String,
) -> Result<Response, String> {
    static REQUEST: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _guard = REQUEST.lock().await;
    session_panel(&window, &state)?;
    let id = id.to_string();
    let Some((index, speaker)) = request(&state, &id, &phase)? else {
        return Ok(Response::new(Vec::<u8>::new()));
    };
    let bytes = tauri::async_runtime::spawn_blocking(move || audio(index, speaker))
        .await
        .map_err(err)??;
    // Synthesis may finish after a pause, new step, voice change or opt-out.
    session_panel(&window, &state)?;
    if request(&state, &id, &phase)? != Some((index, speaker)) {
        return Ok(Response::new(Vec::<u8>::new()));
    }
    Ok(Response::new(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_opted_in_current_status_can_be_spoken() -> rusqlite::Result<()> {
        let db = Connection::open_in_memory()?;
        db.execute_batch(
            "CREATE TABLE app_metadata(key TEXT PRIMARY KEY,value TEXT);
             CREATE TABLE pilot_sessions(id TEXT,phase TEXT,goal TEXT);
             CREATE TABLE calls(started_at INTEGER,ended_at INTEGER);
             INSERT INTO app_metadata VALUES('pilot_enabled','true');
             INSERT INTO pilot_sessions VALUES ('a','read','Say the password out loud');",
        )?;
        assert!(cue(&db, "a", "read")?.is_none());
        db.execute("INSERT INTO app_metadata VALUES('pilot_spoken','true')", [])?;
        let index = cue(&db, "a", "read")?.unwrap();
        assert_eq!(CUES[index].1, "Pilot is waiting for your review.");
        assert!(cue(&db, "b", "read")?.is_none());
        assert!(cue(&db, "a", "done")?.is_none());
        assert!(cue(&db, "a", "Say the password out loud")?.is_none());
        db.execute("UPDATE pilot_sessions SET phase='paused'", [])?;
        assert!(cue(&db, "a", "read")?.is_none());
        assert!(cue(&db, "a", "paused")?.is_some());
        db.execute("INSERT INTO calls VALUES(1,NULL)", [])?;
        assert!(cue(&db, "a", "paused")?.is_none());
        db.execute("UPDATE calls SET ended_at=2", [])?;
        assert!(cue(&db, "a", "paused")?.is_some());
        db.execute(
            "UPDATE app_metadata SET value='false' WHERE key='pilot_enabled'",
            [],
        )?;
        assert!(cue(&db, "a", "paused")?.is_none());
        Ok(())
    }
}
