//! Cited answer assembly is deterministic; optional prose has one guarded lane.
use super::{ResearchAnswer, ResearchAnswerDraft, SavedResearchAnswer};
use crate::{
    checks::{
        self,
        engine::CheckRun,
        snapshot::{self, CheckSnapshot},
        suite::Scope,
    },
    contracts::{
        AnswerCell, BlindSpot, ComposedText, IntegritySummary, ProvenanceClass, ResolutionMethod,
        RunFingerprint, Verdict,
    },
    index::database::Database,
    models::store,
    runtime::terminal::{self, TerminalBlock},
};
use chrono::Utc;
use rusqlite::{OptionalExtension, params};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use uuid::Uuid;

pub fn assemble(
    block: &TerminalBlock,
    snapshot: &CheckSnapshot,
    checks: Option<&CheckRun>,
    interpretation: Option<String>,
) -> Result<ResearchAnswer, String> {
    let interpretation = interpretation
        .map(|text| {
            if text.len() > 4096 {
                return Err("Interpretation exceeds the bounded answer size".into());
            }
            ComposedText::new(text).map_err(|e| e.to_string())
        })
        .transpose()?;
    let mut cells = Vec::new();
    if block.output.rows.len() != block.output.row_citations.len() {
        return Err("Answer rows lack aligned citations".into());
    }
    for (index, (row, citations)) in block
        .output
        .rows
        .iter()
        .zip(&block.output.row_citations)
        .enumerate()
    {
        for field in &block.output.columns {
            let Some(value) = row
                .get(field)
                .filter(|value| terminal::is_receiptable_numeric(field, value))
            else {
                continue;
            };
            let provenance = block.output.cell_provenance(row, field);
            if provenance == ProvenanceClass::Composed {
                return Err("Model-composed numeric answer cell is forbidden".into());
            }
            let verdict = match row.get("verdict").map(String::as_str) {
                Some("confirmed") => Verdict::Confirmed,
                Some("contradicted") => Verdict::Contradicted,
                Some("unsupported") => Verdict::Unsupported,
                _ => Verdict::NotChecked,
            };
            cells.push(AnswerCell {
                label: format!(
                    "Row {} · {} · {}",
                    index + 1,
                    row.get("model")
                        .or_else(|| row.get("entity"))
                        .map(String::as_str)
                        .unwrap_or("result"),
                    block.output.column_labels.get(field).unwrap_or(field)
                ),
                value: value.clone(),
                unit: block
                    .output
                    .column_units
                    .get(field)
                    .cloned()
                    .or_else(|| row.get("unit").filter(|u| !u.is_empty()).cloned()),
                scale: if block
                    .output
                    .column_units
                    .get(field)
                    .is_some_and(|u| u == "%")
                {
                    Some(0)
                } else {
                    row.get("scale").and_then(|s| s.parse().ok())
                },
                provenance,
                verdict,
                citations: citations.clone(),
            });
        }
    }
    let mut blind_spots=checks.map(|r|r.outcome.blind_spots.clone()).unwrap_or_else(||vec![BlindSpot{detector:"research".into(),reason:"No completed integrity suite is bound to this answer. Retrieved claims are not verified facts.".into(),affected_entities:snapshot.entities.iter().cloned().collect()}]);
    if let Some(reason) = &block.output.reason {
        blind_spots.push(BlindSpot {
            detector: "terminal".into(),
            reason: reason.clone(),
            affected_entities: snapshot.entities.iter().cloned().collect(),
        });
    }
    let currency_gaps = snapshot
        .currency_reviews
        .iter()
        .filter(|r| crate::models::currency_review::is_blocking(r))
        .collect::<Vec<_>>();
    for review in &currency_gaps {
        blind_spots.push(BlindSpot {
            detector: "currency_reconciliation".into(),
            reason: format!("{} / {}: {}", review.model_id, review.period, review.reason),
            affected_entities: vec![review.entity_id.clone()],
        });
    }
    let disagreement_count = currency_gaps.len() as u32
        + snapshot
            .facts
            .iter()
            .filter(|f| f.method == ResolutionMethod::Unresolved)
            .count() as u32;
    let stale_sources = snapshot
        .sources
        .iter()
        .filter(|source| {
            source.as_of.is_some_and(|as_of| {
                crate::sources::registry::SOURCES
                    .iter()
                    .find(|s| s.id == source.id)
                    .is_some_and(|registered| {
                        (snapshot.as_of - as_of).num_days() > i64::from(registered.max_age_days)
                    })
            })
        })
        .count() as u32;
    let source_ids = snapshot
        .facts
        .iter()
        .flat_map(|f| &f.claims)
        .filter(|claim| block.citations.contains(&claim.citation))
        .map(|c| c.source_id.clone())
        .collect::<BTreeSet<_>>();
    let documents = block
        .citations
        .iter()
        .map(|c| c.document_id.as_str())
        .collect::<BTreeSet<_>>();
    let consulted = if source_ids.is_empty() {
        documents
            .iter()
            .map(|d| format!("document {d}"))
            .collect::<Vec<_>>()
            .join(", ")
    } else {
        source_ids.into_iter().collect::<Vec<_>>().join(", ")
    };
    let operators = block
        .canonical
        .pipeline
        .iter()
        .map(terminal::operator_text)
        .collect::<Vec<_>>()
        .join(" → ");
    let suite = checks
        .map(|r| {
            format!(
                "{} version 1, snapshot {}",
                r.suite_id, r.snapshot_fingerprint
            )
        })
        .unwrap_or_else(|| {
            "none; values remain NotChecked unless a displayed result names its verdict".into()
        });
    let plan = crate::charts::plan::plan(&block.output, &block.manifest.title, None);
    let (chart, chart_reason) = match plan {
        Ok(p) => (p.chart, p.reason),
        Err(error) => {
            blind_spots.push(BlindSpot {
                detector: "chart".into(),
                reason: error.clone(),
                affected_entities: vec![],
            });
            (None, format!("Chart unavailable: {error}"))
        }
    };
    let methodology = format!(
        "Sources consulted: {}. Check suite: {suite}. Transform order: {}. Integrity snapshot as of: {}. Source values are retained exactly; derived percentages use finite Decimal precision. {chart_reason}",
        if consulted.is_empty() {
            "none"
        } else {
            &consulted
        },
        if operators.is_empty() {
            "none"
        } else {
            &operators
        },
        snapshot.as_of.to_rfc3339()
    );
    let methodology = format!(
        "{methodology} Terminal evidence recorded at {}.",
        block.created_at.to_rfc3339()
    );
    let methodology = if let Some(run) = checks {
        let fx = run
            .outcome
            .results
            .iter()
            .filter(|r| r.check_id == "currency_normalization")
            .filter_map(|r| r.observed.as_deref())
            .collect::<Vec<_>>()
            .join(" ");
        if fx.is_empty() {
            methodology
        } else {
            format!("{methodology} {fx}")
        }
    } else {
        methodology
    };
    let integrity = IntegritySummary {
        coverage: checks::engine::coverage(
            checks.map(|r| r.outcome.results.as_slice()).unwrap_or(&[]),
        ),
        disagreements: disagreement_count,
        stale_sources,
        blind_spots,
        oldest_source_as_of: block.citations.iter().map(|c| c.record_as_of).min(),
    };
    let material = serde_json::to_vec(&(
        &block.canonical,
        &cells,
        &block.output,
        &chart,
        &methodology,
        &interpretation,
        &integrity,
    ))
    .map_err(|e| e.to_string())?;
    let fingerprint = RunFingerprint {
        index_snapshot: format!("sha256:{}", hex::encode(Sha256::digest(material))),
        model: None,
        served_provider: None,
        provider_tier: None,
        prompts_version: 1,
        adapters: snapshot
            .facts
            .iter()
            .flat_map(|f| &f.claims)
            .filter(|c| block.citations.contains(&c.citation))
            .map(|c| (c.adapter_id.clone(), c.adapter_version.clone()))
            .collect(),
        backend_as_of: block
            .citations
            .iter()
            .map(|c| c.record_as_of)
            .max()
            .unwrap_or(snapshot.as_of),
    };
    ResearchAnswer::new(ResearchAnswerDraft {
        question: block.canonical.clone(),
        cells,
        table: Some(block.output.clone()),
        chart,
        methodology,
        interpretation,
        integrity,
        fingerprint,
        receipt: None,
    })
}

