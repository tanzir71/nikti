use std::{collections::BTreeMap, str::FromStr};

use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Serialize};

use crate::{
    contracts::{EvidenceCard, SkillDataset},
    documents::insights::{
        Direction, Insight, InsightKind, InsightSeverity, InsightSubject, Polarity,
    },
};

pub mod fiscal_context;
pub mod rate_environment;
pub mod regulatory_basis;
pub mod saudi_macro_context;
pub mod sector_environment;

/// Compiles the evidence-card series into the small, typed facts consumed by
/// the deterministic realiser and the optional wording model. Content
/// selection stays in Rust; the model never sees an unbounded evidence set.
pub fn compile_insights(dataset: &SkillDataset) -> Vec<Insight> {
    let mut groups = BTreeMap::<(String, String), Vec<&EvidenceCard>>::new();
    for card in &dataset.provenance {
        if let Some(key) = &card.series_key {
            groups
                .entry((key.entity_id.clone(), key.metric.clone()))
                .or_default()
                .push(card);
        }
    }

    let mut insights = Vec::new();
    for ((_entity_id, metric), mut cards) in groups {
        cards.sort_by(|left, right| {
            let left_key = left.series_key.as_ref().expect("grouped series card");
            let right_key = right.series_key.as_ref().expect("grouped series card");
            left_key
                .period_ordinal
                .cmp(&right_key.period_ordinal)
                .then(left.id.cmp(&right.id))
        });
        let Some(latest) = cards.last().copied() else {
            continue;
        };
        let latest_key = latest.series_key.as_ref().expect("grouped series card");
        let Some(latest_value) = display_value(latest) else {
            continue;
        };
        let previous = cards
            .iter()
            .rev()
            .skip(1)
            .copied()
            .find_map(|card| display_value(card).map(|value| (card, value)));
        let (kind, periods, values, direction, delta_percent, card_ids) =
            if let Some((previous, previous_value)) = previous {
                let previous_key = previous.series_key.as_ref().expect("grouped series card");
                let previous_decimal = decimal_value(&previous_value);
                let latest_decimal = decimal_value(&latest_value);
                let direction = match previous_decimal.zip(latest_decimal) {
                    Some((left, right)) if right > left => Direction::Up,
                    Some((left, right)) if right < left => Direction::Down,
                    Some(_) => Direction::Flat,
                    None => Direction::NotApplicable,
                };
                let delta = previous_decimal
                    .zip(latest_decimal)
                    .and_then(|(left, right)| {
                        (left != Decimal::ZERO).then(|| {
                            ((right - left) / left * Decimal::from(100))
                                .round_dp_with_strategy(1, RoundingStrategy::MidpointAwayFromZero)
                        })
                    });
                (
                    InsightKind::Trend,
                    vec![previous_key.period.clone(), latest_key.period.clone()],
                    BTreeMap::from([("V1".into(), previous_value), ("V2".into(), latest_value)]),
                    direction,
                    delta,
                    vec![previous.id.clone(), latest.id.clone()],
                )
            } else {
                (
                    InsightKind::Finding,
                    vec![latest_key.period.clone()],
                    BTreeMap::from([("V".into(), latest_value)]),
                    Direction::NotApplicable,
                    None,
                    vec![latest.id.clone()],
                )
            };
        let severity = match delta_percent.map(|value| value.abs()) {
            Some(value) if value >= Decimal::from(20) => InsightSeverity::High,
            Some(value) if value >= Decimal::from(10) => InsightSeverity::Medium,
            Some(_) => InsightSeverity::Low,
            None => InsightSeverity::Info,
        };
        insights.push(Insight::new(
            kind,
            InsightSubject {
                entity: latest_key.entity_name.clone(),
                metrics: vec![metric.clone()],
                periods,
                peers: Vec::new(),
            },
            values,
            Vec::new(),
            direction,
            Polarity::Neutral,
            severity,
            delta_percent,
            None,
            card_ids,
            section_for_metric(&metric),
        ));
    }

    for gap in &dataset.gaps {
        insights.push(Insight::new(
            InsightKind::Gap,
            InsightSubject {
                entity: String::new(),
                metrics: vec![gap.key.clone()],
                periods: Vec::new(),
                peers: Vec::new(),
            },
            BTreeMap::from([
                ("Item".into(), humanize(&gap.key)),
                ("Unlock".into(), gap.reason.clone()),
            ]),
            Vec::new(),
            Direction::NotApplicable,
            Polarity::Neutral,
            InsightSeverity::Info,
            None,
            None,
            Vec::new(),
            "risks",
        ));
    }

    insights.sort_by(|left, right| {
        left.section
            .cmp(&right.section)
            .then(left.id.cmp(&right.id))
    });
    insights
}

