//! Historical ECB EXR series, verified against the recorded April 2026 CSV.
//! API: https://data.ecb.europa.eu/help/api/data
//! Methodology: https://www.ecb.europa.eu/stats/policy_and_exchange_rates/euro_reference_exchange_rates/html/index.en.html
//! Calendar: https://www.ecb.europa.eu/ecb/contacts/working-hours/html/index.en.html
//! TARGET closing-day rules since 2001: CELEX 32001O0003, Annex II.
//! Terms: https://www.ecb.europa.eu/services/using-our-site/disclaimer/html/index.en.html
//! OpenBB's currency_reference_rates.py maps only the daily XML feed; this
//! historical SDMX CSV mapping comes directly from the ECB API documentation.
use super::connector::{self, ConnectorError, FetchPlan, RawPayload, SourceQuery};
use crate::contracts::FactClaim;
use chrono::{DateTime, Datelike, Duration as Days, NaiveDate, Utc, Weekday};
use rust_decimal::Decimal;
use std::{
    collections::{BTreeMap, BTreeSet},
    time::Duration,
};
use url::Url;

pub const API: &str = "https://data-api.ecb.europa.eu/service/data/EXR/";
pub const MAX_DAYS: i64 = 550;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Window {
    pub start: NaiveDate,
    pub end: NaiveDate,
}
impl Window {
    pub fn parse(start: &str, end: &str) -> Result<Self, String> {
        fn date(value: &str) -> Result<NaiveDate, String> {
            let date = NaiveDate::parse_from_str(value, "%Y-%m-%d")
                .map_err(|_| "An explicit ISO date (YYYY-MM-DD) is required")?;
            if date.to_string() != value {
                return Err("An explicit ISO date (YYYY-MM-DD) is required".into());
            }
            Ok(date)
        }
        let window = Self {
            start: date(start)?,
            end: date(end)?,
        };
        if window.start > window.end || (window.end - window.start).num_days() + 1 > MAX_DAYS {
            return Err(format!(
                "ECB requests require an ordered date range of at most {MAX_DAYS} days"
            ));
        }
        if window.start.year() < 2001 || window.end.year() > 2100 {
            return Err(
                "The verified TARGET calendar covers reporting dates from 2001 through 2100".into(),
            );
        }
        Ok(window)
    }
    pub fn publication_days(&self) -> Vec<NaiveDate> {
        (0..=(self.end - self.start).num_days())
            .map(|d| self.start + Days::days(d))
            .filter(|d| publication_day(*d))
            .collect()
    }
}

/// Gregorian Easter (Meeus/Jones/Butcher integer algorithm). The explicit
/// coverage bound avoids applying the post-2000 TARGET rules to older dates.
fn easter(year: i32) -> NaiveDate {
    let a = year % 19;
    let b = year / 100;
    let c = year % 100;
    let d = b / 4;
    let e = b % 4;
    let f = (b + 8) / 25;
    let g = (b - f + 1) / 3;
    let h = (19 * a + b - d - g + 15) % 30;
    let i = c / 4;
    let k = c % 4;
    let l = (32 + 2 * e + 2 * i - h - k) % 7;
    let m = (a + 11 * h + 22 * l) / 451;
    let month = (h + l - 7 * m + 114) / 31;
    let day = (h + l - 7 * m + 114) % 31 + 1;
    NaiveDate::from_ymd_opt(year, month as u32, day as u32)
        .expect("Gregorian Easter within supported years")
}
pub fn publication_day(date: NaiveDate) -> bool {
    !matches!(date.weekday(), Weekday::Sat | Weekday::Sun)
        && !matches!(
            (date.month(), date.day()),
            (1, 1) | (5, 1) | (12, 25) | (12, 26)
        )
        && date != easter(date.year()) - Days::days(2)
        && date != easter(date.year()) + Days::days(1)
}
pub fn closing_day(date: NaiveDate) -> Result<NaiveDate, String> {
    Window::parse(&date.to_string(), &date.to_string())?;
    (0..=7)
        .map(|days| date - Days::days(days))
        .find(|d| publication_day(*d) && d.year() >= 2001)
        .ok_or_else(|| "No supported ECB publication date precedes this reporting date".into())
}

