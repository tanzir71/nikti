use rust_decimal::Decimal;

use crate::contracts::Verdict;
use crate::models::exact_value::Value;

pub use compare_numeric as numeric;
#[cfg(test)]
#[path = "exact_comparison_tests.rs"]
mod exact_tests;

pub fn numeric_within(claim: &str, fact: &str, tolerance: Decimal) -> NumericComparison {
    if tolerance < Decimal::ZERO {
        return unchecked(claim, fact, "tolerance must be nonnegative");
    }
    let (Ok(left), Ok(right)) = (Value::parse(claim), Value::parse(fact)) else {
        return unchecked(
            claim,
            fact,
            "one or both values could not be parsed as exact decimals",
        );
    };
    let tolerance = Value::parse(&tolerance.to_string()).expect("Decimal tolerance is exact");
    numeric_values_within(claim, fact, left, right, tolerance)
}

pub(crate) fn numeric_values_within(
    claim: &str,
    fact: &str,
    left: Value,
    right: Value,
    tolerance: Value,
) -> NumericComparison {
    let comparison = left.subtract(right).and_then(|delta| {
        let within = delta.abs()?.compare(tolerance)? != std::cmp::Ordering::Greater;
        Ok((delta, within))
    });
    let (delta, within) = match comparison {
        Ok(result) => result,
        Err(reason) => return unchecked(claim, fact, &reason),
    };
    NumericComparison {
        verdict: if within {
            Verdict::Confirmed
        } else {
            Verdict::Contradicted
        },
        claim: claim.into(),
        fact: fact.into(),
        delta: Some(delta.text()),
        note: None,
    }
}

/// New integrity checks require exact literals and bounded arithmetic. Keep the
/// original compare_numeric implementation and its compatibility tests unchanged.
pub(crate) fn exact_numeric(
    claim: &str,
    fact: &str,
    claim_unit: Option<&str>,
    fact_unit: Option<&str>,
    claim_scale: Option<i32>,
    fact_scale: Option<i32>,
) -> NumericComparison {
    if claim_unit != fact_unit || claim_scale != fact_scale {
        return compare_numeric(claim, fact, claim_unit, fact_unit, claim_scale, fact_scale);
    }
    let (Ok(left), Ok(right)) = (Value::parse(claim), Value::parse(fact)) else {
        return unchecked(
            claim,
            fact,
            "one or both values could not be parsed as exact decimals",
        );
    };
    let mut compared = numeric_values_within(claim, fact, left, right, Value::integer(0));
    if compared.verdict == Verdict::Confirmed && claim != fact {
        compared.note = Some("numeric value agrees; source formatting differs".into());
    }
    compared
}

fn unchecked(claim: &str, fact: &str, reason: &str) -> NumericComparison {
    NumericComparison {
        verdict: Verdict::NotChecked,
        claim: claim.into(),
        fact: fact.into(),
        delta: None,
        note: Some(reason.into()),
    }
}