fn display_value(card: &EvidenceCard) -> Option<String> {
    let year = card.series_key.as_ref().map(|key| {
        key.period
            .chars()
            .filter(char::is_ascii_digit)
            .collect::<String>()
    });
    card.values
        .iter()
        .filter(|(_, value)| !value.trim().is_empty())
        .find(|(_, value)| year.as_deref().is_none_or(|year| value.trim() != year))
        .or_else(|| {
            card.values
                .iter()
                .find(|(_, value)| !value.trim().is_empty())
        })
        .map(|(_, value)| value.clone())
}

fn decimal_value(value: &str) -> Option<Decimal> {
    let cleaned = value
        .trim()
        .trim_end_matches('%')
        .replace(',', "")
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_owned();
    Decimal::from_str(&cleaned).ok()
}

fn section_for_metric(metric: &str) -> &'static str {
    let words = metric.to_ascii_lowercase();
    if ["cash", "cfo", "accrual", "receiv", "working_capital"]
        .iter()
        .any(|needle| words.contains(needle))
    {
        "cash"
    } else if ["asset", "liabil", "debt", "equity", "leverage", "liquid"]
        .iter()
        .any(|needle| words.contains(needle))
    {
        "balance"
    } else if ["related", "customer_concentration"]
        .iter()
        .any(|needle| words.contains(needle))
    {
        "related"
    } else if [
        "score",
        "beneish",
        "altman",
        "benford",
        "restatement",
        "reconcil",
    ]
    .iter()
    .any(|needle| words.contains(needle))
    {
        "integrity"
    } else {
        "financial"
    }
}