#[derive(Debug, PartialEq, Eq)]
struct Request {
    window: Window,
    currencies: BTreeSet<String>,
}
fn currencies(value: &str) -> Result<BTreeSet<String>, String> {
    let values = value
        .split([',', '+'])
        .map(|v| v.trim().to_uppercase())
        .collect::<Vec<_>>();
    if values.is_empty()
        || values.len() > 32
        || values.iter().any(|c| {
            c.len() != 3 || !c.bytes().all(|b| b.is_ascii_uppercase()) || c == "EUR" || c == "ALL"
        })
    {
        return Err("Historical ECB fetching requires one to 32 quote currencies, such as USD,GBP; EUR is the constant base".into());
    }
    let unique = values.iter().cloned().collect::<BTreeSet<_>>();
    if unique.len() != values.len() {
        return Err("Duplicate ECB quote currency".into());
    }
    Ok(unique)
}
pub fn plan(query: &SourceQuery) -> Result<FetchPlan, ConnectorError> {
    let request = Request {
        window: Window::parse(
            query.start_date.as_deref().ok_or_else(|| {
                ConnectorError::Query("Both historical start and end dates are required".into())
            })?,
            query.end_date.as_deref().ok_or_else(|| {
                ConnectorError::Query("Both historical start and end dates are required".into())
            })?,
        )
        .map_err(ConnectorError::Query)?,
        currencies: currencies(query.entity.as_deref().unwrap_or(""))
            .map_err(ConnectorError::Query)?,
    };
    if request.window.publication_days().is_empty() {
        return Err(ConnectorError::Query(
            "This interval contains no ECB publication days".into(),
        ));
    }
    let series = request
        .currencies
        .iter()
        .cloned()
        .collect::<Vec<_>>()
        .join("+");
    let url = format!(
        "{API}D.{series}.EUR.SP00.A?startPeriod={}&endPeriod={}&format=csvdata",
        request.window.start, request.window.end
    );
    let mut plan = connector::plan(&url, query, Duration::from_secs(3600))?;
    plan.headers.push(("Accept", "text/csv".into()));
    Ok(plan)
}
fn request_from_url(value: &str) -> Result<Request, String> {
    let url = Url::parse(value).map_err(|e| e.to_string())?;
    if url.scheme() != "https"
        || url.host_str() != Some("data-api.ecb.europa.eu")
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return Err("ECB history response must belong to the official HTTPS API".into());
    }
    let series = url
        .path()
        .strip_prefix("/service/data/EXR/D.")
        .and_then(|v| v.strip_suffix(".EUR.SP00.A"))
        .ok_or("Unexpected ECB history series")?;
    let mut params = BTreeMap::new();
    for (key, value) in url.query_pairs() {
        if !["startPeriod", "endPeriod", "format"].contains(&key.as_ref())
            || params
                .insert(key.into_owned(), value.into_owned())
                .is_some()
        {
            return Err("Unexpected or duplicate ECB history query parameter".into());
        }
    }
    if params.get("format").map(String::as_str) != Some("csvdata") {
        return Err("ECB history response must use CSV format".into());
    }
    Ok(Request {
        window: Window::parse(
            params
                .get("startPeriod")
                .ok_or("Missing historical start date")?,
            params
                .get("endPeriod")
                .ok_or("Missing historical end date")?,
        )?,
        currencies: currencies(series)?,
    })
}

