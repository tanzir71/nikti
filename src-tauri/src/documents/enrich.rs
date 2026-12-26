use std::{collections::BTreeMap, path::Path, sync::Arc, time::Instant};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::{
    contracts::{Artifact, ArtifactKind},
    index::database::Database,
    llm::{
        client::ChatMessage,
        policy::{CallSite, DataClass},
        preflight::InferenceManager,
        prompts,
    },
};

use super::{
    ComposedDocument, DocBlock, DocSection, SlotOrigin,
    insights::Insight,
    job::{
        self, DocumentJobResult, DocumentJobState, DocumentProgress, DocumentStepKind, JobError,
        StepStart,
    },
    qa::validate_enrichment,
    realise::{RealisedSentence, RealisedSlot},
};

const TOOL_NAME: &str = "rewrite_document_slot";

#[derive(Debug, thiserror::Error)]
pub enum EnrichError {
    #[error(transparent)]
    Job(#[from] JobError),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Store(#[from] crate::skills::store::StoreError),
    #[error("document rendering failed: {0}")]
    Render(String),
    #[error("the deterministic artifact has no saved composition")]
    MissingComposition,
    #[error("the document job has no deterministic artifact")]
    MissingDraft,
    #[error("only an enriching document job can run wording enrichment")]
    InvalidState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct EnrichmentResponse {
    sentences: Vec<EnrichmentSentence>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct EnrichmentSentence {
    text: String,
    insight_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SlotCheckpoint {
    final_slot: RealisedSlot,
    origin: SlotOrigin,
    rejection_reasons: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct MaskedInsight<'a> {
    id: &'a str,
    kind: &'a str,
    subject: &'a str,
    periods: Vec<String>,
    direction: &'a str,
    polarity: &'a str,
    severity: &'a str,
    values: BTreeMap<String, String>,
}

struct MaskedSlot {
    draft: RealisedSlot,
    values: BTreeMap<String, String>,
    prompt_insights: Value,
}

pub async fn execute(
    database: &Database,
    app_data_dir: &Path,
    inference: Arc<InferenceManager>,
    job_id: Uuid,
    cancellation: &CancellationToken,
    mut progress: impl FnMut(DocumentProgress) + Send,
) -> Result<DocumentJobResult, EnrichError> {
    let result = execute_inner(
        database,
        app_data_dir,
        inference,
        job_id,
        cancellation,
        &mut progress,
    )
    .await;
    if result.is_err() {
        if job::get(database, job_id).is_ok_and(|job| job.state == DocumentJobState::Enriching) {
            let _ = job::transition(
                database,
                job_id,
                DocumentJobState::Failed,
                Some("enrichment_failed"),
                None,
            );
        }
        progress(DocumentProgress {
            job_id,
            phase: "failed".into(),
            done: 0,
            total: 0,
            node_id: None,
            eta_seconds: Some(0),
        });
    }
    result
}

async fn execute_inner(
    database: &Database,
    app_data_dir: &Path,
    inference: Arc<InferenceManager>,
    job_id: Uuid,
    cancellation: &CancellationToken,
    progress: &mut (dyn FnMut(DocumentProgress) + Send),
) -> Result<DocumentJobResult, EnrichError> {
    let job_record = job::get(database, job_id)?;
    if job_record.state != DocumentJobState::Enriching {
        return Err(EnrichError::InvalidState);
    }
    let draft_id = job_record.artifact_v1.ok_or(EnrichError::MissingDraft)?;
    let draft_artifact = crate::skills::store::get(database, draft_id)?;
    let mut document = crate::skills::store::composition(app_data_dir, &draft_artifact)?
        .ok_or(EnrichError::MissingComposition)?;
    document.job_id = Some(job_id);
    let document_brief = document_context(database, &job_record, &document);
    let enrichable = document
        .slots
        .iter()
        .filter(|slot| {
            slot.draft.is_some()
                && !slot.insight_ids.is_empty()
                && target_matches(job_record.target_node_id.as_deref(), &slot.section)
        })
        .map(|slot| slot.id.clone())
        .collect::<Vec<_>>();
    let total = enrichable.len() as u32;
    let mut previous = Vec::<RealisedSlot>::new();
    let mut accepted = 0_u32;
    let mut measured_call_millis = 0_u128;
    let mut measured_calls = 0_u32;

    progress(DocumentProgress {
        job_id,
        phase: "enrich".into(),
        done: 0,
        total,
        node_id: job_record.target_node_id.clone(),
        eta_seconds: Some(total.saturating_mul(35)),
    });

    for (index, slot_id) in enrichable.iter().enumerate() {
        if cancellation.is_cancelled() {
            break;
        }
        let slot = document
            .slots
            .iter()
            .find(|slot| &slot.id == slot_id)
            .cloned()
            .expect("enrichable slot came from the document");
        let draft = slot.draft.clone().expect("enrichable slot has a draft");
        let insights = slot
            .insight_ids
            .iter()
            .filter_map(|id| document.insights.iter().find(|insight| &insight.id == id))
            .cloned()
            .collect::<Vec<_>>();
        let fingerprint = slot_fingerprint(&document.fingerprint, &slot, &insights)?;
        let checkpoint = match job::start_step(
            database,
            job_id,
            slot_id,
            DocumentStepKind::Enrich,
            &fingerprint,
        )? {
            StepStart::Reused(Some(value)) => serde_json::from_value::<SlotCheckpoint>(value)?,
            StepStart::Reused(None) => SlotCheckpoint {
                final_slot: draft.clone(),
                origin: SlotOrigin::Deterministic,
                rejection_reasons: vec!["completed checkpoint had no output".into()],
            },
            StepStart::Run(_) => {
                let started = Instant::now();
                let checkpoint = enrich_slot(
                    database,
                    &inference,
                    &slot.section,
                    &draft,
                    &insights,
                    &previous,
                    &document_brief,
                    cancellation,
                )
                .await;
                measured_call_millis =
                    measured_call_millis.saturating_add(started.elapsed().as_millis().max(1));
                measured_calls = measured_calls.saturating_add(1);
                job::finish_step(
                    database,
                    job_id,
                    slot_id,
                    DocumentStepKind::Enrich,
                    &serde_json::to_value(&checkpoint)?,
                )?;
                checkpoint
            }
        };
        if checkpoint.origin == SlotOrigin::Enriched {
            accepted = accepted.saturating_add(1);
        }
        apply_checkpoint(&mut document, slot_id, checkpoint.clone());
        previous.push(checkpoint.final_slot);
        progress(DocumentProgress {
            job_id,
            phase: "enrich".into(),
            done: index as u32 + 1,
            total,
            node_id: Some(slot_id.clone()),
            eta_seconds: Some(remaining_eta_seconds(
                total.saturating_sub(index as u32 + 1),
                measured_call_millis,
                measured_calls,
            )),
        });
    }

    document.verification.model = inference.status().model;
    document.composition_notes.push(format!(
        "Optional wording enrichment accepted {accepted} of {total} slots; rejected slots retained their deterministic draft."
    ));
    document.fingerprint = enriched_fingerprint(&document)?;
    let artifacts = render_v2(
        database,
        app_data_dir,
        &job_record,
        &draft_artifact,
        &document,
    )?;
    let artifact_v2 = artifacts
        .first()
        .map(|artifact| artifact.id)
        .ok_or(EnrichError::MissingDraft)?;
    let cancelled = cancellation.is_cancelled();
    let completed = job::transition(
        database,
        job_id,
        if cancelled {
            DocumentJobState::Cancelled
        } else {
            DocumentJobState::Completed
        },
        Some(if cancelled { "stopped" } else { "completed" }),
        Some(artifact_v2),
    )?;
    progress(DocumentProgress {
        job_id,
        phase: if cancelled { "stopped" } else { "completed" }.into(),
        done: total,
        total,
        node_id: None,
        eta_seconds: Some(0),
    });
    Ok(DocumentJobResult {
        job: completed,
        artifacts,
    })
}

fn target_matches(target_node_id: Option<&str>, section: &str) -> bool {
    target_node_id.is_none_or(|target| section == target)
}

fn remaining_eta_seconds(remaining: u32, measured_millis: u128, measured_calls: u32) -> u32 {
    if remaining == 0 {
        return 0;
    }
    if measured_calls == 0 {
        return remaining.saturating_mul(35);
    }
    let total = measured_millis.saturating_mul(u128::from(remaining));
    let divisor = u128::from(measured_calls).saturating_mul(1_000);
    total.div_ceil(divisor).min(u128::from(u32::MAX)) as u32
}

async fn enrich_slot(
    database: &Database,
    inference: &InferenceManager,
    section: &str,
    draft: &RealisedSlot,
    insights: &[Insight],
    previous: &[RealisedSlot],
    document_brief: &str,
    cancellation: &CancellationToken,
) -> SlotCheckpoint {
    let masked = mask_slot(draft, insights);
    let allowed_names = allowed_names(insights);
    let mut messages = prompt(section, &masked, previous, document_brief);
    let schema = output_schema(
        &insights
            .iter()
            .map(|insight| insight.id.clone())
            .collect::<Vec<_>>(),
        draft.sentences.len().saturating_add(1),
    );
    let mut rejections = Vec::new();
    for _ in 0..2 {
        let completion = inference
            .execute_required_tool_with_schema::<EnrichmentResponse>(
                database,
                None,
                CallSite::DocumentSlot,
                DataClass::Confidential,
                messages.clone(),
                TOOL_NAME,
                "Rephrase one document slot using only the supplied insight ids and placeholders.",
                schema.clone(),
                cancellation,
            )
            .await;
        let response = match completion {
            Ok(completion) => completion.output,
            Err(error) => {
                rejections.push(format!("model call failed: {error}"));
                break;
            }
        };
        let candidate = RealisedSlot {
            id: draft.id.clone(),
            purpose: draft.purpose.clone(),
            sentences: response
                .sentences
                .into_iter()
                .enumerate()
                .map(|(index, sentence)| RealisedSentence {
                    text: sentence.text,
                    insight_ids: sentence.insight_ids,
                    identity_template: draft
                        .sentences
                        .get(index)
                        .is_some_and(|sentence| sentence.identity_template),
                })
                .collect(),
        };
        let mut errors = validate_enrichment(
            &candidate,
            &masked.draft,
            insights,
            &allowed_names,
            previous,
        );
        errors.extend(validate_placeholders(
            &candidate,
            &masked.draft,
            &masked.values,
        ));
        errors.sort();
        errors.dedup();
        if errors.is_empty() {
            return SlotCheckpoint {
                final_slot: substitute_values(candidate, &masked.values),
                origin: SlotOrigin::Enriched,
                rejection_reasons: rejections,
            };
        }
        let reason = errors.join("; ");
        rejections.push(reason.clone());
        messages.push(ChatMessage {
            role: "user".into(),
            content: format!(
                "Validation failed: {reason}. Return corrected tool arguments only; retain placeholders and allowed insight ids."
            ),
        });
    }
    SlotCheckpoint {
        final_slot: draft.clone(),
        origin: SlotOrigin::Deterministic,
        rejection_reasons: rejections,
    }
}

fn prompt(
    section: &str,
    masked: &MaskedSlot,
    previous: &[RealisedSlot],
    document_brief: &str,
) -> Vec<ChatMessage> {
    let previous_summary = previous
        .iter()
        .rev()
        .take(2)
        .rev()
        .map(|slot| {
            slot.sentences
                .iter()
                .take(1)
                .flat_map(|sentence| sentence.text.split_whitespace().map(redact_number_word))
                .take(45)
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect::<Vec<_>>();
    let covered_insight_ids = previous
        .iter()
        .flat_map(|slot| slot.sentences.iter())
        .flat_map(|sentence| sentence.insight_ids.iter().cloned())
        .collect::<std::collections::BTreeSet<_>>();
    let draft = masked
        .draft
        .sentences
        .iter()
        .map(|sentence| json!({"text": sentence.text, "insightIds": sentence.insight_ids}))
        .collect::<Vec<_>>();
    vec![
        ChatMessage {
            role: "system".into(),
            content: prompts::DOCUMENT_SLOT.system.into(),
        },
        ChatMessage {
            role: "user".into(),
            content: serde_json::to_string(&json!({
                "section": section,
                "documentBrief": document_brief,
                "purpose": masked.draft.purpose,
                "draft": draft,
                "insights": masked.prompt_insights,
                "coveredInsightIds": covered_insight_ids,
                "previousSectionSummary": previous_summary,
            }))
            .unwrap_or_default(),
        },
    ]
}

fn document_context(
    database: &Database,
    job: &job::DocumentJob,
    document: &ComposedDocument,
) -> String {
    let subject =
        crate::runtime::thread_state::current(database, job.thread_id).unwrap_or_default();
    let effective = crate::runtime::thread_state::effective_subject(&subject);
    let entities = effective
        .entities
        .iter()
        .map(|slot| {
            slot.value.id.as_ref().map_or_else(
                || slot.value.name.clone(),
                |id| format!("{} ({id})", slot.value.name),
            )
        })
        .collect::<Vec<_>>();
    let resolved_question = subject
        .turns
        .last()
        .map_or("not set", |turn| turn.resolved_text.as_str());
    let outline = document
        .sections
        .iter()
        .flat_map(|section| {
            std::iter::once(format!("{} {}", section.number, section.title)).chain(
                section
                    .children
                    .iter()
                    .map(|child| format!("{} {}", child.number, child.title)),
            )
        })
        .take(24)
        .collect::<Vec<_>>()
        .join("; ");
    format!(
        "Title: {}. Audience: {}. Resolved thread question: {}. Outline: {}. Entity glossary: {}. Metrics: {}. Periods: {}.",
        document.masthead.title,
        document_audience(document.template),
        crate::llm::harness::excerpt(resolved_question, 500),
        outline,
        if entities.is_empty() {
            "not set".into()
        } else {
            entities.join(", ")
        },
        effective
            .metrics
            .iter()
            .map(|slot| slot.value.as_str())
            .collect::<Vec<_>>()
            .join(", "),
        effective
            .periods
            .iter()
            .map(|slot| slot.value.as_str())
            .collect::<Vec<_>>()
            .join(", "),
    )
}

fn document_audience(template: crate::contracts::DocumentTemplateId) -> &'static str {
    use crate::contracts::DocumentTemplateId;
    match template {
        DocumentTemplateId::BoardDeck => "board and executive reviewers",
        DocumentTemplateId::CreditMemo | DocumentTemplateId::IcPaper => "credit and risk reviewers",
        DocumentTemplateId::PortfolioOnePager => "portfolio reviewers",
        DocumentTemplateId::RedFlagChecklist | DocumentTemplateId::SurveillanceReport => {
            "risk and compliance reviewers"
        }
        DocumentTemplateId::InvestmentMemo => "investment analysts and decision-makers",
        _ => "financial analysts",
    }
}

fn mask_slot(draft: &RealisedSlot, insights: &[Insight]) -> MaskedSlot {
    let mut values = BTreeMap::new();
    let mut replacements = Vec::<(String, String)>::new();
    let mut prompt = Vec::new();
    let mut ordinal = 1_u32;
    for insight in insights {
        let mut masked_values = BTreeMap::new();
        for (key, value) in &insight.values {
            let placeholder = placeholder_for(value, &mut ordinal, &mut values, &mut replacements);
            masked_values.insert(key.clone(), placeholder);
        }
        for derived in &insight.derived {
            let value = format!("{} {}", derived.value, derived.scale);
            let placeholder = placeholder_for(&value, &mut ordinal, &mut values, &mut replacements);
            masked_values.insert(derived.key.clone(), placeholder);
        }
        let periods = insight
            .subject
            .periods
            .iter()
            .map(|period| placeholder_for(period, &mut ordinal, &mut values, &mut replacements))
            .collect();
        prompt.push(MaskedInsight {
            id: &insight.id,
            kind: enum_name(&insight.kind),
            subject: insight
                .subject
                .metrics
                .first()
                .map(String::as_str)
                .unwrap_or("item"),
            periods,
            direction: enum_name(&insight.direction),
            polarity: enum_name(&insight.polarity),
            severity: enum_name(&insight.severity),
            values: masked_values,
        });
    }
    replacements.sort_by(|left, right| right.0.len().cmp(&left.0.len()).then(left.0.cmp(&right.0)));
    let mut masked = draft.clone();
    for sentence in &mut masked.sentences {
        for (value, placeholder) in &replacements {
            if !value.is_empty() {
                sentence.text = sentence.text.replace(value, placeholder);
            }
        }
    }
    MaskedSlot {
        draft: masked,
        values,
        prompt_insights: serde_json::to_value(prompt).unwrap_or(Value::Array(Vec::new())),
    }
}

fn placeholder_for(
    value: &str,
    ordinal: &mut u32,
    values: &mut BTreeMap<String, String>,
    replacements: &mut Vec<(String, String)>,
) -> String {
    if let Some((placeholder, _)) = values.iter().find(|(_, existing)| *existing == value) {
        return placeholder.clone();
    }
    let placeholder = format!("{{V{ordinal}}}");
    *ordinal = ordinal.saturating_add(1);
    values.insert(placeholder.clone(), value.to_owned());
    replacements.push((value.to_owned(), placeholder.clone()));
    placeholder
}

fn enum_name<T: Serialize>(value: &T) -> &'static str {
    // These enums have a small closed vocabulary. Leaking the allocation is
    // avoided by mapping the serialised names explicitly at the call sites.
    match serde_json::to_value(value)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .as_deref()
    {
        Some("trend") => "trend",
        Some("finding") => "finding",
        Some("gap") => "gap",
        Some("up") => "up",
        Some("down") => "down",
        Some("flat") => "flat",
        Some("not_applicable") => "not_applicable",
        Some("favourable") => "favourable",
        Some("unfavourable") => "unfavourable",
        Some("neutral") => "neutral",
        Some("high") => "high",
        Some("medium") => "medium",
        Some("low") => "low",
        Some("info") => "info",
        _ => "other",
    }
}

fn allowed_names(insights: &[Insight]) -> Vec<String> {
    insights
        .iter()
        .flat_map(|insight| {
            std::iter::once(insight.subject.entity.clone()).chain(
                insight
                    .subject
                    .metrics
                    .iter()
                    .map(|metric| metric.replace(['_', '-'], " ")),
            )
        })
        .filter(|name| !name.trim().is_empty())
        .collect()
}

fn validate_placeholders(
    slot: &RealisedSlot,
    draft: &RealisedSlot,
    values: &BTreeMap<String, String>,
) -> Vec<String> {
    let pattern =
        regex::Regex::new(r"\{[A-Za-z][A-Za-z0-9_]*\}").expect("static placeholder regex");
    let mut errors = Vec::new();
    let occurrences = |slot: &RealisedSlot| {
        let mut counts = BTreeMap::<String, usize>::new();
        for placeholder in slot
            .sentences
            .iter()
            .flat_map(|sentence| pattern.find_iter(&sentence.text))
            .map(|value| value.as_str().to_owned())
        {
            *counts.entry(placeholder).or_default() += 1;
        }
        counts
    };
    for sentence in &slot.sentences {
        for placeholder in pattern
            .find_iter(&sentence.text)
            .map(|value| value.as_str())
        {
            if !values.contains_key(placeholder) {
                errors.push(format!("unknown placeholder {placeholder}"));
            }
        }
    }
    if occurrences(slot) != occurrences(draft) {
        errors.push("the verified placeholder set or multiplicity changed".into());
    }
    errors
}

fn substitute_values(mut slot: RealisedSlot, values: &BTreeMap<String, String>) -> RealisedSlot {
    for sentence in &mut slot.sentences {
        for (placeholder, value) in values {
            sentence.text = sentence.text.replace(placeholder, value);
        }
    }
    slot
}

fn output_schema(insight_ids: &[String], max_sentences: usize) -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {
            "sentences": {
                "type": "array",
                "minItems": 1,
                "maxItems": max_sentences,
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "properties": {
                        "text": {"type": "string"},
                        "insightIds": {
                            "type": "array",
                            "minItems": 1,
                            "maxItems": insight_ids.len().max(1),
                            "items": {"type": "string", "enum": insight_ids}
                        }
                    },
                    "required": ["text", "insightIds"]
                }
            }
        },
        "required": ["sentences"]
    })
}

