//! GDELT DOC 2.0 trend queries.
//!
//! The ideas refresh owns universe-wide sequencing. This connector only builds
//! one deterministic request and validates its timeline payload.
use super::super::connector::{
    self, Connector, ConnectorError, FetchPlan, RawPayload, SourceQuery,
};
use crate::contracts::FactClaim;
use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    time::Duration,
};
use url::Url;

pub struct GdeltDoc;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DailyVolume {
    pub date: NaiveDate,
    pub articles: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Article {
    pub url: String,
    pub title: String,
    pub domain: Option<String>,
    pub source_country: Option<String>,
    pub published_at: Option<i64>,
}

fn query_text(query: &SourceQuery) -> Result<String, ConnectorError> {
    let value = query
        .entity
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| ConnectorError::Query("GDELT needs a universe news query".into()))?;
    if value.chars().count() > 300 || value.chars().any(char::is_control) {
        return Err(ConnectorError::Query(
            "GDELT news query must be at most 300 printable characters".into(),
        ));
    }
    let literal = value
        .replace('"', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    Ok(format!("\"{literal}\""))
}

fn base_plan(query: &SourceQuery, mode: &str, timespan: &str) -> Result<FetchPlan, ConnectorError> {
    let mut url =
        Url::parse("https://api.gdeltproject.org/api/v2/doc/doc").expect("static GDELT URL");
    url.query_pairs_mut()
        .append_pair("query", &query_text(query)?)
        .append_pair("mode", mode)
        .append_pair("timespan", timespan)
        .append_pair("format", "json");
    let mut plan = connector::plan(url.as_str(), query, Duration::from_secs(24 * 60 * 60))?;
    plan.headers
        .push(("User-Agent", crate::brand::USER_AGENT.to_owned()));
    Ok(plan)
}

pub fn article_list_plan(query: &SourceQuery) -> Result<FetchPlan, ConnectorError> {
    let mut plan = base_plan(query, "artlist", "7d")?;
    plan.url.query_pairs_mut().append_pair("maxrecords", "10");
    plan.cache_key = plan.url.to_string();
    Ok(plan)
}

fn count(value: &Value) -> Option<u64> {
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(|value| value.parse().ok()))
}

fn timeline_date(value: &str) -> Option<NaiveDate> {
    let digits = value
        .chars()
        .filter(char::is_ascii_digit)
        .take(8)
        .collect::<String>();
    (digits.len() == 8)
        .then(|| NaiveDate::parse_from_str(&digits, "%Y%m%d").ok())
        .flatten()
        .or_else(|| {
            value
                .get(..10)
                .and_then(|date| NaiveDate::parse_from_str(date, "%Y-%m-%d").ok())
        })
}

pub fn daily_volumes(raw: &RawPayload) -> Result<Vec<DailyVolume>, ConnectorError> {
    let root: Value = serde_json::from_slice(&raw.bytes)
        .map_err(|error| ConnectorError::ShapeDrift(error.to_string()))?;
    let series = root
        .get("timeline")
        .and_then(Value::as_array)
        .ok_or_else(|| ConnectorError::ShapeDrift("GDELT timeline array missing".into()))?;
    if series.is_empty() {
        return Ok(Vec::new());
    }
    let data = series[0]
        .get("data")
        .and_then(Value::as_array)
        .ok_or_else(|| ConnectorError::ShapeDrift("GDELT timeline data missing".into()))?;
    let mut days = BTreeMap::<NaiveDate, u64>::new();
    for point in data {
        let date = point
            .get("date")
            .and_then(Value::as_str)
            .and_then(timeline_date)
            .ok_or_else(|| ConnectorError::ShapeDrift("invalid GDELT timeline date".into()))?;
        let value = point
            .get("value")
            .and_then(count)
            .ok_or_else(|| ConnectorError::ShapeDrift("invalid GDELT article count".into()))?;
        let total = days.entry(date).or_default();
        *total = total.saturating_add(value);
    }
    Ok(days
        .into_iter()
        .map(|(date, articles)| DailyVolume { date, articles })
        .collect())
}

