use serde_json::Value;

use crate::coverage::{
    CatalogueDataset, CatalogueResource, CoverageLevel, DatasetAccess, LicenceClass,
};

#[derive(Debug, Clone, Copy)]
pub struct IndicatorSource {
    pub id: &'static str,
    pub publisher_en: &'static str,
    pub publisher_ar: &'static str,
    pub category: &'static str,
    pub url: &'static str,
    pub licence: LicenceClass,
    pub access: DatasetAccess,
}

pub const SOURCES: [IndicatorSource; 6] = [
    IndicatorSource {
        id: "imf",
        publisher_en: "International Monetary Fund",
        publisher_ar: "صندوق النقد الدولي",
        category: "macro",
        url: "https://api.imf.org/external/sdmx/3.0/structure/dataflow/IMF.RES/WEO/+",
        licence: LicenceClass::Open,
        access: DatasetAccess::Api,
    },
    IndicatorSource {
        id: "worldbank",
        publisher_en: "World Bank",
        publisher_ar: "البنك الدولي",
        category: "development",
        url: "https://api.worldbank.org/v2/country/SAU/indicator?format=json",
        licence: LicenceClass::Attribution,
        access: DatasetAccess::Api,
    },
    IndicatorSource {
        id: "ilo",
        publisher_en: "International Labour Organization",
        publisher_ar: "منظمة العمل الدولية",
        category: "labour",
        url: "https://rplumber.ilo.org/",
        licence: LicenceClass::Open,
        access: DatasetAccess::Api,
    },
    IndicatorSource {
        id: "comtrade",
        publisher_en: "UN Comtrade",
        publisher_ar: "قاعدة بيانات التجارة للأمم المتحدة",
        category: "trade",
        url: "https://comtradeapi.un.org/public/v1/preview/C/A/HS",
        licence: LicenceClass::Unknown,
        access: DatasetAccess::Api,
    },
    IndicatorSource {
        id: "jodi",
        publisher_en: "Joint Organisations Data Initiative",
        publisher_ar: "مبادرة بيانات المنظمات المشتركة",
        category: "energy",
        url: "https://www.jodidata.org/oil/database/data-downloads.aspx",
        licence: LicenceClass::Unknown,
        access: DatasetAccess::File,
    },
    IndicatorSource {
        id: "unctad",
        publisher_en: "UNCTADstat",
        publisher_ar: "إحصاءات الأونكتاد",
        category: "trade",
        url: "https://unctadstat-api.unctad.org/",
        licence: LicenceClass::Open,
        access: DatasetAccess::Api,
    },
];

pub fn source_index(observed_at: &str) -> Vec<CatalogueDataset> {
    SOURCES
        .iter()
        .map(|source| {
            let mut dataset = make_dataset(
                source,
                "indicator-list",
                "Saudi Arabia indicator list",
                None,
                observed_at,
            );
            dataset.access = DatasetAccess::Page;
            for resource in &mut dataset.resources {
                resource.format = "page".into();
                resource.tabular = false;
                resource.url = match source.id {
                    "imf" => "https://data.imf.org/en",
                    "worldbank" => "https://data.worldbank.org/country/saudi-arabia",
                    "ilo" => "https://ilostat.ilo.org/",
                    "comtrade" => "https://comtradeplus.un.org/",
                    "unctad" => "https://unctadstat.unctad.org/datacentre/",
                    _ => source.url,
                }
                .into();
            }
            dataset
        })
        .collect()
}

