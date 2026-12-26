//! Cheap, deterministic local screens used by the guided-start idea engine.
//!
//! A refresh never calls the network or a model. It appends an observation only
//! when a detector's exact input fingerprint changes, so a later clear result
//! supersedes (without deleting) an earlier flag.

use std::collections::{BTreeMap, BTreeSet};

use rusqlite::{OptionalExtension, params};
use rust_decimal::Decimal;
use serde::Serialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{
    documents::producers::{ScreenResult, maturity_refinancing, receivables_divergence},
    index::database::Database,
};

const RECEIVABLES: &str = "balance_sheet.receivables";
const REVENUE: &str = "income_statement.revenue";
const SHORT_TERM_DEBT: &str = "balance_sheet.short_term_debt";
const LONG_TERM_DEBT: &str = "balance_sheet.long_term_debt";
const CASH: &str = "balance_sheet.cash_and_equivalents";
const METHOD_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RefreshSummary {
    pub observations_written: u32,
    pub active_flags: u32,
}

#[derive(Debug, Clone)]
struct FactPoint {
    period: String,
    value: Decimal,
    raw_value: String,
    unit: Option<String>,
    scale: Option<i64>,
    source_at: i64,
}

type EntityFacts = BTreeMap<String, Vec<FactPoint>>;

#[derive(Debug, Clone)]
struct RelatedAmount {
    period: Option<String>,
    value: Decimal,
    raw_value: String,
    unit: Option<String>,
    scale: Option<i64>,
    source_at: i64,
}

#[derive(Debug, Clone)]
struct RestatementClaim {
    metric: String,
    period: String,
    value: String,
    index: i64,
    source_at: i64,
}

#[derive(Debug, Clone)]
struct Observation {
    entity_id: String,
    detector: &'static str,
    state: &'static str,
    severity: &'static str,
    headline: String,
    topic: &'static str,
    source_at: i64,
    input_fingerprint: String,
    detail: String,
}

