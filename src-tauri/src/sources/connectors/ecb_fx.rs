//! Endpoint confirmed 2026-09-09: https://www.ecb.europa.eu/stats/eurofxref/eurofxref-daily.xml
//! Terms: https://www.ecb.europa.eu/services/using-our-site/disclaimer/html/index.en.html
//! Attribution required; derived rates must be labelled modified. Data is freely available from ECB.
//! Mapping reference: OpenBB/providers/ecb/openbb_ecb/models/currency_reference_rates.py.
//! The feed is quote currency units per EUR, not EUR per unit of quote currency.
use super::super::connector::{
    self, Connector, ConnectorError, FetchPlan, RawPayload, SourceQuery,
};
use crate::contracts::FactClaim;
use chrono::{DateTime, Utc};
use quick_xml::{Reader, events::Event};
use rust_decimal::Decimal;
use std::{
    collections::{BTreeMap, BTreeSet},
    str::FromStr,
    time::Duration,
};

pub const URL: &str = "https://www.ecb.europa.eu/stats/eurofxref/eurofxref-daily.xml";
pub struct EcbFx;
impl Connector for EcbFx {
    fn source_id(&self) -> &'static str {
        "ecb_fx"
    }
    fn terms_url(&self) -> &'static str {
        "https://www.ecb.europa.eu/services/using-our-site/disclaimer/html/index.en.html"
    }
    fn plan(&self, query: &SourceQuery) -> Result<FetchPlan, ConnectorError> {
        if query.start_date.is_some() || query.end_date.is_some() {
            return super::super::ecb_history::plan(query);
        }
        connector::plan(URL, query, Duration::from_secs(3600))
    }
    fn normalise(
        &self,
        raw: &RawPayload,
        fetched_at: DateTime<Utc>,
    ) -> Result<Vec<FactClaim>, ConnectorError> {
        if raw.url.starts_with(super::super::ecb_history::API) {
            return super::super::ecb_history::normalise(raw, fetched_at);
        }
        let mut reader = Reader::from_reader(raw.bytes.as_slice());
        let mut day = None;
        let mut rates = Vec::new();
        let mut seen = BTreeSet::new();
        loop {
            match reader
                .read_event()
                .map_err(|e| ConnectorError::ShapeDrift(e.to_string()))?
            {
                Event::Start(element) | Event::Empty(element)
                    if element.local_name().as_ref() == b"Cube" =>
                {
                    let mut attrs = BTreeMap::new();
                    for attr in element.attributes() {
                        let attr = attr.map_err(|e| ConnectorError::ShapeDrift(e.to_string()))?;
                        let key = String::from_utf8(attr.key.as_ref().to_vec())
                            .map_err(|e| ConnectorError::ShapeDrift(e.to_string()))?;
                        let value = attr
                            .decoded_and_normalized_value(
                                quick_xml::XmlVersion::Implicit1_0,
                                reader.decoder(),
                            )
                            .map_err(|e| ConnectorError::ShapeDrift(e.to_string()))?
                            .into_owned();
                        attrs.insert(key, value);
                    }
                    if let Some(value) = attrs.get("time") {
                        if day.is_some() {
                            return Err(ConnectorError::ShapeDrift(
                                "multiple observation dates in daily feed".into(),
                            ));
                        }
                        day = Some(connector::date(value)?);
                    }
                    if attrs.contains_key("currency") || attrs.contains_key("rate") {
                        let currency = attrs
                            .get("currency")
                            .filter(|v| v.len() == 3 && v.bytes().all(|b| b.is_ascii_uppercase()))
                            .ok_or_else(|| {
                                ConnectorError::ShapeDrift("missing ISO currency".into())
                            })?;
                        let rate = attrs
                            .get("rate")
                            .ok_or_else(|| ConnectorError::ShapeDrift("missing rate".into()))?;
                        if Decimal::from_str(rate)
                            .ok()
                            .filter(|v| *v > Decimal::ZERO)
                            .is_none()
                            || !seen.insert(currency.clone())
                        {
                            return Err(ConnectorError::ShapeDrift(
                                "invalid or duplicate currency rate".into(),
                            ));
                        }
                        rates.push((currency.clone(), rate.clone(), attrs));
                    }
                }
                Event::DocType(_) => {
                    return Err(ConnectorError::ShapeDrift(
                        "DTD is not permitted in the ECB feed".into(),
                    ));
                }
                Event::Eof => break,
                _ => {}
            }
        }
        let day =
            day.ok_or_else(|| ConnectorError::ShapeDrift("missing observation date".into()))?;
        if rates.is_empty() {
            return Err(ConnectorError::ShapeDrift("no exchange rates".into()));
        }
        let period = day.format("%Y-%m-%d").to_string();
        Ok(rates
            .into_iter()
            .map(|(currency, rate, mut extra)| {
                extra.insert("base_currency".into(), "EUR".into());
                extra.insert(
                    "attribution".into(),
                    "European Central Bank; reference data freely available from ECB".into(),
                );
                connector::claim(
                    "ecb_fx",
                    format!("FX:EUR/{currency}"),
                    "fx.reference_rate",
                    period.clone(),
                    rate,
                    currency.clone(),
                    Some(format!("{currency}/EUR")),
                    format!("{period}:{currency}"),
                    day,
                    fetched_at,
                    raw,
                    extra,
                )
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recorded_feed_preserves_rate_strings_and_citations() {
        let raw = connector::fixture(
            include_bytes!("../../../fixtures/public/ecb-daily.xml"),
            URL,
        );
        let rates = EcbFx.normalise(&raw, raw.fetched_at).unwrap();
        assert!(rates.len() > 20);
        let gbp = rates.iter().find(|r| r.currency == "GBP").unwrap();
        assert_eq!(gbp.value, "0.85740");
        assert_eq!(gbp.period, "2026-09-08");
        assert_eq!(gbp.unit.as_deref(), Some("GBP/EUR"));
        assert_eq!(rates, EcbFx.normalise(&raw, raw.fetched_at).unwrap());
        assert!(rates.iter().all(|r| !r.citation.document_id.is_empty()));
    }
    #[test]
    fn changed_rate_type_or_empty_feed_never_succeeds() {
        for xml in [
            b"<Cube time='2026-09-08'><Cube currency='USD' rate='unknown'/></Cube>".as_slice(),
            b"<html>Access denied</html>",
        ] {
            assert!(matches!(
                EcbFx.normalise(&connector::fixture(xml, URL), Utc::now()),
                Err(ConnectorError::ShapeDrift(_))
            ));
        }
    }
}
