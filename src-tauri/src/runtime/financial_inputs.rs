//! Pair only explicit financial dimensions and reporting periods. Duplicate
//! observations remain a gap; order never chooses a financial input.
use super::{FinancialFact, FinancialMetric};
use crate::{
    contracts::{Basis, BlindSpot, ProvenanceClass},
    models::exact_value::Value,
};
use chrono::{Duration, Months, NaiveDate};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Dimension {
    pub entity: String,
    pub currency: String,
    pub basis: Basis,
    pub segment: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
pub(super) enum Period {
    Year(u32),
    Quarter(u32, u32),
    Window { start: NaiveDate, end: NaiveDate },
    Point(NaiveDate),
}
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Cadence {
    Year,
    Quarter,
    Months(u32),
    Days(i64),
    Point,
}
impl Period {
    fn cadence(&self) -> Cadence {
        match self {
            Self::Year(_) => Cadence::Year,
            Self::Quarter(_, _) => Cadence::Quarter,
            Self::Point(_) => Cadence::Point,
            Self::Window { start, end } => {
                let next = end.checked_add_signed(Duration::days(1));
                for months in [1, 3, 6, 12] {
                    if start.checked_add_months(Months::new(months)) == next {
                        return Cadence::Months(months);
                    }
                }
                Cadence::Days((*end - *start).num_days() + 1)
            }
        }
    }
    pub fn consecutive(&self, next: &Self) -> bool {
        if self.cadence() != next.cadence() {
            return false;
        }
        match (self, next) {
            (Self::Year(a), Self::Year(b)) => a.checked_add(1) == Some(*b),
            (Self::Quarter(a, q), Self::Quarter(b, r)) => a * 4 + q + 1 == b * 4 + r,
            (Self::Window { end, .. }, Self::Window { start, .. }) => {
                end.checked_add_signed(Duration::days(1)) == Some(*start)
            }
            _ => false,
        }
    }
    fn matches_stock(&self, stock: &Self) -> bool {
        self == stock
            || matches!((self,stock),(Self::Window{end,..},Self::Point(date)) if end==date)
    }
}
fn date(raw: &str) -> Result<NaiveDate, String> {
    let value = NaiveDate::parse_from_str(raw, "%Y-%m-%d")
        .map_err(|_| "Reporting date must be an ISO YYYY-MM-DD date")?;
    if value.to_string() != raw {
        return Err("Reporting date must be an ISO YYYY-MM-DD date".into());
    }
    Ok(value)
}
fn labeled(raw: &str) -> Result<Period, String> {
    let compact = raw
        .chars()
        .filter(|c| !c.is_ascii_whitespace() && !matches!(c, '-' | '_'))
        .collect::<String>()
        .to_ascii_uppercase();
    let compact = compact.strip_prefix("FY").unwrap_or(&compact);
    let year = |s: &str| -> Option<u32> {
        (s.len() == 4 && s.bytes().all(|b| b.is_ascii_digit()))
            .then(|| s.parse::<u32>().ok())
            .flatten()
            .filter(|y| *y > 0)
    };
    if let Some(y) = year(compact) {
        return Ok(Period::Year(y));
    }
    if compact.len() == 6 && compact.is_ascii() {
        let (y, q) = if compact.starts_with('Q') {
            (&compact[2..], &compact[..2])
        } else {
            (&compact[..4], &compact[4..])
        };
        if let (Some(y), Some(q)) = (
            year(y),
            q.strip_prefix('Q')
                .and_then(|q| q.parse::<u32>().ok())
                .filter(|q| (1..=4).contains(q)),
        ) {
            return Ok(Period::Quarter(y, q));
        }
    }
    Err(format!(
        "Reporting period '{raw}' is ambiguous; supply an explicit interval or annual/quarter label"
    ))
}
fn period(fact: &FinancialFact) -> Result<Period, String> {
    let interval = fact.period.split_once('/');
    let bounds = match (&fact.period_start, &fact.period_end, interval) {
        (Some(start), Some(end), _) => Some((start.as_str(), end.as_str())),
        (None, None, Some(pair)) => Some(pair),
        (None, None, None) => None,
        (None, Some(end), None) if fact.metric == FinancialMetric::Receivables => {
            let end = date(end)?;
            if date(&fact.period).is_ok_and(|d| d != end) {
                return Err("Reporting date conflicts with period metadata".into());
            }
            return Ok(Period::Point(end));
        }
        _ => return Err("Flow comparison requires both reporting start and end dates".into()),
    };
    if let Some((start, end)) = bounds {
        let (start, end) = (date(start)?, date(end)?);
        if start > end {
            return Err("Reporting interval ends before it starts".into());
        }
        if let Some((s, e)) = interval {
            if (date(s)?, date(e)?) != (start, end) {
                return Err("Reporting interval conflicts with period metadata".into());
            }
        }
        if fact.metric == FinancialMetric::Receivables {
            return Err("Receivables require a closing date, not a flow interval".into());
        }
        return Ok(Period::Window { start, end });
    }
    if let Ok(day) = date(&fact.period) {
        return if fact.metric == FinancialMetric::Receivables {
            Ok(Period::Point(day))
        } else {
            Err("Flow comparison requires a reporting interval, not a single date".into())
        };
    }
    labeled(&fact.period)
}
fn dimension(fact: &FinancialFact) -> Result<Dimension, String> {
    if let Some(reason) = &fact.unavailable_reason {
        return Err(format!("Source input is unavailable: {reason}"));
    }
    let currency = fact
        .currency
        .as_deref()
        .filter(|c| c.len() == 3 && c.bytes().all(|b| b.is_ascii_uppercase()))
        .ok_or("An explicit three-letter currency is required")?;
    let basis=fact.basis.ok_or("An explicit reporting basis is required; rerun legacy snapshots with current source dimensions")?;
    if fact.unit.as_deref() != Some(currency) {
        return Err("Original unit must equal the stated financial currency".into());
    }
    if fact.scale.is_none_or(|s| !(-28..=28).contains(&s)) {
        return Err("An explicit amount scale from -28 through 28 is required".into());
    }
    if !matches!(
        fact.provenance,
        ProvenanceClass::Sourced | ProvenanceClass::Analyst
    ) {
        return Err("A financial detector input must be a source claim or analyst entry".into());
    }
    let segment = if basis == Basis::Segment {
        Some(
            fact.segment
                .as_ref()
                .filter(|s| !s.trim().is_empty())
                .ok_or("Segment comparisons require an explicit segment identifier")?
                .clone(),
        )
    } else {
        None
    };
    Ok(Dimension {
        entity: fact.entity_id.clone(),
        currency: currency.into(),
        basis,
        segment,
    })
}
pub(super) fn amount(fact: &FinancialFact) -> Result<Value, String> {
    dimension(fact)?;
    Value::parse(&fact.value)
}
pub(super) fn compatible_scales(facts: &[&FinancialFact]) -> Result<(), String> {
    let first = facts.first().ok_or("No financial inputs")?;
    if facts.iter().any(|f| f.scale != first.scale) {
        return Err("Original scales differ; review the scale contradiction before calculating. Financial detectors do not convert between scales.".into());
    }
    Ok(())
}
#[derive(Debug, Clone)]
pub(super) struct Pair<'a> {
    pub period: Period,
    pub left: &'a FinancialFact,
    pub right: &'a FinancialFact,
}
pub(super) struct Group<'a> {
    pub dimension: Dimension,
    pub pairs: Vec<Pair<'a>>,
}
pub(super) fn gap(detector: &str, entity: &str, reason: impl Into<String>) -> BlindSpot {
    BlindSpot {
        detector: detector.into(),
        reason: reason.into(),
        affected_entities: vec![entity.into()],
    }
}