pub fn refresh(database: &Database, now: i64) -> Result<RefreshSummary, String> {
    let (entities, facts, related, restatements, thresholds) = database
        .with_connection(|connection| {
            let entities = {
                let mut statement = connection.prepare(
                    "SELECT id FROM entities WHERE kind='company' ORDER BY id COLLATE BINARY",
                )?;
                statement
                    .query_map([], |row| row.get::<_, String>(0))?
                    .collect::<Result<Vec<_>, _>>()?
            };
            let mut facts = BTreeMap::<String, EntityFacts>::new();
            {
                let mut statement = connection.prepare(
                    "SELECT resolved.entity_id,resolved.model_id,resolved.period,resolved.value,
                       resolved.unit,resolved.scale,
                       coalesce(claim.record_as_of,claim.fetched_at,resolved.resolved_at)
                     FROM resolved_facts resolved
                     LEFT JOIN fact_claims claim ON claim.id=resolved.selected_claim_id
                     WHERE resolved.method<>'unresolved' AND resolved.value IS NOT NULL
                     ORDER BY resolved.entity_id,resolved.model_id,resolved.period",
                )?;
                for row in statement
                    .query_map([], |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, String>(1)?,
                            row.get::<_, String>(2)?,
                            row.get::<_, String>(3)?,
                            row.get::<_, Option<String>>(4)?,
                            row.get::<_, Option<i64>>(5)?,
                            row.get::<_, i64>(6)?,
                        ))
                    })?
                    .collect::<Result<Vec<_>, _>>()?
                {
                    let (entity_id, metric, period, raw_value, unit, scale, source_at) = row;
                    let Ok(value) = raw_value.parse::<Decimal>() else {
                        continue;
                    };
                    facts
                        .entry(entity_id)
                        .or_default()
                        .entry(metric)
                        .or_default()
                        .push(FactPoint {
                            period,
                            value,
                            raw_value,
                            unit,
                            scale,
                            source_at,
                        });
                }
            }
            let mut related = BTreeMap::<String, Vec<RelatedAmount>>::new();
            {
                let mut statement = connection.prepare(
                    "SELECT src,period,value,unit,scale,fetched_at
                     FROM edges
                     WHERE value IS NOT NULL AND (
                       lower(kind) LIKE '%related%' OR lower(kind) LIKE '%counterparty%'
                       OR lower(kind) LIKE '%party%'
                     )
                     ORDER BY src,period,id",
                )?;
                for row in statement
                    .query_map([], |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, Option<String>>(1)?,
                            row.get::<_, String>(2)?,
                            row.get::<_, Option<String>>(3)?,
                            row.get::<_, Option<i64>>(4)?,
                            row.get::<_, i64>(5)?,
                        ))
                    })?
                    .collect::<Result<Vec<_>, _>>()?
                {
                    let (entity_id, period, raw_value, unit, scale, source_at) = row;
                    let Ok(value) = raw_value.parse::<Decimal>() else {
                        continue;
                    };
                    related.entry(entity_id).or_default().push(RelatedAmount {
                        period,
                        value,
                        raw_value,
                        unit,
                        scale,
                        source_at,
                    });
                }
            }
            let mut restatements = BTreeMap::<String, Vec<RestatementClaim>>::new();
            {
                let mut statement = connection.prepare(
                    "SELECT entity_id,model_id,period,value,restatement_index,record_as_of
                     FROM fact_claims
                     ORDER BY entity_id,model_id,period,currency,restatement_index,record_as_of,id",
                )?;
                for row in statement
                    .query_map([], |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            RestatementClaim {
                                metric: row.get(1)?,
                                period: row.get(2)?,
                                value: row.get(3)?,
                                index: row.get(4)?,
                                source_at: row.get(5)?,
                            },
                        ))
                    })?
                    .collect::<Result<Vec<_>, _>>()?
                {
                    restatements.entry(row.0).or_default().push(row.1);
                }
            }
            let mut thresholds = BTreeMap::<String, Decimal>::new();
            {
                let mut statement =
                    connection.prepare("SELECT key,value FROM review_thresholds ORDER BY key")?;
                for (key, value) in statement
                    .query_map([], |row| {
                        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                    })?
                    .collect::<Result<Vec<_>, _>>()?
                {
                    if let Ok(value) = value.parse::<Decimal>() {
                        thresholds.insert(key, value);
                    }
                }
            }
            Ok((entities, facts, related, restatements, thresholds))
        })
        .map_err(|error| error.to_string())?;

    let mut observations = Vec::with_capacity(entities.len().saturating_mul(5));
    for entity_id in entities {
        let entity_facts = facts.get(&entity_id).cloned().unwrap_or_default();
        observations.push(receivables_screen(
            &entity_id,
            &entity_facts,
            threshold(&thresholds, "receivables_growth_gap", "10"),
            threshold(&thresholds, "dso_rise", "5"),
            now,
        ));
        observations.push(related_party_screen(
            &entity_id,
            &entity_facts,
            related.get(&entity_id).map(Vec::as_slice).unwrap_or(&[]),
            threshold(&thresholds, "related_party_share", "0.1"),
            now,
        ));
        observations.push(restatement_screen(
            &entity_id,
            restatements
                .get(&entity_id)
                .map(Vec::as_slice)
                .unwrap_or(&[]),
            now,
        ));
        observations.push(maturity_screen(
            &entity_id,
            &entity_facts,
            threshold(&thresholds, "maturity_share", "0.4"),
            threshold(&thresholds, "cash_cover", "1"),
            now,
        ));
        observations.push(covenant_screen(
            &entity_id,
            &entity_facts,
            threshold(&thresholds, "covenant_headroom", "0.1"),
            now,
        ));
    }
    observations.sort_by(|left, right| {
        left.entity_id
            .cmp(&right.entity_id)
            .then_with(|| left.detector.cmp(right.detector))
    });

    database
        .with_connection(|connection| {
            let transaction = connection.transaction()?;
            let mut summary = RefreshSummary::default();
            for observation in observations {
                let previous = transaction
                    .query_row(
                        "SELECT input_fingerprint FROM idea_screen_observations
                         WHERE entity_id=?1 AND detector=?2
                         ORDER BY observed_at DESC,rowid DESC LIMIT 1",
                        params![observation.entity_id, observation.detector],
                        |row| row.get::<_, String>(0),
                    )
                    .optional()?;
                if previous.as_deref() == Some(observation.input_fingerprint.as_str()) {
                    continue;
                }
                transaction.execute(
                    "INSERT INTO idea_screen_observations(
                       id,entity_id,detector,state,severity,headline,topic,source_at,
                       input_fingerprint,detail,observed_at
                     ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
                    params![
                        Uuid::new_v4().to_string(),
                        observation.entity_id,
                        observation.detector,
                        observation.state,
                        observation.severity,
                        observation.headline,
                        observation.topic,
                        observation.source_at,
                        observation.input_fingerprint,
                        observation.detail,
                        now,
                    ],
                )?;
                summary.observations_written = summary.observations_written.saturating_add(1);
            }
            if summary.observations_written > 0 {
                transaction.execute("UPDATE data_epoch SET value=value+1 WHERE id=1", [])?;
                transaction.execute("DELETE FROM start_model_cache", [])?;
            }
            summary.active_flags = transaction.query_row(
                "WITH ranked AS (
                   SELECT state,row_number() OVER (
                     PARTITION BY entity_id,detector
                     ORDER BY observed_at DESC,rowid DESC
                   ) rank
                   FROM idea_screen_observations
                 ) SELECT count(*) FROM ranked WHERE rank=1 AND state='flagged'",
                [],
                |row| row.get(0),
            )?;
            transaction.commit()?;
            Ok(summary)
        })
        .map_err(|error| error.to_string())
}

