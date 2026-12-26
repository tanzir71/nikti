//! Playback is by call and transcript turn. No webview-supplied paths or
//! ranges. Return only the selected excerpt after checking the archive hash.
use super::{AppState, err, folder, voice};
use rusqlite::params;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{BufReader, Read},
    path::Path,
};
use tauri::{State, WebviewWindow, ipc::Response};
use uuid::Uuid;

const MAX_MS: u64 = 30_000;

#[tauri::command]
pub async fn call_excerpt(
    window: WebviewWindow,
    state: State<'_, AppState>,
    id: Uuid,
    turn: Uuid,
) -> Result<Response, String> {
    state.require_portfolio()?;
    if window.label() != "main" || !window.is_focused().map_err(err)? {
        return Err("Return to the call transcript to play audio.".into());
    }
    let scope = state.database.active_workspace();
    let path = folder(&state, id)?.join("audio.wav");
    let (start, end, channels, digest) = state
        .database
        .with_connection(|db| {
            db.query_row(
                "SELECT t.start_ms,t.end_ms,r.channels,r.sha256 FROM calls c
         JOIN call_recordings r ON r.call_id=c.id
         JOIN call_turns t ON t.call_id=c.id
         JOIN call_events e ON e.call_id=c.id AND e.id=r.consent_event
         WHERE c.id=?1 AND t.id=?2 AND c.status='ended' AND c.consent_at IS NOT NULL
         AND e.kind IN ('consent','rights_confirmed') AND t.end_ms>t.start_ms
         AND (t.marker IS NULL OR t.marker='Answer captured')",
                params![id.to_string(), turn.to_string()],
                |row| {
                    Ok((
                        row.get::<_, u64>(0)?,
                        row.get::<_, u64>(1)?,
                        row.get::<_, u16>(2)?,
                        row.get::<_, String>(3)?,
                    ))
                },
            )
        })
        .map_err(|_| "No audio is available for this entry.")?;
    let bytes =
        tauri::async_runtime::spawn_blocking(move || excerpt(&path, start, end, channels, &digest))
            .await
            .map_err(err)??;
    if state.database.active_workspace() != scope
        || !window.is_focused().map_err(err)?
        || !state
            .database
            .with_connection(|db| {
                db.prepare("SELECT 1 FROM call_recordings WHERE call_id=?1")?
                    .exists([id.to_string()])
            })
            .map_err(err)?
    {
        return Err("Playback cancelled.".into());
    }
    Ok(Response::new(bytes))
}

fn excerpt(
    path: &Path,
    start: u64,
    end: u64,
    channels: u16,
    digest: &str,
) -> Result<Vec<u8>, String> {
    let error = "This recording does not match the saved call.";
    let meta = path.symlink_metadata().map_err(err)?;
    if !matches!(channels, 1 | 2)
        || !meta.is_file()
        || !(45..=u32::MAX as u64).contains(&meta.len())
    {
        return Err(error.into());
    }
    let payload = meta.len() - 44;
    let stride = 2 * u64::from(channels) * (voice::SAMPLE_RATE as u64 / 1000);
    let from = start.checked_mul(stride).ok_or(error)?;
    let to = end
        .min(start.saturating_add(MAX_MS))
        .saturating_mul(stride)
        .min(payload);
    if from >= to || !payload.is_multiple_of(2 * u64::from(channels)) {
        return Err(error.into());
    }
    let mut input = BufReader::new(fs::File::open(path).map_err(err)?);
    let mut header = [0_u8; 44];
    input.read_exact(&mut header).map_err(err)?;
    if header != voice::wav_header(payload as u32, channels) {
        return Err(error.into());
    }

    // Stream through the file once. Only the requested bytes go into memory,
    // including when the original webcast is several hours long.
    let mut sha = Sha256::new();
    sha.update(header);
    let mut out = voice::wav_header((to - from) as u32, channels).to_vec();
    let mut buf = [0_u8; 65536];
    let mut offset = 0;
    while offset < payload {
        let len = (payload - offset).min(buf.len() as u64) as usize;
        input.read_exact(&mut buf[..len]).map_err(err)?;
        sha.update(&buf[..len]);
        let low = from.max(offset);
        let high = to.min(offset + len as u64);
        if low < high {
            out.extend_from_slice(&buf[(low - offset) as usize..(high - offset) as usize]);
        }
        offset += len as u64;
    }
    if hex::encode(sha.finalize()) != digest || input.read(&mut buf[..1]).map_err(err)? != 0 {
        return Err(error.into());
    }
    Ok(out)
}
