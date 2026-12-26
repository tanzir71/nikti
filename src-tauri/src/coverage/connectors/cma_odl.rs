use crate::coverage::{
    CatalogueDataset, CatalogueResource, CoverageLevel, DatasetAccess, LicenceClass,
};
pub const LISTING_URL: &str =
    "https://cma.gov.sa/en/AboutCMA/ResearchAndReports/opendata/Pages/default.aspx";

const WORKBOOKS: &[&str] = &[
    "Statistical Bulletin 1 — Offerings",
    "Statistical Bulletin 2 — Equities",
    "Statistical Bulletin 3 — Sukuk and Bonds",
    "Statistical Bulletin 4 — Investment Funds",
    "Statistical Bulletin 5 — Capital Market Institutions",
    "Statistical Bulletin 6 — Corporate Governance",
    "Statistical Bulletin 7 — Financial Technology",
    "Institutions under CMA Supervision",
    "Annual Report Statistical Appendix",
];

pub fn catalogue(observed_at: &str) -> Vec<CatalogueDataset> {
    WORKBOOKS
        .iter()
        .enumerate()
        .map(|(index, title)| CatalogueDataset {
            dataset_id: format!("cma_odl:workbook-{}", index + 1),
            source_id: "cma_odl".into(),
            native_id: format!("workbook-{}", index + 1),
            publisher_id: Some("cma".into()),
            publisher_name_en: Some("Capital Market Authority".into()),
            publisher_name_ar: Some("هيئة السوق المالية".into()),
            title_en: Some((*title).into()),
            title_ar: None,
            description_en: None,
            description_ar: None,
            categories: vec!["Capital markets".into()],
            tags: vec!["CMA".into(), "open data".into()],
            frequency: "quarterly".into(),
            time_coverage: None,
            updated_at: None,
            resources: vec![CatalogueResource {
                id: "official-listing".into(),
                name: "CMA Open Data Library".into(),
                format: "page".into(),
                url:
                    "https://cma.gov.sa/en/AboutCMA/ResearchAndReports/opendata/Pages/default.aspx"
                        .into(),
                size: None,
                tabular: false,
            }],
            licence: None,
            licence_class: LicenceClass::Unknown,
            access: DatasetAccess::ImportOnly,
            level: CoverageLevel::L1,
            first_seen_at: observed_at.into(),
            last_seen_at: observed_at.into(),
            removed_at: None,
        })
        .collect()
}

/// Resolve the published files while retaining the existing saved dataset IDs.
pub fn parse_listing(body: &[u8], observed_at: &str) -> Result<Vec<CatalogueDataset>, String> {
    let html = std::str::from_utf8(body).map_err(|error| error.to_string())?;
    let rows = regex::Regex::new(r"(?is)<tr\b[^>]*>.*?</tr>").map_err(|error| error.to_string())?;
    let links = regex::Regex::new(r#"(?is)href\s*=\s*["']([^"']+\.xlsx?(?:\?[^"']*)?)["']"#)
        .map_err(|error| error.to_string())?;
    let values = regex::Regex::new(
        r#"(?is)<span\b[^>]*class=["']value(?:\s+[^"']*)?["'][^>]*>(.*?)</span>"#,
    )
    .map_err(|error| error.to_string())?;
    let tags = regex::Regex::new(r"<[^>]+>").map_err(|error| error.to_string())?;
    let mut records = catalogue(observed_at);
    let mut found = 0;
    for row in rows.find_iter(html) {
        let Some(link) = links
            .captures(row.as_str())
            .and_then(|capture| capture.get(1))
        else {
            continue;
        };
        let raw = link.as_str().replace("&amp;", "&");
        let url = url::Url::parse(LISTING_URL)
            .and_then(|base| base.join(&raw))
            .map_err(|error| error.to_string())?;
        if url
            .host_str()
            .is_none_or(|host| !crate::sources::registry::host_allowed("cma_odl", host))
        {
            continue;
        }
        let decoded = url::form_urlencoded::parse(format!("path={}", url.path()).as_bytes())
            .find(|(key, _)| key == "path")
            .map(|(_, value)| value.to_lowercase())
            .unwrap_or_default()
            .replace('_', " ");
        let index = if decoded.contains("appendix") {
            Some(8)
        } else if decoded.contains("institutions under") {
            Some(7)
        } else {
            (1..=7)
                .find(|number| decoded.contains(&format!("bulletin {number}")))
                .map(|number| number - 1)
        };
        let Some(index) = index else {
            continue;
        };
        let record = &mut records[index];
        let cells = values
            .captures_iter(row.as_str())
            .filter_map(|capture| capture.get(1))
            .map(|value| {
                tags.replace_all(value.as_str(), "")
                    .trim()
                    .replace("&amp;", "&")
            })
            .collect::<Vec<_>>();
        record.description_en = cells.get(1).cloned();
        record.updated_at = cells.iter().find_map(|value| {
            chrono::NaiveDate::parse_from_str(value, "%d-%B-%Y")
                .ok()
                .map(|date| date.to_string())
        });
        record.frequency = cells
            .iter()
            .find_map(|value| {
                let normal = crate::coverage::catalogue::normalise_frequency(value);
                (normal != "unknown").then(|| normal.into())
            })
            .unwrap_or_else(|| "unknown".into());
        record.access = DatasetAccess::File;
        record.resources.insert(
            0,
            CatalogueResource {
                id: "workbook".into(),
                name: record.title_en.clone().unwrap_or_else(|| "Workbook".into()),
                format: if url.path().to_lowercase().ends_with(".xls") {
                    "xls"
                } else {
                    "xlsx"
                }
                .into(),
                url: url.to_string(),
                size: None,
                tabular: true,
            },
        );
        found += 1;
    }
    if found == 0 {
        return Err("CMA listing did not contain recognised workbook links".into());
    }
    Ok(records)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_nine_cma_workbooks_are_known_even_when_import_only() {
        let records = catalogue("2026-10-05");
        assert_eq!(records.len(), 9);
        assert!(
            records
                .iter()
                .all(|record| record.access == DatasetAccess::ImportOnly)
        );
    }

    #[test]
    fn actual_workbook_links_keep_saved_ids_and_metadata() {
        let rows=parse_listing(br#"<tr><td><span class="value">Statistical Bulletin-Equities</span></td><td><span class="value description-text">Equity statistics</span></td><td><span class="value">18-June-2026</span></td><td><span class="value text-nowrap">Quarterly</span></td><td><a href="/AboutCMA/ResearchAndReports/opendata/Documents/Statistical%20Bulletin/excel/Statistical_Bulletin%202%20Equities.xlsx">Excel</a></td></tr>"#,"2026-10-05").unwrap();
        assert_eq!(rows[1].dataset_id, "cma_odl:workbook-2");
        assert_eq!(rows[1].access, DatasetAccess::File);
        assert_eq!(rows[1].updated_at.as_deref(), Some("2026-06-18"));
        assert!(rows[1].resources[0].tabular);
        assert_eq!(rows[1].resources[1].format, "page");
    }
}