pub fn articles(raw: &RawPayload) -> Result<Vec<Article>, ConnectorError> {
    let root: Value = serde_json::from_slice(&raw.bytes)
        .map_err(|error| ConnectorError::ShapeDrift(error.to_string()))?;
    let rows = root
        .get("articles")
        .and_then(Value::as_array)
        .ok_or_else(|| ConnectorError::ShapeDrift("GDELT articles array missing".into()))?;
    let mut seen = BTreeSet::new();
    let mut articles = Vec::new();
    for row in rows {
        let Some(url) = row.get("url").and_then(Value::as_str) else {
            continue;
        };
        let Ok(parsed) = Url::parse(url) else {
            continue;
        };
        if !matches!(parsed.scheme(), "http" | "https") || !seen.insert(url.to_owned()) {
            continue;
        }
        let title = row
            .get("title")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| parsed.host_str().unwrap_or("News article"));
        let published_at = row
            .get("seendate")
            .and_then(Value::as_str)
            .and_then(|value| NaiveDateTime::parse_from_str(value, "%Y%m%dT%H%M%SZ").ok())
            .map(|value| value.and_utc().timestamp());
        articles.push(Article {
            url: url.to_owned(),
            title: title.chars().take(240).collect(),
            domain: row
                .get("domain")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(|value| value.chars().take(120).collect()),
            source_country: row
                .get("sourcecountry")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(|value| value.chars().take(80).collect()),
            published_at,
        });
        if articles.len() == 10 {
            break;
        }
    }
    Ok(articles)
}

impl Connector for GdeltDoc {
    fn source_id(&self) -> &'static str {
        "gdelt_doc"
    }

    fn terms_url(&self) -> &'static str {
        "https://www.gdeltproject.org/about.html#termsofuse"
    }

    fn minimum_interval(&self) -> Duration {
        Duration::from_secs(5)
    }

    fn plan(&self, query: &SourceQuery) -> Result<FetchPlan, ConnectorError> {
        base_plan(query, "timelinevolraw", "3m")
    }

    fn normalise(
        &self,
        raw: &RawPayload,
        _fetched_at: DateTime<Utc>,
    ) -> Result<Vec<FactClaim>, ConnectorError> {
        daily_volumes(raw)?;
        Ok(Vec::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sources::connector;

    fn query(name: &str) -> SourceQuery {
        SourceQuery {
            entity: Some(name.into()),
            start_date: None,
            end_date: None,
            force_refresh: false,
            offline: false,
        }
    }

    #[test]
    fn plans_an_exact_phrase_without_exposing_extra_state() {
        let plan = GdeltDoc.plan(&query("Saudi Aramco")).unwrap();
        let pairs = plan.url.query_pairs().collect::<BTreeMap<_, _>>();
        assert_eq!(
            pairs.get("query").map(|value| value.as_ref()),
            Some("\"Saudi Aramco\"")
        );
        assert_eq!(
            pairs.get("mode").map(|value| value.as_ref()),
            Some("timelinevolraw")
        );
        assert_eq!(
            pairs.get("timespan").map(|value| value.as_ref()),
            Some("3m")
        );
    }

    #[test]
    fn parses_and_aggregates_daily_article_counts() {
        let raw = connector::fixture(
            br#"{"timeline":[{"series":"Volume","data":[{"date":"20260901T000000Z","value":2,"norm":100},{"date":"20260901T120000Z","value":3,"norm":100},{"date":"20260902T000000Z","value":5,"norm":100}]}]}"#,
            "https://api.gdeltproject.org/fixture",
        );
        let rows = daily_volumes(&raw).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].articles, 5);
        assert_eq!(rows[1].articles, 5);
    }

    #[test]
    fn parses_a_bounded_deduplicated_article_list() {
        let raw = connector::fixture(
            br#"{"articles":[{"url":"https://example.com/a","title":"Alpha results","seendate":"20261003T120000Z","domain":"example.com","sourcecountry":"Saudi Arabia"},{"url":"https://example.com/a","title":"Duplicate"},{"url":"javascript:alert(1)","title":"Unsafe"},{"url":"https://news.example/b","title":"Beta update"}]}"#,
            "https://api.gdeltproject.org/fixture",
        );
        let rows = articles(&raw).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].title, "Alpha results");
        assert_eq!(rows[0].published_at, Some(1_791_028_800));
        assert_eq!(rows[1].url, "https://news.example/b");
    }
}
