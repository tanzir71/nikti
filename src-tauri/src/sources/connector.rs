use crate::contracts::{AuthorityTier, BBox, Basis, Citation, FactClaim, ProvenanceClass};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, time::Duration};
use ts_rs::TS;
use url::Url;

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct SourceQuery {
    pub entity: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub start_date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub end_date: Option<String>,
    #[serde(default)]
    pub force_refresh: bool,
    #[serde(default)]
    pub offline: bool,
}

#[derive(Debug, Clone)]
pub struct FetchPlan {
    pub url: Url,
    pub headers: Vec<(&'static str, String)>,
    pub cache_key: String,
    pub max_age: Duration,
    pub force_refresh: bool,
    pub offline: bool,
}

#[derive(Debug, Clone)]
pub struct RawPayload {
    pub bytes: Vec<u8>,
    pub url: String,
    pub content_hash: String,
    pub etag: Option<String>,
    pub content_type: String,
    pub fetched_at: DateTime<Utc>,
    pub cache_hit: bool,
    pub warning: Option<String>,
}

#[derive(Debug, Clone, thiserror::Error)]
pub enum ConnectorError {
    #[error("Invalid source query: {0}")]
    Query(String),
    #[error("Source configuration missing: {0}")]
    Configuration(String),
    #[error("Source shape changed: {0}")]
    ShapeDrift(String),
    #[error("Source unavailable: {0}")]
    Unavailable(String),
    #[error("Reference storage unavailable: {0}")]
    Storage(String),
    #[error("Source sync cancelled")]
    Cancelled,
}

pub trait Connector: Send + Sync {
    fn source_id(&self) -> &'static str;
    fn authority(&self) -> AuthorityTier {
        super::SourceRegistry
            .get(self.source_id())
            .expect("registered connector")
            .authority
    }
    fn produces(&self) -> &[&'static str] {
        super::SourceRegistry
            .get(self.source_id())
            .expect("registered connector")
            .models
    }
    fn requires_credentials(&self) -> &[&'static str] {
        super::SourceRegistry
            .get(self.source_id())
            .expect("registered connector")
            .credentials
    }
    fn terms_url(&self) -> &'static str;
    fn minimum_interval(&self) -> Duration {
        Duration::from_millis(1000)
    }
    fn plan(&self, query: &SourceQuery) -> Result<FetchPlan, ConnectorError>;
    fn normalise(
        &self,
        raw: &RawPayload,
        fetched_at: DateTime<Utc>,
    ) -> Result<Vec<FactClaim>, ConnectorError>;
}

pub fn plan(
    url: &str,
    query: &SourceQuery,
    max_age: Duration,
) -> Result<FetchPlan, ConnectorError> {
    Ok(FetchPlan {
        url: Url::parse(url).map_err(|e| ConnectorError::Query(e.to_string()))?,
        headers: vec![],
        cache_key: url.into(),
        max_age,
        force_refresh: query.force_refresh,
        offline: query.offline,
    })
}

pub fn date(value: &str) -> Result<DateTime<Utc>, ConnectorError> {
    if let Ok(date) = DateTime::parse_from_rfc3339(value) {
        return Ok(date.with_timezone(&Utc));
    }
    chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d")
        .ok()
        .and_then(|date| date.and_hms_opt(0, 0, 0))
        .map(|date| date.and_utc())
        .ok_or_else(|| ConnectorError::ShapeDrift(format!("invalid record date {value}")))
}

#[allow(clippy::too_many_arguments)]
pub fn claim(
    source: &str,
    entity: String,
    model: &str,
    period: String,
    value: String,
    currency: String,
    unit: Option<String>,
    record_id: String,
    record_as_of: DateTime<Utc>,
    fetched_at: DateTime<Utc>,
    raw: &RawPayload,
    mut extra: BTreeMap<String, String>,
) -> FactClaim {
    extra.insert("source_url".into(), raw.url.clone());
    let identity = format!("{source}|{entity}|{model}|{period}|{currency}|{record_id}");
    FactClaim {
        id: hex::encode(Sha256::digest(identity.as_bytes())),
        entity_id: entity,
        model_id: model.into(),
        period,
        basis: Basis::Consolidated,
        currency,
        restatement_index: 0,
        value,
        unit,
        scale: Some(0),
        source_id: source.into(),
        authority: super::SourceRegistry
            .get(source)
            .expect("registered source")
            .authority,
        provenance: ProvenanceClass::Sourced,
        citation: Citation {
            document_id: format!("{source}:{}", raw.content_hash),
            backend_record_id: record_id,
            page: 0,
            bbox: BBox {
                x1: 0.0,
                y1: 0.0,
                x2: 0.0,
                y2: 0.0,
            },
            record_as_of,
        },
        adapter_id: source.into(),
        adapter_version: "1".into(),
        fetched_at,
        record_as_of,
        extra,
    }
}

#[cfg(test)]
pub fn fixture(bytes: &[u8], url: &str) -> RawPayload {
    RawPayload {
        bytes: bytes.to_vec(),
        url: url.into(),
        content_hash: hex::encode(Sha256::digest(bytes)),
        etag: None,
        content_type: "application/octet-stream".into(),
        fetched_at: date("2026-09-09").unwrap(),
        cache_hit: false,
        warning: None,
    }
}
