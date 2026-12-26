//! Local watchlist overview. Sanctions names are matched against cached
//! publications here, so no portfolio name is sent to either provider.
use crate::{AppState, checks::registry, contracts::Finding};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use std::collections::BTreeMap;
use tauri::State;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    companies: Vec<Holding>,
    checks: Vec<&'static str>,
    run_id: Option<String>,
    last_sweep: Option<i64>,
    findings: Vec<Finding>,
    lists: usize,
    stale_lists: Vec<String>,
    sync: Option<crate::runtime::run_integrity::SyncOutput>,
    blind_spots: Vec<crate::contracts::BlindSpot>,
    exported: bool,
    sample: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Holding {
    id: String,
    name: String,
    ticker: Option<String>,
    cik: Option<String>,
    lei: Option<String>,
    form: Option<String>,
    weight: Option<String>,
    filing: Option<i64>,
    records: usize,
    trace: Option<String>,
    checks: BTreeMap<String, String>,
    matches: Vec<String>,
    confirmed: Vec<String>,
}

fn summary(db: &Connection) -> rusqlite::Result<Overview> {
    let run:Option<(String,i64)>=db.query_row(
        "SELECT r.id,coalesce(r.completed_at,r.created_at) FROM runs r LEFT JOIN threads t ON t.id=r.thread_id
        WHERE ((t.kind='surveillance' AND t.archived_at IS NULL AND lower(r.scope)='watchlist') OR r.scope='sample')
        AND (r.completed_at IS NOT NULL OR EXISTS(SELECT 1 FROM run_steps s WHERE s.run_id=r.id AND s.kind='detect' AND s.status='completed'))
        ORDER BY r.created_at DESC,r.rowid DESC LIMIT 1",[],|r|Ok((r.get(0)?,r.get(1)?))).optional()?;
    let run_id = run.as_ref().map(|r| r.0.clone());
    let last_sweep = run.map(|r| r.1);
    let mut companies=db.prepare(
        "SELECT e.id,e.canonical_name,coalesce(json_extract(e.external_ids,'$.ticker'),
            json_extract(e.external_ids,'$.symbol'),json_extract(e.external_ids,'$.tadawul_symbol')),
            json_extract(e.external_ids,'$.weight'),
            coalesce((SELECT max(f.record_as_of) FROM fact_claims f JOIN documents d ON d.id=f.source_document_id
              WHERE f.entity_id=e.id AND f.active=1 AND d.stale=0 AND f.source_id='sec_edgar'),
              (SELECT max(coalesce(d.indexed_at,d.fetched_at)) FROM documents d
               LEFT JOIN library_files l ON l.document_id=d.id
               WHERE d.company_id=e.id AND d.stale=0 AND coalesce(d.page_count,1)>0
               AND coalesce(l.collection,'filing') NOT IN ('transcript','call'))),
            (SELECT count(*) FROM facts f JOIN documents d ON f.source_document_id=d.id WHERE f.company_id=e.id AND d.stale=0)
              +(SELECT count(*) FROM fact_claims f JOIN documents d ON f.source_document_id=d.id WHERE f.entity_id=e.id AND f.active=1 AND d.stale=0
              AND f.model_id NOT LIKE 'entity.%' AND f.model_id NOT LIKE 'sanctions.%' AND f.model_id NOT LIKE 'fx.%'),
            (SELECT f.id FROM fact_claims f WHERE f.entity_id=e.id AND f.active=1
              ORDER BY f.authority='primary' DESC, f.record_as_of DESC LIMIT 1),
            cast(json_extract(e.external_ids,'$.cik') AS TEXT),cast(json_extract(e.external_ids,'$.lei') AS TEXT),
            (SELECT json_extract(f.extra_json,'$.form') FROM fact_claims f JOIN documents d ON d.id=f.source_document_id
             WHERE f.entity_id=e.id AND f.active=1 AND d.stale=0 AND f.source_id='sec_edgar'
             ORDER BY f.record_as_of DESC,f.id LIMIT 1)
         FROM entities e WHERE e.in_portfolio=1 AND e.kind='company'
         ORDER BY cast(json_extract(e.external_ids,'$.weight') AS REAL) DESC,e.canonical_name")?;
    let mut companies = companies
        .query_map([], |r| {
            Ok(Holding {
                id: r.get(0)?,
                name: r.get(1)?,
                ticker: r.get(2)?,
                weight: r.get(3)?,
                filing: r.get(4)?,
                records: r.get(5)?,
                trace: r.get(6)?,
                cik: r.get(7)?,
                lei: r.get(8)?,
                form: r.get(9)?,
                checks: BTreeMap::new(),
                matches: vec![],
                confirmed: vec![],
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut results=db.prepare(
        "SELECT json_extract(c.subject,'$.entityId'),c.check_id,
          CASE max(CASE c.verdict WHEN 'contradicted' THEN 4 WHEN 'unsupported' THEN 3 WHEN 'not_checked' THEN 2 ELSE 1 END)
             WHEN 4 THEN 'contradicted' WHEN 3 THEN 'unsupported' WHEN 2 THEN 'not_checked' ELSE 'confirmed' END
         FROM check_results c WHERE c.check_run_id=(SELECT id FROM check_runs WHERE status='completed'
         AND (run_id=?1 OR ((?1 IS NULL OR EXISTS(SELECT 1 FROM runs WHERE id=?1 AND scope='sample')) AND suite_id='quarterly_close')) ORDER BY started_at DESC,rowid DESC LIMIT 1)
         AND json_extract(c.subject,'$.entityId') IS NOT NULL GROUP BY 1,2")?;
    let mut rows = results.query([run_id.as_deref()])?;
    while let Some(row) = rows.next()? {
        let id: String = row.get(0)?;
        if let Some(c) = companies.iter_mut().find(|c| c.id == id) {
            c.checks.insert(row.get(1)?, row.get(2)?);
        }
    }
    let mut q=db.prepare("SELECT payload FROM findings WHERE run_id=?1 AND lifecycle NOT IN ('dismissed','resolved','suppressed')
        ORDER BY CASE severity WHEN 'high' THEN 0 WHEN 'medium' THEN 1 ELSE 2 END,id")?;
    let findings = q
        .query_map([run_id.as_deref()], |r| {
            serde_json::from_str(&r.get::<_, String>(0)?).map_err(crate::models::store::json_error)
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut sync = None;
    let mut blind_spots = vec![];
    let mut exported = false;
    // Detection, source synchronization and the check suite persist their
    // gaps separately. Read only the small summaries, not the full snapshots.
    let mut saved = db.prepare(
        "SELECT kind, CASE kind WHEN 'sync' THEN output
             WHEN 'check' THEN json_extract(output,'$.outcome.blindSpots')
             WHEN 'detect' THEN json_extract(output,'$.blindSpots') END
         FROM run_steps WHERE run_id=?1 AND status='completed'
         AND kind IN ('sync','check','detect','export') ORDER BY ordinal",
    )?;
    let mut steps = saved.query([run_id.as_deref()])?;
    while let Some(row) = steps.next()? {
        let output = row.get::<_, Option<String>>(1)?.unwrap_or_default();
        match row.get::<_, String>(0)?.as_str() {
            "sync" => {
                let receipt: crate::runtime::run_integrity::SyncOutput =
                    serde_json::from_str(&output).map_err(crate::models::store::json_error)?;
                blind_spots.extend(receipt.blind_spots.iter().cloned());
                sync = Some(receipt);
            }
            "detect" | "check" if !output.is_empty() => {
                blind_spots.extend(
                    serde_json::from_str::<Vec<crate::contracts::BlindSpot>>(&output)
                        .map_err(crate::models::store::json_error)?,
                );
            }
            "export" => exported = true,
            _ => {}
        }
    }
    Ok(Overview {
        companies,
        checks: registry::CHECKS.iter().map(|c| c.id).collect(),
        run_id,
        last_sweep,
        findings,
        lists: 0,
        stale_lists: Vec::new(),
        exported,
        sync,
        blind_spots,
        sample: false,
    })
}

#[tauri::command]
pub fn watchlist_overview(state: State<'_, AppState>) -> Result<Overview, String> {
    let mut data = state
        .database
        .with_connection(|db| summary(db))
        .map_err(|e| e.to_string())?;
    data.sample = state.database.active_workspace() == crate::contracts::WorkspaceId::Sample;
    let screening = crate::graph::sanctions::matches(&state, None)?;
    data.lists = screening.lists.len();
    data.stale_lists = screening.stale;
    for hit in screening.hits {
        if let Some(row) = data.companies.iter_mut().find(|c| c.id == hit.entity_id) {
            match hit.decision {
                Some(false) => {}
                Some(true) => row.confirmed.push(hit.record_id),
                None => row.matches.push(hit.record_id),
            }
        }
    }
    Ok(data)
}

#[tauri::command]
pub fn import_holdings(
    state: State<'_, AppState>,
    rows: Vec<(String, String, String)>,
) -> Result<(), String> {
    state.require_portfolio()?;
    if rows.is_empty() || rows.len() > 500 {
        return Err("Enter between one and 500 companies.".into());
    }
    state.database.with_connection(|db|{
        let tx=db.transaction()?;
        for (name,symbol,weight) in rows {
            let name=name.trim();
            let weight=weight.trim().trim_end_matches('%').trim();
            if name.is_empty() || name.len()>720 || symbol.len()>32 || (!weight.is_empty()
                && !weight.parse::<rust_decimal::Decimal>().is_ok_and(|n|n>=rust_decimal::Decimal::ZERO && n<=rust_decimal::Decimal::from(100))) {
                return Err(rusqlite::Error::InvalidParameterName("Check company names, tickers and percentage weights.".into()));
            }
            let id=tx.query_row("SELECT id FROM entities WHERE kind='company' AND canonical_name=?1 COLLATE NOCASE
                ORDER BY in_portfolio DESC,id LIMIT 1",[name],|r|r.get::<_,String>(0)).optional()?
                .unwrap_or_else(||crate::runtime::workbook::derive_entity_id(name,None,None,None));
            let mut extra=serde_json::Map::new();
            if !symbol.is_empty(){extra.insert("ticker".into(),symbol.into());}
            if !weight.is_empty(){extra.insert("weight".into(),weight.into());}
            tx.execute("INSERT INTO entities(id,kind,canonical_name,aliases,external_ids,in_portfolio)
                VALUES(?1,'company',?2,'[]',?3,1) ON CONFLICT(id) DO UPDATE SET
                in_portfolio=1,external_ids=json_patch(entities.external_ids,excluded.external_ids)",
                params![id,name,serde_json::Value::Object(extra).to_string()])?;
        }
        tx.commit()
    }).map_err(|e|e.to_string())
}

/// This command only retrieves a public identity. Attaching its evidence still
/// requires the separate, reasoned identity decision in reference_links.
#[tauri::command]
pub async fn watchlist_lookup(
    state: State<'_, AppState>,
    source: String,
    identifier: String,
    refresh: bool,
) -> Result<serde_json::Value, String> {
    state.require_portfolio()?;
    state.require_primary_workspace()?;
    let public = state
        .reference
        .as_deref()
        .ok_or("The public store is unavailable.")?;
    let code = crate::runtime::watchlist_sync::identifier(&source, &identifier)
        .ok_or("Enter a numeric SEC CIK or a 20-character LEI.")?;
    let public_id = if source == "sec_edgar" {
        format!("SEC:{code}")
    } else {
        format!("LEI:{code}")
    };
    if refresh {
        if crate::opendata::offline(public)? {
            return Err(
                "Offline mode is on. Look in saved records or enable public data in Settings."
                    .into(),
            );
        }
        if !crate::opendata::source_enabled(public, &source)? {
            return Err("Turn on this source in Settings to refresh the record.".into());
        }
        let http = state
            .reference_http
            .as_deref()
            .ok_or("The public data client is unavailable.")?;
        let query = crate::sources::connector::SourceQuery {
            entity: Some(code),
            start_date: None,
            end_date: None,
            offline: false,
            force_refresh: true,
        };
        let result = crate::sources::sync::run_source(
            public,
            http,
            &source,
            &query,
            &tokio_util::sync::CancellationToken::new(),
        )
        .await
        .map_err(|e| e.to_string())?;
        if let Some(reason) = result.check.not_checked_reason.clone() {
            return Err(reason);
        }
    }
    state.require_primary_workspace()?;
    public.with_connection(|db|db.query_row(
        "SELECT e.canonical_name,c.fetched_at,c.source_document_id
         FROM entities e JOIN fact_claims c ON c.entity_id=e.id JOIN documents d ON d.id=c.source_document_id
         WHERE e.id=?1 AND e.origin=?2 AND e.in_portfolio=0 AND c.source_id=?2 AND c.active=1 AND d.stale=0
         ORDER BY c.fetched_at DESC,c.id LIMIT 1",params![public_id,source], |r|
        Ok(serde_json::json!({"publicId":public_id,"name":r.get::<_,String>(0)?,"fetched":r.get::<_,i64>(1)?,
                             "document":r.get::<_,String>(2)?}))
    ).optional()).map_err(|e|e.to_string())?
      .ok_or_else(||"No current record for that identifier. Check the ID and source settings.".into())
}
