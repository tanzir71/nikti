use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Serialize};
use std::str::FromStr;
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CardValue {
    pub exact: String,
    pub display: String,
    pub unit_label: String,
    pub rounded: bool,
    pub converted_from: Option<String>,
}

pub fn decimal(value: &str) -> Result<Decimal, String> {
    Decimal::from_str(value.trim()).map_err(|error| format!("invalid decimal {value:?}: {error}"))
}

pub fn card_value(
    literal: &str,
    value_kind: &str,
    precision: u32,
    unit_label: impl Into<String>,
) -> Result<CardValue, String> {
    let original = decimal(literal)?;
    let (value, converted_from) = if value_kind == "fraction" {
        (
            original * Decimal::ONE_HUNDRED,
            Some(format!("{literal} (fraction)")),
        )
    } else {
        (original, None)
    };
    let rounded = value.round_dp_with_strategy(precision, RoundingStrategy::MidpointNearestEven);
    let display = format_decimal(rounded, precision, value_kind == "amount");
    Ok(CardValue {
        exact: literal.to_owned(),
        display,
        unit_label: unit_label.into(),
        rounded: rounded != value || converted_from.is_some(),
        converted_from,
    })
}

fn format_decimal(value: Decimal, precision: u32, grouped: bool) -> String {
    let plain = format!("{value:.precision$}", precision = precision as usize);
    if !grouped {
        return plain;
    }
    let (sign, unsigned) = plain
        .strip_prefix('-')
        .map_or(("", plain.as_str()), |rest| ("-", rest));
    let (whole, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));
    let mut output = String::with_capacity(plain.len() + plain.len() / 3);
    output.push_str(sign);
    for (index, character) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index).is_multiple_of(3) {
            output.push(',');
        }
        output.push(character);
    }
    if precision > 0 {
        output.push('.');
        output.push_str(fraction);
    }
    output
}

pub fn yoy(current: &str, prior: &str) -> Result<Decimal, String> {
    let current = decimal(current)?;
    let prior = decimal(prior)?;
    if prior.is_zero() {
        return Err("year-over-year derivation cannot divide by zero".into());
    }
    Ok((current / prior - Decimal::ONE) * Decimal::ONE_HUNDRED)
}

pub fn sum(values: &[&str]) -> Result<Decimal, String> {
    values
        .iter()
        .try_fold(Decimal::ZERO, |total, value| Ok(total + decimal(value)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn golden_inflation_and_fraction_display_are_decimal() {
        let rate = yoy("105.78236177288828", "103.89493796703111").unwrap();
        assert!(rate.to_string().starts_with("1.81666579988344"));
        let published = card_value("1.8166657998834435", "percent", 2, "% y/y").unwrap();
        assert_eq!(published.display, "1.82");
        let fraction = card_value("0.0085", "fraction", 2, "% y/y").unwrap();
        assert_eq!(fraction.display, "0.85");
        assert_eq!(
            fraction.converted_from.as_deref(),
            Some("0.0085 (fraction)")
        );
    }

    #[test]
    fn golden_debt_total_is_not_guaranteed_debt() {
        let total = sum(&["1045899.711230045", "639093.39055145928"]).unwrap();
        assert_eq!(total.to_string(), "1684993.10178150428");
        let display = card_value(&total.to_string(), "amount", 0, "SAR million").unwrap();
        assert_eq!(display.display, "1,684,993");
    }
}
