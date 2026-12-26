use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GovernmentDocumentLink {
    pub url: String,
    pub title: String,
    pub doc_type: String,
    pub period: Option<String>,
    pub language: String,
}

pub fn discover(listing_url: &str, body: &[u8]) -> Result<Vec<GovernmentDocumentLink>, String> {
    super::challenge::detect("text/html", body, false)
        .map(|challenge| {
            Err(format!(
                "government document listing returned a challenge: {challenge:?}"
            ))
        })
        .unwrap_or(Ok(()))?;
    let html = std::str::from_utf8(body).map_err(|error| error.to_string())?;
    let base = url::Url::parse(listing_url).map_err(|error| error.to_string())?;
    static LINK: OnceLock<Regex> = OnceLock::new();
    let link = LINK.get_or_init(|| {
        Regex::new(r#"(?is)<a\b[^>]*href\s*=\s*["']([^"']+\.pdf(?:\?[^"']*)?)["'][^>]*>(.*?)</a>"#)
            .unwrap()
    });
    let mut links = Vec::new();
    for captures in link.captures_iter(html) {
        let href = captures.get(1).unwrap().as_str().replace("&amp;", "&");
        let Ok(url) = base.join(&href) else {
            continue;
        };
        let title = captures
            .get(2)
            .map(|value| strip_tags(value.as_str()))
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| {
                url.path_segments()
                    .and_then(Iterator::last)
                    .unwrap_or("Document")
                    .into()
            });
        let combined = format!("{title} {}", url.path());
        let language = if url.path().to_ascii_lowercase().contains("/ar/") {
            "ar".into()
        } else {
            "en".into()
        };
        links.push(GovernmentDocumentLink {
            url: url.into(),
            title,
            doc_type: classify(&combined).into(),
            period: period(&combined),
            language,
        });
    }
    links.sort_by(|left, right| left.url.cmp(&right.url));
    links.dedup_by(|left, right| left.url == right.url);
    Ok(links)
}

fn classify(value: &str) -> &'static str {
    let lower = value.to_ascii_lowercase();
    if lower.contains("pre-budget") || lower.contains("prebudget") {
        "pre_budget_statement"
    } else if lower.contains("mid-year") || lower.contains("mid-bud") {
        "mid_year_report"
    } else if lower.contains("end of the year") || lower.contains("year-end") {
        "year_end_report"
    } else if lower.contains("budget statement") || lower.contains("budgetstatementdocs") {
        "budget_statement"
    } else if Regex::new(r"(?i)(?:^|[/ _-])info[_ -]*q?[1-4]")
        .unwrap()
        .is_match(value)
    {
        "quarterly_infographic"
    } else if Regex::new(r"(?i)(?:^|[/ _-])q[1-4](?:[^0-9]|$)")
        .unwrap()
        .is_match(value)
    {
        "quarterly_performance"
    } else {
        "other"
    }
}

fn period(value: &str) -> Option<String> {
    static YEAR_QUARTER: OnceLock<Regex> = OnceLock::new();
    static YEAR: OnceLock<Regex> = OnceLock::new();
    let lower = value.to_ascii_lowercase();
    let year = YEAR
        .get_or_init(|| Regex::new(r"20\d{2}").unwrap())
        .find(&lower)?
        .as_str();
    let quarter = YEAR_QUARTER
        .get_or_init(|| Regex::new(r"(?i)q([1-4])").unwrap())
        .captures(&lower)
        .and_then(|captures| captures.get(1));
    Some(quarter.map_or_else(
        || year.into(),
        |quarter| format!("{year}-Q{}", quarter.as_str()),
    ))
}

fn strip_tags(value: &str) -> String {
    static TAG: OnceLock<Regex> = OnceLock::new();
    TAG.get_or_init(|| Regex::new(r"(?is)<[^>]+>").unwrap())
        .replace_all(value, " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn classifies_irregular_mof_names() {
        let links = discover("https://www.mof.gov.sa/en/financialreport/2026/Pages/default.aspx", br#"<a href="../Documents/Q2%20Eng%202026%20V10.pdf">Q2 of FY 2026</a><a href="/en/budget/Documents/BTM-Bud-E-FY2026.pdf">Pre-Budget Statement</a>"#).unwrap();
        assert_eq!(links[0].doc_type, "pre_budget_statement");
        assert!(
            links
                .iter()
                .any(|link| link.period.as_deref() == Some("2026-Q2"))
        );
    }
}
