//! API and CC0 terms confirmed 2026-09-09:
//! https://www.gleif.org/en/lei-data/gleif-api
//! https://www.gleif.org/en/meta/lei-data-terms-of-use
//! JSON:API includes carry parent/child identities and reporting exceptions.
//! Exceptions are preserved as gaps, never converted into a negative relationship.
use super::super::connector::{
    self, Connector, ConnectorError, FetchPlan, RawPayload, SourceQuery,
};
use crate::contracts::FactClaim;
use chrono::{DateTime, Utc};
use serde_json::Value;
use std::{collections::BTreeMap, time::Duration};
use url::Url;
pub struct Gleif;
pub(crate) const CHILD_PAGE_GAP: &str = "Direct-child relationships reflect this response's included records; completeness across related endpoint pages has not been verified";
pub fn valid_lei(lei: &str) -> bool {
    lei.len() == 20
        && lei
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}

pub fn name_plan(query: &SourceQuery, name: &str) -> Result<FetchPlan, ConnectorError> {
    let mut url = Url::parse("https://api.gleif.org/api/v1/lei-records").expect("static GLEIF URL");
    url.query_pairs_mut()
        .append_pair("filter[entity.legalName]", name)
        .append_pair("page[size]", "5");
    connector::plan(url.as_str(), query, Duration::from_secs(86400))
}

