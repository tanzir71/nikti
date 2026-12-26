mod cached;
mod covenant;
pub(crate) mod draft;
mod filings;
mod screening;

#[derive(Default)]
struct Batch {
    filings: filings::Batch,
    lists: screening::Batch,
}

pub(crate) mod run;
pub(crate) mod suggestions;
mod sweep;
use crate::{AppState, runtime::run_integrity::Sources};
use chrono::{Days, Local, TimeZone, Utc};
use draft::{Draft, Trigger};
use rusqlite::{Connection, TransactionBehavior, params};
use serde_json::{Value, json};
use tauri::State;
use uuid::Uuid;

fn sql_error(e: impl ToString) -> rusqlite::Error {
    rusqlite::Error::InvalidParameterName(e.to_string())
}
fn err(e: impl ToString) -> String {
    e.to_string()
}

fn cursor(db: &Connection, d: &Draft) -> rusqlite::Result<Option<String>> {
    let value = match d.trigger {
        Trigger::Folder => db
            .query_row(
                "SELECT coalesce(max(rowid),0) FROM folder_receipts
            WHERE document_id IS NOT NULL AND undone_at IS NULL",
                [],
                |r| r.get::<_, i64>(0),
            )?
            .to_string(),
        Trigger::Figure => db.query_row(
            "SELECT coalesce(group_concat(token,'|'),'') FROM (
            SELECT ledger_id||':'||coalesce(last_input,'') AS token FROM claim_tracking
            WHERE (?1 IS NULL OR entity_id=?1) ORDER BY ledger_id)",
            [&d.entity_id],
            |r| r.get(0),
        )?,
        Trigger::Filing => filings::cursor(db, d)?,
        _ => return Ok(None),
    };
    Ok(Some(value))
}

fn next(d: &Draft, now: i64, first: bool) -> Option<i64> {
    match d.trigger {
        Trigger::Manual => None,
        Trigger::Once => {
            if first {
                d.at
            } else {
                None
            }
        }
        Trigger::Interval => now.checked_add(d.interval),
        Trigger::Filing => {
            let today = Local.timestamp_opt(now, 0).single()?.date_naive();
            (0..=2)
                .filter_map(|n| {
                    let time = today
                        .checked_add_days(Days::new(n))?
                        .and_hms_opt(d.hour, 0, 0)?;
                    Local
                        .from_local_datetime(&time)
                        .earliest()
                        .map(|t| t.timestamp())
                })
                .find(|t| *t > now)
        }
        Trigger::Folder | Trigger::Figure => Some(now + 60),
    }
}

#[tauri::command]
pub fn workflow_save(
    state: State<'_, AppState>,
    id: Option<Uuid>,
    mut draft: Draft,
    version: i64,
) -> Result<String, String> {
    state.require_portfolio()?;
    draft::validate(&mut draft)?;
    let now = Utc::now().timestamp();
    if draft.trigger == Trigger::Once && draft.at.is_none_or(|at| at <= now) {
        return Err("Choose a date in the future.".into());
    }
    let key = id.unwrap_or_else(Uuid::new_v4).to_string();
    state.database.with_connection(|db|{
        let tx=db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let previous=tx.query_row("SELECT coalesce(max(version),0) FROM workflows WHERE id=?1",[&key],|r|r.get::<_,i64>(0))?;
        if previous!=version || (id.is_some() && previous==0){return Err(sql_error("This workflow changed. Reopen it to edit the latest version."));}
        let version=previous+1;
        let start=cursor(&tx,&draft)?;
        tx.execute("INSERT INTO workflows(id,version,enabled,next_at,cursor,updated_at) VALUES(?1,?2,1,?3,?4,?5)
            ON CONFLICT(id) DO UPDATE SET version=excluded.version,enabled=1,next_at=excluded.next_at,
            cursor=excluded.cursor,missed_at=NULL,updated_at=excluded.updated_at",
            params![key,version,next(&draft,now,true),start,now])?;
        tx.execute("INSERT INTO workflow_versions VALUES(?1,?2,?3,?4,?5)",
            params![key,version,draft.title,json!(draft).to_string(),now])?;
        for (i,step) in draft.steps.iter().enumerate(){
            tx.execute("INSERT INTO workflow_steps VALUES(?1,?2,?3,?4,?5,?6)",
                params![key,version,i,json!(step.verb).as_str(),step.sentence,json!(step.params).to_string()])?;
        }
        tx.commit()?;
        Ok(key)
    }).map_err(err)
}

