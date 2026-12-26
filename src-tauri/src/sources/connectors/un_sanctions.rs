use super::super::connector::{
    self, Connector, ConnectorError, FetchPlan, RawPayload, SourceQuery,
};
use super::sanctions_common;
use crate::contracts::FactClaim;
use chrono::{DateTime, Utc};
use std::{collections::BTreeMap, time::Duration};

pub struct UnSanctions;
pub const URL: &str = "https://scsanctions.un.org/resources/xml/en/consolidated.xml";

impl Connector for UnSanctions {
    fn source_id(&self) -> &'static str {
        "un_sanctions"
    }
    fn terms_url(&self) -> &'static str {
        "https://main.un.org/securitycouncil/en/content/un-sc-consolidated-list"
    }
    fn plan(&self, query: &SourceQuery) -> Result<FetchPlan, ConnectorError> {
        connector::plan(URL, query, Duration::from_secs(24 * 60 * 60))
    }
    fn normalise(
        &self,
        raw: &RawPayload,
        fetched_at: DateTime<Utc>,
    ) -> Result<Vec<FactClaim>, ConnectorError> {
        sanctions_common::records(&raw.bytes, &["INDIVIDUAL", "ENTITY"])?
            .into_iter()
            .enumerate()
            .map(|(index, row)| {
                let id = row.first(&["REFERENCE_NUMBER", "DATAID"]).ok_or_else(|| {
                    ConnectorError::ShapeDrift("UN sanctions reference missing".into())
                })?;
                let name = row
                    .all(&["FIRST_NAME", "SECOND_NAME", "THIRD_NAME", "FOURTH_NAME"])
                    .join(" ");
                if name.is_empty() {
                    return Err(ConnectorError::ShapeDrift(
                        "UN sanctions name missing".into(),
                    ));
                }
                let aliases = row.all(&["ALIAS_NAME", "NAME_ORIGINAL_SCRIPT"]);
                let listed = row
                    .first(&["LISTED_ON"])
                    .and_then(|value| connector::date(value).ok())
                    .unwrap_or(fetched_at);
                Ok(connector::claim(
                    "un_sanctions",
                    format!("UN:{id}"),
                    "sanctions.designation",
                    listed.date_naive().to_string(),
                    name,
                    "N/A".into(),
                    None,
                    format!("/record/{index}"),
                    listed,
                    fetched_at,
                    raw,
                    BTreeMap::from([
                        (
                            "aliases".into(),
                            serde_json::to_string(&aliases).expect("aliases serialize"),
                        ),
                        (
                            "list_type".into(),
                            row.first(&["UN_LIST_TYPE"])
                                .unwrap_or("UN consolidated list")
                                .into(),
                        ),
                        ("licence".into(), "United Nations terms of use".into()),
                        (
                            "attribution".into(),
                            "United Nations Security Council Consolidated List".into(),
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
            include_bytes!("../../../fixtures/opendata/un_sanctions/consolidated.xml"),
            URL,
        );
        let claims = UnSanctions.normalise(&raw, raw.fetched_at).unwrap();
        assert_eq!(claims[0].value, "EXAMPLE GROUP");
        assert!(claims[0].extra["aliases"].contains("مجموعة المثال"));
    }
}