pub fn name_lei(
    raw: &RawPayload,
    requested_name: &str,
) -> Result<(String, String), ConnectorError> {
    let root: Value = serde_json::from_slice(&raw.bytes)
        .map_err(|error| ConnectorError::ShapeDrift(error.to_string()))?;
    let rows = root.get("data").and_then(Value::as_array).ok_or_else(|| {
        ConnectorError::ShapeDrift("GLEIF name lookup data must be an array".into())
    })?;
    let normalized = |value: &str| {
        value
            .to_lowercase()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let requested = normalized(requested_name);
    let exact = rows
        .iter()
        .filter(|row| {
            row.pointer("/attributes/entity/legalName/name")
                .and_then(Value::as_str)
                .is_some_and(|name| normalized(name) == requested)
        })
        .collect::<Vec<_>>();
    let selected = match exact.as_slice() {
        [row] => *row,
        [] if rows.len() == 1 => &rows[0],
        [] => {
            return Err(ConnectorError::Query(format!(
                "GLEIF found {} candidates for {requested_name}; confirm a legal name or LEI",
                rows.len()
            )));
        }
        _ => {
            return Err(ConnectorError::Query(format!(
                "GLEIF returned multiple exact matches for {requested_name}; confirm an LEI"
            )));
        }
    };
    let lei = required(selected, "/attributes/lei")?.to_uppercase();
    if !valid_lei(&lei) {
        return Err(ConnectorError::ShapeDrift(
            "invalid LEI in name lookup".into(),
        ));
    }
    let name = required(selected, "/attributes/entity/legalName/name")?.to_owned();
    Ok((lei, name))
}
pub(crate) fn required<'a>(value: &'a Value, path: &str) -> Result<&'a str, ConnectorError> {
    value
        .pointer(path)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| ConnectorError::ShapeDrift(format!("missing GLEIF field {path}")))
}
impl Connector for Gleif {
    fn source_id(&self) -> &'static str {
        "gleif"
    }
    fn terms_url(&self) -> &'static str {
        "https://www.gleif.org/en/meta/lei-data-terms-of-use"
    }
    fn plan(&self, query: &SourceQuery) -> Result<FetchPlan, ConnectorError> {
        let lei = query
            .entity
            .as_deref()
            .unwrap_or("")
            .trim_start_matches("LEI:")
            .to_uppercase();
        if !valid_lei(&lei) {
            return Err(ConnectorError::Query(
                "Use LEI: followed by a twenty-character LEI".into(),
            ));
        }
        connector::plan(
            &format!(
                "https://api.gleif.org/api/v1/lei-records/{lei}?include=direct-parent,ultimate-parent,direct-children"
            ),
            query,
            Duration::from_secs(86400),
        )
    }
    fn normalise(
        &self,
        raw: &RawPayload,
        fetched_at: DateTime<Utc>,
    ) -> Result<Vec<FactClaim>, ConnectorError> {
        let root: Value = serde_json::from_slice(&raw.bytes)
            .map_err(|e| ConnectorError::ShapeDrift(e.to_string()))?;
        let data = root
            .get("data")
            .ok_or_else(|| ConnectorError::ShapeDrift("missing data".into()))?;
        let lei = required(data, "/attributes/lei")?;
        if !valid_lei(lei) {
            return Err(ConnectorError::ShapeDrift("invalid LEI".into()));
        }
        let published = connector::date(required(&root, "/meta/goldenCopy/publishDate")?)?;
        let name = required(data, "/attributes/entity/legalName/name")?;
        let entity = format!("LEI:{lei}");
        let period = published.format("%Y-%m-%d").to_string();
        let mut extra = BTreeMap::from([
            ("entity_name".into(), name.into()),
            ("attributes".into(), data["attributes"].to_string()),
            ("relationships".into(), data["relationships"].to_string()),
        ]);
        let aliases: Vec<String> = data
            .pointer("/attributes/entity/otherNames")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|v| v.get("name").and_then(Value::as_str).map(str::to_owned))
            .collect();
        extra.insert(
            "aliases".into(),
            serde_json::to_string(&aliases).expect("strings serialize"),
        );
        let mut gaps = vec![CHILD_PAGE_GAP.to_string()];
        for relation in ["direct-parent", "ultimate-parent"] {
            if data
                .pointer(&format!("/relationships/{relation}/data/type"))
                .and_then(Value::as_str)
                == Some("reporting-exceptions")
            {
                let id = required(data, &format!("/relationships/{relation}/data/id"))?;
                let reason = root
                    .get("included")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .find(|v| v["id"].as_str() == Some(id))
                    .and_then(|v| v.pointer("/attributes/reason"))
                    .and_then(Value::as_str)
                    .unwrap_or("reason unavailable");
                gaps.push(format!("{relation}: {reason}"));
            }
        }
        if !gaps.is_empty() {
            extra.insert("coverage_gaps".into(), gaps.join("; "));
        }
        let mut claims = vec![
            connector::claim(
                "gleif",
                entity.clone(),
                "entity.lei",
                period.clone(),
                lei.into(),
                "N/A".into(),
                None,
                format!("{lei}:lei"),
                published,
                fetched_at,
                raw,
                extra.clone(),
            ),
            connector::claim(
                "gleif",
                entity.clone(),
                "entity.legal_name",
                period.clone(),
                name.into(),
                "N/A".into(),
                None,
                format!("{lei}:legal_name"),
                published,
                fetched_at,
                raw,
                extra.clone(),
            ),
        ];
        for relation in ["direct-parent", "ultimate-parent"] {
            let data = data
                .pointer(&format!("/relationships/{relation}/data"))
                .ok_or_else(|| {
                    ConnectorError::ShapeDrift(format!("missing included {relation}"))
                })?;
            if data["type"].as_str() == Some("lei-records") {
                let parent = required(data, "/id")?;
                if !valid_lei(parent) {
                    return Err(ConnectorError::ShapeDrift("invalid parent LEI".into()));
                }
                let mut attrs = extra.clone();
                attrs.insert("relationship_kind".into(), relation.into());
                let model = if relation == "ultimate-parent" {
                    "entity.ultimate_parent"
                } else {
                    "entity.parent"
                };
                claims.push(connector::claim(
                    "gleif",
                    entity.clone(),
                    model,
                    period.clone(),
                    format!("LEI:{parent}"),
                    "N/A".into(),
                    None,
                    format!("{lei}:{relation}"),
                    published,
                    fetched_at,
                    raw,
                    attrs,
                ));
            }
        }
        let children = data
            .pointer("/relationships/direct-children/data")
            .and_then(Value::as_array)
            .ok_or_else(|| ConnectorError::ShapeDrift("missing included direct children".into()))?;
        for child in children {
            let child = required(child, "/id")?;
            if !valid_lei(child) {
                return Err(ConnectorError::ShapeDrift("invalid child LEI".into()));
            }
            claims.push(connector::claim(
                "gleif",
                format!("LEI:{child}"),
                "entity.parent",
                period.clone(),
                entity.clone(),
                "N/A".into(),
                None,
                format!("{child}:direct-parent"),
                published,
                fetched_at,
                raw,
                BTreeMap::from([
                    ("relationship_kind".into(), "direct-parent".into()),
                    ("coverage_gaps".into(), gaps.join("; ")),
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
    fn recorded_entities_children_and_exceptions_are_distinct() {
        let raw = connector::fixture(
            include_bytes!("../../../fixtures/public/gleif-lei.json"),
            "https://api.gleif.org/api/v1/lei-records/HWUPKR0MPOU8FGXBT394",
        );
        let claims = Gleif.normalise(&raw, raw.fetched_at).unwrap();
        assert_eq!(claims[1].value, "Apple Inc.");
        assert!(claims[0].extra["coverage_gaps"].contains("NATURAL_PERSONS"));
        assert!(
            claims
                .iter()
                .any(|c| c.model_id == "entity.parent" && c.value == "LEI:HWUPKR0MPOU8FGXBT394")
        );
        assert!(!claims.iter().any(|c|c.entity_id=="LEI:HWUPKR0MPOU8FGXBT394"&&c.model_id=="entity.parent"));
        assert_eq!(claims, Gleif.normalise(&raw, raw.fetched_at).unwrap());
    }

    #[test]
    fn legal_name_lookup_requires_an_unambiguous_candidate() {
        let raw = connector::fixture(
            br#"{"data":[{"attributes":{"lei":"HWUPKR0MPOU8FGXBT394","entity":{"legalName":{"name":"Apple Inc."}}}}]}"#,
            "https://api.gleif.org/api/v1/lei-records?filter%5Bentity.legalName%5D=Apple+Inc.",
        );
        let (lei, name) = name_lei(&raw, "apple inc.").unwrap();
        assert_eq!(lei, "HWUPKR0MPOU8FGXBT394");
        assert_eq!(name, "Apple Inc.");
    }
}
