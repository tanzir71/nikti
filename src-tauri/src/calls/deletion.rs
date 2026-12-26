//! Keep the consent and restriction history. Journal file cleanup in the same
//! transaction that removes access to the call, so interruption is recoverable.
use super::{err, file_hash};
use crate::{AppState, contracts::WorkspaceId, workspace};
use rusqlite::{Connection, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use std::{fs, io::ErrorKind, path::Path};
use tauri::{State, WebviewWindow};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};
use uuid::Uuid;

#[derive(Deserialize, Serialize, PartialEq, Eq)]
struct Archive {
    transcript: Option<String>,
    audio: Option<String>,
}

#[derive(PartialEq, Eq)]
struct Selection {
    title: String,
    plan_hash: String,
    scheduled: Option<i64>,
    ended: Option<i64>,
    archive: Archive,
}

fn selected(db: &Connection, id: &str) -> rusqlite::Result<Selection> {
    db.query_row(
        "SELECT c.title,c.plan_hash,c.scheduled_at,c.ended_at,
                coalesce(r.transcript_hash,
                    (SELECT detail FROM call_events WHERE call_id=c.id AND kind='ended' LIMIT 1),
                    (SELECT content_hash FROM documents WHERE id='call/'||c.id)),r.sha256
         FROM calls c LEFT JOIN call_recordings r ON r.call_id=c.id
         WHERE c.id=?1 AND c.recording=0 AND (
           (c.status='ended' AND c.ended_at IS NOT NULL) OR
           (c.status='planned' AND c.started_at IS NULL
            AND NOT EXISTS(SELECT 1 FROM call_approvals WHERE call_id=c.id)))",
        [id],
        |row| {
            Ok(Selection {
                title: row.get(0)?,
                plan_hash: row.get(1)?,
                scheduled: row.get(2)?,
                ended: row.get(3)?,
                archive: Archive {
                    transcript: row.get(4)?,
                    audio: row.get(5)?,
                },
            })
        },
    )
}

const OUTSTANDING: &str = "SELECT e.call_id,e.detail FROM call_events e
    WHERE e.kind='delete_files'
      AND EXISTS(SELECT 1 FROM call_events WHERE call_id=e.call_id AND kind='deleted')
      AND NOT EXISTS(SELECT 1 FROM call_events WHERE call_id=e.call_id AND kind='files_removed')";

pub(super) fn pending(db: &Connection) -> rusqlite::Result<Vec<String>> {
    db.prepare(OUTSTANDING)?
        .query_map([], |row| row.get(0))?
        .collect()
}

fn outstanding(db: &Connection, id: &str) -> rusqlite::Result<Archive> {
    let data: String = db.query_row(&format!("{OUTSTANDING} AND e.call_id=?1"), [id], |r| {
        r.get(1)
    })?;
    serde_json::from_str(&data).map_err(crate::models::store::json_error)
}

fn forget_transcript(tx: &Connection, id: &str) -> rusqlite::Result<()> {
    let doc = format!("call/{id}");
    let chunks = tx
        .prepare("SELECT id FROM chunks WHERE document_id=?1")?
        .query_map([&doc], |r| r.get::<_, i64>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for chunk in chunks {
        tx.execute("DELETE FROM chunks_vec WHERE chunk_id=?1", [chunk])?;
    }
    tx.execute(
        "DELETE FROM claim_tracking WHERE ledger_id IN
        (SELECT 'assertion/'||id FROM document_claims WHERE document_id=?1)",
        [&doc],
    )?;
    tx.execute("DELETE FROM document_claims WHERE document_id=?1", [&doc])?;
    tx.execute(
        "UPDATE folder_receipts SET document_id=NULL WHERE document_id=?1",
        [&doc],
    )?;
    // Library entries, chunks, full text and thread links follow the document.
    tx.execute("DELETE FROM documents WHERE id=?1", [&doc])?;

    // Undo capture_answer only for a question that loses its last source.
    tx.execute(
        "WITH answers AS (
          SELECT t.call_id,p.question,json_extract(q.value,'$.questionId') AS source
          FROM claim_sources_person p JOIN call_turns t ON t.id=p.turn_id
          JOIN calls c ON c.id=t.call_id JOIN json_each(c.plan,'$.questions') q
            ON q.key=json_extract(t.claim,'$.questionIndex')
        )
        UPDATE call_questions SET answered_at=NULL WHERE answered_at IS NOT NULL
          AND EXISTS(SELECT 1 FROM answers WHERE call_id=?1
              AND source=call_questions.id AND question=call_questions.question)
          AND NOT EXISTS(SELECT 1 FROM answers WHERE call_id<>?1
              AND source=call_questions.id AND question=call_questions.question)",
        [id],
    )?;
    tx.execute(
        "DELETE FROM claim_sources_person WHERE turn_id IN
        (SELECT id FROM call_turns WHERE call_id=?1)",
        [id],
    )?;
    tx.execute("DELETE FROM call_turns WHERE call_id=?1", [id])?;
    tx.execute("DELETE FROM call_recordings WHERE call_id=?1", [id])?;
    Ok(())
}

