pub mod lexicon;
pub mod templates;

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::{blueprints::SlotPurpose, insights::Insight};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RealisedSentence {
    pub text: String,
    pub insight_ids: Vec<String>,
    pub identity_template: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RealisedSlot {
    pub id: String,
    pub purpose: String,
    pub sentences: Vec<RealisedSentence>,
}

pub fn realise_slot(slot_id: &str, purpose: SlotPurpose, insights: &[Insight]) -> RealisedSlot {
    let mut ranked = insights.iter().collect::<Vec<_>>();
    ranked.sort_by(|left, right| {
        right
            .materiality
            .cmp(&left.materiality)
            .then(left.section.cmp(&right.section))
            .then(left.id.cmp(&right.id))
    });
    let mut metrics = BTreeSet::new();
    let mut sentences = Vec::new();
    for insight in ranked {
        let metric = insight
            .subject
            .metrics
            .first()
            .cloned()
            .unwrap_or_else(|| "item".into());
        if purpose != SlotPurpose::Compare && !metrics.insert(metric) {
            continue;
        }
        sentences.push(realise_insight(slot_id, purpose, insight));
        if sentences.len() == 4 {
            break;
        }
    }
    RealisedSlot {
        id: slot_id.into(),
        purpose: format!("{purpose:?}").to_ascii_lowercase(),
        sentences,
    }
}

fn realise_insight(slot_id: &str, purpose: SlotPurpose, insight: &Insight) -> RealisedSentence {
    let (templates, identity_template) = templates::for_insight(insight, purpose);
    let digest = Sha256::digest(format!("{slot_id}:{}", insight.id).as_bytes());
    let template = templates[(digest[0] as usize) % templates.len()];
    let mut values = insight.values.clone();
    values.entry("Metric".into()).or_insert_with(|| {
        insight
            .subject
            .metrics
            .first()
            .map(|value| lexicon::humanize(value))
            .unwrap_or_else(|| "Item".into())
    });
    values.entry("A".into()).or_insert_with(|| {
        insight
            .subject
            .metrics
            .first()
            .map(|value| lexicon::humanize(value))
            .unwrap_or_else(|| "Item A".into())
    });
    values.entry("B".into()).or_insert_with(|| {
        insight
            .subject
            .metrics
            .get(1)
            .map(|value| lexicon::humanize(value))
            .unwrap_or_else(|| "Item B".into())
    });
    values.entry("P".into()).or_insert_with(|| {
        insight
            .subject
            .periods
            .last()
            .cloned()
            .unwrap_or_else(|| "the period".into())
    });
    values.entry("P1".into()).or_insert_with(|| {
        insight
            .subject
            .periods
            .first()
            .cloned()
            .unwrap_or_else(|| "the prior period".into())
    });
    values.entry("P2".into()).or_insert_with(|| {
        insight
            .subject
            .periods
            .last()
            .cloned()
            .unwrap_or_else(|| "the period".into())
    });
    values
        .entry("verb".into())
        .or_insert_with(|| lexicon::direction_verb(insight.direction).into());
    for derived in &insight.derived {
        values
            .entry(derived.key.clone())
            .or_insert_with(|| format!("{} {}", derived.value, derived.scale));
    }
    let text = substitute(template, &values);
    RealisedSentence {
        text,
        insight_ids: vec![insight.id.clone()],
        identity_template,
    }
}

fn substitute(template: &str, values: &BTreeMap<String, String>) -> String {
    let mut output = template.to_owned();
    for (key, value) in values {
        output = output.replace(&format!("{{{key}}}"), value);
    }
    // An absent optional placeholder must stay visible as an evidence gap, not
    // become fabricated prose.
    let placeholders = regex::Regex::new(r"\{[^}]+\}").expect("static placeholder regex");
    placeholders.replace_all(&output, "—").into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::documents::insights::{
        Direction, Insight, InsightKind, InsightSeverity, InsightSubject, Polarity,
    };
    use rust_decimal::Decimal;
    use std::collections::BTreeMap;

    fn trend() -> Insight {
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
            vec!["E1".into()],
            "4.1",
        )
    }

    #[test]
    fn realisation_is_byte_stable_and_uses_only_insight_values() {
        let insight = trend();
        let first = realise_slot(
            "financial.lead",
            SlotPurpose::Lead,
            std::slice::from_ref(&insight),
        );
        let second = realise_slot("financial.lead", SlotPurpose::Lead, &[insight]);
        assert_eq!(first, second);
        assert!(first.sentences[0].text.contains("120"));
        assert_eq!(first.sentences[0].insight_ids.len(), 1);
    }
}
