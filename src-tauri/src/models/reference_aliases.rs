//! Public alias review and explicit, locally audited portfolio adoption.
use crate::{contracts::Citation, index::database::Database, models::store};
use chrono::Utc;
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ReferenceAliasCandidate {
    pub id: String,
    pub entity_id: String,
    pub entity_name: String,
    pub alias: String,
    pub source_id: String,
    pub citation: Citation,
    pub status: String,
    pub decided_by: Option<String>,
    pub decided_at: Option<i64>,
}

pub fn list(reference: &Database) -> Result<Vec<ReferenceAliasCandidate>, String> {
    reference.with_connection(|c| {
        let mut s = c.prepare("SELECT a.id,a.entity_id,e.canonical_name,a.alias,a.source_id,a.citation,a.status,a.decided_by,a.decided_at FROM entity_alias_candidates a JOIN entities e ON e.id=a.entity_id ORDER BY (a.status='pending') DESC,a.entity_id,a.alias LIMIT 500")?;
        s.query_map([], |r| Ok(ReferenceAliasCandidate { id:r.get(0)?,entity_id:r.get(1)?,entity_name:r.get(2)?,alias:r.get(3)?,source_id:r.get(4)?,citation:serde_json::from_str(&r.get::<_,String>(5)?).map_err(store::json_error)?,status:r.get(6)?,decided_by:r.get(7)?,decided_at:r.get(8)? }))?.collect()
    }).map_err(|e|e.to_string())
}

fn validate(reason: &str, actor: &str) -> Result<(), String> {
    if reason.trim().is_empty() || reason.len() > 2000 || actor.trim().is_empty() {
        return Err(
            "An alias decision requires an actor and a reason of at most 2000 bytes".into(),
        );
    }
    Ok(())
}

pub fn review(
    reference: &Database,
    id: &str,
    approve: bool,
    reason: &str,
    actor: &str,
) -> Result<(), String> {
    validate(reason, actor)?;
    let now = Utc::now().timestamp();
    reference.with_connection(|c| {
        let tx=c.transaction()?;
        let (entity,alias,status):(String,String,String)=tx.query_row("SELECT entity_id,alias,status FROM entity_alias_candidates WHERE id=?1",[id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
        if status!="pending" { return Err(rusqlite::Error::InvalidParameterName("Alias was already reviewed; its original decision is retained".into())); }
        if alias.trim().is_empty() || alias.chars().count()>240 || crate::graph::resolution::normalize_name(&alias).is_empty() {
            return Err(rusqlite::Error::InvalidParameterName("Alias is empty or exceeds the identity limit".into()));
        }
        let status=if approve { "approved" } else { "rejected" };
        tx.execute("UPDATE entity_alias_candidates SET status=?2,decided_by=?3,decided_at=?4 WHERE id=?1",params![id,status,actor,now])?;
        if approve {
            tx.execute("UPDATE entities SET aliases=(SELECT json_group_array(value) FROM (SELECT value FROM json_each(entities.aliases) UNION SELECT ?2)) WHERE id=?1",params![entity,alias])?;
        }
        let audit=serde_json::json!({"candidateId":id,"entityId":entity,"alias":alias,"action":status,"actor":actor,"reason":reason.trim(),"decidedAt":now});
        tx.execute("INSERT INTO app_metadata(key,value) VALUES(?1,?2)",params![format!("reference_alias_review:{}",uuid::Uuid::new_v4()),audit.to_string()])?;
        tx.commit()
    }).map_err(|e|e.to_string())
}

/// Public approval alone never merges private identities. Adoption requires an
/// explicit public-to-portfolio link and its own human action and journal entry.
pub fn adopt(
    database: &Database,
    reference: &Database,
    id: &str,
    reason: &str,
    actor: &str,
) -> Result<String, String> {
    validate(reason, actor)?;
    let (public_id, alias, status): (String, String, String) = reference
        .with_connection(|c| {
            c.query_row(
                "SELECT entity_id,alias,status FROM entity_alias_candidates WHERE id=?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
        })
        .map_err(|e| e.to_string())?;
    if status != "approved" {
        return Err("Review and approve the public alias before adopting it".into());
    }
    let link = super::reference_links::current(database)?
        .into_iter()
        .find(|l| l.public_id == public_id)
        .ok_or("Record an explicit portfolio identity link for this public entity first")?;
    let normalized = crate::graph::resolution::normalize_name(&alias);
    let now = Utc::now().timestamp();
    database.with_connection(|c| {
        let tx=c.transaction()?;
        let conflict:Option<String>=tx.query_row("SELECT entity_id FROM alias_decisions WHERE normalized_alias=?1 AND entity_id<>?2 LIMIT 1",params![normalized,link.entity_id],|r|r.get(0)).optional()?;
        if let Some(entity)=conflict { return Err(rusqlite::Error::InvalidParameterName(format!("Alias already points to {entity}; review the existing entity decision before replacing it"))); }
        tx.execute("INSERT INTO alias_decisions(alias,entity_id,normalized_alias,decided_by,decided_at,version) VALUES(?1,?2,?3,?4,?5,1) ON CONFLICT(alias) DO UPDATE SET entity_id=excluded.entity_id,normalized_alias=excluded.normalized_alias,decided_by=excluded.decided_by,decided_at=excluded.decided_at",params![alias,link.entity_id,normalized,actor,now])?;
        tx.execute("DELETE FROM resolution_gaps WHERE normalized_alias=?1",[&normalized])?;
        let audit=serde_json::json!({"candidateId":id,"publicId":public_id,"entityId":link.entity_id,"identityDecision":link.id,"alias":alias,"actor":actor,"reason":reason.trim(),"decidedAt":now});
        tx.execute("INSERT INTO app_metadata(key,value) VALUES(?1,?2)",params![format!("reference_alias_adoption:{}",uuid::Uuid::new_v4()),audit.to_string()])?;
        tx.commit()
    }).map_err(|e|e.to_string())?;
    Ok(link.entity_id)
}

#[cfg(test)]
mod tests;
