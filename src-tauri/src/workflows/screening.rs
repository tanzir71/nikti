//! List publishers receive no names. A real workflow may refresh the two
//! fixed public lists, then compare locally. Rehearsals never get a client.
use super::{draft::Draft, err, sql_error};
use crate::{
    Database,
    contracts::WorkspaceId,
    runtime::run_integrity::Sources,
    sources::{connector::SourceQuery, sync::run_source},
};
use rusqlite::Connection;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use tokio_util::sync::CancellationToken;

const LISTS: [(&str, &str); 2] = [("ofac", "OFAC"), ("un_sanctions", "UN")];

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Check {
    status: &'static str,
    requests: u32,
    shared: bool,
    problem: Option<String>,
}
impl Check {
    fn skipped(status: &'static str) -> Self {
        Self {
            status,
            requests: 0,
            shared: false,
            problem: None,
        }
    }
}

type Checks = BTreeMap<&'static str, Check>;

#[derive(Default)]
pub(super) struct Batch {
    results: Checks,
}

impl Batch {
    /// Reuse a result only inside the current scheduler tick. Local permissions
    /// are re-read for each workflow, even when another job did the I/O.
    pub(super) fn refresh(&mut self, sources: Sources<'_>) -> Result<Checks, String> {
        let db = sources.portfolio;
        let workspace = db.active_workspace();
        let mut outcome = Checks::new();
        if workspace == WorkspaceId::Sample {
            return Ok(outcome);
        }
        let public = super::cached::reference(db, sources.reference);
        for (source, _) in LISTS {
            if workspace != db.active_workspace() {
                return Err("The workspace changed during the list refresh.".into());
            }
            let next = match (public, sources.http) {
                (Some(reference), _) if !crate::opendata::source_enabled(reference, source)? => {
                    Check::skipped("disabled")
                }
                (Some(reference), _)
                    if !crate::egress::started() || crate::opendata::offline(reference)? =>
                {
                    Check::skipped("offline")
                }
                (Some(reference), Some(http)) => {
                    if let Some(previous) = self.results.get(source) {
                        Check {
                            shared: true,
                            requests: 0,
                            ..previous.clone()
                        }
                    } else {
                        let query = SourceQuery {
                            entity: None,
                            start_date: None,
                            end_date: None,
                            force_refresh: false,
                            offline: false,
                        };
                        let cancel = CancellationToken::new();
                        let (result, requests) =
                            tauri::async_runtime::block_on(crate::egress::count_public_requests(
                                run_source(reference, http, source, &query, &cancel),
                            ));
                        let (status, problem) = match result {
                            Ok(report)
                                if report.check.not_checked_reason.is_none()
                                    && report.claim_count > 0 =>
                            {
                                (
                                    if report.cache_hit {
                                        "cached"
                                    } else {
                                        "refreshed"
                                    },
                                    None,
                                )
                            }
                            Ok(report) => (
                                "failed",
                                Some(report.check.not_checked_reason.clone().unwrap_or_else(|| {
                                    "The source returned no usable entries.".into()
                                })),
                            ),
                            Err(error) => ("failed", Some(err(error))),
                        };
                        let receipt = Check {
                            status,
                            requests,
                            shared: false,
                            problem,
                        };
                        self.results.insert(source, receipt.clone());
                        receipt
                    }
                }
                _ => Check {
                    problem: Some("The public data client is unavailable.".into()),
                    ..Check::skipped("failed")
                },
            };
            outcome.insert(source, next);
        }
        Ok(outcome)
    }
}

pub(super) fn output(
    db: &Connection,
    reference: Option<&Database>,
    draft: &Draft,
    period: Option<&str>,
    checks: &Checks,
) -> rusqlite::Result<Value> {
    if period.is_some() {
        return Err(sql_error("Screening uses only the latest cached lists."));
    }
    let screening = crate::graph::sanctions::screen(db, reference, draft.entity_id.as_deref())?;
    let mut gaps = vec![];
    if screening.companies == 0 {
        gaps.push(json!({"company":"Scope","question":"No company with a usable name in this selection.","nearest":[]}));
    } else {
        for (source, label) in LISTS {
            let mut issues = Vec::new();
            if let Some(problem) = checks.get(source).and_then(|check| check.problem.as_ref()) {
                issues.push(format!("List refresh failed. {problem}"));
            }
            if !screening.lists.contains_key(source) {
                issues.push("No list cached on this device.".into());
            } else if screening.stale.iter().any(|id| id == source) {
                issues.push(
                    "The saved list is out of date. Refresh it before relying on these results."
                        .into(),
                );
            }
            if !issues.is_empty() {
                gaps.push(json!({"company":label,"question":issues.join(" "),"nearest":[]}));
            }
        }
    }
    let uncertain =
        !gaps.is_empty() || screening.hits.iter().any(|hit| hit.decision != Some(false));
    Ok(
        json!({"title":draft.title,"period":null,"questions":draft.questions,
        "answers":[],"differences":[],"gaps":gaps,"notify":false,"uncertain":uncertain,
        "screening":screening,"listChecks":checks,"steps":[]}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workflows::draft::workflow_draft;

    #[test]
    fn failed_refresh_is_a_gap_even_with_a_recent_saved_list() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(
          "CREATE TABLE entities(id,canonical_name,external_ids,in_portfolio);
           INSERT INTO entities VALUES ('local','Private holding','{}',1);
           CREATE TABLE sanction_match_reviews(entity_id,source,record_id,fingerprint,same_entity,decided_at);"
        ).unwrap();
        let public = Database::open_reference_in_memory().unwrap();
        public.with_connection(|conn|conn.execute_batch(
          "CREATE TEMP TABLE fact_claims(source_id,entity_id,value,extra_json,fetched_at,model_id,active);
           INSERT INTO fact_claims VALUES
            ('ofac','a','Other','{}',unixepoch(),'sanctions.designation',1),
            ('un_sanctions','b','Another','{}',unixepoch(),'sanctions.designation',1);"
        )).unwrap();
        let mut draft = workflow_draft("Rescreen the watchlist for sanctions".into()).unwrap();
        assert!(!draft.refresh_lists);
        draft.refresh_lists = true;
        let checks = Checks::from([(
            "ofac",
            Check {
                status: "failed",
                requests: 1,
                shared: false,
                problem: Some("Timeout".into()),
            },
        )]);
        let result = output(&db, Some(&public), &draft, None, &checks).unwrap();
        assert_eq!(result["uncertain"], true);
        assert_eq!(result["gaps"][0]["company"], "OFAC");
        assert_eq!(result["listChecks"]["ofac"]["requests"], 1);
        let rehearsal =
            super::super::run::evaluate(&db, Some(&public), &draft, None, true).unwrap();
        assert_eq!(rehearsal["listChecks"], json!({}));
        assert_eq!(rehearsal["uncertain"], false);
    }
}