fn threshold(values: &BTreeMap<String, Decimal>, key: &str, fallback: &str) -> Decimal {
    values
        .get(key)
        .copied()
        .unwrap_or_else(|| fallback.parse().expect("static threshold is exact"))
}

fn receivables_screen(
    entity_id: &str,
    facts: &EntityFacts,
    gap_threshold: Decimal,
    dso_threshold: Decimal,
    now: i64,
) -> Observation {
    let periods = common_periods(facts, &[RECEIVABLES, REVENUE]);
    if periods.len() < 2 {
        return not_run(
            entity_id,
            "receivables_divergence",
            "receivables",
            "Two common receivables and revenue periods are required",
            now,
        );
    }
    let previous_period = &periods[periods.len() - 2];
    let current_period = &periods[periods.len() - 1];
    let Some(receivables_previous) = point(facts, RECEIVABLES, previous_period) else {
        return not_run(
            entity_id,
            "receivables_divergence",
            "receivables",
            "Prior receivables are unavailable",
            now,
        );
    };
    let Some(receivables_current) = point(facts, RECEIVABLES, current_period) else {
        return not_run(
            entity_id,
            "receivables_divergence",
            "receivables",
            "Current receivables are unavailable",
            now,
        );
    };
    let Some(revenue_previous) = point(facts, REVENUE, previous_period) else {
        return not_run(
            entity_id,
            "receivables_divergence",
            "receivables",
            "Prior revenue is unavailable",
            now,
        );
    };
    let Some(revenue_current) = point(facts, REVENUE, current_period) else {
        return not_run(
            entity_id,
            "receivables_divergence",
            "receivables",
            "Current revenue is unavailable",
            now,
        );
    };
    if !same_measure(receivables_previous, receivables_current)
        || !same_measure(revenue_previous, revenue_current)
    {
        return not_run(
            entity_id,
            "receivables_divergence",
            "receivables",
            "Comparable units and scales are required",
            now,
        );
    }
    let result = receivables_divergence(
        receivables_previous.value,
        receivables_current.value,
        revenue_previous.value,
        revenue_current.value,
        None,
        None,
        gap_threshold,
        dso_threshold,
    );
    let detail = json!({
        "methodVersion": METHOD_VERSION,
        "previousPeriod": previous_period,
        "currentPeriod": current_period,
        "receivablesPrevious": receivables_previous.raw_value,
        "receivablesCurrent": receivables_current.raw_value,
        "revenuePrevious": revenue_previous.raw_value,
        "revenueCurrent": revenue_current.raw_value,
        "gapThreshold": gap_threshold.to_string(),
    });
    match result {
        ScreenResult::Run(result) => {
            let state = if result.flagged { "flagged" } else { "clear" };
            let severity = if result.gap_percentage_points >= gap_threshold * Decimal::from(2) {
                "high"
            } else {
                "medium"
            };
            let headline = if result.flagged {
                format!(
                    "Receivables grew {}% versus revenue {}% in {}, a {} percentage-point gap.",
                    exact(result.receivables_growth_percent),
                    exact(result.revenue_growth_percent),
                    current_period,
                    exact(result.gap_percentage_points)
                )
            } else {
                format!(
                    "Receivables growth stayed within the review threshold in {current_period}."
                )
            };
            observation(
                entity_id,
                "receivables_divergence",
                state,
                severity,
                headline,
                "receivables",
                max_source_at([
                    receivables_previous,
                    receivables_current,
                    revenue_previous,
                    revenue_current,
                ]),
                detail,
            )
        }
        ScreenResult::NotRun { reason } => not_run(
            entity_id,
            "receivables_divergence",
            "receivables",
            &reason,
            now,
        ),
    }
}

