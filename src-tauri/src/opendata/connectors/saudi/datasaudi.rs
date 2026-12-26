use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use serde_json::value::RawValue;

use crate::opendata::packs::{
    ObservationInput, ParsedSource, SeriesInput,
    manifest::{DataSaudiManifest, DataSaudiQuerySpec},
    period,
};

#[derive(Debug, Deserialize, Default)]
struct Annotations {
    #[serde(default)]
    source_name: Option<String>,
    #[serde(default)]
    source_name_ar: Option<String>,
    #[serde(default)]
    source_link: Option<String>,
    #[serde(default)]
    table_en: Option<String>,
    #[serde(default)]
    table_ar: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Response {
    #[serde(default)]
    annotations: Option<Annotations>,
    #[serde(default)]
    data: Vec<BTreeMap<String, Box<RawValue>>>,
}

pub fn parse(
    body: &[u8],
    snapshot_sha256: &str,
    manifest: &DataSaudiManifest,
    query: &DataSaudiQuerySpec,
) -> Result<ParsedSource, String> {
    super::challenge::detect("application/json", body, false)
        .map(|challenge| {
            Err(format!(
                "DataSaudi returned a challenge page: {challenge:?}"
            ))
        })
        .unwrap_or(Ok(()))?;
    let response: Response = serde_json::from_slice(body)
        .map_err(|error| format!("invalid DataSaudi response for {}: {error}", query.cube))?;
    if response.data.is_empty() {
        return Err(format!("DataSaudi cube {} returned no rows", query.cube));
    }
    let annotations = response.annotations.unwrap_or_default();
    let publisher = annotations
        .source_name
        .as_deref()
        .and_then(nonempty)
        .unwrap_or("Official Saudi publisher");
    let publisher_ar = annotations
        .source_name_ar
        .as_deref()
        .and_then(nonempty)
        .map(str::to_owned);
    let publisher_link = annotations
        .source_link
        .as_deref()
        .and_then(nonempty)
        .map(str::to_owned);
    let mut series = BTreeMap::<String, SeriesInput>::new();
    let mut observations = Vec::new();
    let mut periods = BTreeSet::new();
    for (row_index, row) in response.data.iter().enumerate() {
        let source_period = raw_string(row.get(&query.period_column).ok_or_else(|| {
            format!(
                "DataSaudi cube {} is missing {}",
                query.cube, query.period_column
            )
        })?)?;
        let canonical_period = period::canonical(&source_period)
            .ok_or_else(|| format!("unsupported DataSaudi period {source_period:?}"))?;
        periods.insert(canonical_period.clone());
        let mut facet_ids = BTreeMap::new();
        let mut facets = BTreeMap::new();
        for facet in &query.facets {
            let id = raw_string(row.get(&facet.id_column).ok_or_else(|| {
                format!(
                    "DataSaudi cube {} is missing {}",
                    query.cube, facet.id_column
                )
            })?)?;
            let label = raw_string(row.get(&facet.label_column).ok_or_else(|| {
                format!(
                    "DataSaudi cube {} is missing {}",
                    query.cube, facet.label_column
                )
            })?)?;
            facet_ids.insert(facet.key.clone(), id);
            facets.insert(facet.key.clone(), label);
        }
        let facet_suffix = facet_ids
            .iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect::<Vec<_>>()
            .join(",");
        for measure in &query.measures {
            let Some(raw) = row.get(&measure.name) else {
                return Err(format!(
                    "DataSaudi cube {} is missing measure {}",
                    query.cube, measure.name
                ));
            };
            if raw.get() == "null" {
                continue;
            }
            let value = raw_number(raw)?;
            let series_id = if facet_suffix.is_empty() {
                format!("datasaudi:{}:{}", query.cube, measure.name)
            } else {
                format!("datasaudi:{}:{}:{facet_suffix}", query.cube, measure.name)
            };
            let facets_json = serde_json::to_string(&serde_json::json!({
                "members": facets,
                "member_ids": facet_ids,
                "table_en": annotations.table_en,
                "table_ar": annotations.table_ar,
            }))
            .map_err(|error| error.to_string())?;
            series
                .entry(series_id.clone())
                .or_insert_with(|| SeriesInput {
                    series_id: series_id.clone(),
                    source_id: manifest.id.clone(),
                    label_en: measure.label_en.clone(),
                    label_ar: Some(measure.label_ar.clone()),
                    freq: query.frequency.clone(),
                    value_kind: measure.value_kind.clone(),
                    unit: Some(measure.unit.clone()),
                    scale: measure.scale,
                    base_period: None,
                    display_precision: measure.display_precision,
                    publisher: publisher.into(),
                    publisher_ar: publisher_ar.clone(),
                    aggregator: Some("DataSaudi (Ministry of Economy and Planning)".into()),
                    publisher_link: publisher_link.clone(),
                    facets_json,
                    notes_json: "[]".into(),
                    cadence: manifest.cadence.clone(),
                    grace: manifest.grace.clone(),
                });
            observations.push(ObservationInput {
                series_id,
                period: canonical_period.clone(),
                value,
                snapshot_sha256: snapshot_sha256.into(),
                locator: format!("/data/{row_index}/{}", escape_pointer(&measure.name)),
            });
        }
    }
    Ok(ParsedSource {
        publisher_as_of: periods.into_iter().max(),
        series: series.into_values().collect(),
        observations,
    })
}

pub fn query_url(
    manifest: &DataSaudiManifest,
    query: &DataSaudiQuerySpec,
) -> Result<url::Url, String> {
    let mut url = url::Url::parse(&format!("{}data.jsonrecords", manifest.base_url))
        .map_err(|error| error.to_string())?;
    let measures = query
        .measures
        .iter()
        .map(|measure| measure.name.as_str())
        .collect::<Vec<_>>()
        .join(",");
    let drilldowns = query.drilldowns.join(",");
    {
        let mut pairs = url.query_pairs_mut();
        pairs.append_pair("cube", &query.cube);
        pairs.append_pair("drilldowns", &drilldowns);
        pairs.append_pair("measures", &measures);
        pairs.append_pair("sort", &format!("{}.desc", query.period_column));
        pairs.append_pair("limit", &query.limit.to_string());
        pairs.append_pair("locale", "en");
    }
    Ok(url)
}

fn raw_string(value: &RawValue) -> Result<String, String> {
    serde_json::from_str::<String>(value.get())
        .or_else(|_| {
            let raw = value.get();
            if raw == "null" || raw == "true" || raw == "false" {
                Err(serde_json::Error::io(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "not a scalar string",
                )))
            } else {
                Ok(raw.to_owned())
            }
        })
        .map_err(|error| error.to_string())
}

