use std::collections::BTreeSet;
use std::str::FromStr;

use chrono::{TimeZone, Utc};
use rusqlite::{OptionalExtension, params};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use ts_rs::TS;
use uuid::Uuid;

use crate::{
    contracts::{BBox, BlindSpot, Citation, Finding},
    graph::{
        Entity, EntityKind, ExtractionMethod, PortfolioGraph, RelationshipEdge, RelationshipKind,
    },
    index::database::{Database, DatabaseError},
};

use super::{
    detectors::{
        CircularRevenueDetector, CircularRevenueParams, ContagionDetector, ContagionParams,
        CounterpartyConcentrationDetector, CounterpartyConcentrationParams, Detector,
        DetectorResult,
    },
    financial_detectors::{
        EarningsQualityDetector, EarningsQualityParams, FinancialFact, FinancialMetric,
        ReceivablesVsRevenueDetector, ReceivablesVsRevenueParams,
    },
    findings::{self, FindingStoreError},
    narration::{self, NarrationError, NarrationOutcome},
    run::{self, PersistedRun, RunError, RunStepKind},
    run_integrity,
};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DetectionSummary {
    pub finding_count: u32,
    pub blind_spots: Vec<BlindSpot>,
    pub llm_requests: u32,
    pub cache_hits: u32,
    pub detectors_executed: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ReviewSummary {
    pub finding_count: u32,
    pub blind_spot_count: u32,
    pub local_llm_available: bool,
    pub ready_for_review: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum SurveillanceError {
    #[error(transparent)]
    Database(#[from] DatabaseError),
    #[error(transparent)]
    Run(#[from] RunError),
    #[error(transparent)]
    Findings(#[from] FindingStoreError),
    #[error(transparent)]
    Narration(#[from] NarrationError),
    #[error("stored surveillance data is invalid: {0}")]
    StoredData(String),
    #[error("graph data is invalid: {0}")]
    InvalidGraph(String),
    #[error("surveillance self-check failed: {0}")]
    SelfCheck(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DetectionOutput {
    findings: Vec<Finding>,
    blind_spots: Vec<BlindSpot>,
    llm_requests: u32,
    #[serde(default)]
    cache_hits: u32,
    #[serde(default)]
    detectors_executed: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    detectors_checked: Vec<String>,
    #[serde(default)]
    period: Option<String>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    detector_versions: std::collections::BTreeMap<String, u32>,
}

pub fn run_to_review(database: &Database, run_id: Uuid) -> Result<PersistedRun, SurveillanceError> {
    let (detection, ranked) = run_to_rank(database, run_id)?;
    let narration = NarrationOutcome {
        available: false,
        calls_attempted: 0,
        interpretations_added: 0,
        message: "Deterministic report remains complete; optional interpretation is unavailable."
            .into(),
    };
    complete_narration_step(database, run_id, &narration)?;
    finish_to_review(database, run_id, detection, ranked, narration.available)
}

pub async fn run_to_review_with_inference(
    database: &Database,
    inference: &crate::llm::preflight::InferenceManager,
    run_id: Uuid,
    cancellation: &tokio_util::sync::CancellationToken,
) -> Result<PersistedRun, SurveillanceError> {
    let (detection, mut ranked) = run_to_rank(database, run_id)?;
    let record = run::get(database, run_id)?.ok_or(RunError::NotFound)?;
    if let Some(value) = run_integrity::completed(&record, RunStepKind::Narrate) {
        let outcome: NarrationOutcome = serde_json::from_value(value.clone())
            .map_err(|e| SurveillanceError::StoredData(e.to_string()))?;
        return finish_to_review(database, run_id, detection, ranked, outcome.available);
    }
    let narrate_step = require_next(database, run_id, RunStepKind::Narrate)?;
    run::start_step(database, narrate_step.id)?;
    let narration =
        match narration::narrate(database, inference, run_id, &mut ranked, cancellation).await {
            Ok(outcome) => outcome,
            Err(error) => {
                let _ = run::fail_step(database, narrate_step.id, &error.to_string());
                return Err(error.into());
            }
        };
    run::complete_step(
        database,
        narrate_step.id,
        &serde_json::to_value(&narration)
            .map_err(|e| SurveillanceError::StoredData(e.to_string()))?,
    )?;
    finish_to_review(database, run_id, detection, ranked, narration.available)
}

fn run_to_rank(
    database: &Database,
    run_id: Uuid,
) -> Result<(DetectionOutput, Vec<Finding>), SurveillanceError> {
    let run_record = run::get(database, run_id)?.ok_or(RunError::NotFound)?;
    let period = load_period(database, run_record.thread_id)?;

    run_integrity::prepare(database, run_id)?;
    let mut detection: DetectionOutput =
        run_integrity::phase(database, run_id, RunStepKind::Detect, || {
            let record = run::get(database, run_id)
                .map_err(|e| e.to_string())?
                .ok_or("Run missing")?;
            if let Some(value) = run_integrity::completed(&record, RunStepKind::Reconcile) {
                let snapshot: run_integrity::ReconcileOutput =
                    serde_json::from_value(value.clone()).map_err(|e| e.to_string())?;
                let mut output = detect_inputs(
                    database,
                    &snapshot.graph,
                    &snapshot.facts,
                    snapshot.period.as_deref(),
                )
                .map_err(|e| e.to_string())?;
                output.findings.retain(|f| {
                    f.entities
                        .iter()
                        .any(|e| snapshot.checks.entities.contains(e))
                });
                Ok(output)
            } else {
                detect(database, period.as_deref()).map_err(|e| e.to_string())
            }
        })?;
    if let Some(checked) = run_integrity::check(database, run_id)? {
        detection.findings.extend(checked.outcome.findings);
        detection.blind_spots.extend(checked.outcome.blind_spots);
    }
    let current = run::get(database, run_id)?.ok_or(RunError::NotFound)?;
    detection
        .blind_spots
        .extend(run_integrity::sync_blind_spots(&current));
    let _: serde_json::Value = run_integrity::phase(database, run_id, RunStepKind::Rank, || {
        let ranked = findings::persist_for_run(database, run_id, detection.findings.clone())
            .map_err(|e| e.to_string())?;
        Ok(serde_json::json!({
            "findingCount": ranked.len(),
            "orderedFingerprints": ranked.iter().map(|finding| &finding.fingerprint).collect::<Vec<_>>(),
        }))
    })?;
    let ranked = findings::list_for_run(database, run_id)?;

    Ok((detection, ranked))
}

fn complete_narration_step(
    database: &Database,
    run_id: Uuid,
    outcome: &NarrationOutcome,
) -> Result<(), SurveillanceError> {
    let _: NarrationOutcome = run_integrity::phase(database, run_id, RunStepKind::Narrate, || {
        Ok(outcome.clone())
    })?;
    Ok(())
}

fn finish_to_review(
    database: &Database,
    run_id: Uuid,
    detection: DetectionOutput,
    ranked: Vec<Finding>,
    local_llm_available: bool,
) -> Result<PersistedRun, SurveillanceError> {
    let _: serde_json::Value =
        run_integrity::phase(database, run_id, RunStepKind::SelfCheck, || {
            self_check(&ranked).map_err(|e| e.to_string())?;
            Ok(serde_json::json!({
                "checkedFindings": ranked.len(), "numericModelSpans": 0, "missingCitations": 0,
            }))
        })?;
    let _: ReviewSummary = run_integrity::phase(database, run_id, RunStepKind::Review, || {
        Ok(ReviewSummary {
            finding_count: ranked.len().try_into().unwrap_or(u32::MAX),
            blind_spot_count: detection.blind_spots.len().try_into().unwrap_or(u32::MAX),
            local_llm_available,
            ready_for_review: true,
        })
    })?;

    run::get(database, run_id)?.ok_or_else(|| RunError::NotFound.into())
}

pub fn summary(run: &PersistedRun) -> Option<DetectionSummary> {
    let output = run
        .steps
        .iter()
        .find(|step| step.kind == RunStepKind::Detect)?
        .output
        .as_ref()?;
    let mut parsed: DetectionOutput = serde_json::from_value(output.clone()).ok()?;
    if let Some(checked) = run_integrity::saved_check(run).ok().flatten() {
        parsed.findings.extend(checked.outcome.findings);
        parsed.blind_spots.extend(checked.outcome.blind_spots);
    }
    parsed
        .blind_spots
        .extend(run_integrity::sync_blind_spots(run));
    Some(DetectionSummary {
        finding_count: parsed.findings.len().try_into().unwrap_or(u32::MAX),
        blind_spots: parsed.blind_spots,
        llm_requests: parsed.llm_requests,
        cache_hits: parsed.cache_hits,
        detectors_executed: parsed.detectors_executed,
    })
}

fn detect(database: &Database, period: Option<&str>) -> Result<DetectionOutput, SurveillanceError> {
    let graph = load_graph(database)?;
    let facts = load_financial_facts(database)?;
    detect_inputs(database, &graph, &facts, period)
}

/// A rehearsal consumes saved inputs, never promotes findings, sends
/// notifications or starts a new surveillance run.
pub(crate) fn preview(
    database: &Database,
    snapshot: &run_integrity::ReconcileOutput,
) -> Result<(Vec<Finding>, Vec<BlindSpot>), SurveillanceError> {
    let mut detection = detect_inputs(
        database,
        &snapshot.graph,
        &snapshot.facts,
        snapshot.period.as_deref(),
    )?;
    detection.findings.retain(|finding| {
        finding
            .entities
            .iter()
            .any(|id| snapshot.checks.entities.contains(id))
    });
    Ok((detection.findings, detection.blind_spots))
}

pub(crate) fn rehearsal_inputs(
    database: &Database,
    scope: &crate::checks::suite::Scope,
) -> Result<run_integrity::ReconcileOutput, String> {
    let checks = crate::checks::snapshot::load(database, scope, chrono::Utc::now())?;
    let graph = load_graph(database).map_err(|e| e.to_string())?;
    let facts = load_financial_facts(database)
        .map_err(|e| e.to_string())?
        .into_iter()
        .filter(|f| checks.entities.contains(&f.entity_id))
        .collect();
    Ok(run_integrity::ReconcileOutput {
        checks,
        graph,
        facts,
        period: None,
        export_block_reason: None,
    })
}

fn detect_inputs(
    database: &Database,
    graph: &PortfolioGraph,
    facts: &[FinancialFact],
    period: Option<&str>,
) -> Result<DetectionOutput, SurveillanceError> {
    let graph_fingerprint = value_fingerprint(&graph)?;
    let facts_fingerprint = value_fingerprint(&facts)?;
    let circular_params = CircularRevenueParams {
        period: period.map(str::to_owned),
        minimum_total: Decimal::ZERO,
        maximum_entities: 8,
        corroborated_fingerprints: BTreeSet::new(),
    };
    let contagion_params = ContagionParams {
        period: period.map(str::to_owned),
        minimum_exposure: Decimal::ZERO,
    };
    let concentration_params = CounterpartyConcentrationParams {
        period: period.map(str::to_owned),
        threshold: Decimal::from_str("0.4").expect("static threshold is exact"),
    };
    let earnings_params = EarningsQualityParams {
        minimum_consecutive_periods: 3,
        minimum_divergence_ratio: Decimal::from_str("0.25").expect("static threshold is exact"),
    };
    let receivables_params = ReceivablesVsRevenueParams {
        minimum_growth_gap: Decimal::from_str("0.2").expect("static threshold is exact"),
    };

    let circular_input = detector_input_fingerprint(
        CircularRevenueDetector.id(),
        &graph_fingerprint,
        &serde_json::json!({
            "period": &circular_params.period,
            "minimumTotal": circular_params.minimum_total.to_string(),
            "methodVersion": super::detectors::VERSION,
            "maximumEntities": circular_params.maximum_entities,
            "corroboratedFingerprints": &circular_params.corroborated_fingerprints,
        }),
    )?;
    let contagion_input = detector_input_fingerprint(
        ContagionDetector.id(),
        &graph_fingerprint,
        &serde_json::json!({
            "period": &contagion_params.period,
            "minimumExposure": contagion_params.minimum_exposure.to_string(),
            "methodVersion": super::detectors::VERSION,
        }),
    )?;
    let concentration_input = detector_input_fingerprint(
        CounterpartyConcentrationDetector.id(),
        &graph_fingerprint,
        &serde_json::json!({
            "period": &concentration_params.period,
            "threshold": concentration_params.threshold.to_string(),
            "methodVersion": super::detectors::VERSION,
        }),
    )?;
    let earnings_input = detector_input_fingerprint(
        EarningsQualityDetector::ID,
        &facts_fingerprint,
        &serde_json::json!({
            "minimumConsecutivePeriods": earnings_params.minimum_consecutive_periods,
            "minimumDivergenceRatio": earnings_params.minimum_divergence_ratio.to_string(),
            "methodVersion": super::financial_detectors::VERSION,
        }),
    )?;
    let receivables_input = detector_input_fingerprint(
        ReceivablesVsRevenueDetector::ID,
        &facts_fingerprint,
        &serde_json::json!({
            "minimumGrowthGap": receivables_params.minimum_growth_gap.to_string(),
            "methodVersion": super::financial_detectors::VERSION,
        }),
    )?;

    let cached = vec![
        cached_detector(
            database,
            CircularRevenueDetector.id(),
            &circular_input,
            || CircularRevenueDetector.run(&graph, &circular_params),
        )?,
        cached_detector(database, ContagionDetector.id(), &contagion_input, || {
            ContagionDetector.run(&graph, &contagion_params)
        })?,
        cached_detector(
            database,
            CounterpartyConcentrationDetector.id(),
            &concentration_input,
            || CounterpartyConcentrationDetector.run(&graph, &concentration_params),
        )?,
        cached_detector(
            database,
            EarningsQualityDetector::ID,
            &earnings_input,
            || EarningsQualityDetector.run(&facts, &earnings_params),
        )?,
        cached_detector(
            database,
            ReceivablesVsRevenueDetector::ID,
            &receivables_input,
            || ReceivablesVsRevenueDetector.run(&facts, &receivables_params),
        )?,
    ];
    let cache_hits = cached.iter().filter(|(_, hit)| *hit).count() as u32;
    let detectors_executed = cached.len() as u32 - cache_hits;
    let mut results: Vec<DetectorResult> = cached.into_iter().map(|(result, _)| result).collect();
    let mut findings = Vec::new();
    let mut blind_spots = Vec::new();
    for DetectorResult {
        findings: detector_findings,
        blind_spots: detector_blind_spots,
    } in results.drain(..)
    {
        findings.extend(detector_findings);
        blind_spots.extend(detector_blind_spots);
    }
    findings.sort_by(|left, right| {
        left.detector
            .cmp(&right.detector)
            .then_with(|| left.fingerprint.cmp(&right.fingerprint))
    });
    blind_spots.sort_by(|left, right| {
        left.detector
            .cmp(&right.detector)
            .then_with(|| left.reason.cmp(&right.reason))
            .then_with(|| left.affected_entities.cmp(&right.affected_entities))
    });
    Ok(DetectionOutput {
        detector_versions: std::collections::BTreeMap::from([
            (
                CircularRevenueDetector.id().into(),
                super::detectors::VERSION,
            ),
            (ContagionDetector.id().into(), super::detectors::VERSION),
            (
                CounterpartyConcentrationDetector.id().into(),
                super::detectors::VERSION,
            ),
            (
                EarningsQualityDetector::ID.into(),
                super::financial_detectors::VERSION,
            ),
            (
                ReceivablesVsRevenueDetector::ID.into(),
                super::financial_detectors::VERSION,
            ),
        ]),
        period: period.map(str::to_owned),
        findings,
        blind_spots,
        // Detection has no LLM client in its dependency graph by design.
        llm_requests: 0,
        cache_hits,
        detectors_executed,
        detectors_checked: vec![
            CircularRevenueDetector.id(),
            ContagionDetector.id(),
            CounterpartyConcentrationDetector.id(),
            EarningsQualityDetector::ID,
            ReceivablesVsRevenueDetector::ID,
        ]
        .into_iter()
        .map(str::to_owned)
        .collect(),
    })
}

fn value_fingerprint(value: &impl Serialize) -> Result<String, SurveillanceError> {
    let bytes = serde_json::to_vec(value)
        .map_err(|error| SurveillanceError::StoredData(error.to_string()))?;
    Ok(format!("sha256:{}", hex::encode(Sha256::digest(bytes))))
}

fn detector_input_fingerprint(
    detector_id: &str,
    data_fingerprint: &str,
    params: &serde_json::Value,
) -> Result<String, SurveillanceError> {
    value_fingerprint(&serde_json::json!({
        "detector": detector_id,
        "data": data_fingerprint,
        "params": params,
        "cacheSchemaVersion": 1,
    }))
}

fn cached_detector(
    database: &Database,
    detector_id: &str,
    input_fingerprint: &str,
    execute: impl FnOnce() -> DetectorResult,
) -> Result<(DetectorResult, bool), SurveillanceError> {
    let cache_key = format!("detector:{detector_id}:{input_fingerprint}");
    let payload = database.with_connection(|connection| {
        connection
            .query_row(
                "SELECT payload FROM derived_cache
                 WHERE cache_key = ?1 AND kind = 'detector_result'
                   AND input_fingerprint = ?2 AND app_schema_version = 5",
                params![cache_key, input_fingerprint],
                |row| row.get::<_, String>(0),
            )
            .optional()
    })?;
    if let Some(payload) = payload {
        let result: DetectorResult = serde_json::from_str(&payload)
            .map_err(|error| SurveillanceError::StoredData(error.to_string()))?;
        database.with_connection(|connection| {
            connection.execute(
                "UPDATE derived_cache SET last_accessed_at = ?2 WHERE cache_key = ?1",
                params![cache_key, Utc::now().timestamp()],
            )?;
            Ok(())
        })?;
        return Ok((result, true));
    }

    let result = execute();
    let payload = serde_json::to_string(&result)
        .map_err(|error| SurveillanceError::StoredData(error.to_string()))?;
    let now = Utc::now().timestamp();
    database.with_connection(|connection| {
        connection.execute(
            "INSERT INTO derived_cache (
                cache_key, kind, input_fingerprint, payload, created_at,
                last_accessed_at, app_schema_version
             ) VALUES (?1, 'detector_result', ?2, ?3, ?4, ?4, 5)
             ON CONFLICT(cache_key) DO UPDATE SET
                payload = excluded.payload,
                last_accessed_at = excluded.last_accessed_at,
                app_schema_version = excluded.app_schema_version",
            params![cache_key, input_fingerprint, payload, now],
        )?;
        Ok(())
    })?;
    Ok((result, false))
}

fn self_check(findings: &[Finding]) -> Result<(), SurveillanceError> {
    const FORBIDDEN: [&str; 3] = ["fraud", "manipulation", "suspicious"];
    for finding in findings {
        let language = format!(
            "{} {} {}",
            finding.headline,
            finding.rule,
            finding.why_benign.join(" ")
        )
        .to_lowercase();
        if let Some(term) = FORBIDDEN.iter().find(|term| language.contains(**term)) {
            return Err(SurveillanceError::SelfCheck(format!(
                "detector {} emitted prohibited term {term}",
                finding.detector
            )));
        }
        for row in finding.evidence.rows() {
            if row.citation.document_id.trim().is_empty()
                || row.citation.backend_record_id.trim().is_empty()
            {
                return Err(SurveillanceError::SelfCheck(format!(
                    "finding {} has an incomplete row citation",
                    finding.fingerprint
                )));
            }
        }
    }
    Ok(())
}

fn require_next(
    database: &Database,
    run_id: Uuid,
    expected: RunStepKind,
) -> Result<run::PersistedRunStep, SurveillanceError> {
    let step = run::next_runnable(database, run_id)?.ok_or(RunError::NotFound)?;
    if step.kind != expected {
        return Err(SurveillanceError::StoredData(format!(
            "expected {expected:?} but next runnable step was {:?}",
            step.kind
        )));
    }
    Ok(step)
}

pub(super) fn load_period(
    database: &Database,
    thread_id: Option<Uuid>,
) -> Result<Option<String>, SurveillanceError> {
    let Some(thread_id) = thread_id else {
        return Ok(None);
    };
    database
        .with_connection(|connection| {
            connection.query_row(
                "SELECT period FROM threads WHERE id = ?1",
                params![thread_id.to_string()],
                |row| row.get(0),
            )
        })
        .map_err(Into::into)
}

pub(super) fn load_graph(database: &Database) -> Result<PortfolioGraph, SurveillanceError> {
    let mut graph = PortfolioGraph::default();
    let entities = database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT id, kind, canonical_name, aliases, external_ids, in_portfolio
             FROM entities ORDER BY id COLLATE BINARY",
        )?;
        statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, i64>(5)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()
    })?;
    for (id, kind, canonical_name, aliases, external_ids, in_portfolio) in entities {
        graph.add_entity(Entity {
            id,
            kind: parse_entity_kind(&kind)?,
            canonical_name,
            aliases: serde_json::from_str(&aliases)
                .map_err(|error| SurveillanceError::StoredData(error.to_string()))?,
            external_ids: serde_json::from_str(&external_ids)
                .map_err(|error| SurveillanceError::StoredData(error.to_string()))?,
            in_portfolio: in_portfolio == 1,
        });
    }
    let edges = database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT edge.id, edge.src, edge.dst, edge.kind, edge.period, edge.value, edge.unit, edge.scale, edge.confidence,
                    edge.extraction_method, edge.verbatim, edge.citation_record_id, edge.source_document_id,
                    edge.source_page, edge.source_bbox, edge.citation_as_of,
                    COALESCE(source.id || ': ' || source.last_error,
                        CASE WHEN adapter.status<>'ok' THEN edge.adapter_id || ': ' || adapter.status END)
             FROM edges_cited edge
             LEFT JOIN adapter_contracts adapter ON adapter.adapter_id=edge.adapter_id AND adapter.version=edge.adapter_version
             LEFT JOIN sources source ON source.id=edge.adapter_id
             ORDER BY edge.kind COLLATE BINARY, edge.src COLLATE BINARY, edge.dst COLLATE BINARY, edge.id",
        )?;
        statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, Option<String>>(4)?,
                    row.get::<_, Option<String>>(5)?,
                    row.get::<_, Option<String>>(6)?,
                    row.get::<_, Option<i32>>(7)?,
                    row.get::<_, f32>(8)?,
                    row.get::<_, String>(9)?,
                    row.get::<_, Option<String>>(10)?,
                    row.get::<_, String>(11)?,
                    row.get::<_, String>(12)?,
                    row.get::<_, u32>(13)?,
                    row.get::<_, String>(14)?,
                    row.get::<_, i64>(15)?,
                    row.get::<_, Option<String>>(16)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()
    })?;
    for (
        id,
        src,
        dst,
        kind,
        period,
        value,
        unit,
        scale,
        confidence,
        extraction_method,
        verbatim,
        backend_record_id,
        source_document_id,
        source_page,
        source_bbox,
        citation_as_of,
        unavailable_reason,
    ) in edges
    {
        let record_as_of = Utc
            .timestamp_opt(citation_as_of, 0)
            .single()
            .ok_or_else(|| {
                SurveillanceError::StoredData("edge citation_as_of was invalid".into())
            })?;
        graph
            .add_edge(RelationshipEdge {
                unavailable_reason,
                id: id.to_string(),
                src,
                dst,
                kind: parse_relationship_kind(&kind)?,
                period,
                value,
                unit,
                scale,
                confidence,
                extraction_method: parse_extraction_method(&extraction_method)?,
                verbatim,
                citation: Citation {
                    document_id: source_document_id,
                    backend_record_id,
                    page: source_page,
                    bbox: serde_json::from_str::<BBox>(&source_bbox)
                        .map_err(|error| SurveillanceError::StoredData(error.to_string()))?,
                    record_as_of,
                },
            })
            .map_err(|error| SurveillanceError::InvalidGraph(error.to_string()))?;
    }
    Ok(graph)
}

pub(super) fn load_financial_facts(
    database: &Database,
) -> Result<Vec<FinancialFact>, SurveillanceError> {
    let rows = database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT fact.id, fact.company_id, fact.metric, fact.period, fact.value,
                    fact.unit, fact.scale, fact.backend_record_id, fact.source_document_id,
                    fact.source_page, fact.source_bbox, fact.record_as_of, fact.provenance,
                    COALESCE(canonical.currency,fact.unit),COALESCE(canonical.basis,'consolidated'),
                    json_extract(canonical.extra_json,'$.start'),json_extract(canonical.extra_json,'$.end'),
                    COALESCE(json_extract(canonical.extra_json,'$.segment_id'),json_extract(canonical.extra_json,'$.segment')),
                    COALESCE(source.id || ': ' || source.last_error,CASE WHEN adapter.status<>'ok' THEN fact.adapter_id || ': ' || adapter.status END)
             FROM facts_compat fact
             JOIN entities entity ON entity.id = fact.company_id
             LEFT JOIN fact_claims canonical ON canonical.id=fact.id
             LEFT JOIN sources source ON source.id=canonical.source_id
             LEFT JOIN adapter_contracts adapter ON adapter.adapter_id=fact.adapter_id AND adapter.version=fact.adapter_version
             WHERE entity.in_portfolio = 1
             ORDER BY fact.company_id COLLATE BINARY, fact.period COLLATE BINARY,
                      fact.metric COLLATE BINARY, fact.id",
        )?;
        statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, Option<String>>(5)?,
                    row.get::<_, Option<i32>>(6)?,
                    row.get::<_, String>(7)?,
                    row.get::<_, String>(8)?,
                    row.get::<_, u32>(9)?,
                    row.get::<_, String>(10)?,
                    row.get::<_, i64>(11)?,
                    row.get::<_, String>(12)?,
                    row.get::<_, Option<String>>(13)?,
                    row.get::<_, String>(14)?,
                    row.get::<_, Option<String>>(15)?,
                    row.get::<_, Option<String>>(16)?,
                    row.get::<_, Option<String>>(17)?,
                    row.get::<_, Option<String>>(18)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()
    })?;
    let mut facts = Vec::new();
    for (
        id,
        entity_id,
        metric,
        period,
        value,
        unit,
        scale,
        backend_record_id,
        source_document_id,
        source_page,
        source_bbox,
        record_as_of,
        provenance,
        currency,
        basis,
        period_start,
        period_end,
        segment,
        unavailable_reason,
    ) in rows
    {
        let Some(metric) = parse_financial_metric(&metric) else {
            continue;
        };
        facts.push(FinancialFact {
            id: id.to_string(),
            entity_id,
            metric,
            period_ordinal: period_ordinal(&period),
            period,
            value,
            unit,
            scale,
            currency,
            // Legacy facts use the same consolidated default as migration 0014.
            // Canonical claims always retain their stored explicit basis.
            basis: Some(
                serde_json::from_value(serde_json::Value::String(basis))
                    .map_err(|e| SurveillanceError::StoredData(e.to_string()))?,
            ),
            period_start,
            period_end,
            segment,
            unavailable_reason,
            provenance: match provenance.as_str() {
                "sourced" => crate::contracts::ProvenanceClass::Sourced,
                "analyst" => crate::contracts::ProvenanceClass::Analyst,
                _ => {
                    return Err(SurveillanceError::StoredData(format!(
                        "unknown fact provenance {provenance}"
                    )));
                }
            },
            citation: Citation {
                document_id: source_document_id,
                backend_record_id,
                page: source_page,
                bbox: serde_json::from_str::<BBox>(&source_bbox)
                    .map_err(|error| SurveillanceError::StoredData(error.to_string()))?,
                record_as_of: Utc.timestamp_opt(record_as_of, 0).single().ok_or_else(|| {
                    SurveillanceError::StoredData("fact record_as_of was invalid".into())
                })?,
            },
        });
    }
    Ok(facts)
}