fn related_party_screen(
    entity_id: &str,
    facts: &EntityFacts,
    amounts: &[RelatedAmount],
    threshold: Decimal,
    now: i64,
) -> Observation {
    let Some(revenue) = facts.get(REVENUE).and_then(|points| latest_point(points)) else {
        return not_run(
            entity_id,
            "related_party_concentration",
            "related parties",
            "Revenue is required for a concentration denominator",
            now,
        );
    };
    if revenue.value == Decimal::ZERO {
        return not_run(
            entity_id,
            "related_party_concentration",
            "related parties",
            "Revenue must be non-zero",
            now,
        );
    }
    let comparable = amounts
        .iter()
        .filter(|amount| {
            amount
                .period
                .as_deref()
                .is_none_or(|period| period == revenue.period)
                && amount.unit == revenue.unit
                && amount.scale == revenue.scale
        })
        .collect::<Vec<_>>();
    if comparable.is_empty() {
        return not_run(
            entity_id,
            "related_party_concentration",
            "related parties",
            "No comparable related-party amounts are available",
            now,
        );
    }
    let total = comparable
        .iter()
        .map(|amount| amount.value.abs())
        .sum::<Decimal>();
    let share = total / revenue.value.abs();
    let flagged = share > threshold;
    let percentage = (share * Decimal::from(100)).round_dp(1);
    let detail = json!({
        "methodVersion": METHOD_VERSION,
        "period": revenue.period,
        "revenue": revenue.raw_value,
        "relatedAmounts": comparable.iter().map(|amount| amount.raw_value.as_str()).collect::<Vec<_>>(),
        "share": share.to_string(),
        "threshold": threshold.to_string(),
    });
    observation(
        entity_id,
        "related_party_concentration",
        if flagged { "flagged" } else { "clear" },
        if share >= threshold * Decimal::from(2) {
            "high"
        } else {
            "medium"
        },
        if flagged {
            format!(
                "Related-party transactions were {}% of revenue in {}.",
                exact(percentage),
                revenue.period
            )
        } else {
            format!(
                "Related-party transactions stayed within the review threshold in {}.",
                revenue.period
            )
        },
        "related parties",
        comparable
            .iter()
            .map(|amount| amount.source_at)
            .chain([revenue.source_at])
            .max()
            .unwrap_or(now),
        detail,
    )
}

