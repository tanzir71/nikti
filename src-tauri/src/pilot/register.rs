//! Literal labels for register previews. Never use these fields to choose an
//! address, approve a request, calculate figures, or enforce download limits.
use chrono::NaiveDate;
use dom_query::{Document, NodeId};
use regex::Regex;
use serde_json::{Value, json};
use std::{collections::HashMap, sync::LazyLock};

static DATE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:[0-9]{1,4}[-./][0-9]{1,2}[-./][0-9]{1,4}|[0-9]{1,2} [a-z]{3,9} [0-9]{4}|[a-z]{3,9} [0-9]{1,2},? [0-9]{4})$").unwrap()
});
static SIZE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^[0-9]+(?:[.,][0-9]+)* ?(?:bytes?|[kmgt]i?b|b)$").unwrap());

pub(super) struct Labels {
    pub document: Option<String>,
    pub issuer: Option<String>,
    pub filed: Option<String>,
    pub size: Option<String>,
}

// Only accept rectangular tables with a single unambiguous link per row.
// Match by DOM node. Even two links with the same URL may have different labels.
pub(super) fn labels(doc: &Document) -> HashMap<NodeId, Labels> {
    let mut found = HashMap::new();
    let mut remaining = 500;
    for table in doc.select("table").iter().take(32) {
        if !table.select("tr table, [rowspan], [colspan]").is_empty() {
            continue;
        }
        let rows = table.select("tr");
        let mut rows = rows.iter();
        let Some(header) = rows.next() else { continue };
        let cells = header.select("th, td");
        if cells.length() > 24 || !header.select("td").is_empty() {
            continue;
        }
        let names = cells
            .iter()
            .map(|c| c.text().trim().to_ascii_lowercase())
            .collect::<Vec<_>>();
        let column = |aliases: &[&str]| {
            let mut indices = names
                .iter()
                .enumerate()
                .filter(|(_, name)| aliases.contains(&name.as_str()))
                .map(|(i, _)| i);
            let index = indices.next()?;
            indices.next().is_none().then_some(index)
        };
        let filed = column(&["filed", "filing date", "date filed"]);
        let size = column(&["size", "file size"]);
        let document = column(&[
            "document",
            "document name",
            "document title",
            "title",
            "filing",
            "report",
            "description",
            "form type",
            "filing type",
        ]);
        let issuer = column(&["company", "company name", "issuer", "registrant"]);
        if filed.is_none() && size.is_none() && document.is_none() && issuer.is_none() {
            continue;
        }
        for row in rows {
            if remaining == 0 {
                return found;
            }
            remaining -= 1;
            let links = row.select("a[href]");
            let [anchor] = links.nodes() else { continue };
            let cells = row.select("th, td");
            if cells.length() != names.len() {
                continue;
            }
            let field = |index: Option<usize>, pattern: &Regex| {
                let cell = cells.iter().nth(index?)?;
                let text = cell.text();
                if text.len() > 64 || !cell.select("a").is_empty() {
                    return None;
                }
                let label = text.split_whitespace().collect::<Vec<_>>().join(" ");
                pattern.is_match(&label).then_some(label)
            };
            let plain = |index: Option<usize>| {
                let cell = cells.iter().nth(index?)?;
                if !cell.select("a").is_empty() {
                    return None;
                }
                let text = cell.text();
                let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
                (!text.is_empty()
                    && text.chars().count() <= 160
                    && !super::read::sensitive(&text)
                    && !text.chars().any(|c| {
                        c.is_control()
                            || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
                    }))
                .then_some(text)
            };
            found.insert(
                anchor.id,
                Labels {
                    document: plain(document),
                    issuer: plain(issuer),
                    filed: field(filed, &DATE),
                    size: field(size, &SIZE),
                },
            );
        }
    }
    found
}

fn filed_date(text: &str) -> Option<NaiveDate> {
    // Never guess whether a short numeric date has the day or month first.
    if !text.contains(' ')
        && !text
            .as_bytes()
            .get(..4)
            .is_some_and(|year| year.iter().all(u8::is_ascii_digit))
    {
        return None;
    }
    [
        "%Y-%m-%d",
        "%Y/%m/%d",
        "%Y.%m.%d",
        "%d %b %Y",
        "%d %B %Y",
        "%b %d, %Y",
        "%B %d, %Y",
        "%b %d %Y",
        "%B %d %Y",
    ]
    .iter()
    .find_map(|pattern| NaiveDate::parse_from_str(text, pattern).ok())
}

static ANNUAL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(?:annual\s+(?:report|filing)s?|(?:form\s+)?(?:10[- ]?k|20[- ]?f|40[- ]?f))\b",
    )
    .unwrap()
});
static YEAR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(?:19|20)\d{2}\b").unwrap());
static RECENT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b(?:latest|newest|most recent)\b").unwrap());
static RELATED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"(?i)\b(?:amend(?:ment|ed)|draft|summary|supplement|quarterly|interim|notice|presentation|proxy|sustainability)\b|(?:10[- ]?k|20[- ]?f|40[- ]?f)[/-]a\b"
).unwrap()
});

