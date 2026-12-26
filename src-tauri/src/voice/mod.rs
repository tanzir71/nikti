//! Transport-independent, local speech interfaces. The capture adapter delivers
//! signed little-endian PCM at 16 kHz, independently for each channel.
pub mod controls;
pub(crate) mod packs;
pub mod speaking;
use std::path::Path;
pub const SAMPLE_RATE: usize = 16_000;

pub struct Segment {
    pub start: usize,
    pub samples: Vec<f32>,
}
pub trait VoiceDetection {
    fn detected(&self) -> bool {
        false
    }
    fn accept(&mut self, pcm: &[f32], finish: bool) -> Vec<Segment>;
}
pub trait TurnDetection {
    fn end(&mut self, pcm: &[f32]) -> Result<bool, String>;
}
pub trait Transcription {
    fn text(&self, pcm: &[f32]) -> Result<String, String>;
}
pub trait Speech {
    fn render(&self, text: &str) -> Result<Vec<i16>, String>;
}

pub struct Engine {
    pub channels: Vec<Box<dyn VoiceDetection + Send>>,
    pub recognition: Box<dyn Transcription + Send>,
}

pub struct Turn {
    pub channel: usize,
    pub start_ms: usize,
    pub end_ms: usize,
    pub text: String,
}

impl Engine {
    /// Process an interleaved block from the capture adapter. Flush pending
    /// speech with an empty block and finish=true before closing a session.
    pub fn transcribe(&mut self, pcm: &[i16], finish: bool) -> Result<Vec<Turn>, String> {
        let count = self.channels.len();
        if count == 0 || !pcm.len().is_multiple_of(count) {
            return Err("The audio block has incomplete channels.".into());
        }
        let mut turns = Vec::new();
        for (channel, vad) in self.channels.iter_mut().enumerate() {
            let samples: Vec<_> = pcm
                .chunks_exact(count)
                .map(|frame| f32::from(frame[channel]) / 32768.)
                .collect();
            for part in vad.accept(&samples, finish) {
                let text = self.recognition.text(&part.samples)?;
                if !text.is_empty() {
                    turns.push(Turn {
                        channel,
                        start_ms: part.start / (SAMPLE_RATE / 1000),
                        end_ms: (part.start + part.samples.len()) / (SAMPLE_RATE / 1000),
                        text,
                    });
                }
            }
        }
        turns.sort_by_key(|turn| turn.start_ms);
        Ok(turns)
    }
}

pub fn installed_models() -> Result<std::path::PathBuf, String> {
    let default = dirs::data_dir()
        .ok_or("Application data folder unavailable.")?
        .join(crate::brand::BUNDLE_ID);
    Ok(crate::workspace::configured(&default)?.join("models/voice"))
}

pub const FILES: [&str; 4] = [
    "silero_vad.onnx",
    "encoder.onnx",
    "decoder.onnx",
    "tokens.txt",
];
pub fn available(dir: &Path) -> bool {
    cfg!(feature = "voice") && FILES.iter().all(|name| dir.join(name).is_file())
}

#[cfg(not(feature = "voice"))]
pub fn load(_: &Path, _: usize) -> Result<Engine, String> {
    Err("This build has no speech engine. You can still take typed notes.".into())
}

#[cfg(feature = "voice")]
mod local {
    use super::*;
    use sherpa_onnx::{
        OfflineRecognizer, OfflineRecognizerConfig, VadModelConfig, VoiceActivityDetector,
    };
    impl VoiceDetection for VoiceActivityDetector {
        fn detected(&self) -> bool {
            VoiceActivityDetector::detected(self)
        }
        fn accept(&mut self, pcm: &[f32], finish: bool) -> Vec<Segment> {
            if !pcm.is_empty() {
                self.accept_waveform(pcm);
            }
            if finish {
                self.flush();
            }
            let mut completed = vec![];
            while let Some(part) = self.front() {
                completed.push(Segment {
                    start: part.start().max(0) as usize,
                    samples: part.samples().to_vec(),
                });
                self.pop();
            }
            completed
        }
    }
    impl Transcription for OfflineRecognizer {
        fn text(&self, pcm: &[f32]) -> Result<String, String> {
            let stream = self.create_stream();
            stream.accept_waveform(SAMPLE_RATE as i32, pcm);
            self.decode(&stream);
            stream
                .get_result()
                .map(|r| r.text.trim().to_owned())
                .ok_or_else(|| "No transcription result.".into())
        }
    }
    pub fn load(dir: &Path, count: usize) -> Result<Engine, String> {
        if !available(dir) {
            return Err("Install Whisper and Silero in Voice settings first.".into());
        }
        let path = |name: &str| Some(dir.join(name).display().to_string());
        let mut config = OfflineRecognizerConfig::default();
        let model = &mut config.model_config;
        model.whisper.encoder = path("encoder.onnx");
        model.whisper.decoder = path("decoder.onnx");
        model.whisper.task = Some("transcribe".into());
        model.tokens = path("tokens.txt");
        model.num_threads = 2;
        model.provider = Some("cpu".into());
        let recognition =
            Box::new(OfflineRecognizer::create(&config).ok_or("Could not initialize Whisper.")?);
        let mut vad = VadModelConfig::default();
        vad.sample_rate = SAMPLE_RATE as i32;
        vad.num_threads = 1;
        vad.silero_vad.model = path("silero_vad.onnx");
        vad.silero_vad.threshold = 0.5;
        vad.silero_vad.window_size = 512;
        vad.silero_vad.min_silence_duration = 0.55;
        vad.silero_vad.min_speech_duration = 0.25;
        vad.silero_vad.max_speech_duration = 15.;
        let mut channels = vec![];
        for _ in 0..count {
            let detector =
                VoiceActivityDetector::create(&vad, 45.).ok_or("Could not initialize Silero.")?;
            channels.push(Box::new(detector) as Box<dyn VoiceDetection + Send>);
        }
        Ok(Engine {
            recognition,
            channels,
        })
    }
}
#[cfg(feature = "voice")]
pub use local::load;

pub fn wav_header(data: u32, channels: u16) -> [u8; 44] {
    let mut header = *b"RIFF0000WAVEfmt \x10\x00\x00\x00\x01\x00CCFFFFRRRRAA\x10\x00data0000";
    header[4..8].copy_from_slice(&(data + 36).to_le_bytes());
    header[22..24].copy_from_slice(&channels.to_le_bytes());
    header[24..28].copy_from_slice(&(SAMPLE_RATE as u32).to_le_bytes());
    header[28..32].copy_from_slice(&(SAMPLE_RATE as u32 * 2 * u32::from(channels)).to_le_bytes());
    header[32..34].copy_from_slice(&(channels * 2).to_le_bytes());
    header[40..44].copy_from_slice(&data.to_le_bytes());
    header
}
