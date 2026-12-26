mod agent;
mod capture;
mod claims;
pub(crate) mod deletion;
mod guard;
pub(crate) mod playback;
pub(crate) mod preview;
pub(crate) mod recording;
pub(crate) mod restrictions;
mod screening;
use crate::{AppState, voice, workspace};
pub use recording::*;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{fs, path::PathBuf};
use tauri::State;
use tauri_plugin_dialog::DialogExt;
use uuid::Uuid;

#[derive(Deserialize, Serialize, Clone)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Question {
    text: String,
    expected: String,
    origin: String,
    question_id: Option<String>,
}
#[derive(Deserialize, Serialize, Clone)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Plan {
    title: String,
    company: Option<String>,
    thread_id: Option<String>,
    number: String,
    source: String,
    analyst: String,
    callback: String,
    jurisdiction: String,
    // An optional clock for planning. It never authorizes a call or sets
    // the trusted destination time used by the transport.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    destination_zone: Option<String>,
    questions: Vec<Question>,
}
fn err(e: impl ToString) -> String {
    e.to_string()
}
fn hash(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}
fn event(db: &Connection, id: &str, kind: &str, detail: &str) -> Result<String, String> {
    let key = Uuid::new_v4().to_string();
    db.execute(
        "INSERT INTO call_events VALUES(?1,?2,?3,unixepoch(),?4)",
        params![key, id, kind, detail],
    )
    .map_err(err)?;
    Ok(key)
}

pub(crate) fn from_workflow(
    db: &Connection,
    title: &str,
    questions: &[String],
    company: Option<String>,
) -> rusqlite::Result<String> {
    let plan = Plan {
        title: title.to_owned(),
        company,
        thread_id: None,
        number: String::new(),
        source: String::new(),
        analyst: String::new(),
        callback: String::new(),
        jurisdiction: "Other".into(),
        destination_zone: None,
        questions: questions
            .iter()
            .map(|q| Question {
                text: q.clone(),
                expected: "Free text".into(),
                origin: "Workflow".into(),
                question_id: None,
            })
            .collect(),
    };
    insert(db, &plan, "copilot", None)
}

fn insert(
    db: &Connection,
    plan: &Plan,
    kind: &str,
    scheduled: Option<i64>,
) -> rusqlite::Result<String> {
    let id = Uuid::new_v4().to_string();
    let encoded = json!(plan).to_string();
    let fingerprint = hash(encoded.as_bytes());
    db.execute("INSERT INTO calls(id,kind,status,title,company,thread_id,plan,created_at,plan_hash,scheduled_at)
        VALUES(?1,?2,'planned',?3,?4,?5,?6,unixepoch(),?7,?8)",
        params![id,kind,plan.title,plan.company,plan.thread_id,encoded,fingerprint,scheduled])?;
    db.execute(
        "INSERT INTO call_events VALUES(?1,?2,'planned',unixepoch(),?3)",
        params![Uuid::new_v4().to_string(), id, fingerprint],
    )?;
    Ok(id)
}

