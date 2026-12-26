//! Explicit local identity decisions bridge public evidence into the portfolio.
//! No private identifier is ever written to reference.sqlite or sent to a source.
use super::store;
use crate::{contracts::FactClaim, index::database::Database};
use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use ts_rs::TS;

#[cfg(test)]
#[path = "reference_links_tests.rs"]
mod tests;

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct ReferenceLinkInput {
    pub entity_id: String,
    pub public_id: String,
    pub reason: String,
}
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ReferenceLink {
    pub id: String,
    pub entity_id: String,
    pub public_id: String,
    pub public_name: String,
    pub source_id: String,
    pub reason: String,
    pub actor: String,
    pub decided_at: i64,
    pub citation: crate::contracts::Citation,
}

pub fn list(database: &Database) -> Result<Vec<ReferenceLink>, String> {
    database.with_connection(|c| {
        let mut s = c.prepare("SELECT value FROM app_metadata WHERE instr(key,'reference_link:')=1 ORDER BY rowid")?;
        s.query_map([], |r| serde_json::from_str(&r.get::<_, String>(0)?).map_err(store::json_error))?.collect()
    }).map_err(|e| e.to_string())
}

pub fn decide(
    database: &Database,
    reference: &Database,
    input: ReferenceLinkInput,
    actor: &str,
) -> Result<ReferenceLink, String> {
    if input.reason.trim().is_empty() || input.reason.len() > 2000 || actor.trim().is_empty() {
        return Err("An identity link requires an actor and a reason of at most 2000 bytes".into());
    }
    if [&input.entity_id, &input.public_id]
        .iter()
        .any(|id| id.trim().is_empty() || id.len() > 240 || id.chars().any(char::is_control))
    {
        return Err("Identity identifiers must be nonempty and at most 240 bytes".into());
    }
    let public_id = input.public_id.trim();
    let public = reference.with_connection(|c| {
        let mut s = c.prepare("SELECT id,canonical_name,origin FROM entities WHERE in_portfolio=0 AND (id=?1 COLLATE NOCASE OR EXISTS(SELECT 1 FROM json_each(aliases) WHERE value=?1 COLLATE NOCASE)) ORDER BY id")?;
        s.query_map([public_id], |r| Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?)))?.collect::<rusqlite::Result<Vec<_>>>()
    }).map_err(|e|e.to_string())?;
    if public.len() != 1 {
        return Err("Public identifier must match one cached entity. Fetch its SEC or LEI record first; ambiguous names cannot be linked.".into());
    }
    let (public_id, public_name, source_id) = public.into_iter().next().unwrap();
    if source_id == "ecb_fx" {
        return Err("Exchange rates are shared reference dimensions and cannot be linked as company identities".into());
    }
    if !crate::sources::SourceRegistry
        .get(&source_id)
        .is_some_and(|s| s.public)
    {
        return Err("Identity origin is not a registered public source".into());
    }
    let citation = reference
        .with_connection(|c| store::claims(c))
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|c| c.entity_id == public_id)
        .map(|c| c.citation)
        .ok_or("Public identity has no cached citation")?;
    let link = ReferenceLink {
        id: uuid::Uuid::new_v4().to_string(),
        entity_id: input.entity_id,
        public_id,
        public_name,
        source_id,
        reason: input.reason.trim().into(),
        actor: actor.into(),
        decided_at: Utc::now().timestamp(),
        citation,
    };
    // Preserve all decisions in an append-only journal; the current mapping is
    // the latest decision for that public identifier. Old claim revisions remain.
    refresh_with(database, reference, Some(&link))?;
    Ok(link)
}

pub fn current(database: &Database) -> Result<Vec<ReferenceLink>, String> {
    let mut active = std::collections::BTreeMap::new();
    for link in list(database)? {
        active.insert(link.public_id.clone(), link);
    }
    Ok(active.into_values().collect())
}

pub fn refresh(database: &Database, reference: &Database) -> Result<u32, String> {
    refresh_with(database, reference, None)
}

