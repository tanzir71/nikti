use serde::{Deserialize, Serialize};

use crate::concepts::resolve::ConceptCandidate;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ChooseOutput {
    pub choice: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PhraseOutput {
    pub text: String,
    pub cites: Vec<String>,
}

pub fn choose_prompt(
    request: &str,
    candidates: &[ConceptCandidate],
    latest_periods: &[Option<String>],
) -> String {
    let mut prompt = format!("Request: «{}»\nOptions:\n", request.trim());
    for (index, candidate) in candidates.iter().take(5).enumerate() {
        let latest = latest_periods
            .get(index)
            .and_then(Option::as_deref)
            .unwrap_or("not ready");
        prompt.push_str(&format!(
            "{}. {} · latest {latest}\n",
            index + 1,
            candidate.label
        ));
    }
    prompt.push_str("0. None of these");
    prompt
}

pub fn validate_choice(choice: u8, offered: usize) -> Result<Option<usize>, String> {
    if choice == 0 {
        return Ok(None);
    }
    let index = usize::from(choice - 1);
    (index < offered.min(5))
        .then_some(Some(index))
        .ok_or_else(|| "model chose an option that was not offered".into())
}

pub fn facts_sheet(lines: &[(String, String, String, String)]) -> String {
    lines
        .iter()
        .take(12)
        .enumerate()
        .map(|(index, (label, period, value, source))| {
            format!(
                "[P{}] {} · {} · {} · {}",
                index + 1,
                label,
                period,
                value,
                source
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choose_is_bounded_to_five_labels() {
        let candidates = (0..7)
            .map(|index| ConceptCandidate {
                id: format!("c{index}"),
                label: format!("Choice {index}"),
                score: 1,
            })
            .collect::<Vec<_>>();
        let prompt = choose_prompt("rates", &candidates, &vec![Some("2026-08".into()); 7]);
        assert!(prompt.contains("5. Choice 4"));
        assert!(!prompt.contains("6. Choice 5"));
        assert!(validate_choice(6, 5).is_err());
    }
}