fn apply_checkpoint(document: &mut ComposedDocument, slot_id: &str, checkpoint: SlotCheckpoint) {
    if let Some(slot) = document.slots.iter_mut().find(|slot| slot.id == slot_id) {
        slot.origin = checkpoint.origin;
        slot.rejection_reasons = checkpoint.rejection_reasons;
        slot.final_slot = Some(checkpoint.final_slot.clone());
    }
    replace_slot(&mut document.sections, slot_id, &checkpoint.final_slot);
}

fn replace_slot(sections: &mut [DocSection], slot_id: &str, final_slot: &RealisedSlot) {
    for section in sections {
        for block in &mut section.blocks {
            if let DocBlock::NarrativeSlot {
                slot_id: current,
                sentences,
            } = block
                && current == slot_id
            {
                *sentences = final_slot.sentences.clone();
            }
        }
        replace_slot(&mut section.children, slot_id, final_slot);
    }
}

fn slot_fingerprint(
    document_fingerprint: &str,
    slot: &super::SlotRecord,
    insights: &[Insight],
) -> Result<String, serde_json::Error> {
    Ok(hex::encode(Sha256::digest(serde_json::to_vec(&(
        document_fingerprint,
        &slot.id,
        &slot.draft,
        insights,
    ))?)))
}

