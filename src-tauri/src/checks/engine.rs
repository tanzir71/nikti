use super::{
    Check, CheckContext, CheckOutcome,
    snapshot::{self, CheckSnapshot},
    suite::{self, OnUnmetRequirement, ValidatedSuite},
};
use crate::{
    contracts::{
        CheckResult, Coverage, EvidenceRow, EvidenceTable, EvidenceValue, Finding,
        FindingLifecycle, ProvenanceClass, Verdict,
    },
    index::database::Database,
    models::store,
    sources::SourceRegistry,
};
use chrono::{DateTime, Utc};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use ts_rs::TS;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CheckRun {
    pub id: String,
    pub suite_id: String,
    pub scope: String,
    pub snapshot_fingerprint: String,
    #[ts(type = "string")]
    pub as_of: DateTime<Utc>,
    pub outcome: CheckOutcome,
    pub status: String,
}

pub fn execute(
    database: &Database,
    suite: &ValidatedSuite,
    as_of: DateTime<Utc>,
    run_id: Option<Uuid>,
) -> Result<CheckRun, String> {
    let snapshot = snapshot::load(database, &suite.manifest().scope, as_of)?;
    execute_snapshot(database, suite, &snapshot, run_id)
}

pub fn execute_snapshot(
    database: &Database,
    suite: &ValidatedSuite,
    snapshot: &CheckSnapshot,
    run_id: Option<Uuid>,
) -> Result<CheckRun, String> {
    let manifest = suite.manifest();
    let payload = serde_json::to_string(snapshot).map_err(|e| e.to_string())?;
    let suite_payload = serde_json::to_string(manifest).map_err(|e| e.to_string())?;
    let fingerprint = hex::encode(Sha256::digest(
        format!("{suite_payload}\n{payload}").as_bytes(),
    ));
    let outcome = preview(database, suite, snapshot);
    let status = if manifest.on_unmet_requirement == OnUnmetRequirement::Fail
        && !outcome.blind_spots.is_empty()
    {
        "failed"
    } else {
        "completed"
    };
    let run = CheckRun {
        id: Uuid::new_v4().to_string(),
        suite_id: manifest.id.clone(),
        scope: manifest.scope.portfolio.clone(),
        snapshot_fingerprint: fingerprint.clone(),
        as_of: snapshot.as_of,
        outcome,
        status: status.into(),
    };
    database.with_connection(|connection| {
        let tx=connection.transaction()?;
        tx.execute("INSERT INTO check_runs(id,run_id,suite_id,suite_version,suite_payload,scope,started_at,completed_at,status,input_fingerprint,snapshot,outcome) VALUES(?1,?2,?3,1,?4,?5,?6,?6,?7,?8,?9,?10)",params![run.id,run_id.map(|id|id.to_string()),manifest.id,suite_payload,run.scope,snapshot.as_of.timestamp(),run.status,fingerprint,payload,serde_json::to_string(&run).map_err(store::json_error)?])?;
        for (ordinal,result) in run.outcome.results.iter().enumerate(){
            tx.execute("INSERT INTO check_results(id,check_run_id,ordinal,check_id,check_version,family,subject,verdict,expected,observed,delta,tolerance,not_checked_reason,severity,citations,duration_ms,route,payload) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18)",params![format!("{}:{ordinal}",run.id),run.id,ordinal as i64,result.check_id,result.check_version,tag(&result.family),serde_json::to_string(&result.subject).map_err(store::json_error)?,tag(&result.verdict),result.expected,result.observed,result.delta,result.tolerance,result.not_checked_reason,result.severity.as_ref().map(tag),serde_json::to_string(&result.citations).map_err(store::json_error)?,result.duration_ms,result.route,serde_json::to_string(result).map_err(store::json_error)?])?;
        }
        tx.commit()
    }).map_err(|e|e.to_string())?;
    Ok(run)
}

