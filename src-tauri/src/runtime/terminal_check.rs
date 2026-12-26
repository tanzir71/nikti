//! CHECK uses the surveillance DAG. Public-reference checks keep their independent
//! reference-store execution; private terminal checks reach Review, never Export.
use super::{integrity_terminal, preflight, run, run_integrity, surveillance, terminal};
use crate::{checks::suite, index::database::Database};
use uuid::Uuid;

#[cfg(test)]
#[path = "terminal_check_tests.rs"]
mod tests;

pub fn prepare(
    database: &Database,
    thread_id: Uuid,
    command: &terminal::TerminalCommand,
) -> Result<run::PersistedRun, String> {
    let terminal::TerminalCommand::Check {
        portfolio,
        suite: requested,
    } = command
    else {
        return Err("A prepared integrity run requires CHECK".into());
    };
    let suite = suite::requested(database, portfolio, requested.as_deref())?;
    preflight::run_for_thread_with_suite(database, thread_id, Some(&suite))
        .map_err(|e| e.to_string())
}

pub fn execute(
    database: &Database,
    thread_id: Uuid,
    command: &terminal::TerminalCommand,
    prepared_run: Option<Uuid>,
) -> Result<terminal::TerminalOutput, String> {
    let terminal::TerminalCommand::Check {
        portfolio,
        suite: requested,
    } = command
    else {
        return Err("A prepared integrity run requires CHECK".into());
    };
    let record = match prepared_run {
        Some(id) => run::get(database, id)
            .map_err(|e| e.to_string())?
            .ok_or("Run not found")?,
        None => prepare(database, thread_id, command)?,
    };
    let selected = run_integrity::configured_suite(&record)?;
    if record.thread_id != Some(thread_id)
        || !crate::checks::snapshot::same_scope(&record.scope, portfolio)
        || selected.manifest().id != requested.as_deref().unwrap_or("quarterly_close")
    {
        return Err("Prepared run does not match this thread, CHECK scope and suite".into());
    }
    let reviewed = surveillance::run_to_review(database, record.id).map_err(|e| e.to_string())?;
    let checked = run_integrity::saved_check(&reviewed)?.ok_or("Review has no check execution")?;
    let mut output = integrity_terminal::results(&checked);
    output.columns.insert(1, "workflow_run_id".into());
    for row in &mut output.rows {
        row.insert("workflow_run_id".into(), record.id.to_string());
    }
    output.message = format!(
        "{} · workflow {} ready for review; export requires resolved facts",
        output.message, record.id
    );
    // Sync failure and cache-only operation must remain visible even when the
    // selected suite does not include a source-health check.
    let gaps = run_integrity::sync_blind_spots(&reviewed);
    if !gaps.is_empty() {
        output.reason = Some(
            gaps.into_iter()
                .map(|g| format!("{}: {}", g.detector, g.reason))
                .collect::<Vec<_>>()
                .join("; "),
        );
    }
    Ok(output)
}
