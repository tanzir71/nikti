//! Cited currency comparisons preserve the original amounts and dimensions.
//! Closing stocks use the last ECB publication day at or before an explicit
//! reporting date; flows use every publication day in an explicit interval.
use super::exact_value::Value;
use crate::{
    contracts::{Citation, FactClaim, Verdict},
    sources::ecb_history::{self, Window},
};
use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Method {
    Closing,
    PeriodAverage,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RateWindow {
    pub reporting: Window,
    pub observations: Window,
    pub method: Method,
}

pub fn rate_window(claim: &FactClaim) -> Result<RateWindow, String> {
    if claim.model_id.starts_with("balance_sheet.") {
        let end = claim
            .extra
            .get("end")
            .map(String::as_str)
            .unwrap_or(&claim.period);
        let reporting=Window::parse(end,end).map_err(|_|"An explicit ISO reporting date is required for closing-rate comparison; fiscal labels are not assumed to end in December")?;
        if let Ok(period) = Window::parse(&claim.period, &claim.period) {
            if reporting != period {
                return Err(
                    "The stated reporting date conflicts with source period metadata".into(),
                );
            }
        }
        let date = ecb_history::closing_day(reporting.end)?;
        return Ok(RateWindow {
            reporting,
            observations: Window {
                start: date,
                end: date,
            },
            method: Method::Closing,
        });
    }
    if !claim.model_id.starts_with("income_statement.") && !claim.model_id.starts_with("cash_flow.")
    {
        return Err("This model has no declared stock or flow currency methodology".into());
    }
    let period = claim.period.split_once('/');
    let dates=match (claim.extra.get("start"),claim.extra.get("end")) {
        (Some(start),Some(end))=>(start.as_str(),end.as_str()),
        (None,None)=>period.ok_or("A period-average FX comparison requires explicit start/end dates; fiscal labels alone do not define a duration")?,
        _=>return Err("A period-average FX comparison requires both source start and end dates".into()),
    };
    let reporting = Window::parse(dates.0, dates.1)?;
    if let Some((start, end)) = period {
        if reporting != Window::parse(start, end)? {
            return Err(
                "Source duration metadata conflicts with the stated reporting interval".into(),
            );
        }
    }
    if reporting.publication_days().is_empty() {
        return Err("The flow period contains no ECB publication days".into());
    }
    Ok(RateWindow {
        observations: reporting.clone(),
        reporting,
        method: Method::PeriodAverage,
    })
}

#[derive(
    Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema, ts_rs::TS,
)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CurrencyProjection {
    pub verdict: Verdict,
    pub left_eur: String,
    pub right_eur: String,
    pub delta: String,
    pub methodology: String,
    pub citations: Vec<Citation>,
}
struct Quote {
    mean: Value,
    count: usize,
    citations: Vec<Citation>,
}
fn quote(rates: &[FactClaim], currency: &str, window: &Window) -> Result<Quote, String> {
    let days = window.publication_days();
    if days.is_empty() {
        return Err("No publication days for the requested FX comparison".into());
    }
    if currency == "EUR" {
        return Ok(Quote {
            mean: Value::integer(1),
            count: days.len(),
            citations: vec![],
        });
    }
    let mut sum = Value::integer(0);
    let mut citations = Vec::new();
    for day in &days {
        let period = day.to_string();
        let matches = rates
            .iter()
            .filter(|r| {
                r.source_id == "ecb_fx"
                    && r.model_id == "fx.reference_rate"
                    && r.currency == currency
                    && r.period == period
                    && r.extra.get("base_currency").is_some_and(|v| v == "EUR")
                    && r.unit.as_deref() == Some(format!("{currency}/EUR").as_str())
                    && r.scale == Some(0)
            })
            .collect::<Vec<_>>();
        let first=matches.first().ok_or_else(||format!("No cached ECB {currency}/EUR reference rate for {day}; an incomplete period or today's rate cannot replace the requested evidence"))?;
        let value = Value::parse(&first.value)?;
        if !value.positive() {
            return Err("ECB rate is not positive".into());
        }
        for rate in matches {
            if Value::parse(&rate.value)? != value {
                return Err(format!(
                    "Conflicting ECB {currency}/EUR rates for {day} remain unresolved"
                ));
            }
            citations.push(rate.citation.clone());
        }
        sum = sum.add(value)?;
    }
    Ok(Quote {
        mean: sum.divide(Value::integer(days.len() as i128))?,
        count: days.len(),
        citations,
    })
}

