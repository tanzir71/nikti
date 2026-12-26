use crate::{
    AppState,
    checks::{
        self,
        suite::{CheckSuite, Scope},
    },
    contracts::{CheckResult, Disagreement, FactClaim, ResolvedFact},
    index::database::Database,
    models::{
        decisions::{self, ResolutionDecision},
        store,
    },
    sources::coverage::{self, CheckCoverageReport, SourceFreshness, SourceMatrixRow},
};
use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use tauri::State;
use ts_rs::TS;

#[tauri::command]
pub fn build_research_answer(
    thread_id: uuid::Uuid,
    block_id: uuid::Uuid,
    interpretation: Option<String>,
    refresh: bool,
    state: State<'_, AppState>,
) -> Result<crate::research::SavedResearchAnswer, String> {
    let evidence = research_evidence(&state, thread_id, block_id)?;
    crate::research::compose::build(
        &state.database,
        evidence,
        thread_id,
        block_id,
        interpretation,
        refresh,
    )
}
pub(crate) fn research_evidence(
    state: &AppState,
    thread_id: uuid::Uuid,
    block_id: uuid::Uuid,
) -> Result<&Database, String> {
    let block =
        crate::runtime::terminal::load_persisted_block(&state.database, thread_id, block_id)
            .map_err(|e| e.to_string())?;
    if crate::runtime::terminal::public_query(&block.canonical.canonical).is_some()
        || crate::runtime::terminal::public_integrity(
            &block.canonical.canonical,
            state.reference.as_deref(),
        )
    {
        database_for_layer(state, DataLayer::Public)
    } else {
        database_for_layer(state, DataLayer::Portfolio)
    }
}

