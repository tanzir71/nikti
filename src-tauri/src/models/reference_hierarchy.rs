//! Public LEI relationships become private graph links only after both endpoint
//! identities are explicitly confirmed. Accounting consolidation is not ownership.
use super::{reference_links::ReferenceLink, store};
use crate::contracts::FactClaim;
use rusqlite::{Connection, params};
use std::collections::{BTreeMap, BTreeSet};

#[cfg(test)]
#[path = "reference_hierarchy_tests.rs"]
mod tests;

pub fn is_parent(claim: &FactClaim) -> bool {
    claim.source_id == "gleif"
        && matches!(
            claim.model_id.as_str(),
            "entity.parent" | "entity.ultimate_parent"
        )
}

pub fn map_parent(claim: &mut FactClaim, links: &[ReferenceLink]) {
    if !is_parent(claim) {
        return;
    }
    let public_parent = claim.value.clone();
    claim
        .extra
        .insert("reference_original_value".into(), public_parent.clone());
    if let Some(parent) = links
        .iter()
        .find(|l| l.public_id == public_parent && l.source_id == "gleif")
    {
        if parent.entity_id == claim.entity_id {
            claim.extra.insert("unmet_identity_link".into(), "Child and accounting parent map to the same portfolio identity; review both identity decisions before comparing the hierarchy".into());
            return;
        }
        claim.value = parent.entity_id.clone();
        claim.extra.extend([
            (
                "reference_parent_identity_decision".into(),
                parent.id.clone(),
            ),
            (
                "reference_parent_identity_actor".into(),
                parent.actor.clone(),
            ),
            (
                "reference_parent_identity_reason".into(),
                parent.reason.clone(),
            ),
        ]);
    } else {
        claim.extra.insert("unmet_identity_link".into(), format!("Accounting parent {public_parent} has no confirmed portfolio identity link; public evidence is retained, but private hierarchy comparison is not checked"));
    }
}

/// Called within the reference-claim transaction. Retain edge IDs on repeated
/// refresh; retire only this module's edges when a source or mapping disappears.
pub fn persist_edges(connection: &Connection, claims: &[FactClaim]) -> rusqlite::Result<()> {
    let mut statement = connection.prepare("SELECT id,backend_record_id FROM edges WHERE backend_record_id LIKE 'reference-hierarchy:%' AND source_document_id LIKE 'reference-document:%'")?;
    let existing = statement
        .query_map([], |r| Ok((r.get::<_, String>(1)?, r.get::<_, i64>(0)?)))?
        .collect::<rusqlite::Result<BTreeMap<_, _>>>()?;
    drop(statement);
    let mut active = BTreeSet::new();
    for claim in claims.iter().filter(|c| {
        is_parent(c)
            && c.extra.contains_key("reference_parent_identity_decision")
            && !c.extra.contains_key("unmet_identity_link")
    }) {
        let key = format!("reference-hierarchy:{}", claim.id);
        active.insert(key.clone());
        let bbox = serde_json::to_string(&claim.citation.bbox).map_err(store::json_error)?;
        if let Some(id) = existing.get(&key) {
            connection.execute("UPDATE edges SET src=?2,dst=?3,kind=?4,period=?5,value=NULL,unit=NULL,scale=NULL,confidence=1.0,extraction_method='deterministic',verbatim=NULL,source_document_id=?6,source_page=?7,source_bbox=?8,fetched_at=?9 WHERE id=?1",
                params![id,claim.entity_id,claim.value,claim.model_id,claim.period,claim.citation.document_id,claim.citation.page,bbox,claim.fetched_at.timestamp()])?;
        } else {
            connection.execute("INSERT INTO edges(src,dst,kind,period,confidence,extraction_method,backend_record_id,source_document_id,source_page,source_bbox,fetched_at) VALUES(?1,?2,?3,?4,1.0,'deterministic',?5,?6,?7,?8,?9)",
                params![claim.entity_id,claim.value,claim.model_id,claim.period,key,claim.citation.document_id,claim.citation.page,bbox,claim.fetched_at.timestamp()])?;
        }
    }
    for (key, id) in existing {
        if !active.contains(&key) {
            connection.execute("DELETE FROM edges WHERE id=?1", [id])?;
        }
    }
    Ok(())
}