/// Run the same checks for a workflow rehearsal without writing check_runs,
/// check_results or findings into the user's actual review queue.
pub(crate) fn preview(
    database: &Database,
    suite: &ValidatedSuite,
    snapshot: &CheckSnapshot,
) -> CheckOutcome {
    let manifest = suite.manifest();
    let mut outcome = CheckOutcome::default();
    for entry in &manifest.checks {
        let check = super::registry::get(&entry.id).expect("suite validator resolved check");
        let context = CheckContext {
            database,
            scope: &manifest.scope,
            facts: &snapshot.facts,
            sources: &SourceRegistry,
            snapshot,
            params: &entry.params,
            as_of: snapshot.as_of,
        };
        let unmet = super::requirements::unmet(&check.requires(), &context);
        let checked = if unmet.is_empty() {
            check.run(&context)
        } else {
            super::outcome(vec![super::not_checked(
                check,
                crate::contracts::CheckSubject {
                    label: manifest.scope.portfolio.clone(),
                    ..Default::default()
                },
                unmet.join("; "),
            )])
        };
        for original in checked.results {
            // Cache use after a failed public fetch must never produce a clean
            // result in another family. Keep the failed source explicit.
            let failed = snapshot
                .facts
                .iter()
                .flat_map(|f| &f.claims)
                .find_map(|claim| {
                    if !original.citations.iter().any(|c| {
                        c.document_id == claim.citation.document_id
                            && c.backend_record_id == claim.citation.backend_record_id
                    }) {
                        return None;
                    }
                    snapshot
                        .sources
                        .iter()
                        .find(|s| s.id == claim.source_id)
                        .and_then(|s| s.error.as_ref())
                        .map(|e| format!("{}: {e}", claim.source_id))
                        .or_else(|| {
                            snapshot
                                .adapters
                                .get(&claim.adapter_id)
                                .filter(|s| s.as_str() != "ok")
                                .map(|s| format!("{} adapter is {s}", claim.adapter_id))
                        })
                });
            let result = if let Some(reason) = failed {
                let mut draft = original.data().clone();
                draft.verdict = Verdict::NotChecked;
                draft.not_checked_reason = Some(reason);
                draft.severity = None;
                CheckResult::new(draft).expect("guard invariant")
            } else {
                original
            };
            outcome.results.push(result);
        }
    }
    outcome.blind_spots = super::outcome(outcome.results.clone()).blind_spots;
    outcome.findings = outcome
        .results
        .iter()
        .filter_map(|result| finding(result, snapshot))
        .map(|finding| (finding.fingerprint.clone(), finding))
        .collect::<BTreeMap<_, _>>()
        .into_values()
        .collect();
    outcome
}

pub fn replay(database: &Database, id: &str) -> Result<CheckRun, String> {
    let (suite, snapshot) = database
        .with_connection(|connection| {
            connection.query_row(
                "SELECT suite_payload,snapshot FROM check_runs WHERE id=?1",
                [id],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
            )
        })
        .map_err(|e| e.to_string())?;
    let suite = suite::validate(serde_json::from_str(&suite).map_err(|e| e.to_string())?)?;
    let snapshot = serde_json::from_str(&snapshot).map_err(|e| e.to_string())?;
    execute_snapshot(database, &suite, &snapshot, None)
}
pub fn latest(database: &Database, scope: &str) -> Result<Option<CheckRun>, String> {
    latest_before(database, scope, i64::MAX)
}
pub fn latest_before(
    database: &Database,
    scope: &str,
    before: i64,
) -> Result<Option<CheckRun>, String> {
    database.with_connection(|connection|{
  let mut statement=connection.prepare("SELECT scope,outcome FROM check_runs WHERE started_at<=?1 ORDER BY started_at DESC,rowid DESC")?;
  let mut rows=statement.query([before])?;
  while let Some(row)=rows.next()? {
   let stored_scope:String=row.get(0)?;
   if snapshot::same_scope(&stored_scope,scope){return serde_json::from_str(&row.get::<_,String>(1)?).map(Some).map_err(store::json_error)}
  }
  Ok(None)
 }).map_err(|e|e.to_string())
}
pub fn coverage(results: &[CheckResult]) -> Coverage {
    let mut coverage = Coverage {
        total: results.len() as u32,
        confirmed: 0,
        contradicted: 0,
        unsupported: 0,
        not_checked: 0,
    };
    for result in results {
        match result.verdict {
            Verdict::Confirmed => coverage.confirmed += 1,
            Verdict::Contradicted => coverage.contradicted += 1,
            Verdict::Unsupported => coverage.unsupported += 1,
            Verdict::NotChecked => coverage.not_checked += 1,
        }
    }
    coverage
}
fn tag(value: &impl Serialize) -> String {
    serde_json::to_value(value)
        .expect("enum serializes")
        .as_str()
        .expect("enum string")
        .into()
}
pub(crate) fn finding_key(result: &CheckResult, snapshot: &CheckSnapshot) -> String {
    // The original CheckSubject has no basis/currency fields. Recover them
    // from frozen cited facts so distinct financial statements stay distinct.
    let dimensions = snapshot
        .facts
        .iter()
        .filter(|f| {
            result.subject.entity_id.as_ref() == Some(&f.entity_id)
                && result.subject.model_id.as_ref() == Some(&f.model_id)
                && result.subject.period.as_ref() == Some(&f.period)
                && (result.citations.is_empty()
                    || f.claims.iter().any(|claim| {
                        result.citations.iter().any(|citation| {
                            citation.document_id == claim.citation.document_id
                                && citation.backend_record_id == claim.citation.backend_record_id
                        })
                    }))
        })
        .map(|f| (f.basis, f.currency.as_str()))
        .collect::<std::collections::BTreeSet<_>>();
    hex::encode(Sha256::digest(
        serde_json::to_vec(&(
            &result.check_id,
            &result.check_version,
            &result.subject,
            dimensions,
            &result.tolerance,
        ))
        .expect("check identity serializes"),
    ))
}