#[tauri::command]
pub fn authorize_research_export(
    answer_id: String,
    thread_id: uuid::Uuid,
    block_id: uuid::Uuid,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let evidence = research_evidence(&state, thread_id, block_id)?;
    let record = state
        .database
        .with_connection(|c| {
            c.query_row(
                "SELECT payload FROM research_answers WHERE id=?1 AND thread_id=?2 AND block_id=?3",
                params![answer_id, thread_id.to_string(), block_id.to_string()],
                |r| r.get::<_, String>(0),
            )
        })
        .map_err(|e| e.to_string())?;
    let record: crate::research::SavedResearchAnswer =
        serde_json::from_str(&record).map_err(|e| e.to_string())?;
    if let Some(reason) = &record.export_block_reason {
        return Err(reason.clone());
    }
    if record.answer.integrity.disagreements > 0 {
        return Err("Research answer contains unresolved facts. Rerun the command after recording a resolution.".into());
    }
    let block =
        crate::runtime::terminal::load_persisted_block(&state.database, thread_id, block_id)
            .map_err(|e| e.to_string())?;
    crate::research::compose::verify_record(&record, &block)?;
    crate::models::export::require_resolved(evidence, &block.manifest.scope.portfolio)
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DataLayer {
    #[default]
    Portfolio,
    Public,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CitationDetails {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub source_text: Option<String>,
    pub source_url: Option<String>,
    pub source_id: Option<String>,
    pub content_hash: String,
    pub pdf_available: bool,
    #[serde(default)]
    pub preview_note: Option<String>,
    #[serde(default)]
    pub original_filename: Option<String>,
}

pub fn inspect_citation(
    database: &Database,
    citation: &crate::contracts::Citation,
    public: bool,
) -> Result<CitationDetails, String> {
    let source_text = if public {
        None
    } else {
        crate::runtime::analyst_datasets::excerpt(database, citation)?
    };
    let docx = if public {
        None
    } else {
        crate::runtime::docx::source(database, &citation.document_id).map_err(|e| e.to_string())?
    };
    database.with_connection(|c| {
        use rusqlite::OptionalExtension;
        let content_hash: String=c.query_row("SELECT content_hash FROM documents WHERE id=?1",[&citation.document_id],|r|r.get(0))?;
        let pdf_available = !public && c.query_row("SELECT (COALESCE(relative_path,'') LIKE '%.pdf' OR COALESCE(page_count,0)>0) FROM documents WHERE id=?1",[&citation.document_id],|r|r.get::<_,bool>(0))?;
        let evidence: Option<String>=c.query_row(
            "SELECT payload FROM fact_claim_versions
             WHERE COALESCE(
                       json_extract(payload,'$.citation.documentId'),
                       json_extract(payload,'$.citation.document_id')
                   )=?1
               AND COALESCE(
                       json_extract(payload,'$.citation.backendRecordId'),
                       json_extract(payload,'$.citation.backend_record_id')
                   )=?2
             ORDER BY fetched_at DESC,rowid DESC LIMIT 1",
            params![citation.document_id,citation.backend_record_id],
            |r|r.get(0)
        ).optional()?;
        let claim:Option<FactClaim>=evidence.map(|p|serde_json::from_str(&p).map_err(store::json_error)).transpose()?;
        Ok(CitationDetails {
            source_text: source_text.clone(),
            source_url: claim.as_ref().and_then(|claim| {
                claim
                    .extra
                    .get("source_url")
                    .filter(|url| url.starts_with("https://"))
                    .cloned()
            }),
            source_id: claim.map(|claim| claim.source_id),
            content_hash,
            pdf_available,
            preview_note: source_text
                .as_ref()
                .map(|_| crate::runtime::analyst_datasets::NOTE.into())
                .or_else(|| docx.as_ref().map(|document| document.note.clone())),
            original_filename: docx.map(|document| document.file_name),
        })
    }).map_err(|e|e.to_string())
}

#[tauri::command]
pub fn citation_details(
    citation: crate::contracts::Citation,
    layer: DataLayer,
    state: State<'_, AppState>,
) -> Result<CitationDetails, String> {
    inspect_citation(
        database_for_layer(&state, layer)?,
        &citation,
        matches!(layer, DataLayer::Public),
    )
}
pub(crate) fn database_for_layer(state: &AppState, layer: DataLayer) -> Result<&Database, String> {
    match layer {
        DataLayer::Portfolio => {
            state.require_portfolio()?;
            refresh_linked_reference(state)?;
            Ok(&state.database)
        }
        DataLayer::Public => state.reference.as_deref().ok_or_else(|| {
            state
                .reference_error
                .clone()
                .unwrap_or_else(|| "Reference database unavailable".into())
        }),
    }
}

pub(crate) fn refresh_linked_reference(state: &AppState) -> Result<u32, String> {
    state.require_portfolio()?;
    if let Some(reference) = &state.reference {
        crate::models::reference_links::refresh(&state.database, reference)
    } else {
        crate::models::reference_links::unavailable(
            &state.database,
            state
                .reference_error
                .as_deref()
                .unwrap_or("Reference store unavailable; linked evidence uses an older local copy"),
        )?;
        Ok(0)
    }
}

#[tauri::command]
pub fn list_reference_links(
    state: State<'_, AppState>,
) -> Result<Vec<crate::models::reference_links::ReferenceLink>, String> {
    state.require_portfolio()?;
    crate::models::reference_links::current(&state.database)
}

#[tauri::command]
pub async fn link_reference_entity(
    input: crate::models::reference_links::ReferenceLinkInput,
    state: State<'_, AppState>,
) -> Result<crate::models::reference_links::ReferenceLink, String> {
    state.require_portfolio()?;
    let reference = database_for_layer(&state, DataLayer::Public)?;
    let actor = crate::identity::USER_ID.to_owned();
    crate::models::reference_links::decide(&state.database, reference, input, &actor)
}

#[tauri::command]
pub fn refresh_reference_links(state: State<'_, AppState>) -> Result<u32, String> {
    refresh_linked_reference(&state)
}

#[tauri::command]
pub fn list_reference_alias_candidates(
    state: State<'_, AppState>,
) -> Result<Vec<crate::models::reference_aliases::ReferenceAliasCandidate>, String> {
    crate::models::reference_aliases::list(database_for_layer(&state, DataLayer::Public)?)
}

#[tauri::command]
pub async fn review_reference_alias(
    candidate_id: String,
    approve: bool,
    reason: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let actor = crate::identity::USER_ID.to_owned();
    crate::models::reference_aliases::review(
        database_for_layer(&state, DataLayer::Public)?,
        &candidate_id,
        approve,
        &reason,
        &actor,
    )
}

#[tauri::command]
pub async fn adopt_reference_alias(
    candidate_id: String,
    reason: String,
    state: State<'_, AppState>,
) -> Result<String, String> {
    state.require_portfolio()?;
    let actor = crate::identity::USER_ID.to_owned();
    crate::models::reference_aliases::adopt(
        &state.database,
        database_for_layer(&state, DataLayer::Public)?,
        &candidate_id,
        &reason,
        &actor,
    )
}
#[tauri::command]
pub fn check_coverage(
    scope: String,
    layer: DataLayer,
    state: State<'_, AppState>,
) -> Result<CheckCoverageReport, String> {
    coverage::check_coverage(database_for_layer(&state, layer)?, &scope)
}
#[tauri::command]
pub fn source_matrix(
    entity: Option<String>,
    layer: DataLayer,
    state: State<'_, AppState>,
) -> Result<Vec<SourceMatrixRow>, String> {
    coverage::source_matrix(database_for_layer(&state, layer)?, entity.as_deref())
}
#[tauri::command]
pub async fn freshness_map(
    layer: DataLayer,
    state: State<'_, AppState>,
) -> Result<Vec<SourceFreshness>, String> {
    coverage::freshness_map(database_for_layer(&state, layer)?, Utc::now())
}
#[tauri::command]
pub fn run_check_suite(
    suite: CheckSuite,
    layer: DataLayer,
    state: State<'_, AppState>,
) -> Result<checks::engine::CheckRun, String> {
    let suite = checks::suite::validate(suite)?;
    checks::engine::execute(database_for_layer(&state, layer)?, &suite, Utc::now(), None)
}
#[tauri::command]
pub fn list_check_results(
    check_run_id: String,
    layer: DataLayer,
    state: State<'_, AppState>,
) -> Result<Vec<CheckResult>, String> {
    database_for_layer(&state, layer)?
        .with_connection(|connection| {
            let mut statement = connection.prepare(
                "SELECT payload FROM check_results WHERE check_run_id=?1 ORDER BY ordinal",
            )?;
            statement
                .query_map([check_run_id], |r| {
                    serde_json::from_str(&r.get::<_, String>(0)?).map_err(store::json_error)
                })?
                .collect()
        })
        .map_err(|e| e.to_string())
}
#[tauri::command]
pub fn list_suites(
    scope: Scope,
    layer: DataLayer,
    state: State<'_, AppState>,
) -> Result<Vec<CheckSuite>, String> {
    let database = database_for_layer(&state, layer)?;
    let mut suites = ["quarterly_close", "onboarding", "pre_report"]
        .into_iter()
        .map(|id| checks::suite::builtin(id, scope.clone()).map(|s| s.manifest().clone()))
        .collect::<Result<Vec<_>, _>>()?;
    let custom: Vec<String> = database
        .with_connection(|connection| {
            let mut statement = connection
                .prepare("SELECT payload FROM check_suites WHERE builtin=0 ORDER BY id")?;
            statement.query_map([], |r| r.get(0))?.collect()
        })
        .map_err(|e| e.to_string())?;
    for payload in custom {
        let suite =
            checks::suite::validate(serde_json::from_str(&payload).map_err(|e| e.to_string())?)?;
        suites.push(suite.manifest().clone());
    }
    Ok(suites)
}
#[tauri::command]
pub fn save_suite(
    suite: CheckSuite,
    layer: DataLayer,
    state: State<'_, AppState>,
) -> Result<CheckSuite, String> {
    let suite = checks::suite::validate(suite)?;
    let suite = suite.manifest();
    if ["quarterly_close", "onboarding", "pre_report"].contains(&suite.id.as_str()) {
        return Err("Built-in suites are immutable; save a custom suite with a new id".into());
    }
    database_for_layer(&state,layer)?.with_connection(|connection|connection.execute("INSERT INTO check_suites(id,version,payload,builtin,created_at,updated_at) VALUES(?1,1,?2,0,?3,?3) ON CONFLICT(id) DO UPDATE SET payload=excluded.payload,updated_at=excluded.updated_at WHERE check_suites.builtin=0",params![suite.id,serde_json::to_string(suite).map_err(store::json_error)?,Utc::now().timestamp()]).map(|_|())).map_err(|e|e.to_string())?;
    Ok(suite.clone())
}
#[tauri::command]
pub fn list_disagreements(
    entity: Option<String>,
    layer: DataLayer,
    state: State<'_, AppState>,
) -> Result<Vec<Disagreement>, String> {
    decisions::list(database_for_layer(&state, layer)?, entity.as_deref())
}
#[tauri::command]
pub async fn resolve_disagreement(
    decision: ResolutionDecision,
    layer: DataLayer,
    state: State<'_, AppState>,
) -> Result<Disagreement, String> {
    // This IPC is a human action, never exposed as an inference tool.
    let actor = crate::identity::USER_ID.to_owned();
    decisions::decide(database_for_layer(&state, layer)?, &decision, &actor)
}
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ValueTrace {
    pub claim: FactClaim,
    pub resolution: ResolvedFact,
    pub check_run_ids: Vec<String>,
    pub source_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub selected_check_run_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub snapshot_fingerprint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub snapshot_scope: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub workflow_run_id: Option<String>,
}
pub fn trace(
    database: &Database,
    claim_id: &str,
    check_run_id: Option<&str>,
) -> Result<ValueTrace, String> {
    use crate::runtime::lineage;
    let saved = check_run_id
        .map(|id| lineage::load(database, id))
        .transpose()?;
    let resolution = if let Some(saved) = &saved {
        let claims = lineage::claims(&saved.snapshot)?;
        if let Some(fact) = saved
            .snapshot
            .facts
            .iter()
            .find(|f| f.claims.iter().any(|c| c.id == claim_id))
        {
            fact.clone()
        } else {
            let target = claims.iter().find(|c| c.id == claim_id).ok_or(
                "Claim is absent from the selected run; current evidence was not substituted",
            )?;
            store::resolve_group(
                claims
                    .iter()
                    .filter(|c| {
                        c.entity_id == target.entity_id
                            && c.model_id == target.model_id
                            && c.period == target.period
                            && c.basis == target.basis
                            && c.currency == target.currency
                    })
                    .cloned()
                    .collect(),
            )?
        }
    } else {
        database.with_connection(|connection| {
            let claims = store::claims(connection)?;
            let target = claims.iter().find(|c| c.id == claim_id).ok_or(rusqlite::Error::QueryReturnedNoRows)?;
            let fact = store::resolve_group(claims.iter().filter(|c| c.entity_id == target.entity_id && c.model_id == target.model_id && c.period == target.period && c.basis == target.basis && c.currency == target.currency).cloned().collect())
                .map_err(rusqlite::Error::InvalidParameterName)?;
            store::apply_decision(connection, fact)
        }).map_err(|e| format!("Current claim is unavailable; select a saved run to inspect historical evidence: {e}"))?
    };
    let claim = resolution
        .claims
        .iter()
        .find(|c| c.id == claim_id)
        .ok_or("Claim has no saved resolution membership")?
        .clone();
    Ok(ValueTrace {
        check_run_ids: lineage::history(database, claim_id)?,
        source_url: claim.extra.get("source_url").cloned(),
        selected_check_run_id: saved.as_ref().map(|s| s.check.id.clone()),
        snapshot_fingerprint: saved.as_ref().map(|s| s.check.snapshot_fingerprint.clone()),
        snapshot_scope: saved.as_ref().map(|s| s.check.scope.clone()),
        workflow_run_id: saved
            .as_ref()
            .and_then(|s| s.workflow.as_ref().map(|w| w.id.to_string())),
        claim,
        resolution,
    })
}
#[tauri::command]
pub fn trace_value(
    claim_id: String,
    check_run_id: Option<String>,
    layer: DataLayer,
    state: State<'_, AppState>,
) -> Result<ValueTrace, String> {
    trace(
        database_for_layer(&state, layer)?,
        &claim_id,
        check_run_id.as_deref(),
    )
}

#[tauri::command]
pub fn import_analyst_csv(
    thread_id: uuid::Uuid,
    file_name: String,
    bytes: Vec<u8>,
    state: State<'_, AppState>,
) -> Result<crate::runtime::analyst_datasets::ImportedDataset, String> {
    state.require_portfolio()?;
    crate::runtime::analyst_datasets::import(&state.database, thread_id, &file_name, &bytes)
}
