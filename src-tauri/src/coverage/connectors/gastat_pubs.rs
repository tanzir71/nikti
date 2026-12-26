use std::collections::BTreeMap;

use regex::Regex;

use crate::coverage::{
    CatalogueDataset, CatalogueResource, CoverageLevel, DatasetAccess, LicenceClass,
};

pub const AREAS: [(&str, &str, &str); 26] = [
    ("prices", "Prices", "الأسعار"),
    ("national-accounts", "National Accounts", "الحسابات القومية"),
    ("labour-market", "Labour Market", "سوق العمل"),
    ("population", "Population", "السكان"),
    ("vital-statistics", "Vital Statistics", "الإحصاءات الحيوية"),
    ("education", "Education", "التعليم"),
    ("health", "Health", "الصحة"),
    ("culture", "Culture", "الثقافة"),
    ("housing", "Housing", "الإسكان"),
    ("social", "Social Statistics", "الإحصاءات الاجتماعية"),
    ("industry", "Industry", "الصناعة"),
    ("energy", "Energy", "الطاقة"),
    ("agriculture", "Agriculture", "الزراعة"),
    ("environment", "Environment", "البيئة"),
    ("foreign-trade", "Foreign Trade", "التجارة الخارجية"),
    ("internal-trade", "Internal Trade", "التجارة الداخلية"),
    ("transport", "Transport", "النقل"),
    ("communications", "Communications", "الاتصالات"),
    ("tourism", "Tourism", "السياحة"),
    (
        "government-finance",
        "Government Finance",
        "المالية الحكومية",
    ),
    ("money-banking", "Money and Banking", "النقد والبنوك"),
    ("insurance", "Insurance", "التأمين"),
    ("business", "Business Statistics", "إحصاءات الأعمال"),
    ("knowledge", "Knowledge and Technology", "المعرفة والتقنية"),
    ("regional", "Regional Statistics", "الإحصاءات الإقليمية"),
    (
        "sustainable-development",
        "Sustainable Development",
        "التنمية المستدامة",
    ),
];

pub fn area_index(observed_at: &str) -> Vec<CatalogueDataset> {
    AREAS
        .iter()
        .map(|(id, en, ar)| CatalogueDataset {
            dataset_id: format!("gastat_pubs:area:{id}"),
            source_id: "gastat_pubs".into(),
            native_id: format!("area:{id}"),
            publisher_id: Some("gastat".into()),
            publisher_name_en: Some("General Authority for Statistics".into()),
            publisher_name_ar: Some("الهيئة العامة للإحصاء".into()),
            title_en: Some(format!("{en} publications")),
            title_ar: Some(format!("منشورات {ar}")),
            description_en: Some(
                "Browse the official GASTAT statistics directory for publications and data files."
                    .into(),
            ),
            description_ar: None,
            categories: vec![(*en).into()],
            tags: vec![(*ar).into(), "GASTAT".into()],
            frequency: "unknown".into(),
            time_coverage: None,
            updated_at: None,
            resources: vec![CatalogueResource {
                id: "official-area".into(),
                name: format!("{en} publications"),
                format: "page".into(),
                url: "https://www.stats.gov.sa/en/p-statistics".into(),
                size: None,
                tabular: false,
            }],
            licence: None,
            licence_class: LicenceClass::Unknown,
            access: DatasetAccess::Page,
            level: CoverageLevel::L1,
            first_seen_at: observed_at.into(),
            last_seen_at: observed_at.into(),
            removed_at: None,
        })
        .collect()
}

pub fn parse_area(
    body: &[u8],
    area_id: &str,
    area_en: &str,
    area_ar: &str,
    observed_at: &str,
) -> Result<Vec<CatalogueDataset>, String> {
    let html = std::str::from_utf8(body).map_err(|error| error.to_string())?;
    let pattern = Regex::new(r#"(?i)(?:href|data-href)\s*=\s*[\"']([^\"']*/documents/[^\"'#?]+\.(?:xlsx?|pdf)(?:\?[^\"']*)?)[\"']"#)
        .map_err(|error| error.to_string())?;
    let mut releases = BTreeMap::<String, Vec<CatalogueResource>>::new();
    for captures in pattern.captures_iter(html) {
        let raw = captures.get(1).expect("capture exists").as_str();
        let url = url::Url::parse(raw)
            .or_else(|_| {
                url::Url::parse("https://www.stats.gov.sa").and_then(|base| base.join(raw))
            })
            .map_err(|error| error.to_string())?;
        let name = url
            .path_segments()
            .and_then(Iterator::last)
            .unwrap_or("publication")
            .replace('+', " ");
        let format = name
            .rsplit_once('.')
            .map_or("file", |(_, extension)| extension)
            .to_lowercase();
        let key = release_key(&name);
        let resource_id = format!(
            "{}-{}",
            releases.values().map(Vec::len).sum::<usize>(),
            format
        );
        releases.entry(key).or_default().push(CatalogueResource {
            id: resource_id,
            name,
            format: format.clone(),
            url: url.to_string(),
            size: None,
            tabular: matches!(format.as_str(), "xlsx" | "xls"),
        });
    }
    Ok(releases
        .into_iter()
        .map(|(key, resources)| CatalogueDataset {
            dataset_id: format!("gastat_pubs:{area_id}:{key}"),
            source_id: "gastat_pubs".into(),
            native_id: format!("{area_id}:{key}"),
            publisher_id: Some("gastat".into()),
            publisher_name_en: Some("General Authority for Statistics".into()),
            publisher_name_ar: Some("الهيئة العامة للإحصاء".into()),
            title_en: Some(format!("{area_en} — {}", display_key(&key))),
            title_ar: Some(format!("{area_ar} — {}", display_key(&key))),
            description_en: None,
            description_ar: None,
            categories: vec![area_en.into()],
            tags: vec![area_ar.into()],
            frequency: infer_frequency(area_en).into(),
            time_coverage: None,
            updated_at: None,
            resources,
            licence: None,
            licence_class: LicenceClass::Unknown,
            access: DatasetAccess::File,
            level: CoverageLevel::L1,
            first_seen_at: observed_at.into(),
            last_seen_at: observed_at.into(),
            removed_at: None,
        })
        .collect())
}

fn release_key(name: &str) -> String {
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    stem.to_lowercase()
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
        .filter(|part| {
            !part.is_empty()
                && !matches!(
                    *part,
                    "table" | "tables" | "arabic" | "english" | "ar" | "en"
                )
        })
        .collect::<Vec<_>>()
        .join("-")
}

fn display_key(key: &str) -> String {
    key.replace('-', " ")
}

fn infer_frequency(area: &str) -> &'static str {
    let lower = area.to_lowercase();
    if lower.contains("price") || lower.contains("short-term") || lower.contains("trade") {
        "monthly"
    } else if lower.contains("labor") || lower.contains("national accounts") {
        "quarterly"
    } else {
        "unknown"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_xlsx_and_pdf_as_one_release() {
        let body = br#"<a href='/documents/CPI+Tables+Aug+2026+AR-EN.xlsx'>tables</a><a href='/documents/CPI+Aug+2026+EN.pdf'>pdf</a>"#;
        let rows = parse_area(body, "prices", "Prices", "الأسعار", "2026-10-05").unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].resources.len(), 2);
        assert!(rows[0].resources.iter().any(|resource| resource.tabular));
    }

    #[test]
    fn shipped_statistics_menu_has_all_twenty_six_areas() {
        assert_eq!(AREAS.len(), 26);
        assert_eq!(area_index("2026-10-05").len(), 26);
    }
}