/// Parses the common World Bank indicator-list shape and flat JSON arrays used
/// by recorded IMF/ILO/UN catalogue fixtures. Records are always scoped to SAU
/// (M49 682) in their URL and tags; observations are fetched only on demand.
pub fn parse_json(
    source_id: &str,
    body: &[u8],
    observed_at: &str,
) -> Result<Vec<CatalogueDataset>, String> {
    let source = SOURCES
        .iter()
        .find(|source| source.id == source_id)
        .ok_or_else(|| format!("unknown international indicator source {source_id}"))?;
    let value: Value = serde_json::from_slice(body).map_err(|error| error.to_string())?;
    let rows = if source_id == "worldbank" {
        value.get(1).and_then(Value::as_array)
    } else {
        value
            .as_array()
            .or_else(|| value.get("data").and_then(Value::as_array))
            .or_else(|| value.get("values").and_then(Value::as_array))
            .or_else(|| value.pointer("/data/dataflows").and_then(Value::as_array))
    }
    .ok_or("indicator list did not contain an array")?;
    let mut datasets = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let id = field(row, &["id", "indicator", "code", "key", "agencyID"])
            .unwrap_or_else(|| format!("row-{index}"));
        let title =
            field(row, &["name", "title", "label", "description"]).unwrap_or_else(|| id.clone());
        if id.trim().is_empty() || title.trim().is_empty() {
            continue;
        }
        datasets.push(make_dataset(
            source,
            &id,
            &title,
            field(row, &["sourceNote", "description", "notes"]),
            observed_at,
        ));
    }
    datasets.sort_by(|left, right| left.dataset_id.cmp(&right.dataset_id));
    datasets.dedup_by(|left, right| left.dataset_id == right.dataset_id);
    Ok(datasets)
}

fn field(value: &Value, names: &[&str]) -> Option<String> {
    names.iter().find_map(|name| {
        value.get(*name).and_then(|value| match value {
            Value::String(value) => Some(value.trim().to_owned()),
            Value::Number(value) => Some(value.to_string()),
            Value::Object(value) => value
                .get("en")
                .or_else(|| value.get("value"))
                .and_then(Value::as_str)
                .map(str::to_owned),
            _ => None,
        })
    })
}

fn make_dataset(
    source: &IndicatorSource,
    native_id: &str,
    title: &str,
    description: Option<String>,
    observed_at: &str,
) -> CatalogueDataset {
    let separator = if source.url.contains('?') { '&' } else { '?' };
    let url = if native_id == "indicator-list" {
        source.url.into()
    } else {
        format!(
            "{}{separator}indicator={native_id}&country=SAU&m49=682",
            source.url
        )
    };
    CatalogueDataset {
        dataset_id: format!("{}:{native_id}", source.id),
        source_id: source.id.into(),
        native_id: native_id.into(),
        publisher_id: Some(source.id.into()),
        publisher_name_en: Some(source.publisher_en.into()),
        publisher_name_ar: Some(source.publisher_ar.into()),
        title_en: Some(title.into()),
        title_ar: None,
        description_en: description,
        description_ar: None,
        categories: vec![source.category.into()],
        tags: vec!["Saudi Arabia".into(), "SAU".into(), "682".into()],
        frequency: "unknown".into(),
        time_coverage: None,
        updated_at: None,
        resources: vec![CatalogueResource {
            id: native_id.into(),
            name: title.into(),
            format: if source.id == "imf" { "sdmx" } else { "json" }.into(),
            url,
            size: None,
            tabular: true,
        }],
        licence: None,
        licence_class: source.licence,
        access: source.access,
        level: CoverageLevel::L1,
        first_seen_at: observed_at.into(),
        last_seen_at: observed_at.into(),
        removed_at: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn world_bank_lists_are_scoped_to_saudi_arabia() {
        let body = br#"[{"page":1},[{"id":"NY.GDP.MKTP.CD","name":"GDP (current US$)","sourceNote":"Gross domestic product"}]]"#;
        let rows = parse_json("worldbank", body, "2026-10-05").unwrap();
        assert_eq!(rows.len(), 1);
        assert!(rows[0].resources[0].url.contains("country=SAU"));
        assert!(rows[0].tags.contains(&"682".to_owned()));
    }

    #[test]
    fn comtrade_list_declares_preview_not_bulk_entitlement() {
        let row = source_index("2026-10-05")
            .into_iter()
            .find(|row| row.source_id == "comtrade")
            .unwrap();
        assert_eq!(row.access, DatasetAccess::Page);
        assert!(!row.resources[0].tabular);
        assert!(!row.licence_class.allows_export());
    }
}
