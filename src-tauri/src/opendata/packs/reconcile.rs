use chrono::Utc;
use rusqlite::{OptionalExtension, params};
use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Serialize};
use std::str::FromStr;
use ts_rs::TS;

use crate::index::database::Database;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ReconciliationVerdict {
    Match,
    WithinTolerance,
    Mismatch,
}

impl ReconciliationVerdict {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Match => "match",
            Self::WithinTolerance => "within_tolerance",
            Self::Mismatch => "mismatch",
        }
    }
}

pub fn compare(left: &str, right: &str, precision: u32) -> ReconciliationVerdict {
    if left == right {
        return ReconciliationVerdict::Match;
    }
    let rounded = |value: &str| {
        Decimal::from_str(value).ok().map(|value| {
            value.round_dp_with_strategy(precision, RoundingStrategy::MidpointNearestEven)
        })
    };
    if rounded(left).is_some() && rounded(left) == rounded(right) {
        ReconciliationVerdict::WithinTolerance
    } else {
        ReconciliationVerdict::Mismatch
    }
}

pub fn save(
    database: &Database,
    concept_id: &str,
    period: &str,
    series_a: &str,
    value_a: &str,
    series_b: &str,
    value_b: &str,
    precision: u32,
) -> Result<ReconciliationVerdict, String> {
    let verdict = compare(value_a, value_b, precision);
    database.with_connection(|connection| connection.execute(
        "INSERT OR IGNORE INTO pack_reconciliations(concept_id,period,series_a,value_a,series_b,value_b,verdict,tolerance,checked_at)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
        params![concept_id,period,series_a,value_a,series_b,value_b,verdict.as_str(),format!("display_precision={precision}"),Utc::now().timestamp()],
    ).map(|_| ())).map_err(|error| error.to_string())?;
    Ok(verdict)
}

pub fn latest(
    database: &Database,
    concept_id: &str,
    period: &str,
) -> Result<Option<ReconciliationVerdict>, String> {
    database.with_connection(|connection| connection.query_row(
        "SELECT verdict FROM pack_reconciliations WHERE concept_id=?1 AND period=?2 ORDER BY checked_at DESC LIMIT 1",
        params![concept_id,period], |row| row.get::<_,String>(0)
    ).optional()).map_err(|error| error.to_string()).map(|value| value.map(|value| match value.as_str() {
        "match" => ReconciliationVerdict::Match, "within_tolerance" => ReconciliationVerdict::WithinTolerance, _ => ReconciliationVerdict::Mismatch,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_and_display_precision_are_distinct_verdicts() {
        assert_eq!(compare("4.25", "4.25", 2), ReconciliationVerdict::Match);
        assert_eq!(
            compare("1.8166657998834404706", "1.8166657998834435", 2),
            ReconciliationVerdict::WithinTolerance
        );
        assert_eq!(compare("1.81", "1.83", 2), ReconciliationVerdict::Mismatch);
    }
}
