use regex::Regex;

use crate::coverage::{
    CatalogueDataset, CatalogueResource, CoverageLevel, DatasetAccess, LicenceClass,
};

pub const CATEGORY_IDS: [u16; 14] = [
    55, 116, 117, 118, 119, 120, 121, 122, 123, 124, 125, 126, 127, 154,
];

pub fn category_url(category_id: u16) -> Result<String, String> {
    if !CATEGORY_IDS.contains(&category_id) {
        return Err(format!(
            "SAMA statistics category {category_id} is not registered"
        ));
    }
    Ok(format!(
        "https://www.sama.gov.sa/en-US/EconomicReports/Pages/report.aspx?cid={category_id}"
    ))
}

pub fn parse_category(
    body: &[u8],
    category_id: u16,
    observed_at: &str,
) -> Result<Vec<CatalogueDataset>, String> {
    let listing = category_url(category_id)?;
    let html = std::str::from_utf8(body).map_err(|error| error.to_string())?;
    let anchors = Regex::new(r#"(?is)<a\b[^>]*?href\s*=\s*[\"']([^\"']+)[\"'][^>]*>(.*?)</a>"#)
        .map_err(|error| error.to_string())?;
    let tags = Regex::new(r"(?is)<[^>]+>").map_err(|error| error.to_string())?;
    let base = url::Url::parse(&listing).map_err(|error| error.to_string())?;
    let mut rows = Vec::new();
    for captures in anchors.captures_iter(html) {
        let title = tags
            .replace_all(captures.get(2).expect("title capture").as_str(), " ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if title.len() < 3 {
            continue;
        }
        let raw_url = captures
            .get(1)
            .expect("URL capture")
            .as_str()
            .replace("&amp;", "&");
        let Ok(url) = url::Url::parse(&raw_url).or_else(|_| base.join(&raw_url)) else {
            continue;
        };
        if url.scheme() != "https"
            || !url.username().is_empty()
            || url.password().is_some()
            || !url
                .host_str()
                .is_some_and(|host| host == "sama.gov.sa" || host.ends_with(".sama.gov.sa"))
        {
            continue;
        }
        let lower = format!("{} {}", title.to_lowercase(), url.path().to_lowercase());
        if !["stat", "table", "report", "indicator", "بيان", "إحص"]
            .iter()
            .any(|needle| lower.contains(needle))
        {
            continue;
        }
        let generated_id = url.query_pairs().find_map(|(key, value)| {
            matches!(
                key.to_ascii_lowercase().as_str(),
                "id" | "tableid" | "reportid"
            )
            .then(|| value.into_owned())
        });
        let native_id = generated_id
            .clone()
            .unwrap_or_else(|| format!("{category_id}-{}", slug(&title)));
        // A report ID is an identity, not evidence of a JSON API. Only actual
        // official file links are downloadable until an API is documented.
        let format = url
            .path()
            .rsplit('.')
            .next()
            .unwrap_or_default()
            .to_lowercase();
        let tabular = matches!(
            format.as_str(),
            "csv" | "tsv" | "xls" | "xlsx" | "xlsb" | "ods" | "json" | "xml"
        );
        let (access, resources) = if tabular {
            (
                DatasetAccess::File,
                vec![CatalogueResource {
                    id: native_id.clone(),
                    name: title.clone(),
                    format,
                    url: url.to_string(),
                    size: None,
                    tabular: true,
                }],
            )
        } else {
            (
                DatasetAccess::Page,
                vec![CatalogueResource {
                    id: "official-page".into(),
                    name: title.clone(),
                    format: "page".into(),
                    url: url.to_string(),
                    size: None,
                    tabular: false,
                }],
            )
        };
        rows.push(CatalogueDataset {
            dataset_id: format!("sama_portal:{native_id}"),
            source_id: "sama_portal".into(),
            native_id,
            publisher_id: Some("sama".into()),
            publisher_name_en: Some("Saudi Central Bank".into()),
            publisher_name_ar: Some("البنك المركزي السعودي".into()),
            title_en: Some(title),
            title_ar: None,
            description_en: Some(format!("SAMA statistics portal category {category_id}")),
            description_ar: None,
            categories: vec![format!("SAMA category {category_id}")],
            tags: vec!["monetary".into(), "finance".into()],
            frequency: "unknown".into(),
            time_coverage: None,
            updated_at: None,
            resources,
            licence: None,
            licence_class: LicenceClass::Unknown,
            access,
            level: CoverageLevel::L1,
            first_seen_at: observed_at.into(),
            last_seen_at: observed_at.into(),
            removed_at: None,
        });
    }
    rows.sort_by(|left, right| left.dataset_id.cmp(&right.dataset_id));
    rows.dedup_by(|left, right| left.dataset_id == right.dataset_id);
    Ok(rows)
}

fn slug(value: &str) -> String {
    value
        .to_lowercase()
        .chars()
        .map(|character| {
            if character.is_alphanumeric() {
                character
            } else {
                '-'
            }
        })
        .collect::<String>()
        .split('-')
        .filter(|part| !part.is_empty())
        .take(10)
        .collect::<Vec<_>>()
        .join("-")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_ids_remain_pages_and_only_real_file_links_are_downloadable() {
        let body = br#"
          <a href='/en-US/EconomicReports/Pages/report.aspx?id=ABC-17'>Bank Credit Statistics</a>
          <a href='/en-US/EconomicReports/Pages/MonthlyStatistics.aspx'>Monthly Statistics Table</a>
          <a href='/files/credit.xlsx?id=CREDIT'>Credit Statistics Table</a>
          <a href='https://notsama.gov.sa/table.json?id=BAD'>Statistics</a>
        "#;
        let rows = parse_category(body, 116, "2026-10-05").unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].access, DatasetAccess::Page);
        let report = rows.iter().find(|r| r.native_id == "ABC-17").unwrap();
        assert_eq!(report.access, DatasetAccess::Page);
        assert!(!report.resources[0].tabular);
        assert!(report.resources[0].url.ends_with("id=ABC-17"));
        let file = rows.iter().find(|r| r.native_id == "CREDIT").unwrap();
        assert_eq!(file.access, DatasetAccess::File);
        assert_eq!(file.resources[0].format, "xlsx");
    }
}