#[tauri::command]
pub fn workflow_pause(state: State<'_, AppState>, id: Uuid) -> Result<(), String> {
    state
        .database
        .with_connection(|db| {
            db.execute(
                "UPDATE workflows SET enabled=0 WHERE id=?1",
                [id.to_string()],
            )
        })
        .map(|_| ())
        .map_err(err)
}

#[tauri::command]
pub fn workflow_list(state: State<'_, AppState>) -> Result<Value, String> {
    let mut listing=state.database.with_connection(|db|{
        let mut q=db.prepare("SELECT w.id,w.version,w.enabled,w.next_at,w.missed_at,v.definition
            FROM workflows w JOIN workflow_versions v ON w.id=v.workflow_id AND w.version=v.version ORDER BY w.updated_at DESC")?;
        let items=q.query_map([],|r|Ok(json!({"id":r.get::<_,String>(0)?,"version":r.get::<_,i64>(1)?,
            "enabled":r.get::<_,bool>(2)?,"nextAt":r.get::<_,Option<i64>>(3)?,"missedAt":r.get::<_,Option<i64>>(4)?,
            "draft":serde_json::from_str::<Value>(&r.get::<_,String>(5)?).map_err(sql_error)?})))?.collect::<rusqlite::Result<Vec<_>>>()?;
        let covenant_series = covenant::options(db)?;
        let mut q=db.prepare("SELECT DISTINCT period FROM ledger_inputs UNION SELECT DISTINCT period FROM company_observations ORDER BY period DESC LIMIT 120")?;
        let periods=q.query_map([],|r|r.get::<_,String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
        let mut q=db.prepare("SELECT id,workflow_id,version,status,created_at FROM workflow_runs ORDER BY created_at DESC LIMIT 100")?;
        let runs=q.query_map([],|r|Ok(json!({"id":r.get::<_,String>(0)?,"workflow":r.get::<_,String>(1)?,
            "version":r.get::<_,i64>(2)?,"status":r.get::<_,String>(3)?,"at":r.get::<_,i64>(4)?})))?.collect::<rusqlite::Result<Vec<_>>>()?;
        let templates=crate::playbooks::catalogue().iter().map(|p|p.title.en.clone()).collect::<Vec<_>>();
        let mut q=db.prepare("SELECT id,canonical_name FROM entities WHERE in_portfolio=1 ORDER BY canonical_name,id")?;
        let companies=q.query_map([],|r|Ok(json!({"id":r.get::<_,String>(0)?,"name":r.get::<_,String>(1)?})))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(json!({"items":items,"periods":periods,"runs":runs,"templates":templates,"covenantSeries":covenant_series,
            "companies":companies,"concepts":crate::concepts::summaries(),"sweeps":sweep::history(db)?}))
    }).map_err(err)?;
    listing["publicPeriods"] = json!(cached::periods(cached::reference(
        &state.database,
        state.reference.as_deref()
    )));
    Ok(listing)
}

#[tauri::command]
pub fn workflow_review(state: State<'_, AppState>, run_id: Uuid) -> Result<Value, String> {
    state
        .database
        .with_connection(|db| {
            db.query_row(
                "SELECT output FROM workflow_runs WHERE id=?1",
                [run_id.to_string()],
                |r| serde_json::from_str(&r.get::<_, String>(0)?).map_err(sql_error),
            )
        })
        .map_err(err)
}

#[tauri::command]
pub async fn workflow_rehearse(
    state: State<'_, AppState>,
    mut draft: Draft,
    period: Option<String>,
) -> Result<Value, String> {
    draft::validate(&mut draft)?;
    let db = state.database.clone();
    let reference = state.reference.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if draft.sweep {
            return sweep::rehearse(&db, &draft, period.as_deref());
        }
        let public = cached::reference(&db, reference.as_deref());
        db.with_connection(|conn| run::evaluate(conn, public, &draft, period.as_deref(), true))
            .map_err(err)
    })
    .await
    .map_err(err)?
}