fn restatement_screen(entity_id: &str, claims: &[RestatementClaim], now: i64) -> Observation {
    let mut groups = BTreeMap::<(String, String), Vec<&RestatementClaim>>::new();
    for claim in claims {
        groups
            .entry((claim.metric.clone(), claim.period.clone()))
            .or_default()
            .push(claim);
    }
    let mut changed = groups
        .into_iter()
        .filter_map(|((metric, period), mut rows)| {
            rows.sort_by_key(|claim| (claim.index, claim.source_at));
            let first = rows.first().copied()?;
            let latest = rows.last().copied()?;
            (latest.index > first.index && latest.value != first.value)
                .then_some((metric, period, first, latest))
        })
        .collect::<Vec<_>>();
    changed.sort_by(|left, right| {
        period_key(&right.1)
            .cmp(&period_key(&left.1))
            .then_with(|| left.0.cmp(&right.0))
    });
    let Some((metric, period, first, latest)) = changed.first() else {
        return not_run(
            entity_id,
            "restatement_detection",
            "restatements",
            "No changed restatement pair is available",
            now,
        );
    };
    let detail = json!({
        "methodVersion": METHOD_VERSION,
        "metric": metric,
        "period": period,
        "previousValue": first.value,
        "previousRestatementIndex": first.index,
        "latestValue": latest.value,
        "latestRestatementIndex": latest.index,
    });
    observation(
        entity_id,
        "restatement_detection",
        "flagged",
        "medium",
        format!(
            "{} for {} was restated from {} to {}.",
            metric_label(metric),
            period,
            first.value,
            latest.value
        ),
        "restatements",
        latest.source_at.max(first.source_at),
        detail,
    )
}

fn maturity_screen(
    entity_id: &str,
    facts: &EntityFacts,
    share_threshold: Decimal,
    cover_threshold: Decimal,
    now: i64,
) -> Observation {
    let periods = common_periods(facts, &[SHORT_TERM_DEBT, LONG_TERM_DEBT, CASH]);
    let Some(period) = periods.last() else {
        return not_run(
            entity_id,
            "maturity_refinancing",
            "refinancing",
            "Short-term debt, long-term debt and cash are required",
            now,
        );
    };
    let due = point(facts, SHORT_TERM_DEBT, period).expect("common period has short-term debt");
    let long = point(facts, LONG_TERM_DEBT, period).expect("common period has long-term debt");
    let cash = point(facts, CASH, period).expect("common period has cash");
    if !same_measure(due, long) || !same_measure(due, cash) {
        return not_run(
            entity_id,
            "maturity_refinancing",
            "refinancing",
            "Debt and cash need comparable units and scales",
            now,
        );
    }
    let total_debt = due.value + long.value;
    let detail = json!({
        "methodVersion": METHOD_VERSION,
        "period": period,
        "shortTermDebt": due.raw_value,
        "longTermDebt": long.raw_value,
        "cash": cash.raw_value,
        "shareThreshold": share_threshold.to_string(),
        "coverThreshold": cover_threshold.to_string(),
    });
    match maturity_refinancing(
        due.value,
        total_debt,
        cash.value,
        share_threshold,
        cover_threshold,
    ) {
        ScreenResult::Run(result) => {
            let state = if result.flagged { "flagged" } else { "clear" };
            let share_percent = (result.share_of_debt * Decimal::from(100)).round_dp(1);
            observation(
                entity_id,
                "maturity_refinancing",
                state,
                if result.share_of_debt >= Decimal::new(6, 1)
                    && result.cash_cover < Decimal::new(5, 1)
                {
                    "high"
                } else {
                    "medium"
                },
                if result.flagged {
                    format!(
                        "Debt due within one year was {}% of debt in {}; cash covered {}×.",
                        exact(share_percent),
                        period,
                        exact(result.cash_cover)
                    )
                } else {
                    format!("Debt maturities stayed within the review thresholds in {period}.")
                },
                "refinancing",
                max_source_at([due, long, cash]),
                detail,
            )
        }
        ScreenResult::NotRun { reason } => not_run(
            entity_id,
            "maturity_refinancing",
            "refinancing",
            &reason,
            now,
        ),
    }
}