#[tauri::command]
pub fn call_plan(
    state: State<'_, AppState>,
    kind: String,
    plan: Plan,
    scheduled: Option<i64>,
    existing: Option<Uuid>,
) -> Result<String, String> {
    state.require_portfolio()?;
    if !matches!(kind.as_str(), "listen" | "copilot" | "agent")
        || plan.title.trim().is_empty()
        || plan.title.len() > 180
        || plan.questions.len() > 100
        || plan.questions.iter().any(|q| {
            q.text.trim().is_empty()
                || q.text.len() > 8000
                || !matches!(
                    q.expected.as_str(),
                    "A date" | "A number" | "Yes or no" | "Free text"
                )
        })
    {
        return Err("Check the title, questions and expected answer types.".into());
    }
    if plan.destination_zone.as_deref().is_some_and(|zone| {
        zone.is_empty() || zone.len() > 80 || !zone.bytes().all(|c|
            c.is_ascii_alphanumeric() || matches!(c, b'/' | b'_' | b'+' | b'-'))
    }) {
        return Err("Choose a destination time zone from the list.".into());
    }
    if kind == "agent" && plan.questions.iter().any(|q| guard::sensitive(&q.text)) {
        return Err("Only ask about public information.".into());
    }
    if !plan.number.is_empty() && guard::number(&plan.number).is_none() {
        return Err("Use a full international phone number.".into());
    }
    state
        .database
        .with_connection(|db| {
            let tx = db.transaction()?;
            for q in &plan.questions {
                if let Some(source) = &q.question_id {
                    let matched=tx.prepare("SELECT 1 FROM call_questions WHERE id=?1 AND thread_id=?2 AND question=?3 AND answered_at IS NULL")?
                        .exists(params![source, plan.thread_id, q.text])?;
                    if !matched {
                        return Err(rusqlite::Error::InvalidParameterName("Remove questions already answered or linked to another thread.".into()));
                    }
                }
            }
            if kind == "agent" && scheduled.is_some() {
                restrictions::check_schedule(&tx, &plan)?;
            }
            let id = if let Some(existing) = existing {
                let id = existing.to_string();
                let encoded = json!(plan).to_string();
                let fingerprint = hash(encoded.as_bytes());
                let count = tx.execute(
                    "UPDATE calls SET kind=?2,title=?3,company=?4,thread_id=?5,plan=?6,
                plan_hash=?7,scheduled_at=?8 WHERE id=?1 AND status='planned' AND started_at IS NULL
                AND (kind=?2 OR (kind='agent' AND ?2='copilot'))
                AND NOT EXISTS(SELECT 1 FROM call_approvals WHERE call_id=?1)",
                    params![
                        id,
                        kind,
                        plan.title,
                        plan.company,
                        plan.thread_id,
                        encoded,
                        fingerprint,
                        scheduled
                    ],
                )?;
                if count != 1 {
                    return Err(rusqlite::Error::InvalidParameterName(
                        "This plan can no longer be changed.".into(),
                    ));
                }
                tx.execute(
                    "INSERT INTO call_events VALUES(?1,?2,'edited',unixepoch(),?3)",
                    params![Uuid::new_v4().to_string(), id, fingerprint],
                )?;
                id
            } else {
                insert(&tx, &plan, &kind, scheduled)?
            };
            tx.commit()?;
            Ok(id)
        })
        .map_err(err)
}

