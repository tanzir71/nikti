//! Bound to a single approved transfer. Nothing runs while Pilot is idle.
//! Windows reports an input timestamp. We never receive keystrokes, pointer
//! coordinates, window titles or an input history.
use super::{Database, Url, authorized, return_control};
use std::time::Duration;

#[cfg(target_os = "windows")]
fn activity() -> Option<u32> {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    let mut info = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: this synchronous call fills the initialized struct on our stack.
    unsafe { GetLastInputInfo(&mut info) }
        .as_bool()
        .then_some(info.dwTime)
}

#[cfg(not(target_os = "windows"))]
fn activity() -> Option<u32> {
    // Other platforms rely on the panel's trusted input and blur handlers.
    Some(0)
}

#[derive(Clone, Copy)]
pub(super) struct Watch {
    start: Option<u32>,
}
impl Watch {
    pub(super) fn begin() -> Self {
        Self { start: activity() }
    }

    pub(super) fn check(&self, db: &Database, id: &str) -> Result<(), String> {
        if self.start.is_none() || self.start != activity() {
            return_control(db, id, false)?;
            return Err("Retrieval paused. Resume to review the step again.".into());
        }
        Ok(())
    }

    pub(super) async fn interrupted(
        &self,
        db: &Database,
        id: &str,
        approval: &str,
        url: &Url,
    ) -> String {
        let mut tick = 0u8;
        loop {
            if let Err(reason) = self.check(db, id) {
                return reason;
            }
            // A stop from the panel consumes the receipt. Drop a stalled DNS
            // lookup or response even when it never yields another chunk.
            if tick == 0 && !authorized(db, approval, url) {
                return "Retrieval interrupted.".into();
            }
            tick = (tick + 1) % 4;
            tokio::time::sleep(Duration::from_millis(12)).await;
        }
    }
}
