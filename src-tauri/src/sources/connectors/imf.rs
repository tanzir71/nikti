//! IMF DataMapper v2 connector. The official API documents time-series queries
//! by indicator, country and a comma-separated `periods` filter.
use super::super::connector::{
    self, Connector, ConnectorError, FetchPlan, RawPayload, SourceQuery,
};
use crate::contracts::FactClaim;
use chrono::{DateTime, Utc};
use serde_json::Value;
use std::{collections::BTreeMap, time::Duration};

pub struct Imf;

fn metric(value: &str) -> Option<(&'static str, &'static str, &'static str)> {
    match value {
        "gdp_growth_real" => Some(("NGDP_RPCH", "macro.gdp_growth_real", "%")),
        "gdp_current_usd" => Some(("NGDPD", "macro.gdp_current_usd", "USD billions")),
        "inflation_cpi" => Some(("PCPIPCH", "macro.inflation_cpi", "%")),
        _ => None,
    }
}

impl Connector for Imf {
    fn source_id(&self) -> &'static str {
        "imf"
    }
    fn terms_url(&self) -> &'static str {
        "https://www.imf.org/external/terms.htm"
    }
    fn plan(&self, query: &SourceQuery) -> Result<FetchPlan, ConnectorError> {
        let raw = query.entity.as_deref().unwrap_or("SAU:gdp_growth_real");
        let (country, requested) = raw.split_once(':').unwrap_or((raw, "gdp_growth_real"));
        let country = country.to_ascii_uppercase();
        if country.len() != 3 || !country.bytes().all(|byte| byte.is_ascii_uppercase()) {
            return Err(ConnectorError::Query("IMF country must be ISO3".into()));
        }
        let (indicator, _, _) = metric(&requested.to_ascii_lowercase())
            .ok_or_else(|| ConnectorError::Query(format!("unsupported IMF metric {requested}")))?;
        let start = query
            .start_date
            .as_deref()
            .unwrap_or("2019")
            .parse::<i32>()
            .map_err(|_| ConnectorError::Query("IMF start date must be a year".into()))?;
        let end = query
            .end_date
            .as_deref()
            .unwrap_or("2024")
            .parse::<i32>()
            .map_err(|_| ConnectorError::Query("IMF end date must be a year".into()))?;
        if start > end || end - start > 50 {
            return Err(ConnectorError::Query("invalid IMF year range".into()));
        }
        let periods = (start..=end)
            .map(|year| year.to_string())
            .collect::<Vec<_>>()
            .join(",");
        connector::plan(
            &format!(
                "https://www.imf.org/external/datamapper/api/v2/{indicator}/{country}?periods={periods}"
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
        let values = root
            .get("values")
            .and_then(Value::as_object)
            .ok_or_else(|| ConnectorError::ShapeDrift("IMF values object missing".into()))?;
        let (indicator, countries) = values
            .iter()
            .next()
            .ok_or_else(|| ConnectorError::ShapeDrift("IMF indicator missing".into()))?;
        let (_, model, unit) = match indicator.as_str() {
            "NGDP_RPCH" => metric("gdp_growth_real"),
            "NGDPD" => metric("gdp_current_usd"),
            "PCPIPCH" => metric("inflation_cpi"),
            _ => None,
        }
        .ok_or_else(|| {
            ConnectorError::ShapeDrift(format!("unexpected IMF indicator {indicator}"))
        })?;
        let countries = countries
            .as_object()
            .ok_or_else(|| ConnectorError::ShapeDrift("IMF countries object missing".into()))?;
        let mut claims = Vec::new();
        for (country, series) in countries {
            let series = series
                .as_object()
                .ok_or_else(|| ConnectorError::ShapeDrift("IMF series object missing".into()))?;
            for (period, value) in series {
                if value.is_null() {
                    continue;
                }
                let value = value
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| value.to_string());
                claims.push(connector::claim(
                    "imf",
                    format!("ISO3:{country}"),
                    model,
                    period.clone(),
                    value,
                    if unit.starts_with("USD") {
                        "USD".into()
                    } else {
                        "N/A".into()
                    },
                    Some(unit.into()),
                    format!("/values/{indicator}/{country}/{period}"),
                    fetched_at,
                    fetched_at,
                    raw,
                    BTreeMap::from([
                        ("indicator".into(), indicator.clone()),
                        ("licence".into(), "IMF terms".into()),
                        (
                            "attribution".into(),
                            "International Monetary Fund, DataMapper".into(),
                        ),
                        (
                            "locator".into(),
                            format!("/values/{indicator}/{country}/{period}"),
                        ),
                    ]),
                ));
            }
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
            include_bytes!("../../../fixtures/opendata/imf/gdp_growth.json"),
            "https://www.imf.org/fixture",
        );
        let claims = Imf.normalise(&raw, raw.fetched_at).unwrap();
        assert_eq!(claims[0].value, "4.4");
        assert_eq!(claims[1].value, "3.987654321");
    }
}