pub fn project(
    left: &FactClaim,
    right: &FactClaim,
    rates: &[FactClaim],
) -> Result<CurrencyProjection, String> {
    let window = rate_window(left)?;
    if left.entity_id != right.entity_id
        || left.model_id != right.model_id
        || left.basis != right.basis
        || left.currency == right.currency
        || window != rate_window(right)?
    {
        return Err("Currency comparison requires the same entity, model, reporting interval and basis, with distinct currencies".into());
    }
    if left.unit.as_deref() != Some(left.currency.as_str())
        || right.unit.as_deref() != Some(right.currency.as_str())
        || left.scale.is_none()
        || right.scale.is_none()
    {
        return Err("Currency projection requires each original unit to equal its stated currency and explicit scales; original unit/scale checks remain independent".into());
    }
    let lq = quote(rates, &left.currency, &window.observations)?;
    let rq = quote(rates, &right.currency, &window.observations)?;
    fn amount(claim: &FactClaim) -> Result<Value, String> {
        let scale = claim.scale.ok_or("An explicit amount scale is required")?;
        if !(-28..=28).contains(&scale) {
            return Err(
                "Currency amount scale is outside the supported range -28 through 28".into(),
            );
        }
        let factor = Value::integer(10_i128.pow(scale.unsigned_abs()));
        let amount = Value::parse(&claim.value)?;
        if scale >= 0 {
            amount.multiply(factor)
        } else {
            amount.divide(factor)
        }
    }
    let l = amount(left)?.divide(lq.mean)?;
    let r = amount(right)?.divide(rq.mean)?;
    let description = match window.method {
        Method::Closing => format!(
            "ECB closing-rate projection for reporting date {}; publication date {}",
            window.reporting.end, window.observations.end
        ),
        Method::PeriodAverage => format!(
            "ECB period-average projection for {} through {}; arithmetic mean of all {} TARGET publication-day quotes per currency",
            window.reporting.start, window.reporting.end, lq.count
        ),
    };
    let left_eur = l.text();
    let right_eur = r.text();
    let methodology = format!(
        "Derived {description}: {} {} at original scale {} / {} {}/EUR = {left_eur} EUR; {} {} at original scale {} / {} {}/EUR = {right_eur} EUR. Derived EUR amounts and delta use scale 0. Modified ECB reference data. Comparison uses exact bounded rational arithmetic; nonterminating results retain exact fractions. Original claims retained. These are reference-rate projections, not evidence of transaction-specific exchange rates.",
        left.value,
        left.currency,
        left.scale.unwrap(),
        lq.mean.text(),
        left.currency,
        right.value,
        right.currency,
        right.scale.unwrap(),
        rq.mean.text(),
        right.currency,
    );
    let citations = crate::charts::transform::citations(&[
        vec![left.citation.clone(), right.citation.clone()],
        lq.citations,
        rq.citations,
    ]);
    Ok(CurrencyProjection {
        verdict: if l == r {
            Verdict::Confirmed
        } else {
            Verdict::Contradicted
        },
        delta: l.subtract(r)?.text(),
        left_eur,
        right_eur,
        methodology,
        citations,
    })
}

/// Select only the quote currencies and dates relevant to the saved financial
/// claims. A large historical reference store must not inflate every check run.
pub fn required_quotes(facts: &[crate::contracts::ResolvedFact]) -> BTreeSet<(String, String)> {
    facts
        .iter()
        .flat_map(|f| &f.claims)
        .filter_map(|claim| rate_window(claim).ok().map(|window| (claim, window)))
        .flat_map(|(claim, window)| {
            window
                .observations
                .publication_days()
                .into_iter()
                .map(move |day| (claim.currency.clone(), day.to_string()))
        })
        .filter(|(currency, _)| currency != "EUR")
        .collect()
}

#[cfg(test)]
#[path = "currency_tests.rs"]
mod tests;
