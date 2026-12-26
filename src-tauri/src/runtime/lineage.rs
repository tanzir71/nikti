//! Historical lineage consumes the saved check and its owning workflow only.
use super::{run, run_integrity};
use crate::{
    checks::{engine::CheckRun, snapshot::CheckSnapshot},
    contracts::FactClaim,
    index::database::Database,
};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use uuid::Uuid;

pub(crate) struct SavedCheck {
    pub check: CheckRun,
    pub snapshot: CheckSnapshot,
    pub workflow: Option<run::PersistedRun>,
}

pub(crate) fn load(db: &Database, reference: &str) -> Result<SavedCheck, String> {
    let reference_id = Uuid::parse_str(reference)
        .map_err(|_| "Historical lineage requires a saved check or workflow UUID")?;
    let reference = reference_id.to_string();
    let (direct, private): (bool, bool) = db.with_connection(|c| c.query_row(
        "SELECT EXISTS(SELECT 1 FROM check_runs WHERE id=?1), EXISTS(SELECT 1 FROM sqlite_master WHERE name='runs')", [&reference], |r| Ok((r.get(0)?,r.get(1)?))
    )).map_err(|e| e.to_string())?;
    let selected_workflow = if !direct && private {
        run::get(db, reference_id).map_err(|e| e.to_string())?
    } else {
        None
    };
    let selected_check = selected_workflow
        .as_ref()
        .map(|record| {
            run_integrity::saved_check(record)?
                .ok_or_else(|| String::from("Selected workflow has no completed Check output"))
        })
        .transpose()?;
    let lookup = selected_check
        .as_ref()
        .map(|c| c.id.as_str())
        .unwrap_or(&reference);
    let rows = db.with_connection(|c| {
        let mut stmt = c.prepare("SELECT id,run_id,scope,input_fingerprint,suite_payload,snapshot,outcome,status FROM check_runs WHERE id=?1")?;
        stmt.query_map([lookup], |r| Ok((r.get::<_,String>(0)?,r.get::<_,Option<String>>(1)?,r.get::<_,String>(2)?,r.get::<_,String>(3)?,r.get::<_,String>(4)?,r.get::<_,String>(5)?,r.get::<_,String>(6)?,r.get::<_,String>(7)?)))?.collect::<rusqlite::Result<Vec<_>>>()
    }).map_err(|e| e.to_string())?;
    if rows.len() != 1 {
        return Err("The selected run has missing or ambiguous saved check evidence".into());
    }
    let (id, owner, scope, fingerprint, suite, snapshot, outcome, status) =
        rows.into_iter().next().unwrap();
    if !matches!(status.as_str(), "completed" | "failed") {
        return Err("The selected check has not finished".into());
    }
    let hash = hex::encode(Sha256::digest(format!("{suite}\n{snapshot}").as_bytes()));
    let check: CheckRun = serde_json::from_str(&outcome).map_err(|e| e.to_string())?;
    let snapshot: CheckSnapshot = serde_json::from_str(&snapshot).map_err(|e| e.to_string())?;
    if hash != fingerprint
        || check.snapshot_fingerprint != fingerprint
        || check.id != id
        || check.scope != scope
        || check.status != status
        || check.as_of != snapshot.as_of
    {
        return Err("Saved check evidence does not match its recorded snapshot binding".into());
    }
    let workflow = match selected_workflow {
        Some(workflow) => Some(workflow),
        None => owner
            .map(|id| {
                run::get(db, Uuid::parse_str(&id).map_err(|e| e.to_string())?)
                    .map_err(|e| e.to_string())?
                    .ok_or_else(|| String::from("Owning workflow is unavailable"))
            })
            .transpose()?,
    };
    if let Some(record) = &workflow {
        let frozen = run_integrity::saved_check(record)?
            .ok_or("Owning workflow has no completed Check output")?;
        if frozen != check || !crate::checks::snapshot::same_scope(&record.scope, &check.scope) {
            return Err("Workflow and saved check evidence do not match".into());
        }
    }
    Ok(SavedCheck {
        check,
        snapshot,
        workflow,
    })
}

pub(crate) fn claims(snapshot: &CheckSnapshot) -> Result<Vec<FactClaim>, String> {
    let mut claims = BTreeMap::new();
    for claim in snapshot
        .facts
        .iter()
        .flat_map(|f| &f.claims)
        .chain(&snapshot.fx_rates)
        .chain(
            snapshot
                .currency_reviews
                .iter()
                .filter_map(|r| r.currency_comparison.as_ref())
                .flat_map(|c| [&c.left, &c.right]),
        )
    {
        if let Some(prior) = claims.insert(claim.id.clone(), claim.clone()) {
            if prior != *claim {
                return Err(format!(
                    "Saved claim {} has conflicting frozen versions",
                    claim.id
                ));
            }
        }
    }
    Ok(claims.into_values().collect())
}

/// Query membership without reading current claims or decoding unrelated snapshots.
pub(crate) fn history(db: &Database, claim: &str) -> Result<Vec<String>, String> {
    db.with_connection(|c| {
        let mut statement = c.prepare("SELECT id FROM check_runs WHERE status IN ('completed','failed') AND (
            EXISTS(SELECT 1 FROM json_each(CASE WHEN json_valid(snapshot) THEN snapshot ELSE '{}' END,'$.facts') fact,json_each(fact.value,'$.claims') claim WHERE json_extract(claim.value,'$.id')=?1)
            OR EXISTS(SELECT 1 FROM json_each(CASE WHEN json_valid(snapshot) THEN snapshot ELSE '{}' END,'$.fx_rates') claim WHERE json_extract(claim.value,'$.id')=?1)
            OR EXISTS(SELECT 1 FROM json_each(CASE WHEN json_valid(snapshot) THEN snapshot ELSE '{}' END,'$.currency_reviews') review WHERE json_extract(review.value,'$.currencyComparison.left.id')=?1 OR json_extract(review.value,'$.currencyComparison.right.id')=?1)
        ) ORDER BY started_at,id")?;
        statement.query_map([claim], |r| r.get(0))?.collect()
    }).map_err(|e| e.to_string())
}
