//! Workspace-local Desk snapshot. This path only reads cached evidence.
use crate::AppState;
use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;
use std::collections::BTreeMap;
use tauri::State;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeskData {
    last_open: Option<i64>,
    companies: Vec<Company>,
    changes: Vec<Change>,
    schedule: Vec<Scheduled>,
    claims: usize,
    workflows: usize,
    pending_calls: usize,
    public_requests: Option<usize>,
    freshness: std::collections::BTreeMap<String, crate::insights::freshness::Freshness>,
}

#[derive(Serialize)]
struct Company {
    id: String,
    name: String,
    symbol: Option<String>,
    changes: usize,
    review: bool,
    latest: Option<i64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Change {
    id: String,
    kind: &'static str,
    company_id: Option<String>,
    title: String,
    symbol: Option<String>,
    detail: String,
    status: String,
    thread_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    review: Option<ReviewTarget>,
    at: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ReviewTarget {
    run_id: String,
    finding_id: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Scheduled {
    kind: String,
    thread_id: String,
    title: String,
    at: i64,
}

type Companies = BTreeMap<String, Company>;

fn documents(
    db: &Connection,
    companies: &mut Companies,
    changes: &mut Vec<Change>,
    since: i64,
) -> rusqlite::Result<()> {
    // Linked snapshots are imported by reference_links. A shared snapshot
    // has no single company_id. Only active, explicitly linked observations
    // establish which companies can see it. Never match on a name or ticker.
    let mut query = db.prepare(
        "SELECT d.id,d.company_id,coalesce(d.indexed_at,d.fetched_at),
                coalesce(l.title,d.relative_path),0
         FROM documents d LEFT JOIN library_files l ON l.document_id=d.id
         WHERE d.company_id IS NOT NULL AND d.stale=0 AND coalesce(l.hidden,0)=0
           AND coalesce(l.origin,'')<>'Public source'
           AND coalesce(d.indexed_at,d.fetched_at) IS NOT NULL
         UNION ALL
         SELECT d.id,f.entity_id,coalesce(d.indexed_at,d.fetched_at),l.title,1
         FROM fact_claims f JOIN documents d ON d.id=f.source_document_id
         JOIN library_files l ON l.document_id=d.id
         JOIN entities e ON e.id=f.entity_id AND e.in_portfolio=1
         WHERE l.origin='Public source' AND d.stale=0 AND l.hidden=0 AND f.active=1
           AND json_extract(f.extra_json,'$.identity_decision') IS NOT NULL
           AND coalesce(d.indexed_at,d.fetched_at) IS NOT NULL
         GROUP BY d.id,f.entity_id",
    )?;
    let mut rows = query.query([])?;
    while let Some(row) = rows.next()? {
        let id: String = row.get(1)?;
        let Some(company) = companies.get_mut(&id) else {
            continue;
        };
        let at: i64 = row.get(2)?;
        company.latest = company.latest.max(Some(at));
        if at <= since {
            continue;
        }
        let document: String = row.get(0)?;
        let path: Option<String> = row.get(3)?;
        let public: bool = row.get(4)?;
        let file = path
            .as_deref()
            .and_then(|path| path.rsplit(['/', '\\']).next())
            .filter(|name| !name.is_empty());
        changes.push(Change {
            id: format!("Local/{document}"),
            kind: "document",
            company_id: Some(id),
            title: company.name.clone(),
            symbol: company.symbol.clone(),
            detail: match file {
                Some(name) if public => format!("Updated evidence from {name}."),
                Some(name) => format!("Added {name} to the library."),
                None => "Document added to the library.".into(),
            },
            status: "New".into(),
            thread_id: None,
            review: None,
            at,
        });
    }
    Ok(())
}

fn private_changes(
    db: &Connection,
    companies: &mut Companies,
    since: i64,
) -> rusqlite::Result<Vec<Change>> {
    let mut changes = Vec::new();
    documents(db, companies, &mut changes, since)?;
    let mut runs = db.prepare(
        "SELECT r.id, t.id, coalesce(t.title, CASE WHEN r.scope='sample' THEN 'Sample watchlist sweep' ELSE r.scope END),
                r.status, r.completed_at,
                (SELECT count(*) FROM findings f WHERE f.run_id = r.id),
                (SELECT json_extract(s.output,'$.publicRequests') FROM run_steps s
                  WHERE s.run_id=r.id AND s.kind='sync' AND s.status='completed' LIMIT 1)
         FROM runs r LEFT JOIN threads t ON t.id = r.thread_id AND t.archived_at IS NULL
         WHERE r.completed_at > ?1",
    )?;
    for row in runs.query_map([since], |r| {
        let count: usize = r.get(5)?;
        let requests = r
            .get::<_, Option<u32>>(6)?
            .map(|n| format!(", {n} public request{}", if n == 1 { "" } else { "s" }))
            .unwrap_or_default();
        Ok(Change {
            id: format!("run/{}", r.get::<_, String>(0)?),
            kind: "run",
            title: r.get(2)?,
            company_id: None,
            symbol: Some("RUN".into()),
            detail: format!(
                "Run finished with {count} finding{}{requests}.",
                if count == 1 { "" } else { "s" }
            ),
            status: r.get(3)?,
            thread_id: r.get(1)?,
            review: Some(ReviewTarget {
                run_id: r.get(0)?,
                finding_id: None,
            }),
            at: r.get(4)?,
        })
    })? {
        changes.push(row?);
    }
    let mut jobs = db.prepare(
        "SELECT r.id,v.title,r.status,r.created_at FROM workflow_runs r
        JOIN workflow_versions v ON r.workflow_id=v.workflow_id AND r.version=v.version
        WHERE r.created_at>?1 AND (r.notify=1 OR r.status='needs_you')",
    )?;
    for row in jobs.query_map([since], |r| {
        Ok(Change {
            id: format!("workflow/{}", r.get::<_, String>(0)?),
            kind: "run",
            company_id: None,
            title: r.get(1)?,
            symbol: Some("WORKFLOW".into()),
            detail: "Open the workflow review.".into(),
            status: r.get(2)?,
            thread_id: None,
            review: None,
            at: r.get(3)?,
        })
    })? {
        changes.push(row?);
    }
    let mut findings = db.prepare(
        "SELECT f.id, coalesce(r.completed_at, r.created_at), t.id, f.severity,
                json_extract(f.payload, '$.entities[0]'), json_extract(f.payload, '$.headline'), f.detector, f.run_id
         FROM findings f JOIN runs r ON f.run_id=r.id
         LEFT JOIN threads t ON r.thread_id=t.id AND t.archived_at IS NULL
         WHERE f.lifecycle = 'new' OR f.lifecycle = 'New'",
    )?;
    let mut rows = findings.query([])?;
    while let Some(row) = rows.next()? {
        let key: Option<String> = row.get(4)?;
        let at: i64 = row.get(1)?;
        let company = key.as_ref().and_then(|id| companies.get_mut(id));
        if at > since {
            let c = company.as_deref();
            changes.push(Change {
                id: format!("finding/{}/{}", row.get::<_, String>(0)?, at),
                kind: "finding",
                company_id: c.map(|company| company.id.clone()),
                title: c
                    .map(|company| company.name.clone())
                    .or(key)
                    .unwrap_or(row.get(6)?),
                symbol: c.and_then(|company| company.symbol.clone()),
                detail: row.get::<_, Option<String>>(5)?.unwrap_or(row.get(6)?),
                status: row.get(3)?,
                thread_id: row.get(2)?,
                review: Some(ReviewTarget {
                    run_id: row.get(7)?,
                    finding_id: Some(row.get(0)?),
                }),
                at,
            });
        }
        if let Some(c) = company {
            c.latest = c.latest.max(Some(at));
        }
    }
    crate::ledger::refresh_tracking(db)?;
    // The rail orders companies by their most recent activity, even
    // after the visit boundary has moved past the event.
    let mut activity = db.prepare(
        "SELECT entity_id,max(at) FROM (
           SELECT t.entity_id,t.changed_at AS at FROM claim_tracking t
             JOIN ledger_inputs i ON i.id=t.ledger_id WHERE t.changed_at IS NOT NULL
           UNION ALL
           SELECT company,ended_at FROM calls WHERE company IS NOT NULL AND ended_at IS NOT NULL
         ) GROUP BY entity_id",
    )?;
    for row in activity.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? {
        let (id, at) = row?;
        if let Some(c) = companies.get_mut(&id) {
            c.latest = c.latest.max(Some(at));
        }
    }
    let mut tracked = db.prepare(
        "SELECT t.ledger_id,t.entity_id,t.period,t.status,t.changed_at
         FROM claim_tracking t JOIN ledger_inputs i ON i.id=t.ledger_id
         WHERE t.changed_at>?1",
    )?;
    let mut rows = tracked.query([since])?;
    while let Some(row) = rows.next()? {
        let id: String = row.get(1)?;
        let at = row.get(4)?;
        let c = companies.get(&id);
        changes.push(Change {
            id: format!("tracked/{}", row.get::<_, String>(0)?),
            kind: "finding",
            company_id: Some(id.clone()),
            title: c.map(|c| c.name.clone()).unwrap_or(id),
            symbol: c.and_then(|c| c.symbol.clone()),
            detail: format!(
                "New evidence for {} prompted a forecast review.",
                row.get::<_, String>(2)?
            ),
            status: row.get(3)?,
            thread_id: None,
            review: None,
            at,
        });
    }
    let mut sessions = db.prepare(
        "SELECT c.id,c.title,c.company,c.thread_id,c.ended_at,c.kind,
        (SELECT count(*) FROM call_turns t WHERE t.call_id=c.id),
        coalesce(json_array_length(c.plan,'$.questions'),0),
        (SELECT count(*) FROM call_turns t JOIN claim_sources_person p ON p.turn_id=t.id WHERE t.call_id=c.id),
        EXISTS(SELECT 1 FROM call_recordings a WHERE a.call_id=c.id),
        EXISTS(SELECT 1 FROM call_events e WHERE e.call_id=c.id AND e.kind='recovered')
        FROM calls c WHERE c.ended_at>?1",
    )?;
    for row in sessions.query_map([since], |r| {
        let id = r.get::<_, Option<String>>(2)?;
        let at = r.get(4)?;
        let listen = r.get::<_, String>(5)? == "listen";
        let turns: usize = r.get(6)?;
        let total: usize = r.get(7)?;
        let answered: usize = r.get(8)?;
        let audio: bool = r.get(9)?;
        let recovered: bool = r.get(10)?;
        let mut detail = if !listen && total > 0 {
            format!("{answered} of {total} questions answered.")
        } else {
            format!(
                "{turns} transcript {}.",
                if turns == 1 { "entry" } else { "entries" }
            )
        };
        let (status, saved) = if recovered {
            ("Review", "Review the recovered session.")
        } else if turns == 0 && !audio {
            ("Ended", "No transcript or recording saved.")
        } else {
            (
                if !listen && answered > 0 {
                    "Answered"
                } else {
                    "Done"
                },
                match (turns > 0, audio) {
                    (true, true) => "Transcript and recording saved.",
                    (false, true) => "Recording saved.",
                    _ => "Transcript saved.",
                },
            )
        };
        detail.push(' ');
        detail.push_str(saved);
        Ok(Change {
            id: format!("call/{}", r.get::<_, String>(0)?),
            kind: "call",
            company_id: id,
            title: r.get(1)?,
            symbol: Some(if listen { "LISTEN" } else { "CALL" }.into()),
            detail,
            status: status.into(),
            thread_id: r.get(3)?,
            review: None,
            at,
        })
    })? {
        changes.push(row?);
    }
    Ok(changes)
}

// A batch can index many filings and finish the sweep within one second.
// Surface the findings first without hiding any of the underlying files.
fn order_changes(changes: &mut [Change]) {
    let priority = |change: &Change| match change.kind {
        "finding" => 0,
        "document" => 2,
        _ => 1,
    };
    changes.sort_by(|a, b| {
        b.at.cmp(&a.at)
            .then_with(|| priority(a).cmp(&priority(b)))
            .then_with(|| a.id.cmp(&b.id))
            .then_with(|| a.company_id.cmp(&b.company_id))
    });
}

fn previous_visit(db: &Connection, visit: i64) -> rusqlite::Result<Option<i64>> {
    let read = |key: &str| {
        db.query_row(
            "SELECT nullif(cast(value AS INTEGER),0) FROM app_metadata WHERE key=?1",
            [key],
            |row| row.get::<_, Option<i64>>(0),
        )
        .optional()
        .map(Option::flatten)
    };
    let previous = read("desk.last_open")?;
    // Keep the same boundary across refreshes and repeated component mounts.
    if previous.is_some_and(|value| value >= visit) {
        return read("desk.previous_open");
    }
    db.execute(
        "INSERT INTO app_metadata(key, value) VALUES ('desk.previous_open',?1),('desk.last_open',?2)
         ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        rusqlite::params![previous.unwrap_or(0).to_string(), visit.to_string()],
    )?;
    Ok(previous)
}

#[tauri::command(async)]
pub fn desk_changes_since(
    state: State<'_, AppState>,
    last_open: Option<i64>,
    visit: i64,
    today: i64,
) -> Result<DeskData, String> {
    let (mut data, mut companies) = state.database.with_connection(|db| {
        let tx = db.transaction()?;
        let previous = previous_visit(&tx, visit)?;
        let boundary = last_open.or(previous);
        let mut companies = Companies::new();
        {
            let mut query = tx.prepare(
                "SELECT id, canonical_name, coalesce(json_extract(external_ids, '$.ticker'),
                 json_extract(external_ids, '$.symbol'), json_extract(external_ids, '$.tadawul_symbol'))
                  ,EXISTS(SELECT 1 FROM disagreements d WHERE d.entity_id=entities.id AND d.status='open')
                 FROM entities WHERE in_portfolio=1 AND kind='company'",
            )?;
            let mut rows = query.query([])?;
            while let Some(row) = rows.next()? {
                let id: String = row.get(0)?;
                companies.insert(id.clone(), Company {
                    id, name: row.get(1)?, symbol: row.get(2)?, changes: 0, review: row.get(3)?, latest: None,
                });
            }
        }
        let changes = private_changes(&tx, &mut companies, boundary.unwrap_or(0))?;
        let mut schedule = Vec::new();
        {
            let mut query = tx.prepare(
                "SELECT t.id,t.title,a.next_run_at,'thread' FROM automations a JOIN threads t ON a.thread_id=t.id
                 WHERE a.enabled=1 AND t.archived_at IS NULL
                 UNION ALL SELECT w.id,v.title,w.next_at,'workflow' FROM workflows w JOIN workflow_versions v
                    ON w.id=v.workflow_id AND w.version=v.version WHERE w.enabled=1 AND w.next_at IS NOT NULL
                 UNION ALL SELECT id,title,scheduled_at,'call' FROM calls
                    WHERE status='planned' AND scheduled_at IS NOT NULL ORDER BY 3",
            )?;
            for item in query.query_map([], |r| Ok(Scheduled {
                thread_id: r.get(0)?, title: r.get(1)?, at: r.get(2)?, kind:r.get(3)?,
            }))? {
                schedule.push(item?);
            }
        }
        let pending_calls=tx.query_row("SELECT count(*) FROM calls WHERE status='planned'",[],|r|r.get(0))?;
        let claims = crate::ledger::pending_reviews(&tx)?;
        let freshness=crate::insights::freshness::estimates(&tx,chrono::Utc::now().date_naive())?;
        let workflows = tx.query_row("SELECT (SELECT count(*) FROM automations)+(SELECT count(*) FROM workflows WHERE enabled=1)", [], |r| r.get(0))?;
        tx.commit()?;
        Ok((DeskData {
            last_open: boundary, companies: vec![], changes, schedule, claims, workflows, pending_calls,
            public_requests: None, freshness,
        }, companies))
    }).map_err(|e| e.to_string())?;
    if state.database.active_workspace() != crate::contracts::WorkspaceId::Sample
        && let Some(reference) = &state.reference
    {
        data.public_requests = Some(reference.with_connection(|db| {
            db.query_row(
                "SELECT count(*) FROM network_log WHERE requested_at >= ?1 AND blocked_reason IS NULL AND tier='public'",
                [today], |row| row.get(0),
            )
        }).map_err(|e| e.to_string())?);
    }
    order_changes(&mut data.changes);
    for change in &data.changes {
        if let Some(company) = change
            .company_id
            .as_ref()
            .and_then(|id| companies.get_mut(id))
        {
            company.changes += 1;
        }
    }
    data.companies = companies.into_values().collect();
    data.companies
        .sort_by(|a, b| b.latest.cmp(&a.latest).then_with(|| a.name.cmp(&b.name)));
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn give_findings_priority_only_when_timestamps_tie() {
        let change = |id: &str, kind: &'static str, at: i64| Change {
            id: id.to_owned(),
            kind,
            at,
            title: String::new(),
            symbol: None,
            company_id: None,
            thread_id: None,
            review: None,
            detail: String::new(),
            status: String::new(),
        };
        let mut rows = [
            change("Local/b", "document", 10),
            change("run/1", "run", 10),
            change("Local/c", "document", 11),
            change("finding/1", "finding", 10),
            change("Local/a", "document", 10),
        ];
        order_changes(&mut rows);
        assert_eq!(
            rows.map(|v| v.id),
            ["Local/c", "finding/1", "run/1", "Local/a", "Local/b"]
        );
    }