fn refresh_with(
    database: &Database,
    reference: &Database,
    pending: Option<&ReferenceLink>,
) -> Result<u32, String> {
    let mut links = current(database)?;
    if let Some(link) = pending {
        links.retain(|l| l.public_id != link.public_id);
        links.push(link.clone());
    }
    let originals = reference
        .with_connection(|c| store::claims(c))
        .map_err(|e| e.to_string())?;
    let hashes = reference
        .with_connection(|c| {
            let mut s = c.prepare("SELECT id,content_hash FROM documents")?;
            s.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
                .collect::<rusqlite::Result<std::collections::BTreeMap<_, _>>>()
        })
        .map_err(|e| e.to_string())?;
    // Exchange-rate entities are public reference dimensions, not portfolio identities.
    for original in originals
        .iter()
        .filter(|c| c.model_id == "fx.reference_rate")
    {
        if !links.iter().any(|l| l.public_id == original.entity_id) {
            links.push(ReferenceLink {
                id: "shared-ecb-reference".into(),
                entity_id: original.entity_id.clone(),
                public_id: original.entity_id.clone(),
                public_name: original.entity_id.clone(),
                source_id: "ecb_fx".into(),
                reason: "Shared ECB reference dimension; no portfolio identity inferred".into(),
                actor: "system".into(),
                decided_at: 0,
                citation: original.citation.clone(),
            });
        }
    }
    if links.is_empty() {
        return Ok(0);
    }
    let source_states = reference
        .with_connection(|c| {
            let mut s =
                c.prepare("SELECT id,last_as_of,last_success_at,last_error FROM sources")?;
            s.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, Option<i64>>(1)?,
                    r.get::<_, Option<i64>>(2)?,
                    r.get::<_, Option<String>>(3)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()
        })
        .map_err(|e| e.to_string())?;
    let mut imported: Vec<FactClaim> = Vec::new();
    for link in &links {
        for original in originals.iter().filter(|c| c.entity_id == link.public_id) {
            let mut claim = original.clone();
            claim.id = format!(
                "reference:{}",
                hex::encode(Sha256::digest(format!(
                    "{}:{}",
                    link.entity_id, original.id
                )))
            );
            claim.entity_id = link.entity_id.clone();
            claim.extra.extend([
                ("reference_claim_id".into(), original.id.clone()),
                ("reference_entity_id".into(), original.entity_id.clone()),
                (
                    "reference_document_id".into(),
                    original.citation.document_id.clone(),
                ),
                (
                    "reference_content_hash".into(),
                    hashes
                        .get(&original.citation.document_id)
                        .cloned()
                        .ok_or("Reference document hash missing")?,
                ),
                ("identity_decision".into(), link.id.clone()),
                ("identity_actor".into(), link.actor.clone()),
                ("identity_reason".into(), link.reason.clone()),
            ]);
            claim.citation.document_id = format!(
                "reference-document:{}",
                hex::encode(Sha256::digest(original.citation.document_id.as_bytes()))
            );
            super::reference_hierarchy::map_parent(&mut claim, &links);
            imported.push(claim);
        }
    }
    let collection_ids = imported
        .iter()
        .filter_map(|c| c.extra.get("collection_manifest_id"))
        .collect::<std::collections::BTreeSet<_>>();
    let mut manifests = std::collections::BTreeMap::new();
    for id in collection_ids {
        let manifest: String = reference
            .with_connection(|c| {
                c.query_row("SELECT value FROM app_metadata WHERE key=?1", [id], |r| {
                    r.get(0)
                })
            })
            .map_err(|e| e.to_string())?;
        if *id
            != format!(
                "gleif-collection:{}",
                hex::encode(Sha256::digest(manifest.as_bytes()))
            )
        {
            return Err("GLEIF collection manifest hash does not match its saved binding".into());
        }
        manifests.insert(id, manifest);
    }
    database.with_connection(|c| {
        let tx=c.transaction()?;
        for (id,manifest) in &manifests {
            tx.execute("INSERT OR IGNORE INTO app_metadata(key,value) VALUES(?1,?2)",params![id,manifest])?;
        }
        if let Some(link)=pending {
            let exists: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM entities WHERE id=?1 AND in_portfolio=1)", [&link.entity_id], |r|r.get(0))?;
            if !exists { return Err(rusqlite::Error::InvalidParameterName("Portfolio entity ID was not found".into())); }
            tx.execute("INSERT INTO app_metadata(key,value) VALUES(?1,?2)", params![format!("reference_link:{}:{}",link.decided_at,link.id),serde_json::to_string(&link).map_err(store::json_error)?])?;
        }
        // Retire old mappings and removed public observations, preserving versions.
        tx.execute("UPDATE fact_claims SET active=0 WHERE json_extract(extra_json,'$.reference_claim_id') IS NOT NULL", [])?;
        // One locally indexed snapshot per public document. Re-reading a cached
        // response must not advance its arrival time on the Desk.
        let mut snapshots = std::collections::BTreeMap::<&String, (&FactClaim, bool)>::new();
        for claim in &imported {
            if claim.model_id == "fx.reference_rate" {
                tx.execute("INSERT INTO entities(id,kind,canonical_name,in_portfolio,origin) VALUES(?1,'company',?1,0,'ecb_fx') ON CONFLICT(id) DO NOTHING",[&claim.entity_id])?;
            }
            // A reference snapshot is a locally imported document; its actual
            // public source/authority/URL stay on the immutable cited claim.
            let doc = &claim.citation.document_id;
            if let Some((first, single)) = snapshots.get_mut(doc) {
                *single &= first.entity_id == claim.entity_id;
            } else {
                snapshots.insert(doc, (claim, true));
                tx.execute("INSERT INTO documents(id,source,backend_record_id,content_hash,fetched_at,indexed_at)
                    VALUES(?1,'local',?2,?3,?4,unixepoch()) ON CONFLICT(id) DO UPDATE SET
                    indexed_at=CASE WHEN documents.content_hash<>excluded.content_hash THEN unixepoch()
                                    ELSE coalesce(documents.indexed_at,documents.fetched_at) END,
                    content_hash=excluded.content_hash,fetched_at=excluded.fetched_at",
                    params![doc,claim.citation.backend_record_id,claim.extra.get("reference_content_hash"),claim.fetched_at.timestamp()])?;
            }
            store::persist_claim(&tx,claim)?;
        }
        for (doc,(claim,single)) in snapshots {
            let company = (single && claim.source_id!="ecb_fx").then_some(&claim.entity_id);
            tx.execute("UPDATE documents SET company_id=?1 WHERE id=?2",params![company,doc])?;
            let (label,collection)= match claim.source_id.as_str(){
                "sec_edgar"=>("SEC company facts","filing"),
                "gleif"=>("GLEIF register","data"),
                "ecb_fx"=>("ECB exchange rates","data"),
                _=>(claim.source_id.as_str(),"data"),
            };
            let title=format!("{label} · {}",claim.fetched_at.format("%d %b %Y"));
            tx.execute("INSERT INTO library_files(document_id,title,origin,collection)
                VALUES(?1,?2,'Public source',?3) ON CONFLICT(document_id) DO UPDATE SET
                origin=excluded.origin,collection=excluded.collection,
                title=CASE WHEN library_files.origin='Public source' THEN library_files.title ELSE excluded.title END",
                params![doc,title,collection])?;
        }
        for (id,as_of,fetched,error) in &source_states {
            if links.iter().any(|l| &l.source_id==id) {
                tx.execute("UPDATE sources SET last_as_of=?2,last_success_at=?3,last_error=?4 WHERE id=?1", params![id,as_of,fetched,error])?;
                tx.execute("DELETE FROM source_coverage WHERE source_id=?1 AND entity_id IS NOT NULL", [id])?;
                tx.execute("INSERT INTO source_coverage(source_id,model_id,entity_id,observed_at,claim_count) SELECT source_id,model_id,entity_id,MAX(record_as_of),COUNT(*) FROM fact_claims WHERE source_id=?1 AND active=1 GROUP BY source_id,model_id,entity_id", [id])?;
            }
        }
        super::reference_hierarchy::persist_edges(&tx, &imported)?;
        store::refresh_resolutions(&tx,Utc::now().timestamp())?;
        crate::ledger::refresh_tracking(&tx)?;
        tx.commit()
    }).map_err(|e|e.to_string())?;
    Ok(imported.len() as u32)
}

pub fn unavailable(database: &Database, reason: &str) -> Result<(), String> {
    let links = current(database)?;
    database
        .with_connection(|c| {
            c.execute("UPDATE sources SET last_error=?1 WHERE id IN (SELECT DISTINCT source_id FROM fact_claims WHERE active=1 AND json_extract(extra_json,'$.reference_claim_id') IS NOT NULL)", [reason])?;
            for link in links {
                c.execute(
                    "UPDATE sources SET last_error=?2 WHERE id=?1",
                    params![link.source_id, reason],
                )?;
            }
            Ok(())
        })
        .map_err(|e| e.to_string())
}
