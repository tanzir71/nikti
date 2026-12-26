pub trait TokenCounter {
    fn count(&self, text: &str) -> usize;
}

/// Conservative fallback for models whose tokenizer.json cannot be resolved.
/// The multiplier intentionally overestimates English and mixed Arabic prompts.
#[derive(Debug, Clone, Copy, Default)]
pub struct EstimatedTokenCounter;

impl TokenCounter for EstimatedTokenCounter {
    fn count(&self, text: &str) -> usize {
        ((text.len() as f64 / 3.0) * 1.15).ceil() as usize
    }
}

pub fn count(text: &str) -> usize {
    EstimatedTokenCounter.count(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fallback_is_conservative_and_utf8_safe() {
        assert_eq!(EstimatedTokenCounter.count(""), 0);
        assert!(EstimatedTokenCounter.count(&"x".repeat(3_000)) >= 1_150);
        assert!(EstimatedTokenCounter.count("معلومة مالية") > 0);
    }
}
