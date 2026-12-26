use crate::coverage::{
    CatalogueDataset, CatalogueResource, CoverageLevel, DatasetAccess, LicenceClass, catalogue,
    register,
};
use serde_json::Value;

fn text<'a>(object: &'a Value, key: &str) -> Option<&'a str> {
    object
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

pub fn parse(body: &[u8], observed_at: &str) -> Result<Vec<CatalogueDataset>, String> {
    let response: Value = serde_json::from_slice(body)
        .map_err(|error| format!("invalid DataSaudi cubes response: {error}"))?;
    let cubes = response
        .get("cubes")
        .and_then(Value::as_array)
        .filter(|cubes| !cubes.is_empty())
        .ok_or("DataSaudi cubes response was empty")?;
    cubes
        .iter()
        .map(|cube| {
            let name = text(cube, "name").ok_or("DataSaudi cube is missing its name")?;
            let annotations = &cube["annotations"];
            let publisher_en = text(annotations, "source_name").map(str::to_owned);
            let publisher_ar = text(annotations, "source_name_ar").map(str::to_owned);
            let publisher_id = publisher_en
                .as_deref()
                .and_then(register::publisher_id)
                .or_else(|| publisher_ar.as_deref().and_then(register::publisher_id))
                .map(str::to_owned);
            let dimensions = cube["dimensions"].as_array().cloned().unwrap_or_default();
            let required = text(annotations, "required_dimensions").unwrap_or_default();
            let frequency = dimensions
                .iter()
                .filter(|dimension| {
                    text(dimension, "type") == Some("time")
                        || text(dimension, "name").is_some_and(|name| required.contains(name))
                })
                .flat_map(|dimension| dimension["hierarchies"].as_array().into_iter().flatten())
                .flat_map(|hierarchy| hierarchy["levels"].as_array().into_iter().flatten())
                .find_map(|level| text(level, "time_scale").or_else(|| text(level, "name")))
                .unwrap_or("unknown");
            let query = download_query(cube, name)?;
            let mut resources = Vec::new();
            if let Some(url) = &query {
                resources.push(CatalogueResource {
                    id: name.into(),
                    name: "DataSaudi preview download".into(),
                    format: "json".into(),
                    url: url.to_string(),
                    size: None,
                    tabular: true,
                });
            }
            resources.push(CatalogueResource {
                id: "publisher".into(),
                name: "Official publisher".into(),
                format: "page".into(),
                url: text(annotations, "source_link")
                    .unwrap_or("https://datasaudi.sa/en")
                    .into(),
                size: None,
                tabular: false,
            });
            let limit = query.as_ref().and_then(|url| {
                url.query_pairs()
                    .find(|(key, _)| key == "limit")
                    .map(|(_, value)| value.into_owned())
            });
            Ok(CatalogueDataset {
                dataset_id: format!("datasaudi:{name}"),
                source_id: "datasaudi".into(),
                native_id: name.into(),
                publisher_id,
                publisher_name_en: publisher_en,
                publisher_name_ar: publisher_ar,
                title_en: text(annotations, "table_en")
                    .or_else(|| text(cube, "caption"))
                    .map(str::to_owned),
                title_ar: text(annotations, "table_ar").map(str::to_owned),
                description_en: limit.map(|limit| {
                    format!(
                        "Download contains up to {limit} rows, a subset of the official dataset."
                    )
                }),
                description_ar: None,
                categories: [
                    text(annotations, "topic_en"),
                    text(annotations, "subtopic_en"),
                ]
                .into_iter()
                .flatten()
                .map(str::to_owned)
                .collect(),
                tags: [
                    text(annotations, "topic_ar"),
                    text(annotations, "subtopic_ar"),
                ]
                .into_iter()
                .flatten()
                .map(str::to_owned)
                .chain(cube.get("measures").filter(|m|m.is_array()).map(|m|format!("measure_metadata:{m}")))
                .collect(),
                frequency: catalogue::normalise_frequency(frequency).into(),
                time_coverage: None,
                updated_at: None,
                resources,
                licence: None,
                licence_class: LicenceClass::Unknown,
                access: if query.is_some() {
                    DatasetAccess::Api
                } else {
                    DatasetAccess::Page
                },
                level: CoverageLevel::L1,
                first_seen_at: observed_at.into(),
                last_seen_at: observed_at.into(),
                removed_at: None,
            })
        })
        .collect()
}

