//! API contract/terms reviewed 2026-09-09:
//! https://www.opensanctions.org/docs/api/entities/
//! https://www.opensanctions.org/docs/api/authentication/
//! https://www.opensanctions.org/licensing/
//! Commercial deployment is disabled until a licensed API key is configured.
//! The aggregator is Secondary; original program/authority/IDs stay in extra.
use super::super::connector::{
    self, Connector, ConnectorError, FetchPlan, RawPayload, SourceQuery,
};
use crate::contracts::FactClaim;
use chrono::{DateTime, Utc};
use serde_json::Value;
use std::{collections::BTreeMap, time::Duration};

pub struct OpenSanctions {
    pub licensed: bool,
    pub api_key: Option<String>,
}
impl OpenSanctions {
    pub fn from_environment() -> Self {
        Self {
            licensed: std::env::var(crate::setting_name!("OPENSANCTIONS_LICENSE")).as_deref()
                == Ok("commercial"),
            api_key: std::env::var(crate::setting_name!("OPENSANCTIONS_API_KEY"))
                .ok()
                .filter(|v| !v.trim().is_empty()),
        }
    }
}
impl Connector for OpenSanctions {
    fn source_id(&self) -> &'static str {
        "opensanctions"
    }
    fn terms_url(&self) -> &'static str {
        "https://www.opensanctions.org/licensing/"
    }
    fn plan(&self, query: &SourceQuery) -> Result<FetchPlan, ConnectorError> {
        if !self.licensed {
            return Err(ConnectorError::Configuration("OpenSanctions commercial data license is not configured; screening was not performed".into()));
        }
        let key = self.api_key.as_ref().ok_or_else(|| {
            ConnectorError::Configuration(
                concat!(crate::setting_name!("OPENSANCTIONS_API_KEY"), " is missing").into(),
            )
        })?;
        let id = query.entity.as_deref().unwrap_or("");
        if id.is_empty()
            || id.len() > 100
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            return Err(ConnectorError::Query(
                "Use a canonical OpenSanctions entity identifier".into(),
            ));
        }
        let mut plan = connector::plan(
            &format!("https://api.opensanctions.org/entities/{id}"),
            query,
            Duration::from_secs(86400),
        )?;
        plan.headers
            .push(("Authorization", format!("ApiKey {key}")));
        Ok(plan)
    }
    fn normalise(
        &self,
        raw: &RawPayload,
        fetched_at: DateTime<Utc>,
    ) -> Result<Vec<FactClaim>, ConnectorError> {
        let entity: Value = serde_json::from_slice(&raw.bytes)
            .map_err(|e| ConnectorError::ShapeDrift(e.to_string()))?;
        let id = entity["id"]
            .as_str()
            .ok_or_else(|| ConnectorError::ShapeDrift("missing entity identifier".into()))?;
        let seen = entity["last_seen"]
            .as_str()
            .ok_or_else(|| ConnectorError::ShapeDrift("missing last_seen".into()))?;
        let as_of = connector::date(seen).or_else(|_| {
            chrono::NaiveDateTime::parse_from_str(seen, "%Y-%m-%dT%H:%M:%S%.f")
                .map(|date| date.and_utc())
                .map_err(|e| ConnectorError::ShapeDrift(e.to_string()))
        })?;
        let name = entity
            .pointer("/properties/name/0")
            .and_then(Value::as_str)
            .ok_or_else(|| ConnectorError::ShapeDrift("missing entity name".into()))?;
        let sanctions=entity.pointer("/properties/sanctions").and_then(Value::as_array).ok_or_else(||ConnectorError::Unavailable("No sanctions records returned. This does not establish a negative screening result.".into()))?;
        let mut claims = Vec::new();
        for sanction in sanctions {
            let sanction_id = sanction["id"].as_str().ok_or_else(|| {
                ConnectorError::ShapeDrift("sanction is not a nested record".into())
            })?;
            if sanction["schema"].as_str() != Some("Sanction") {
                return Err(ConnectorError::ShapeDrift(
                    "unexpected sanctions schema".into(),
                ));
            }
            let program = sanction
                .pointer("/properties/program")
                .and_then(Value::as_array)
                .map(|programs| {
                    programs
                        .iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join("; ")
                })
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "Designation (program not supplied)".into());
            let extra = BTreeMap::from([
                ("entity_name".into(), name.into()),
                ("sanction".into(), sanction.to_string()),
                ("datasets".into(), entity["datasets"].to_string()),
                ("referents".into(), entity["referents"].to_string()),
                ("entity_record".into(), entity.to_string()),
            ]);
            claims.push(connector::claim(
                "opensanctions",
                format!("SANCTIONS:{id}"),
                "sanctions.designation",
                as_of.format("%Y-%m-%d").to_string(),
                program,
                "N/A".into(),
                None,
                sanction_id.into(),
                as_of,
                fetched_at,
                raw,
                extra,
            ));
        }
        if claims.is_empty() {
            return Err(ConnectorError::Unavailable(
                "No designation records; screening completeness is unknown".into(),
            ));
        }
        Ok(claims)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn synthetic_nested_designation_replays_and_rejects_shape_drift() {
        let connector = OpenSanctions {
            licensed: false,
            api_key: None,
        };
        let payload = serde_json::json!({"id":"synthetic-company","last_seen":"2026-09-09T00:00:00Z","datasets":["synthetic-fixture"],"referents":["synthetic-origin"],"properties":{"name":["Synthetic test company"],"sanctions":[{"id":"synthetic-designation","schema":"Sanction","properties":{"program":["Synthetic program"],"authority":["Synthetic authority"]}}]}});
        let raw = connector::fixture(
            &serde_json::to_vec(&payload).unwrap(),
            "https://api.opensanctions.org/entities/synthetic-company",
        );
        let claims = connector.normalise(&raw, raw.fetched_at).unwrap();
        assert_eq!(claims, connector.normalise(&raw, raw.fetched_at).unwrap());
        assert_eq!(
            claims[0].authority,
            crate::contracts::AuthorityTier::Secondary
        );
        assert_eq!(
            claims[0].citation.backend_record_id,
            "synthetic-designation"
        );
        assert!(claims[0].extra["sanction"].contains("Synthetic authority"));
        let mut drift = payload.clone();
        drift["properties"]["sanctions"] = serde_json::json!(["synthetic-designation"]);
        let raw = connector::fixture(&serde_json::to_vec(&drift).unwrap(), &raw.url);
        assert!(matches!(
            connector.normalise(&raw, raw.fetched_at),
            Err(ConnectorError::ShapeDrift(_))
        ));
        drift["properties"]["sanctions"] = serde_json::json!([]);
        let raw = connector::fixture(&serde_json::to_vec(&drift).unwrap(), &raw.url);
        assert!(matches!(
            connector.normalise(&raw, raw.fetched_at),
            Err(ConnectorError::Unavailable(_))
        ));
    }
    #[test]
    fn commercial_gate_precedes_any_network_plan() {
        let connector = OpenSanctions {
            licensed: false,
            api_key: Some("not-a-real-key".into()),
        };
        assert!(matches!(
            connector.plan(&SourceQuery {
                start_date: None,
                end_date: None,
                entity: Some("Q1".into()),
                force_refresh: false,
                offline: false
            }),
            Err(ConnectorError::Configuration(_))
        ));
    }
}
