//! Kokoro uses local path-based model loading. Materialize only the checked
//! bytes in a fresh directory. The synthesizer never receives a reference voice.
use crate::voice::{SAMPLE_RATE, Speech};
use sherpa_onnx::{GenerationConfig, OfflineTts, OfflineTtsConfig};
use std::{
    fs,
    io::{Cursor, Read},
    path::Path,
};
use tempfile::TempDir;

const BAD_DATA: &str = "Use a ZIP containing only the espeak-ng-data directory.";
const BAD_AUDIO: &str = "Kokoro did not produce usable speech.";
fn error(e: impl ToString) -> String {
    e.to_string()
}

fn unpack(bytes: Vec<u8>, root: &Path) -> Result<(), String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| BAD_DATA)?;
    if archive.is_empty() || archive.len() > 4096 {
        return Err(BAD_DATA.into());
    }
    let mut remaining = 64 * 1024 * 1024u64;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|_| BAD_DATA)?;
        let path = entry.enclosed_name().ok_or(BAD_DATA)?;
        if !path.starts_with("espeak-ng-data")
            || entry.name().len() > 200
            || entry.name().contains(['\\', ':'])
            || entry.is_symlink()
            || path.components().any(|p| {
                let Some(s) = p.as_os_str().to_str() else {
                    return true;
                };
                !matches!(p, std::path::Component::Normal(_))
                    || s.ends_with([' ', '.'])
                    || !s
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b" _+.-".contains(&b))
                    || matches!(
                        s.split('.')
                            .next()
                            .unwrap_or_default()
                            .to_ascii_uppercase()
                            .as_str(),
                        "PRN"
                            | "CON"
                            | "AUX"
                            | "NUL"
                            | "COM1"
                            | "COM2"
                            | "COM3"
                            | "COM4"
                            | "COM5"
                            | "COM6"
                            | "COM7"
                            | "COM8"
                            | "COM9"
                            | "LPT1"
                            | "LPT2"
                            | "LPT3"
                            | "LPT4"
                            | "LPT5"
                            | "LPT6"
                            | "LPT7"
                            | "LPT8"
                            | "LPT9"
                    )
            })
        {
            return Err(BAD_DATA.into());
        }
        if entry.is_dir() {
            continue;
        }
        if !entry.is_file() || entry.size() > remaining || entry.size() > 16 * 1024 * 1024 {
            return Err(BAD_DATA.into());
        }
        let destination = root.join(path);
        fs::create_dir_all(destination.parent().ok_or(BAD_DATA)?).map_err(error)?;
        let mut output = fs::File::create_new(destination).map_err(error)?;
        let size = entry.size();
        if std::io::copy(&mut (&mut entry).take(size + 1), &mut output).map_err(error)? != size {
            return Err(BAD_DATA.into());
        }
        remaining -= size;
    }
    for name in ["phondata", "phonindex", "phontab", "en_dict"] {
        if !root.join("espeak-ng-data").join(name).is_file() {
            return Err(BAD_DATA.into());
        }
    }
    Ok(())
}