fn download_query(cube: &Value, name: &str) -> Result<Option<url::Url>, String> {
    let manifest = crate::opendata::packs::manifest::datasaudi()?;
    if let Some(query) = manifest.queries.iter().find(|query| query.cube == name) {
        return crate::opendata::connectors::saudi::datasaudi::query_url(&manifest, query)
            .map(Some);
    }
    let measures = cube["measures"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|measure| text(measure, "name"))
        .collect::<Vec<_>>();
    if measures.is_empty() {
        return Ok(None);
    }
    let mut drilldowns = Vec::new();
    let mut covered_dimensions = std::collections::BTreeSet::new();
    let mut period = None;
    for dimension in cube["dimensions"].as_array().into_iter().flatten() {
        let hierarchies = dimension["hierarchies"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let hierarchy = hierarchies
            .iter()
            .find(|hierarchy| text(hierarchy, "name") == text(dimension, "default_hierarchy"))
            .or_else(|| hierarchies.first());
        let level = hierarchy
            .and_then(|hierarchy| hierarchy["levels"].as_array())
            .and_then(|levels| levels.last())
            .and_then(|level| text(level, "name"));
        if let Some(level) = level {
            if let Some(name)=text(dimension,"name") { covered_dimensions.insert(name.to_owned()); }
            if text(dimension, "type") == Some("time") {
                period = Some(level.to_owned());
            }
            drilldowns.push(level.to_owned());
        }
    }
    for required in text(&cube["annotations"], "required_dimensions")
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        // required_dimensions names a dimension (e.g. "Year Month"), not
        // necessarily a published level ("Month"). Its default leaf is above.
        if !covered_dimensions.contains(required) && !drilldowns.iter().any(|value| value == required) {
            let published=cube["dimensions"].as_array().into_iter().flatten()
                .flat_map(|d|d["hierarchies"].as_array().into_iter().flatten())
                .flat_map(|h|h["levels"].as_array().into_iter().flatten())
                .any(|level|text(level,"name")==Some(required));
            if !published { return Ok(None); }
            drilldowns.push(required.into());
        }
    }
    if drilldowns.is_empty() {
        return Ok(None);
    }
    let mut url = url::Url::parse("https://api.datasaudi.sa/tesseract/data.jsonrecords")
        .map_err(|error| error.to_string())?;
    {
        let mut pairs = url.query_pairs_mut();
        pairs
            .append_pair("cube", name)
            .append_pair("measures", &measures.join(","))
            .append_pair("drilldowns", &drilldowns.join(","))
            .append_pair("limit", "1000")
            .append_pair("locale", "en");
        if let Some(period) = period {
            pairs.append_pair("sort", &format!("{period}.desc"));
        }
    }
    Ok(Some(url))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nullable_live_metadata_produces_valid_queries() {
        let body=br#"{"cubes":[{"name":"wages","caption":null,"annotations":{"table_en":"Wages","source_name":"Ministry of Health","table_ar":null,"required_dimensions":"Quarter"},"measures":[{"name":"Wage"}],"dimensions":[{"name":"Date","type":"time","default_hierarchy":"Date","hierarchies":[{"name":"Date","levels":[{"name":"Quarter","time_scale":"quarter"}]}]},{"name":"Sex","type":"standard","hierarchies":[{"name":"Sex","levels":[{"name":"Sex","time_scale":null}]}]}]}]}"#;
        let rows = parse(body, "2026-10-05").unwrap();
        assert_eq!(rows[0].frequency, "quarterly");
        let url = url::Url::parse(&rows[0].resources[0].url).unwrap();
        let pairs = url
            .query_pairs()
            .collect::<std::collections::BTreeMap<_, _>>();
        assert_eq!(pairs["measures"], "Wage");
        assert_eq!(pairs["drilldowns"], "Quarter,Sex");
        assert_eq!(pairs["limit"], "1000");
    }
    #[test]
    fn curated_cpi_uses_measure_and_dimensions() {
        let rows = parse(
            br#"{"cubes":[{"name":"gastat_inflation","annotations":null}]}"#,
            "2026-10-05",
        )
        .unwrap();
        assert!(rows[0].resources[0].url.contains("measures="));
        assert!(rows[0].resources[0].url.contains("drilldowns="));
    }
    #[test]
    fn required_dimension_alias_is_not_sent_as_an_unpublished_level() {
        let body=br#"{"cubes":[{"name":"building_permits","annotations":{"required_dimensions":"Year Month"},"measures":[{"name":"Number of Building Permits"}],"dimensions":[{"name":"Year Month","type":"time","default_hierarchy":"Date","hierarchies":[{"name":"Date","levels":[{"name":"Year"},{"name":"Month"}]}]}]}]}"#;
        let rows=parse(body,"2026-10-06").unwrap();
        let url=url::Url::parse(&rows[0].resources[0].url).unwrap();
        assert_eq!(url.query_pairs().find(|(k,_)|k=="drilldowns").unwrap().1,"Month");
    }
}
