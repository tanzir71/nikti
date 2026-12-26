use super::super::connector::{
    self, Connector, ConnectorError, FetchPlan, RawPayload, SourceQuery,
};
use super::sanctions_common;
use crate::contracts::FactClaim;
use chrono::{DateTime, Utc};
use std::{collections::BTreeMap, time::Duration};

pub struct Ofac;
pub const URL: &str =
    "https://sanctionslistservice.ofac.treas.gov/api/PublicationPreview/exports/SDN.XML";

impl Connector for Ofac {
    fn source_id(&self) -> &'static str {
        "ofac"
    }
    fn terms_url(&self) -> &'static str {
        "https://ofac.treasury.gov/sanctions-list-service"
    }
    fn plan(&self, query: &SourceQuery) -> Result<FetchPlan, ConnectorError> {
        connector::plan(URL, query, Duration::from_secs(24 * 60 * 60))
    }
    fn normalise(
        &self,
        raw: &RawPayload,
        fetched_at: DateTime<Utc>,
    ) -> Result<Vec<FactClaim>, ConnectorError> {
        sanctions_common::records(&raw.bytes, &["sdnEntry"])?
            .into_iter()
            .enumerate()
            .map(|(index, row)| {
                let id = row
                    .first(&["uid"])
                    .ok_or_else(|| ConnectorError::ShapeDrift("OFAC uid missing".into()))?;
                let name = [row.first(&["firstName"]), row.first(&["lastName"])]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join(" ");
                if name.is_empty() {
                    return Err(ConnectorError::ShapeDrift("OFAC name missing".into()));
                }
                let aliases = row.all(&["akaName", "aka", "originalScriptName"]);
                let programs = row.all(&["program"]);
                Ok(connector::claim(
                    "ofac",
                    format!("OFAC:{id}"),
                    "sanctions.designation",
                    fetched_at.date_naive().to_string(),
                    name,
                    "N/A".into(),
                    None,
                    format!("/sdnEntry/{index}"),
                    fetched_at,
                    fetched_at,
                    raw,
                    BTreeMap::from([
                        (
                            "aliases".into(),
                            serde_json::to_string(&aliases).expect("aliases serialize"),
                        ),
                        (
                            "programs".into(),
                            serde_json::to_string(&programs).expect("programs serialize"),
                        ),
                        (
                            "designation_type".into(),
                            row.first(&["sdnType"]).unwrap_or("unknown").into(),
                        ),
                        ("licence".into(), "U.S. government public data".into()),
                        (
                            "attribution".into(),
                            "U.S. Treasury Office of Foreign Assets Control".into(),
                        ),
                        ("review_required".into(), "true".into()),
                    ]),
                ))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transforms_fixture() {
        let raw = connector::fixture(
            include_bytes!("../../../fixtures/opendata/ofac/sdn.xml"),
            URL,
        );
        let claims = Ofac.normalise(&raw, raw.fetched_at).unwrap();
        assert_eq!(claims[0].value, "ACME TRADING LLC");
        assert_eq!(claims[0].extra["review_required"], "true");
    }
}