fn humanize(value: &str) -> String {
    let mut output = value.replace(['_', '-'], " ");
    if let Some(first) = output.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    output
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "state",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum ScreenResult<T> {
    Run(T),
    NotRun { reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScoreResult {
    pub score: Decimal,
    pub band: String,
    pub formula: String,
}

#[derive(Debug, Clone, Copy)]
pub struct BeneishInputs {
    pub dsri: Decimal,
    pub gmi: Decimal,
    pub aqi: Decimal,
    pub sgi: Decimal,
    pub depi: Decimal,
    pub sgai: Decimal,
    pub tata: Decimal,
    pub lvgi: Decimal,
}

pub fn beneish_m(input: BeneishInputs, flag_above: Decimal) -> ScoreResult {
    let score = Decimal::new(-484, 2)
        + Decimal::new(92, 2) * input.dsri
        + Decimal::new(528, 3) * input.gmi
        + Decimal::new(404, 3) * input.aqi
        + Decimal::new(892, 3) * input.sgi
        + Decimal::new(115, 3) * input.depi
        - Decimal::new(172, 3) * input.sgai
        + Decimal::new(4679, 3) * input.tata
        - Decimal::new(327, 3) * input.lvgi;
    ScoreResult {
        score: rounded(score, 3),
        band: if score > flag_above { "review" } else { "below_threshold" }.into(),
        formula: "-4.84 + 0.92*DSRI + 0.528*GMI + 0.404*AQI + 0.892*SGI + 0.115*DEPI - 0.172*SGAI + 4.679*TATA - 0.327*LVGI".into(),
    }
}

#[derive(Debug, Clone, Copy)]
pub struct AltmanInputs {
    pub current_assets: Decimal,
    pub current_liabilities: Decimal,
    pub total_assets: Decimal,
    pub retained_earnings: Decimal,
    pub ebit: Decimal,
    pub equity: Decimal,
    pub total_liabilities: Decimal,
}

pub fn altman_z_em(
    input: AltmanInputs,
    safe: Decimal,
    distress: Decimal,
) -> ScreenResult<ScoreResult> {
    if input.total_assets == Decimal::ZERO || input.total_liabilities == Decimal::ZERO {
        return ScreenResult::NotRun {
            reason: "Total assets and total liabilities must be non-zero".into(),
        };
    }
    let x1 = (input.current_assets - input.current_liabilities) / input.total_assets;
    let x2 = input.retained_earnings / input.total_assets;
    let x3 = input.ebit / input.total_assets;
    let x4 = input.equity / input.total_liabilities;
    let score = Decimal::new(325, 2)
        + Decimal::new(656, 2) * x1
        + Decimal::new(326, 2) * x2
        + Decimal::new(672, 2) * x3
        + Decimal::new(105, 2) * x4;
    ScreenResult::Run(ScoreResult {
        score: rounded(score, 3),
        band: if score > safe {
            "safe"
        } else if score < distress {
            "distress"
        } else {
            "grey"
        }
        .into(),
        formula: "3.25 + 6.56*X1 + 3.26*X2 + 6.72*X3 + 1.05*X4".into(),
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BenfordResult {
    pub sample_size: u32,
    pub observed: Vec<Decimal>,
    pub expected: Vec<Decimal>,
    pub mad: Decimal,
    pub band: String,
}

pub fn benford_first_digit(values: &[Decimal], minimum: usize) -> ScreenResult<BenfordResult> {
    let digits = values
        .iter()
        .filter_map(first_non_zero_digit)
        .collect::<Vec<_>>();
    if digits.len() < minimum {
        return ScreenResult::NotRun {
            reason: format!(
                "{} independent values are available; at least {minimum} are required",
                digits.len()
            ),
        };
    }
    let expected = [
        "0.30103", "0.176091", "0.124939", "0.09691", "0.079181", "0.066947", "0.057992",
        "0.051153", "0.045757",
    ]
    .map(|value| {
        value
            .parse::<Decimal>()
            .expect("Benford constants are exact")
    });
    let denominator = Decimal::from(digits.len() as u64);
    let observed = (1_u8..=9)
        .map(|digit| {
            Decimal::from(digits.iter().filter(|value| **value == digit).count() as u64)
                / denominator
        })
        .collect::<Vec<_>>();
    let mad = observed
        .iter()
        .zip(expected)
        .map(|(actual, expected)| (*actual - expected).abs())
        .sum::<Decimal>()
        / Decimal::from(9);
    let band = if mad < Decimal::new(6, 3) {
        "close"
    } else if mad < Decimal::new(12, 3) {
        "acceptable"
    } else if mad < Decimal::new(15, 3) {
        "marginal"
    } else {
        "nonconforming"
    };
    ScreenResult::Run(BenfordResult {
        sample_size: digits.len() as u32,
        observed: observed
            .into_iter()
            .map(|value| rounded(value, 6))
            .collect(),
        expected: expected.into_iter().collect(),
        mad: rounded(mad, 6),
        band: band.into(),
    })
}

fn first_non_zero_digit(value: &Decimal) -> Option<u8> {
    value
        .abs()
        .normalize()
        .to_string()
        .chars()
        .find_map(|character| match character {
            '1'..='9' => character.to_digit(10).map(|digit| digit as u8),
            _ => None,
        })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DivergenceResult {
    pub receivables_growth_percent: Decimal,
    pub revenue_growth_percent: Decimal,
    pub gap_percentage_points: Decimal,
    pub dso_change_days: Option<Decimal>,
    pub flagged: bool,
}

pub fn receivables_divergence(
    receivables_previous: Decimal,
    receivables_current: Decimal,
    revenue_previous: Decimal,
    revenue_current: Decimal,
    dso_previous: Option<Decimal>,
    dso_current: Option<Decimal>,
    gap_threshold: Decimal,
    dso_threshold: Decimal,
) -> ScreenResult<DivergenceResult> {
    if receivables_previous == Decimal::ZERO || revenue_previous == Decimal::ZERO {
        return ScreenResult::NotRun {
            reason: "Prior receivables and revenue must be non-zero".into(),
        };
    }
    let receivables_growth =
        (receivables_current - receivables_previous) / receivables_previous * Decimal::from(100);
    let revenue_growth =
        (revenue_current - revenue_previous) / revenue_previous * Decimal::from(100);
    let gap = receivables_growth - revenue_growth;
    let dso_change = dso_previous
        .zip(dso_current)
        .map(|(previous, current)| current - previous);
    ScreenResult::Run(DivergenceResult {
        receivables_growth_percent: rounded(receivables_growth, 1),
        revenue_growth_percent: rounded(revenue_growth, 1),
        gap_percentage_points: rounded(gap, 1),
        dso_change_days: dso_change.map(|value| rounded(value, 1)),
        flagged: gap > gap_threshold || dso_change.is_some_and(|change| change > dso_threshold),
    })
}

pub fn accruals(
    net_income: Decimal,
    cash_from_operations: Decimal,
    assets_previous: Decimal,
    assets_current: Decimal,
) -> ScreenResult<Decimal> {
    let average_assets = (assets_previous + assets_current) / Decimal::from(2);
    if average_assets == Decimal::ZERO {
        return ScreenResult::NotRun {
            reason: "Average total assets are zero".into(),
        };
    }
    ScreenResult::Run(rounded(
        (net_income - cash_from_operations) / average_assets,
        4,
    ))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CashConversionResult {
    pub cfo_to_net_income: Option<Decimal>,
    pub cfo_to_ebitda: Option<Decimal>,
}

pub fn cash_conversion(
    cfo: Decimal,
    net_income: Decimal,
    ebitda: Option<Decimal>,
) -> CashConversionResult {
    CashConversionResult {
        cfo_to_net_income: (net_income != Decimal::ZERO).then(|| rounded(cfo / net_income, 2)),
        cfo_to_ebitda: ebitda
            .filter(|value| *value != Decimal::ZERO)
            .map(|value| rounded(cfo / value, 2)),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MaturityResult {
    pub due_within_year: Decimal,
    pub share_of_debt: Decimal,
    pub cash_cover: Decimal,
    pub flagged: bool,
}

pub fn maturity_refinancing(
    due_within_year: Decimal,
    total_debt: Decimal,
    cash: Decimal,
    share_threshold: Decimal,
    cover_threshold: Decimal,
) -> ScreenResult<MaturityResult> {
    if total_debt == Decimal::ZERO || due_within_year == Decimal::ZERO {
        return ScreenResult::NotRun {
            reason: "Debt and debt due within twelve months must be non-zero".into(),
        };
    }
    let share = due_within_year / total_debt;
    let cover = cash / due_within_year;
    ScreenResult::Run(MaturityResult {
        due_within_year,
        share_of_debt: rounded(share, 3),
        cash_cover: rounded(cover, 3),
        flagged: share > share_threshold && cover < cover_threshold,
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConsistencyResult {
    pub label: String,
    pub reported: Decimal,
    pub recomputed: Decimal,
    pub difference: Decimal,
    pub passed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestatementDifference {
    pub originally_reported: Decimal,
    pub restated_comparative: Decimal,
    pub difference: Decimal,
}

pub fn restatement_difference(
    originally_reported: Decimal,
    restated_comparative: Decimal,
) -> RestatementDifference {
    RestatementDifference {
        originally_reported,
        restated_comparative,
        difference: restated_comparative - originally_reported,
    }
}

pub fn statement_consistency(
    label: &str,
    reported: Decimal,
    components: &[Decimal],
    tolerance: Decimal,
) -> ConsistencyResult {
    let recomputed = components.iter().copied().sum::<Decimal>();
    let difference = reported - recomputed;
    ConsistencyResult {
        label: label.into(),
        reported,
        recomputed,
        difference,
        passed: difference.abs() <= tolerance.abs(),
    }
}

fn rounded(value: Decimal, scale: u32) -> Decimal {
    value.round_dp_with_strategy(scale, RoundingStrategy::MidpointAwayFromZero)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(value: &str) -> Decimal {
        Decimal::from_str(value).unwrap()
    }

    #[test]
    fn target_sample_beneish_and_altman_scores_match_the_hand_computation() {
        let beneish = beneish_m(
            BeneishInputs {
                dsri: d("1.115761031011504527277500957"),
                gmi: d("0.9853417233645682668798222727"),
                aqi: d("1.010115456726897086549424768"),
                sgi: d("1.072512698237775128485127784"),
                depi: d("0.9886121795326807399955334606"),
                sgai: d("0.9903857135702891410168372744"),
                tata: d("-0.03480480539687738528597680189"),
                lvgi: d("0.9690358456439018232213749806"),
            },
            d("-1.78"),
        );
        assert_eq!(beneish.score.round_dp(2), d("-2.46"));
        assert_eq!(beneish.band, "below_threshold");

        let altman = altman_z_em(
            AltmanInputs {
                current_assets: Decimal::from(631_129),
                current_liabilities: Decimal::from(438_086),
                total_assets: Decimal::from(2_485_289),
                retained_earnings: Decimal::from(998_873),
                ebit: Decimal::from(249_847),
                equity: Decimal::from(1_798_873),
                total_liabilities: Decimal::from(686_416),
            },
            d("2.6"),
            d("1.1"),
        );
        assert!(matches!(
            altman,
            ScreenResult::Run(ScoreResult { score, band, .. })
                if score.round_dp(2) == d("8.50") && band == "safe"
        ));
    }

    #[test]
    fn target_sample_restatement_and_maturity_values_remain_exact() {
        let increase = restatement_difference(Decimal::from(171_905), Decimal::from(179_465));
        assert_eq!(increase.difference, Decimal::from(7_560));
        let decrease = restatement_difference(Decimal::from(179_465), Decimal::from(171_905));
        assert_eq!(decrease.difference, Decimal::from(-7_560));

        let maturity = maturity_refinancing(
            Decimal::from(230_000),
            Decimal::from(412_000),
            Decimal::from(125_279),
            d("0.4"),
            Decimal::ONE,
        );
        assert!(matches!(
            maturity,
            ScreenResult::Run(MaturityResult {
                share_of_debt,
                cash_cover,
                flagged: true,
                ..
            }) if share_of_debt == d("0.558") && cash_cover == d("0.545")
        ));
    }

    #[test]
    fn benford_declines_below_the_independent_value_floor() {
        let result = benford_first_digit(&[Decimal::from(123), Decimal::from(456)], 300);
        assert!(
            matches!(result, ScreenResult::NotRun { reason } if reason.contains("at least 300"))
        );
    }

    #[test]
    fn maturity_flags_a_refinancing_wall_only_when_both_conditions_hold() {
        let result = maturity_refinancing(
            Decimal::from(60),
            Decimal::from(100),
            Decimal::from(30),
            Decimal::new(4, 1),
            Decimal::ONE,
        );
        assert!(matches!(
            result,
            ScreenResult::Run(MaturityResult { flagged: true, .. })
        ));
    }

    #[test]
    fn statement_consistency_uses_exact_decimal_arithmetic() {
        let result = statement_consistency(
            "Assets",
            Decimal::from(100),
            &[Decimal::from(40), Decimal::from(60)],
            Decimal::ZERO,
        );
        assert!(result.passed);
        assert_eq!(result.difference, Decimal::ZERO);
    }
}
