use super::{ListedDocument, ListingPolicy, parse_listing};

pub const ANNOUNCEMENTS_URL: &str =
    "https://crsd.gov.sa/en/MediaCenter/Announcements/Pages/default.aspx";

/// Parses only public announcements and directly referenced decision PDFs. It
/// intentionally never submits the decisions form or calls SharePoint REST.
pub fn parse_announcements(body: &[u8]) -> Result<Vec<ListedDocument>, String> {
    parse_listing(
        body,
        ANNOUNCEMENTS_URL,
        ListingPolicy {
            issuer: "Committee for Resolution of Securities Disputes",
            doc_type: "enforcement_decision",
            allowed_hosts: &["crsd.gov.sa"],
            required_terms: &[
                "decision",
                "announcement",
                "convict",
                "violation",
                "قرار",
                "إعلان",
            ],
            allow_pages: true,
        },
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_reads_announcements_and_direct_pdfs() {
        let rows = super::parse_announcements(br#"
          <a href='/en/MediaCenter/Announcements/Pages/final-decision.aspx'>Final decision announcement</a>
          <a href='/en/AppealsCommittee/Decisions/Documents/2273-En.pdf'>Decision 2273</a>
          <a href='/_vti_bin/listdata.svc/Decisions'>Decision API</a>
          <form action='/en/AppealsCommittee/Decisions/Pages/default.aspx'></form>
        "#).unwrap();
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|row| !row.url.contains("_vti_bin")));
    }
}
