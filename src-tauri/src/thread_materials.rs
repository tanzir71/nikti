//! Read-only file and citation metadata, plus explicit user saves to the local call plan.
use crate::{AppState, contracts::WorkspaceId};
use rusqlite::{Connection, params};
use serde::Serialize;
use std::collections::BTreeMap;
use tauri::State;
use uuid::Uuid;

#[derive(Serialize, Default)]
pub struct Materials {
    files: BTreeMap<String, FileDetails>,
    questions: Vec<String>,
    calls: Vec<LinkedCall>,
}

#[derive(Serialize)]
struct LinkedCall {
    id: String,
    title: String,
    ended: i64,
    audio: bool,
    answers: usize,
    turns: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FileDetails {
    name: Option<String>,
    hash: String,
    fetched_at: Option<i64>,
    attached: bool,
    pages: Option<i64>,
    public: bool,
    origin: Option<String>,
}

fn file_details(row: &rusqlite::Row<'_>, public: bool) -> rusqlite::Result<(String, FileDetails)> {
    let path: Option<String> = row.get(1)?;
    let origin: Option<String> = row.get(6)?;
    let origin = if public {
        origin.and_then(|url| url::Url::parse(&url).ok()?.host_str().map(str::to_owned))
    } else {
        origin
    };
    Ok((
        row.get(0)?,
        FileDetails {
            name: path.and_then(|p| {
                if origin.as_deref() == Some("Pilot") && p.starts_with("Table · ") {
                    Some(p)
                } else {
                    p.rsplit(['/', '\\']).next().map(str::to_owned)
                }
            }),
            hash: row.get(2)?,
            fetched_at: row.get(3)?,
            attached: row.get(4)?,
            pages: row.get(5)?,
            public: public || origin.as_deref() == Some("Public source"),
            origin,
        },
    ))
}

fn private_materials(db: &Connection, thread: &str) -> rusqlite::Result<Materials> {
    let mut files = db.prepare(
        "SELECT d.id,coalesce(l.title,d.relative_path),d.content_hash,coalesce(d.fetched_at,d.indexed_at),
                t.thread_id IS NOT NULL,d.page_count,l.origin
         FROM documents d LEFT JOIN library_files l ON l.document_id=d.id
         LEFT JOIN thread_documents t ON t.document_id=d.id AND t.thread_id=?1
         WHERE d.stale=0 OR t.thread_id IS NOT NULL ORDER BY d.id",
    )?;
    let files = files
        .query_map([thread], |r| file_details(r, false))?
        .collect::<rusqlite::Result<_>>()?;
    let mut questions = db.prepare(
        "SELECT question FROM call_questions WHERE thread_id=?1 AND answered_at IS NULL
         ORDER BY created_at, rowid",
    )?;
    let questions = questions
        .query_map([thread], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut calls=db.prepare("SELECT c.id,c.title,c.ended_at,
          EXISTS(SELECT 1 FROM call_recordings r WHERE r.call_id=c.id),
          (SELECT count(*) FROM call_turns t JOIN claim_sources_person p ON p.turn_id=t.id WHERE t.call_id=c.id),
          (SELECT count(*) FROM call_turns t WHERE t.call_id=c.id)
        FROM calls c WHERE c.thread_id=?1 AND c.status='ended' AND c.ended_at IS NOT NULL
        ORDER BY c.ended_at DESC,c.rowid DESC")?;
    let calls = calls
        .query_map([thread], |r| {
            Ok(LinkedCall {
                id: r.get(0)?,
                title: r.get(1)?,
                ended: r.get(2)?,
                audio: r.get(3)?,
                answers: r.get(4)?,
                turns: r.get(5)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(Materials {
        files,
        questions,
        calls,
    })
}

#[tauri::command]
pub fn thread_materials(
    state: State<'_, AppState>,
    thread_id: String,
    public_ids: Vec<String>,
) -> Result<Materials, String> {
    let mut result = state
        .database
        .with_connection(|db| private_materials(db, &thread_id))
        .map_err(|err| err.to_string())?;
    if let Some(reference) = &state.reference {
        if !public_ids.is_empty() && state.database.active_workspace() != WorkspaceId::Sample {
            let ids = serde_json::to_string(&public_ids).map_err(|err| err.to_string())?;
            reference
                .with_connection(|db| {
                    let mut query = db.prepare(
                    "SELECT id,relative_path,content_hash,fetched_at,0,page_count,source_url FROM documents
                     WHERE id IN (SELECT value FROM json_each(?1))",
                )?;
                    for entry in query.query_map([ids], |r| file_details(r, true))? {
                        let (id, file) = entry?;
                        result.files.entry(id).or_insert(file);
                    }
                    Ok(())
                })
                .map_err(|err| err.to_string())?;
        }
    }
    Ok(result)
}

#[tauri::command]
pub fn add_call_question(
    state: State<'_, AppState>,
    thread_id: String,
    question: String,
) -> Result<(), String> {
    let text = question.trim();
    if text.is_empty() || text.chars().count() > 8000 {
        return Err("Enter a question of up to 8,000 characters.".into());
    }
    state
        .database
        .with_connection(|db| {
            db.execute(
                "INSERT INTO call_questions(id,thread_id,question,created_at)
             VALUES (?1,?2,?3,unixepoch()) ON CONFLICT(thread_id, question) DO NOTHING",
                params![Uuid::new_v4().to_string(), thread_id, text],
            )?;
            Ok(())
        })
        .map_err(|err| err.to_string())
}
