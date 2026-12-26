//! Workspace-local opt-outs. Removal never reinstates an old approval or schedule.
use super::{AppState, Plan, err, guard};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::Serialize;
use tauri::{State, WebviewWindow};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};
use uuid::Uuid;

#[derive(Serialize)]
pub struct Restriction {
    pub(super) number: String,
    at: i64,
    requested: bool,
}

pub(super) fn list(db: &Connection) -> rusqlite::Result<Vec<Restriction>> {
    let mut query = db
        .prepare("SELECT number,at,call_id IS NOT NULL FROM do_not_call ORDER BY at DESC,number")?;
    query
        .query_map([], |row| {
            Ok(Restriction {
                number: row.get(0)?,
                at: row.get(1)?,
                requested: row.get(2)?,
            })
        })?
        .collect()
}

pub(super) fn check_schedule(db: &Connection, plan: &Plan) -> rusqlite::Result<()> {
    let number = guard::number(&plan.number).ok_or_else(|| {
        rusqlite::Error::InvalidParameterName(
            "Enter a full international number before scheduling.".into(),
        )
    })?;
    if db
        .prepare("SELECT 1 FROM do_not_call WHERE number=?1")?
        .exists([number])?
    {
        return Err(rusqlite::Error::InvalidParameterName(
            "This number is on the do-not-call list.".into(),
        ));
    }
    Ok(())
}

// The person on a call can opt out at any stage. Never store the words of
// that request or a second copy of the phone number in the event log.
pub(super) fn block(
    tx: &Transaction<'_>,
    destination: &str,
    call: Option<&str>,
) -> rusqlite::Result<()> {
    let number = guard::number(destination).ok_or_else(|| {
        rusqlite::Error::InvalidParameterName("Enter a full international phone number.".into())
    })?;
    tx.execute("INSERT INTO do_not_call(number,at,call_id) VALUES(?1,?2,?3)
               ON CONFLICT(number) DO UPDATE SET call_id=excluded.call_id, at=max(excluded.at,do_not_call.at+1)
               WHERE excluded.call_id IS NOT NULL",
               params![number,chrono::Utc::now().timestamp_millis(),call])?;
    if let Some(id) = call {
        tx.execute(
            "INSERT INTO call_events VALUES(?1,?2,'opt_out',unixepoch(),'Do not call again')",
            params![Uuid::new_v4().to_string(), id],
        )?;
    }
    let pending = {
        let mut q = tx.prepare(
            "SELECT c.id,c.plan FROM calls c LEFT JOIN call_approvals a ON c.id=a.call_id
          WHERE c.kind='agent' AND c.status IN ('planned','approved') AND c.started_at IS NULL AND
          (c.scheduled_at IS NOT NULL OR c.status='approved' OR a.call_id IS NOT NULL)",
        )?;
        q.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?
    };
    for (id, encoded) in pending {
        // Fail closed on unreadable legacy drafts without losing the opt-out.
        let target = serde_json::from_str::<Plan>(&encoded)
            .ok()
            .and_then(|plan| guard::number(&plan.number));
        if target.as_ref().is_some_and(|n| n != &number) {
            continue;
        }
        tx.execute(
            "INSERT INTO call_events SELECT ?1,call_id,'approval_revoked',unixepoch(),plan_hash
                    FROM call_approvals WHERE call_id=?2 AND attempt_at IS NULL",
            params![Uuid::new_v4().to_string(), id],
        )?;
        tx.execute(
            "DELETE FROM call_approvals WHERE call_id=?1 AND attempt_at IS NULL",
            [&id],
        )?;
        tx.execute(
            "UPDATE calls SET status='planned',scheduled_at=NULL WHERE id=?1",
            [&id],
        )?;
        tx.execute("INSERT INTO call_events VALUES(?1,?2,'schedule_cancelled',unixepoch(),'Do-not-call check')",
                    params![Uuid::new_v4().to_string(),id])?;
    }
    Ok(())
}

fn remove(tx: &Transaction<'_>, number: &str, at: i64) -> rusqlite::Result<()> {
    let call = tx
        .query_row(
            "DELETE FROM do_not_call WHERE number=?1 AND at=?2 RETURNING call_id",
            params![number, at],
            |row| row.get::<_, Option<String>>(0),
        )
        .optional()?
        .ok_or_else(|| {
            rusqlite::Error::InvalidParameterName(
                "The list changed. Review the current entry first.".into(),
            )
        })?;
    if let Some(id) = call {
        tx.execute("INSERT INTO call_events VALUES(?1,?2,'opt_out_removed',unixepoch(),'Removed in Settings')",
                    params![Uuid::new_v4().to_string(),id])?;
    }
    Ok(())
}

#[tauri::command]
pub fn call_blocked_numbers(state: State<'_, AppState>) -> Result<Vec<Restriction>, String> {
    state.require_primary_workspace()?;
    state.database.with_connection(|db| list(db)).map_err(err)
}

#[tauri::command]
pub async fn call_set_blocked(
    window: WebviewWindow,
    state: State<'_, AppState>,
    number: String,
    remove_at: Option<i64>,
) -> Result<Vec<Restriction>, String> {
    state.require_primary_workspace()?;
    if window.label() != "main" || !window.is_focused().map_err(err)? {
        return Err("Return to Calls in Settings.".into());
    }
    let phone = guard::number(&number).ok_or("Enter a full international phone number.")?;
    if remove_at.is_some() {
        let message = format!(
            "Remove {phone} from the do-not-call list?\n\nThis will allow new plans for this number. Cancelled schedules will stay cancelled."
        );
        let confirm = tauri::async_runtime::spawn_blocking(move || {
            window
                .dialog()
                .message(message)
                .parent(&window)
                .title("Remove number")
                .buttons(MessageDialogButtons::OkCancelCustom(
                    "Remove".into(),
                    "Cancel".into(),
                ))
                .blocking_show()
        })
        .await
        .map_err(err)?;
        if !confirm {
            return call_blocked_numbers(state);
        }
    }
    state.require_primary_workspace()?;
    state
        .database
        .with_connection(|db| {
            let tx = db.transaction()?;
            if let Some(at) = remove_at {
                remove(&tx, &phone, at)?;
            } else {
                block(&tx, &phone, None)?;
            }
            let entries = list(&tx)?;
            tx.commit()?;
            Ok(entries)
        })
        .map_err(err)
}
