pub mod crsd;
pub mod ia;
pub mod mep;
pub mod sama_pubs;
pub mod uqn;

use std::collections::BTreeSet;

use regex::Regex;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListedDocument {
    pub logical_id: String,
    pub title: String,
    pub url: String,
    pub canonical_url: String,
    pub issuer: String,
    pub doc_type: String,
    pub language: String,
    pub format: String,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct ListingPolicy<'a> {
    pub issuer: &'a str,
    pub doc_type: &'a str,
    pub allowed_hosts: &'a [&'a str],
    pub required_terms: &'a [&'a str],
    pub allow_pages: bool,
}

pub(crate) fn parse_listing(
    body: &[u8],
    listing_url: &str,
    policy: ListingPolicy<'_>,
) -> Result<Vec<ListedDocument>, String> {
    let html = std::str::from_utf8(body).map_err(|error| error.to_string())?;
    let base = url::Url::parse(listing_url).map_err(|error| error.to_string())?;
    let anchors = Regex::new(r#"(?is)<a\b[^>]*?href\s*=\s*[\"']([^\"']+)[\"'][^>]*>(.*?)</a>"#)
        .map_err(|error| error.to_string())?;
    let tags = Regex::new(r"(?is)<[^>]+>").map_err(|error| error.to_string())?;
    let mut seen = BTreeSet::new();
    let mut documents = Vec::new();
    for captures in anchors.captures_iter(html) {
        let raw_url = decode_html(captures.get(1).expect("URL capture").as_str());
        if raw_url.starts_with('#')
            || raw_url.starts_with("javascript:")
            || raw_url.starts_with("mailto:")
        {
            continue;
        }
        let Ok(url) = url::Url::parse(&raw_url).or_else(|_| base.join(&raw_url)) else {
            continue;
        };
        if !matches!(url.scheme(), "http" | "https")
            || !url.host_str().is_some_and(|host| {
                policy
                    .allowed_hosts
                    .iter()
                    .any(|allowed| host == *allowed || host.ends_with(&format!(".{allowed}")))
            })
        {
            continue;
        }
        let lower_path = url.path().to_ascii_lowercase();
        if lower_path.contains("/_layouts/") || lower_path.contains("/_vti_bin/") {
            continue;
        }
        let format = lower_path
            .rsplit_once('.')
            .map(|(_, extension)| extension)
            .filter(|extension| matches!(*extension, "pdf" | "doc" | "docx" | "xls" | "xlsx"))
            .unwrap_or("page");
        if format == "page" && !policy.allow_pages {
            continue;
        }
        let title_html = captures.get(2).expect("title capture").as_str();
        let title = clean_text(&tags.replace_all(title_html, " "));
        let searchable = format!("{} {}", title.to_lowercase(), lower_path);
        if !policy.required_terms.is_empty()
            && !policy
                .required_terms
                .iter()
                .any(|term| searchable.contains(&term.to_lowercase()))
        {
            continue;
        }
        let canonical_url = canonicalise(url);
        if !seen.insert(canonical_url.clone()) {
            continue;
        }
        let fallback = canonical_url
            .rsplit('/')
            .find(|part| !part.is_empty())
            .unwrap_or("document");
        let title = if title.is_empty() {
            fallback.replace(['-', '_', '+'], " ")
        } else {
            title
        };
        documents.push(ListedDocument {
            logical_id: format!("{}:{}", policy.doc_type, slug(&canonical_url)),
            language: if has_arabic(&title) || lower_path.contains("/ar/") {
                "ar".into()
            } else {
                "en".into()
            },
            title,
            url: canonical_url.clone(),
            canonical_url,
            issuer: policy.issuer.into(),
            doc_type: policy.doc_type.into(),
            format: format.into(),
        });
    }
    documents.sort_by(|left, right| left.url.cmp(&right.url));
    Ok(documents)
}

fn canonicalise(mut url: url::Url) -> String {
    url.set_fragment(None);
    if url
        .query_pairs()
        .any(|(key, _)| matches!(key.as_ref(), "download" | "file" | "id"))
    {
        let kept = url
            .query_pairs()
            .filter(|(key, _)| matches!(key.as_ref(), "download" | "file" | "id"))
            .map(|(key, value)| (key.into_owned(), value.into_owned()))
            .collect::<Vec<_>>();
        url.set_query(None);
        url.query_pairs_mut().extend_pairs(kept);
    } else {
        url.set_query(None);
    }
    url.to_string()
}

fn clean_text(value: &str) -> String {
    decode_html(value)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn decode_html(value: &str) -> String {
    value
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
}

fn slug(value: &str) -> String {
    use sha2::Digest;
    let digest = sha2::Sha256::digest(value.as_bytes());
    hex::encode(&digest[..12])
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
    fn parser_deduplicates_and_rejects_sharepoint_internals() {
        let html = br#"
          <a href='/reports/Annual-Report-2025.pdf?download=1&utm=x'>Annual report</a>
          <a href='/reports/Annual-Report-2025.pdf?download=1'>Annual report copy</a>
          <a href='/_layouts/15/listform.aspx'>Internal</a>
          <a href='https://evil.example/report.pdf'>Wrong host</a>
        "#;
        let rows = parse_listing(
            html,
            "https://example.gov.sa/reports",
            ListingPolicy {
                issuer: "Example",
                doc_type: "report",
                allowed_hosts: &["example.gov.sa"],
                required_terms: &["report"],
                allow_pages: false,
            },
        )
        .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(
            rows[0].url,
            "https://example.gov.sa/reports/Annual-Report-2025.pdf?download=1"
        );
    }
}