fn covenant_screen(
    entity_id: &str,
    facts: &EntityFacts,
    threshold: Decimal,
    now: i64,
) -> Observation {
    let point = facts
        .iter()
        .filter(|(metric, _)| {
            let metric = metric.to_ascii_lowercase();
            metric.contains("covenant") && metric.contains("headroom")
        })
        .flat_map(|(_, points)| points)
        .max_by(|left, right| period_key(&left.period).cmp(&period_key(&right.period)));
    let Some(point) = point else {
        return not_run(
            entity_id,
            "covenant_headroom",
            "covenants",
            "No covenant-headroom fact is available",
            now,
        );
    };
    let flagged = point.value < threshold;
    let percentage = (point.value * Decimal::from(100)).round_dp(1);
    let detail = json!({
        "methodVersion": METHOD_VERSION,
        "period": point.period,
        "headroom": point.raw_value,
        "threshold": threshold.to_string(),
    });
    observation(
        entity_id,
        "covenant_headroom",
        if flagged { "flagged" } else { "clear" },
        if point.value < Decimal::ZERO {
            "high"
        } else {
            "medium"
        },
        if flagged {
            format!(
                "Covenant headroom was {}% in {}.",
                exact(percentage),
                point.period
            )
        } else {
            format!(
                "Covenant headroom stayed above the review threshold in {}.",
                point.period
            )
        },
        "covenants",
        point.source_at,
        detail,
    )
}

fn observation(
    entity_id: &str,
    detector: &'static str,
    state: &'static str,
    severity: &'static str,
    headline: String,
    topic: &'static str,
    source_at: i64,
    detail: impl Serialize,
) -> Observation {
    let detail = serde_json::to_string(&detail).expect("screen detail is serializable");
    let input_fingerprint = fingerprint(&[entity_id, detector, state, &detail]);
    Observation {
        entity_id: entity_id.into(),
        detector,
        state,
        severity,
        headline,
        topic,
        source_at,
        input_fingerprint,
        detail,
    }
}

fn not_run(
    entity_id: &str,
    detector: &'static str,
    topic: &'static str,
    reason: &str,
    now: i64,
) -> Observation {
    observation(
        entity_id,
        detector,
        "not_run",
        "low",
        reason.into(),
        topic,
        now,
        json!({ "methodVersion": METHOD_VERSION, "reason": reason }),
    )
}

fn common_periods(facts: &EntityFacts, metrics: &[&str]) -> Vec<String> {
    let mut common: Option<BTreeSet<String>> = None;
    for metric in metrics {
        let periods = facts
            .get(*metric)
            .into_iter()
            .flatten()
            .map(|point| point.period.clone())
            .collect::<BTreeSet<_>>();
        common = Some(match common {
            Some(current) => current.intersection(&periods).cloned().collect(),
            None => periods,
        });
    }
    let mut periods = common.unwrap_or_default().into_iter().collect::<Vec<_>>();
    periods.sort_by_key(|period| period_key(period));
    periods
}

fn point<'a>(facts: &'a EntityFacts, metric: &str, period: &str) -> Option<&'a FactPoint> {
    facts
        .get(metric)?
        .iter()
        .filter(|point| point.period == period)
        .max_by_key(|point| point.source_at)
}

fn latest_point(points: &[FactPoint]) -> Option<&FactPoint> {
    points.iter().max_by(|left, right| {
        period_key(&left.period)
            .cmp(&period_key(&right.period))
            .then_with(|| left.source_at.cmp(&right.source_at))
    })
}

