//! Optional local synthetic voice. No reference recording or runtime
//! model path is accepted from the WebView.
use rusqlite::{Connection, OptionalExtension};
use std::path::Path;
#[cfg(feature = "agent-voice")]
mod kokoro;
#[cfg(feature = "agent-voice")]
mod turn;
#[cfg(feature = "agent-voice")]
pub use kokoro::Kokoro;
#[cfg(feature = "agent-voice")]
pub use turn::SmartTurn;

pub const FILES: [&str; 5] = [
    "kokoro.onnx",
    "voices.bin",
    "tokens.txt",
    "espeak-ng-data.zip",
    "smart-turn-v3.onnx",
];

pub(crate) fn limit(name: &str) -> u64 {
    let mib = match name {
        "kokoro.onnx" => 512,
        "voices.bin" => 256,
        "tokens.txt" => 4,
        "espeak-ng-data.zip" => 32,
        "smart-turn-v3.onnx" => 128,
        _ => 0,
    };
    mib * 1024 * 1024
}

pub fn installed(dir: &Path) -> bool {
    FILES
        .iter()
        .chain(std::iter::once(&"sha256.json"))
        .all(|name| dir.join(name).is_file())
}

pub fn available() -> Result<(), String> {
    #[cfg(feature = "agent-voice")]
    {
        crate::onnx::runtime_path().map(|_| ())
    }
    #[cfg(not(feature = "agent-voice"))]
    {
        Err("This build has no synthetic voice or turn detector.".into())
    }
}

#[cfg(feature = "agent-voice")]
pub(crate) fn validate(dir: &Path) -> Result<(), String> {
    use super::{Speech, TurnDetection};
    let mut end = SmartTurn::load(dir)?;
    // Exercise the tensor contract before publishing a pack. No sound device
    // is opened and no output is retained.
    end.end(&[0.0; 320])?;
    let voice = Kokoro::load(dir, 0)?;
    voice.render("Thank you.")?;
    if !(1..=512).contains(&voice.voices()) {
        return Err("The voice bank has an unsupported speaker count.".into());
    }
    std::fs::write(dir.join("speakers.json"), voice.voices().to_string())
        .map_err(|e| e.to_string())?;
    Ok(())
}
#[cfg(not(feature = "agent-voice"))]
pub(crate) fn validate(_dir: &Path) -> Result<(), String> {
    available()
}

#[cfg(feature = "agent-voice")]
fn verified(dir: &Path, name: &str) -> Result<Vec<u8>, String> {
    crate::model_packs::verified_file(crate::model_packs::Kind::AgentVoice, dir, name, limit(name))
}

// Both the immutable call opening and Pilot status cues use the selected
// built-in voice. No reference recording or external service is involved.
pub(crate) fn voices() -> u32 {
    let Ok(root) = crate::workspace::root() else {
        return 0;
    };
    let dir = root.join("models/agent-voice");
    if available().is_err() || !installed(&dir) {
        return 0;
    }
    crate::model_packs::manifest::<u32>(&dir.join("speakers.json"))
        .ok()
        .filter(|&n| (1..=512).contains(&n))
        .unwrap_or(0)
}

pub(crate) fn selected(conn: &Connection, count: u32) -> rusqlite::Result<u32> {
    let index = conn
        .query_row(
            "SELECT value FROM app_metadata WHERE key='agent_voice'",
            [],
            |r| r.get::<_, String>(0),
        )
        .optional()?
        .and_then(|v| v.parse::<u32>().ok())
        .filter(|&i| i < count)
        .unwrap_or(0);
    Ok(index)
}

#[cfg(feature = "agent-voice")]
pub(crate) fn wave(pcm: Vec<i16>) -> Vec<u8> {
    let mut bytes = super::wav_header((pcm.len() * 2) as u32, 1).to_vec();
    bytes.reserve(pcm.len() * 2);
    for sample in pcm {
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
    bytes
}
