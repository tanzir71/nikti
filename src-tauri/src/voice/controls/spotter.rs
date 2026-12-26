use super::{Control, Decisions, FILES, Recognizer};
use crate::{
    model_packs::{self, Kind},
    voice::SAMPLE_RATE,
};
use sherpa_onnx::{KeywordSpotter, KeywordSpotterConfig};
use std::{collections::HashSet, fs, path::Path};
use tempfile::TempDir;

const UNSUPPORTED: &str =
    "Choose a compatible English Zipformer keyword model and its tokens file.";
const CONTROLS: &[(&str, &[&str])] = &[
    ("yes", &["YES"]),
    ("no", &["NO", "NOPE", "NOT", "NEVER"]),
    (
        "qualifier",
        &[
            "BUT", "EXCEPT", "UNLESS", "ONLY", "WAIT", "MAYBE", "IF", "WITHOUT",
        ],
    ),
];
// Keep longer safety phrases independent of the shorter NO and NOT keywords.
// A match in the short list must not reset an in-progress opt-out.
const SAFETY: &[(&str, &[&str])] = &[
    (
        "block",
        &[
            "DO NOT CALL",
            "DON'T CALL",
            "STOP CALLING",
            "NEVER CALL",
            "NO MORE CALLS",
            "DO NOT CONTACT ME",
            "REMOVE MY NUMBER",
            "REMOVE ME FROM YOUR LIST",
            "TAKE ME OFF THE LIST",
            "TAKE ME OFF YOUR LIST",
            "STOP PHONING",
        ],
    ),
    (
        "stop",
        &[
            "STOP RECORDING",
            "STOP THE RECORDING",
            "STOP TRANSCRIPTION",
            "DO NOT TRANSCRIBE",
            "I WITHDRAW MY CONSENT",
            "I NO LONGER CONSENT",
            "STOP TRANSCRIBING",
            "DO NOT RECORD",
            "DON'T RECORD",
            "I WITHDRAW CONSENT",
            "NO RECORDING",
            "TURN OFF THE RECORDING",
        ],
    ),
    (
        "private",
        &[
            "OFF THE RECORD",
            "BETWEEN US",
            "NOT YET PUBLIC",
            "INSIDE INFORMATION",
            "NON PUBLIC",
            "UNPUBLISHED RESULTS",
            "PENDING DEAL",
        ],
    ),
];

fn english_word(word: &str, vocab: &HashSet<&str>) -> Option<String> {
    // Tokenize only the application-owned phrases. Prefer whole words and
    // backtrack if the longest prefix leaves an unrepresentable suffix.
    let marked = format!("▁{word}");
    let mut pieces = vec![None; marked.len() + 1];
    pieces[marked.len()] = Some(String::new());
    for (start, _) in marked.char_indices().rev() {
        for end in (start + 1..=marked.len()).rev() {
            let Some(prefix) = marked.get(start..end) else {
                continue;
            };
            if !vocab.contains(prefix) {
                continue;
            }
            if let Some(tail) = pieces[end].as_deref() {
                let value = if tail.is_empty() {
                    prefix.to_owned()
                } else {
                    format!("{prefix} {tail}")
                };
                pieces[start] = Some(value);
                break;
            }
        }
    }
    pieces[0].take()
}

fn keywords(tokens: &str, groups: &[(&str, &[&str])]) -> Result<String, String> {
    let vocab = tokens
        .lines()
        .filter_map(|l| l.split_whitespace().next())
        .collect::<HashSet<_>>();
    let mut output = String::new();
    for &(label, phrases) in groups {
        for &phrase in phrases {
            let row = phrase
                .split_whitespace()
                .map(|word| {
                    english_word(word, &vocab)
                        .or_else(|| english_word(&word.to_ascii_lowercase(), &vocab))
                })
                .collect::<Option<Vec<_>>>()
                .ok_or(UNSUPPORTED)?;
            let threshold = if label == "yes" { "0.98" } else { "0.45" };
            output.push_str(&format!("{} #{threshold} @{label}\n", row.join(" ")));
        }
    }
    Ok(output)
}

fn error(e: impl ToString) -> String {
    e.to_string()
}
pub struct Spotter {
    safety: KeywordSpotter,
    responses: KeywordSpotter,
    _files: TempDir,
}
impl Spotter {
    pub fn load(dir: &Path) -> Result<Self, String> {
        let files = tempfile::Builder::new()
            .prefix(".call-controls-")
            .tempdir_in(dir.parent().ok_or(UNSUPPORTED)?)
            .map_err(error)?;
        let root = files.path();
        let path = |name: &str| -> Result<Option<String>, String> {
            Ok(Some(
                root.join(name).to_str().ok_or(UNSUPPORTED)?.to_owned(),
            ))
        };
        for name in FILES {
            let bytes =
                model_packs::verified_file(Kind::CallControls, dir, name, super::limit(name))?;
            fs::write(root.join(name), bytes).map_err(error)?;
        }
        let tokens = fs::read_to_string(root.join("tokens.txt")).map_err(|_| UNSUPPORTED)?;
        let build = |name: &str, groups: &[(&str, &[&str])]| -> Result<KeywordSpotter, String> {
            fs::write(root.join(name), keywords(&tokens, groups)?).map_err(error)?;
            let mut config = KeywordSpotterConfig::default();
            config.model_config.transducer.encoder = path("encoder.onnx")?;
            config.model_config.transducer.decoder = path("decoder.onnx")?;
            config.model_config.transducer.joiner = path("joiner.onnx")?;
            config.model_config.tokens = path("tokens.txt")?;
            config.model_config.provider = Some("cpu".into());
            config.model_config.num_threads = 1;
            config.keywords_file = path(name)?;
            config.keywords_threshold = 0.45;
            KeywordSpotter::create(&config).ok_or_else(|| UNSUPPORTED.to_owned())
        };
        let safety = build("safety.txt", SAFETY)?;
        let responses = build("responses.txt", CONTROLS)?;
        Ok(Self {
            safety,
            responses,
            _files: files,
        })
    }
}

impl Recognizer for Spotter {
    fn classify(&self, pcm: &[f32]) -> Result<Control, String> {
        if pcm.is_empty()
            || pcm.len() > 45 * SAMPLE_RATE
            || pcm.iter().any(|v| !v.is_finite() || v.abs() > 1.)
        {
            return Err("Invalid call-control audio.".into());
        }
        let mut votes = Decisions::default();
        for model in [&self.safety, &self.responses] {
            let stream = model.create_stream();
            stream.accept_waveform(SAMPLE_RATE as i32, pcm);
            stream.accept_waveform(SAMPLE_RATE as i32, &[0.; SAMPLE_RATE / 2]);
            stream.input_finished();
            while model.is_ready(&stream) {
                model.decode(&stream);
                if let Some(result) = model.get_result(&stream)
                    && !result.keyword.is_empty()
                {
                    if result.keyword == "block" {
                        return Ok(Control::OptOut);
                    }
                    let at = result.timestamps.first().map(|&t| result.start_time + t);
                    votes.note(&result.keyword, at);
                    model.reset(&stream);
                }
            }
        }
        Ok(votes.finish(pcm))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn vocabulary_cannot_introduce_new_control_labels() {
        let tokens = "▁YES 1\n▁NO 2\n@yes 3\n▁N 4\nOT 5\n";
        let result = keywords(tokens, &[("no", &["NO", "NOT"])]).unwrap();
        assert!(result.lines().all(|row| row.ends_with(" @no")));
        assert!(result.contains("▁N OT"));
        assert!(keywords(tokens, SAFETY).is_err());
    }
}
