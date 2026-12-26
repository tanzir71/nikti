//! The transport must obtain a single-use attempt before it can dial.
use super::Plan;
use chrono::{DateTime, Datelike, FixedOffset, Timelike, Weekday};
use rusqlite::{Connection, params};

pub const DECLINE: &str =
    "I can’t take anything that has not been made public, so I will leave that out.";
pub const LIMIT_SECONDS: i64 = 8 * 60;

pub fn opening(plan: &Plan) -> String {
    let identity = if plan.analyst.is_empty() {
        "an independent analyst"
    } else {
        &plan.analyst
    };
    let callback = if plan.callback.is_empty() {
        "[callback number required]"
    } else {
        &plan.callback
    };
    format!(
        "Hello, this is an automated assistant calling for {identity}. You can call back on {callback}. I’d like to record and transcribe this call. Is that all right with you?"
    )
}

// Transcription punctuation, apostrophes and spaces vary between engines.
fn normalized(text: &str) -> String {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn sensitive(text: &str) -> bool {
    let lower = normalized(text);
    [
        "unpublished",
        "not public",
        "not yet public",
        "not announced",
        "non public",
        "nonpublic",
        "not disclosed",
        "not yet disclosed",
        "between us",
        "off the record",
        "just between",
        "current quarter trading",
        "ahead of guidance",
        "ahead of results",
        "raise guidance",
        "cut guidance",
        "change our guidance",
        "guidance change",
        "changing guidance",
        "changing our guidance",
        "guidance will change",
        "change in guidance",
        "not for publication",
        "hasn t been announced",
        "not been released",
        "not been made public",
        "pending deal",
        "pending merger",
        "pending acquisition",
        "unannounced",
        "inside information",
        "confidential results",
        "don t tell anyone",
    ]
    .iter()
    .any(|phrase| lower.contains(phrase))
}
pub fn withdrawal(text: &str) -> bool {
    let lower = format!(" {} ", normalized(text));
    [
        "stop recording",
        "stop the recording",
        "stop transcribing",
        "stop transcription",
        "withdraw consent",
        "withdraw my consent",
        "revoke consent",
        "revoke my consent",
        "do not record",
        "don t record",
        "dont record",
        "do not transcribe",
        "don t transcribe",
        "dont transcribe",
        "no recording",
        "no more recording",
        "turn off the recording",
        "turn the recording off",
        "no longer consent",
    ]
    .iter()
    .any(|phrase| lower.contains(&format!(" {phrase} ")))
}

pub fn opt_out(text: &str) -> bool {
    let lower = normalized(text);
    [
        "do not call",
        "don t call",
        "dont call",
        "no more calls",
        "stop phoning",
        "remove me from your list",
        "take me off the list",
        "do not contact me",
        "never call",
        "stop calling",
        "remove my number",
        "take me off your list",
    ]
    .iter()
    .any(|phrase| lower.contains(phrase))
}

pub fn number(text: &str) -> Option<String> {
    let digits: String = text
        .chars()
        .filter(|c| !matches!(c, ' ' | '-' | '(' | ')'))
        .collect();
    let rest = digits.strip_prefix('+')?;
    ((7..=15).contains(&rest.len())
        && !rest.starts_with('0')
        && rest.bytes().all(|c| c.is_ascii_digit()))
    .then_some(digits)
}

// None of these transitions is exposed as a generic IPC command. A workflow
// can write a draft but cannot approve, consume an attempt or provide consent.
pub fn in_hours(at: DateTime<FixedOffset>) -> bool {
    !matches!(at.weekday(), Weekday::Sat | Weekday::Sun) && (9..17).contains(&at.hour())
}

pub fn take_attempt(
    conn: &mut Connection,
    id: &str,
    now: DateTime<FixedOffset>,
    prepared_hash: &str,
) -> Result<Plan, String> {
    if !in_hours(now) {
        return Err("Outside destination business hours.".into());
    }
    let tx = conn.transaction().map_err(super::err)?;
    let encoded: String = tx
        .query_row(
            "SELECT plan FROM calls WHERE id=?1 AND status='approved' AND kind='agent'",
            [id],
            |r| r.get(0),
        )
        .map_err(super::err)?;
    let actual_hash = super::hash(encoded.as_bytes());
    if actual_hash != prepared_hash {
        return Err("The prepared audio belongs to a different call plan.".into());
    }
    let plan: Plan = serde_json::from_str(&encoded).map_err(super::err)?;
    let phone = number(&plan.number).ok_or("Missing destination")?;
    if number(&plan.callback).is_none()
        || plan.source.trim().is_empty()
        || plan.analyst.len() > 120
        || plan.analyst.chars().any(char::is_control)
        || plan.questions.is_empty()
        || plan.questions.iter().any(|q| sensitive(&q.text))
    {
        return Err("Check the callback number and public questions.".into());
    }
    let changed = tx
        .execute(
            "UPDATE call_approvals SET attempt_at=?1 WHERE call_id=?2 AND attempt_at IS NULL
        AND approved_at<=?1 AND scheduled_at BETWEEN ?1-60 AND ?1 AND plan_hash=?3
        AND EXISTS(SELECT 1 FROM calls c WHERE c.id=?2 AND c.plan_hash=?3 AND c.started_at IS NULL
          AND c.scheduled_at=call_approvals.scheduled_at)
        AND NOT EXISTS(SELECT 1 FROM do_not_call WHERE number=?4)",
            params![now.timestamp(), id, actual_hash, phone],
        )
        .map_err(super::err)?;
    if changed != 1 {
        return Err("This plan cannot be dialled.".into());
    }
    tx.execute(
        "UPDATE calls SET status='dialling',started_at=?1 WHERE id=?2",
        params![now.timestamp(), id],
    )
    .map_err(super::err)?;
    super::event(&tx, id, "dial", "One attempt")?;
    tx.commit().map_err(super::err)?;
    Ok(plan)
}