fn same_measure(left: &FactPoint, right: &FactPoint) -> bool {
    left.unit == right.unit && left.scale == right.scale
}

fn max_source_at<'a>(points: impl IntoIterator<Item = &'a FactPoint>) -> i64 {
    points
        .into_iter()
        .map(|point| point.source_at)
        .max()
        .unwrap_or_default()
}

fn period_key(period: &str) -> (i32, u8, String) {
    let digits = period
        .chars()
        .filter(char::is_ascii_digit)
        .collect::<String>();
    let year = digits
        .get(..4)
        .and_then(|value| value.parse().ok())
        .unwrap_or_default();
    let rank = if period.contains("Q1") {
        1
    } else if period.contains("Q2") || period.contains("H1") {
        2
    } else if period.contains("Q3") {
        3
    } else {
        4
    };
    (year, rank, period.into())
}

fn metric_label(metric: &str) -> String {
    let value = metric
        .rsplit('.')
        .next()
        .unwrap_or(metric)
        .replace('_', " ");
    let mut chars = value.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => value,
    }
}

fn exact(value: Decimal) -> String {
    value.normalize().to_string()
}

fn fingerprint(parts: &[&str]) -> String {
    let mut hasher = Sha256::new();
    for part in parts {
        hasher.update(part.as_bytes());
        hasher.update([0]);
    }
    hex::encode(hasher.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(period: &str, value: i64) -> FactPoint {
        FactPoint {
            period: period.into(),
            value: Decimal::from(value),
            raw_value: value.to_string(),
            unit: Some("SAR".into()),
            scale: Some(0),
            source_at: 100,
        }
    }

    #[test]
    fn cheap_screens_emit_traceable_flags() {
        let facts = BTreeMap::from([
            (
                RECEIVABLES.into(),
                vec![point("FY2023", 100), point("FY2024", 150)],
            ),
            (
                REVENUE.into(),
                vec![point("FY2023", 1000), point("FY2024", 1100)],
            ),
            (SHORT_TERM_DEBT.into(), vec![point("FY2024", 80)]),
            (LONG_TERM_DEBT.into(), vec![point("FY2024", 20)]),
            (CASH.into(), vec![point("FY2024", 20)]),
        ]);
        let receivables = receivables_screen(
            "company-a",
            &facts,
            Decimal::from(10),
            Decimal::from(5),
            200,
        );
        assert_eq!(receivables.state, "flagged");
        assert!(receivables.headline.contains("40 percentage-point gap"));
        let maturity = maturity_screen("company-a", &facts, Decimal::new(4, 1), Decimal::ONE, 200);
        assert_eq!(maturity.state, "flagged");
        assert!(maturity.headline.contains("80% of debt"));
    }

    #[test]
    fn concentration_restatement_and_covenant_screens_are_deterministic() {
        let facts = BTreeMap::from([
            (REVENUE.into(), vec![point("FY2024", 1000)]),
            (
                "debt.covenant_headroom".into(),
                vec![FactPoint {
                    value: Decimal::new(5, 2),
                    raw_value: "0.05".into(),
                    unit: None,
                    scale: None,
                    ..point("FY2024", 0)
                }],
            ),
        ]);
        let related = related_party_screen(
            "company-a",
            &facts,
            &[RelatedAmount {
                period: Some("FY2024".into()),
                value: Decimal::from(200),
                raw_value: "200".into(),
                unit: Some("SAR".into()),
                scale: Some(0),
                source_at: 100,
            }],
            Decimal::new(1, 1),
            200,
        );
        assert_eq!(related.state, "flagged");
        assert!(related.headline.contains("20% of revenue"));

        let restatement = restatement_screen(
            "company-a",
            &[
                RestatementClaim {
                    metric: REVENUE.into(),
                    period: "FY2023".into(),
                    value: "900".into(),
                    index: 0,
                    source_at: 90,
                },
                RestatementClaim {
                    metric: REVENUE.into(),
                    period: "FY2023".into(),
                    value: "940".into(),
                    index: 1,
                    source_at: 100,
                },
            ],
            200,
        );
        assert_eq!(restatement.state, "flagged");
        assert!(restatement.headline.contains("restated from 900 to 940"));

        let covenant = covenant_screen("company-a", &facts, Decimal::new(1, 1), 200);
        assert_eq!(covenant.state, "flagged");
        assert!(covenant.headline.contains("5%"));
    }

    #[test]
    fn refresh_appends_only_input_transitions_and_a_clear_supersedes_a_flag() {
        let database = Database::open_in_memory().unwrap();
        let now = 1_800_000_000;
        database.with_connection(|connection| {
            connection.execute("INSERT INTO entities(id,kind,canonical_name,aliases,external_ids) VALUES('company-a','company','Company A','[]','{}')", [])?;
            for (index, (metric, period, value)) in [
                (RECEIVABLES, "FY2023", "100"),
                (RECEIVABLES, "FY2024", "150"),
                (REVENUE, "FY2023", "1000"),
                (REVENUE, "FY2024", "1100"),
            ].into_iter().enumerate() {
                let document_id = format!("document-{index}");
                let claim_id = format!("claim-{index}");
                connection.execute("INSERT INTO documents(id,source,company_id,content_hash,fetched_at) VALUES(?1,'local','company-a',?2,?3)", params![document_id, format!("hash-{index}"), now])?;
                connection.execute("INSERT INTO fact_claims(id,entity_id,model_id,period,basis,currency,restatement_index,value,unit,scale,source_id,authority,provenance,backend_record_id,source_document_id,source_page,source_bbox,adapter_id,adapter_version,fetched_at,record_as_of,extra_json,active) VALUES(?1,'company-a',?2,?3,'consolidated','SAR',0,?4,'SAR',0,'local_pdf','primary','sourced',?1,?5,1,'{}','test','1',?6,?6,'{}',1)", params![claim_id, metric, period, value, document_id, now])?;
                connection.execute("INSERT INTO resolved_facts(entity_id,model_id,period,basis,currency,value,unit,scale,method,selected_claim_id,resolved_at,input_fingerprint) VALUES('company-a',?1,?2,'consolidated','SAR',?3,'SAR',0,'single_source',?4,?5,?6)", params![metric, period, value, claim_id, now, format!("input-{index}")])?;
            }
            Ok(())
        }).unwrap();

        let first = refresh(&database, now).unwrap();
        assert_eq!(first.observations_written, 5);
        assert_eq!(first.active_flags, 1);
        let unchanged = refresh(&database, now + 1).unwrap();
        assert_eq!(unchanged.observations_written, 0);
        assert_eq!(unchanged.active_flags, 1);

        database.with_connection(|connection| {
            connection.execute("UPDATE resolved_facts SET value='111',input_fingerprint='clear-input' WHERE entity_id='company-a' AND model_id=?1 AND period='FY2024'", [RECEIVABLES])?;
            Ok(())
        }).unwrap();
        let cleared = refresh(&database, now + 2).unwrap();
        assert_eq!(cleared.observations_written, 1);
        assert_eq!(cleared.active_flags, 0);
        let latest_state = database.with_connection(|connection| connection.query_row("SELECT state FROM idea_screen_observations WHERE entity_id='company-a' AND detector='receivables_divergence' ORDER BY observed_at DESC,rowid DESC LIMIT 1", [], |row| row.get::<_, String>(0))).unwrap();
        assert_eq!(latest_state, "clear");
        let retained: u32 = database.with_connection(|connection| connection.query_row("SELECT count(*) FROM idea_screen_observations WHERE entity_id='company-a' AND detector='receivables_divergence'", [], |row| row.get(0))).unwrap();
        assert_eq!(retained, 2);
    }
}