#[derive(Debug, Clone, Copy)]
pub enum DateGranularity {
    Day,
    Month,
    Year,
}
pub fn date(claim: &str, fact: &str, granularity: DateGranularity) -> NumericComparison {
    use chrono::Datelike;
    let parse = |value: &str| chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d").ok();
    let Some((left, right)) = parse(claim).zip(parse(fact)) else {
        return unchecked(claim, fact, "dates require the explicit YYYY-MM-DD format");
    };
    let equal = match granularity {
        DateGranularity::Day => left == right,
        DateGranularity::Month => left.year() == right.year() && left.month() == right.month(),
        DateGranularity::Year => left.year() == right.year(),
    };
    NumericComparison {
        verdict: if equal {
            Verdict::Confirmed
        } else {
            Verdict::Contradicted
        },
        claim: claim.into(),
        fact: fact.into(),
        delta: Some((left - right).num_days().to_string()),
        note: None,
    }
}
pub fn categorical(
    claim: &str,
    fact: &str,
    aliases: &std::collections::BTreeMap<String, String>,
) -> NumericComparison {
    let left = aliases.get(claim).map(String::as_str).unwrap_or(claim);
    let right = aliases.get(fact).map(String::as_str).unwrap_or(fact);
    if claim.trim().is_empty() || fact.trim().is_empty() {
        return unchecked(claim, fact, "category is missing");
    }
    NumericComparison {
        verdict: if left == right {
            Verdict::Confirmed
        } else {
            Verdict::Contradicted
        },
        claim: claim.into(),
        fact: fact.into(),
        delta: None,
        note: None,
    }
}
pub fn existence(subject: &str, present: bool) -> NumericComparison {
    NumericComparison {
        verdict: if present {
            Verdict::Confirmed
        } else {
            Verdict::Contradicted
        },
        claim: subject.into(),
        fact: present.to_string(),
        delta: None,
        note: None,
    }
}
pub fn text_span(claim: &str, source_span: &str) -> NumericComparison {
    if !claim.is_empty() && source_span.contains(claim) {
        NumericComparison {
            verdict: Verdict::Confirmed,
            claim: claim.into(),
            fact: source_span.into(),
            delta: None,
            note: None,
        }
    } else {
        unchecked(
            claim,
            source_span,
            "claim is not an exact substring of the cited span",
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NumericComparison {
    pub verdict: Verdict,
    pub claim: String,
    pub fact: String,
    pub delta: Option<String>,
    pub note: Option<String>,
}

pub fn compare_numeric(
    claim: &str,
    fact: &str,
    claim_unit: Option<&str>,
    fact_unit: Option<&str>,
    claim_scale: Option<i32>,
    fact_scale: Option<i32>,
) -> NumericComparison {
    if claim == fact && claim_unit == fact_unit && claim_scale == fact_scale {
        return NumericComparison {
            verdict: Verdict::Confirmed,
            claim: claim.into(),
            fact: fact.into(),
            delta: Some("0".into()),
            note: None,
        };
    }
    if claim_unit != fact_unit || claim_scale != fact_scale {
        return NumericComparison {
            verdict: Verdict::Contradicted,
            claim: claim.into(),
            fact: fact.into(),
            delta: None,
            note: Some("unit or scale differs; values were not guessed or normalized".into()),
        };
    }

    let parsed = |value: &str| value.replace(',', "").parse::<Decimal>().ok();
    match (parsed(claim), parsed(fact)) {
        (Some(claim_value), Some(fact_value)) if claim_value == fact_value => NumericComparison {
            verdict: Verdict::Confirmed,
            claim: claim.into(),
            fact: fact.into(),
            delta: Some("0".into()),
            note: Some("numeric value agrees; source formatting differs".into()),
        },
        (Some(claim_value), Some(fact_value)) => NumericComparison {
            verdict: Verdict::Contradicted,
            claim: claim.into(),
            fact: fact.into(),
            delta: Some((claim_value - fact_value).normalize().to_string()),
            note: None,
        },
        _ => NumericComparison {
            verdict: Verdict::NotChecked,
            claim: claim.into(),
            fact: fact.into(),
            delta: None,
            note: Some("one or both values could not be parsed as exact decimals".into()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_string_is_checked_before_numeric_equivalence() {
        let exact = compare_numeric("1000", "1000", Some("SAR"), Some("SAR"), Some(1), Some(1));
        assert_eq!(exact.verdict, Verdict::Confirmed);
        assert_eq!(exact.note, None);

        let formatting = compare_numeric(
            "1000.00",
            "1000",
            Some("SAR"),
            Some("SAR"),
            Some(1),
            Some(1),
        );
        assert_eq!(formatting.verdict, Verdict::Confirmed);
        assert!(formatting.note.unwrap().contains("formatting differs"));
    }

    #[test]
    fn material_numeric_difference_is_contradicted() {
        let result = compare_numeric(
            "1000",
            "1,000,000",
            Some("SAR"),
            Some("SAR"),
            Some(1),
            Some(1),
        );
        assert_eq!(result.verdict, Verdict::Contradicted);
        assert_eq!(result.delta.as_deref(), Some("-999000"));
    }
}
