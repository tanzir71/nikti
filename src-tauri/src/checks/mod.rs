//! Deterministic checks over immutable snapshots. No connector or inference calls.
pub mod claim;
pub mod compare;
pub mod consistency;
pub(crate) mod covenant;
pub mod engine;
pub mod freshness;
pub mod fx;
pub mod reconcile;
pub mod registry;
pub mod requirements;
pub mod snapshot;
pub mod suite;
#[cfg(test)]
mod tests;

use crate::{
    contracts::{
        BlindSpot, CheckFamily, CheckResult, CheckResultDraft, CheckSubject, Citation, Finding,
        ResolvedFact, Severity, Verdict,
    },
    index::database::Database,
    sources::SourceRegistry,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
pub use suite::Scope;
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Requirement {
    Facts,
    EntityScope,
    SourceRecords,
    AdapterContracts,
    AnyModel { ids: Vec<&'static str> },
    Model { id: &'static str, periods: u8 },
    Sources { minimum: u8 },
    GraphEdges { kinds: Vec<String> },
    IndexedDocuments,
}
pub struct CheckContext<'a> {
    pub database: &'a Database,
    pub scope: &'a Scope,
    pub facts: &'a [ResolvedFact],
    pub sources: &'a SourceRegistry,
    pub snapshot: &'a snapshot::CheckSnapshot,
    pub params: &'a std::collections::BTreeMap<String, String>,
    pub as_of: DateTime<Utc>,
}
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CheckOutcome {
    pub results: Vec<CheckResult>,
    pub findings: Vec<Finding>,
    pub blind_spots: Vec<BlindSpot>,
    pub duration_ms: u32,
}
pub trait Check: Send + Sync {
    fn id(&self) -> &'static str;
    fn family(&self) -> CheckFamily;
    fn version(&self) -> &'static str {
        "1"
    }
    fn title(&self) -> &'static str;
    fn requires(&self) -> Vec<Requirement>;
    fn run(&self, ctx: &CheckContext<'_>) -> CheckOutcome;
}

pub fn result(
    check: &dyn Check,
    subject: CheckSubject,
    comparison: compare::NumericComparison,
    citations: Vec<Citation>,
    tolerance: Option<String>,
) -> CheckResult {
    CheckResult::new(CheckResultDraft {
        check_id: check.id().into(),
        check_version: check.version().into(),
        family: check.family(),
        subject,
        verdict: comparison.verdict,
        expected: Some(comparison.fact),
        observed: Some(comparison.claim),
        delta: comparison.delta,
        tolerance,
        citations,
        not_checked_reason: if comparison.verdict == Verdict::NotChecked {
            Some(
                comparison
                    .note
                    .unwrap_or_else(|| "comparison could not be completed".into()),
            )
        } else {
            None
        },
        severity: (comparison.verdict == Verdict::Contradicted).then_some(Severity::Medium),
        duration_ms: 0,
        route: format!("checks/{}", check.id()),
    })
    .expect("comparison result invariant")
}
pub fn not_checked(
    check: &dyn Check,
    subject: CheckSubject,
    reason: impl Into<String>,
) -> CheckResult {
    CheckResult::new(CheckResultDraft {
        check_id: check.id().into(),
        check_version: check.version().into(),
        family: check.family(),
        subject,
        verdict: Verdict::NotChecked,
        expected: None,
        observed: None,
        delta: None,
        tolerance: None,
        citations: vec![],
        not_checked_reason: Some(reason.into()),
        severity: None,
        duration_ms: 0,
        route: format!("checks/{}", check.id()),
    })
    .expect("reason is provided")
}
pub fn subject(fact: &ResolvedFact) -> CheckSubject {
    CheckSubject {
        label: format!("{} {} {}", fact.entity_id, fact.model_id, fact.period),
        entity_id: Some(fact.entity_id.clone()),
        model_id: Some(fact.model_id.clone()),
        period: Some(fact.period.clone()),
        document_id: None,
    }
}
pub fn citations(fact: &ResolvedFact) -> Vec<Citation> {
    fact.claims.iter().map(|c| c.citation.clone()).collect()
}
pub fn outcome(results: Vec<CheckResult>) -> CheckOutcome {
    let blind_spots = results
        .iter()
        .filter(|r| r.verdict == Verdict::NotChecked)
        .map(|r| BlindSpot {
            detector: r.check_id.clone(),
            reason: r.not_checked_reason.clone().expect("reason invariant"),
            affected_entities: r.subject.entity_id.iter().cloned().collect(),
        })
        .collect();
    CheckOutcome {
        results,
        blind_spots,
        ..Default::default()
    }
}
