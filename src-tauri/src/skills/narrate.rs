use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use crate::{
    contracts::{
        ComposedText, GroundedAnswer, GroundedClaim, GroundingCoverage, SkillDataset, SkillPlan,
    },
    index::database::Database,
    llm::{
        client::ChatMessage,
        policy::{CallSite, DataClass},
        preflight::InferenceManager,
        prompts,
    },
    runtime::grounding::{self, VerificationOutcome},
};

/// Applies the same hard grounding gate used by chat to optional skill prose.
/// Resolvers and renderers may only consume the returned answer; the raw model
/// candidate is never authoritative.
pub fn verify(candidate: &GroundedAnswer, dataset: &SkillDataset) -> VerificationOutcome {
    grounding::verify(candidate, &dataset.provenance)
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct NarrationToolArguments {
    claim: String,
    card_ids: String,
    unsupported: String,
}

/// Produce optional qualitative commentary after resolution. The prompt only
/// contains masked evidence cards; the result then passes the exact same claim
/// verifier and Rust-side figure substitution as chat.
pub async fn compose(
    inference: &InferenceManager,
    database: &Database,
    plan: &SkillPlan,
    dataset: &SkillDataset,
    cancellation: &CancellationToken,
) -> Result<Option<String>, String> {
    if dataset.provenance.is_empty() {
        return Ok(None);
    }
    let cards = dataset
        .provenance
        .iter()
        .map(|card| format!("{} | {} | {:?}", card.id, card.summary, card.source_kind))
        .collect::<Vec<_>>()
        .join("\n");
    let thread_context = crate::runtime::thread_state::current(database, plan.thread_id)
        .ok()
        .map(|state| crate::runtime::thread_state::effective_subject(&state))
        .map(|subject| {
            format!(
                "entities {}; metrics {}; periods {}",
                subject
                    .entities
                    .iter()
                    .map(|slot| slot.value.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", "),
                subject
                    .metrics
                    .iter()
                    .map(|slot| slot.value.as_str())
                    .collect::<Vec<_>>()
                    .join(", "),
                subject
                    .periods
                    .iter()
                    .map(|slot| slot.value.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        })
        .unwrap_or_else(|| "not set".into());
    let completion = inference
        .execute_required_tool::<NarrationToolArguments>(
            database,
            None,
            CallSite::SkillNarration,
            DataClass::Confidential,
            vec![
                ChatMessage {
                    role: "system".into(),
                    content: prompts::SKILL_NARRATION.system.into(),
                },
                ChatMessage {
                    role: "user".into(),
                    content: format!(
                        "Skill: {}\nThread subject: {}\nRequest: {}\n\nMasked evidence cards:\n{}",
                        plan.skill_id, thread_context, plan.request, cards
                    ),
                },
            ],
            "narrate_skill_result",
            "Return one figure-free qualitative claim bound to supplied evidence card IDs.",
            cancellation,
        )
        .await
        .map_err(|error| error.to_string())?;
    let candidate = GroundedAnswer {
        claims: (!completion.output.claim.trim().is_empty())
            .then(|| GroundedClaim {
                text: ComposedText::unverified(completion.output.claim.trim()),
                card_ids: completion
                    .output
                    .card_ids
                    .split(',')
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .take(4)
                    .map(str::to_owned)
                    .collect(),
                figures: BTreeMap::new(),
            })
            .into_iter()
            .collect(),
        cards: Vec::new(),
        charts: Vec::new(),
        unsupported: (!completion.output.unsupported.trim().is_empty())
            .then(|| completion.output.unsupported.trim().to_owned())
            .into_iter()
            .collect(),
        coverage: GroundingCoverage {
            cards_offered: dataset.provenance.len() as u32,
            ..GroundingCoverage::default()
        },
    };
    let verified = verify(&candidate, dataset);
    if verified.answer.claims.is_empty() {
        let reasons = verified.answer.coverage.rejection_reasons.join("; ");
        return Err(if reasons.is_empty() {
            "the model returned no grounded narration claims".into()
        } else {
            format!("every narration claim was rejected: {reasons}")
        });
    }
    let (rendered, _) = grounding::render_answer(&verified.answer, &dataset.provenance)
        .map_err(|error| error.to_string())?;
    Ok(Some(rendered))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use chrono::Utc;

    use super::*;
    use crate::contracts::{
        ComposedText, EvidenceCard, EvidenceKind, GroundedClaim, GroundingCoverage, SourceKind,
    };

    #[test]
    fn narration_cannot_add_a_card_or_figure() {
        let card = EvidenceCard {
            id: "E1".into(),
            kind: EvidenceKind::Fact,
            label: "Revenue".into(),
            summary: "Revenue was {V1}".into(),
            values: BTreeMap::from([("V1".into(), "125".into())]),
            series_key: None,
            citation: None,
            source_kind: SourceKind::Derived,
            as_of: Utc::now(),
            confidence: 1.0,
            used_by: Vec::new(),
        };
        let dataset = SkillDataset {
            columns: Vec::new(),
            rows: Vec::new(),
            provenance: vec![card],
            gaps: Vec::new(),
            charts: Vec::new(),
            computed_at: Utc::now(),
            methodology: "fixture".into(),
        };
        let candidate = GroundedAnswer {
            claims: vec![GroundedClaim {
                text: ComposedText::new("The result was {V9}").unwrap(),
                card_ids: vec!["E9".into()],
                figures: BTreeMap::new(),
            }],
            cards: Vec::new(),
            charts: Vec::new(),
            unsupported: Vec::new(),
            coverage: GroundingCoverage::default(),
        };
        let verified = verify(&candidate, &dataset);
        assert!(verified.answer.claims.is_empty());
        assert_eq!(verified.answer.coverage.claims_rejected, 1);
    }
}