fn enriched_fingerprint(document: &ComposedDocument) -> Result<String, serde_json::Error> {
    Ok(hex::encode(Sha256::digest(serde_json::to_vec(&(
        &document.fingerprint,
        &document.slots,
    ))?)))
}

fn render_v2(
    database: &Database,
    app_data_dir: &Path,
    job_record: &super::job::DocumentJob,
    draft: &Artifact,
    document: &ComposedDocument,
) -> Result<Vec<Artifact>, EnrichError> {
    let preview_pdf =
        crate::skills::render::render(ArtifactKind::Pdf, document).map_err(EnrichError::Render)?;
    let thumbnail = crate::skills::render::png::render_pdf_thumbnail(&preview_pdf, 320)
        .map_err(EnrichError::Render)?;
    let mut artifacts = Vec::new();
    for kind in &job_record.formats {
        let fingerprint = format!("{}:{kind:?}:v2", document.fingerprint);
        let node_id = format!("enrich.render.{kind:?}");
        match job::start_step(
            database,
            job_record.id,
            &node_id,
            DocumentStepKind::Render,
            &fingerprint,
        )? {
            StepStart::Reused(Some(output)) => {
                if let Some(id) = output.get("artifactId").and_then(Value::as_str) {
                    artifacts.push(crate::skills::store::get(
                        database,
                        Uuid::parse_str(id).map_err(|_| JobError::InvalidValue(id.into()))?,
                    )?);
                    continue;
                }
            }
            StepStart::Reused(None) | StepStart::Run(_) => {}
        }
        let bytes = if *kind == ArtifactKind::Pdf {
            preview_pdf.clone()
        } else {
            crate::skills::render::render(*kind, document).map_err(EnrichError::Render)?
        };
        let mut plan = draft.plan.clone();
        plan.outputs = vec![*kind];
        let artifact = crate::skills::store::persist(
            database,
            app_data_dir,
            crate::skills::store::NewArtifact {
                thread_id: draft.thread_id,
                message_id: draft.message_id,
                skill_id: &draft.skill_id,
                kind: *kind,
                title: &document.masthead.title,
                dataset: &draft.dataset,
                composed: Some(document),
                parent_artifact_id: Some(draft.id),
                plan: &plan,
                bytes: &bytes,
                thumbnail: Some(&thumbnail),
            },
        )?;
        job::finish_step(
            database,
            job_record.id,
            &node_id,
            DocumentStepKind::Render,
            &json!({"artifactId": artifact.id}),
        )?;
        artifacts.push(artifact);
    }
    Ok(artifacts)
}

