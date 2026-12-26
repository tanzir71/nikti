pub mod compose;
#[cfg(test)]
mod tests;
use crate::{
    charts::ChartSpecV1,
    contracts::{AnswerCell, ComposedText, IntegritySummary, ProvenanceClass, RunFingerprint},
    runtime::{
        receipt::VerificationReceipt,
        terminal::{ParsedTerminalCommand, TerminalOutput},
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct ResearchAnswerDraft {
    pub question: ParsedTerminalCommand,
    pub cells: Vec<AnswerCell>,
    pub table: Option<TerminalOutput>,
    pub chart: Option<ChartSpecV1>,
    pub methodology: String,
    pub interpretation: Option<ComposedText>,
    pub integrity: IntegritySummary,
    pub fingerprint: RunFingerprint,
    pub receipt: Option<VerificationReceipt>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(try_from = "ResearchAnswerDraft", into = "ResearchAnswerDraft")]
#[ts(export)]
pub struct ResearchAnswer(ResearchAnswerDraft);
impl ResearchAnswer {
    pub fn new(draft: ResearchAnswerDraft) -> Result<Self, String> {
        if draft
            .cells
            .iter()
            .any(|cell| cell.provenance == ProvenanceClass::Sourced && cell.citations.is_empty())
        {
            return Err("Every sourced answer cell requires a citation".into());
        }
        if draft.methodology.trim().is_empty() {
            return Err("Research methodology is required".into());
        }
        if draft
            .receipt
            .as_ref()
            .is_some_and(|r| r.fingerprint != draft.fingerprint)
        {
            return Err("Research receipt fingerprint mismatch".into());
        }
        Ok(Self(draft))
    }
    pub fn with_receipt(mut self, receipt: VerificationReceipt) -> Result<Self, String> {
        self.0.receipt = Some(receipt);
        Self::new(self.0)
    }
}
impl std::ops::Deref for ResearchAnswer {
    type Target = ResearchAnswerDraft;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
impl TryFrom<ResearchAnswerDraft> for ResearchAnswer {
    type Error = String;
    fn try_from(draft: ResearchAnswerDraft) -> Result<Self, String> {
        Self::new(draft)
    }
}
impl From<ResearchAnswer> for ResearchAnswerDraft {
    fn from(answer: ResearchAnswer) -> Self {
        answer.0
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SavedResearchAnswer {
    pub id: String,
    pub thread_id: uuid::Uuid,
    pub block_id: uuid::Uuid,
    pub answer: ResearchAnswer,
    pub export_block_reason: Option<String>,
    #[ts(type = "string")]
    pub created_at: chrono::DateTime<chrono::Utc>,
}
