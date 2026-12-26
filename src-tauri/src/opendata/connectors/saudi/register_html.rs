use chrono::Utc;
use regex::Regex;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::OnceLock;

use crate::index::database::Database;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistryEntry {
    pub key: String,
    pub name_en: Option<String>,
    pub name_ar: Option<String>,
    pub category: Option<String>,
    pub licence_no: Option<String>,
    pub status: Option<String>,
    pub cells: Vec<String>,
}

pub fn parse_table(body: &[u8]) -> Result<Vec<RegistryEntry>, String> {
    super::challenge::detect("text/html", body, false)
        .map(|challenge| Err(format!("register returned a challenge page: {challenge:?}")))
        .unwrap_or(Ok(()))?;
    let html = std::str::from_utf8(body).map_err(|error| error.to_string())?;
    static ROW: OnceLock<Regex> = OnceLock::new();
    static CELL: OnceLock<Regex> = OnceLock::new();
    static DATA_CELL: OnceLock<Regex> = OnceLock::new();
    let row = ROW.get_or_init(|| Regex::new(r"(?is)<tr\b[^>]*>(.*?)</tr>").unwrap());
    let cell = CELL.get_or_init(|| Regex::new(r"(?is)<t[dh]\b[^>]*>(.*?)</t[dh]>").unwrap());
    let data_cell=DATA_CELL.get_or_init(||Regex::new(r"(?i)<td\b").unwrap());
    let mut output = Vec::new();
    for captures in row.captures_iter(html) {
        // Publisher-specific column names need not be in our heading lexicon.
        // A header-only row is never a registered organisation.
        if !data_cell.is_match(captures.get(1).unwrap().as_str()) {continue;}
        let cells = cell
            .captures_iter(captures.get(1).unwrap().as_str())
            .filter_map(|capture| capture.get(1))
            .map(|cell| clean_html(cell.as_str()))
            .filter(|value| !value.is_empty())
            .collect::<Vec<_>>();
        if cells.is_empty() || cells.iter().all(|value| is_heading(value)) {
            continue;
        }
        let name = cells
            .iter()
            .find(|value| value.chars().any(char::is_alphabetic))
            .cloned();
        let Some(name) = name else {
            continue;
        };
        output.push(entry(name, cells));
    }
    if output.is_empty() {
        return Err("register page contained no data rows".into());
    }
    Ok(output)
}

pub fn parse_list(body: &[u8], category: &str) -> Result<Vec<RegistryEntry>, String> {
    super::challenge::detect("text/html", body, false)
        .map(|challenge| Err(format!("register returned a challenge page: {challenge:?}")))
        .unwrap_or(Ok(()))?;
    let html = std::str::from_utf8(body).map_err(|error| error.to_string())?;
    static ITEM: OnceLock<Regex> = OnceLock::new();
    let item = ITEM.get_or_init(|| {
        Regex::new(r"(?is)<(?:li|h[2-6]|a)\b[^>]*>(.*?)</(?:li|h[2-6]|a)>").unwrap()
    });
    let mut output = item
        .captures_iter(html)
        .filter_map(|capture| capture.get(1))
        .map(|value| clean_html(value.as_str()))
        .filter(|value| value.chars().count() >= 3 && !is_navigation(value))
        .map(|name| {
            let mut value = entry(name.clone(), vec![name]);
            value.category = Some(category.into());
            value
        })
        .collect::<Vec<_>>();
    output.sort_by(|left, right| left.key.cmp(&right.key));
    output.dedup_by(|left, right| left.key == right.key);
    if output.is_empty() {
        return Err("register page contained no list entries".into());
    }
    Ok(output)
}

pub fn persist(
    database: &Database,
    registry_id: &str,
    snapshot_sha256: &str,
    entries: &[RegistryEntry],
) -> Result<usize, String> {
    let retrieved_at = Utc::now().timestamp();
    database.with_connection(|connection| {
        let transaction = connection.transaction()?;
        let mut inserted = 0usize;
        for entry in entries {
            inserted += transaction.execute(
                "INSERT OR IGNORE INTO registry_entries(registry_id,entry_key,name_en,name_ar,category,licence_no,status,raw_json,snapshot_sha256,retrieved_at)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
                params![registry_id,entry.key,entry.name_en,entry.name_ar,entry.category,entry.licence_no,entry.status,serde_json::to_string(&entry.cells).unwrap_or_else(|_| "[]".into()),snapshot_sha256,retrieved_at],
            )?;
        }
        transaction.commit()?;
        Ok(inserted)
    }).map_err(|error| error.to_string())
}

fn entry(name: String, cells: Vec<String>) -> RegistryEntry {
    let (name_en, name_ar) = if name
        .chars()
        .any(|character| ('\u{0600}'..='\u{06ff}').contains(&character))
    {
        (None, Some(name.clone()))
    } else {
        (Some(name.clone()), None)
    };
    let licence_no = cells
        .iter()
        .find(|value| {
            value.chars().filter(char::is_ascii_digit).count() >= 3
                && value
                    .chars()
                    .all(|character| character.is_ascii_alphanumeric() || "-/ ".contains(character))
        })
        .cloned();
    let status = cells
        .iter()
        .find(|value| {
            matches!(
                value.to_ascii_lowercase().as_str(),
                "active" | "registered" | "licensed"
            )
        })
        .cloned();
    let key = hex::encode(Sha256::digest(
        crate::runtime::public_detectors::normalize_entity_name(&name).as_bytes(),
    ));
    RegistryEntry {
        key,
        name_en,
        name_ar,
        category: None,
        licence_no,
        status,
        cells,
    }
}

fn clean_html(value: &str) -> String {
    static TAG: OnceLock<Regex> = OnceLock::new();
    let without_tags = TAG
        .get_or_init(|| Regex::new(r"(?is)<[^>]+>").unwrap())
        .replace_all(value, " ");
    without_tags
        .replace("&amp;", "&")
        .replace("&nbsp;", " ")
        .replace("&#160;", " ")
        .replace("&quot;", "\"")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn is_heading(value: &str) -> bool {
    matches!(
        value.to_ascii_lowercase().as_str(),
        "name" | "firm name" | "licence" | "license" | "status"
    )
}
fn is_navigation(value: &str) -> bool {
    matches!(
        value.to_ascii_lowercase().as_str(),
        "home" | "contact us" | "privacy" | "sitemap" | "read more"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_all_cma_table_cells_and_rejects_challenges() {
        let entries = parse_table(br#"<table><tr><th>Firm name</th><th>Licence</th></tr><tr><td>Example &amp; Co. CPAs</td><td>CPA-1234</td><td>Registered</td></tr></table>"#).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(
            entries[0].cells,
            ["Example & Co. CPAs", "CPA-1234", "Registered"]
        );
        assert!(
            parse_table(b"<html><script>TSPD()</script></html>")
                .unwrap_err()
                .contains("challenge")
        );
    }
}
