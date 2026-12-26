//! A recording owns its input device. Only the recorder receives samples.
//! The main window receives a level meter and completed turn count.
use serde::Deserialize;
use std::sync::atomic::{AtomicU64, Ordering};

#[cfg(windows)]
mod wasapi;
#[cfg(windows)]
pub(super) use wasapi::Loopback;

static PAGE: AtomicU64 = AtomicU64::new(0);
pub(super) fn page() -> u64 {
    PAGE.load(Ordering::Acquire)
}
pub(super) fn invalidate() {
    PAGE.fetch_add(1, Ordering::AcqRel);
}

#[derive(Deserialize, PartialEq, Eq, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Action {
    Resume,
    Read,
    Pause,
}

#[cfg(not(windows))]
pub(super) struct Loopback;
#[cfg(not(windows))]
impl Loopback {
    pub(super) fn prepare(_: u64) -> Result<Self, String> {
        Err("Windows playback capture is unavailable here. Use the system picker.".into())
    }
    pub(super) fn step(&mut self, _: Action) -> Result<Vec<i16>, String> {
        Err("Windows playback capture is unavailable here.".into())
    }
}