// Snapshot the exact workflow version before any public I/O. Never hold a
// database transaction during a sweep or use a newly edited version to
// interpret an earlier result.
fn execute(
    sources: Sources<'_>,
    id: &str,
    now: i64,
    manual: bool,
    batch: &mut Batch,
) -> Result<Option<Value>, String> {
    let db = sources.portfolio;
    let workspace = db.active_workspace();
    let public = cached::reference(db, sources.reference);
    let (version, at, raw) = db
        .with_connection(|conn| {
            conn.query_row(
                "SELECT w.version,w.next_at,v.definition FROM workflows w
             JOIN workflow_versions v ON v.workflow_id=w.id AND v.version=w.version
             WHERE w.id=?1 AND w.enabled=1",
                [id],
                |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, Option<i64>>(1)?,
                        r.get::<_, String>(2)?,
                    ))
                },
            )
        })
        .map_err(err)?;
    if !manual && at.is_none_or(|at| at > now) {
        return Ok(None);
    }
    let mut draft: Draft = serde_json::from_str(&raw).map_err(err)?;
    draft::validate(&mut draft)?;
    let missed = !manual && at.is_some_and(|t| now.saturating_sub(t) > 120);
    if draft.trigger == Trigger::Filing && !missed {
        batch.filings.refresh(sources, &draft)?;
    }
    if db.active_workspace() != workspace {
        return Err("The workspace changed during the workflow.".into());
    }
    let job = db.with_connection(|conn|{
        let tx=conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let old:Option<String>=tx.query_row(
            "SELECT cursor FROM workflows WHERE id=?1 AND version=?2 AND enabled=1 AND next_at IS ?3",
            params![id,version,at], |r|r.get(0))?;
        if draft.trigger==Trigger::Figure {crate::ledger::refresh_tracking(&tx)?;}
        let new=cursor(&tx,&draft)?;
        let unchanged=match (&draft.trigger,old.as_deref(),new.as_deref()) {
            (Trigger::Filing,Some(previous),Some(current)) => !missed && !filings::has_arrivals(previous,current)?,
            (_,Some(previous),Some(current)) => previous==current,
            _=>false,
        };
        if !manual && unchanged {
            tx.execute("UPDATE workflows SET next_at=?2,cursor=?3 WHERE id=?1",params![id,next(&draft,now,false),new])?;
            tx.commit()?;
            return Ok(None);
        }
        if missed {
            tx.execute("UPDATE workflows SET missed_at=next_at,next_at=NULL WHERE id=?1",[id])?;
            tx.commit()?;
            return Ok(None);
        }
        tx.commit()?;
        Ok(Some(new))
    }).map_err(err)?;
    let Some(new) = job else {
        return Ok(None);
    };
    let prepared = if draft.sweep {
        Some(sweep::run(sources, &draft)?)
    } else if draft.sanctions && draft.refresh_lists {
        let checks=batch.lists.refresh(sources)?;
        if db.active_workspace()!=workspace {
            return Err("The workspace changed during the list refresh.".into());
        }
        Some(db.with_connection(|conn|screening::output(conn,public,&draft,None,&checks)).map_err(err)?)
    } else {
        None
    };
    if db.active_workspace() != workspace {
        return Err("The workspace changed during the workflow.".into());
    }
    db.with_connection(|conn|{
        let tx=conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if !manual && !tx.prepare("SELECT 1 FROM workflows WHERE id=?1 AND version=?2 AND enabled=1 AND next_at IS ?3")?
            .exists(params![id,version,at])? {
            return Ok(None);
        }
        let result=run::record(&tx,public,id,version,&draft,now,prepared)?;
        tx.execute("UPDATE workflows SET missed_at=NULL,next_at=?2,cursor=?3 WHERE id=?1 AND version=?4 AND enabled=1",
            params![id,next(&draft,now,false),new,version])?;
        tx.commit()?;
        Ok(Some(result))
    }).map_err(err)
}

#[tauri::command]
pub async fn workflow_run(state: State<'_, AppState>, id: Uuid) -> Result<Value, String> {
    let db = state.database.clone();
    let reference = state.reference.clone();
    let http = state.reference_http.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let sources = Sources {
            portfolio: &db,
            reference: reference.as_deref(),
            http: http.as_deref(),
        };
        execute(
            sources,
            &id.to_string(),
            Utc::now().timestamp(),
            true,
            &mut Batch::default(),
        )?
        .ok_or_else(|| "No run is due.".into())
    })
    .await
    .map_err(err)?
}

