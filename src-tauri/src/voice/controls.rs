//! Fixed-vocabulary, in-memory call controls. No free-text output, audio
//! file, user-provided vocabulary, model endpoint or remote decision.
use std::path::Path;

#[cfg(feature = "agent-voice")]
mod spotter;
#[cfg(feature = "agent-voice")]
pub use spotter::Spotter;

pub const FILES: [&str; 4] = ["encoder.onnx", "decoder.onnx", "joiner.onnx", "tokens.txt"];
pub(crate) fn limit(name: &str) -> u64 {
    match name {
        "tokens.txt" => 4 * 1024 * 1024,
        "encoder.onnx" | "decoder.onnx" | "joiner.onnx" => 128 * 1024 * 1024,
        _ => 0,
    }
}
pub fn installed(dir: &Path) -> bool {
    FILES.iter().all(|name| dir.join(name).is_file()) && dir.join("sha256.json").is_file()
}

pub(crate) fn validate(dir: &Path) -> Result<(), String> {
    #[cfg(feature = "agent-voice")]
    {
        let detector = Spotter::load(dir)?;
        if detector.classify(&[0.; super::SAMPLE_RATE])? != Control::Unclear {
            return Err("The call control model responded to silence.".into());
        }
        Ok(())
    }
    #[cfg(not(feature = "agent-voice"))]
    {
        let _ = dir;
        Err("This build has no call control recognizer.".into())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    Yes,
    No,
    Unclear,
    Withdraw,
    OptOut,
    Private,
}
pub trait Recognizer {
    fn classify(&self, pcm: &[f32]) -> Result<Control, String>;
}

#[cfg(any(feature = "agent-voice", test))]
#[derive(Default)]
struct Decisions {
    yes: Option<f32>,
    no: bool,
    conflict: bool,
    stop: bool,
    block: bool,
    private: bool,
}

#[cfg(any(feature = "agent-voice", test))]
impl Decisions {
    fn note(&mut self, label: &str, at: Option<f32>) {
        match label {
            "block" => self.block = true,
            "stop" => self.stop = true,
            "private" => self.private = true,
            "no" => self.no = true,
            "yes" if self.yes.is_none() && at.is_some_and(|t| t.is_finite() && t >= 0.) => {
                self.yes = at
            }
            _ => self.conflict = true,
        }
    }

    fn finish(self, pcm: &[f32]) -> Control {
        if self.block {
            return Control::OptOut;
        }
        if self.stop {
            return Control::Withdraw;
        }
        if self.private {
            return Control::Private;
        }
        if self.no {
            return Control::No;
        }
        let Some(yes) = self.yes else {
            return Control::Unclear;
        };
        // A detected word inside a longer utterance cannot authorize capture.
        // Reject competing detections, excessive padding, and speech outside
        // the narrow interval occupied by a single isolated response.
        if self.conflict
            || pcm.len() > super::SAMPLE_RATE * 5 / 4
            || pcm.iter().any(|s| !s.is_finite())
        {
            return Control::Unclear;
        }
        let peak = pcm.iter().copied().map(f32::abs).fold(0., f32::max);
        if !(0.015..=1.).contains(&peak) {
            return Control::Unclear;
        }
        let active = |x: &f32| x.abs() > peak * 0.06;
        let Some(first) = pcm.iter().position(active) else {
            return Control::Unclear;
        };
        let last = pcm.iter().rposition(active).unwrap_or(first);
        let start = first as f32 / super::SAMPLE_RATE as f32;
        let end = last as f32 / super::SAMPLE_RATE as f32;
        if (0.12..=0.78).contains(&(end - start))
            && yes >= start - 0.14
            && yes <= start + 0.24
            && end >= yes
            && end - yes <= 0.64
        {
            Control::Yes
        } else {
            Control::Unclear
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn decide(words: &[&str], pcm: &[f32]) -> Control {
        let mut votes = Decisions::default();
        for word in words {
            votes.note(word, Some(0.12));
        }
        votes.finish(pcm)
    }
    #[test]
    fn one_isolated_affirmative_is_required() {
        let pcm = vec![0.15; super::super::SAMPLE_RATE / 2];
        assert_eq!(decide(&["yes"], &pcm), Control::Yes);
        for words in [
            &[][..],
            &["yes", "yes"],
            &["yes", "qualifier"],
            &["unexpected"],
        ] {
            assert_eq!(decide(words, &pcm), Control::Unclear);
        }
        assert_eq!(decide(&["yes"], &[0.; 8000]), Control::Unclear);
        assert_eq!(decide(&["yes"], &[0.15; 32000]), Control::Unclear);
        assert_eq!(decide(&["yes", "no"], &pcm), Control::No);
        assert_eq!(decide(&["yes", "stop", "no"], &pcm), Control::Withdraw);
        assert_eq!(
            decide(&["stop", "no", "block", "yes"], &pcm),
            Control::OptOut
        );
    }
    #[test]
    fn missing_and_late_timestamps_cannot_consent() {
        for t in [None, Some(0.8), Some(f32::NAN)] {
            let mut decision = Decisions::default();
            decision.note("yes", t);
            assert_eq!(decision.finish(&[0.25; 8000]), Control::Unclear);
        }
    }
}
