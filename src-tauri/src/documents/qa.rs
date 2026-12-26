use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::{
    contracts::{ComposedDocument, DocBlock, Run},
    insights::{Direction, Insight, InsightKind, Polarity},
    plan::DocumentPlan,
    realise::{RealisedSentence, RealisedSlot, lexicon},
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QaReport {
    pub passed: bool,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

pub fn validate_enrichment(
    candidate: &RealisedSlot,
    draft: &RealisedSlot,
    insights: &[Insight],
    allowed_names: &[String],
    previous_slots: &[RealisedSlot],
) -> Vec<String> {
    let by_id = insights
        .iter()
        .map(|insight| (insight.id.as_str(), insight))
        .collect::<BTreeMap<_, _>>();
    let mut errors = Vec::new();
    if candidate.sentences.is_empty() {
        errors.push("the slot is empty".into());
    }
    if candidate.sentences.len() > draft.sentences.len().saturating_add(1) {
        errors.push("the slot has too many sentences".into());
    }
    for sentence in &candidate.sentences {
        if sentence.insight_ids.is_empty() {
            errors.push("every sentence must cite an insight".into());
            continue;
        }
        let cited = sentence
            .insight_ids
            .iter()
            .filter_map(|id| by_id.get(id.as_str()).copied())
            .collect::<Vec<_>>();
        if cited.len() != sentence.insight_ids.len() {
            errors.push("the slot cites an insight outside its allowed set".into());
            continue;
        }
        validate_sentence(sentence, &cited, draft, allowed_names, &mut errors);
        if sentence.text.split_whitespace().count() > 35 {
            errors.push("a sentence exceeds 35 words".into());
        }
    }
    let prior = previous_slots
        .iter()
        .rev()
        .take(3)
        .flat_map(|slot| slot.sentences.iter())
        .collect::<Vec<_>>();
    if candidate.sentences.iter().any(|sentence| {
        prior
            .iter()
            .any(|previous| trigram_similarity(&sentence.text, &previous.text) >= 0.5)
    }) {
        errors.push("the slot repeats a recent paragraph".into());
    }
    errors.sort();
    errors.dedup();
    errors
}

fn validate_sentence(
    sentence: &RealisedSentence,
    insights: &[&Insight],
    draft: &RealisedSlot,
    allowed_names: &[String],
    errors: &mut Vec<String>,
) {
    let lower = sentence.text.to_ascii_lowercase();
    let without_placeholders = regex::Regex::new(r"\{[A-Za-z]+\d*\}")
        .expect("static regex")
        .replace_all(&sentence.text, "");
    if without_placeholders
        .chars()
        .any(|character| character.is_ascii_digit())
    {
        errors.push("model wording contains a numeric literal instead of a placeholder".into());
    }
    for insight in insights {
        let opposite = match insight.direction {
            Direction::Up => lexicon::direction_words(Direction::Down),
            Direction::Down => lexicon::direction_words(Direction::Up),
            Direction::Flat => &["rose", "fell", "increased", "decreased"][..],
            Direction::NotApplicable => &[][..],
        };
        if opposite.iter().any(|word| contains_word(&lower, word)) {
            errors.push("direction wording contradicts the cited insight".into());
        }
        if insight.direction == Direction::Flat
            && !lexicon::direction_words(Direction::Flat)
                .iter()
                .any(|word| contains_word(&lower, word))
        {
            errors.push("a flat insight is not described as unchanged".into());
        }
        if insight.polarity == Polarity::Unfavourable
            && lexicon::FAVOURABLE_WORDS
                .iter()
                .any(|word| contains_word(&lower, word))
        {
            errors.push("favourable wording contradicts an unfavourable insight".into());
        }
        if insight.polarity == Polarity::Favourable
            && lexicon::UNFAVOURABLE_WORDS
                .iter()
                .any(|word| contains_word(&lower, word))
        {
            errors.push("unfavourable wording contradicts a favourable insight".into());
        }
        if ["likely", "probably", "suggests"]
            .iter()
            .any(|word| contains_word(&lower, word))
            && !matches!(
                insight.kind,
                InsightKind::Score | InsightKind::DistributionTest
            )
        {
            errors.push("hedging is only allowed for score and distribution screens".into());
        }
    }
    let draft_allows_cause = draft.sentences.iter().any(|item| {
        item.identity_template
            || lexicon::CAUSAL_CONNECTIVES
                .iter()
                .any(|word| item.text.to_ascii_lowercase().contains(word))
    });
    if !draft_allows_cause
        && lexicon::CAUSAL_CONNECTIVES
            .iter()
            .any(|word| lower.contains(word))
    {
        errors.push("a causal connective was introduced outside an identity template".into());
    }
    let allowed = allowed_names
        .iter()
        .flat_map(|name| name.split_whitespace().map(str::to_ascii_lowercase))
        .chain(
            [
                "the", "in", "for", "against", "appendix", "section", crate::brand::ID,
            ]
            .map(str::to_owned),
        )
        .collect::<BTreeSet<_>>();
    for token in sentence
        .text
        .split_whitespace()
        .map(|token| token.trim_matches(|character: char| !character.is_alphanumeric()))
    {
        if token.chars().next().is_some_and(char::is_uppercase)
            && token.chars().skip(1).any(char::is_lowercase)
            && !allowed.contains(&token.to_ascii_lowercase())
            && !token.starts_with('{')
        {
            errors.push(format!("new capitalised name is not in scope: {token}"));
        }
    }
}

pub fn validate_document(document: &ComposedDocument, plan: Option<&DocumentPlan>) -> QaReport {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    if let Some(plan) = plan {
        let planned = flatten_plan(&plan.nodes);
        let actual = flatten_sections(&document.sections);
        for id in planned {
            if !actual.contains(id.as_str()) {
                errors.push(format!("planned node {id} was silently dropped"));
            }
        }
    }
    let insight_by_id = document
        .insights
        .iter()
        .map(|insight| (insight.id.as_str(), insight))
        .collect::<BTreeMap<_, _>>();
    let allowed_numbers = document
        .insights
        .iter()
        .flat_map(|insight| {
            insight
                .values
                .values()
                .cloned()
                .chain(insight.subject.periods.iter().cloned())
                .chain(
                    insight
                        .derived
                        .iter()
                        .map(|derived| format!("{} {}", derived.value, derived.scale)),
                )
        })
        .flat_map(|value| numeric_tokens(&value))
        .collect::<BTreeSet<_>>();
    let mut rendered_slots = BTreeSet::new();
    validate_sections(
        &document.sections,
        &insight_by_id,
        &allowed_numbers,
        &mut rendered_slots,
        &mut errors,
        &mut warnings,
    );
    for slot in &document.slots {
        if slot.purpose.trim().is_empty() {
            errors.push("an empty slot purpose is present".into());
        }
        if slot.draft.is_some() {
            if slot
                .final_slot
                .as_ref()
                .is_none_or(|value| value.sentences.is_empty())
            {
                errors.push(format!("narrative slot {} is empty", slot.id));
            }
            if !rendered_slots.contains(slot.id.as_str()) {
                errors.push(format!("narrative slot {} is not assembled", slot.id));
            }
        }
    }
    errors.sort();
    errors.dedup();
    warnings.sort();
    warnings.dedup();
    QaReport {
        passed: errors.is_empty(),
        errors,
        warnings,
    }
}

fn validate_sections<'a>(
    sections: &'a [super::contracts::DocSection],
    insight_by_id: &BTreeMap<&str, &'a Insight>,
    allowed_numbers: &BTreeSet<String>,
    rendered_slots: &mut BTreeSet<&'a str>,
    errors: &mut Vec<String>,
    warnings: &mut Vec<String>,
) {
    for section in sections {
        for block in &section.blocks {
            match block {
                DocBlock::Paragraph(runs) => {
                    let text = runs
                        .iter()
                        .map(|run| match run {
                            Run::Text { text, .. } => text.as_str(),
                            _ => "",
                        })
                        .collect::<String>()
                        .to_ascii_lowercase();
                    if lexicon::CAUSAL_CONNECTIVES
                        .iter()
                        .any(|word| text.contains(word))
                    {
                        warnings.push(format!(
                            "section {} contains a causal connective; confirm it is an identity",
                            section.number
                        ));
                    }
                }
                DocBlock::NarrativeSlot { slot_id, sentences } => {
                    rendered_slots.insert(slot_id);
                    if sentences.is_empty() {
                        errors.push(format!("narrative slot {slot_id} is empty"));
                    }
                    for sentence in sentences {
                        validate_document_sentence(
                            slot_id,
                            sentence,
                            insight_by_id,
                            allowed_numbers,
                            errors,
                        );
                    }
                }
                _ => {}
            }
        }
        validate_sections(
            &section.children,
            insight_by_id,
            allowed_numbers,
            rendered_slots,
            errors,
            warnings,
        );
    }
}

fn validate_document_sentence(
    slot_id: &str,
    sentence: &RealisedSentence,
    insight_by_id: &BTreeMap<&str, &Insight>,
    allowed_numbers: &BTreeSet<String>,
    errors: &mut Vec<String>,
) {
    if sentence.insight_ids.is_empty() {
        errors.push(format!(
            "slot {slot_id} contains a sentence without an insight"
        ));
        return;
    }
    let cited = sentence
        .insight_ids
        .iter()
        .filter_map(|id| insight_by_id.get(id.as_str()).copied())
        .collect::<Vec<_>>();
    if cited.len() != sentence.insight_ids.len() {
        errors.push(format!("slot {slot_id} cites an unknown insight"));
        return;
    }
    let lower = sentence.text.to_ascii_lowercase();
    for insight in cited {
        let opposite = match insight.direction {
            Direction::Up => lexicon::direction_words(Direction::Down),
            Direction::Down => lexicon::direction_words(Direction::Up),
            Direction::Flat => &["rose", "fell", "increased", "decreased"][..],
            Direction::NotApplicable => &[][..],
        };
        if opposite.iter().any(|word| contains_word(&lower, word)) {
            errors.push(format!("slot {slot_id} contradicts an insight direction"));
        }
        if insight.direction == Direction::Flat
            && !lexicon::direction_words(Direction::Flat)
                .iter()
                .any(|word| contains_word(&lower, word))
        {
            errors.push(format!(
                "slot {slot_id} does not describe a flat insight as unchanged"
            ));
        }
    }
    if !sentence.identity_template
        && lexicon::CAUSAL_CONNECTIVES
            .iter()
            .any(|word| lower.contains(word))
    {
        errors.push(format!(
            "slot {slot_id} introduces an unsupported causal connective"
        ));
    }
    if sentence.text.split_whitespace().count() > 35 {
        errors.push(format!("slot {slot_id} contains a sentence over 35 words"));
    }
    if sentence.text.contains('{') || sentence.text.contains('}') {
        errors.push(format!("slot {slot_id} contains an unresolved placeholder"));
    }
    for number in numeric_tokens(&sentence.text) {
        if !allowed_numbers.contains(&number) {
            errors.push(format!(
                "slot {slot_id} contains an unverified number {number}"
            ));
        }
    }
}

pub(crate) fn numeric_tokens(text: &str) -> Vec<String> {
    regex::Regex::new(r"[-+]?\d[\d,]*(?:\.\d+)?%?")
        .expect("static numeric token regex")
        .find_iter(text)
        .map(|value| value.as_str().replace(',', ""))
        .collect()
}

fn contains_word(text: &str, word: &str) -> bool {
    text.split(|character: char| !character.is_alphanumeric())
        .any(|token| token == word)
}

fn trigram_similarity(left: &str, right: &str) -> f32 {
    let grams = |text: &str| {
        let words = text
            .to_ascii_lowercase()
            .split_whitespace()
            .map(|word| {
                if word.chars().any(|character| character.is_ascii_digit())
                    || (word.starts_with('{') && word.ends_with('}'))
                {
                    "<value>".into()
                } else {
                    word.to_owned()
                }
            })
            .collect::<Vec<_>>();
        words
            .windows(3)
            .map(|window| window.join(" "))
            .collect::<BTreeSet<_>>()
    };
    let left = grams(left);
    let right = grams(right);
    if left.is_empty() && right.is_empty() {
        return 1.0;
    }
    let union = left.union(&right).count();
    if union == 0 {
        0.0
    } else {
        left.intersection(&right).count() as f32 / union as f32
    }
}

fn flatten_plan(nodes: &[super::plan::PlannedNode]) -> Vec<String> {
    nodes
        .iter()
        .flat_map(|node| std::iter::once(node.id.clone()).chain(flatten_plan(&node.children)))
        .collect()
}

fn flatten_sections(sections: &[super::contracts::DocSection]) -> BTreeSet<&str> {
    sections
        .iter()
        .flat_map(|section| {
            std::iter::once(section.id.as_str()).chain(flatten_sections(&section.children))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::documents::{
        blueprints::SlotPurpose,
        insights::{Direction, InsightSeverity, InsightSubject},
        realise::realise_slot,
    };
    use rust_decimal::Decimal;
    use std::collections::BTreeMap;

    fn insight() -> Insight {
        Insight::new(
            InsightKind::Trend,
            InsightSubject {
                entity: "ACME".into(),
                metrics: vec!["revenue".into()],
                periods: vec!["FY2023".into(), "FY2024".into()],
                peers: vec![],
            },
            BTreeMap::from([("V1".into(), "100".into()), ("V2".into(), "120".into())]),
            vec![],
            Direction::Up,
            Polarity::Favourable,
            InsightSeverity::Medium,
            Some(Decimal::from(20)),
            None,
            vec![],
            "4.1",
        )
    }

    #[test]
    fn adversarial_enrichment_is_rejected_and_the_draft_can_stay() {
        let insight = insight();
        let draft = realise_slot("slot", SlotPurpose::Lead, std::slice::from_ref(&insight));
        let candidate = RealisedSlot {
            id: "slot".into(),
            purpose: "lead".into(),
            sentences: vec![RealisedSentence {
                text: "OtherCorp revenue fell to 999 because demand weakened.".into(),
                insight_ids: vec![insight.id.clone()],
                identity_template: false,
            }],
        };
        let errors = validate_enrichment(&candidate, &draft, &[insight], &["ACME".into()], &[]);
        assert!(errors.iter().any(|error| error.contains("numeric literal")));
        assert!(errors.iter().any(|error| error.contains("direction")));
        assert!(errors.iter().any(|error| error.contains("causal")));
        assert!(errors.iter().any(|error| error.contains("OtherCorp")));
    }

    #[test]
    fn each_enrichment_gate_rejects_its_adversarial_case_and_accepts_a_valid_rephrase() {
        let insight = insight();
        let draft = realise_slot("slot", SlotPurpose::Lead, std::slice::from_ref(&insight));
        let sentence = |text: &str, ids: Vec<String>| RealisedSlot {
            id: "slot".into(),
            purpose: "lead".into(),
            sentences: vec![RealisedSentence {
                text: text.into(),
                insight_ids: ids,
                identity_template: false,
            }],
        };
        let names = vec!["ACME".into(), "Revenue".into()];
        let cases = [
            (
                sentence(
                    "The metric fell from {V1} to {V2}.",
                    vec![insight.id.clone()],
                ),
                "direction",
            ),
            (
                sentence(
                    "The metric increased from {V1} to {V2}.",
                    vec!["invented".into()],
                ),
                "outside its allowed set",
            ),
            (
                sentence(
                    "The metric increased by 20 percent.",
                    vec![insight.id.clone()],
                ),
                "numeric literal",
            ),
            (
                sentence(
                    "The metric increased because demand improved.",
                    vec![insight.id.clone()],
                ),
                "causal connective",
            ),
            (
                sentence(
                    "OtherCorp increased from {V1} to {V2}.",
                    vec![insight.id.clone()],
                ),
                "OtherCorp",
            ),
        ];
        for (candidate, expected) in cases {
            let errors = validate_enrichment(
                &candidate,
                &draft,
                std::slice::from_ref(&insight),
                &names,
                &[],
            );
            assert!(
                errors.iter().any(|error| error.contains(expected)),
                "missing {expected:?} in {errors:?}"
            );
        }

        let valid = sentence(
            "The metric increased from {V1} to {V2}.",
            vec![insight.id.clone()],
        );
        assert!(
            validate_enrichment(&valid, &draft, std::slice::from_ref(&insight), &names, &[],)
                .is_empty()
        );
        let duplicate = validate_enrichment(
            &valid,
            &draft,
            &[insight],
            &names,
            std::slice::from_ref(&valid),
        );
        assert!(duplicate.iter().any(|error| error.contains("repeats")));
    }
}
