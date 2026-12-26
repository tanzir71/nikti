use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::{
    contracts::{ComposedText, Finding},
    index::database::{Database, DatabaseError},
    llm::{
        client::ChatMessage,
        policy::{CallSite, DataClass, ProtectedEntity, pseudonymize},
        preflight::{InferenceManager, InferenceState},
        prompts,
    },
};

use super::{
    findings::{self, FindingStoreError},
    tools::{AgentRole, DocumentBlock, DocumentBuilder, ToolCall, ToolError},
};

const TOOL_NAME: &str = "emit_interpretation";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NarrationOutcome {
    pub available: bool,
    pub calls_attempted: u32,
    pub interpretations_added: u32,
    pub message: String,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct NarrationToolArguments {
    interpretation: ComposedText,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct NarrationInput<'a> {
    detector: &'a str,
    headline: &'a str,
    rule: &'a str,
}

#[derive(Debug, thiserror::Error)]
pub enum NarrationError {
    #[error(transparent)]
    Database(#[from] DatabaseError),
    #[error(transparent)]
    Findings(#[from] FindingStoreError),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Policy(#[from] crate::llm::policy::PolicyError),
    #[error(transparent)]
    Tool(#[from] ToolError),
    #[error("model returned an invalid interpretation: {0}")]
    InvalidOutput(String),
}

pub async fn narrate(
    database: &Database,
    inference: &InferenceManager,
    run_id: Uuid,
    findings: &mut [Finding],
    cancellation: &CancellationToken,
) -> Result<NarrationOutcome, NarrationError> {
    let status = inference.status();
    if status.state != InferenceState::Ready {
        return Ok(NarrationOutcome {
            available: false,
            calls_attempted: 0,
            interpretations_added: 0,
            message: format!(
                "Deterministic report remains complete; optional interpretation is unavailable. {}",
                status.message
            ),
        });
    }

    let (protected, canonical_names) = protected_entities(database)?;
    let mut calls_attempted = 0_u32;
    let mut interpretations_added = 0_u32;
    let mut runtime_failure = None;

    for finding in findings.iter_mut() {
        if cancellation.is_cancelled() {
            runtime_failure =
                Some("Narration was cancelled; deterministic findings remain available.".into());
            break;
        }
        let input = serde_json::to_string(&NarrationInput {
            detector: &finding.detector,
            headline: &finding.headline,
            rule: &finding.rule,
        })?;
        let protected_for_finding = finding
            .entities
            .iter()
            .filter_map(|entity| protected.get(entity).cloned())
            .collect::<Vec<_>>();
        let payload = pseudonymize(&input, &protected_for_finding)?;
        calls_attempted = calls_attempted.saturating_add(1);
        let completion = match inference
            .execute_required_tool::<NarrationToolArguments>(
                database,
                Some(run_id),
                CallSite::FindingNarration,
                DataClass::Pseudonymized,
                vec![
                    ChatMessage {
                        role: "system".into(),
                        content: prompts::FINDING_NARRATION.system.into(),
                    },
                    ChatMessage {
                        role: "user".into(),
                        content: format!(
                            "Evidence excerpt (preserve placeholders): {}",
                            crate::llm::harness::excerpt(&payload.text, 300)
                        ),
                    },
                ],
                TOOL_NAME,
                "One qualitative interpretation without figures.",
                cancellation,
            )
            .await
        {
            Ok(completion) => completion,
            Err(error) => {
                runtime_failure = Some(format!(
                    "Inference failed loudly during narration ({error}); deterministic findings remain complete."
                ));
                break;
            }
        };
        let restored = match restore_interpretation(
            completion.output.interpretation,
            &payload.local_mapping,
            &canonical_names,
        ) {
            Ok(text) => text,
            Err(error) => {
                runtime_failure = Some(format!("Interpretation not checked: {error}"));
                break;
            }
        };
        let mut document = DocumentBuilder::default();
        document.apply_model_response(
            AgentRole::Composer,
            "",
            vec![ToolCall::EmitInterpretation {
                finding_fingerprint: finding.fingerprint.clone(),
                interpretation: restored,
            }],
        )?;
        let Some(DocumentBlock::Interpretation {
            finding_fingerprint,
            interpretation,
        }) = document.blocks().first()
        else {
            return Err(NarrationError::InvalidOutput(
                "emit_interpretation produced no document block".into(),
            ));
        };
        if finding_fingerprint != &finding.fingerprint {
            return Err(NarrationError::InvalidOutput(
                "emit_interpretation targeted another finding".into(),
            ));
        }
        finding.interpretation = Some(interpretation.clone());
        interpretations_added = interpretations_added.saturating_add(1);
    }

    findings::replace_interpretations(database, run_id, findings)?;
    Ok(NarrationOutcome {
        available: runtime_failure.is_none(),
        calls_attempted,
        interpretations_added,
        message: runtime_failure.unwrap_or_else(|| {
            format!(
                "Added {interpretations_added} schema-constrained interpretation sentence(s); every figure remains deterministic."
            )
        }),
    })
}

type ProtectedEntityMaps = (BTreeMap<String, ProtectedEntity>, BTreeMap<String, String>);

fn protected_entities(database: &Database) -> Result<ProtectedEntityMaps, NarrationError> {
    let stored = database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT id, canonical_name, aliases, external_ids
             FROM entities ORDER BY id COLLATE BINARY",
        )?;
        statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()
    })?;
    let mut protected = BTreeMap::new();
    let mut canonical_names = BTreeMap::new();
    for (id, canonical_name, aliases, external_ids) in stored {
        let mut names: Vec<String> = serde_json::from_str(&aliases)?;
        names.push(canonical_name.clone());
        names.sort();
        names.dedup();
        let external_ids: BTreeMap<String, String> = serde_json::from_str(&external_ids)?;
        let mut identifiers = external_ids.into_values().collect::<Vec<_>>();
        identifiers.sort();
        identifiers.dedup();
        protected.insert(
            id.clone(),
            ProtectedEntity {
                token: id.clone(),
                names,
                cr_numbers: identifiers,
                tadawul_symbols: Vec::new(),
            },
        );
        canonical_names.insert(id, canonical_name);
    }
    Ok((protected, canonical_names))
}

fn restore_interpretation(
    interpretation: ComposedText,
    local_mapping: &BTreeMap<String, String>,
    canonical_names: &BTreeMap<String, String>,
) -> Result<ComposedText, NarrationError> {
    let mut text = interpretation.as_str().trim().to_owned();
    for (placeholder, token) in local_mapping {
        let name = canonical_names.get(token).unwrap_or(token);
        text = text.replace(placeholder, name);
    }
    if text.is_empty() || text.chars().count() > 400 || text.contains(['\r', '\n']) {
        return Err(NarrationError::InvalidOutput(
            "interpretation must be one non-empty line of at most 400 characters".into(),
        ));
    }
    let unresolved = regex::Regex::new(r"\[E\d+\]")
        .expect("static placeholder regex is valid")
        .is_match(&text);
    if unresolved {
        return Err(NarrationError::InvalidOutput(
            "interpretation contained an unknown entity placeholder".into(),
        ));
    }
    ComposedText::new(text).map_err(|error| NarrationError::InvalidOutput(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restored_interpretation_uses_local_names_and_still_rejects_figures() {
        let mapping = BTreeMap::from([
            ("[E1]".into(), "alpha".into()),
            ("[E2]".into(), "beta".into()),
        ]);
        let names = BTreeMap::from([
            ("alpha".into(), "Alpha Trading".into()),
            ("beta".into(), "Beta Industries".into()),
        ]);
        let restored = restore_interpretation(
            ComposedText::new("Failure at [E1] could pressure [E2].").unwrap(),
            &mapping,
            &names,
        )
        .unwrap();
        assert_eq!(
            restored.as_str(),
            "Failure at Alpha Trading could pressure Beta Industries."
        );
        assert!(
            restore_interpretation(
                ComposedText::new("Failure at [E1] could pressure [E2].").unwrap(),
                &mapping,
                &BTreeMap::from([("alpha".into(), "Alpha 2".into())]),
            )
            .is_err()
        );
    }
}