fn raw_number(value: &RawValue) -> Result<String, String> {
    let raw = value.get();
    if raw.starts_with('"') || matches!(raw, "null" | "true" | "false") {
        return Err(format!("expected exact JSON number, got {raw}"));
    }
    rust_decimal::Decimal::from_str_exact(raw)
        .map(|_| raw.to_owned())
        .map_err(|error| format!("invalid DataSaudi number {raw}: {error}"))
}

fn nonempty(value: &str) -> Option<&str> {
    (!value.trim().is_empty()).then_some(value.trim())
}

fn escape_pointer(value: &str) -> String {
    value.replace('~', "~0").replace('/', "~1")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::opendata::packs::manifest;

    #[test]
    fn preserves_float_literal_and_fraction_kind() {
        let manifest = manifest::datasaudi().unwrap();
        let inflation = manifest
            .queries
            .iter()
            .find(|query| query.cube == "gastat_inflation")
            .unwrap();
        let body = r#"{"annotations":{"source_name":"General Authority for Statistics (GASTAT)","source_name_ar":"الهيئة العامة للإحصاء","source_link":"https://stats.gov.sa","table_en":"CPI","table_ar":"التضخم"},"data":[{"Month ID":202608,"Month":"2026-08","Main Division ID":1,"Main Division":"General Index","Inflation":105.78236177288828,"Inflation rate":1.8166657998834435}]}"#.as_bytes();
        let parsed = parse(body, "hash", &manifest, inflation).unwrap();
        assert_eq!(parsed.observations.len(), 2);
        assert_eq!(
            parsed
                .observations
                .iter()
                .find(|point| point.series_id.contains("Inflation rate"))
                .unwrap()
                .value,
            "1.8166657998834435"
        );
        assert!(
            parsed
                .series
                .iter()
                .all(|series| series.series_id.ends_with("main_division=1"))
        );
    }

    #[test]
    fn gdp_growth_is_declared_as_fraction() {
        let manifest = manifest::datasaudi().unwrap();
        let query = manifest
            .queries
            .iter()
            .find(|query| query.cube == "gastat_gdp_by_main_activities_quarterly")
            .unwrap();
        let body = br#"{"annotations":{"source_name":"GASTAT"},"data":[{"Quarter ID":20262,"Quarter":"2026-Q2","Main Economic Activities ID":2,"Main Economic Activities":"Non-Oil Activities","Real GDP Growth Rate (YoY)":0.0085}]}"#;
        let parsed = parse(body, "hash", &manifest, query).unwrap();
        assert_eq!(parsed.series[0].value_kind, "fraction");
        assert_eq!(parsed.observations[0].value, "0.0085");
    }

    #[test]
    fn nullable_response_annotations_keep_exact_observations() {
        let manifest = manifest::datasaudi().unwrap();
        let query = manifest
            .queries
            .iter()
            .find(|query| query.cube == "gastat_inflation")
            .unwrap();
        for annotations in [
            "null",
            r#"{"source_name":null,"source_name_ar":null,"source_link":null,"table_en":null,"table_ar":null}"#,
        ] {
            let body = format!(
                r#"{{"annotations":{annotations},"data":[{{"Month ID":202608,"Month":"2026-08","Main Division ID":1,"Main Division":"General Index","Inflation":105.78236177288828,"Inflation rate":1.8166657998834435}}]}}"#
            );
            let parsed = parse(body.as_bytes(), "hash", &manifest, query).unwrap();
            assert_eq!(parsed.observations.len(), 2);
            assert_eq!(parsed.observations[1].value, "1.8166657998834435");
        }
    }
}
