use crate::AppState;
use rusqlite::{Connection, params};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use tauri::State;
use uuid::Uuid;

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Edge {
    id: String,
    src: String,
    dst: String,
    kind: String,
    value: Option<String>,
    unit: Option<String>,
    model: bool,
    detail: Option<String>,
    document: String,
    page: i64,
    source: String,
}

fn err(e: impl ToString) -> String {
    e.to_string()
}

fn edges(db: &Connection) -> rusqlite::Result<Vec<Edge>> {
    let mut q=db.prepare("SELECT 'edge/'||e.id,e.src,e.dst,e.kind,e.value,e.unit,e.extraction_method='model_extracted',
        e.verbatim,e.source_document_id,e.source_page,coalesce(l.title,e.adapter_id,d.backend_record_id,e.source_document_id)
        FROM edges e JOIN documents d ON e.source_document_id=d.id LEFT JOIN library_files l ON l.document_id=d.id
        WHERE d.stale=0
        UNION ALL
        SELECT 'claim/'||f.id,f.value,f.entity_id,f.model_id,NULL,NULL,0,NULL,f.source_document_id,f.source_page,'GLEIF'
        FROM fact_claims f WHERE f.active=1 AND f.model_id IN ('entity.parent','entity.ultimate_parent')
        AND f.source_id='gleif' ORDER BY 1")?;
    let rows = q.query_map([], |r| {
        Ok(Edge {
            id: r.get(0)?,
            src: r.get(1)?,
            dst: r.get(2)?,
            kind: r.get(3)?,
            value: r.get(4)?,
            unit: r.get(5)?,
            model: r.get(6)?,
            detail: r.get(7)?,
            document: r.get(8)?,
            page: r.get(9)?,
            source: r.get(10)?,
        })
    })?;
    let mut edges = rows.collect::<rusqlite::Result<Vec<_>>>()?;
    let mut directors = BTreeMap::<String, Vec<Edge>>::new();
    for edge in edges.iter().filter(|e| e.kind == "director_of") {
        directors
            .entry(edge.src.clone())
            .or_default()
            .push(edge.clone());
    }
    for seats in directors.values() {
        for (i, a) in seats.iter().enumerate() {
            for b in seats.iter().skip(i + 1).filter(|b| b.dst != a.dst) {
                edges.push(Edge {
                    id: format!("seat/{}/{}", a.id, b.id),
                    src: a.dst.clone(),
                    dst: b.dst.clone(),
                    kind: "common_director".into(),
                    model: a.model || b.model,
                    detail: Some(format!(
                        "Shared director {} · {} p. {} and {} p. {}",
                        a.src, a.source, a.page, b.source, b.page
                    )),
                    value: None,
                    unit: None,
                    source: a.source.clone(),
                    document: a.document.clone(),
                    page: a.page,
                });
            }
        }
    }
    Ok(edges)
}

#[tauri::command]
pub async fn graph_lanes(
    state: State<'_, AppState>,
    entity_id: Option<String>,
    hops: u8,
) -> Result<Value, String> {
    let reference = if state.database.active_workspace() == crate::contracts::WorkspaceId::Sample {
        None
    } else {
        state.reference.as_deref()
    };
    state.database.with_connection(|db|{
        let mut q=db.prepare("SELECT id,canonical_name,coalesce(json_extract(external_ids,'$.lei'),
            json_extract(external_ids,'$.ticker'),json_extract(external_ids,'$.tadawul_symbol')),in_portfolio,kind
            FROM entities ORDER BY in_portfolio DESC,canonical_name")?;
        let entities=q.query_map([],|r|Ok(json!({"id":r.get::<_,String>(0)?,"name":r.get::<_,String>(1)?,
            "identifier":r.get::<_,Option<String>>(2)?,"held":r.get::<_,bool>(3)?,"kind":r.get::<_,String>(4)?})))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let all=edges(db)?;
        let center=entity_id.filter(|id|entities.iter().any(|row|row["id"].as_str()==Some(id)))
            .or_else(||entities.iter().filter(|row|row["held"]==true).max_by_key(|row|all.iter()
                .filter(|e|row["id"]==e.src || row["id"]==e.dst).count()).and_then(|r|r["id"].as_str().map(str::to_owned)))
            .or_else(||entities.first().and_then(|r|r["id"].as_str().map(str::to_owned))).unwrap_or_default();
        let mut nodes=BTreeSet::from([center.clone()]);
        let mut selected=BTreeMap::new();
        for _ in 0..hops.clamp(1,3) {
            let previous=nodes.clone();
            for edge in &all{
                if previous.contains(&edge.src)||previous.contains(&edge.dst){
                    nodes.insert(edge.src.clone());nodes.insert(edge.dst.clone());
                    selected.insert(edge.id.clone(),edge);
                }
            }
        }
        let mut q=db.prepare("SELECT d.id,coalesce(l.title,d.relative_path,d.id),d.page_count FROM documents d
            LEFT JOIN library_files l ON l.document_id=d.id WHERE d.stale=0 ORDER BY d.indexed_at DESC")?;
        let docs=q.query_map([],|r|Ok(json!({"id":r.get::<_,String>(0)?,"name":r.get::<_,String>(1)?,"pages":r.get::<_,Option<i64>>(2)?})))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        // The comparison belongs to the subsidiary, never to its owner.
        // Show the same match even when Network has several hops selected.
        let mut subjects=BTreeSet::from([center.clone()]);
        for edge in selected.values(){
            if edge.src==center && matches!(edge.kind.as_str(),"owns"|"entity.parent"|"entity.ultimate_parent"){
                subjects.insert(edge.dst.clone());
            }
        }
        let screening=super::sanctions::screen_selected(db,reference,Some(&subjects))?;
        Ok(json!({"center":center,"entities":entities,"edges":selected.into_values().collect::<Vec<_>>(),
            "documents":docs,"matches":screening.hits,"staleLists":screening.stale,"listTimes":screening.lists}))
    }).map_err(err)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn graph_add_edge(
    state: State<'_, AppState>,
    src: String,
    dst: String,
    kind: String,
    percent: Option<String>,
    document: String,
    page: i64,
    note: String,
) -> Result<(), String> {
    state.require_portfolio()?;
    if src == dst
        || page < 1
        || note.trim().is_empty()
        || note.len() > 2000
        || !matches!(
            kind.as_str(),
            "director_of" | "owns" | "guarantees" | "counterparty_in"
        )
    {
        return Err("Select two different entities and supply a source page and evidence.".into());
    }
    if let Some(p) = &percent {
        if kind != "owns"
            || p.parse::<rust_decimal::Decimal>()
                .ok()
                .is_none_or(|v| v < 0.into() || v > 100.into())
        {
            return Err("Ownership must be between 0 and 100 percent.".into());
        }
    }
    state.database.with_connection(|db|{
        let changed=db.execute("INSERT INTO edges(src,dst,kind,value,unit,confidence,extraction_method,verbatim,
          backend_record_id,source_document_id,source_page,source_bbox,fetched_at,adapter_id,adapter_version)
          SELECT ?1,?2,?3,?4,?5,1,'analyst_confirmed',?6,?7,d.id,?8,?9,?10,'manual','1' FROM documents d
          WHERE d.id=?11 AND d.stale=0 AND d.page_count>=?8",
          params![src,dst,kind,percent,percent.as_ref().map(|_|"%"),note.trim(),Uuid::new_v4().to_string(),page,
              r#"{"x1":0,"y1":0,"x2":1,"y2":1}"#,chrono::Utc::now().timestamp(),document])?;
        if changed!=1{return Err(rusqlite::Error::QueryReturnedNoRows);}
        Ok(())
    }).map_err(err)
}

pub(crate) fn seed_sample(db: &Connection) -> rusqlite::Result<()> {
    if db
        .prepare("SELECT 1 FROM app_metadata WHERE key='sample.graph.v1'")?
        .exists([])?
    {
        return Ok(());
    }
    let tx = db.unchecked_transaction()?;
    for (id, name) in [
        ("sample-ridge", "Ridge Partners"),
        ("sample-port", "East Port Works"),
        ("sample-reef", "Reef Trading"),
    ] {
        tx.execute(
            "INSERT OR IGNORE INTO entities(id,kind,canonical_name) VALUES(?1,'company',?2)",
            [id, name],
        )?;
    }
    for (src, dst, method, detail, kind) in [
        (
            "sample-ridge",
            "sample-meridian-materials",
            "deterministic",
            "Ridge Partners owns shares in Meridian Materials.",
            "owns",
        ),
        (
            "sample-meridian-materials",
            "sample-port",
            "deterministic",
            "East Port Works is a subsidiary of Meridian Materials.",
            "owns",
        ),
        (
            "sample-meridian-materials",
            "sample-reef",
            "model_extracted",
            "Meridian Materials holds an interest in Reef Trading.",
            "owns",
        ),
    ] {
        tx.execute("INSERT INTO edges(src,dst,kind,confidence,extraction_method,verbatim,backend_record_id,
            source_document_id,source_page,source_bbox,fetched_at,adapter_id,adapter_version)
            VALUES(?1,?2,?3,1,?4,?5,?6,'demo-meridian-briefing',1,?7,?8,'sample-graph','1')",
            params![src,dst,kind,method,detail,format!("demo/{src}/{dst}"),r#"{"x1":0,"y1":0,"x2":1,"y2":1}"#,chrono::Utc::now().timestamp()])?;
    }
    tx.execute(
        "INSERT INTO app_metadata(key,value) VALUES('sample.graph.v1','1')",
        [],
    )?;
    tx.commit()
}
