//! Read a page of a linked public snapshot without contacting the source.
use crate::AppState;
use rusqlite::params;
use serde::Serialize;
use tauri::State;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotRecord {
    id: String,
    record: String,
    label: String,
    company: String,
    period: String,
    value: String,
    scale: Option<i64>,
    unit: Option<String>,
    basis: String,
    form: Option<String>,
    filed: Option<String>,
    accession: Option<String>,
    active: bool,
    cited: bool,
}

#[derive(Serialize)]
pub struct Records {
    items: Vec<SnapshotRecord>,
    more: bool,
}

#[tauri::command]
pub fn shelf_records(
    state: State<'_, AppState>,
    id: String,
    focus: Option<String>,
    search: String,
    offset: u32,
) -> Result<Records, String> {
    if !id.starts_with("reference-document:") || search.len() > 512 {
        return Err("Choose a public snapshot and a shorter search.".into());
    }
    // Only the exact claim or backend ID may pin a row. Never fall back to a
    // similarly named metric, or to a record from another snapshot.
    state.database.with_connection(|db|{
        let mut q=db.prepare(
            "SELECT f.id,f.backend_record_id,m.label,e.canonical_name,f.period,f.value,f.scale,
                coalesce(nullif(f.unit,''),nullif(f.currency,'N/A')),f.basis,
                json_extract(f.extra_json,'$.form'),json_extract(f.extra_json,'$.filed'),
                json_extract(f.extra_json,'$.accn'),f.active,
                (?2 IS NOT NULL AND (f.id=?2 OR f.backend_record_id=?2)) AS cited
             FROM fact_claims f JOIN documents d ON d.id=f.source_document_id
             JOIN library_files l ON l.document_id=d.id JOIN standard_models m ON m.id=f.model_id
             JOIN entities e ON e.id=f.entity_id
             WHERE d.id=?1 AND d.stale=0 AND l.hidden=0 AND l.origin='Public source'
               AND (?3='' OR instr(lower(m.label||' '||f.period||' '||f.backend_record_id||' '||
                    e.canonical_name||' '||coalesce(json_extract(f.extra_json,'$.form'),'')),lower(?3))>0)
             ORDER BY cited DESC,f.active DESC,f.record_as_of DESC,f.period DESC,f.id LIMIT 41 OFFSET ?4"
        )?;
        let mut items=q.query_map(params![id,focus,search.trim(),offset],|r|Ok(SnapshotRecord{
            id:r.get(0)?,record:r.get(1)?,label:r.get(2)?,company:r.get(3)?,period:r.get(4)?,
            value:r.get(5)?,scale:r.get(6)?,unit:r.get(7)?,basis:r.get(8)?,form:r.get(9)?,
            filed:r.get(10)?,accession:r.get(11)?,active:r.get(12)?,cited:r.get(13)?,
        }))?.collect::<rusqlite::Result<Vec<_>>>()?;
        let more=items.len()>40;
        items.truncate(40);
        Ok(Records{items,more})
    }).map_err(|e|e.to_string())
}
