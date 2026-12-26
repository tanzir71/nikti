//! Human resolution is an audited selection. Source claims are never edited.
use super::store;
use crate::{
    contracts::{Disagreement, DisagreementStatus},
    index::database::Database,
};
use chrono::Utc;
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use ts_rs::TS;
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct ResolutionDecision {
    pub disagreement_id: String,
    pub selected_claim_id: Option<String>,
    pub reason: String,
}

pub fn list(database: &Database, entity: Option<&str>) -> Result<Vec<Disagreement>, String> {
    let mut disagreements:Vec<Disagreement>=database.with_connection(|connection|{
        let mut statement=connection.prepare("SELECT d.payload FROM disagreements d JOIN resolved_facts f ON f.entity_id=d.entity_id AND f.model_id=d.model_id AND f.period=d.period AND f.basis=d.basis AND f.currency=d.currency AND f.input_fingerprint=d.input_fingerprint WHERE (?1 IS NULL OR d.entity_id=?1) ORDER BY d.first_seen_at,d.id")?;
        statement.query_map([entity],|r|serde_json::from_str(&r.get::<_,String>(0)?).map_err(store::json_error))?.collect()
    }).map_err(|e|e.to_string())?;
    disagreements.extend(super::currency_review::list(database, entity)?);
    Ok(disagreements)
}
pub fn decide(
    database: &Database,
    decision: &ResolutionDecision,
    actor: &str,
) -> Result<Disagreement, String> {
    if decision.reason.trim().is_empty() || decision.reason.len() > 2000 || actor.trim().is_empty()
    {
        return Err(
            "Resolution requires an actor and a nonempty reason of at most 2000 bytes".into(),
        );
    }
    if decision.disagreement_id.starts_with("currency:") {
        return super::currency_review::decide(database, decision, actor);
    }
    database.with_connection(|connection|{
        let tx=connection.transaction()?;
        let (payload,hash):(String,String)=tx.query_row("SELECT payload,input_fingerprint FROM disagreements WHERE id=?1",[&decision.disagreement_id],|r|Ok((r.get(0)?,r.get(1)?)))?;
        let mut disagreement:Disagreement=serde_json::from_str(&payload).map_err(store::json_error)?;
        let current:Option<String>=tx.query_row("SELECT input_fingerprint FROM resolved_facts WHERE entity_id=?1 AND model_id=?2 AND period=?3 AND basis=?4 AND currency=?5",params![disagreement.entity_id,disagreement.model_id,disagreement.period,serde_json::to_value(disagreement.basis).map_err(store::json_error)?.as_str(),disagreement.currency],|r|r.get(0)).optional()?;
        if current.as_deref()!=Some(&hash){return Err(rusqlite::Error::InvalidParameterName("Source claims changed; review the current disagreement before selecting a value".into()));}
        if let Some(id)=&decision.selected_claim_id {
            if !disagreement.claim_ids.contains(id){return Err(rusqlite::Error::InvalidParameterName("selected claim is not part of this disagreement".into()));}
            let missing_identity: Option<String> = tx.query_row("SELECT json_extract(extra_json,'$.unmet_identity_link') FROM fact_claims WHERE id=?1 AND active=1", [id], |r| r.get(0))?;
            if let Some(reason) = missing_identity { return Err(rusqlite::Error::InvalidParameterName(reason)); }
            let (value,unit,scale):(String,Option<String>,Option<i32>)=tx.query_row("SELECT value,unit,scale FROM fact_claims WHERE id=?1 AND active=1",[id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
            tx.execute("UPDATE resolved_facts SET value=?1,unit=?2,scale=?3,method='analyst_decision',selected_claim_id=?4,decided_by=?5,decided_at=?6 WHERE input_fingerprint=?7",params![value,unit,scale,id,actor,Utc::now().timestamp(),hash])?;
        } else {
            tx.execute("UPDATE resolved_facts SET value=NULL,method='unresolved',selected_claim_id=NULL,decided_by=NULL,decided_at=NULL WHERE input_fingerprint=?1",[&hash])?;
        }
        disagreement.status=if decision.selected_claim_id.is_some(){DisagreementStatus::Resolved}else{DisagreementStatus::Accepted};
        disagreement.resolved_claim_id=decision.selected_claim_id.clone();disagreement.decision_reason=Some(decision.reason.trim().into());disagreement.decided_by=Some(actor.into());disagreement.decided_at=Some(Utc::now());
        let status=if decision.selected_claim_id.is_some(){"resolved"}else{"accepted"};
        tx.execute("UPDATE disagreements SET status=?2,resolved_claim_id=?3,decision_reason=?4,decided_by=?5,decided_at=?6,payload=?7 WHERE id=?1",params![decision.disagreement_id,status,decision.selected_claim_id,decision.reason.trim(),actor,disagreement.decided_at.unwrap().timestamp(),serde_json::to_string(&disagreement).map_err(store::json_error)?])?;
        tx.execute("INSERT INTO resolution_decisions(id,disagreement_id,selected_claim_id,input_fingerprint,reason,decided_by,decided_at,action) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",params![uuid::Uuid::new_v4().to_string(),decision.disagreement_id,decision.selected_claim_id,hash,decision.reason.trim(),actor,disagreement.decided_at.unwrap().timestamp(),if decision.selected_claim_id.is_some(){"select"}else{"accept"}])?;
        tx.commit()?;Ok(disagreement)
    }).map_err(|e|e.to_string())
}
