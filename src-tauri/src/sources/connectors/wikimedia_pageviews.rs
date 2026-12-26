//! Wikimedia Analytics API pageview trends.
use super::super::connector::{
    self, Connector, ConnectorError, FetchPlan, RawPayload, SourceQuery,
};
use crate::contracts::FactClaim;
use chrono::{DateTime, NaiveDate, Utc};
use serde_json::Value;
use std::{collections::BTreeMap, time::Duration};
use url::Url;

pub struct WikimediaPageviews;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DailyViews {
    pub date: NaiveDate,
    pub views: u64,
}

fn api_date(value: Option<&str>, label: &str) -> Result<String, ConnectorError> {
    let value = value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| ConnectorError::Query(format!("Wikimedia {label} is required")))?;
    let invalid = || {
        ConnectorError::Query(format!(
            "Use a valid Wikimedia {label} in YYYY-MM-DD, YYYYMMDD or YYYYMMDDHH format."
        ))
    };
    let (day, hour) = match value.len() {
        8 if value.bytes().all(|b| b.is_ascii_digit()) => (value, "00"),
        10 if value.bytes().all(|b| b.is_ascii_digit()) => value.split_at(8),
        10 if value.as_bytes()[4] == b'-' && value.as_bytes()[7] == b'-' => {
            let date = NaiveDate::parse_from_str(value, "%Y-%m-%d").map_err(|_| invalid())?;
            if date.to_string() != value {
                return Err(invalid());
            }
            return Ok(format!("{}00", date.format("%Y%m%d")));
        }
        _ => return Err(invalid()),
    };
    NaiveDate::parse_from_str(day, "%Y%m%d").map_err(|_| invalid())?;
    if hour > "23" {
        return Err(invalid());
    }
    Ok(format!("{day}{hour}"))
}

fn article(query: &SourceQuery) -> Result<(&str, String), ConnectorError> {
    let value = query
        .entity
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| ConnectorError::Query("Wikimedia needs language:article".into()))?;
    let (language, article) = value
        .split_once(':')
        .ok_or_else(|| ConnectorError::Query("Wikimedia needs language:article".into()))?;
    if !matches!(language, "ar" | "en") {
        return Err(ConnectorError::Query(
            "Wikimedia trend language must be ar or en".into(),
        ));
    }
    let article = article.trim().replace(' ', "_");
    if article.is_empty()
        || article.chars().count() > 300
        || article.chars().any(|value| value.is_control())
    {
        return Err(ConnectorError::Query(
            "Wikimedia article title is invalid".into(),
        ));
    }
    Ok((language, article))
}

fn views(value: &Value) -> Option<u64> {
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(|value| value.parse().ok()))
}

pub fn daily_views(raw: &RawPayload) -> Result<Vec<DailyViews>, ConnectorError> {
    let root: Value = serde_json::from_slice(&raw.bytes)
        .map_err(|error| ConnectorError::ShapeDrift(error.to_string()))?;
    let items = root
        .get("items")
        .and_then(Value::as_array)
        .ok_or_else(|| ConnectorError::ShapeDrift("Wikimedia items array missing".into()))?;
    let mut days = BTreeMap::<NaiveDate, u64>::new();
    for item in items {
        let timestamp = item
            .get("timestamp")
            .and_then(Value::as_str)
            .ok_or_else(|| ConnectorError::ShapeDrift("Wikimedia timestamp missing".into()))?;
        let date = timestamp
            .get(..8)
            .and_then(|value| NaiveDate::parse_from_str(value, "%Y%m%d").ok())
            .ok_or_else(|| ConnectorError::ShapeDrift("invalid Wikimedia timestamp".into()))?;
        let value = item
            .get("views")
            .and_then(views)
            .ok_or_else(|| ConnectorError::ShapeDrift("invalid Wikimedia view count".into()))?;
        days.insert(date, value);
    }
    Ok(days
        .into_iter()
        .map(|(date, views)| DailyViews { date, views })
        .collect())
}

impl Connector for WikimediaPageviews {
    fn source_id(&self) -> &'static str {
        "wikimedia_pageviews"
    }

    fn terms_url(&self) -> &'static str {
        "https://foundation.wikimedia.org/wiki/Policy:Terms_of_Use"
    }

    fn plan(&self, query: &SourceQuery) -> Result<FetchPlan, ConnectorError> {
        let (language, article) = article(query)?;
        let start = api_date(query.start_date.as_deref(), "start date")?;
        let end = api_date(query.end_date.as_deref(), "end date")?;
        if start > end {
            return Err(ConnectorError::Query(
                "Choose an end date on or after the start date.".into(),
            ));
        }
        let mut url =
            Url::parse("https://wikimedia.org/api/rest_v1/metrics/pageviews/per-article/")
                .expect("static Wikimedia URL");
        url.path_segments_mut()
            .expect("Wikimedia URL supports path segments")
            .push(&format!("{language}.wikipedia.org"))
            .push("all-access")
            .push("user")
            .push(&article)
            .push("daily")
            .push(&start)
            .push(&end);
        let mut plan = connector::plan(url.as_str(), query, Duration::from_secs(24 * 60 * 60))?;
        plan.headers
            .push(("User-Agent", crate::brand::USER_AGENT.to_owned()));
        Ok(plan)
    }

    fn normalise(
        &self,
        raw: &RawPayload,
        _fetched_at: DateTime<Utc>,
    ) -> Result<Vec<FactClaim>, ConnectorError> {
        daily_views(raw)?;
        Ok(Vec::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sources::connector;

    fn query() -> SourceQuery {
        SourceQuery {
            entity: Some("en:Saudi Aramco".into()),
            start_date: Some("20260801".into()),
            end_date: Some("20260930".into()),
            force_refresh: false,
            offline: false,
        }
    }

    #[test]
    fn plans_encoded_article_path_and_descriptive_agent() {
        let plan = WikimediaPageviews.plan(&query()).unwrap();
        assert!(plan.url.path().contains("Saudi_Aramco"));
        assert!(plan.url.path().ends_with("/2026080100/2026093000"));
        assert!(plan.headers.iter().any(|(name, value)| {
            *name == "User-Agent" && value == crate::brand::USER_AGENT && !value.contains('@')
        }));
    }

    #[test]
    fn accepts_calendar_inputs_without_stripping_invalid_characters() {
        let mut q = query();
        q.start_date = Some("2026-08-01".into());
        q.end_date = Some("2026-09-30".into());
        let plan = WikimediaPageviews.plan(&q).unwrap();
        assert!(plan.url.path().ends_with("/2026080100/2026093000"));
        for invalid in [
            "20260801x",
            "20260230",
            "2026080124",
            "2026-13-01",
            "2026-10-01",
        ] {
            q.start_date = Some(invalid.into());
            assert!(WikimediaPageviews.plan(&q).is_err());
        }
    }

    #[test]
    fn parses_daily_views() {
        let raw = connector::fixture(
            br#"{"items":[{"timestamp":"2026092900","views":144},{"timestamp":"2026093000","views":300}]}"#,
            "https://wikimedia.org/fixture",
        );
        let rows = daily_views(&raw).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].views, 300);
    }
}