fn words(text: &str) -> String {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join(" ")
}

// A display hint, never a choice or approval. Compare only explicit dates on
// this page, within a single series. An omitted year or issuer is not inferred
// from a URL, file order or a model's output.
pub(super) fn suggestion(goal: &str, page: &Value) -> Option<Value> {
    if page["limited"] == true || !ANNUAL.is_match(goal) || RELATED.is_match(goal) {
        return None;
    }
    let years = YEAR.find_iter(goal).map(|m| m.as_str()).collect::<Vec<_>>();
    let recent = RECENT.is_match(goal);
    if years.len() > 1 || (recent && !years.is_empty()) || (!recent && years.is_empty()) {
        return None;
    }
    let links = page["links"].as_array()?;
    let form = |text: &str| {
        let label = words(text).replace(' ', "");
        ["10k", "20f", "40f"]
            .into_iter()
            .find(|code| label.contains(*code))
    };
    let requested_form = form(goal);
    let qualified = links
        .iter()
        .any(|link| link["kind"] != "page" && link["issuer"].is_string());
    let mut choices = Vec::new();
    let mut series = None;
    let goal_words = format!(" {} ", words(goal));
    for (index, link) in links.iter().enumerate() {
        if link["kind"] == "page" {
            continue;
        }
        let title = link["title"].as_str()?;
        if !ANNUAL.is_match(title) || RELATED.is_match(title) {
            continue;
        }
        if requested_form.is_some() && requested_form != form(title) {
            continue;
        }
        if super::read::sensitive(title)
            || title.chars().any(|c| {
                c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
            })
        {
            return None;
        }
        if let Some(year) = years.first() {
            let mut printed = YEAR.find_iter(title);
            if !printed.next().is_some_and(|m| m.as_str() == *year) || printed.next().is_some() {
                continue;
            }
        }

        let issuer = link["issuer"].as_str().map(words);
        if qualified && issuer.is_none() {
            return None;
        }
        if let Some(name) = issuer.as_deref() {
            if name.is_empty() || !goal_words.contains(&format!(" {name} ")) {
                continue;
            }
        }
        // Decline to rank unrelated reports simply because two rows have dates.
        let series_name = words(&YEAR.replace_all(title, " "));
        let key = (issuer, series_name);
        if series.as_ref().is_some_and(|previous| previous != &key) {
            return None;
        }
        series = Some(key);
        let date = if recent {
            Some(filed_date(link["filed"].as_str()?)?)
        } else {
            None
        };
        choices.push((date, index));
    }
    choices.sort_unstable();
    let (date, index) = choices.pop()?;
    if choices
        .last()
        .is_some_and(|(previous, _)| *previous == date)
    {
        return None;
    }
    let reason = if recent {
        "Most recent filing date among matching reports on this page"
    } else {
        "Annual report title matches the requested year"
    };
    Some(json!({"index":index,"reason":reason}))
}

#[cfg(test)]
mod tests {
    use super::*;
    const GOAL: &str = "Get Meridia's latest annual report and compare it with last year's.";
    fn page() -> Value {
        json!({"links":[
            {"title":"Annual report 2024","filed":"May 7, 2025"},
            {"title":"Quarterly report","filed":"2026-09-30"},
            {"title":"Annual report 2025","filed":"18 Dec 2025"},
            {"title":"Annual report 2025 supplement","filed":"2026-01-08"}
        ]})
    }

    #[test]
    fn dates_not_source_order_and_only_the_requested_period() {
        let mut data = page();
        assert_eq!(suggestion(GOAL, &data).unwrap()["index"], 2);
        assert_eq!(
            suggestion("Find the 2024 annual report", &data).unwrap()["index"],
            0
        );
        data["links"][0]["filed"] = json!("2026-01-01");
        assert_eq!(suggestion(GOAL, &data).unwrap()["index"], 0);
        assert!(suggestion("Find the latest 10-K", &data).is_none());
        assert!(suggestion("Get a document", &data).is_none());
        assert!(suggestion("Compare the 2024 and 2025 annual reports", &data).is_none());
    }

    #[test]
    fn no_hint_for_ties_missing_or_ambiguous_dates_mixed_series_or_partial_pages() {
        for filed in [
            json!("2025-12-18"),
            json!("04/05/2026"),
            json!("01-02-03"),
            json!("31 Feb 2026"),
            Value::Null,
        ] {
            let mut data = page();
            data["links"][0]["filed"] = filed;
            assert!(suggestion(GOAL, &data).is_none());
        }
        let mut data = page();
        data["links"][2]["title"] = json!("Another company annual report 2025");
        assert!(suggestion(GOAL, &data).is_none());
        let mut data = page();
        data["limited"] = json!(true);
        assert!(suggestion(GOAL, &data).is_none());
    }
}