fn parse_entity_kind(value: &str) -> Result<EntityKind, SurveillanceError> {
    match value {
        "company" => Ok(EntityKind::Company),
        "person" => Ok(EntityKind::Person),
        "sector" => Ok(EntityKind::Sector),
        _ => Err(SurveillanceError::StoredData(format!(
            "unknown entity kind {value}"
        ))),
    }
}

fn parse_relationship_kind(value: &str) -> Result<RelationshipKind, SurveillanceError> {
    match value {
        "revenue_from" => Ok(RelationshipKind::RevenueFrom),
        "receivable_from" => Ok(RelationshipKind::ReceivableFrom),
        "payable_to" => Ok(RelationshipKind::PayableTo),
        "counterparty_in" => Ok(RelationshipKind::CounterpartyIn),
        "owns" => Ok(RelationshipKind::Owns),
        "director_of" => Ok(RelationshipKind::DirectorOf),
        "guarantees" => Ok(RelationshipKind::Guarantees),
        "entity.parent" => Ok(RelationshipKind::DirectAccountingParent),
        "entity.ultimate_parent" => Ok(RelationshipKind::UltimateAccountingParent),
        _ => Err(SurveillanceError::StoredData(format!(
            "unknown relationship kind {value}"
        ))),
    }
}

fn parse_extraction_method(value: &str) -> Result<ExtractionMethod, SurveillanceError> {
    match value {
        "deterministic" => Ok(ExtractionMethod::Deterministic),
        "model_extracted" => Ok(ExtractionMethod::ModelExtracted),
        "analyst_confirmed" => Ok(ExtractionMethod::AnalystConfirmed),
        _ => Err(SurveillanceError::StoredData(format!(
            "unknown extraction method {value}"
        ))),
    }
}

