use super::{claim::ClaimAssertion, suite::Scope};
use crate::{
    contracts::{Basis, Citation, ResolvedFact},
    index::database::Database,
    models::store,
};
use chrono::{DateTime, Utc};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EdgeSnapshot {
    pub id: String,
    pub src: String,
    pub dst: String,
    pub kind: String,
    pub citation: Citation,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceSnapshot {
    pub id: String,
    pub as_of: Option<DateTime<Utc>>,
    pub fetched_at: Option<DateTime<Utc>>,
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_age_days: Option<u32>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextSnapshot {
    pub document_id: String,
    pub page: u32,
    pub text: String,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CheckSnapshot {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub currency_reviews: Vec<crate::contracts::Disagreement>,
    pub entities: BTreeSet<String>,
    pub all_entities: BTreeSet<String>,
    pub facts: Vec<ResolvedFact>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fx_rates: Vec<crate::contracts::FactClaim>,
    pub edges: Vec<EdgeSnapshot>,
    pub sources: Vec<SourceSnapshot>,
    pub adapters: BTreeMap<String, String>,
    pub documents: BTreeSet<String>,
    pub texts: Vec<TextSnapshot>,
    pub assertions: Vec<ClaimAssertion>,
    pub as_of: DateTime<Utc>,
}
fn has_table(connection: &Connection, name: &str) -> rusqlite::Result<bool> {
    connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
        [name],
        |r| r.get(0),
    )
}
pub fn load(
    database: &Database,
    scope: &Scope,
    as_of: DateTime<Utc>,
) -> Result<CheckSnapshot, String> {
    database.with_connection(|connection| {
        let tx=connection.transaction()?;
        let public=!has_table(&tx,"runs")?;
        let mut all_entities=BTreeSet::new();let mut entities=BTreeSet::new();
        let mut statement=tx.prepare("SELECT id,canonical_name,in_portfolio,aliases FROM entities ORDER BY id")?;
        let rows=statement.query_map([],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,bool>(2)?,r.get::<_,String>(3)?)))?.collect::<Result<Vec<_>,_>>()?;drop(statement);
        let matched=rows.iter().find(|(id,name,_,aliases)|same_scope(id,&scope.portfolio)||same_scope(name,&scope.portfolio)||serde_json::from_str::<Vec<String>>(aliases).is_ok_and(|a|a.iter().any(|a|same_scope(a,&scope.portfolio)))).map(|r|r.0.clone());
        for (id,_,portfolio,_) in rows {all_entities.insert(id.clone());if matched.as_ref().map(|s|s==&id).unwrap_or(portfolio||(public&&!scope.portfolio.contains(':'))||(public&&scope.portfolio.eq_ignore_ascii_case("FX:ALL")&&id.starts_with("FX:"))){entities.insert(id);}}
        let mut groups:BTreeMap<(String,String,String,Basis,String),Vec<_>>=BTreeMap::new();
        let all_claims=store::claims(&tx)?;
        let mut fx_rates:Vec<_>=all_claims.iter().filter(|c|c.model_id=="fx.reference_rate").cloned().collect();
        for claim in all_claims {if entities.contains(&claim.entity_id){groups.entry((claim.entity_id.clone(),claim.model_id.clone(),claim.period.clone(),claim.basis,claim.currency.clone())).or_default().push(claim);}}
        let mut facts=groups.into_values().map(|claims|store::resolve_group(claims).map_err(rusqlite::Error::InvalidParameterName).and_then(|fact|store::apply_decision(&tx,fact))).collect::<Result<Vec<_>,_>>()?;
        let mut periods:BTreeMap<(String,String),BTreeSet<String>>=BTreeMap::new();for fact in &facts {periods.entry((fact.entity_id.clone(),fact.model_id.clone())).or_default().insert(fact.period.clone());}
        for values in periods.values_mut() {while values.len()>scope.periods as usize {values.pop_first();}}
        facts.retain(|f|periods[&(f.entity_id.clone(),f.model_id.clone())].contains(&f.period));
        let required_quotes=crate::models::currency::required_quotes(&facts);
        fx_rates.retain(|rate|required_quotes.contains(&(rate.currency.clone(),rate.period.clone())));
        let mut edges=Vec::new();
        if has_table(&tx,"edges")? {
            if public {
                let mut statement=tx.prepare("SELECT id,src,dst,kind,citation FROM edges ORDER BY id")?;
                for row in statement.query_map([],|r|Ok(EdgeSnapshot {id:r.get::<_,i64>(0)?.to_string(),src:r.get(1)?,dst:r.get(2)?,kind:r.get(3)?,citation:serde_json::from_str(&r.get::<_,String>(4)?).map_err(store::json_error)?}))?{let edge=row?;if entities.contains(&edge.src)||entities.contains(&edge.dst){edges.push(edge);}}
            }else{
                let mut statement=tx.prepare("SELECT id,src,dst,kind,source_document_id,citation_record_id,source_page,source_bbox,citation_as_of FROM edges_cited ORDER BY id")?;
                for row in statement.query_map([],|r|Ok(EdgeSnapshot {id:r.get::<_,i64>(0)?.to_string(),src:r.get(1)?,dst:r.get(2)?,kind:r.get(3)?,citation:Citation{document_id:r.get(4)?,backend_record_id:r.get(5)?,page:r.get(6)?,bbox:serde_json::from_str(&r.get::<_,String>(7)?).map_err(store::json_error)?,record_as_of:DateTime::from_timestamp(r.get(8)?,0).ok_or(rusqlite::Error::InvalidQuery)?}}))?{let edge=row?;if entities.contains(&edge.src)||entities.contains(&edge.dst){edges.push(edge);}}
            }
        }
        let mut sources=Vec::new();let mut statement=tx.prepare("SELECT id,last_as_of,last_success_at,last_error FROM sources ORDER BY id")?;
        for row in statement.query_map([],|r|Ok((r.get::<_,String>(0)?,r.get::<_,Option<i64>>(1)?,r.get::<_,Option<i64>>(2)?,r.get::<_,Option<String>>(3)?)))? {
            let (id,record,fetched,error)=row?;
            let relevant:Vec<_>=facts.iter().flat_map(|f|&f.claims).filter(|c|c.source_id==id).collect();
            let max_age_days=crate::sources::SourceRegistry.get(&id).map(|s|s.max_age_days);
            sources.push(SourceSnapshot{id,as_of:record.and_then(|t|DateTime::from_timestamp(t,0)).or_else(||relevant.iter().map(|c|c.record_as_of).max()),fetched_at:fetched.and_then(|t|DateTime::from_timestamp(t,0)).or_else(||relevant.iter().map(|c|c.fetched_at).max()),error,max_age_days});
        }drop(statement);
        let mut adapters=BTreeMap::new();if has_table(&tx,"adapter_contracts")? {let mut statement=tx.prepare("SELECT adapter_id,status FROM adapter_contracts ORDER BY adapter_id,version")?;for row in statement.query_map([],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?)))?{let (id,status)=row?;adapters.insert(id,status);}}
        let mut documents=BTreeSet::new();let mut texts=Vec::new();
        if has_table(&tx,"chunks")? {
            let mut statement=tx.prepare("SELECT chunks.document_id,COALESCE(chunks.page,0),chunks.text,documents.company_id FROM chunks JOIN documents ON documents.id=chunks.document_id ORDER BY chunks.id")?;
            for row in statement.query_map([],|r|Ok((r.get::<_,String>(0)?,r.get::<_,u32>(1)?,r.get::<_,String>(2)?,r.get::<_,Option<String>>(3)?)))?{let(id,page,text,entity)=row?;if entity.is_none()||entity.as_ref().is_some_and(|e|entities.contains(e)){documents.insert(id.clone());texts.push(TextSnapshot{document_id:id,page,text});}}
        }
        let mut assertions=Vec::new();if has_table(&tx,"document_claims")?{let mut statement=tx.prepare("SELECT payload FROM document_claims ORDER BY id")?;for row in statement.query_map([],|r|r.get::<_,String>(0))?{let assertion:ClaimAssertion=serde_json::from_str(&row?).map_err(store::json_error)?;if entities.contains(&assertion.entity_id)&&documents.contains(&assertion.citation.document_id){assertions.push(assertion);}}}
        if has_table(&tx,"app_metadata")? {
            let mut statement=tx.prepare("SELECT key,value FROM app_metadata WHERE instr(key,'claim_extraction:')=1 OR instr(key,'document_import:')=1 ORDER BY key")?;
            for row in statement.query_map([],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?)))? {
                let (id,reason)=row?;
                if id.strip_prefix("claim_extraction:").or_else(||id.strip_prefix("document_import:")).is_some_and(|document|documents.contains(document)) {
                    sources.push(SourceSnapshot{id,as_of:None,fetched_at:None,error:Some(reason),max_age_days:None});
                }
            }
        }
        let currency_reviews=crate::models::currency_review::refresh(&tx,as_of)?.into_iter().filter(|r|entities.contains(&r.entity_id)).collect();
        tx.commit()?;
        Ok(CheckSnapshot{currency_reviews,fx_rates,entities,all_entities,facts,edges,sources,adapters,documents,texts,assertions,as_of})
    }).map_err(|e|e.to_string())
}

pub fn same_scope(left: &str, right: &str) -> bool {
    crate::runtime::terminal::terminal_symbol(left)
        == crate::runtime::terminal::terminal_symbol(right)
}
