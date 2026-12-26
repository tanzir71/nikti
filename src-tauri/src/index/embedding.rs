use sha2::{Digest, Sha256};

use super::ingest::{EMBEDDING_DIMENSIONS, Embedder};

/// A portable, deterministic local embedding baseline. It hashes Unicode word and character
/// n-grams into the same fixed 768-dimensional space used by sqlite-vec. It has no network path,
/// model download, platform-specific runtime, or locale dependency, so exact identifiers and
/// Arabic/English filing text remain searchable even before an optional neural model is present.
#[derive(Debug, Default, Clone, Copy)]
pub struct DeterministicLocalEmbedder;

impl Embedder for DeterministicLocalEmbedder {
    fn model_id(&self) -> &str {
        "local-ngram-768-v1"
    }

    fn embed(&self, text: &str) -> Result<Vec<f32>, String> {
        let normalized = normalize(text);
        let mut vector = vec![0.0_f32; EMBEDDING_DIMENSIONS];
        for token in normalized.split_whitespace() {
            add_feature(&mut vector, token, 2.0);
            let characters = token.chars().collect::<Vec<_>>();
            for size in 2..=4 {
                if characters.len() < size {
                    continue;
                }
                for window in characters.windows(size) {
                    add_feature(&mut vector, &window.iter().collect::<String>(), 1.0);
                }
            }
        }
        let magnitude = vector.iter().map(|value| value * value).sum::<f32>().sqrt();
        if magnitude > 0.0 {
            for value in &mut vector {
                *value /= magnitude;
            }
        }
        Ok(vector)
    }
}

fn normalize(input: &str) -> String {
    input
        .to_lowercase()
        .chars()
        .map(|character| {
            if character.is_alphanumeric() {
                character
            } else {
                ' '
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn add_feature(vector: &mut [f32], feature: &str, weight: f32) {
    let digest = Sha256::digest(feature.as_bytes());
    let bucket = u64::from_le_bytes(
        digest[..8]
            .try_into()
            .expect("SHA-256 prefix is eight bytes"),
    ) % EMBEDDING_DIMENSIONS as u64;
    let sign = if digest[8] & 1 == 0 { 1.0 } else { -1.0 };
    vector[bucket as usize] += weight * sign;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn similarity(left: &[f32], right: &[f32]) -> f32 {
        left.iter().zip(right).map(|(a, b)| a * b).sum()
    }

    #[test]
    fn embedding_is_portable_normalized_and_deterministic() {
        let embedder = DeterministicLocalEmbedder;
        let first = embedder.embed("ACME CR-77891 receivables").unwrap();
        let second = embedder.embed("ACME CR-77891 receivables").unwrap();
        assert_eq!(first, second);
        assert_eq!(first.len(), EMBEDDING_DIMENSIONS);
        let magnitude = first.iter().map(|value| value * value).sum::<f32>().sqrt();
        assert!((magnitude - 1.0).abs() < 0.000_01);
    }

    #[test]
    fn related_arabic_and_english_identifiers_rank_above_unrelated_text() {
        let embedder = DeterministicLocalEmbedder;
        let query = embedder.embed("الذمم المدينة ACME").unwrap();
        let related = embedder.embed("ACME الذمم المدينة التجارية").unwrap();
        let unrelated = embedder.embed("Delta board member biography").unwrap();
        assert!(similarity(&query, &related) > similarity(&query, &unrelated));
    }
}