fn parse_financial_metric(value: &str) -> Option<FinancialMetric> {
    FinancialMetric::from_model_id(crate::models::registry::resolve_alias(value)?.id)
}

pub(crate) fn period_ordinal(period: &str) -> i64 {
    let characters = period.as_bytes();
    let year = characters
        .windows(4)
        .find(|window| window.iter().all(u8::is_ascii_digit))
        .and_then(|window| std::str::from_utf8(window).ok())
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    let quarter = characters
        .windows(2)
        .find_map(|window| {
            if window[0].eq_ignore_ascii_case(&b'Q') && (b'1'..=b'4').contains(&window[1]) {
                Some(i64::from(window[1] - b'0'))
            } else {
                None
            }
        })
        .unwrap_or(0);
    year * 10 + quarter
}

#[cfg(test)]
mod tests {
    use crate::{
        contracts::{NewThreadInput, ThreadKind},
        runtime::{preflight, threads},
    };

    use super::*;

    #[test]
    fn period_sorting_finds_the_year_independent_of_label_order() {
        assert_eq!(period_ordinal("Q3 2025"), 20_253);
        assert_eq!(period_ordinal("2025 Q3"), 20_253);
        assert_eq!(period_ordinal("FY2025"), 20_250);
        assert_eq!(period_ordinal("q1-2026"), 20_261);
    }

