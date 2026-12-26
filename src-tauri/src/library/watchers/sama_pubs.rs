use super::{ListedDocument, ListingPolicy, parse_listing};

pub const LISTINGS: [&str; 2] = [
    "https://www.sama.gov.sa/en-US/Publications/Pages/default.aspx",
    "https://www.sama.gov.sa/en-US/EconomicReports/Pages/default.aspx",
];

pub fn parse(body: &[u8], listing_url: &str) -> Result<Vec<ListedDocument>, String> {
    if !LISTINGS.contains(&listing_url) {
        return Err("SAMA publication listing is not registered".into());
    }
    parse_listing(
        body,
        listing_url,
        ListingPolicy {
            issuer: "Saudi Central Bank",
            doc_type: "central_bank_report",
            allowed_hosts: &["sama.gov.sa"],
            required_terms: &["report", "stability", "statistics", "publication", "تقرير"],
            allow_pages: true,
        },
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn keeps_sama_publications() {
        let rows = super::parse(br#"<a href='/en-US/Publications/AnnualReport/Annual_Report_2025.pdf'>Annual Report</a>"#, super::LISTINGS[0]).unwrap();
        assert_eq!(rows[0].issuer, "Saudi Central Bank");
    }
}
