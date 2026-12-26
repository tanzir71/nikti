use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{Concept, catalogue, lexicon};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ConceptCandidate {
    pub id: String,
    pub label: String,
    pub score: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolution {
    pub candidates: Vec<ConceptCandidate>,
    pub arabic: bool,
}

impl Resolution {
    pub fn selected(&self) -> Option<&str> {
        (self.candidates.len() == 1).then(|| self.candidates[0].id.as_str())
    }
}

pub fn resolve(input: &str) -> Resolution {
    let normalized = lexicon::normalize(input);
    let arabic = lexicon::is_arabic(input);
    let mut candidates = catalogue()
        .iter()
        .filter_map(|concept| {
            score(&normalized, concept, arabic).map(|score| ConceptCandidate {
                id: concept.id.clone(),
                label: if arabic {
                    concept.label_ar.clone()
                } else {
                    concept.label_en.clone()
                },
                score,
            })
        })
        .collect::<Vec<_>>();
    candidates.sort_by(|left, right| {
        right
            .score
            .cmp(&left.score)
            .then_with(|| left.id.cmp(&right.id))
    });
    candidates.truncate(5);
    let top = candidates
        .first()
        .map(|candidate| candidate.score)
        .unwrap_or(0);
    if top > 0 {
        candidates.retain(|candidate| candidate.score + 6 >= top);
    }
    Resolution { candidates, arabic }
}

fn score(input: &str, concept: &Concept, arabic: bool) -> Option<u32> {
    let terms = concept.synonyms_en.iter().chain(&concept.synonyms_ar);
    let longest = terms
        .filter_map(|term| {
            lexicon::contains_phrase(input, term)
                .then_some(lexicon::normalize(term).chars().count() as u32)
        })
        .max()?;
    let language_bonus = if arabic
        && concept
            .synonyms_ar
            .iter()
            .any(|term| lexicon::contains_phrase(input, term))
    {
        3
    } else {
        0
    };
    let default_bonus = u32::from(
        concept.id == "repo_rate" && matches!(input, "rate" | "rates" | "الفائده" | "الفائدة"),
    );
    Some(longest + language_bonus + default_bonus)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_english_and_arabic_without_a_model() {
        assert_eq!(resolve("Saudi inflation").selected(), Some("inflation_cpi"));
        assert_eq!(
            resolve("التضخم في السعودية").selected(),
            Some("inflation_cpi")
        );
        assert_eq!(resolve("public debt").selected(), Some("gov_debt_total"));
        assert_eq!(
            resolve("الإنفاق عبر نقاط البيع").selected(),
            Some("pos_spending")
        );
    }

    #[test]
    fn ambiguous_rates_offer_at_most_five_named_candidates() {
        let resolution = resolve("rates in Saudi Arabia");
        assert!(resolution.candidates.len() >= 2);
        assert!(resolution.candidates.len() <= 5);
        assert!(
            resolution
                .candidates
                .iter()
                .any(|candidate| candidate.id == "repo_rate")
        );
    }
}