    #[test]
    fn complete_deterministic_run_reaches_review_without_llm() {
        let database = Database::open_in_memory().unwrap();
        let thread = threads::create(
            &database,
            NewThreadInput {
                title: "Cycle".into(),
                kind: ThreadKind::Surveillance,
                scope: "Northern".into(),
                period: Some("FY2025".into()),
            },
        )
        .unwrap();
        seed_cycle(&database);
        let run = preflight::run_for_thread(&database, thread.id).unwrap();
        let reviewed = run_to_review(&database, run.id).unwrap();
        let detection = summary(&reviewed).unwrap();
        assert_eq!(detection.llm_requests, 0);
        let persisted = findings::list_for_run(&database, run.id).unwrap();
        assert!(
            persisted
                .iter()
                .any(|finding| finding.detector == "circular_revenue")
        );
        for finding in &persisted {
            for row in finding.evidence.rows() {
                assert!(!row.citation.document_id.is_empty());
                assert!(!row.citation.backend_record_id.is_empty());
            }
        }
        for kind in [
            RunStepKind::Sync,
            RunStepKind::Reconcile,
            RunStepKind::Check,
            RunStepKind::Detect,
            RunStepKind::Rank,
            RunStepKind::Narrate,
            RunStepKind::SelfCheck,
            RunStepKind::Review,
        ] {
            assert_eq!(
                reviewed
                    .steps
                    .iter()
                    .find(|step| step.kind == kind)
                    .unwrap()
                    .status,
                run::StepStatus::Completed
            );
        }
        assert_eq!(
            reviewed
                .steps
                .iter()
                .find(|step| step.kind == RunStepKind::Export)
                .unwrap()
                .status,
            run::StepStatus::Queued
        );
    }

