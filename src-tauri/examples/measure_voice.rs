//! Developer-only benchmark. Read the bundled fixture and local models without
//! starting Tauri, opening an audio device or touching any call recordings.
use nikti_lib::voice;
use std::time::Instant;

const BRIEFING: &[u8] = include_bytes!("../sample/briefing.pcm");
const BLOCK: usize = 4096; // Same mono block size as the capture worklet.

fn main() -> Result<(), String> {
    let dir = voice::installed_models()?;
    let pcm: Vec<_> = BRIEFING
        .chunks_exact(2)
        .map(|s| i16::from_le_bytes([s[0], s[1]]))
        .collect();
    let audio = pcm.len() as f64 / voice::SAMPLE_RATE as f64;
    if audio == 0.0 || !BRIEFING.len().is_multiple_of(2) {
        return Err("Missing or truncated speech fixture.".into());
    }
    let start = Instant::now();
    let mut engine = voice::load(&dir, 1)?;
    let load = start.elapsed().as_secs_f64();
    let start = Instant::now();
    let mut turns = Vec::new();
    for block in pcm.chunks(BLOCK) {
        turns.extend(engine.transcribe(block, false)?);
    }
    turns.extend(engine.transcribe(&[], true)?);
    let elapsed = start.elapsed().as_secs_f64();
    if turns.is_empty() {
        return Err("No speech was recognized. A real-time factor cannot be reported.".into());
    }
    for turn in turns {
        println!("{}–{} ms    {}", turn.start_ms, turn.end_ms, turn.text);
    }
    println!("CPU · 2 recognition threads · 1 VAD thread");
    println!(
        "Load {load:.3}s · audio {audio:.3}s · decode {elapsed:.3}s · RTF {:.3}",
        elapsed / audio
    );
    Ok(())
}