pub(crate) fn run_due(sources: Sources<'_>, now: i64) -> Result<Vec<String>, String> {
    let db = sources.portfolio;
    let ids=db.with_connection(|conn|{
        let mut q=conn.prepare("SELECT id,version,next_at FROM workflows WHERE enabled=1 AND next_at<=?1 ORDER BY next_at,id LIMIT 20")?;
        q.query_map([now],|r|Ok((r.get::<_,String>(0)?,r.get::<_,i64>(1)?,r.get::<_,i64>(2)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()
    }).map_err(err)?;
    let mut notices = vec![];
    let mut batch = Batch::default();
    for (id, version, due) in ids {
        match execute(sources, &id, now, false, &mut batch) {
            Ok(Some(output)) if output["notify"] == true || output["status"] == "needs_you" => {
                notices.push(
                    output["title"]
                        .as_str()
                        .unwrap_or("Workflow review")
                        .to_owned(),
                );
            }
            Err(reason) => {
                // A single unavailable source must not starve other schedules.
                let failed=db.with_connection(|conn| {
                    let tx=conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
                    let changed=tx.execute("UPDATE workflows SET missed_at=next_at,next_at=NULL
                        WHERE id=?1 AND enabled=1 AND version=?2 AND next_at=?3",params![id,version,due])?;
                    if changed==0{return Ok(false);}
                    let title:String=tx.query_row("SELECT title FROM workflow_versions WHERE workflow_id=?1 AND version=?2",params![id,version],|r|r.get(0))?;
                    let key=Uuid::new_v4().to_string();
                    let message="The scheduled run could not finish. Open the workflow to retry.";
                    let output=json!({"id":key,"version":version,"title":title,"period":null,"status":"failed","memo":message,
                        "questions":[],"answers":[],"differences":[],"gaps":[],"steps":[{"verb":"when","status":"failed","result":reason}]});
                    tx.execute("INSERT INTO workflow_runs(id,workflow_id,version,status,output,created_at,notify)
                        VALUES(?1,?2,?3,'failed',?4,?5,1)",params![key,id,version,output.to_string(),now])?;
                    tx.execute("INSERT INTO workflow_run_steps VALUES(?1,0,'failed',?2)",params![key,reason])?;
                    tx.commit()?;
                    Ok(true)
                }).map_err(err)?;
                if failed {
                    notices.push("Scheduled workflow needs review".into());
                }
            }
            _ => {}
        }
    }
    Ok(notices)
}

#[tauri::command]
pub fn activity_list(state: State<'_, AppState>) -> Result<Vec<Value>, String> {
    state.database.with_connection(|db|{
        let mut q=db.prepare("SELECT 'workflow',r.id,v.title,r.status,r.created_at,NULL FROM workflow_runs r
            JOIN workflow_versions v ON v.workflow_id=r.workflow_id AND v.version=r.version
            UNION ALL SELECT CASE WHEN coalesce(artifact_v2,artifact_v1) IS NULL THEN 'document' ELSE 'report' END,
            coalesce(artifact_v2,artifact_v1,id),replace(template,'_',' '),state,created_at,thread_id FROM document_jobs
            UNION ALL SELECT 'call',id,title,CASE status WHEN 'planned' THEN 'needs_you'
                WHEN 'ended' THEN 'done' ELSE 'running' END,coalesce(ended_at,started_at,created_at),thread_id FROM calls
                WHERE NOT EXISTS(SELECT 1 FROM call_events e WHERE e.call_id=calls.id AND e.kind='deleted')
            UNION ALL SELECT 'sweep',r.id,coalesce(t.title,'Portfolio sweep'),r.status,r.created_at,t.id
            FROM runs r LEFT JOIN threads t ON t.id=r.thread_id
            UNION ALL SELECT 'import',d.id,coalesce(l.title,d.relative_path,d.id),'done',d.indexed_at,NULL
            FROM documents d LEFT JOIN library_files l ON l.document_id=d.id WHERE d.stale=0 AND d.indexed_at IS NOT NULL
            AND NOT EXISTS(SELECT 1 FROM folder_receipts r WHERE r.document_id=d.id)
            ORDER BY 5 DESC LIMIT 250")?;
        let rows=q.query_map([],|r|Ok(json!({"kind":r.get::<_,String>(0)?,"id":r.get::<_,String>(1)?,
            "title":r.get::<_,String>(2)?,"status":r.get::<_,String>(3)?,"at":r.get::<_,i64>(4)?,
            "thread":r.get::<_,Option<String>>(5)?})))?;
        rows.collect()
    }).map_err(err)
}