fn redact_number_word(word: &str) -> &str {
    if word.chars().any(|character| character.is_ascii_digit()) {
        "[value]"
    } else {
        word
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::documents::{
        blueprints::SlotPurpose,
        insights::{Direction, InsightKind, InsightSeverity, InsightSubject, Polarity},
        realise::realise_slot,
    };
    use crate::test_http::{self, FixtureResponse};
    use crate::{
        contracts::{
            ArtifactKind, DocumentDepth, DocumentScope, EvidenceCard, EvidenceKind, NewThreadInput,
            SeriesKey, SkillDataset, SkillPlan, SourceKind, ThreadKind,
        },
        documents::{CompositionInput, compose},
        runtime::threads,
        skills::store::{self, NewArtifact},
    };
    use chrono::Utc;
    use rust_decimal::Decimal;

    fn insight() -> Insight {
        Insight::new(
            InsightKind::Trend,
            InsightSubject {
                entity: "ACME".into(),
                metrics: vec!["revenue".into()],
                periods: vec!["FY2023".into(), "FY2024".into()],
                peers: Vec::new(),
            },
            BTreeMap::from([("V1".into(), "100".into()), ("V2".into(), "120".into())]),
            Vec::new(),
            Direction::Up,
            Polarity::Neutral,
            InsightSeverity::Medium,
            Some(Decimal::from(20)),
            None,
            vec!["E1".into(), "E2".into()],
            "financial",
        )
    }

    #[test]
    fn section_target_matches_only_the_requested_node() {
        assert!(target_matches(None, "financial-performance"));
        assert!(target_matches(
            Some("financial-performance"),
            "financial-performance"
        ));
        assert!(!target_matches(Some("financial-performance"), "cash-flow"));
    }

    #[test]
    fn eta_uses_measured_completed_calls_and_has_a_stable_cold_start() {
        assert_eq!(remaining_eta_seconds(3, 0, 0), 105);
        assert_eq!(remaining_eta_seconds(3, 5_000, 2), 8);
        assert_eq!(remaining_eta_seconds(0, 5_000, 2), 0);
    }

    #[test]
    fn mask_and_substitute_never_change_verified_values() {
        let insight = insight();
        let draft = realise_slot("slot", SlotPurpose::Lead, std::slice::from_ref(&insight));
        let masked = mask_slot(&draft, std::slice::from_ref(&insight));
        assert!(!masked.draft.sentences[0].text.contains("120"));
        let restored = substitute_values(masked.draft, &masked.values);
        assert_eq!(restored, draft);
    }

    #[test]
    fn document_slot_schema_enumerates_only_allowed_insights() {
        let schema = output_schema(&["I1".into(), "I2".into()], 3);
        assert_eq!(
            schema.pointer("/properties/sentences/items/properties/insightIds/items/enum"),
            Some(&json!(["I1", "I2"]))
        );
        assert_eq!(
            schema.pointer("/properties/sentences/maxItems"),
            Some(&json!(3))
        );
    }

    #[tokio::test]
    async fn valid_mock_rephrase_passes_the_strict_schema_and_verifier() {
        let (base_url, server) = test_http::server(1, |_, request| {
            let request: Value = serde_json::from_slice(&request.body).unwrap();
            let prompt: Value =
                serde_json::from_str(request["messages"][1]["content"].as_str().unwrap()).unwrap();
            let text = prompt["draft"][0]["text"].as_str().unwrap();
            let insight_id = prompt["insights"][0]["id"].as_str().unwrap();
            let arguments = json!({
                "sentences": [{"text": text, "insightIds": [insight_id]}]
            });
            let body = json!({
                "model": "mock-model",
                "provider": "local-mock",
                "choices": [{
                    "message": {"content": null, "tool_calls": [{
                        "function": {"name": TOOL_NAME, "arguments": arguments.to_string()}
                    }]},
                    "finish_reason": "tool_calls"
                }],
                "usage": {"prompt_tokens": 100, "completion_tokens": 20}
            })
            .to_string();
            FixtureResponse::new(200, body).header("content-type", "application/json")
        })
        .await;
        let database = Database::open_in_memory().unwrap();
        let inference = InferenceManager::ready_for_test(&format!("{base_url}/v1"));
        let insight = insight();
        let draft = realise_slot("slot", SlotPurpose::Lead, std::slice::from_ref(&insight));
        let checkpoint = enrich_slot(
            &database,
            &inference,
            "financial",
            &draft,
            &[insight],
            &[],
            "Thread: fixture. Outline: fixture.",
            &CancellationToken::new(),
        )
        .await;
        assert_eq!(
            checkpoint.origin,
            SlotOrigin::Enriched,
            "{:?}",
            checkpoint.rejection_reasons
        );
        assert_eq!(checkpoint.final_slot, draft);
        assert!(checkpoint.rejection_reasons.is_empty());
        server.finish().await;
    }

    #[tokio::test]
    async fn resume_reuses_completed_slots_keeps_v1_bytes_and_delivers_v2() {
        let database = Database::open_in_memory().unwrap();
        let directory = tempfile::tempdir().unwrap();
        let thread = threads::create(
            &database,
            NewThreadInput {
                title: "Enrichment fixture".into(),
                kind: ThreadKind::Review,
                scope: "company".into(),
                period: None,
            },
        )
        .unwrap();
        let cards = [
            ("E1", "revenue", "FY2023", 1_i64, "100"),
            ("E2", "revenue", "FY2024", 2_i64, "120"),
            ("E3", "cash", "FY2023", 1_i64, "25"),
            ("E4", "cash", "FY2024", 2_i64, "30"),
        ]
        .into_iter()
        .map(|(id, metric, period, ordinal, value)| EvidenceCard {
            id: id.into(),
            kind: EvidenceKind::Fact,
            label: format!("ACME {metric} {period}"),
            summary: format!("{metric} {{V1}}"),
            values: BTreeMap::from([("V1".into(), value.into())]),
            series_key: Some(SeriesKey {
                entity_id: "acme".into(),
                entity_name: "ACME".into(),
                metric: metric.into(),
                period: period.into(),
                period_ordinal: ordinal,
                unit: Some("SAR".into()),
            }),
            citation: None,
            source_kind: SourceKind::Derived,
            as_of: Utc::now(),
            confidence: 1.0,
            used_by: Vec::new(),
        })
        .collect::<Vec<_>>();
        let dataset = SkillDataset {
            columns: Vec::new(),
            rows: Vec::new(),
            provenance: cards,
            gaps: Vec::new(),
            charts: Vec::new(),
            computed_at: Utc::now(),
            methodology: "fixture".into(),
        };
        let source_plan = SkillPlan {
            id: Uuid::new_v4(),
            thread_id: thread.id,
            skill_id: "coverage_report".into(),
            request: "fixture".into(),
            summary: "fixture".into(),
            parameters: json!({}),
            outputs: vec![ArtifactKind::Pdf],
            created_at: Utc::now(),
        };
        let source_document = compose(
            crate::contracts::DocumentTemplateId::DataAppendix,
            crate::documents::compose::default_options(
                crate::contracts::DocumentTemplateId::DataAppendix,
            ),
            CompositionInput {
                title: "ACME",
                title_ar: None,
                dataset: &dataset,
                claims: &[],
                unsupported: &[],
                model: None,
                composition_notes: Vec::new(),
            },
        );
        let source = store::persist(
            &database,
            directory.path(),
            NewArtifact {
                thread_id: thread.id,
                message_id: None,
                skill_id: "coverage_report",
                kind: ArtifactKind::Pdf,
                title: "ACME source",
                dataset: &dataset,
                composed: Some(&source_document),
                parent_artifact_id: None,
                plan: &source_plan,
                bytes: b"%PDF-source",
                thumbnail: None,
            },
        )
        .unwrap();
        let mut options = crate::documents::compose::default_options(
            crate::contracts::DocumentTemplateId::IntegrityReview,
        );
        options.depth = DocumentDepth::Standard;
        let request = super::super::job::DocumentRequest {
            template: crate::contracts::DocumentTemplateId::IntegrityReview,
            scope: DocumentScope::Artifact {
                artifact_id: source.id,
            },
            depth: DocumentDepth::Standard,
            formats: vec![ArtifactKind::Pdf],
            options,
            improve_wording: true,
            target_node_id: None,
        };
        let deterministic = super::super::job::execute_deterministic(
            &database,
            directory.path(),
            &source,
            &request,
        )
        .unwrap();
        assert_eq!(deterministic.job.state, DocumentJobState::Enriching);
        let draft_artifact = deterministic.artifacts.first().unwrap();
        let original_bytes =
            std::fs::read(store::absolute_path(directory.path(), draft_artifact).unwrap()).unwrap();
        let draft_document = store::composition(directory.path(), draft_artifact)
            .unwrap()
            .unwrap();
        let enrichable = draft_document
            .slots
            .iter()
            .filter(|slot| slot.draft.is_some() && !slot.insight_ids.is_empty())
            .collect::<Vec<_>>();
        assert!(enrichable.len() > 1);

        let first = enrichable[0];
        let first_insights = first
            .insight_ids
            .iter()
            .filter_map(|id| {
                draft_document
                    .insights
                    .iter()
                    .find(|insight| &insight.id == id)
            })
            .cloned()
            .collect::<Vec<_>>();
        let fingerprint =
            slot_fingerprint(&draft_document.fingerprint, first, &first_insights).unwrap();
        assert!(matches!(
            job::start_step(
                &database,
                deterministic.job.id,
                &first.id,
                DocumentStepKind::Enrich,
                &fingerprint,
            )
            .unwrap(),
            StepStart::Run(_)
        ));
        let reused_checkpoint = SlotCheckpoint {
            final_slot: first.draft.clone().unwrap(),
            origin: SlotOrigin::Deterministic,
            rejection_reasons: vec!["simulated pre-crash fallback".into()],
        };
        job::finish_step(
            &database,
            deterministic.job.id,
            &first.id,
            DocumentStepKind::Enrich,
            &serde_json::to_value(&reused_checkpoint).unwrap(),
        )
        .unwrap();

        let expected_slots = enrichable.len() - 1;
        let expected_calls = expected_slots * 2;
        let (base_url, server) = test_http::server(expected_calls, |index, request| {
            let request: Value = serde_json::from_slice(&request.body).unwrap();
            let prompt: Value =
                serde_json::from_str(request["messages"][1]["content"].as_str().unwrap()).unwrap();
            let sentences = prompt["draft"]
                .as_array()
                .unwrap()
                .iter()
                .enumerate()
                .map(|(sentence_index, sentence)| {
                    if index % 2 == 0 {
                        return json!({
                            "text": "The metric was 999.",
                            "insightIds": sentence["insightIds"]
                        });
                    }
                    let placeholders = regex::Regex::new(r"\{[A-Za-z][A-Za-z0-9_]*\}")
                        .unwrap()
                        .find_iter(sentence["text"].as_str().unwrap())
                        .map(|value| value.as_str())
                        .collect::<Vec<_>>()
                        .join(" and ");
                    let templates = [
                        "The cited comparison records {values}.",
                        "In the reviewed series, the verified entries are {values}.",
                        "For this metric, the evidence sets out {values}.",
                        "Against the earlier observation, the later record is {values}.",
                        "The source sequence presents {values}.",
                        "In this review, the recorded observations are {values}.",
                        "For the stated periods, the source values are {values}.",
                        "The verified series contains {values}.",
                    ];
                    let text = templates[((index / 2) + sentence_index) % templates.len()]
                        .replace("{values}", &placeholders);
                    json!({
                        "text": text,
                        "insightIds": sentence["insightIds"]
                    })
                })
                .collect::<Vec<_>>();
            let arguments = json!({"sentences": sentences});
            let body = json!({
                "model": "mock-model",
                "provider": "local-mock",
                "choices": [{
                    "message": {"content": null, "tool_calls": [{
                        "function": {"name": TOOL_NAME, "arguments": arguments.to_string()}
                    }]},
                    "finish_reason": "tool_calls"
                }],
                "usage": {"prompt_tokens": 100, "completion_tokens": 20}
            })
            .to_string();
            FixtureResponse::new(200, body).header("content-type", "application/json")
        })
        .await;
        let inference = Arc::new(InferenceManager::ready_for_test(&format!("{base_url}/v1")));
        let result = execute(
            &database,
            directory.path(),
            inference,
            deterministic.job.id,
            &CancellationToken::new(),
            |_| {},
        )
        .await
        .unwrap();
        assert_eq!(result.job.state, DocumentJobState::Completed);
        assert!(result.job.artifact_v2.is_some());
        assert_eq!(result.artifacts.len(), 1);
        assert_eq!(
            std::fs::read(store::absolute_path(directory.path(), draft_artifact).unwrap()).unwrap(),
            original_bytes
        );
        let v2 = store::composition(directory.path(), &result.artifacts[0])
            .unwrap()
            .unwrap();
        assert_eq!(
            v2.slots
                .iter()
                .find(|slot| slot.id == first.id)
                .unwrap()
                .rejection_reasons,
            reused_checkpoint.rejection_reasons
        );
        let enriched_count = v2
            .slots
            .iter()
            .filter(|slot| slot.origin == SlotOrigin::Enriched)
            .count();
        assert!(
            enriched_count * 10 >= expected_slots * 6,
            "{:?}",
            v2.slots
                .iter()
                .filter(|slot| slot.draft.is_some())
                .map(|slot| (&slot.id, slot.origin, &slot.rejection_reasons))
                .collect::<Vec<_>>()
        );
        server.finish().await;
    }
}