    #[test]
    fn pinned_replay_reproduces_findings_byte_identically() {
        let database = Database::open_in_memory().unwrap();
        let thread = threads::create(
            &database,
            NewThreadInput {
                title: "Pinned cycle".into(),
                kind: ThreadKind::Surveillance,
                scope: "Northern".into(),
                period: Some("FY2025".into()),
            },
        )
        .unwrap();
        seed_cycle(&database);
        let measured = preflight::run_for_thread(&database, thread.id).unwrap();
        let reviewed = run_to_review(&database, measured.id).unwrap();
        let original = findings::list_for_run(&database, reviewed.id).unwrap();
        let original_bytes = serde_json::to_vec(&original).unwrap();

        let replayed = run::replay_pinned(&database, reviewed.id).unwrap();
        let replayed_findings = findings::list_for_run(&database, replayed.id).unwrap();
        assert_eq!(
            serde_json::to_vec(&replayed_findings).unwrap(),
            original_bytes
        );
        assert_eq!(replayed.fingerprint, reviewed.fingerprint);
        assert_eq!(replayed.coverage, reviewed.coverage);
        assert_eq!(
            replayed.steps.last().unwrap().status,
            run::StepStatus::Queued
        );
    }

    #[test]
    fn detector_cache_invalidates_graph_and_fact_families_independently() {
        let database = Database::open_in_memory().unwrap();
        seed_cycle(&database);

        let initial = detect(&database, Some("FY2025")).unwrap();
        assert_eq!(initial.cache_hits, 0);
        assert_eq!(initial.detectors_executed, 5);

        database
            .with_connection(|connection| {
                connection.execute(
                    "INSERT INTO facts (
                        backend_record_id, company_id, metric, period, value, unit,
                        source_document_id, source_page, source_bbox, fetched_at,
                        adapter_id, adapter_version, provenance, analyst_source
                     ) VALUES (
                        'fact-alpha-revenue', 'alpha', 'revenue', 'FY2025', '412', 'SAR',
                        'doc-alpha', 42, '{\"x1\":1.0,\"y1\":2.0,\"x2\":3.0,\"y2\":4.0}',
                        1785000000, 'fixture', '1', 'sourced', NULL
                     )",
                    [],
                )?;
                Ok(())
            })
            .unwrap();
        let fact_change = detect(&database, Some("FY2025")).unwrap();
        assert_eq!(fact_change.cache_hits, 3);
        assert_eq!(fact_change.detectors_executed, 2);

