use super::{ListedDocument, ListingPolicy, parse_listing};

pub const LISTING_URL: &str = "https://mep.gov.sa/en/knowledge-base/economic-reports";

pub fn parse(body: &[u8]) -> Result<Vec<ListedDocument>, String> {
    parse_listing(
        body,
        LISTING_URL,
        ListingPolicy {
            issuer: "Ministry of Economy and Planning",
            doc_type: "economic_report",
            allowed_hosts: &["mep.gov.sa"],
            required_terms: &["report", "economic", "economy", "تقرير", "اقتصاد"],
            allow_pages: true,
        },
    )
}
