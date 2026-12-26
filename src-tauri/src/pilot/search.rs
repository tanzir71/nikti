//! The sole input Pilot can submit is an explicitly reviewed, public search.
//! Never retain a page-provided value, hidden input, token, or form contents.
use super::*;
use dom_query::Document;

fn field(name: &str) -> bool {
    matches!(
        name,
        "q" | "query" | "search" | "term" | "keyword" | "keywords" | "searchTerm"
    )
}

pub(super) fn form(doc: &Document, source: &Url) -> Option<Value> {
    if !doc
        .select("base[href], [form], [formaction], [formmethod]")
        .is_empty()
    {
        return None;
    }
    let mut candidate = None;
    for form in doc.select("form").iter().take(32) {
        if form
            .attr("method")
            .is_some_and(|m| !m.trim().eq_ignore_ascii_case("get"))
            || form.attr("target").is_some()
            || !form
                .select(
                    "textarea,select,button[name],input[disabled],input[readonly],input[hidden]",
                )
                .is_empty()
        {
            continue;
        }
        let input = form.select("input");
        if input.length() != 1
            || !input
                .attr("type")
                .is_some_and(|t| t.eq_ignore_ascii_case("search"))
        {
            continue;
        }
        let Some(name) = input.attr("name") else {
            continue;
        };
        if !field(name.as_ref()) {
            continue;
        }
        let mut current = source.clone();
        current.set_query(None);
        let raw = form.attr("action").unwrap_or_default();
        let Ok(action) = current.join(&raw) else {
            continue;
        };
        if action.origin() != source.origin()
            || read::address(action.as_str()).is_err()
            || !search_path(&action)
        {
            continue;
        }
        // Several different search forms could mean a different register.
        let data = json!({"action":action.as_str(),"name":name.to_string()});
        if candidate.as_ref().is_some_and(|prior| prior != &data) {
            return None;
        }
        candidate = Some(data);
    }
    candidate
}

fn search_path(url: &Url) -> bool {
    let path = url.path().trim_end_matches('/').to_ascii_lowercase();
    let last = path.rsplit('/').next().unwrap_or("");
    matches!(
        last,
        "search"
            | "search.html"
            | "search.aspx"
            | "search.php"
            | "filings"
            | "reports"
            | "register"
            | "records"
            | "companies"
    )
}

fn target(action: &str, name: &str, term: &str) -> Result<Url, String> {
    let mut url = read::address(action)?;
    if !field(name)
        || !search_path(&url)
        || term.trim() != term
        || !(2..=100).contains(&term.chars().count())
        || !term
            .chars()
            .all(|c| c.is_alphanumeric() || " -.,&()'".contains(c))
        || !term.chars().any(char::is_alphabetic)
        || read::sensitive(term)
    {
        return Err("Enter a public company name or filing title. Never enter credentials or personal information.".into());
    }
    url.query_pairs_mut().append_pair(name, term);
    if url.as_str().len() > 2048 {
        return Err("Search address is too long.".into());
    }
    Ok(url)
}

/// Reconstruct the only allowed query from the observed form. A URL typed
/// into the general address field cannot grant search permissions.
pub(super) fn proposed(result: &Value, term: &str) -> Result<Url, String> {
    let form = &result["search"];
    let action = form["action"].as_str().ok_or("No supported search form.")?;
    let field = form["name"].as_str().ok_or("Unknown search field.")?;
    let next = target(action, field, term)?;
    let origin = source(result["source"].as_str().ok_or("Missing search origin.")?)?;
    if origin.origin() != next.origin() {
        return Err("Search would leave the approved host.".into());
    }
    Ok(next)
}

/// Only for going back to a saved page, never for authorizing a new read.
pub(super) fn source(raw: &str) -> Result<Url, String> {
    if !raw.contains('?') {
        return read::address(raw);
    }
    let mut action = Url::parse(raw).map_err(err)?;
    let pairs = action.query_pairs().into_owned().collect::<Vec<_>>();
    let [(name, term)] = pairs.as_slice() else {
        return Err("Invalid saved search.".into());
    };
    action.set_query(None);
    let verified = target(action.as_str(), name, term)?;
    if verified.as_str() != raw {
        return Err("Invalid saved search address.".into());
    }
    Ok(verified)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_one_named_and_reviewed_search_is_accepted() {
        let url = Url::parse("https://example.org/filings").unwrap();
        let form_data = form(
            &Document::from(
                r#"<form action="/search"><input type="search" name="q" value="ignored"></form>"#,
            ),
            &url,
        )
        .unwrap();
        assert_eq!(
            form_data,
            json!({"action":"https://example.org/search","name":"q"})
        );
        let data = json!({"source":url.as_str(),"search":form_data});
        let target = proposed(&data, "Oil & Gas").unwrap();
        assert_eq!(target.as_str(), "https://example.org/search?q=Oil+%26+Gas");
        assert_eq!(source(target.as_str()).unwrap(), target);
        assert!(read::address(target.as_str()).is_err());
        assert!(proposed(&data, "password").is_err());
        assert!(proposed(&data, "606055").is_err());
        assert!(source("https://example.org/search?q=Acme&other=hidden").is_err());
        for form_html in [
            r#"<form method="post"><input type="search" name="q"></form>"#,
            r#"<form action="//other.example.org/search"><input type="search" name="q"></form>"#,
            r#"<form><input type="search" name="q"><input type="hidden" name="token"></form>"#,
            r#"<form><input type="password" name="q"></form>"#,
            r#"<form action="/pay"><input type="search" name="q"></form>"#,
        ] {
            assert!(form(&Document::from(form_html), &url).is_none());
        }
    }
}
