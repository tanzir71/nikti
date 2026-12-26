use std::collections::BTreeMap;

use crate::contracts::EvidenceCard;

use super::{
    super::contracts::Run,
    cite::CitationRegistry,
    pivot::{decimal_value, humanize},
};

pub fn deterministic_summary(cards: &[EvidenceCard], citations: &mut CitationRegistry) -> Vec<Run> {
    let mut series = BTreeMap::<String, Vec<&EvidenceCard>>::new();
    for card in cards {
        if let Some(key) = &card.series_key {
            series.entry(key.metric.clone()).or_default().push(card);
        }
    }
    let Some((metric, mut values)) = series.into_iter().find(|(_, values)| values.len() >= 2)
    else {
        return vec![Run::text(format!(
            "This document contains {} verified evidence {}.",
            cards.len(),
            if cards.len() == 1 { "card" } else { "cards" }
        ))];
    };
    values.sort_by_key(|card| {
        card.series_key
            .as_ref()
            .map(|key| key.period_ordinal)
            .unwrap_or_default()
    });
    let parsed = values
        .iter()
        .filter_map(|card| decimal_value(card).map(|value| (*card, value)))
        .collect::<Vec<_>>();
    if parsed.len() < 2 {
        return vec![Run::text(format!(
            "The document includes verified observations for {}.",
            humanize(&metric)
        ))];
    }
    let cite = citations.cite(parsed.last().expect("two parsed values").0);
    let comparisons = parsed
        .windows(2)
        .map(|pair| pair[1].1.cmp(&pair[0].1))
        .collect::<Vec<_>>();
    let sentence = if comparisons.iter().all(|ordering| ordering.is_gt()) {
        format!(
            "{} increased in each of the {} reported periods.",
            humanize(&metric),
            spell_small_number(parsed.len())
        )
    } else if comparisons.iter().all(|ordering| ordering.is_lt()) {
        format!(
            "{} decreased in each of the {} reported periods.",
            humanize(&metric),
            spell_small_number(parsed.len())
        )
    } else if comparisons.iter().all(|ordering| ordering.is_eq()) {
        let first = parsed
            .first()
            .and_then(|(card, _)| card.series_key.as_ref())
            .map(|key| key.period.as_str())
            .unwrap_or("the first period");
        let last = parsed
            .last()
            .and_then(|(card, _)| card.series_key.as_ref())
            .map(|key| key.period.as_str())
            .unwrap_or("the latest period");
        format!(
            "{} was unchanged between {first} and {last}.",
            humanize(&metric)
        )
    } else {
        let last = parsed
            .last()
            .and_then(|(card, _)| card.series_key.as_ref())
            .map(|key| key.period.as_str())
            .unwrap_or("the latest period");
        let direction = comparisons.last().map_or("changed", |ordering| {
            if ordering.is_gt() {
                "rose"
            } else if ordering.is_lt() {
                "fell"
            } else {
                "was unchanged"
            }
        });
        format!(
            "{} {direction} in {last} after a mixed trend.",
            humanize(&metric)
        )
    };
    vec![Run::text(sentence), Run::Cite { number: cite }]
}

pub fn figure_free_headline(runs: &[Run]) -> String {
    let mut source = runs
        .iter()
        .filter_map(|run| match run {
            Run::Text { text, .. } => Some(text.as_str()),
            Run::Cite { .. } | Run::Value { .. } => None,
        })
        .collect::<Vec<_>>()
        .join(" ");
    source = source
        .split_whitespace()
        .filter(|word| !word.chars().any(|character| character.is_ascii_digit()))
        .collect::<Vec<_>>()
        .join(" ");
    if source.chars().count() <= 70 {
        return source;
    }
    let mut headline = source.chars().take(69).collect::<String>();
    if let Some(space) = headline.rfind(' ') {
        headline.truncate(space);
    }
    headline.push('…');
    headline
}

fn spell_small_number(value: usize) -> String {
    match value {
        2 => "two".into(),
        3 => "three".into(),
        4 => "four".into(),
        5 => "five".into(),
        6 => "six".into(),
        7 => "seven".into(),
        8 => "eight".into(),
        9 => "nine".into(),
        _ => value.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headline_removes_figures_and_caps_length() {
        let headline = figure_free_headline(&[Run::text(
            "Revenue increased in each of the three reported periods and remained supported by verified filings for FY2025.",
        )]);
        assert!(headline.chars().count() <= 70);
        assert!(!headline.chars().any(|character| character.is_ascii_digit()));
    }
}
