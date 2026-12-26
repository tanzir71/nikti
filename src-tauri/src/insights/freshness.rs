use chrono::{Datelike, Days, Months, NaiveDate};
use rusqlite::Connection;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Freshness {
    status: &'static str,
    next_period: NaiveDate,
    expected: NaiveDate,
    lag_days: i64,
}

// One observation per period. An amended filing must not reset the lag.
pub(crate) fn estimates(
    conn: &Connection,
    today: NaiveDate,
) -> rusqlite::Result<BTreeMap<String, Freshness>> {
    let mut query = conn.prepare(
        "SELECT entity_id,substr(period,-10),min(json_extract(extra_json,'$.filed'))
        FROM fact_claims WHERE active=1 AND provenance='sourced' AND json_valid(extra_json)
        AND json_type(extra_json,'$.filed')='text' GROUP BY 1,2 ORDER BY 1,2",
    )?;
    let rows = query.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
        ))
    })?;
    let mut companies = BTreeMap::<String, Vec<(NaiveDate, i64)>>::new();
    for row in rows {
        let (company, end, filed) = row?;
        let (Ok(end), Ok(filed)) = (end.parse::<NaiveDate>(), filed.parse::<NaiveDate>()) else {
            continue;
        };
        let lag = (filed - end).num_days();
        if (1..=180).contains(&lag) && filed <= today {
            companies.entry(company).or_default().push((end, lag));
        }
    }
    Ok(companies
        .into_iter()
        .filter_map(|(id, history)| estimate(&history, today).map(|v| (id, v)))
        .collect())
}

fn estimate(history: &[(NaiveDate, i64)], today: NaiveDate) -> Option<Freshness> {
    let recent = &history[history.len().saturating_sub(9)..];
    let last = recent.last()?.0;
    let mut cadence: Vec<_> = recent
        .windows(2)
        .filter_map(|pair| match (pair[1].0 - pair[0].0).num_days() {
            75..=105 => Some(3),
            160..=205 => Some(6),
            345..=385 => Some(12),
            _ => None,
        })
        .collect();
    cadence.sort_unstable();
    let months = *cadence.get(cadence.len() / 2)?;
    let mut next_period = last.checked_add_months(Months::new(months))?;
    if last.succ_opt()?.day() == 1 {
        next_period = next_period
            .with_day(1)?
            .checked_add_months(Months::new(1))?
            .pred_opt()?;
    }
    let mut lags: Vec<_> = recent.iter().map(|x| x.1).collect();
    lags.sort_unstable();
    let lag_days = (lags[(lags.len() - 1) / 2] + lags[lags.len() / 2]) / 2;
    let expected = next_period.checked_add_days(Days::new(lag_days as u64))?;
    let status = if today > expected {
        "Late"
    } else if (expected - today).num_days() <= 7 {
        "Due"
    } else if today >= next_period {
        "Expected"
    } else {
        "Current"
    };
    Some(Freshness {
        status,
        next_period,
        expected,
        lag_days,
    })
}
