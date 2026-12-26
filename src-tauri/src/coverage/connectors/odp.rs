use serde_json::Value;

use crate::coverage::{
    CatalogueDataset, CatalogueResource, CoverageLevel, DatasetAccess, catalogue, register,
};

pub fn parse_import(body: &[u8], observed_at: &str) -> Result<Vec<CatalogueDataset>, String> {
    let value: Value = serde_json::from_slice(body)
        .map_err(|error| format!("invalid ODP catalogue import: {error}"))?;
    let values = match &value {
        Value::Array(values) => values.clone(),
        Value::Object(_) => value
            .get("results")
            .or_else(|| value.get("datasets"))
            .or_else(|| value.get("data"))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_else(|| vec![value]),
        _ => return Err("ODP catalogue import must be an object or array".into()),
    };
    values
        .iter()
        .filter(|record| record.get("id").is_some() || record.get("datasetId").is_some())
        .map(|record| parse_record(record, observed_at))
        .collect()
}

fn parse_record(record: &Value, observed_at: &str) -> Result<CatalogueDataset, String> {
    let id = text(record, &["id", "datasetId", "dataset_id"]).ok_or("ODP dataset is missing id")?;
    let publisher_en = text(record, &["providerNameEn", "publisherNameEn", "publisher"]);
    let publisher_ar = text(record, &["providerNameAr", "publisherNameAr"]);
    let publisher_id = publisher_en
        .as_deref()
        .and_then(register::publisher_id)
        .map(str::to_owned)
        .or_else(|| {
            publisher_ar
                .as_deref()
                .and_then(register::publisher_id)
                .map(str::to_owned)
        });
    let resources = record
        .get("resources")
        .and_then(Value::as_array)
        .map(|resources| {
            resources
                .iter()
                .enumerate()
                .filter_map(|(index, resource)| {
                    let url = text(resource, &["url", "downloadUrl", "resourceUrl"])?;
                    let format = text(resource, &["format", "type"])
                        .unwrap_or_else(|| extension(&url).unwrap_or("file").into())
                        .to_lowercase();
                    Some(CatalogueResource {
                        id: text(resource, &["id"]).unwrap_or_else(|| index.to_string()),
                        name: text(resource, &["name", "title"]).unwrap_or_else(|| format.clone()),
                        tabular: is_tabular(&format),
                        format,
                        url,
                        size: resource.get("size").and_then(Value::as_u64),
                    })
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let categories = record
        .get("categories")
        .and_then(Value::as_array)
        .map(|values| {
            values
                .iter()
                .filter_map(|value| {
                    text(value, &["titleEn", "name"]).or_else(|| value.as_str().map(str::to_owned))
                })
                .collect()
        })
        .unwrap_or_default();
    let licence = text(record, &["license", "licence"]);
    Ok(CatalogueDataset {
        dataset_id: format!("odp:{id}"),
        source_id: "odp".into(),
        native_id: id,
        publisher_id,
        publisher_name_en: publisher_en,
        publisher_name_ar: publisher_ar,
        title_en: text(record, &["titleEn", "title_en", "title"]),
        title_ar: text(record, &["titleAr", "title_ar"]),
        description_en: text(record, &["descriptionEn", "description_en", "description"]),
        description_ar: text(record, &["descriptionAr", "description_ar"]),
        categories,
        tags: record
            .get("tags")
            .and_then(Value::as_array)
            .map(|values| {
                values
                    .iter()
                    .filter_map(|value| {
                        text(value, &["name"]).or_else(|| value.as_str().map(str::to_owned))
                    })
                    .collect()
            })
            .unwrap_or_default(),
        frequency: catalogue::normalise_frequency(
            text(record, &["updateFrequency", "frequency"])
                .as_deref()
                .unwrap_or_default(),
        )
        .into(),
        time_coverage: text(record, &["timePeriod", "timeCoverage"]),
        updated_at: text(record, &["updatedAt", "modified"])
            .and_then(|date| date.get(..10).map(str::to_owned).or(Some(date))),
        resources,
        licence_class: catalogue::classify_licence(licence.as_deref()),
        licence,
        access: DatasetAccess::ImportOnly,
        level: CoverageLevel::L1,
        first_seen_at: observed_at.into(),
        last_seen_at: observed_at.into(),
        removed_at: None,
    })
}

fn text(value: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| {
        value
            .get(*key)?
            .as_str()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    })
}

fn extension(url: &str) -> Option<&str> {
    url.split('?')
        .next()?
        .rsplit_once('.')
        .map(|(_, extension)| extension)
}

fn is_tabular(format: &str) -> bool {
    matches!(format, "csv" | "xlsx" | "xls" | "json" | "xml" | "sdmx")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archived_gateway_shape_is_import_only_and_preserved() {
        let body = r#"{"id":"a5bd7e7b-a2d4-4644-8772-44be5eb8631f","titleEn":"Construction licenses","titleAr":"الرخص الانشائية","descriptionEn":"Permits","providerNameEn":"Municipality of Qassim Region","updateFrequency":"YEARLY","timePeriod":"2023","categories":[{"titleEn":"Municipal"}],"createdAt":"2024-05-23 15:44:37","updatedAt":"2024-12-12 13:17:25"}"#.as_bytes();
        let records = parse_import(body, "2026-10-05").unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(
            records[0].dataset_id,
            "odp:a5bd7e7b-a2d4-4644-8772-44be5eb8631f"
        );
        assert_eq!(records[0].frequency, "yearly");
        assert_eq!(records[0].access, DatasetAccess::ImportOnly);
    }
}