        database
            .with_connection(|connection| {
                connection.execute(
                    "UPDATE edges SET value = '85' WHERE src = 'alpha' AND dst = 'beta'",
                    [],
                )?;
                Ok(())
            })
            .unwrap();
        let graph_change = detect(&database, Some("FY2025")).unwrap();
        assert_eq!(graph_change.cache_hits, 2);
        assert_eq!(graph_change.detectors_executed, 3);
    }

    #[test]
    fn graph_source_and_adapter_health_invalidate_cache_without_rewriting_frozen_inputs() {
        let db = Database::open_in_memory().unwrap();
        seed_cycle(&db);
        db.with_connection(|c| c.execute_batch("UPDATE edges SET adapter_id='local_pdf',adapter_version='2'; INSERT INTO adapter_contracts(adapter_id,version,contract_hash,last_checked_at,status) VALUES('local_pdf','2','synthetic-shape',1,'ok');")).unwrap();
        let original = load_graph(&db).unwrap();
        let healthy = detect(&db, Some("FY2025")).unwrap();
        assert!(!healthy.findings.is_empty());
        for id in [
            "circular_revenue",
            "contagion_exposure",
            "counterparty_concentration",
        ] {
            assert_eq!(
                healthy.detector_versions[id],
                super::super::detectors::VERSION
            );
        }
        db.with_connection(|c| {
            c.execute_batch(
                "UPDATE adapter_contracts SET status='paused' WHERE adapter_id='local_pdf';",
            )
        })
        .unwrap();
        let paused = detect(&db, Some("FY2025")).unwrap();
        assert!(paused.findings.is_empty());
        assert_eq!(paused.cache_hits, 2);
        for id in [
            "circular_revenue",
            "contagion_exposure",
            "counterparty_concentration",
        ] {
            assert!(
                paused
                    .blind_spots
                    .iter()
                    .any(|g| g.detector == id && g.reason.contains("paused"))
            );
        }
        db.with_connection(|c| c.execute_batch("UPDATE adapter_contracts SET status='ok'; UPDATE sources SET last_error='request failed' WHERE id='local_pdf';")).unwrap();
        let failed = detect(&db, Some("FY2025")).unwrap();
        assert!(failed.findings.is_empty());
        assert!(
            failed
                .blind_spots
                .iter()
                .any(|g| g.reason.contains("local_pdf: request failed"))
        );
        let replay = detect_inputs(&db, &original, &[], Some("FY2025")).unwrap();
        assert_eq!(healthy.findings, replay.findings);
        assert_eq!(replay.cache_hits, 5);
        assert!(
            original
                .edges
                .iter()
                .all(|e| e.unavailable_reason.is_none())
        );
    }

    #[test]
    fn why_exposes_frozen_graph_relationships_without_fabricating_claim_identifiers() {
        let db = Database::open_in_memory().unwrap();
        seed_cycle(&db);
        let thread = threads::create(
            &db,
            NewThreadInput {
                title: "Graph lineage".into(),
                kind: ThreadKind::Surveillance,
                scope: "Northern".into(),
                period: Some("FY2025".into()),
            },
        )
        .unwrap();
        let run = preflight::run_for_thread(&db, thread.id).unwrap();
        let reviewed = run_to_review(&db, run.id).unwrap();
        let finding = findings::list_for_run(&db, reviewed.id)
            .unwrap()
            .into_iter()
            .find(|f| f.detector == "circular_revenue")
            .unwrap();
        let query =
            super::super::terminal::parse(&format!("WHY {} --run {}", finding.fingerprint, run.id))
                .unwrap();
        let before =
            super::super::integrity_terminal::query(&db, "Northern", &query.canonical).unwrap();
        let latest =
            super::super::terminal::parse(&format!("WHY {}", finding.fingerprint)).unwrap();
        assert_eq!(
            super::super::integrity_terminal::query(&db, "Northern", &latest.canonical).unwrap(),
            before
        );
        assert_eq!(before.rows.len(), 3);
        assert!(before.rows.iter().all(|r| r["input_kind"] == "relationship"
            && r["claim_id"].is_empty()
            && r["lineage_status"] == "traced"));
        db.with_connection(|c| c.execute("UPDATE edges SET value='999'", []))
            .unwrap();
        assert_eq!(
            super::super::integrity_terminal::query(&db, "Northern", &query.canonical).unwrap(),
            before
        );
        for (row, citations) in before.rows.iter().zip(&before.row_citations) {
            assert!(!row["value"].is_empty());
            assert_eq!(citations.len(), 1);
            assert!(row["evidence"].contains(&row["value"]));
        }
    }

    #[test]
    fn receipts_keep_original_graph_inputs_when_later_runs_carry_a_gap() {
        use crate::runtime::{receipt, report};
        let db = Database::open_in_memory().unwrap();
        seed_cycle(&db);
        let thread = threads::create(
            &db,
            NewThreadInput {
                title: "Graph receipt".into(),
                kind: ThreadKind::Surveillance,
                scope: "Northern".into(),
                period: Some("FY2025".into()),
            },
        )
        .unwrap();
        let first = preflight::run_for_thread(&db, thread.id).unwrap();
        let first = run_to_review(&db, first.id).unwrap();
        let finding = findings::list_for_run(&db, first.id)
            .unwrap()
            .into_iter()
            .find(|f| f.detector == "circular_revenue")
            .unwrap();
        let actor = || receipt::ReceiptActor {
            user_id: "analyst".into(),
            org_id: "local".into(),
        };
        let original = report::build_for_run(&db, first.id, "Graph", actor()).unwrap();
        let inputs = original
            .receipt
            .entries
            .iter()
            .filter(|e| e.slot.contains(":edge:"))
            .map(|e| (e.slot.clone(), e.value.clone()))
            .collect::<Vec<_>>();
        assert_eq!(inputs.len(), 3);
        for value in ["84", "91", "77"] {
            assert!(inputs.iter().any(|(_, v)| v == value));
        }
        for (name, value) in &finding.metrics {
            let metric = original
                .receipt
                .entries
                .iter()
                .find(|e| e.slot == format!("{}:metric:{name}", finding.fingerprint))
                .unwrap();
            assert_eq!(&metric.value, value);
            assert!(
                metric
                    .computed_from
                    .iter()
                    .any(|id| inputs.iter().any(|(slot, _)| slot == id))
            );
            assert!(metric.not_checked_reason.is_none());
        }
        db.with_connection(|c| c.execute("UPDATE edges SET value=NULL", []))
            .unwrap();
        let next = preflight::run_for_thread(&db, thread.id).unwrap();
        let next = run_to_review(&db, next.id).unwrap();
        let carried = findings::list_for_run(&db, next.id)
            .unwrap()
            .into_iter()
            .find(|f| f.fingerprint == finding.fingerprint)
            .unwrap();
        assert_eq!(carried.verdict, crate::contracts::Verdict::NotChecked);
        let exported = report::build_for_run(&db, next.id, "Graph", actor()).unwrap();
        for (id, value) in &inputs {
            assert!(
                exported
                    .receipt
                    .entries
                    .iter()
                    .any(|e| &e.slot == id && &e.value == value)
            );
        }
        for entry in exported.receipt.entries.iter().filter(|e| {
            e.slot
                .starts_with(&format!("{}:metric:", finding.fingerprint))
        }) {
            assert_eq!(entry.verdict, crate::contracts::Verdict::NotChecked);
            assert_eq!(entry.computed_from.len(), 3);
            assert!(
                entry
                    .computed_from
                    .iter()
                    .all(|id| inputs.iter().any(|(slot, _)| slot == id))
            );
        }
        assert_eq!(
            receipt::verify_document(&exported.receipt, "Graph", &exported.pdf),
            receipt::ReceiptVerification::Match
        );
    }

    fn seed_cycle(database: &Database) {
        database
            .with_connection(|connection| {
                connection.execute(
                    "INSERT INTO entities (id, kind, canonical_name, in_portfolio)
                     VALUES ('alpha', 'company', 'Alpha', 1),
                            ('beta', 'company', 'Beta', 1),
                            ('gamma', 'company', 'Gamma', 1)",
                    [],
                )?;
                for id in ["alpha", "beta", "gamma"] {
                    connection.execute(
                        "INSERT INTO documents (
                            id, source, company_id, backend_record_id, content_hash, indexed_at, fetched_at
                         ) VALUES (?1, 'local', ?2, ?3, ?4, 1, 1785000000)",
                        params![
                            format!("doc-{id}"),
                            id,
                            format!("record-{id}"),
                            format!("hash-{id}")
                        ],
                    )?;
                }
                let bbox = serde_json::to_string(&BBox {
                    x1: 1.0,
                    y1: 2.0,
                    x2: 3.0,
                    y2: 4.0,
                })
                .unwrap();
                for (src, dst, value) in [
                    ("alpha", "beta", "84"),
                    ("beta", "gamma", "91"),
                    ("gamma", "alpha", "77"),
                ] {
                    connection.execute(
                        "INSERT INTO edges (
                            src, dst, kind, period, value, unit, scale, confidence,
                            extraction_method, backend_record_id, source_document_id,
                            source_page, source_bbox, fetched_at
                         ) VALUES (?1, ?2, 'revenue_from', 'FY2025', ?3, 'SAR', 1, 1,
                                   'deterministic', ?4, ?5, 42, ?6, 1785000000)",
                        params![
                            src,
                            dst,
                            value,
                            format!("record-{src}"),
                            format!("doc-{src}"),
                            bbox
                        ],
                    )?;
                }
                Ok(())
            })
            .unwrap();
    }
}