pub fn build(
    database: &Database,
    evidence: &Database,
    thread_id: Uuid,
    block_id: Uuid,
    interpretation: Option<String>,
    refresh: bool,
) -> Result<SavedResearchAnswer, String> {
    let block =
        terminal::load_persisted_block(database, thread_id, block_id).map_err(|e| e.to_string())?;
    let payload = serde_json::to_vec(&(
        &block.canonical,
        &block.manifest,
        &block.output,
        &block.citations,
    ))
    .map_err(|e| e.to_string())?;
    if block.fingerprint != format!("sha256:{}", hex::encode(Sha256::digest(payload))) {
        return Err("Stored block integrity changed; rerun its command to build an answer".into());
    }
    if !refresh && interpretation.is_none() {
        let existing:Option<String>=database.with_connection(|c|c.query_row("SELECT payload FROM research_answers WHERE thread_id=?1 AND block_id=?2 ORDER BY created_at DESC,rowid DESC LIMIT 1",params![thread_id.to_string(),block_id.to_string()],|r|r.get(0)).optional()).map_err(|e|e.to_string())?;
        if let Some(payload) = existing {
            let record: SavedResearchAnswer =
                serde_json::from_str(&payload).map_err(|e| e.to_string())?;
            verify_record(&record, &block)?;
            return Ok(record);
        }
    }
    let mut snapshot = snapshot::load(
        evidence,
        &Scope {
            portfolio: block.manifest.scope.portfolio.clone(),
            periods: 40,
        },
        Utc::now(),
    )?;
    let explicit_run = block.output.rows.first().and_then(|r| r.get("run_id"));
    let checks: Option<CheckRun> = if let Some(id) = explicit_run {
        evidence
            .with_connection(|c| {
                c.query_row("SELECT outcome FROM check_runs WHERE id=?1", [id], |r| {
                    r.get::<_, String>(0)
                })
                .optional()?
                .map(|payload| serde_json::from_str(&payload).map_err(store::json_error))
                .transpose()
            })
            .map_err(|e| e.to_string())?
    } else {
        crate::checks::engine::latest_before(
            evidence,
            &block.manifest.scope.portfolio,
            block.created_at.timestamp(),
        )?
    };
    if let Some(id) = explicit_run {
        let stored: String = evidence
            .with_connection(|c| {
                c.query_row("SELECT snapshot FROM check_runs WHERE id=?1", [id], |r| {
                    r.get(0)
                })
            })
            .map_err(|e| e.to_string())?;
        snapshot = serde_json::from_str(&stored).map_err(|e| e.to_string())?;
    }
    let answer = assemble(&block, &snapshot, checks.as_ref(), interpretation)?;
    let export_block_reason=block.output.export_block_reason.clone().or_else(||crate::models::export::require_resolved(evidence,&block.manifest.scope.portfolio).err()).or_else(||block.output.rows.iter().any(|row|row.get("resolution").is_some_and(|r|r=="unresolved")).then(||"This answer contains an unresolved historical observation. Resolve it and rerun the command before exporting.".into()));
    let id = Uuid::new_v5(
        &Uuid::NAMESPACE_URL,
        format!(
            "{thread_id}/{block_id}/{}",
            answer.fingerprint.index_snapshot
        )
        .as_bytes(),
    )
    .to_string();
    let record = SavedResearchAnswer {
        id,
        thread_id,
        block_id,
        answer,
        export_block_reason,
        created_at: Utc::now(),
    };
    database.with_connection(|c|c.execute("INSERT OR IGNORE INTO research_answers(id,thread_id,block_id,payload,fingerprint,created_at) VALUES(?1,?2,?3,?4,?5,?6)",params![record.id,thread_id.to_string(),block_id.to_string(),serde_json::to_string(&record).map_err(store::json_error)?,record.answer.fingerprint.index_snapshot,record.created_at.timestamp()]).map(|_|())).map_err(|e|e.to_string())?;
    Ok(record)
}