pub fn normalise(
    raw: &RawPayload,
    fetched_at: DateTime<Utc>,
) -> Result<Vec<FactClaim>, ConnectorError> {
    parse(raw, fetched_at).map_err(ConnectorError::ShapeDrift)
}
fn parse(raw: &RawPayload, fetched_at: DateTime<Utc>) -> Result<Vec<FactClaim>, String> {
    if raw.bytes.len() > 32 * 1024 * 1024 {
        return Err("ECB history response exceeds 32 MiB".into());
    }
    let request = request_from_url(&raw.url)?;
    let expected = request
        .window
        .publication_days()
        .into_iter()
        .collect::<BTreeSet<_>>();
    if expected.is_empty() {
        return Err("No ECB publication days in requested range".into());
    }
    let mut reader = csv::ReaderBuilder::new().from_reader(raw.bytes.as_slice());
    let headers = reader.headers().map_err(|e| e.to_string())?.clone();
    if headers.len() > 80
        || headers.iter().any(|h| h.is_empty())
        || headers.iter().collect::<BTreeSet<_>>().len() != headers.len()
    {
        return Err("Invalid or duplicate ECB CSV columns".into());
    }
    for required in [
        "KEY",
        "FREQ",
        "CURRENCY",
        "CURRENCY_DENOM",
        "EXR_TYPE",
        "EXR_SUFFIX",
        "TIME_PERIOD",
        "OBS_VALUE",
        "OBS_STATUS",
        "UNIT",
        "UNIT_MULT",
    ] {
        if !headers.iter().any(|h| h == required) {
            return Err(format!("ECB CSV column {required} is missing"));
        }
    }
    let mut seen = BTreeSet::new();
    let mut claims = Vec::new();
    for row in reader.records() {
        if claims.len() >= 32 * MAX_DAYS as usize {
            return Err("ECB history observation limit exceeded".into());
        }
        let row = row.map_err(|e| e.to_string())?;
        let mut extra = headers
            .iter()
            .zip(row.iter())
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .collect::<BTreeMap<_, _>>();
        let currency = &extra["CURRENCY"];
        let day = NaiveDate::parse_from_str(&extra["TIME_PERIOD"], "%Y-%m-%d")
            .map_err(|_| "Invalid ECB observation date")?;
        if !request.currencies.contains(currency)
            || !expected.contains(&day)
            || day > fetched_at.date_naive()
        {
            return Err(
                "ECB observation lies outside requested currencies, publication days or fetch date"
                    .into(),
            );
        }
        if extra["KEY"] != format!("EXR.D.{currency}.EUR.SP00.A")
            || extra["FREQ"] != "D"
            || extra["CURRENCY_DENOM"] != "EUR"
            || extra["EXR_TYPE"] != "SP00"
            || extra["EXR_SUFFIX"] != "A"
            || extra["UNIT"] != *currency
            || extra["UNIT_MULT"] != "0"
            || extra["OBS_STATUS"] != "A"
        {
            return Err(format!(
                "ECB series dimensions or observation status changed for {currency} on {day}"
            ));
        }
        let value = &extra["OBS_VALUE"];
        if value.is_empty()
            || !value.bytes().all(|b| b.is_ascii_digit() || b == b'.')
            || Decimal::from_str_exact(value)
                .ok()
                .filter(|v| *v > Decimal::ZERO)
                .is_none()
        {
            return Err(format!(
                "ECB rate for {currency} on {day} is not an exact positive Decimal"
            ));
        }
        if !seen.insert((currency.clone(), day)) {
            return Err(format!("Duplicate ECB rate for {currency} on {day}"));
        }
        let currency = currency.clone();
        let value = value.clone();
        extra.insert("base_currency".into(), "EUR".into());
        extra.insert(
            "attribution".into(),
            "European Central Bank; reference data freely available from ECB".into(),
        );
        extra.insert("requested_start".into(), request.window.start.to_string());
        extra.insert("requested_end".into(), request.window.end.to_string());
        extra.insert(
            "calendar".into(),
            "TARGET closing-day rules since 2001".into(),
        );
        claims.push(connector::claim(
            "ecb_fx",
            format!("FX:EUR/{currency}"),
            "fx.reference_rate",
            day.to_string(),
            value,
            currency.clone(),
            Some(format!("{currency}/EUR")),
            format!("{day}:{currency}"),
            day.and_hms_opt(0, 0, 0).unwrap().and_utc(),
            fetched_at,
            raw,
            extra,
        ));
    }
    for currency in request.currencies {
        let missing = expected
            .iter()
            .filter(|day| !seen.contains(&(currency.clone(), **day)))
            .map(ToString::to_string)
            .collect::<Vec<_>>();
        if !missing.is_empty() {
            return Err(format!(
                "Incomplete ECB {currency}/EUR history: missing {} publication days, beginning {}",
                missing.len(),
                missing[0]
            ));
        }
    }
    claims.sort_by(|a, b| (&a.currency, &a.period).cmp(&(&b.currency, &b.period)));
    Ok(claims)
}

#[cfg(test)]
#[path = "ecb_history_tests.rs"]
mod tests;
