//! A Watchlist workflow shares the same saved check run as a manual sweep.
//! Rehearsals can instead evaluate an earlier, frozen evidence snapshot.
use super::{draft::Draft, err};
use crate::{
    Database,
    checks::{engine, suite},
    contracts::{BlindSpot, Finding, NewThreadInput, ThreadKind},
    runtime::{
        findings, preflight,
        run::{self, RunStepKind},
        run_integrity::{self, Sources, SyncOutput},
        surveillance, threads,
    },
};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use uuid::Uuid;

fn scope(draft: &Draft) -> &str {
    draft.entity_id.as_deref().unwrap_or("Watchlist")
}

pub(super) fn history(db: &Connection) -> rusqlite::Result<Vec<Value>> {
    let mut query = db.prepare(
        "SELECT r.id,r.scope,r.created_at FROM runs r JOIN run_steps s ON s.run_id=r.id
         WHERE s.kind='reconcile' AND s.status='completed' AND s.output IS NOT NULL
         AND (r.scope='Watchlist' OR r.scope IN (SELECT id FROM entities WHERE in_portfolio=1))
         ORDER BY r.created_at DESC,r.id LIMIT 120",
    )?;
    query
        .query_map([], |row| {
            Ok(
                json!({"id":row.get::<_,String>(0)?,"scope":row.get::<_,String>(1)?,
        "at":row.get::<_,i64>(2)?}),
            )
        })?
        .collect()
}

fn company_available(db: &Database, draft: &Draft) -> Result<(), String> {
    if let Some(id) = draft.entity_id.as_deref()
        && !db
            .with_connection(|conn| {
                conn.prepare("SELECT 1 FROM entities WHERE id=?1 AND in_portfolio=1")?
                    .exists([id])
            })
            .map_err(err)?
    {
        return Err("This company is no longer on the watchlist. Choose another company.".into());
    }
    Ok(())
}

pub(super) fn run(sources: Sources<'_>, draft: &Draft) -> Result<Value, String> {
    let db = sources.portfolio;
    company_available(db, draft)?;
    let scope = scope(draft);
    let thread = threads::list(db).map_err(err)?.into_iter().find(|row| {
        row.kind == ThreadKind::Surveillance && row.scope == scope && row.period.is_none()
    });
    let thread = match thread {
        Some(row) => row,
        None => threads::create(
            db,
            NewThreadInput {
                title: "Watchlist sweep".into(),
                kind: ThreadKind::Surveillance,
                scope: scope.into(),
                period: None,
            },
        )
        .map_err(err)?,
    };
    let job = preflight::run_for_thread(db, thread.id).map_err(err)?;
    sources.refresh(job.id).map_err(err)?;
    let reviewed = surveillance::run_to_review(db, job.id).map_err(err)?;
    let summary = surveillance::summary(&reviewed).ok_or("Missing sweep results.")?;
    let findings = findings::list_for_run(db, job.id).map_err(err)?;
    let receipt: SyncOutput = serde_json::from_value(
        run_integrity::completed(&reviewed, RunStepKind::Sync)
            .cloned()
            .ok_or("Missing source receipt.")?,
    )
    .map_err(err)?;
    let checks = run_integrity::saved_check(&reviewed)?.map_or(0, |r| r.outcome.results.len());
    let mut output = output(db, draft, findings, summary.blind_spots, checks)?;
    output["sweep"]["id"] = json!(job.id);
    output["sweep"]["thread"] = json!(thread.id);
    output["sweep"]["requests"] = json!(receipt.public_requests);
    output["sweep"]["imports"] = json!(receipt.local_imports);
    Ok(output)
}

pub(super) fn rehearse(db: &Database, draft: &Draft, saved: Option<&str>) -> Result<Value, String> {
    let (suite, inputs, mut gaps) = if let Some(id) = saved {
        let id = Uuid::parse_str(id).map_err(|_| "Choose a saved sweep.")?;
        let run = run::get(db, id)
            .map_err(err)?
            .ok_or("Saved sweep unavailable.")?;
        if run.scope != scope(draft) {
            return Err("Choose a sweep for the selected companies.".into());
        }
        let input = run_integrity::completed(&run, RunStepKind::Reconcile)
            .ok_or("This sweep has no saved inputs.")?;
        (
            run_integrity::configured_suite(&run)?,
            serde_json::from_value(input.clone()).map_err(err)?,
            run_integrity::sync_blind_spots(&run),
        )
    } else {
        company_available(db, draft)?;
        let suite = suite::builtin(
            "pre_report",
            suite::Scope {
                portfolio: scope(draft).into(),
                periods: 40,
            },
        )?;
        let inputs = surveillance::rehearsal_inputs(db, &suite.manifest().scope)?;
        (suite, inputs, vec![])
    };
    let (mut findings, detector_gaps) = surveillance::preview(db, &inputs).map_err(err)?;
    let outcome = engine::preview(db, &suite, &inputs.checks);
    findings.extend(outcome.findings);
    gaps.extend(detector_gaps);
    gaps.extend(outcome.blind_spots);
    let mut result = output(db, draft, findings, gaps, outcome.results.len())?;
    result["period"] = json!(inputs.checks.as_of.format("%Y-%m-%d %H:%M UTC").to_string());
    super::run::advance(draft, &mut result, true).map_err(err)?;
    Ok(result)
}

fn output(
    db: &Database,
    draft: &Draft,
    findings: Vec<Finding>,
    gaps: Vec<BlindSpot>,
    checks: usize,
) -> Result<Value, String> {
    let names = db
        .with_connection(|db| {
            let mut q = db.prepare("SELECT id,canonical_name FROM entities")?;
            q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
                .collect::<rusqlite::Result<BTreeMap<_, _>>>()
        })
        .map_err(err)?;
    let label = |ids: &[String]| {
        if ids.is_empty() {
            return draft.title.clone();
        }
        ids.iter()
            .map(|id| names.get(id).unwrap_or(id).as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let rows=findings.into_iter().map(|finding|{
        let mut citations=vec![];
        for row in std::iter::once(&finding.evidence.first).chain(finding.evidence.rest.iter()){
            let citation=json!({"document":row.citation.document_id,"page":row.citation.page,
                "record":row.citation.backend_record_id});
            if !citations.contains(&citation){citations.push(citation);}
        }
        json!({"company":label(&finding.entities),"headline":finding.headline,"severity":finding.severity,
            "rule":finding.rule,"citations":citations,"detector":finding.detector,"fingerprint":finding.fingerprint})
    }).collect::<Vec<_>>();
    let mut missing = gaps
        .into_iter()
        .map(|gap| {
            json!({"company":label(&gap.affected_entities),
        "question":gap.reason,"nearest":[],"detector":gap.detector})
        })
        .collect::<Vec<_>>();
    if checks == 0 && missing.is_empty() {
        missing.push(json!({"company":draft.title,"question":"No comparable observations for these checks.","nearest":[]}));
    }
    Ok(
        json!({"title":draft.title,"period":null,"questions":draft.questions,"answers":[],"differences":[],
        "gaps":missing,"notify":false,"uncertain":!missing.is_empty(),"steps":[],
        "sweep":{"checks":checks,"findings":rows,"requests":0,"imports":0}}),
    )
}
