use std::collections::BTreeMap;

use rust_decimal::Decimal;

use crate::contracts::{
    EvidenceCard, FollowUp, FollowUpAction, FollowUpCategory, FollowUpCost, FollowUpReadiness,
    Intent, IntentFrame,
};

use super::build;

pub(super) fn from_message(message: &crate::contracts::ThreadMessage) -> Vec<FollowUp> {
    let Some(answer) = message.grounding.as_ref() else {
        return Vec::new();
    };
    let mut signals = large_changes(&message.id.to_string(), &answer.cards);
    signals.extend(eps_reconciliation(&message.id.to_string(), &answer.cards));
    signals.truncate(4);
    signals
}

fn large_changes(anchor: &str, cards: &[EvidenceCard]) -> Vec<FollowUp> {
    let mut grouped = BTreeMap::<(String, String), Vec<(&EvidenceCard, Decimal)>>::new();
    for card in cards {
        if card.source_kind == crate::contracts::SourceKind::Derived {
            continue;
        }
        let Some(key) = card.series_key.as_ref() else {
            continue;
        };
        let Some(value) = exact_value(card) else {
            continue;
        };
        grouped
            .entry((key.entity_id.clone(), key.metric.clone()))
            .or_default()
            .push((card, value));
    }
    let mut output = Vec::new();
    for ((_entity_id, metric), mut series) in grouped {
        series
            .sort_by_key(|(card, _)| card.series_key.as_ref().map_or(0, |key| key.period_ordinal));
        for pair in series.windows(2).rev() {
            let (left, prior) = pair[0];
            let (right, current) = pair[1];
            if prior.is_zero() || period_family(left) != period_family(right) {
                continue;
            }
            let Some(from) = left.series_key.as_ref() else {
                continue;
            };
            let Some(to) = right.series_key.as_ref() else {
                continue;
            };
            // Competing filings for the same period are a discrepancy,
            // never a rise or fall across periods.
            if from.period_ordinal >= to.period_ordinal || from.unit != to.unit {
                continue;
            }
            let Some(change) = current
                .checked_sub(prior)
                .and_then(|delta| delta.checked_div(prior.abs()))
                .and_then(|ratio| ratio.checked_mul(Decimal::ONE_HUNDRED))
            else {
                continue;
            };
            if change.abs() < Decimal::from(20) {
                continue;
            }
            let percent = change.round_dp(1).abs().normalize();
            let direction = if change.is_sign_negative() {
                "fall"
            } else {
                "rise"
            };
            let metric_label = metric.replace('_', " ");
            let label = format!(
                "Why did {}'s {metric_label} {direction} {percent}%?",
                to.entity_name
            );
            let text = format!(
                "Why did {}'s {metric_label} change from {} to {}?",
                to.entity_name, from.period, to.period
            );
            output.push(build(
                anchor,
                &label,
                &format!(
                    "The cited series changed {percent}% from {} to {}.",
                    from.period, to.period
                ),
                FollowUpCategory::Deepen,
                FollowUpAction::Ask {
                    text,
                    frame: Some(frame(
                        &to.entity_name,
                        &metric,
                        &[from.period.clone(), to.period.clone()],
                    )),
                },
                FollowUpReadiness::Ready {
                    expected: Some("a cited period comparison".into()),
                },
                FollowUpCost::Local,
                "signal.large_change",
            ));
            break;
        }
    }
    output
}

fn eps_reconciliation(anchor: &str, cards: &[EvidenceCard]) -> Vec<FollowUp> {
    let mut by_entity_period =
        BTreeMap::<(String, String), BTreeMap<String, (&EvidenceCard, Decimal)>>::new();
    for card in cards {
        if card.source_kind == crate::contracts::SourceKind::Derived {
            continue;
        }
        let Some(key) = card.series_key.as_ref() else {
            continue;
        };
        let Some(value) = exact_value(card) else {
            continue;
        };
        by_entity_period
            .entry((key.entity_id.clone(), key.period.clone()))
            .or_default()
            .insert(normalize_metric(&key.metric), (card, value));
    }
    let mut implied = Vec::<(&EvidenceCard, Decimal)>::new();
    for metrics in by_entity_period.values() {
        let profit = metrics
            .iter()
            .find(|(metric, _)| metric.contains("netprofit") || metric.contains("netincome"))
            .map(|(_, value)| value);
        let eps = metrics
            .iter()
            .find(|(metric, _)| metric.contains("eps") || metric.contains("earningspershare"))
            .map(|(_, value)| value);
        if let (Some((profit_card, profit)), Some((_eps_card, eps))) = (profit, eps)
            && !eps.is_zero()
        {
            implied.push((profit_card, *profit / *eps));
        }
    }
    if implied.len() < 2 {
        return Vec::new();
    }
    implied.sort_by(|left, right| left.1.cmp(&right.1));
    let (min_card, min) = implied[0];
    let (max_card, max) = implied[implied.len() - 1];
    if min.is_zero() || (max - min).abs() / min.abs() <= Decimal::new(2, 2) {
        return Vec::new();
    }
    let Some(key) = max_card.series_key.as_ref() else {
        return Vec::new();
    };
    let difference = ((max - min).abs() / min.abs() * Decimal::ONE_HUNDRED)
        .round_dp(1)
        .normalize();
    vec![build(
        anchor,
        &format!("Check {} EPS against net profit", key.period),
        &format!(
            "{} EPS implies a share count about {difference}% away from the other cited periods.",
            key.period
        ),
        FollowUpCategory::Verify,
        FollowUpAction::Ask {
            text: format!(
                "Check whether {}'s {} EPS reconciles with net profit.",
                key.entity_name, key.period
            ),
            frame: Some(frame(
                &key.entity_name,
                "net_income",
                &[
                    key.period.clone(),
                    min_card
                        .series_key
                        .as_ref()
                        .map_or_else(|| key.period.clone(), |value| value.period.clone()),
                ],
            )),
        },
        FollowUpReadiness::Ready {
            expected: Some("an exact local reconciliation".into()),
        },
        FollowUpCost::Local,
        "signal.eps_reconciliation",
    )]
}