pub(super) fn pairs<'a>(
    facts: &'a [FinancialFact],
    left_metric: FinancialMetric,
    right_metric: FinancialMetric,
    detector: &str,
) -> (Vec<Group<'a>>, Vec<BlindSpot>) {
    let mut inputs: BTreeMap<Dimension, Vec<(&FinancialFact, Period)>> = BTreeMap::new();
    let mut gaps = Vec::new();
    for fact in facts
        .iter()
        .filter(|f| [left_metric, right_metric].contains(&f.metric))
    {
        match dimension(fact).and_then(|d| Ok((d, period(fact)?))) {
            Ok((d, p)) => inputs.entry(d).or_default().push((fact, p)),
            Err(reason) => gaps.push(gap(
                detector,
                &fact.entity_id,
                format!(
                    "{} / {} / {}: {reason}",
                    fact.metric.model_id(),
                    fact.period,
                    fact.id
                ),
            )),
        }
    }
    let mut output = Vec::new();
    if inputs.is_empty() && gaps.is_empty() {
        gaps.push(BlindSpot {
            detector: detector.into(),
            reason: format!(
                "No {} or {} inputs are available",
                left_metric.model_id(),
                right_metric.model_id()
            ),
            affected_entities: vec![],
        });
    }
    for (dimension, records) in inputs {
        let mut right: BTreeMap<&Period, Vec<&FinancialFact>> = BTreeMap::new();
        for (fact, period) in &records {
            if fact.metric == right_metric {
                right.entry(period).or_default().push(fact);
            }
        }
        let mut matched = BTreeSet::new();
        let mut groups: BTreeMap<Cadence, Vec<Pair<'a>>> = BTreeMap::new();
        for (period, right) in right {
            let left = records
                .iter()
                .filter(|(f, p)| {
                    f.metric == left_metric
                        && if left_metric == FinancialMetric::Receivables {
                            period.matches_stock(p)
                        } else {
                            period == p
                        }
                })
                .map(|(f, _)| *f)
                .collect::<Vec<_>>();
            matched.extend(left.iter().map(|f| f.id.as_str()));
            if right.len() != 1 || left.len() != 1 {
                gaps.push(gap(detector,&dimension.entity,format!("{} / {:?} / {}: expected one {} and one {} with matching reporting periods; found {} and {}. Duplicate or missing inputs require review.",dimension.currency,dimension.basis,right[0].period,left_metric.model_id(),right_metric.model_id(),left.len(),right.len())));
                continue;
            }
            groups.entry(period.cadence()).or_default().push(Pair {
                period: period.clone(),
                left: left[0],
                right: right[0],
            });
        }
        for (fact, _) in &records {
            if fact.metric == left_metric && !matched.contains(fact.id.as_str()) {
                gaps.push(gap(
                    detector,
                    &dimension.entity,
                    format!(
                        "{} / {} / {}: no matching {} reporting period in this currency and basis",
                        fact.metric.model_id(),
                        fact.period,
                        fact.id,
                        right_metric.model_id()
                    ),
                ));
            }
        }
        for mut pairs in groups.into_values() {
            pairs.sort_by(|a, b| a.period.cmp(&b.period));
            output.push(Group {
                dimension: dimension.clone(),
                pairs,
            });
        }
    }
    (output, gaps)
}
