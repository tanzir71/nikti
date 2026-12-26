use super::{BlindSpot, Citation, Coverage, ProvenanceClass, Severity, Verdict};
use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use ts_rs::TS;

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema, TS,
)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum CheckFamily {
    ClaimVsSource,
    InternalConsistency,
    CrossSource,
    Freshness,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema, TS,
)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum AuthorityTier {
    Primary,
    Secondary,
    Derived,
    Analyst,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema, TS,
)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Basis {
    Consolidated,
    Standalone,
    Segment,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ResolutionMethod {
    SingleSource,
    Agreement,
    AuthorityRule,
    AnalystDecision,
    Unresolved,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct CheckSubject {
    pub label: String,
    pub entity_id: Option<String>,
    pub model_id: Option<String>,
    pub period: Option<String>,
    pub document_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct CheckResultDraft {
    pub check_id: String,
    pub check_version: String,
    pub family: CheckFamily,
    pub subject: CheckSubject,
    pub verdict: Verdict,
    pub expected: Option<String>,
    pub observed: Option<String>,
    pub delta: Option<String>,
    pub tolerance: Option<String>,
    pub citations: Vec<Citation>,
    pub not_checked_reason: Option<String>,
    pub severity: Option<Severity>,
    pub duration_ms: u32,
    pub route: String,
}

/// Construction and deserialization both enforce the reason/verdict invariant.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(try_from = "CheckResultDraft", into = "CheckResultDraft")]
#[ts(export)]
pub struct CheckResult(CheckResultDraft);

impl CheckResult {
    pub fn new(draft: CheckResultDraft) -> Result<Self, String> {
        draft.try_into()
    }
    pub fn data(&self) -> &CheckResultDraft {
        &self.0
    }
}
impl std::ops::Deref for CheckResult {
    type Target = CheckResultDraft;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
impl TryFrom<CheckResultDraft> for CheckResult {
    type Error = String;
    fn try_from(draft: CheckResultDraft) -> Result<Self, Self::Error> {
        let has_reason = draft
            .not_checked_reason
            .as_ref()
            .is_some_and(|reason| !reason.trim().is_empty());
        if (draft.verdict == Verdict::NotChecked) != has_reason
            || draft.not_checked_reason.is_some() != has_reason
        {
            return Err(
                "NotChecked requires a non-empty reason; other verdicts must not carry that reason"
                    .into(),
            );
        }
        if draft.severity.is_some() && draft.verdict != Verdict::Contradicted {
            return Err("severity is only permitted for Contradicted results".into());
        }
        if draft.check_id.trim().is_empty() || draft.check_version.trim().is_empty() {
            return Err("check id and version are required".into());
        }
        Ok(Self(draft))
    }
}
impl From<CheckResult> for CheckResultDraft {
    fn from(result: CheckResult) -> Self {
        result.0
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct FactClaim {
    pub id: String,
    pub entity_id: String,
    pub model_id: String,
    pub period: String,
    pub basis: Basis,
    pub currency: String,
    pub restatement_index: u32,
    pub value: String,
    pub unit: Option<String>,
    pub scale: Option<i32>,
    pub source_id: String,
    pub authority: AuthorityTier,
    pub provenance: ProvenanceClass,
    pub citation: Citation,
    pub adapter_id: String,
    pub adapter_version: String,
    #[ts(type = "string")]
    pub fetched_at: DateTime<Utc>,
    #[ts(type = "string")]
    pub record_as_of: DateTime<Utc>,
    #[serde(default)]
    pub extra: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DisagreementStatus {
    Open,
    Resolved,
    Accepted,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct Disagreement {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub currency_comparison: Option<crate::models::currency_review::CurrencyComparison>,
    pub id: String,
    pub entity_id: String,
    pub model_id: String,
    pub period: String,
    pub basis: Basis,
    pub currency: String,
    pub claim_ids: Vec<String>,
    pub spread: Option<String>,
    pub reason: String,
    pub status: DisagreementStatus,
    pub resolved_claim_id: Option<String>,
    pub decision_reason: Option<String>,
    pub decided_by: Option<String>,
    #[ts(type = "string | null")]
    pub decided_at: Option<DateTime<Utc>>,
    #[ts(type = "string")]
    pub first_seen_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct ResolvedFact {
    pub entity_id: String,
    pub model_id: String,
    pub period: String,
    pub basis: Basis,
    pub currency: String,
    pub value: Option<String>,
    pub unit: Option<String>,
    pub scale: Option<i32>,
    pub method: ResolutionMethod,
    pub claims: Vec<FactClaim>,
    pub disagreement: Option<Disagreement>,
    pub decided_by: Option<String>,
    #[ts(type = "string | null")]
    pub decided_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum FreshnessState {
    Fresh,
    Stale,
    NeverFetched,
    Unavailable,
    ShapeDrift,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct SourceRef {
    pub id: String,
    pub display_name: String,
    pub authority: AuthorityTier,
    #[ts(type = "string | null")]
    pub record_as_of: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct AnswerCell {
    pub label: String,
    pub value: String,
    pub unit: Option<String>,
    pub scale: Option<i32>,
    pub provenance: ProvenanceClass,
    pub verdict: Verdict,
    pub citations: Vec<Citation>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct IntegritySummary {
    pub coverage: Coverage,
    pub disagreements: u32,
    pub stale_sources: u32,
    pub blind_spots: Vec<BlindSpot>,
    #[ts(type = "string | null")]
    pub oldest_source_as_of: Option<DateTime<Utc>>,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unchecked_results_require_a_reason_at_every_entry_point() {
        let mut draft = CheckResultDraft {
            check_id: "footing".into(),
            check_version: "1".into(),
            family: CheckFamily::InternalConsistency,
            subject: CheckSubject::default(),
            verdict: Verdict::NotChecked,
            expected: None,
            observed: None,
            delta: None,
            tolerance: None,
            citations: vec![],
            not_checked_reason: None,
            severity: None,
            duration_ms: 0,
            route: "checks/footing".into(),
        };
        assert!(CheckResult::new(draft.clone()).is_err());
        assert!(
            serde_json::from_value::<CheckResult>(serde_json::to_value(&draft).unwrap()).is_err()
        );
        draft.not_checked_reason = Some(" ".into());
        assert!(CheckResult::new(draft.clone()).is_err());
        draft.not_checked_reason = Some("Missing statement line items".into());
        let result = CheckResult::new(draft.clone()).unwrap();
        let json = serde_json::to_value(&result).unwrap();
        assert_eq!(json["verdict"], "not_checked");
        assert_eq!(serde_json::from_value::<CheckResult>(json).unwrap(), result);
        draft.verdict = Verdict::Confirmed;
        assert!(CheckResult::new(draft.clone()).is_err());
        draft.not_checked_reason = None;
        assert!(CheckResult::new(draft).is_ok());
    }
}
