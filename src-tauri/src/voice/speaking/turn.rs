//! Smart Turn v3 expects Whisper features from the end of a 16 kHz turn.
//! See https://github.com/pipecat-ai/smart-turn/blob/main/inference.py
use crate::voice::{SAMPLE_RATE, TurnDetection};
use ort::{session::Session, value::Tensor};
use rustfft::{Fft, FftPlanner, num_complex::Complex32};
use std::{path::Path, sync::Arc};

const WINDOW: usize = 400;
const HOP: usize = 160;
const BANDS: usize = 80;
const SAMPLES: usize = 8 * SAMPLE_RATE;
const FRAMES: usize = SAMPLES / HOP;
const INVALID: &str = "The Smart Turn model returned an invalid probability.";

struct Features {
    fft: Arc<dyn Fft<f32>>,
    hann: [f32; WINDOW],
    filters: Vec<Vec<(usize, f32)>>,
}

// Slaney mel scale with unit-area triangles, spanning 0 Hz through Nyquist.
fn edge(index: usize) -> f64 {
    let step = 6.4f64.ln() / 27.;
    let top = 15. + 8f64.ln() / step;
    let mel = top * index as f64 / (BANDS + 1) as f64;
    if mel < 15. {
        mel * 200. / 3.
    } else {
        1000. * (step * (mel - 15.)).exp()
    }
}
impl Features {
    fn new() -> Self {
        let fft = FftPlanner::new().plan_fft_forward(WINDOW);
        let hann = std::array::from_fn(|i| {
            (0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / WINDOW as f64).cos()) as f32
        });
        let filters = (0..BANDS)
            .map(|i| {
                let (a, b, c) = (edge(i), edge(i + 1), edge(i + 2));
                (0..=WINDOW / 2)
                    .filter_map(|k| {
                        let hz = (SAMPLE_RATE * k) as f64 / WINDOW as f64;
                        let weight = ((hz - a) / (b - a)).min((c - hz) / (c - b)) * 2. / (c - a);
                        (weight > 0.).then_some((k, weight as f32))
                    })
                    .collect()
            })
            .collect();
        Self { fft, hann, filters }
    }

    fn extract(&self, pcm: &[f32]) -> Result<Vec<f32>, String> {
        let tail = &pcm[pcm.len().saturating_sub(SAMPLES)..];
        if tail.is_empty() || tail.iter().any(|s| !s.is_finite() || s.abs() > 1.0) {
            return Err("Use a non-empty normalized speech turn.".into());
        }
        let mut data = vec![0f32; SAMPLES];
        data[SAMPLES - tail.len()..].copy_from_slice(tail);
        // Padding precedes normalization in the reference feature extractor.
        let mean = data.iter().map(|&x| x as f64).sum::<f64>() / SAMPLES as f64;
        let variance =
            data.iter().map(|&x| (x as f64 - mean).powi(2)).sum::<f64>() / SAMPLES as f64;
        let scale = (variance + 1e-7).sqrt();
        for x in &mut data {
            *x = ((*x as f64 - mean) / scale) as f32;
        }
        let mut features = vec![0f32; BANDS * FRAMES];
        let mut frame = [Complex32::default(); WINDOW];
        let mut scratch = vec![Complex32::default(); self.fft.get_inplace_scratch_len()];
        let mut peak = f32::NEG_INFINITY;
        for t in 0..FRAMES {
            // Centered, reflect-padded STFT. Drop the extra terminal frame.
            for (i, bin) in frame.iter_mut().enumerate() {
                let n = (t * HOP + i).abs_diff(WINDOW / 2);
                let k = if n >= SAMPLES { 2 * SAMPLES - 2 - n } else { n };
                *bin = Complex32::new(data[k] * self.hann[i], 0.);
            }
            self.fft.process_with_scratch(&mut frame, &mut scratch);
            for (m, weights) in self.filters.iter().enumerate() {
                let power = weights
                    .iter()
                    .map(|&(k, w)| w * frame[k].norm_sqr())
                    .sum::<f32>()
                    .max(1e-10)
                    .log10();
                features[m * FRAMES + t] = power;
                peak = peak.max(power);
            }
        }
        for x in &mut features {
            *x = ((*x).max(peak - 8.) + 4.) / 4.;
        }
        Ok(features)
    }
}

pub struct SmartTurn {
    model: Session,
    features: Features,
}
fn error(e: impl ToString) -> String {
    e.to_string()
}
impl SmartTurn {
    pub fn load(dir: &Path) -> Result<Self, String> {
        crate::onnx::initialize()?;
        let bytes = super::verified(dir, "smart-turn-v3.onnx")?;
        let model = Session::builder()
            .map_err(error)?
            .with_intra_threads(1)
            .map_err(error)?
            .with_inter_threads(1)
            .map_err(error)?
            .commit_from_memory(&bytes)
            .map_err(error)?;
        if model.inputs.len() != 1
            || model.inputs[0].name != "input_features"
            || model.outputs.len() != 1
        {
            return Err("Expected a Smart Turn v3 graph.".into());
        }
        Ok(Self {
            model,
            features: Features::new(),
        })
    }
}
impl TurnDetection for SmartTurn {
    fn end(&mut self, pcm: &[f32]) -> Result<bool, String> {
        let input = Tensor::from_array(([1usize, BANDS, FRAMES], self.features.extract(pcm)?))
            .map_err(error)?;
        let out = self.model.run(ort::inputs![input]).map_err(error)?;
        let (_, values) = out[0].try_extract_tensor::<f32>().map_err(error)?;
        match values {
            [p] if (0.0..=1.0).contains(p) => Ok(*p > 0.5),
            _ => Err(INVALID.into()),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pad_left_truncate_from_start_and_reject_invalid_audio() {
        let features = Features::new();
        assert!(features.extract(&[f32::NAN]).is_err());
        let silence = features.extract(&[0.; 320]).unwrap();
        assert_eq!(silence.len(), 64000);
        assert!(silence.iter().all(|x| (*x + 1.5).abs() < 1e-5));
        let mut long = vec![0.; SAMPLES + 100];
        long[0] = 1.;
        long[SAMPLES + 99] = 0.5;
        assert_eq!(
            features.extract(&long).unwrap(),
            features.extract(&[0.5]).unwrap()
        );
    }
}