    #[test]
    fn desk_findings_keep_their_run_and_finding_ids() {
        let database = crate::index::database::Database::open_in_memory().unwrap();
        database
            .with_connection(|db| {
                crate::index::sample::seed(db)?;
                let changes = private_changes(db, &mut Companies::new(), 0)?;
                let targets: Vec<_> = changes
                    .iter()
                    .filter(|c| c.kind == "finding")
                    .filter_map(|c| c.review.as_ref())
                    .collect();
                assert!(!targets.is_empty());
                for target in targets {
                    let id = target.finding_id.as_deref().unwrap();
                    let saved: String = db.query_row(
                    "SELECT json_extract(payload,'$.id') FROM findings WHERE id=?1 AND run_id=?2",
                    rusqlite::params![id, target.run_id], |row| row.get(0),
                )?;
                    assert_eq!(saved, id);
                }
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn shared_snapshot_is_one_change_per_confirmed_company_only() -> rusqlite::Result<()> {
        let db = Connection::open_in_memory()?;
        db.execute_batch(
            r#"
            CREATE TABLE documents(id,company_id,indexed_at,fetched_at,relative_path,stale);
            CREATE TABLE library_files(document_id,title,hidden,origin);
            CREATE TABLE entities(id,in_portfolio);
            CREATE TABLE fact_claims(source_document_id,entity_id,active,extra_json);
            INSERT INTO entities VALUES ('a',1),('b',1),('c',1),('d',0);
            INSERT INTO documents VALUES ('shared',NULL,20,10,NULL,0),
                ('own','b',10,5,'note.pdf',0),('old','c',21,20,NULL,1);
            INSERT INTO library_files VALUES ('shared','Company register',0,'Public source');
            INSERT INTO fact_claims VALUES
                ('shared','a',1,'{"identity_decision":"first"}'),
                ('shared','a',1,'{"identity_decision":"first"}'),
                ('shared','b',1,'{"identity_decision":"second"}'),
                ('shared','c',0,'{"identity_decision":"previous"}'),
                ('shared','c',1,'{}'),
                ('shared','d',1,'{"identity_decision":"removed"}');
        "#,
        )?;
        let mut companies = Companies::new();
        for id in ["a", "b", "c"] {
            companies.insert(
                id.into(),
                Company {
                    id: id.into(),
                    name: id.into(),
                    symbol: None,
                    changes: 0,
                    review: false,
                    latest: None,
                },
            );
        }
        let mut items = vec![];
        documents(&db, &mut companies, &mut items, 10)?;
        let mut matches = items
            .iter()
            .map(|r| r.company_id.as_deref().unwrap())
            .collect::<Vec<_>>();
        matches.sort();
        assert_eq!(matches, ["a", "b"]);
        assert!(items.iter().all(|r| r.id == "Local/shared"));
        assert_eq!(companies["b"].latest, Some(20));
        assert_eq!(companies["c"].latest, None);
        items.clear();
        documents(&db, &mut companies, &mut items, 20)?;
        assert!(items.is_empty());
        db.execute("UPDATE library_files SET hidden=1", [])?;
        documents(&db, &mut companies, &mut items, 0)?;
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].id, "Local/own");
        Ok(())
    }
}