fn finding(result: &CheckResult, snapshot: &CheckSnapshot) -> Option<Finding> {
    if result.verdict != Verdict::Contradicted || result.citations.is_empty() {
        return None;
    }
    // A changing observed value belongs to the finding's evidence, not its
    // identity. Otherwise one worsening issue appears as a new and a resolved one.
    let fingerprint = finding_key(result, snapshot);
    let rows: Vec<_> = result
        .citations
        .iter()
        .enumerate()
        .map(|(i, citation)| EvidenceRow {
            id: i.to_string(),
            cells: BTreeMap::from([
                (
                    "observed".into(),
                    EvidenceValue {
                        value: result.observed.clone().unwrap_or_default(),
                        provenance: ProvenanceClass::Derived,
                        citation: citation.clone(),
                    },
                ),
                (
                    "expected".into(),
                    EvidenceValue {
                        value: result.expected.clone().unwrap_or_default(),
                        provenance: ProvenanceClass::Derived,
                        citation: citation.clone(),
                    },
                ),
                (
                    "delta".into(),
                    EvidenceValue {
                        value: result.delta.clone().unwrap_or_default(),
                        provenance: ProvenanceClass::Derived,
                        citation: citation.clone(),
                    },
                ),
            ]),
            citation: citation.clone(),
        })
        .collect();
    Some(Finding {
        id: Uuid::new_v5(&Uuid::NAMESPACE_OID, fingerprint.as_bytes()),
        fingerprint,
        detector: result.check_id.clone(),
        severity: result
            .severity
            .unwrap_or(crate::contracts::Severity::Medium),
        lifecycle: FindingLifecycle::New,
        verdict: Verdict::Contradicted,
        headline: format!("{}: {}", result.check_id, result.subject.label),
        rule: format!(
            "Deterministic integrity check {} version {}",
            result.check_id, result.check_version
        ),
        entities: result.subject.entity_id.iter().cloned().collect(),
        evidence: EvidenceTable {
            columns: vec!["observed".into(), "expected".into(), "delta".into()],
            first: rows[0].clone(),
            rest: rows[1..].to_vec(),
            methodology: format!(
                "{}; explicit tolerance {}",
                result.route,
                result.tolerance.as_deref().unwrap_or("not applicable")
            ),
            as_of: snapshot.as_of,
        },
        metrics: BTreeMap::new(),
        interpretation: None,
        why_benign: vec![],
        weakest_link_confidence: 1.0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn empty_suite_is_empty_and_empty_data_never_passes() {
        let database = Database::open_in_memory().unwrap();
        let scope = suite::Scope {
            portfolio: "core".into(),
            periods: 4,
        };
        let suite = suite::builtin("quarterly_close", scope.clone()).unwrap();
        let checked = execute(&database, &suite, Utc::now(), None).unwrap();
        assert!(!checked.outcome.results.is_empty());
        assert!(
            checked
                .outcome
                .results
                .iter()
                .all(|r| r.verdict == Verdict::NotChecked && r.not_checked_reason.is_some())
        );
        assert!(checked.outcome.findings.is_empty());
        let mut empty = suite.manifest().clone();
        empty.checks.clear();
        let empty = execute(
            &database,
            &suite::validate(empty).unwrap(),
            Utc::now(),
            None,
        )
        .unwrap();
        assert!(empty.outcome.results.is_empty());
        assert!(empty.outcome.findings.is_empty());
    }
    #[test]
    fn stored_snapshot_replay_ignores_later_data_changes() {
        let database = Database::open_in_memory().unwrap();
        let suite = suite::builtin(
            "onboarding",
            suite::Scope {
                portfolio: "core".into(),
                periods: 4,
            },
        )
        .unwrap();
        let first = execute(&database, &suite, Utc::now(), None).unwrap();
        database.with_connection(|c|c.execute("INSERT INTO entities(id,kind,canonical_name,in_portfolio) VALUES('later','company','Later',1)",[]).map(|_|())).unwrap();
        let replayed = replay(&database, &first.id).unwrap();
        assert_eq!(first.snapshot_fingerprint, replayed.snapshot_fingerprint);
        assert_eq!(first.outcome, replayed.outcome);
    }
}
