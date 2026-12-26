//! During a Pilot session, detect two separate Escape presses even if another
//! window has focus. Never register a system hotkey or suppress another app's
//! input. No other key state, text, pointer coordinates or key history is read.
#[cfg(any(windows, test))]
use std::time::{Duration, Instant};

#[cfg(any(windows, test))]
struct Escape {
    down: bool,
    first: Option<Instant>,
}

#[cfg(any(windows, test))]
impl Escape {
    fn press(&mut self, down: bool, now: Instant) -> Option<bool> {
        let pressed = down && !self.down;
        self.down = down;
        if !pressed {
            return None;
        }
        let stop = self.first.is_some_and(|previous| {
            now.saturating_duration_since(previous) < Duration::from_millis(1200)
        });
        self.first = if stop { None } else { Some(now) };
        Some(stop)
    }
}

#[cfg(windows)]
mod session {
    use super::*;
    use crate::{Database, contracts::WorkspaceId};
    use std::sync::{Arc, Mutex};
    use tauri::{Emitter, WebviewWindow};
    use tokio_util::sync::CancellationToken;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE};

    static ACTIVE: Mutex<Option<(String, CancellationToken)>> = Mutex::new(None);

    fn escape_down() -> bool {
        // SAFETY: the API takes a virtual key constant and no pointers. Only
        // use the high bit for the current pressed state, never prior activity.
        unsafe { GetAsyncKeyState(i32::from(VK_ESCAPE.0)) < 0 }
    }

    pub(crate) fn end(id: Option<&str>) {
        let mut active = ACTIVE.lock().unwrap_or_else(|error| error.into_inner());
        if active
            .as_ref()
            .is_some_and(|(current, _)| id.is_none_or(|v| v == current))
            && let Some((_, token)) = active.take()
        {
            token.cancel();
        }
    }

    pub(crate) fn begin(window: WebviewWindow, db: Arc<Database>, id: String) {
        let token = CancellationToken::new();
        if let Some((_, previous)) = ACTIVE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .replace((id.clone(), token.clone()))
        {
            previous.cancel();
        }
        let mut key = Escape {
            down: escape_down(),
            first: None,
        };
        tauri::async_runtime::spawn(async move {
            loop {
                tokio::select! {
                    _=token.cancelled()=>break,
                    _=tokio::time::sleep(Duration::from_millis(24))=>{}
                }
                if token.is_cancelled() || db.active_workspace() != WorkspaceId::Primary {
                    break;
                }
                let Some(stop) = key.press(escape_down(), Instant::now()) else {
                    continue;
                };
                if super::super::return_control(&db, &id, stop).is_err() {
                    break;
                }
                let phase = db.with_connection(|conn| {
                    conn.query_row("SELECT phase FROM pilot_sessions WHERE id=?1", [&id], |r| {
                        r.get::<_, String>(0)
                    })
                });
                let Ok(phase) = phase else { break };
                if matches!(phase.as_str(), "paused" | "stopped") {
                    let _ =
                        window.emit("pilot-handback", serde_json::json!({"id":id,"phase":phase}));
                }
                if matches!(phase.as_str(), "done" | "stopped" | "blocked") {
                    break;
                }
            }
            if !token.is_cancelled() {
                end(Some(&id));
            }
        });
    }
}

#[cfg(windows)]
pub(crate) use session::{begin, end};

#[cfg(not(windows))]
pub(super) fn begin(_: tauri::WebviewWindow, _: std::sync::Arc<crate::Database>, _: String) {}
#[cfg(not(windows))]
pub(crate) fn end(_: Option<&str>) {}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn holding_escape_does_not_count_as_two_presses() {
        let mut key = Escape {
            down: false,
            first: None,
        };
        let start = Instant::now();
        let at = |millis| start + Duration::from_millis(millis);
        assert_eq!(key.press(true, start), Some(false));
        assert_eq!(key.press(true, at(100)), None);
        assert_eq!(key.press(false, at(200)), None);
        assert_eq!(key.press(true, at(1700)), Some(false));
        assert_eq!(key.press(false, at(1740)), None);
        assert_eq!(key.press(true, at(1800)), Some(true));
    }
}
