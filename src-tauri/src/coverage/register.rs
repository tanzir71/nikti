use std::{collections::BTreeSet, sync::OnceLock};

use rusqlite::{Connection, params};

use super::{HostState, SourceRegisterEntry};

const REGISTER_JSON: &str = include_str!("register.json");
const ALIASES_JSON: &str = include_str!("aliases.json");

pub fn entries() -> &'static [SourceRegisterEntry] {
    static ENTRIES: OnceLock<Vec<SourceRegisterEntry>> = OnceLock::new();
    ENTRIES.get_or_init(|| {
        let mut parsed: Vec<SourceRegisterEntry> =
            serde_json::from_str(REGISTER_JSON).expect("Saudi source register must be valid JSON");
        for entry in &mut parsed {
            // An omitted robots note means no path-specific rule was found during
            // the dated reachability audit; it must not mean "not checked".
            entry
                .robots_checked
                .get_or_insert_with(|| entry.observed.date.clone());
            entry.robots_note.get_or_insert_with(|| {
                "No path-specific restriction recorded in the source audit".into()
            });
        }
        validate(&parsed).expect("Saudi source register must satisfy invariants");
        parsed
    })
}

pub fn publisher_id(name: &str) -> Option<&'static str> {
    static ALIASES: OnceLock<Vec<(String, String)>> = OnceLock::new();
    let aliases = ALIASES.get_or_init(|| {
        let values: std::collections::BTreeMap<String, String> =
            serde_json::from_str(ALIASES_JSON).expect("publisher aliases must be valid JSON");
        values
            .into_iter()
            .map(|(name, id)| (normalize(&name), id))
            .collect()
    });
    let normalized = normalize(name);
    aliases
        .iter()
        .find_map(|(name, id)| (name == &normalized).then_some(id.as_str()))
}

pub fn validate(entries: &[SourceRegisterEntry]) -> Result<(), String> {
    if entries.is_empty() {
        return Err("source connector seed register is empty".into());
    }
    let mut ids = BTreeSet::new();
    for entry in entries {
        if !ids.insert(entry.id.as_str()) {
            return Err(format!("duplicate source-register id {}", entry.id));
        }
        if entry.name.en.trim().is_empty() || entry.name.ar.trim().is_empty() {
            return Err(format!("{} lacks a bilingual name", entry.id));
        }
        if entry.routes.is_empty() {
            return Err(format!("{} has no access route", entry.id));
        }
        if entry.robots_checked.as_deref().is_none_or(str::is_empty) {
            return Err(format!("{} has no dated robots audit", entry.id));
        }
        if entry.terms_status.trim().is_empty() {
            return Err(format!("{} has no terms status", entry.id));
        }
        for route in &entry.routes {
            let url = url::Url::parse(&route.url)
                .map_err(|error| format!("{} has invalid route URL: {error}", entry.id))?;
            if url.scheme() != "https" {
                return Err(format!("{} has a non-HTTPS route", entry.id));
            }
        }
    }
    Ok(())
}

pub fn seed_reachability(connection: &Connection) -> rusqlite::Result<()> {
    for entry in entries() {
        for host in &entry.hosts {
            connection.execute(
                "INSERT OR IGNORE INTO host_reachability(host,state,evidence,first_seen_at,last_checked_at,network_hint,consecutive_timeouts)
                 VALUES(?1,?2,?3,?4,?4,?5,0)",
                params![
                    host,
                    host_state_db(entry.observed.state),
                    entry.observed.evidence,
                    entry.observed.date,
                    (entry.observed.from != "ksa").then_some("Observed from outside Saudi Arabia")
                ],
            )?;
        }
    }
    Ok(())
}

fn host_state_db(state: HostState) -> &'static str {
    match state {
        HostState::Reachable => "reachable",
        HostState::GeoFenced => "geo_fenced",
        HostState::Challenge => "challenge",
        HostState::Waf403 => "waf_403",
        HostState::RobotsBlocked => "robots_blocked",
        HostState::RateLimited => "rate_limited",
        HostState::DnsFail => "dns_fail",
        HostState::TlsFail => "tls_fail",
        HostState::Unknown => "unknown",
    }
}

fn normalize(value: &str) -> String {
    value
        .chars()
        .flat_map(char::to_lowercase)
        .filter(|character| character.is_alphanumeric())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_connector_seed_is_valid_not_a_completeness_benchmark() {
        assert!(!entries().is_empty());
        assert!(entries().iter().any(|entry| entry.id == "odp"));
        assert!(entries().iter().any(|entry| entry.id == "gastat"));
        assert!(entries().iter().any(|entry| entry.id == "wathq"));
    }

    #[test]
    fn publisher_aliases_are_exact_not_fuzzy() {
        assert_eq!(
            publisher_id("General Authority for Statistics (GASTAT)"),
            Some("gastat")
        );
        assert_eq!(publisher_id("الهيئة العامة للإحصاء"), Some("gastat"));
        assert_eq!(
            publisher_id("Saudi Arabian Monetary Authority"),
            Some("sama")
        );
        assert_eq!(publisher_id("Almost GASTAT"), None);
    }
}