fn exact_value(card: &EvidenceCard) -> Option<Decimal> {
    card.values.values().find_map(|value| {
        let filtered = value
            .chars()
            .filter(|character| character.is_ascii_digit() || matches!(character, '-' | '+' | '.'))
            .collect::<String>();
        filtered.parse().ok()
    })
}

fn period_family(card: &EvidenceCard) -> String {
    let period = card
        .series_key
        .as_ref()
        .map_or("", |key| key.period.as_str())
        .to_ascii_uppercase();
    if period.contains("Q1") {
        "q1"
    } else if period.contains("Q2") {
        "q2"
    } else if period.contains("Q3") {
        "q3"
    } else if period.contains("Q4") {
        "q4"
    } else if period.contains("H1") {
        "h1"
    } else if period.contains("H2") {
        "h2"
    } else {
        "fy"
    }
    .into()
}

fn normalize_metric(value: &str) -> String {
    value
        .to_ascii_lowercase()
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .collect()
}

fn frame(entity: &str, metric: &str, periods: &[String]) -> IntentFrame {
    IntentFrame {
        intent: Intent::Lookup,
        entities: vec![entity.into()],
        metrics: if metric.contains("net") {
            vec![crate::contracts::MetricId::NetIncome]
        } else {
            Vec::new()
        },
        concepts: Vec::new(),
        periods: periods.to_vec(),
        countries: Vec::new(),
        skill: None,
        sources: vec!["local".into()],
        confidence: 1.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contracts::{EvidenceKind, SeriesKey, SourceKind};
    use chrono::Utc;

    fn card(id: &str, metric: &str, period: &str, ordinal: i64, value: &str) -> EvidenceCard {
        EvidenceCard {
            id: id.into(),
            kind: EvidenceKind::Fact,
            label: metric.into(),
            summary: "{V1}".into(),
            values: [("V1".into(), value.into())].into(),
            series_key: Some(SeriesKey {
                entity_id: "company".into(),
                entity_name: "Al Kuzama Trading Co.".into(),
                metric: metric.into(),
                period: period.into(),
                period_ordinal: ordinal,
                unit: None,
            }),
            citation: None,
            source_kind: SourceKind::LocalDocument,
            as_of: Utc::now(),
            confidence: 1.0,
            used_by: Vec::new(),
        }
    }

    #[test]
    fn conflicting_reports_are_not_period_changes() {
        let mut cards = vec![
            card("E1", "revenue", "FY2024", 1, "100"),
            card("E2", "revenue", "FY2024", 1, "180"),
        ];
        assert!(large_changes("a", &cards).is_empty());
        let first = cards[0].series_key.as_mut().unwrap();
        first.period = "FY2023".into();
        first.period_ordinal = 0;
        first.unit = Some("different unit".into());
        assert!(large_changes("a", &cards).is_empty());
    }

    #[test]
    fn finds_large_change_and_eps_identity_break() {
        let cards = vec![
            card("E1", "net_profit", "2024-06-30 Q2", 1, "18,265,806"),
            card("E2", "eps", "2024-06-30 Q2", 1, "5.19"),
            card("E3", "net_profit", "2025-06-30 Q2", 2, "10,775,886"),
            card("E4", "eps", "2025-06-30 Q2", 2, "3.07"),
            card("E5", "net_profit", "2025-12-31 FY", 3, "22,441,566"),
            card("E6", "eps", "2025-12-31 FY", 3, "6.09"),
        ];
        assert!(!large_changes("a", &cards).is_empty());
        assert!(!eps_reconciliation("a", &cards).is_empty());
    }

    #[test]
    fn large_change_ask_with_frame_round_trips() {
        let cards = vec![
            card("E1", "lease_liability", "2022-12-31", 1, "-6254395"),
            card("E2", "lease_liability", "2023-12-31", 2, "-9123456"),
        ];
        let follow_up = large_changes("message", &cards).remove(0);
        let encoded = serde_json::to_string(&follow_up).unwrap();
        let decoded: FollowUp = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, follow_up);
    }
}