pub struct Kokoro {
    synth: OfflineTts,
    voice: i32,
    // Drop only after the native synthesizer releases its files.
    _files: TempDir,
}
impl Kokoro {
    pub fn load(dir: &Path, voice: i32) -> Result<Self, String> {
        let files = tempfile::Builder::new()
            .prefix(".agent-speech-")
            .tempdir_in(dir.parent().ok_or(BAD_DATA)?)
            .map_err(error)?;
        let root = files.path();
        unpack(super::verified(dir, "espeak-ng-data.zip")?, root)?;
        for name in ["kokoro.onnx", "tokens.txt", "voices.bin"] {
            fs::write(root.join(name), super::verified(dir, name)?).map_err(error)?;
        }
        let path = |name: &str| -> Result<Option<String>, String> {
            Ok(Some(
                root.join(name)
                    .to_str()
                    .ok_or("Use a Unicode model path.")?
                    .to_owned(),
            ))
        };
        let mut config = OfflineTtsConfig::default();
        config.model.num_threads = 1;
        config.model.provider = Some("cpu".into());
        config.model.kokoro.model = path("kokoro.onnx")?;
        config.model.kokoro.voices = path("voices.bin")?;
        config.model.kokoro.tokens = path("tokens.txt")?;
        config.model.kokoro.data_dir = path("espeak-ng-data")?;
        config.model.kokoro.length_scale = 1.;
        let synth = OfflineTts::create(&config).ok_or("Could not initialize Kokoro.")?;
        if !(0..synth.num_speakers()).contains(&voice) {
            return Err("Choose a voice supplied by this pack.".into());
        }
        Ok(Self {
            synth,
            voice,
            _files: files,
        })
    }
    pub fn voices(&self) -> i32 {
        self.synth.num_speakers()
    }
}
impl Speech for Kokoro {
    fn render(&self, text: &str) -> Result<Vec<i16>, String> {
        if text.trim().is_empty() || text.len() > 1600 || text.contains('\0') {
            return Err("Check the length and content of the spoken line.".into());
        }
        let options = GenerationConfig {
            sid: self.voice,
            speed: 1.,
            ..Default::default()
        };
        let clip = self
            .synth
            .generate_with_config::<fn(&[f32], f32) -> bool>(text, &options, None)
            .ok_or(BAD_AUDIO)?;
        resample(clip.samples(), clip.sample_rate())
    }
}

// Windowed sinc low-pass before converting the synthetic voice to the
// transport's mono 16 kHz clock. Coefficients repeat on the output phases.
fn resample(input: &[f32], rate: i32) -> Result<Vec<i16>, String> {
    if !(8000..=48000).contains(&rate)
        || input.is_empty()
        || input.len() > rate as usize * 90
        || !input.iter().all(|x| x.is_finite())
        || !input.iter().any(|v| v.abs() > 1e-5)
    {
        return Err(BAD_AUDIO.into());
    }
    let rate = rate as usize;
    let count = (input.len() * SAMPLE_RATE + rate / 2) / rate;
    let pcm = |sample: f32| (sample.clamp(-1., 1.) * 32767.).round() as i16;
    if rate == SAMPLE_RATE {
        return Ok(input.iter().copied().map(pcm).collect());
    }
    let mut output = Vec::with_capacity(count);
    let cutoff = 0.94 * (SAMPLE_RATE as f64 / rate as f64).min(1.);
    let mut kernels = std::collections::HashMap::new();
    const R: i64 = 20;
    for n in 0..count {
        let pos = n * rate;
        let center = (pos / SAMPLE_RATE) as i64;
        let phase = pos % SAMPLE_RATE;
        let kernel = kernels.entry(phase).or_insert_with(|| {
            let frac = phase as f64 / SAMPLE_RATE as f64;
            let mut k = [0f32; 2 * R as usize];
            for (v, index) in k.iter_mut().zip(1 - R..=R) {
                let d = (index as f64 - frac) * std::f64::consts::PI;
                let sinc = if d.abs() < 1e-10 {
                    cutoff
                } else {
                    (cutoff * d).sin() / d
                };
                *v = (sinc * (0.5 + 0.5 * (d / R as f64).cos())) as f32;
            }
            let sum = k.iter().sum::<f32>();
            for v in &mut k {
                *v /= sum;
            }
            k
        });
        let value = kernel
            .iter()
            .zip(1 - R..=R)
            .map(|(w, i)| *w * input[(center + i).clamp(0, input.len() as i64 - 1) as usize])
            .sum::<f32>();
        output.push(pcm(value));
    }
    Ok(output)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserve_duration_and_reject_invalid_synthesis() {
        let data = resample(&[0.25; 2400], 24000).unwrap();
        assert_eq!(data.len(), 1600);
        assert!(data.iter().all(|n| (*n - 8192).abs() <= 1));
        assert!(resample(&[f32::INFINITY], 24000).is_err());
        assert!(resample(&[0.; 160], 16000).is_err());
    }
}
