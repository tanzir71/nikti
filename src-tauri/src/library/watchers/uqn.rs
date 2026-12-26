use super::{ListedDocument, ListingPolicy, parse_listing};

pub const LISTING_URL: &str = "https://uqn.gov.sa/";

pub fn parse(body: &[u8]) -> Result<Vec<ListedDocument>, String> {
    parse_listing(
        body,
        LISTING_URL,
        ListingPolicy {
            issuer: "Umm Al-Qura Official Gazette",
            doc_type: "official_gazette",
            allowed_hosts: &["uqn.gov.sa"],
            required_terms: &[
                "law",
                "decree",
                "decision",
                "issue",
                "نظام",
                "مرسوم",
                "قرار",
                "العدد",
            ],
            allow_pages: true,
        },
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn recognises_arabic_gazette_links() {
        let rows = super::parse("<a href='/issues/5050.pdf'>العدد 5050</a>".as_bytes()).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].language, "ar");
    }
}