fn forget(db: &mut Connection, id: &str, expected: &Selection) -> rusqlite::Result<()> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if selected(&tx, id)? != *expected {
        return Err(rusqlite::Error::InvalidParameterName(
            "The call changed. Select it again.".into(),
        ));
    }
    forget_transcript(&tx, id)?;
    tx.execute("DELETE FROM call_approvals WHERE call_id=?1", [id])?;
    // call_events and do_not_call reference this row. Do not retain contact
    // information or a playable/finished call in the audit record.
    tx.execute(
        "UPDATE calls SET title='Deleted call',status='ended',company=NULL,
        thread_id=NULL,plan='{}',started_at=NULL,ended_at=NULL,consent_at=NULL,
        scheduled_at=NULL,recording=0 WHERE id=?1",
        [id],
    )?;
    tx.execute(
        "INSERT INTO call_events VALUES(?1,?2,'deleted',unixepoch(),'deleted by user')",
        params![Uuid::new_v4().to_string(), id],
    )?;
    if expected.archive.transcript.is_some() || expected.archive.audio.is_some() {
        let data =
            serde_json::to_string(&expected.archive).map_err(crate::models::store::json_error)?;
        tx.execute(
            "INSERT INTO call_events VALUES(?1,?2,'delete_files',unixepoch(),?3)",
            params![Uuid::new_v4().to_string(), id, data],
        )?;
    }
    tx.execute("UPDATE data_epoch SET value=value+1 WHERE id=1", [])?;
    tx.commit()
}

fn regular(path: &Path, directory: bool) -> Result<bool, String> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(err(e)),
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return Err("The saved call path contains a link or reparse point.".into());
        }
    }
    if !(if directory {
        meta.is_dir()
    } else {
        meta.is_file()
    }) {
        return Err("The saved call path changed. No linked files will be removed.".into());
    }
    Ok(true)
}

impl Archive {
    // Never follow a path from a webview, document, recording or event.
    fn visit(&self, root: &Path, scope: WorkspaceId, id: Uuid, remove: bool) -> Result<(), String> {
        if self.audio.is_none() && self.transcript.is_none() {
            return Ok(());
        }
        let mut dir = root.canonicalize().map_err(err)?;
        if scope == WorkspaceId::Sample {
            dir.push("sample");
            if !regular(&dir, true)? {
                return Ok(());
            }
        }
        dir.push("calls");
        if !regular(&dir, true)? {
            return Ok(());
        }
        dir.push(id.to_string());
        if !regular(&dir, true)? {
            return Ok(());
        }
        for (name, digest) in [
            ("audio.wav", &self.audio),
            ("transcript.txt", &self.transcript),
        ] {
            let Some(digest) = digest else { continue };
            let path = dir.join(name);
            if !regular(&path, false)? {
                continue;
            }
            if file_hash(&path)? != *digest {
                return Err(format!(
                    "{name} has changed since the call was saved. The file was left in place."
                ));
            }
            if remove {
                fs::remove_file(path).map_err(err)?;
            }
        }
        if remove {
            let _ = fs::remove_dir(dir);
        }
        Ok(())
    }
}

fn mark_removed(db: &Connection, id: &str) -> rusqlite::Result<()> {
    db.execute(
        "INSERT INTO call_events SELECT ?1,?2,'files_removed',unixepoch(),''
        WHERE NOT EXISTS(SELECT 1 FROM call_events WHERE call_id=?2 AND kind='files_removed')",
        params![Uuid::new_v4().to_string(), id],
    )?;
    Ok(())
}

