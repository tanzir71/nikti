use serde_json::Value;

use crate::coverage::{
    CatalogueDataset, CatalogueResource, CoverageLevel, DatasetAccess, catalogue, register,
};

pub fn parse_page(
    body: &[u8],
    observed_at: &str,
    api_permitted: bool,
) -> Result<Vec<CatalogueDataset>, String> {
    let root: Value = serde_json::from_slice(body)
        .map_err(|error| format!("invalid KAPSARC catalogue response: {error}"))?;
    let results = root
        .get("results")
        .and_then(Value::as_array)
        .ok_or("KAPSARC response is missing results")?;
    results
        .iter()
        .filter(|record| is_saudi_related(record))
        .map(|record| record_from_value(record, observed_at, api_permitted))
        .collect()
}

fn record_from_value(
    record: &Value,
    observed_at: &str,
    api_permitted: bool,
) -> Result<CatalogueDataset, String> {
    let id = string(record, &["dataset_id"])
        .or_else(|| string(record, &["datasetid"]))
        .ok_or("KAPSARC dataset is missing dataset_id")?;
    let default = record
        .pointer("/metas/default")
        .or_else(|| record.get("metas"))
        .unwrap_or(record);
    let title = string(default, &["title"]);
    let publisher = string(default, &["publisher"]);
    let licence = string(default, &["license", "licence"]);
    let keywords = strings(default, &["keyword", "keywords"]);
    let themes = strings(default, &["theme", "themes"]);
    let base = format!("https://datasource.kapsarc.org/explore/dataset/{id}");
    let resources = if api_permitted {
        vec![
            CatalogueResource {
                id: "csv".into(),
                name: "CSV export".into(),
                format: "csv".into(),
                url: format!(
                    "https://datasource.kapsarc.org/api/explore/v2.1/catalog/datasets/{id}/exports/csv"
                ),
                size: None,
                tabular: true,
            },
            CatalogueResource {
                id: "records".into(),
                name: "Records API".into(),
                format: "json".into(),
                url: format!(
                    "https://datasource.kapsarc.org/api/explore/v2.1/catalog/datasets/{id}/records"
                ),
                size: None,
                tabular: true,
            },
        ]
    } else {
        vec![CatalogueResource {
            id: "official-page".into(),
            name: "Official dataset page".into(),
            format: "page".into(),
            url: base,
            size: None,
            tabular: true,
        }]
    };
    let publisher_id = publisher
        .as_deref()
        .and_then(register::publisher_id)
        .map(str::to_owned);
    Ok(CatalogueDataset {
        dataset_id: format!("kapsarc:{id}"),
        source_id: "kapsarc".into(),
        native_id: id,
        publisher_id,
        publisher_name_en: publisher,
        publisher_name_ar: None,
        title_en: title,
        title_ar: None,
        description_en: string(default, &["description"]),
        description_ar: None,
        categories: themes,
        tags: keywords,
        frequency: catalogue::normalise_frequency(
            string(default, &["frequency"])
                .as_deref()
                .unwrap_or_default(),
        )
        .into(),
        time_coverage: None,
        updated_at: string(default, &["modified", "modified_at"])
            .and_then(|date| date.get(..10).map(str::to_owned).or(Some(date))),
        resources,
        licence_class: catalogue::classify_licence(licence.as_deref()),
        licence,
        access: if api_permitted {
            DatasetAccess::Api
        } else {
            DatasetAccess::ImportOnly
        },
        level: CoverageLevel::L1,
        first_seen_at: observed_at.into(),
        last_seen_at: observed_at.into(),
        removed_at: None,
    })
}

fn is_saudi_related(record: &Value) -> bool {
    let default = record
        .pointer("/metas/default")
        .or_else(|| record.get("metas"))
        .unwrap_or(record);
    let text = [
        string(default, &["title"]).unwrap_or_default(),
        string(default, &["publisher"]).unwrap_or_default(),
        strings(default, &["keyword", "keywords"]).join(" "),
    ]
    .join(" ")
    .to_lowercase();
    text.contains("saudi")
        || text.contains("السعود")
        || string(default, &["publisher"])
            .as_deref()
            .and_then(register::publisher_id)
            .is_some()
}

fn string(value: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| {
        value.get(*key).and_then(|value| match value {
            Value::String(value) if !value.trim().is_empty() => Some(value.trim().to_owned()),
            _ => None,
        })
    })
}

fn strings(value: &Value, keys: &[&str]) -> Vec<String> {
    for key in keys {
        if let Some(value) = value.get(*key) {
            return match value {
                Value::Array(values) => values
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect(),
                Value::String(value) => value
                    .split(',')
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .map(str::to_owned)
                    .collect(),
                _ => Vec::new(),
            };
        }
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coverage::LicenceClass;

    #[test]
    fn filters_saudi_records_and_respects_the_robots_gate() {
        let body = br#"{"total_count":2,"results":[{"dataset_id":"bank-credit","metas":{"default":{"title":"Bank credit by economic activity - Saudi Arabia","publisher":"Saudi Central Bank (SAMA)","modified":"2026-07-01T00:00:00Z","license":"CC BY-NC-ND","keyword":["Saudi Arabia","credit"],"theme":["Finance"]}}},{"dataset_id":"france","metas":{"default":{"title":"French energy","publisher":"Example"}}}]}"#;
        let rows = parse_page(body, "2026-10-05", false).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].publisher_id.as_deref(), Some("sama"));
        assert_eq!(rows[0].access, DatasetAccess::ImportOnly);
        assert_eq!(rows[0].licence_class, LicenceClass::NonCommercial);
        assert!(!rows[0].licence_class.allows_export());
    }
}
