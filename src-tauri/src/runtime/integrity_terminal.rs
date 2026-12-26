//! Deterministic terminal views over persisted evidence. No HTTP or inference.
use super::terminal::{
    self, TerminalCommand as Command, TerminalError, TerminalNextAction, TerminalOutput,
};
use crate::{
    checks::{
        self,
        engine::CheckRun,
        snapshot,
        suite::{self, Scope, SuiteCheck},
    },
    contracts::Citation,
    index::database::Database,
};
use chrono::Utc;
use serde::Serialize;
use std::collections::BTreeMap;

#[path = "currency_recon.rs"]
mod currency_recon;
#[path = "integrity_diff.rs"]
pub(crate) mod diff;

fn tag(value: &impl Serialize) -> String {
    serde_json::to_value(value)
        .expect("enum serializes")
        .as_str()
        .unwrap_or_default()
        .into()
}
fn scope(value: &str) -> Scope {
    Scope {
        portfolio: value.into(),
        periods: 40,
    }
}
fn empty(reason: &str) -> TerminalOutput {
    TerminalOutput::empty(reason, TerminalNextAction::AdjustQuery)
}
fn table(columns: &[&str]) -> TerminalOutput {
    TerminalOutput {
        export_block_reason: None,
        column_labels: Default::default(),
        column_provenance: BTreeMap::new(),
        column_units: BTreeMap::new(),
        chart: None,
        chart_note: None,
        columns: columns.iter().map(|c| (*c).into()).collect(),
        rows: vec![],
        row_citations: vec![],
        message: String::new(),
        reason: None,
        next_action: None,
    }
}
fn push(output: &mut TerminalOutput, values: Vec<String>, citations: Vec<Citation>) {
    output
        .rows
        .push(output.columns.iter().cloned().zip(values).collect());
    output.row_citations.push(citations);
}
fn is_public(db: &Database) -> Result<bool, String> {
    db.with_connection(|c| {
        c.query_row(
            "SELECT NOT EXISTS(SELECT 1 FROM sqlite_master WHERE name='runs')",
            [],
            |r| r.get(0),
        )
    })
    .map_err(|e| e.to_string())
}
fn authorize(db: &Database, thread: &str, entity: &str) -> Result<(), String> {
    if is_public(db)? {
        Ok(())
    } else {
        terminal::authorize_scope(db, thread, entity).map_err(|e| e.to_string())
    }
}
pub fn has_public_reference(db: &Database, command: &Command) -> Result<bool, String> {
    db.with_connection(|c|match command {
        Command::Trace{check_run_id:Some(id),..}|Command::Why{check_run_id:Some(id),..}=>c.query_row("SELECT EXISTS(SELECT 1 FROM check_runs WHERE id=?1 OR run_id=?1)",[id],|r|r.get(0)),
        Command::Trace{cell_ref,check_run_id:None}=>c.query_row("SELECT EXISTS(SELECT 1 FROM fact_claims WHERE id=?1)",[cell_ref],|r|r.get(0)),
        Command::Diff{run_a,run_b}=>c.query_row("SELECT EXISTS(SELECT 1 FROM check_runs WHERE id=?1) AND EXISTS(SELECT 1 FROM check_runs WHERE id=?2)",[run_a,run_b],|r|r.get(0)),
        Command::Verify{document}=>c.query_row("SELECT EXISTS(SELECT 1 FROM documents WHERE id=?1)",[document],|r|r.get(0)),
        Command::Why{finding_fingerprint,check_run_id:None}=>c.query_row("SELECT EXISTS(SELECT 1 FROM check_runs, json_each(check_runs.outcome,'$.outcome.findings') f WHERE json_extract(f.value,'$.fingerprint')=?1)",[finding_fingerprint],|r|r.get(0)),
        _=>Ok(false)
    }).map_err(|e|e.to_string())
}
pub fn query(
    db: &Database,
    thread_scope: &str,
    command: &Command,
) -> Result<TerminalOutput, TerminalError> {
    let mut output = query_inner(db, thread_scope, command).map_err(TerminalError::Execution)?;
    if output.rows.is_empty() && output.reason.is_none() {
        output = empty(
            "No cached observations match this scope and period. Sync the relevant source or adjust the query.",
        );
    }
    if output.message.is_empty() {
        output.message = format!(
            "{} integrity records from local evidence",
            output.rows.len()
        );
    }
    Ok(output)
}
fn query_inner(db: &Database, thread: &str, command: &Command) -> Result<TerminalOutput, String> {
    match command {
        Command::Dataset { .. } => {
            Err("CSV datasets require the saved destination thread context".into())
        }
        Command::Check {
            portfolio,
            suite: requested,
        } => {
            let suite = suite::requested(db, portfolio, requested.as_deref())?;
            let run = checks::engine::execute(db, &suite, Utc::now(), None)?;
            Ok(results(&run))
        }
        Command::Reconcile {
            entity,
            model,
            period,
        } => {
            let snapshot = snapshot::load(db, &scope(entity), Utc::now())?;
            let mut output = table(&[
                "claim_id",
                "entity",
                "model",
                "period",
                "basis",
                "currency",
                "source",
                "authority",
                "value",
                "unit",
                "scale",
                "as_of",
                "resolution",
                "spread",
                "decision",
                "provenance",
            ]);
            for f in snapshot
                .facts
                .iter()
                .filter(|f| f.model_id == *model && period.as_ref().is_none_or(|p| p == &f.period))
            {
                for c in &f.claims {
                    push(
                        &mut output,
                        vec![
                            c.id.clone(),
                            c.entity_id.clone(),
                            c.model_id.clone(),
                            c.period.clone(),
                            tag(&c.basis),
                            c.currency.clone(),
                            c.source_id.clone(),
                            tag(&c.authority),
                            c.value.clone(),
                            c.unit.clone().unwrap_or_default(),
                            c.scale.map(|n| n.to_string()).unwrap_or_default(),
                            c.record_as_of.to_rfc3339(),
                            tag(&f.method),
                            f.disagreement
                                .as_ref()
                                .and_then(|d| d.spread.clone())
                                .unwrap_or_default(),
                            f.decided_by.clone().unwrap_or_default(),
                            tag(&c.provenance),
                        ],
                        if f.disagreement
                            .as_ref()
                            .and_then(|d| d.spread.as_ref())
                            .is_some()
                        {
                            // The row also carries the computed spread. Its evidence
                            // must include every contributing observation.
                            f.claims
                                .iter()
                                .map(|claim| claim.citation.clone())
                                .collect()
                        } else {
                            vec![c.citation.clone()]
                        },
                    );
                }
            }
            currency_recon::append(&mut output, &snapshot, model, period.as_deref());
            Ok(output)
        }
        Command::Sources { entity } => {
            let snapshot = snapshot::load(db, &scope(entity), Utc::now())?;
            let mut output = table(&[
                "model",
                "source",
                "authority",
                "as_of",
                "claim_count",
                "coverage",
            ]);
            for source in crate::sources::registry::SOURCES {
                for model in source.models {
                    let claims: Vec<_> = snapshot
                        .facts
                        .iter()
                        .flat_map(|f| &f.claims)
                        .filter(|c| c.source_id == source.id && c.model_id == *model)
                        .collect();
                    push(
                        &mut output,
                        vec![
                            (*model).into(),
                            source.id.into(),
                            tag(&source.authority),
                            claims
                                .iter()
                                .map(|c| c.record_as_of)
                                .max()
                                .map(|d| d.to_rfc3339())
                                .unwrap_or_default(),
                            claims.len().to_string(),
                            if claims.is_empty() {
                                "Declared capability; no cached observations"
                            } else {
                                "Cached observations; check status is separate"
                            }
                            .into(),
                        ],
                        claims.iter().map(|c| c.citation.clone()).collect(),
                    );
                }
            }
            Ok(output)
        }
        Command::Fresh { portfolio: _ } => {
            let mut output = table(&[
                "source",
                "authority",
                "state",
                "as_of",
                "age_days",
                "max_age_days",
                "reason",
                "missing_credentials",
            ]);
            let public = is_public(db)?;
            for f in crate::sources::coverage::freshness_map(db, Utc::now())? {
                if public
                    && !crate::sources::SourceRegistry
                        .get(&f.source.id)
                        .is_some_and(|source| source.public)
                {
                    continue;
                }
                push(
                    &mut output,
                    vec![
                        f.source.id,
                        tag(&f.source.authority),
                        tag(&f.state),
                        f.source
                            .record_as_of
                            .map(|d| d.to_rfc3339())
                            .unwrap_or_default(),
                        f.age_days.map(|n| n.to_string()).unwrap_or_default(),
                        f.max_age_days.to_string(),
                        f.reason.unwrap_or_default(),
                        f.missing_credentials.join(", "),
                    ],
                    vec![],
                );
            }
            Ok(output)
        }
        Command::Coverage { portfolio } => {
            let report = crate::sources::coverage::check_coverage(db, portfolio)?;
            let s = snapshot::load(db, &scope(portfolio), Utc::now())?;
            let mut output = table(&[
                "scope",
                "check_state",
                "total",
                "confirmed",
                "contradicted",
                "unsupported",
                "not_checked",
                "checked_at",
                "snapshot_fingerprint",
                "entities",
                "relationships",
            ]);
            push(
                &mut output,
                vec![
                    portfolio.clone(),
                    tag(&report.state),
                    report.coverage.total.to_string(),
                    report.coverage.confirmed.to_string(),
                    report.coverage.contradicted.to_string(),
                    report.coverage.unsupported.to_string(),
                    report.coverage.not_checked.to_string(),
                    report
                        .checked_at
                        .map(|d| d.to_rfc3339())
                        .unwrap_or_default(),
                    report.snapshot_fingerprint.unwrap_or_default(),
                    s.entities.len().to_string(),
                    s.edges.len().to_string(),
                ],
                vec![],
            );
            if report.checked_at.is_none() {
                output.reason=Some("No suite has run for this scope. Cached observations do not establish that the data is clean. Run CHECK.".into());
            }
            Ok(output)
        }
        Command::Trace {
            cell_ref,
            check_run_id,
        } => {
            let trace = crate::commands::trace(db, cell_ref, check_run_id.as_deref())?;
            authorize(
                db,
                thread,
                trace
                    .snapshot_scope
                    .as_deref()
                    .unwrap_or(&trace.claim.entity_id),
            )?;
            let c = trace.claim;
            let f = trace.resolution;
            let mut output = table(&[
                "claim_id",
                "entity",
                "model",
                "period",
                "basis",
                "currency",
                "value",
                "unit",
                "scale",
                "source",
                "authority",
                "as_of",
                "fetched_at",
                "record_id",
                "document",
                "page",
                "source_url",
                "resolution",
                "decided_by",
                "decided_at",
                "check_runs",
                "selected_check_run_id",
                "workflow_run_id",
                "snapshot_fingerprint",
                "extra",
                "provenance",
            ]);
            push(
                &mut output,
                vec![
                    c.id,
                    c.entity_id,
                    c.model_id,
                    c.period,
                    tag(&c.basis),
                    c.currency,
                    c.value,
                    c.unit.unwrap_or_default(),
                    c.scale.map(|v| v.to_string()).unwrap_or_default(),
                    c.source_id,
                    tag(&c.authority),
                    c.record_as_of.to_rfc3339(),
                    c.fetched_at.to_rfc3339(),
                    c.citation.backend_record_id.clone(),
                    c.citation.document_id.clone(),
                    c.citation.page.to_string(),
                    trace.source_url.unwrap_or_default(),
                    tag(&f.method),
                    f.decided_by.unwrap_or_default(),
                    f.decided_at.map(|d| d.to_rfc3339()).unwrap_or_default(),
                    trace.check_run_ids.join(", "),
                    trace.selected_check_run_id.unwrap_or_default(),
                    trace.workflow_run_id.unwrap_or_default(),
                    trace.snapshot_fingerprint.unwrap_or_default(),
                    serde_json::to_string(&c.extra).map_err(|e| e.to_string())?,
                    tag(&c.provenance),
                ],
                vec![c.citation],
            );
            Ok(output)
        }
        Command::Verify { document } => {
            let mut snapshot = snapshot::load(db, &scope(thread), Utc::now())?;
            snapshot.documents.retain(|id| id == document);
            snapshot.texts.retain(|t| &t.document_id == document);
            snapshot
                .assertions
                .retain(|a| &a.citation.document_id == document);
            let mut manifest = suite::builtin("pre_report", scope(thread))?
                .manifest()
                .clone();
            manifest.id = "verify_document".into();
            manifest.checks = vec![SuiteCheck {
                id: "document_claims".into(),
                params: BTreeMap::from([("documentScope".into(), "thread".into())]),
            }];
            let run =
                checks::engine::execute_snapshot(db, &suite::validate(manifest)?, &snapshot, None)?;
            Ok(results(&run))
        }
        Command::Diff { run_a, run_b } => diff::query(db, thread, run_a, run_b),
        Command::Why {
            finding_fingerprint,
            check_run_id,
        } => why(db, thread, finding_fingerprint, check_run_id.as_deref()),
        _ => Err("Not an integrity command".into()),
    }
}
pub fn results(run: &CheckRun) -> TerminalOutput {
    let mut output = table(&[
        "run_id",
        "check",
        "family",
        "entity",
        "model",
        "period",
        "verdict",
        "expected",
        "observed",
        "delta",
        "tolerance",
        "not_checked_reason",
        "provenance",
    ]);
    for r in &run.outcome.results {
        push(
            &mut output,
            vec![
                run.id.clone(),
                r.check_id.clone(),
                tag(&r.family),
                r.subject.entity_id.clone().unwrap_or_default(),
                r.subject.model_id.clone().unwrap_or_default(),
                r.subject.period.clone().unwrap_or_default(),
                tag(&r.verdict),
                r.expected.clone().unwrap_or_default(),
                r.observed.clone().unwrap_or_default(),
                r.delta.clone().unwrap_or_default(),
                r.tolerance.clone().unwrap_or_default(),
                r.not_checked_reason.clone().unwrap_or_default(),
                "derived".into(),
            ],
            r.citations.clone(),
        );
    }
    output.message = format!(
        "Suite {}: {} results; snapshot {}",
        run.suite_id,
        run.outcome.results.len(),
        run.snapshot_fingerprint
    );
    output
}
fn why(
    db: &Database,
    thread: &str,
    fingerprint: &str,
    check_run_id: Option<&str>,
) -> Result<TerminalOutput, String> {
    let Some((saved, finding)) = super::finding_lineage::load(db, fingerprint, check_run_id)?
    else {
        return Ok(empty(
            "No immutable finding with this fingerprint exists in the selected run or saved history. Copy a fingerprint from a completed check or detector result.",
        ));
    };
    authorize(db, thread, &saved.check.scope)?;
    let inputs = super::finding_lineage::contributions(&saved, &finding)?;
    let mut output = table(&[
        "fingerprint",
        "rule",
        "verdict",
        "why_benign",
        "evidence",
        "methodology",
        "input_kind",
        "input_ref",
        "claim_id",
        "entity",
        "counterparty",
        "model",
        "period",
        "value",
        "unit",
        "scale",
        "currency",
        "basis",
        "source",
        "authority",
        "source_as_of",
        "provenance",
        "extraction",
        "verbatim",
        "check_run_id",
        "workflow_run_id",
        "snapshot_fingerprint",
        "trace_command",
        "lineage_status",
        "lineage_reason",
    ]);
    for input in inputs {
        let evidence = finding
            .evidence
            .rows()
            .filter(|row| {
                input.citations.contains(&row.citation)
                    || row
                        .cells
                        .values()
                        .any(|cell| input.citations.contains(&cell.citation))
            })
            .map(|row| {
                row.cells
                    .iter()
                    .map(|(key, cell)| format!("{key}: {}", cell.value))
                    .collect::<Vec<_>>()
                    .join("; ")
            })
            .collect::<Vec<_>>()
            .join(" | ");
        let trace_command = input
            .claim_id
            .as_ref()
            .map(|id| format!("TRACE {id} --run {}", saved.check.id))
            .unwrap_or_default();
        let mut fields = input.fields;
        fields.extend(BTreeMap::from([
            ("fingerprint".into(), finding.fingerprint.clone()),
            ("rule".into(), finding.rule.clone()),
            ("verdict".into(), tag(&finding.verdict)),
            ("why_benign".into(), finding.why_benign.join("; ")),
            ("evidence".into(), evidence),
            ("methodology".into(), finding.evidence.methodology.clone()),
            ("input_kind".into(), input.kind.into()),
            ("input_ref".into(), input.reference),
            ("claim_id".into(), input.claim_id.unwrap_or_default()),
            ("check_run_id".into(), saved.check.id.clone()),
            (
                "workflow_run_id".into(),
                saved
                    .workflow
                    .as_ref()
                    .map(|w| w.id.to_string())
                    .unwrap_or_default(),
            ),
            (
                "snapshot_fingerprint".into(),
                saved.check.snapshot_fingerprint.clone(),
            ),
            ("trace_command".into(), trace_command),
            (
                "lineage_status".into(),
                if input.reason.is_some() {
                    "not_checked"
                } else {
                    "traced"
                }
                .into(),
            ),
            ("lineage_reason".into(), input.reason.unwrap_or_default()),
        ]));
        output.rows.push(
            output
                .columns
                .iter()
                .map(|column| (column.clone(), fields.remove(column).unwrap_or_default()))
                .collect(),
        );
        output.row_citations.push(input.citations);
    }
    if output
        .rows
        .iter()
        .any(|row| row["lineage_status"] == "not_checked")
    {
        output.reason = Some("Some cited contributions could not be fully traced in the saved inputs; inspect the named lineage gaps.".into());
    }
    output.message = format!(
        "Finding evidence from saved check {} in scope {}. Current source edits do not change these inputs.",
        saved.check.id, saved.check.scope
    );
    Ok(output)
}
