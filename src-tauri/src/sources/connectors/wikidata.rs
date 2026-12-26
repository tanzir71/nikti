//! Wikidata Action API identity search. Only official wikidata.org hosts are
//! allowed and the response is stored verbatim before identity projection.
use super::super::connector::{
    self, Connector, ConnectorError, FetchPlan, RawPayload, SourceQuery,
};
use crate::contracts::FactClaim;
use chrono::{DateTime, Utc};
use serde_json::Value;
use std::{collections::BTreeMap, time::Duration};
use url::Url;

pub struct Wikidata;

impl Connector for Wikidata {
    fn source_id(&self) -> &'static str {
        "wikidata"
    }
    fn terms_url(&self) -> &'static str {
        "https://www.wikidata.org/wiki/Wikidata:Copyright"
    }
    fn plan(&self, query: &SourceQuery) -> Result<FetchPlan, ConnectorError> {
        let entity = query
            .entity
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| ConnectorError::Query("Wikidata search needs an entity name".into()))?;
        if entity.chars().count() > 160 {
            return Err(ConnectorError::Query(
                "Wikidata entity name is too long".into(),
            ));
        }
        let mut url =
            Url::parse("https://www.wikidata.org/w/api.php").expect("static Wikidata URL");
        url.query_pairs_mut()
            .append_pair("action", "wbsearchentities")
            .append_pair("search", entity)
            .append_pair("language", "en")
            .append_pair("uselang", "en")
            .append_pair("limit", "10")
            .append_pair("format", "json");
        connector::plan(url.as_str(), query, Duration::from_secs(7 * 24 * 60 * 60))
    }
    fn normalise(
        &self,
        raw: &RawPayload,
        fetched_at: DateTime<Utc>,
    ) -> Result<Vec<FactClaim>, ConnectorError> {
        let root: Value = serde_json::from_slice(&raw.bytes)
            .map_err(|error| ConnectorError::ShapeDrift(error.to_string()))?;
        let rows = root
            .get("search")
            .and_then(Value::as_array)
            .ok_or_else(|| ConnectorError::ShapeDrift("Wikidata search array missing".into()))?;
        let mut claims = Vec::new();
        for (index, row) in rows.iter().enumerate() {
            let qid = row
                .get("id")
                .and_then(Value::as_str)
                .ok_or_else(|| ConnectorError::ShapeDrift("Wikidata id missing".into()))?;
            if !qid.strip_prefix('Q').is_some_and(|digits| {
                !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())
            }) {
                return Err(ConnectorError::ShapeDrift("invalid Wikidata QID".into()));
            }
            let label = row.get("label").and_then(Value::as_str).unwrap_or(qid);
            let mut aliases = row
                .get("aliases")
                .and_then(Value::as_array)
                .map(|values| {
                    values
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            if !aliases.iter().any(|alias| alias == label) {
                aliases.push(label.to_owned());
            }
            let extra = BTreeMap::from([
                ("entity_name".into(), label.into()),
                (
                    "description".into(),
                    row.get("description")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .into(),
                ),
                (
                    "aliases".into(),
                    serde_json::to_string(&aliases).expect("aliases serialize"),
                ),
                ("licence".into(), "CC0".into()),
                ("attribution".into(), "Wikidata contributors".into()),
                ("locator".into(), format!("/search/{index}")),
            ]);
            claims.push(connector::claim(
                "wikidata",
                format!("WIKIDATA:{qid}"),
                "entity.wikidata",
                fetched_at.date_naive().to_string(),
                qid.into(),
                "N/A".into(),
                None,
                format!("/search/{index}/id"),
                fetched_at,
                fetched_at,
                raw,
                extra.clone(),
            ));
            claims.push(connector::claim(
                "wikidata",
                format!("WIKIDATA:{qid}"),
                "entity.legal_name",
                fetched_at.date_naive().to_string(),
                label.into(),
                "N/A".into(),
                None,
                format!("/search/{index}/label"),
                fetched_at,
                fetched_at,
                raw,
                extra,
            ));
        }
        Ok(claims)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transforms_identity_fixture() {
        let raw = connector::fixture(
            include_bytes!("../../../fixtures/opendata/wikidata/search.json"),
            "https://www.wikidata.org/fixture",
        );
        let claims = Wikidata.normalise(&raw, raw.fetched_at).unwrap();
        assert_eq!(claims[0].value, "Q11411");
        assert!(claims[1].extra["aliases"].contains("Saudi Aramco"));
    }
}
