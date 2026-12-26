use regex::Regex;

use crate::coverage::{
    CatalogueDataset, CatalogueResource, CoverageLevel, DatasetAccess, LicenceClass,
};

#[derive(Debug, Clone, Copy)]
pub struct MinistryPage<'a> {
    pub source_id: &'a str,
    pub publisher_id: &'a str,
    pub publisher_en: &'a str,
    pub publisher_ar: &'a str,
    pub category: &'a str,
    pub listing_url: &'a str,
}

pub const PAGES: [MinistryPage<'static>; 10] = [
    MinistryPage {
        source_id: "ministry_pages",
        publisher_id: "mot",
        publisher_en: "Ministry of Transport and Logistic Services",
        publisher_ar: "وزارة النقل والخدمات اللوجستية",
        category: "transport",
        listing_url: "https://mot.gov.sa/en/open-data",
    },
    MinistryPage {
        source_id: "ministry_pages",
        publisher_id: "momah",
        publisher_en: "Ministry of Municipalities and Housing",
        publisher_ar: "وزارة البلديات والإسكان",
        category: "housing",
        listing_url: "https://momah.gov.sa/en/open-data",
    },
    MinistryPage {
        source_id: "ministry_pages",
        publisher_id: "misa",
        publisher_en: "Ministry of Investment",
        publisher_ar: "وزارة الاستثمار",
        category: "investment",
        listing_url: "https://misa.gov.sa/resources/open-data/",
    },
    MinistryPage {
        source_id: "ministry_pages",
        publisher_id: "moh",
        publisher_en: "Ministry of Health",
        publisher_ar: "وزارة الصحة",
        category: "health",
        listing_url: "https://www.moh.gov.sa/en/Ministry/OpenData/Pages/default.aspx",
    },
    MinistryPage {
        source_id: "ministry_pages",
        publisher_id: "ia",
        publisher_en: "Insurance Authority",
        publisher_ar: "هيئة التأمين",
        category: "insurance",
        listing_url: "https://www.ia.gov.sa/en/reports",
    },
    MinistryPage {
        source_id: "ministry_pages",
        publisher_id: "sidf",
        publisher_en: "Saudi Industrial Development Fund",
        publisher_ar: "صندوق التنمية الصناعية السعودي",
        category: "industry",
        listing_url: "https://www.sidf.gov.sa/",
    },
    MinistryPage {
        source_id: "ministry_pages",
        publisher_id: "sdb",
        publisher_en: "Social Development Bank",
        publisher_ar: "بنك التنمية الاجتماعية",
        category: "sme",
        listing_url: "https://www.sdb.gov.sa/",
    },
    MinistryPage {
        source_id: "ministry_pages",
        publisher_id: "kafalah",
        publisher_en: "Kafalah Program",
        publisher_ar: "برنامج كفالة",
        category: "sme",
        listing_url: "https://www.kafalah.gov.sa/",
    },
    MinistryPage {
        source_id: "ministry_pages",
        publisher_id: "crsd",
        publisher_en: "Committee for Resolution of Securities Disputes",
        publisher_ar: "لجنة الفصل في منازعات الأوراق المالية",
        category: "enforcement",
        listing_url: "https://crsd.gov.sa/en/MediaCenter/Announcements/Pages/default.aspx",
    },
    MinistryPage {
        source_id: "ministry_pages",
        publisher_id: "mep",
        publisher_en: "Ministry of Economy and Planning",
        publisher_ar: "وزارة الاقتصاد والتخطيط",
        category: "economy",
        listing_url: "https://mep.gov.sa/en/knowledge-base/open-data",
    },
];

pub fn parse(
    body: &[u8],
    page: MinistryPage<'_>,
    observed_at: &str,
) -> Result<Vec<CatalogueDataset>, String> {
    let html = std::str::from_utf8(body).map_err(|error| error.to_string())?;
    let base = url::Url::parse(page.listing_url).map_err(|error| error.to_string())?;
    let host = base.host_str().ok_or("ministry listing URL has no host")?;
    let anchors = Regex::new(r#"(?is)<a\b[^>]*?href\s*=\s*[\"']([^\"']+)[\"'][^>]*>(.*?)</a>"#)
        .map_err(|error| error.to_string())?;
    let tags = Regex::new(r"(?is)<[^>]+>").map_err(|error| error.to_string())?;
    let mut rows = Vec::new();
    for captures in anchors.captures_iter(html) {
        let raw_url = captures
            .get(1)
            .expect("URL capture")
            .as_str()
            .replace("&amp;", "&");
        let Ok(url) = url::Url::parse(&raw_url).or_else(|_| base.join(&raw_url)) else {
            continue;
        };
        if !url.host_str().is_some_and(|candidate| candidate == host) {
            continue;
        }
        let title = tags
            .replace_all(captures.get(2).expect("title capture").as_str(), " ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let extension = url
            .path()
            .rsplit_once('.')
            .map(|(_, extension)| extension.to_ascii_lowercase());
        let format = extension.as_deref().unwrap_or("page");
        let tabular = matches!(format, "csv" | "xls" | "xlsx" | "json" | "xml");
        let document = matches!(format, "pdf" | "doc" | "docx");
        let searchable = format!("{} {}", title.to_lowercase(), url.path().to_lowercase());
        if title.len() < 3
            || (!tabular
                && !document
                && !["data", "stat", "report", "بيانات", "إحص", "تقرير"]
                    .iter()
                    .any(|term| searchable.contains(term)))
        {
            continue;
        }
        let native_id = slug(&url.to_string());
        rows.push(CatalogueDataset {
            dataset_id: format!("{}:{}:{native_id}", page.source_id, page.publisher_id),
            source_id: page.source_id.into(),
            native_id,
            publisher_id: Some(page.publisher_id.into()),
            publisher_name_en: Some(page.publisher_en.into()),
            publisher_name_ar: Some(page.publisher_ar.into()),
            title_en: (!has_arabic(&title)).then(|| title.clone()),
            title_ar: has_arabic(&title).then_some(title.clone()),
            description_en: Some(format!("Listed on the official {} page", page.publisher_en)),
            description_ar: None,
            categories: vec![page.category.into()],
            tags: vec!["official listing".into()],
            frequency: "unknown".into(),
            time_coverage: None,
            updated_at: None,
            resources: (tabular || document)
                .then(|| CatalogueResource {
                    id: "official-file".into(),
                    name: title,
                    format: format.into(),
                    url: url.to_string(),
                    size: None,
                    tabular,
                })
                .into_iter()
                .collect(),
            licence: None,
            licence_class: LicenceClass::Unknown,
            access: if tabular || document {
                DatasetAccess::File
            } else {
                DatasetAccess::Page
            },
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
    use sha2::Digest;
    hex::encode(&sha2::Sha256::digest(value.as_bytes())[..12])
}

fn has_arabic(value: &str) -> bool {
    value
        .chars()
        .any(|character| ('\u{0600}'..='\u{06ff}').contains(&character))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_direct_tabular_files_without_leaving_the_official_host() {
        let page = PAGES[0];
        let rows = parse(br#"<a href='/files/roads.xlsx'>Road statistics</a><a href='https://example.com/leak.csv'>Other data</a>"#, page, "2026-10-05").unwrap();
        assert_eq!(rows.len(), 1);
        assert!(rows[0].resources[0].tabular);
    }
}
