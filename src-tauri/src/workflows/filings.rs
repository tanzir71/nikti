//! A trigger observes filings, not individual XBRL facts or refresh timestamps.
use super::{draft::Draft, err};
use crate::{
    models::reference_links,
    runtime::{run_integrity::Sources, watchlist_sync::identifier},
    sources::{connector::SourceQuery, sync::run_source},
};
use rusqlite::{Connection, params};
use std::collections::{BTreeMap, BTreeSet};
use tokio_util::sync::CancellationToken;

const SEC: &str = "sec_edgar";

pub(super) fn cursor(db: &Connection, d: &Draft) -> rusqlite::Result<String> {
    db.query_row(
        "SELECT json_group_array(key) FROM (
            SELECT DISTINCT json_array(f.entity_id, f.source_id, json_extract(f.extra_json, '$.form'),
                coalesce(nullif(json_extract(f.extra_json, '$.accn'), ''), f.source_document_id)) AS key
            FROM fact_claims f JOIN entities e ON e.id=f.entity_id
            WHERE e.in_portfolio=1 AND f.active=1 AND f.provenance='sourced'
              AND (?1 IS NULL OR f.entity_id=?1)
              AND json_extract(f.extra_json,'$.form') IN (SELECT value FROM json_each(?2))
            ORDER BY key)",
        params![d.entity_id,serde_json::json!(&d.forms).to_string()],
        |row|row.get(0),
    )
}

pub(super) fn has_arrivals(old: &str, new: &str) -> rusqlite::Result<bool> {
    let decode = |s: &str| serde_json::from_str::<BTreeSet<String>>(s).map_err(super::sql_error);
    // A previous row-number cursor cannot distinguish a refresh from a filing.
    // Establish a baseline on transition instead of announcing the whole archive.
    if old.parse::<i64>().is_ok() {
        return Ok(false);
    }
    Ok(!decode(new)?.is_subset(&decode(old)?))
}

/// Shared by workflows due in the same tick. Do not hold the portfolio
/// connection over HTTP, and never use a private name as a search term.
#[derive(Default)]
pub(super) struct Batch {
    results: BTreeMap<String, Result<(), String>>,
}

impl Batch {
    pub(super) fn refresh(&mut self, sources: Sources<'_>, d: &Draft) -> Result<(), String> {
        let db = sources.portfolio;
        let (Some(reference), Some(http)) = (
            super::cached::reference(db, sources.reference),
            sources.http,
        ) else {
            return Ok(());
        };
        if !crate::egress::started()
            || crate::opendata::offline(reference)?
            || !crate::opendata::source_enabled(reference, SEC)?
        {
            return Ok(());
        }
        let workspace = db.active_workspace();
        let holdings = db
            .with_connection(|conn| {
                let mut q = conn.prepare(
                    "SELECT id FROM entities WHERE in_portfolio=1 AND (?1 IS NULL OR id=?1)",
                )?;
                q.query_map([&d.entity_id], |r| r.get::<_, String>(0))?
                    .collect::<rusqlite::Result<BTreeSet<_>>>()
            })
            .map_err(err)?;
        let targets = reference_links::current(db)?
            .into_iter()
            .filter(|link| link.source_id == SEC && holdings.contains(&link.entity_id))
            .filter_map(|link| identifier(SEC, &link.public_id))
            .collect::<BTreeSet<_>>();
        if targets.is_empty() {
            return Ok(());
        }
        let cancel = CancellationToken::new();
        let mut changed = false;
        let mut error = None;
        for code in targets {
            if db.active_workspace() != workspace {
                return Err("Workspace changed during the filing refresh.".into());
            }
            if crate::opendata::offline(reference)?
                || !crate::opendata::source_enabled(reference, SEC)?
            {
                return Err("Company filings were turned off during the refresh.".into());
            }
            let status = self.results.entry(code.clone()).or_insert_with(|| {
                let query = SourceQuery {
                    entity: Some(code),
                    start_date: None,
                    end_date: None,
                    force_refresh: false,
                    offline: false,
                };
                let result = tauri::async_runtime::block_on(run_source(
                    reference, http, SEC, &query, &cancel,
                ))
                .map_err(err)?;
                if let Some(reason) = result.check.not_checked_reason.clone() {
                    return Err(reason);
                }
                changed = true;
                Ok(())
            });
            if let Err(reason) = status {
                error.get_or_insert_with(|| reason.clone());
            }
        }
        if db.active_workspace() != workspace {
            return Err("Workspace changed during the filing refresh.".into());
        }
        if changed {
            reference_links::refresh(db, reference)?;
        }
        // Never advance the cursor on a partial refresh. The saved failure
        // includes a retry action, and successfully fetched records stay cached.
        match error {
            Some(reason) => Err(reason),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_new_accessions_trigger_a_run() {
        assert!(!has_arrivals(r#"["a","b"]"#, r#"["a"]"#).unwrap());
        assert!(!has_arrivals(r#"["a","b"]"#, r#"["b","a"]"#).unwrap());
        assert!(has_arrivals(r#"["a"]"#, r#"["a","b"]"#).unwrap());
        assert!(!has_arrivals("152", r#"["a"]"#).unwrap());
    }
}
