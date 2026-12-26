//! World Bank Indicators API v2. Official documentation and CC BY 4.0 data
//! catalogue metadata were re-checked on 2026-09-30.
use super::super::connector::{
    self, Connector, ConnectorError, FetchPlan, RawPayload, SourceQuery,
};
use crate::contracts::FactClaim;
use chrono::{DateTime, Utc};
use serde_json::Value;
use std::{collections::BTreeMap, time::Duration};

pub struct WorldBank;

fn mapping(metric: &str) -> Option<(&'static str, &'static str, &'static str)> {
    match metric {
        "gdp_current_usd" => Some(("NY.GDP.MKTP.CD", "macro.gdp_current_usd", "USD")),
        "gdp_growth_real" => Some(("NY.GDP.MKTP.KD.ZG", "macro.gdp_growth_real", "%")),
        "inflation_cpi" => Some(("FP.CPI.TOTL.ZG", "macro.inflation_cpi", "%")),
        _ => None,
    }
}

fn request(query: &SourceQuery) -> Result<(String, String, String, String), ConnectorError> {
    let raw = query.entity.as_deref().unwrap_or("SAU:gdp_growth_real");
    let mut parts = raw.split(':');
    let country = parts.next().unwrap_or("SAU").to_ascii_uppercase();
    let metric = parts
        .next()
        .unwrap_or("gdp_growth_real")
        .to_ascii_lowercase();
    if country.len() != 3 || !country.bytes().all(|byte| byte.is_ascii_uppercase()) {
        return Err(ConnectorError::Query(
            "World Bank country must be ISO3".into(),
        ));
    }
    let (indicator, _, _) = mapping(&metric)
        .ok_or_else(|| ConnectorError::Query(format!("unsupported World Bank metric {metric}")))?;
    let start = query.start_date.as_deref().unwrap_or("2019");
    let end = query.end_date.as_deref().unwrap_or("2024");
    if ![start, end]
        .iter()
        .all(|year| year.len() == 4 && year.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err(ConnectorError::Query(
            "World Bank dates must be four-digit years".into(),
        ));
    }
    Ok((country, metric, indicator.into(), format!("{start}:{end}")))
}

impl Connector for WorldBank {
    fn source_id(&self) -> &'static str {
        "worldbank"
    }
    fn terms_url(&self) -> &'static str {
        "https://data.worldbank.org/summary-terms-of-use"
    }
    fn plan(&self, query: &SourceQuery) -> Result<FetchPlan, ConnectorError> {
        let (country, _, indicator, years) = request(query)?;
        connector::plan(
            &format!(
                "https://api.worldbank.org/v2/country/{country}/indicator/{indicator}?format=json&per_page=200&date={years}"
            ),
            query,
            Duration::from_secs(24 * 60 * 60),
        )
    }
    fn normalise(
        &self,
        raw: &RawPayload,
        fetched_at: DateTime<Utc>,
    ) -> Result<Vec<FactClaim>, ConnectorError> {
        let root: Value = serde_json::from_slice(&raw.bytes)
            .map_err(|error| ConnectorError::ShapeDrift(error.to_string()))?;
        let pages = root.as_array().ok_or_else(|| {
            ConnectorError::ShapeDrift("World Bank response must be an array".into())
        })?;
        let metadata = pages.first().and_then(Value::as_object).ok_or_else(|| {
            ConnectorError::ShapeDrift("World Bank response metadata missing".into())
        })?;
        let source_as_of = metadata
            .get("lastupdated")
            .and_then(Value::as_str)
            .and_then(|date| connector::date(date).ok())
            .unwrap_or(fetched_at);
        let rows = pages.get(1).and_then(Value::as_array).ok_or_else(|| {
            ConnectorError::ShapeDrift("World Bank observation array missing".into())
        })?;
        let mut claims = Vec::new();
        for (index, row) in rows.iter().enumerate() {
            let Some(value) = row.get("value").filter(|value| !value.is_null()) else {
                continue;
            };
            let value = value
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| value.to_string());
            let subject = row
                .get("countryiso3code")
                .and_then(Value::as_str)
                .ok_or_else(|| {
                    ConnectorError::ShapeDrift("World Bank countryiso3code missing".into())
                })?;
            let period = row
                .get("date")
                .and_then(Value::as_str)
                .ok_or_else(|| ConnectorError::ShapeDrift("World Bank date missing".into()))?;
            let indicator = row
                .pointer("/indicator/id")
                .and_then(Value::as_str)
                .ok_or_else(|| {
                    ConnectorError::ShapeDrift("World Bank indicator id missing".into())
                })?;
            let (metric_name, unit) = match indicator {
                "NY.GDP.MKTP.CD" => ("gdp_current_usd", "USD"),
                "NY.GDP.MKTP.KD.ZG" => ("gdp_growth_real", "%"),
                "FP.CPI.TOTL.ZG" => ("inflation_cpi", "%"),
                other => {
                    return Err(ConnectorError::ShapeDrift(format!(
                        "unexpected World Bank indicator {other}"
                    )));
                }
            };
            let (_, model, _) = mapping(metric_name).expect("mapped indicator");
            claims.push(connector::claim(
                "worldbank",
                format!("ISO3:{subject}"),
                model,
                period.into(),
                value,
                if unit == "USD" {
                    "USD".into()
                } else {
                    "N/A".into()
                },
                Some(unit.into()),
                format!("/1/{index}"),
                source_as_of,
                fetched_at,
                raw,
                BTreeMap::from([
                    ("indicator".into(), indicator.into()),
                    ("licence".into(), "CC BY 4.0".into()),
                    (
                        "attribution".into(),
                        "World Bank, World Development Indicators".into(),
                    ),
                    ("locator".into(), format!("/1/{index}")),
                ]),
            ));
        }
        Ok(claims)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transforms_fixture_without_rounding() {
        let raw = connector::fixture(
            include_bytes!("../../../fixtures/opendata/worldbank/gdp_growth.json"),
            "https://api.worldbank.org/fixture",
        );
        let claims = WorldBank.normalise(&raw, raw.fetched_at).unwrap();
        assert_eq!(claims.len(), 2);
        assert_eq!(claims[0].value, "4.4300123456789");
        assert_eq!(claims[0].extra["locator"], "/1/0");
    }
}