#[tauri::command]
pub async fn call_delete(
    window: WebviewWindow,
    state: State<'_, AppState>,
    id: Uuid,
    retry: bool,
) -> Result<&'static str, String> {
    state.require_portfolio()?;
    if window.label() != "main" || !window.is_focused().map_err(err)? {
        return Err("Return to Calls to remove a call.".into());
    }
    let db = state.database.clone();
    let scope = db.active_workspace();
    let key = id.to_string();
    let (target, message, action) = if retry {
        db.with_connection(|conn| outstanding(conn, &key))
            .map_err(|_| "No files are waiting for removal for this call.")?;
        (
            None,
            format!(
                "Retry removing saved files for deleted call {id}?\n\nOnly the original audio and transcript can be removed."
            ),
            "Retry removal",
        )
    } else {
        let target = db.with_connection(|conn| selected(conn, &key)).map_err(
            |_| "Select a saved call or an unapproved plan. End an active call before deleting it.",
        )?;
        let title: String = target
            .title
            .chars()
            .filter(|&c| {
                !c.is_control() && !matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
            })
            .take(150)
            .collect();
        let message = format!(
            "Delete “{title}”?\n\nThis permanently removes the plan, schedule, audio, transcript, captured answers and linked claims from this workspace.\n\nThe event log, do-not-call list, separate messages and exported files will remain."
        );
        (Some(target), message, "Delete")
    };
    let parent = window.clone();
    let confirmed = tauri::async_runtime::spawn_blocking(move || {
        parent
            .dialog()
            .message(message)
            .parent(&parent)
            .title("Delete call")
            .buttons(MessageDialogButtons::OkCancelCustom(
                action.into(),
                "Cancel".into(),
            ))
            .blocking_show()
    })
    .await
    .map_err(err)?;
    if !confirmed {
        return Ok("cancelled");
    }
    if scope != db.active_workspace() || !window.is_focused().map_err(err)? {
        return Err("Return to the original workspace and select the call again.".into());
    }

    let root = workspace::root()?;
    tauri::async_runtime::spawn_blocking(move || {
        let archive = if let Some(target) = target {
            // No disk changes before the database transaction succeeds.
            target.archive.visit(&root, scope, id, false)?;
            db.with_connection(|conn| {
                if db.active_workspace() != scope {
                    return Err(rusqlite::Error::InvalidParameterName(
                        "Workspace changed.".into(),
                    ));
                }
                forget(conn, &key, &target)
            })
            .map_err(err)?;
            target.archive
        } else {
            if db.active_workspace() != scope {
                return Err("Workspace changed.".to_string());
            }
            db.with_connection(|conn| outstanding(conn, &key))
                .map_err(err)?
        };
        if archive.audio.is_none() && archive.transcript.is_none() {
            return Ok("deleted");
        }
        if db.active_workspace() != scope {
            return Ok("pending");
        }
        if let Err(error) = archive.visit(&root, scope, id, true) {
            return if retry { Err(error) } else { Ok("pending") };
        }
        let completed = db.with_connection(|conn| {
            if db.active_workspace() != scope || outstanding(conn, &key)? != archive {
                return Err(rusqlite::Error::QueryReturnedNoRows);
            }
            mark_removed(conn, &key)
        });
        Ok(if completed.is_ok() {
            "deleted"
        } else {
            "pending"
        })
    })
    .await
    .map_err(err)?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calls::{Plan, Question, capture_answer, from_workflow, hash, insert};

    #[test]
    fn stale_and_running_calls_cannot_be_forgotten() {
        let db = crate::Database::open_in_memory().unwrap();
        db.with_connection(|conn| {
            let id = from_workflow(conn, "Follow up", &[], None)?;
            let before = selected(conn, &id)?;
            conn.execute("UPDATE calls SET scheduled_at=2 WHERE id=?1", [&id])?;
            assert!(forget(conn, &id, &before).is_err());
            conn.execute(
                "UPDATE calls SET status='questions',started_at=2 WHERE id=?1",
                [&id],
            )?;
            assert!(selected(conn, &id).is_err());
            let draft = from_workflow(conn, "Another plan", &[], None)?;
            let plan = selected(conn, &draft)?;
            forget(conn, &draft, &plan)?;
            assert!(selected(conn, &draft).is_err());
            assert!(pending(conn)?.is_empty());
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn forget_content_and_reopen_the_question_but_keep_audit_and_opt_out() {
        let db = crate::Database::open_in_memory().unwrap();
        db.with_connection(|conn|{
            conn.execute_batch("INSERT INTO threads(id,title,kind,scope,created_by,created_at,updated_at)
                VALUES('t','Thread','research','{}','local-user',1,1);
                INSERT INTO call_questions VALUES('q','t','Progress?',1,NULL);")?;
            let plan=Plan{title:"Interview".into(),company:None,thread_id:Some("t".into()),
                number:"+15550101010".into(),source:"directory".into(),analyst:"Analyst".into(),
                callback:String::new(),jurisdiction:"Other".into(),destination_zone:None,questions:vec![Question{
                    text:"Progress?".into(),expected:"Free text".into(),origin:"Thread".into(),
                    question_id:Some("q".into())
                }]};
            let id=insert(conn,&plan,"copilot",None)?;
            let tx=conn.transaction()?;
            tx.execute("UPDATE calls SET status='ended',started_at=1,ended_at=2,consent_at=1 WHERE id=?1",[&id])?;
            tx.execute("INSERT INTO do_not_call VALUES(?1,1,?2)",params![plan.number,id])?;
            tx.execute("INSERT INTO call_events VALUES('consent',?1,'consent',1,'yes')",[&id])?;
            tx.execute("INSERT INTO call_recordings VALUES(?1,'ignored','audio','text','consent',2)",[&id])?;
            tx.execute("INSERT INTO call_turns VALUES('turn',?1,'Speaker',1,2,'Done',NULL,NULL)",[&id])?;
            capture_answer(&tx,"turn",0,&plan.questions[0],"Done")?;
            let doc=format!("call/{id}");
            tx.execute("INSERT INTO documents(id,source,content_hash) VALUES(?1,'local','text')",[&doc])?;
            tx.execute("INSERT INTO chunks(document_id,ordinal,text,token_count,content_hash)
                VALUES(?1,0,'Done',1,'text')",[&doc])?;
            tx.execute("INSERT INTO document_claims VALUES('turn/turn',?1,'{}','text','literal-speech-v1',1)",[&doc])?;
            tx.commit()?;
            let target=selected(conn,&id)?;
            forget(conn,&id,&target)?;
            assert!(conn.prepare("SELECT 1 FROM calls c JOIN do_not_call d ON c.id=d.call_id
                JOIN call_events e ON e.call_id=c.id AND e.kind='deleted' AND e.detail='deleted by user'
                WHERE c.id=?1 AND c.plan='{}' AND c.thread_id IS NULL AND c.ended_at IS NULL
                AND EXISTS(SELECT 1 FROM call_events WHERE call_id=c.id AND kind='consent')")?.exists([&id])?);
            assert!(conn.prepare("SELECT 1 FROM call_questions WHERE id='q' AND answered_at IS NULL")?.exists([])?);
            for table in ["documents","document_claims","call_turns","call_recordings","claim_sources_person","chunks"] {
                assert!(!conn.prepare(&format!("SELECT 1 FROM {table}"))?.exists([])?,"{table}");
            }
            assert_eq!(pending(conn)?,vec![id.clone()]);
            assert!(outstanding(conn,&id)?==target.archive);
            mark_removed(conn,&id)?;
            assert!(pending(conn)?.is_empty());
            Ok(())
        }).unwrap();
    }

    #[test]
    fn only_original_archive_files_in_the_selected_workspace_are_removed() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let id = Uuid::new_v4();
        let dir = root.join("sample/calls").join(id.to_string());
        let primary = root.join("calls").join(id.to_string());
        fs::create_dir_all(&dir).unwrap();
        fs::create_dir_all(&primary).unwrap();
        fs::write(primary.join("audio.wav"), b"voice").unwrap();
        fs::write(dir.join("audio.wav"), b"changed").unwrap();
        fs::write(dir.join("transcript.txt"), b"words").unwrap();
        fs::write(dir.join("notes.txt"), b"keep").unwrap();
        let files = Archive {
            audio: Some(hash(b"voice")),
            transcript: Some(hash(b"words")),
        };
        assert!(files.visit(root, WorkspaceId::Sample, id, false).is_err());
        assert!(dir.join("audio.wav").exists());
        fs::write(dir.join("audio.wav"), b"voice").unwrap();
        files.visit(root, WorkspaceId::Sample, id, false).unwrap();
        assert!(dir.join("transcript.txt").exists());
        for _ in 0..2 {
            files.visit(root, WorkspaceId::Sample, id, true).unwrap();
        }
        assert!(!dir.join("audio.wav").exists());
        assert!(!dir.join("transcript.txt").exists());
        assert!(dir.join("notes.txt").exists());
        assert!(primary.join("audio.wav").exists());
    }
}
