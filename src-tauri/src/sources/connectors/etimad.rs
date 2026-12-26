//! Reviewed 2026-09-09: Etimad's official Open Data API integration guide:
//! https://portal.etimad.sa/getattachment/7b1b7823-1fe8-41bb-8b07-334ce5306ce8/opendata-api-igOpenData-API-IG.pdf?disposition=attachment
//! It publishes /etimad/v1/opendata/{groupId}?fileFormat=3 but leaves the
//! production host unspecified. portal.etimad.sa redirects to organization login.
//! Therefore no unverified URL or guessed Arabic column mapping is shipped.
//! A verified CSV export URL and explicit column map enable this native parser.
use super::super::connector::{
    self, Connector, ConnectorError, FetchPlan, RawPayload, SourceQuery,
};
use crate::contracts::FactClaim;
use chrono::{DateTime, Utc};
use serde::Deserialize;
use std::{collections::BTreeMap, time::Duration};
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Columns {
    pub record_id: String,
    pub entity_id: String,
    pub award_value: String,
    pub currency: String,
    pub award_date: String,
}
pub struct Etimad {
    pub endpoint: Option<String>,
    pub columns: Option<Columns>,
}
impl Etimad {
    pub fn from_environment() -> Self {
        Self {
            endpoint: std::env::var(crate::setting_name!("ETIMAD_CSV_URL")).ok(),
            columns: std::env::var(crate::setting_name!("ETIMAD_COLUMNS"))
                .ok()
                .and_then(|v| serde_json::from_str(&v).ok()),
        }
    }
}
impl Connector for Etimad {
    fn source_id(&self) -> &'static str {
        "etimad"
    }
    fn terms_url(&self) -> &'static str {
        "https://apiportal.etimad.sa/"
    }
    fn plan(&self, query: &SourceQuery) -> Result<FetchPlan, ConnectorError> {
        let url=self.endpoint.as_ref().ok_or_else(||ConnectorError::Configuration("Etimad production CSV endpoint has not been configured. The published API guide omits its host; independent tender corroboration is NotChecked.".into()))?;
        if self.columns.is_none() {
            return Err(ConnectorError::Configuration(
                concat!(
                    "Etimad requires a verified CSV column map (",
                    crate::setting_name!("ETIMAD_COLUMNS"),
                    ")"
                )
                .into(),
            ));
        }
        let mut plan = connector::plan(url, query, Duration::from_secs(86400))?;
        if plan.url.scheme() != "https"
            || !plan
                .url
                .host_str()
                .is_some_and(|h| h == "etimad.sa" || h.ends_with(".etimad.sa"))
            || !plan.url.username().is_empty()
            || plan.url.password().is_some()
        {
            return Err(ConnectorError::Query(
                "Etimad export URL must use HTTPS on the official etimad.sa domain".into(),
            ));
        }
        // Deterministic request identity; no randomness in the plan stage.
        plan.headers.push((
            "X_MOF_RqUID",
            uuid::Uuid::new_v5(&uuid::Uuid::NAMESPACE_URL, plan.cache_key.as_bytes()).to_string(),
        ));
        Ok(plan)
    }
    fn normalise(
        &self,
        raw: &RawPayload,
        fetched_at: DateTime<Utc>,
    ) -> Result<Vec<FactClaim>, ConnectorError> {
        let columns = self
            .columns
            .as_ref()
            .ok_or_else(|| ConnectorError::Configuration("Etimad column map is missing".into()))?;
        let mut reader = csv::ReaderBuilder::new().from_reader(raw.bytes.as_slice());
        let headers = reader
            .headers()
            .map_err(|e| ConnectorError::ShapeDrift(e.to_string()))?
            .clone();
        for field in [
            &columns.record_id,
            &columns.entity_id,
            &columns.award_value,
            &columns.currency,
            &columns.award_date,
        ] {
            if !headers.iter().any(|h| h == field) {
                return Err(ConnectorError::ShapeDrift(format!(
                    "Etimad CSV column missing: {field}"
                )));
            }
        }
        let mut claims = Vec::new();
        for record in reader.records() {
            let record = record.map_err(|e| ConnectorError::ShapeDrift(e.to_string()))?;
            let extra: BTreeMap<String, String> = headers
                .iter()
                .zip(record.iter())
                .map(|(k, v)| (k.into(), v.into()))
                .collect();
            let value = extra[&columns.award_value].clone();
            if value
                .replace(',', "")
                .parse::<rust_decimal::Decimal>()
                .is_err()
            {
                return Err(ConnectorError::ShapeDrift(
                    "award value is not an exact decimal".into(),
                ));
            }
            let currency = extra[&columns.currency].clone();
            if currency.len() != 3 || !currency.bytes().all(|b| b.is_ascii_uppercase()) {
                return Err(ConnectorError::ShapeDrift(
                    "explicit ISO award currency missing".into(),
                ));
            }
            let as_of = connector::date(&extra[&columns.award_date])?;
            let id = extra[&columns.record_id].clone();
            let entity = extra[&columns.entity_id].clone();
            if id.trim().is_empty() || entity.trim().is_empty() {
                return Err(ConnectorError::ShapeDrift(
                    "missing award or entity identifier".into(),
                ));
            }
            claims.push(connector::claim(
                "etimad",
                format!("ETIMAD:{entity}"),
                "tender.award_value",
                as_of.format("%Y-%m-%d").to_string(),
                value,
                currency.clone(),
                Some(currency),
                id,
                as_of,
                fetched_at,
                raw,
                extra,
            ));
        }
        if claims.is_empty() {
            return Err(ConnectorError::Unavailable(
                "Etimad export contains no award rows".into(),
            ));
        }
        Ok(claims)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn explicit_column_mapping_preserves_arabic_and_exact_values() {
        // Synthetic parser test, not represented as a recorded Etimad response.
        let connector = Etimad {
            endpoint: None,
            columns: Some(Columns {
                record_id: "record".into(),
                entity_id: "entity".into(),
                award_value: "value".into(),
                currency: "currency".into(),
                award_date: "date".into(),
            }),
        };
        let raw = connector::fixture(
            "record,entity,value,currency,date,title\na,123,1000.00,SAR,2026-01-01,توريد\n"
                .as_bytes(),
            "https://portal.etimad.sa/example.csv",
        );
        let claims = connector.normalise(&raw, raw.fetched_at).unwrap();
        assert_eq!(claims[0].value, "1000.00");
        assert_eq!(claims[0].extra["title"], "توريد");
    }
}