/// Reopening and exporting use the immutable saved block as well as the
/// answer's own content binding. A structurally valid edited payload is not
/// equivalent to the answer that was originally built.
pub fn verify_record(record: &SavedResearchAnswer, block: &TerminalBlock) -> Result<(), String> {
    let answer = &record.answer;
    if record.block_id != block.id
        || answer.question != block.canonical
        || answer.table.as_ref() != Some(&block.output)
    {
        return Err("Saved research answer does not match its terminal evidence".into());
    }
    let material = serde_json::to_vec(&(
        &answer.question,
        &answer.cells,
        &block.output,
        &answer.chart,
        &answer.methodology,
        &answer.interpretation,
        &answer.integrity,
    ))
    .map_err(|e| e.to_string())?;
    let hash = format!("sha256:{}", hex::encode(Sha256::digest(material)));
    if answer.fingerprint.index_snapshot != hash {
        return Err(
            "Saved research answer content changed; rebuild it from the original command".into(),
        );
    }
    let expected = Uuid::new_v5(
        &Uuid::NAMESPACE_URL,
        format!("{}/{}/{}", record.thread_id, record.block_id, hash).as_bytes(),
    )
    .to_string();
    if record.id != expected {
        return Err("Saved research answer identity changed".into());
    }
    Ok(())
}

pub fn receipt_entries(answer: &ResearchAnswer) -> Vec<crate::runtime::receipt::ReceiptEntry> {
    answer
        .cells
        .iter()
        .enumerate()
        .map(|(index, cell)| crate::runtime::receipt::ReceiptEntry {
            slot: format!("{}:cell:{index}", answer.fingerprint.index_snapshot),
            value: cell.value.clone(),
            provenance: cell.provenance,
            computed_from: if cell.provenance == ProvenanceClass::Derived {
                std::iter::once(format!("snapshot:{}", answer.fingerprint.index_snapshot))
                    .chain(
                        cell.citations
                            .iter()
                            .map(crate::runtime::receipt::source_reference),
                    )
                    .collect()
            } else {
                vec![]
            },
            sources: cell
                .citations
                .iter()
                .map(|citation| crate::runtime::receipt::ReceiptSource {
                    document_id: citation.document_id.clone(),
                    backend_record_id: citation.backend_record_id.clone(),
                    page: citation.page,
                    bbox: citation.bbox.clone(),
                    record_as_of: citation.record_as_of,
                })
                .collect(),
            verdict: cell.verdict,
            not_checked_reason: None,
        })
        .collect()
}