#[tauri::command]
pub fn call_list(state: State<'_, AppState>) -> Result<Value, String> {
    recording::recover(&state.database)?;
    let screen_on_device = screening::available(&state);
    let speaking=preview::profile(&state)?;
    let line=if state.database.active_workspace()==crate::contracts::WorkspaceId::Primary {
        crate::egress::sip::configured()?
    }else{None};
    let models = workspace::root()?.join("models/voice");
    state.database.with_connection(|db|{
        let blocked:std::collections::HashSet<_>=restrictions::list(db)?.into_iter().map(|entry|entry.number).collect();
        let mut q=db.prepare("SELECT c.id,c.kind,c.status,c.plan,c.started_at,c.ended_at,c.scheduled_at,c.recording,
          (SELECT count(*) FROM call_turns t WHERE t.call_id=c.id),c.consent_at,
          coalesce((SELECT sha256 FROM call_recordings r WHERE r.call_id=c.id),
                   (SELECT detail FROM call_events e WHERE e.call_id=c.id AND e.kind='ended' LIMIT 1)),
          EXISTS(SELECT 1 FROM call_events e WHERE e.call_id=c.id AND e.kind='recovered'),
          (SELECT count(*) FROM call_turns t JOIN claim_sources_person p ON p.turn_id=t.id WHERE t.call_id=c.id),
          (SELECT coalesce(sum(1+coalesce(json_array_length(t.claim,'$.extraClaims'),0)),0)
             FROM call_turns t WHERE t.call_id=c.id AND t.claim IS NOT NULL),
          EXISTS(SELECT 1 FROM call_recordings r WHERE r.call_id=c.id),
           CASE WHEN c.kind='agent' AND c.consent_at IS NOT NULL THEN (
             SELECT e.detail FROM call_events e WHERE e.call_id=c.id AND e.kind='reply_timing'
             ORDER BY e.at DESC,e.rowid DESC LIMIT 1
           ) END
          FROM calls c WHERE NOT EXISTS(
            SELECT 1 FROM call_events e WHERE e.call_id=c.id AND e.kind='deleted')
          ORDER BY c.created_at DESC,c.rowid DESC")?;
        let calls=q.query_map([],|row|{
            let plan:Plan=serde_json::from_str(&row.get::<_,String>(3)?).map_err(crate::models::store::json_error)?;
            Ok(json!({"id":row.get::<_,String>(0)?,"kind":row.get::<_,String>(1)?,"status":row.get::<_,String>(2)?,
            "blocked":guard::number(&plan.number).is_some_and(|phone|blocked.contains(&phone)),
            "plan":plan,"opening":guard::opening(&plan),"start":row.get::<_,Option<i64>>(4)?,
            "end":row.get::<_,Option<i64>>(5)?,"scheduled":row.get::<_,Option<i64>>(6)?,
            "recording":row.get::<_,bool>(7)?,"turns":row.get::<_,i64>(8)?,"consent":row.get::<_,Option<i64>>(9)?,
            "hash":row.get::<_,Option<String>>(10)?,"recovered":row.get::<_,bool>(11)?,
            "answered":row.get::<_,usize>(12)?,"claims":row.get::<_,usize>(13)?,"hasAudio":row.get::<_,bool>(14)?,
                "timing":row.get::<_,Option<String>>(15)?.and_then(|s|serde_json::from_str::<Value>(&s).ok())
                .filter(|t|["hearing","thinking","speaking"].iter().all(|&k|t[k].as_f64().is_some_and(|v| (0.0..=480.0).contains(&v))))}))
        })?.collect::<rusqlite::Result<Vec<_>>>()?;
        let mut q=db.prepare("SELECT q.id,q.question,q.thread_id,t.title FROM call_questions q JOIN threads t ON t.id=q.thread_id
            WHERE q.answered_at IS NULL ORDER BY q.created_at DESC")?;
        let questions=q.query_map([],|r|Ok(json!({"questionId":r.get::<_,String>(0)?,"text":r.get::<_,String>(1)?,
            "threadId":r.get::<_,String>(2)?,"origin":r.get::<_,String>(3)?,"expected":"Free text"})))?.collect::<rusqlite::Result<Vec<_>>>()?;
        let allowed=db.prepare("SELECT 1 FROM app_metadata WHERE key='listen_notice' AND value='true'")?.exists([])?;
        Ok(json!({"calls":calls,"pendingDeletes":deletion::pending(db)?,"speaking":speaking,"line":line,"questions":questions,"notice":allowed,"voice":voice::available(&models),
            "engine":cfg!(feature="voice"),"screenOnDevice":screen_on_device,"windowsLoopback":cfg!(windows),"rules":serde_json::from_str::<Value>(include_str!("rules.json")).expect("call rules")}))
    }).map_err(err)
}

#[tauri::command]
pub fn call_transcript(state: State<'_, AppState>, id: Uuid) -> Result<Vec<Value>, String> {
    state.database.with_connection(|db|{
        let mut q=db.prepare("SELECT t.id,t.start_ms,t.end_ms,t.speaker,t.text,t.marker,t.claim,p.question FROM call_turns t
          LEFT JOIN claim_sources_person p ON p.turn_id=t.id WHERE t.call_id=?1 ORDER BY t.start_ms,t.rowid")?;
        let rows=q.query_map([id.to_string()],|r|Ok(json!({"id":r.get::<_,String>(0)?,"from":r.get::<_,i64>(1)?,
            "to":r.get::<_,i64>(2)?,"speaker":r.get::<_,String>(3)?,"text":r.get::<_,String>(4)?,
            "marker":r.get::<_,Option<String>>(5)?,"claim":r.get::<_,Option<String>>(6)?.and_then(|s|serde_json::from_str::<Value>(&s).ok()),
            "question":r.get::<_,Option<String>>(7)?})))?;
        rows.collect()
    }).map_err(err)
}

fn capture_answer(
    tx: &rusqlite::Transaction<'_>,
    turn: &str,
    index: usize,
    q: &Question,
    text: &str,
) -> rusqlite::Result<()> {
    if tx.prepare("SELECT 1 FROM call_turns t JOIN claim_sources_person p ON p.turn_id=t.id
       WHERE t.call_id=(SELECT call_id FROM call_turns WHERE id=?1) AND json_extract(t.claim,'$.questionIndex')=?2")?
       .exists(params![turn,index])? {
        return Err(rusqlite::Error::InvalidParameterName("This question already has an answer.".into()));
    }
    tx.execute(
        "INSERT INTO claim_sources_person(turn_id,question,answer) VALUES(?1,?2,?3)",
        params![turn, q.text, text],
    )?;
    tx.execute(
        "UPDATE call_turns SET marker='Answer captured',claim=?2 WHERE id=?1",
        params![
            turn,
            json!({"status":"unverified","detail":"From a person, not a filing","questionIndex":index}).to_string()
        ],
    )?;
    if let Some(source) = &q.question_id {
        tx.execute(
            "UPDATE call_questions SET answered_at=unixepoch() WHERE id=?1 AND question=?2",
            params![source, q.text],
        )?;
    }
    Ok(())
}

// Do not hold a database transaction or the recorder lock across inference.
// The second read must match the exact consented turn reviewed by the user.
fn answer_input(db: &Connection, id: &str, turn: &str) -> rusqlite::Result<(String, String, i64)> {
    db.query_row(
        "SELECT c.plan,t.text,t.start_ms FROM calls c JOIN call_turns t ON c.id=t.call_id
        WHERE c.id=?1 AND t.id=?2 AND t.marker IS NULL AND c.kind='copilot'
          AND c.status='questions' AND t.speaker<>'You' AND c.consent_at IS NOT NULL",
        params![id, turn],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )
}

#[tauri::command]
pub async fn call_answer(
    state: State<'_, AppState>,
    id: Uuid,
    turn: String,
    question: usize,
    screen_on_device: Option<bool>,
) -> Result<(), String> {
    let id = id.to_string();
    let workspace = state.database.active_workspace();
    let original = state
        .database
        .with_connection(|db| answer_input(db, &id, &turn))
        .map_err(err)?;
    let plan: Plan = serde_json::from_str(&original.0).map_err(err)?;
    let q = plan
        .questions
        .get(question)
        .ok_or("Choose an existing question.")?;
    let declined = screening::flagged(&state, &original.1, screen_on_device.unwrap_or(false)).await;
    if workspace != state.database.active_workspace() {
        return Err("The workspace changed.".into());
    }
    state.database.with_connection(|db|{
        let tx=db.transaction()?;
        if answer_input(&tx,&id,&turn)?!=original {
            return Err(rusqlite::Error::InvalidParameterName("The transcript changed. Select the turn again.".into()));
        }
        if declined {
            // Keep the time of the offer and the fixed decline, never an answer.
            tx.execute("UPDATE call_turns SET marker='Declined · possible inside information',claim=NULL,text=?2 WHERE id=?1",
                params![turn,guard::DECLINE])?;
            event(&tx,&id,"decline",&original.2.to_string()).map_err(rusqlite::Error::InvalidParameterName)?;
        } else {
            capture_answer(&tx, &turn, question, q, &original.1)?;
            event(&tx, &id, "answer", &turn).map_err(rusqlite::Error::InvalidParameterName)?;
        }
        tx.commit()
    }).map_err(err)
}

#[tauri::command]
pub fn call_speaker(
    state: State<'_, AppState>,
    id: Uuid,
    turn: String,
    speaker: String,
) -> Result<(), String> {
    if speaker.trim().is_empty() || speaker.len() > 120 {
        return Err("Enter a short speaker name.".into());
    }
    state
        .database
        .with_connection(|db| {
            db.execute(
                "UPDATE call_turns SET speaker=?1 WHERE id=?2 AND call_id=?3 AND marker IS NULL
                  AND EXISTS(SELECT 1 FROM calls WHERE id=?3 AND status='questions' AND kind IN ('copilot','listen'))",
                params![speaker.trim(), turn, id.to_string()],
            )
        })
        .map(|_| ())
        .map_err(err)
}

#[tauri::command]
pub fn voice_status() -> Result<Value, String> {
    Ok(
        json!({"engine":cfg!(feature="voice"),"ready":voice::available(&workspace::root()?.join("models/voice")),
        "controlsInstalled":voice::controls::installed(&workspace::root()?.join("models/call-controls")),"speaking":voice::speaking::available().is_ok(), "agentInstalled":voice::speaking::installed(&workspace::root()?.join("models/agent-voice"))}),
    )
}

fn file_hash(path: &std::path::Path) -> Result<String, String> {
    let mut digest = Sha256::new();
    crate::file_hash::update(fs::File::open(path).map_err(err)?, &mut digest).map_err(err)?;
    Ok(hex::encode(digest.finalize()))
}
fn folder(state: &AppState, id: Uuid) -> Result<PathBuf, String> {
    let relative = state
        .database
        .workspace_relative_path(&PathBuf::from("calls").join(id.to_string()))
        .map_err(err)?;
    Ok(workspace::root()?.join(relative))
}
