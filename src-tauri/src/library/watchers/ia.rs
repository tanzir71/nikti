use super::{ListedDocument, ListingPolicy, parse_listing};

pub const LISTING_URL: &str = "https://www.ia.gov.sa/en/reports";

pub fn parse(body: &[u8]) -> Result<Vec<ListedDocument>, String> {
    parse_listing(
        body,
        LISTING_URL,
        ListingPolicy {
            issuer: "Insurance Authority",
            doc_type: "insurance_report",
            allowed_hosts: &["ia.gov.sa"],
            required_terms: &["report", "quarter", "annual", "insurance", "تقرير"],
            allow_pages: true,
        },
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn finds_report_pages_and_files() {
        let rows = super::parse(br#"<a href='/en/reports/q1-2026'>Q1 Insurance Report</a><a href='/media/annual-market-report.pdf'>Annual Market Report</a>"#).unwrap();
        assert_eq!(rows.len(), 2);
    }
}
