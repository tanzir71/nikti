use schemars::JsonSchema;
use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet},
    time::Instant,
};

use crate::charts::transform::{self, Aggregate, AggregateOp, DateUnit, DerivedOp};
use chrono::{DateTime, TimeZone, Utc};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use ts_rs::TS;
use uuid::Uuid;

type DocumentMetadata = BTreeMap<String, (Option<String>, i64, Option<String>, bool, bool)>;

use crate::{
    contracts::{BBox, Citation, Finding, ProvenanceClass, ThreadKind, Verdict},
    index::{
        database::Database, embedding::DeterministicLocalEmbedder, ingest::Embedder,
        search::hybrid_search,
    },
};

use super::{
    receipt::{self, ReceiptActor},
    tools::{AgentRole, ToolCall, authorize_tool},
    views::{
        self, BindingTool, BlockType, ManifestScope, ViewArtifact, ViewBinding, ViewBlock,
        ViewManifest, ViewRefresh,
    },
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, JsonSchema)]
#[serde(tag = "command", rename_all = "snake_case")]
#[ts(export)]
pub enum TerminalCommand {
    Dataset {
        entity: String,
        dataset: String,
    },
    Description {
        entity: String,
    },
    FinancialAnalysis {
        entity: String,
        period: Option<String>,
    },
    Counterparties {
        entity: String,
    },
    Compare {
        left: String,
        right: String,
    },
    CircularRevenue {
        portfolio: String,
    },
    Concentration {
        portfolio: String,
        threshold: Option<String>,
    },
    Coverage {
        portfolio: String,
    },
    Report {
        portfolio: String,
        period: Option<String>,
    },
    Document {
        entity: String,
        document: String,
        page: Option<u32>,
    },
    Check {
        portfolio: String,
        suite: Option<String>,
    },
    Reconcile {
        entity: String,
        model: String,
        period: Option<String>,
    },
    Sources {
        entity: String,
    },
    Trace {
        cell_ref: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        check_run_id: Option<String>,
    },
    Fresh {
        portfolio: String,
    },
    Diff {
        run_a: String,
        run_b: String,
    },
    Why {
        finding_fingerprint: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        check_run_id: Option<String>,
    },
    Verify {
        document: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, JsonSchema)]
#[serde(tag = "operator", rename_all = "snake_case")]
#[ts(export)]
pub enum PipelineOperator {
    Where {
        field: String,
        comparison: Comparison,
        value: String,
    },
    Sort {
        field: String,
        descending: bool,
    },
    Limit {
        count: u32,
    },
    Select {
        fields: Vec<String>,
    },
    Group {
        by: Vec<String>,
        aggregates: Vec<Aggregate>,
    },
    Bucket {
        field: String,
        unit: DateUnit,
        as_field: String,
    },
    Derive {
        field: String,
        op: DerivedOp,
        as_field: String,
    },
    Chart,
    Table,
    Export,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Comparison {
    Equal,
    NotEqual,
    GreaterThan,
    GreaterThanOrEqual,
    LessThan,
    LessThanOrEqual,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ParsedTerminalCommand {
    pub canonical: TerminalCommand,
    pub canonical_text: String,
    pub pipeline: Vec<PipelineOperator>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum TerminalBlockStatus {
    Completed,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct TerminalOutput {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub column_labels: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub column_provenance: BTreeMap<String, ProvenanceClass>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub export_block_reason: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub column_units: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chart: Option<crate::charts::ChartSpecV1>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chart_note: Option<String>,
    pub columns: Vec<String>,
    pub rows: Vec<BTreeMap<String, String>>,
    #[serde(default)]
    pub row_citations: Vec<Vec<Citation>>,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_action: Option<TerminalNextAction>,
}

impl TerminalOutput {
    pub(crate) fn cell_provenance(
        &self,
        row: &BTreeMap<String, String>,
        field: &str,
    ) -> ProvenanceClass {
        self.column_provenance
            .get(field)
            .copied()
            .unwrap_or_else(|| match row.get("provenance").map(String::as_str) {
                Some("composed") => ProvenanceClass::Composed,
                Some("derived") => ProvenanceClass::Derived,
                _ if is_derived_numeric_field(field) => ProvenanceClass::Derived,
                Some("analyst") => ProvenanceClass::Analyst,
                _ => ProvenanceClass::Sourced,
            })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum TerminalNextAction {
    ImportPortfolio,
    SyncSources,
    IndexDocuments,
    RunDetection,
    AdjustQuery,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TerminalBlock {
    pub id: Uuid,
    pub input: String,
    pub canonical: ParsedTerminalCommand,
    pub manifest: ViewManifest,
    pub output: TerminalOutput,
    pub citations: Vec<Citation>,
    pub fingerprint: String,
    pub duration_ms: u32,
    pub status: TerminalBlockStatus,
    #[serde(default)]
    pub follow_ups: Vec<crate::contracts::FollowUp>,
    #[ts(type = "string")]
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PinnedViewRefresh {
    pub block: TerminalBlock,
    pub stale: bool,
    pub current_period: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PromotedView {
    pub id: Uuid,
    pub thread_id: Uuid,
    pub source_block_id: Uuid,
    pub artifact: ViewArtifact,
    // Exact JSON envelope bound by the unsigned receipt; retained for verification.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub verification_document: Option<String>,
    #[ts(type = "string")]
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PromptViewPlan {
    pub artifact: Option<ViewArtifact>,
    pub block: Option<TerminalBlock>,
    pub explanation: String,
    pub suggested_alternative: Option<String>,
}

#[derive(Debug, Clone)]
pub struct TerminalAccess {
    pub scopes: BTreeSet<String>,
    pub public_scopes: BTreeSet<String>,
}

fn public_scopes() -> BTreeSet<String> {
    ["SEC", "LEI", "FX", "ETIMAD", "SANCTIONS"]
        .into_iter()
        .map(str::to_owned)
        .collect()
}
fn valid_public_symbol(value: &str) -> bool {
    let Some((prefix, entity)) = value.split_once(':') else {
        return false;
    };
    public_scopes().contains(&prefix.to_ascii_uppercase())
        && !entity.is_empty()
        && entity.len() <= 64
        && entity.bytes().all(|b| {
            b.is_ascii_alphanumeric()
                || b == b'-'
                || b == b'.'
                || (prefix.eq_ignore_ascii_case("FX") && b == b'/')
        })
}

pub fn public_query(command: &TerminalCommand) -> Option<(&'static str, String)> {
    let entity = match command {
        TerminalCommand::Description { entity }
        | TerminalCommand::FinancialAnalysis { entity, .. }
        | TerminalCommand::Counterparties { entity } => entity,
        _ => return None,
    };
    let (prefix, identifier) = entity.split_once(':')?;
    let source = match prefix {
        "SEC" => "sec_edgar",
        "LEI" => "gleif",
        "FX" => "ecb_fx",
        "ETIMAD" => "etimad",
        "SANCTIONS" => "opensanctions",
        _ => return None,
    };
    Some((source, identifier.into()))
}

pub fn execute_public_and_persist(
    database: &Database,
    reference: Option<&Database>,
    reference_error: Option<&str>,
    thread_id: Uuid,
    input: &str,
    command: &str,
) -> Result<TerminalBlock, TerminalError> {
    execute_public_block(
        database,
        reference,
        reference_error,
        thread_id,
        input,
        command,
        true,
    )
}

fn execute_public_block(
    database: &Database,
    reference: Option<&Database>,
    reference_error: Option<&str>,
    thread_id: Uuid,
    input: &str,
    command: &str,
    persist: bool,
) -> Result<TerminalBlock, TerminalError> {
    let started = Instant::now();
    let parsed = parse(command)?;
    let thread = super::threads::get(database, thread_id)
        .map_err(|e| TerminalError::Execution(e.to_string()))?
        .ok_or(TerminalError::ThreadNotFound(thread_id))?;
    dispatch(&parsed, &terminal_access(database, &thread.scope)?)?;
    let mut output = match reference {
        Some(reference) if is_integrity(&parsed.canonical) => {
            super::integrity_terminal::query(reference, &thread.scope, &parsed.canonical)?
        }
        Some(reference) => super::public_terminal::query(reference, &parsed.canonical)?,
        None => TerminalOutput::empty(
            &format!(
                "Public reference database unavailable: {}",
                reference_error.unwrap_or("not initialized")
            ),
            TerminalNextAction::SyncSources,
        ),
    };
    output.export_block_reason = reference.and_then(|db| {
        crate::models::export::require_resolved(db, &block_manifest(&parsed).scope.portfolio).err()
    });
    let had_rows = !output.rows.is_empty();
    apply_pipeline(&mut output, &parsed.pipeline)?;
    if had_rows && output.rows.is_empty() {
        output.reason = Some(
            "The pipeline removed every public-source row. Adjust the filters or limit.".into(),
        );
        output.next_action = Some(TerminalNextAction::AdjustQuery);
    }
    let citations = aggregate_row_citations(&output.row_citations);
    let manifest = block_manifest(&parsed);
    let payload = serde_json::to_vec(&(&parsed, &manifest, &output, &citations))
        .map_err(|e| TerminalError::Execution(e.to_string()))?;
    let mut block = TerminalBlock {
        id: Uuid::new_v4(),
        input: input.into(),
        canonical: parsed,
        manifest,
        output,
        citations,
        fingerprint: format!("sha256:{}", hex::encode(Sha256::digest(payload))),
        duration_ms: started.elapsed().as_millis().min(u32::MAX as u128) as u32,
        status: TerminalBlockStatus::Completed,
        follow_ups: Vec::new(),
        created_at: Utc::now(),
    };
    if persist {
        block.follow_ups =
            crate::runtime::follow_ups::plan_and_store_terminal(database, thread_id, &block)
                .map_err(TerminalError::Execution)?;
        persist_block(database, thread_id, &block)?;
    }
    Ok(block)
}

pub fn parse(input: &str) -> Result<ParsedTerminalCommand, TerminalError> {
    validate_input(input)?;
    let parts: Vec<&str> = input.split('|').map(str::trim).collect();
    if parts.iter().any(|part| part.is_empty()) {
        return Err(TerminalError::Parse("empty pipeline segment".into()));
    }
    let canonical = parse_command(parts[0])?;
    let pipeline = parts
        .iter()
        .skip(1)
        .map(|part| parse_operator(part))
        .collect::<Result<Vec<_>, _>>()?;
    let canonical_text = canonical_text(&canonical, &pipeline);
    Ok(ParsedTerminalCommand {
        canonical,
        canonical_text,
        pipeline,
    })
}

pub fn dispatch(
    parsed: &ParsedTerminalCommand,
    access: &TerminalAccess,
) -> Result<ToolCall, TerminalError> {
    for scope in command_scopes(&parsed.canonical) {
        if !access.scopes.contains(scope)
            && !scope
                .split_once(':')
                .is_some_and(|(prefix, _)| access.public_scopes.contains(prefix))
        {
            return Err(TerminalError::ScopeDenied(scope.into()));
        }
    }
    let call = match &parsed.canonical {
        TerminalCommand::Description { entity } => ToolCall::SearchIndex {
            query: format!("entity:{entity}"),
        },
        TerminalCommand::FinancialAnalysis { entity, period } => ToolCall::QueryFacts {
            entity: entity.clone(),
            metric: "all_financial_metrics".into(),
            period: period.clone().unwrap_or_else(|| "latest".into()),
        },
        TerminalCommand::Counterparties { entity } => ToolCall::QueryGraph {
            entities: vec![entity.clone()],
            edge_kinds: vec![
                "revenue_from".into(),
                "receivable_from".into(),
                "counterparty_in".into(),
                "entity.parent".into(),
                "entity.ultimate_parent".into(),
            ],
            period: None,
        },
        TerminalCommand::Compare { left, right } => ToolCall::QueryFacts {
            entity: format!("{left},{right}"),
            metric: "comparison".into(),
            period: "latest".into(),
        },
        TerminalCommand::CircularRevenue { portfolio } => ToolCall::RunDetector {
            detector_id: "circular_revenue".into(),
            scope: portfolio.clone(),
            params: BTreeMap::new(),
        },
        TerminalCommand::Concentration {
            portfolio,
            threshold,
        } => ToolCall::RunDetector {
            detector_id: "counterparty_concentration".into(),
            scope: portfolio.clone(),
            params: threshold
                .as_ref()
                .map(|value| BTreeMap::from([("threshold".into(), value.clone())]))
                .unwrap_or_default(),
        },
        TerminalCommand::Report { portfolio, period } => ToolCall::RunDetector {
            detector_id: "surveillance_report".into(),
            scope: portfolio.clone(),
            params: period
                .as_ref()
                .map(|value| BTreeMap::from([("period".into(), value.clone())]))
                .unwrap_or_default(),
        },
        TerminalCommand::Document {
            entity,
            document,
            page,
        } => ToolCall::SearchIndex {
            query: format!(
                "entity:{entity} document:{document} page:{}",
                page.map(|value| value.to_string())
                    .unwrap_or_else(|| "first".into())
            ),
        },
        command => ToolCall::IntegrityQuery {
            command: command.clone(),
        },
    };
    authorize_tool(AgentRole::Analyst, &call)
        .map_err(|error| TerminalError::Permission(error.to_string()))?;
    Ok(call)
}

pub fn block_manifest(parsed: &ParsedTerminalCommand) -> ViewManifest {
    let (scope, tool, params, mut block_type) = match &parsed.canonical {
        TerminalCommand::Description { entity } => (
            entity.clone(),
            BindingTool::SearchIndex,
            BTreeMap::from([("query".into(), format!("entity:{entity}"))]),
            BlockType::EntityCard,
        ),
        TerminalCommand::FinancialAnalysis { entity, period } => (
            entity.clone(),
            BindingTool::QueryFacts,
            BTreeMap::from([
                ("entity".into(), entity.clone()),
                (
                    "periods".into(),
                    period.clone().unwrap_or_else(|| "latest".into()),
                ),
                ("metrics".into(), "all_financial_metrics".into()),
            ]),
            BlockType::EvidenceTable,
        ),
        TerminalCommand::Counterparties { entity } => (
            entity.clone(),
            BindingTool::QueryGraph,
            BTreeMap::from([("entities".into(), entity.clone())]),
            BlockType::GraphView,
        ),
        TerminalCommand::Compare { left, right } => (
            format!("{left},{right}"),
            BindingTool::QueryFacts,
            BTreeMap::from([
                ("entity".into(), format!("{left},{right}")),
                ("metrics".into(), "comparison".into()),
                ("periods".into(), "latest".into()),
            ]),
            BlockType::EvidenceTable,
        ),
        TerminalCommand::CircularRevenue { portfolio } => {
            detector_manifest_parts(portfolio, "circular_revenue", None, BlockType::GraphView)
        }
        TerminalCommand::Concentration {
            portfolio,
            threshold,
        } => detector_manifest_parts(
            portfolio,
            "counterparty_concentration",
            threshold.as_deref(),
            BlockType::FindingsList,
        ),
        TerminalCommand::Coverage { portfolio } => (
            portfolio.clone(),
            BindingTool::IntegrityQuery,
            BTreeMap::from([("command".into(), canonical_text(&parsed.canonical, &[]))]),
            BlockType::CoverageBar,
        ),
        TerminalCommand::Report { portfolio, period } => (
            portfolio.clone(),
            BindingTool::RunDetector,
            BTreeMap::from([
                ("detector".into(), "surveillance_report".into()),
                (
                    "period".into(),
                    period.clone().unwrap_or_else(|| "current".into()),
                ),
            ]),
            BlockType::FindingsList,
        ),
        TerminalCommand::Document {
            entity,
            document,
            page,
        } => (
            entity.clone(),
            BindingTool::SearchIndex,
            BTreeMap::from([(
                "query".into(),
                format!(
                    "entity:{entity} document:{document} page:{}",
                    page.map(|value| value.to_string())
                        .unwrap_or_else(|| "first".into())
                ),
            )]),
            BlockType::EvidenceTable,
        ),
        command => (
            command_scopes(command)
                .first()
                .copied()
                .unwrap_or("REFERENCE")
                .into(),
            BindingTool::IntegrityQuery,
            BTreeMap::from([("command".into(), canonical_text(command, &[]))]),
            BlockType::EvidenceTable,
        ),
    };
    if parsed.pipeline.contains(&PipelineOperator::Table) {
        block_type = BlockType::EvidenceTable;
    }
    ViewManifest {
        manifest_version: 1,
        title: parsed.canonical_text.clone(),
        scope: ManifestScope {
            portfolio: scope,
            period: command_period(&parsed.canonical),
        },
        bindings: vec![ViewBinding {
            id: "result".into(),
            tool,
            params,
        }],
        blocks: vec![ViewBlock {
            block_type,
            binding: Some("result".into()),
            fields: Vec::new(),
        }],
        refresh: ViewRefresh {
            on_open: true,
            schedule: None,
        },
    }
}

pub fn pin_block(block: &TerminalBlock) -> ViewManifest {
    block.manifest.clone()
}

fn manifest_matches_command(manifest: &ViewManifest, parsed: &ParsedTerminalCommand) -> bool {
    let expected = block_manifest(parsed);
    if *manifest == expected {
        return true;
    }
    // Earlier COVERAGE blocks declared QueryGraph although their deterministic
    // execution already returned check coverage. Accept only that exact legacy
    // shape; new blocks name the actual integrity tool.
    if let TerminalCommand::Coverage { portfolio } = &parsed.canonical {
        let mut legacy = expected;
        if let Some(binding) = legacy.bindings.first_mut() {
            binding.tool = BindingTool::QueryGraph;
            binding.params = BTreeMap::from([("entities".into(), portfolio.clone())]);
        }
        return *manifest == legacy;
    }
    false
}

pub fn execute_and_persist(
    database: &Database,
    thread_id: Uuid,
    input: &str,
    command: &str,
) -> Result<TerminalBlock, TerminalError> {
    execute_block(database, thread_id, input, command, true)
}

/// Validate the entire command and its role/scope before source sync starts.
pub fn prepare_check_run(
    database: &Database,
    thread_id: Uuid,
    command: &str,
) -> Result<super::run::PersistedRun, TerminalError> {
    let thread = super::threads::get(database, thread_id)
        .map_err(|e| TerminalError::Execution(e.to_string()))?
        .ok_or(TerminalError::ThreadNotFound(thread_id))?;
    let parsed = parse(command)?;
    dispatch(&parsed, &terminal_access(database, &thread.scope)?)?;
    super::terminal_check::prepare(database, thread_id, &parsed.canonical)
        .map_err(TerminalError::Execution)
}

pub fn execute_prepared_check(
    database: &Database,
    thread_id: Uuid,
    input: &str,
    command: &str,
    run_id: Uuid,
) -> Result<TerminalBlock, TerminalError> {
    execute_block_with_check(database, thread_id, input, command, true, Some(run_id))
}

pub fn plan_prompt_view(
    database: &Database,
    thread_id: Uuid,
    prompt: &str,
) -> Result<PromptViewPlan, TerminalError> {
    let prompt = prompt.trim();
    if prompt.is_empty() || prompt.chars().count() > 1_000 || prompt.contains(['\0', '\r', '\n']) {
        return Err(TerminalError::Parse(
            "view request must be 1-1000 single-line characters".into(),
        ));
    }
    let thread = super::threads::get(database, thread_id)
        .map_err(|error| TerminalError::Execution(error.to_string()))?
        .ok_or(TerminalError::ThreadNotFound(thread_id))?;
    if thread.kind != ThreadKind::View {
        return Err(TerminalError::Permission(
            "prompt-built manifests can only be created in a view thread".into(),
        ));
    }
    let intent = prompt.to_lowercase();
    if [
        "notify", "email", "send", "delete", "update", "write", "assign", "flag",
    ]
    .iter()
    .any(|action| intent.split_whitespace().any(|word| word == *action))
    {
        return Ok(unsupported_view(
            "This release only builds read-only views; the request includes a write action.",
            "Build a read-only cited table, then record any follow-up action in the analyst workflow.",
        ));
    }
    if ["diagram", "heatmap", "map"]
        .iter()
        .any(|visual| intent.contains(visual))
    {
        return Ok(unsupported_view(
            "The requested visual is not available in the verified desktop block renderer yet.",
            "Ask for the same data as a cited evidence table; no visual will be silently approximated.",
        ));
    }

    let scope = terminal_symbol(&thread.scope);
    let chart_requested = intent.contains("chart") || intent.contains("graph");
    let (command, explanation) = if intent.contains("financial")
        || intent.contains("revenue")
        || intent.contains("income")
        || intent.contains("cash flow")
        || intent.contains("receivable")
    {
        (
            format!(
                "{scope} FA{}",
                thread
                    .period
                    .as_ref()
                    .map(|period| format!(" {}", terminal_symbol(period)))
                    .unwrap_or_default()
            ),
            "Built a read-only financial evidence table from exact indexed facts.",
        )
    } else if intent.contains("counterpart")
        || intent.contains("supplier")
        || intent.contains("customer")
        || intent.contains("relationship")
    {
        (
            format!("{scope} CP | table"),
            "Built a read-only relationship evidence table with row-level citations.",
        )
    } else if intent.contains("document")
        || intent.contains("filing")
        || intent.contains("passage")
        || intent.contains("source")
    {
        (
            format!("{scope} DES | table"),
            "Built a read-only source-passage table from the local index.",
        )
    } else {
        return Ok(unsupported_view(
            "The request cannot be composed from the current read-only block and tool registry.",
            "Try asking for financial facts, counterparties, or indexed source passages as a cited table.",
        ));
    };

    let (command, explanation) = if chart_requested {
        if !matches!(
            parse(&command)?.canonical,
            TerminalCommand::FinancialAnalysis { .. }
        ) {
            return Ok(unsupported_view(
                "The requested relationship or document visual is not supported by the numeric chart planner.",
                "Ask for its cited table, or request a chart of financial values.",
            ));
        }
        (
            format!("{command} | chart"),
            "Built cited financial evidence with deterministic native chart selection; ambiguous data retains its table and a reason.",
        )
    } else {
        (command, explanation)
    };
    let block = execute_block(database, thread_id, prompt, &command, false)?;
    let artifact = ViewArtifact {
        research_answer: None,
        manifest: block.manifest.clone(),
        reportable: false,
        fingerprint: None,
        receipt: None,
    };
    persist_block_with_manifest(database, thread_id, &block, Some(&artifact.manifest))?;
    Ok(PromptViewPlan {
        artifact: Some(artifact),
        block: Some(block),
        explanation: explanation.into(),
        suggested_alternative: None,
    })
}

fn unsupported_view(explanation: &str, suggested_alternative: &str) -> PromptViewPlan {
    PromptViewPlan {
        artifact: None,
        block: None,
        explanation: explanation.into(),
        suggested_alternative: Some(suggested_alternative.into()),
    }
}

fn execute_block(
    database: &Database,
    thread_id: Uuid,
    input: &str,
    command: &str,
    persist: bool,
) -> Result<TerminalBlock, TerminalError> {
    execute_block_with_check(database, thread_id, input, command, persist, None)
}

#[allow(clippy::too_many_arguments)]
fn execute_block_with_check(
    database: &Database,
    thread_id: Uuid,
    input: &str,
    command: &str,
    persist: bool,
    prepared_check: Option<Uuid>,
) -> Result<TerminalBlock, TerminalError> {
    let started = Instant::now();
    let thread = super::threads::get(database, thread_id)
        .map_err(|error| TerminalError::Execution(error.to_string()))?
        .ok_or(TerminalError::ThreadNotFound(thread_id))?;
    let parsed = parse(command)?;
    let access = terminal_access(database, &thread.scope)?;
    let call = dispatch(&parsed, &access).map_err(|error| {
        if matches!(error, TerminalError::ScopeDenied(_))
            && portfolio_is_empty(database).unwrap_or(false)
        {
            TerminalError::EmptyPortfolio
        } else {
            error
        }
    })?;
    if prepared_check.is_some() && !matches!(parsed.canonical, TerminalCommand::Check { .. }) {
        return Err(TerminalError::Execution(
            "A prepared run requires CHECK".into(),
        ));
    }
    let mut output = match execute_tool(database, thread_id, &thread.scope, &call, prepared_check) {
        Ok((output, _)) => output,
        Err(TerminalError::PreflightRequired) => TerminalOutput::empty(
            "No completed detection run is available for this thread. Run detection to review findings.",
            TerminalNextAction::RunDetection,
        ),
        Err(error) => return Err(error),
    };
    output.export_block_reason = crate::models::export::require_resolved(
        database,
        command_scopes(&parsed.canonical)
            .first()
            .copied()
            .unwrap_or(&thread.scope),
    )
    .err();
    let had_rows = !output.rows.is_empty();
    apply_pipeline(&mut output, &parsed.pipeline)?;
    explain_empty_output(database, &parsed.canonical, had_rows, &mut output)?;
    let citations = aggregate_row_citations(&output.row_citations);

    let manifest = block_manifest(&parsed);
    let fingerprint_payload = serde_json::to_vec(&(&parsed, &manifest, &output, &citations))
        .map_err(|error| TerminalError::Execution(error.to_string()))?;
    let mut block = TerminalBlock {
        id: Uuid::new_v4(),
        input: input.trim().to_owned(),
        canonical: parsed,
        manifest,
        output,
        citations,
        fingerprint: format!(
            "sha256:{}",
            hex::encode(Sha256::digest(fingerprint_payload))
        ),
        duration_ms: started.elapsed().as_millis().min(u32::MAX as u128) as u32,
        status: TerminalBlockStatus::Completed,
        follow_ups: Vec::new(),
        created_at: Utc::now(),
    };
    if persist {
        block.follow_ups =
            crate::runtime::follow_ups::plan_and_store_terminal(database, thread_id, &block)
                .map_err(TerminalError::Execution)?;
        persist_block(database, thread_id, &block)?;
    }
    Ok(block)
}

impl TerminalOutput {
    pub fn empty(reason: &str, next_action: TerminalNextAction) -> Self {
        Self {
            export_block_reason: None,
            column_labels: Default::default(),
            column_provenance: BTreeMap::new(),
            column_units: BTreeMap::new(),
            chart: None,
            chart_note: None,
            columns: Vec::new(),
            rows: Vec::new(),
            row_citations: Vec::new(),
            message: reason.into(),
            reason: Some(reason.into()),
            next_action: Some(next_action),
        }
    }
}

fn portfolio_is_empty(database: &Database) -> Result<bool, TerminalError> {
    database
        .with_connection(|connection| {
            connection.query_row(
                "SELECT NOT EXISTS(SELECT 1 FROM entities WHERE in_portfolio = 1)",
                [],
                |row| row.get(0),
            )
        })
        .map_err(|error| TerminalError::Execution(error.to_string()))
}

fn explain_empty_output(
    database: &Database,
    command: &TerminalCommand,
    had_rows: bool,
    output: &mut TerminalOutput,
) -> Result<(), TerminalError> {
    if !output.rows.is_empty() || output.reason.is_some() {
        return Ok(());
    }
    let (reason, action) = if had_rows {
        (
            "The command returned records, but the pipeline removed every row. Adjust the filters or limit.",
            TerminalNextAction::AdjustQuery,
        )
    } else if portfolio_is_empty(database)? {
        (
            "The portfolio is empty. Import a workbook or enter portfolio entities before querying portfolio data.",
            TerminalNextAction::ImportPortfolio,
        )
    } else {
        match command {
            TerminalCommand::FinancialAnalysis { .. } | TerminalCommand::Compare { .. } => (
                "No facts match this entity, metric, or period. Sync sources or adjust the requested period.",
                TerminalNextAction::SyncSources,
            ),
            TerminalCommand::Description { .. } | TerminalCommand::Document { .. } => {
                let indexed: bool = database
                    .with_connection(|connection| {
                        connection
                            .query_row("SELECT EXISTS(SELECT 1 FROM chunks)", [], |row| row.get(0))
                    })
                    .map_err(|error| TerminalError::Execution(error.to_string()))?;
                if indexed {
                    (
                        "No indexed passages match this entity, document, or page. Adjust the query; search uses lexical matching and local vectors.",
                        TerminalNextAction::AdjustQuery,
                    )
                } else {
                    (
                        "No documents have been indexed. Import an evidence PDF to enable document search and citations.",
                        TerminalNextAction::IndexDocuments,
                    )
                }
            }
            TerminalCommand::Counterparties { .. } | TerminalCommand::Coverage { .. } => (
                "No indexed relationships match this scope. Sync sources or import cited relationship data.",
                TerminalNextAction::SyncSources,
            ),
            _ => (
                "The completed detection review contains no findings matching this command. Inspect coverage and blind spots before treating it as clean.",
                TerminalNextAction::AdjustQuery,
            ),
        }
    };
    output.reason = Some(reason.into());
    output.next_action = Some(action);
    output.message = reason.into();
    Ok(())
}

pub fn list_blocks(
    database: &Database,
    thread_id: Uuid,
) -> Result<Vec<TerminalBlock>, TerminalError> {
    let payloads = database
        .with_connection(|connection| {
            let mut statement = connection.prepare(
                "SELECT payload FROM thread_blocks
                 WHERE thread_id = ?1
                 ORDER BY ordinal, id COLLATE BINARY",
            )?;
            statement
                .query_map(params![thread_id.to_string()], |row| {
                    row.get::<_, String>(0)
                })?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|error| TerminalError::Execution(error.to_string()))?;
    payloads
        .into_iter()
        .map(|payload| {
            serde_json::from_str(&payload)
                .map_err(|error| TerminalError::Execution(error.to_string()))
        })
        .collect()
}

pub fn pin_persisted_block(
    database: &Database,
    thread_id: Uuid,
    block_id: Uuid,
) -> Result<ViewManifest, TerminalError> {
    let block = load_persisted_block(database, thread_id, block_id)?;
    let manifest = pin_block(&block);
    let manifest_json = serde_json::to_string(&manifest)
        .map_err(|error| TerminalError::Execution(error.to_string()))?;
    database
        .with_connection(|connection| {
            let changed = connection.execute(
                "UPDATE threads SET manifest = ?2, pinned = 1, updated_at = ?3 WHERE id = ?1",
                params![thread_id.to_string(), manifest_json, Utc::now().timestamp()],
            )?;
            if changed == 0 {
                return Err(rusqlite::Error::QueryReturnedNoRows);
            }
            Ok(())
        })
        .map_err(|error| TerminalError::Execution(error.to_string()))?;
    Ok(manifest)
}

pub fn promote_persisted_block(
    database: &Database,
    thread_id: Uuid,
    block_id: Uuid,
    actor: ReceiptActor,
) -> Result<PromotedView, TerminalError> {
    promote_with_evidence(database, database, thread_id, block_id, actor)
}

pub fn promote_with_evidence(
    database: &Database,
    evidence: &Database,
    thread_id: Uuid,
    block_id: Uuid,
    actor: ReceiptActor,
) -> Result<PromotedView, TerminalError> {
    let block = load_persisted_block(database, thread_id, block_id)?;
    if let Some(reason) = &block.output.export_block_reason {
        return Err(TerminalError::Execution(format!(
            "{reason} Rerun the command after resolution."
        )));
    }
    crate::models::export::require_resolved(evidence, &block.manifest.scope.portfolio)
        .map_err(TerminalError::Execution)?;
    let answer =
        crate::research::compose::build(database, evidence, thread_id, block_id, None, false)
            .map_err(TerminalError::Execution)?;
    if let Some(reason) = answer.export_block_reason {
        return Err(TerminalError::Execution(reason));
    }
    if answer.answer.integrity.disagreements > 0 {
        return Err(TerminalError::Execution(
            "Research answer contains unresolved facts; rerun after resolution".into(),
        ));
    }
    if let Some(promoted) = promoted_for_block(database, thread_id, block_id)? {
        return Ok(promoted);
    }
    let block = load_persisted_block(database, thread_id, block_id)?;
    if !manifest_matches_command(&block.manifest, &block.canonical) {
        return Err(TerminalError::Execution(
            "terminal block manifest no longer matches its canonical command".into(),
        ));
    }
    let mut material = serde_json::to_vec(&(
        &block.manifest,
        &block.output,
        &block.citations,
        &block.fingerprint,
        &answer.answer,
    ))
    .map_err(|error| TerminalError::Execution(error.to_string()))?;
    let fingerprint = answer.answer.fingerprint.clone();
    let mut receipt = receipt::project_entries_at(
        block.id,
        &block.manifest.title,
        &material,
        actor,
        fingerprint.clone(),
        crate::research::compose::receipt_entries(&answer.answer),
        answer.answer.integrity.coverage.not_checked
            + answer.answer.integrity.blind_spots.len() as u32,
        Utc::now(),
    );
    receipt::seal_json(&mut receipt, &mut material)
        .map_err(|error| TerminalError::Execution(error.to_string()))?;
    let artifact = views::promote(
        ViewArtifact {
            research_answer: Some(answer.answer),
            manifest: block.manifest.clone(),
            reportable: false,
            fingerprint: None,
            receipt: None,
        },
        fingerprint,
        receipt,
    )
    .map_err(|error| TerminalError::Execution(error.to_string()))?;
    let promoted = PromotedView {
        id: Uuid::new_v4(),
        thread_id,
        source_block_id: block_id,
        artifact,
        verification_document: Some(
            String::from_utf8(material)
                .map_err(|error| TerminalError::Execution(error.to_string()))?,
        ),
        created_at: Utc::now(),
    };
    let payload = serde_json::to_string(&promoted)
        .map_err(|error| TerminalError::Execution(error.to_string()))?;
    database
        .with_connection(|connection| {
            connection.execute(
                "INSERT INTO view_artifacts (id, thread_id, source_block_id, payload, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    promoted.id.to_string(),
                    thread_id.to_string(),
                    block_id.to_string(),
                    payload,
                    promoted.created_at.timestamp(),
                ],
            )?;
            Ok(())
        })
        .map_err(|error| TerminalError::Execution(error.to_string()))?;
    Ok(promoted)
}

pub fn list_promoted_views(
    database: &Database,
    thread_id: Uuid,
) -> Result<Vec<PromotedView>, TerminalError> {
    let payloads = database
        .with_connection(|connection| {
            let mut statement = connection.prepare(
                "SELECT payload FROM view_artifacts
                 WHERE thread_id = ?1
                 ORDER BY created_at, id COLLATE BINARY",
            )?;
            statement
                .query_map(params![thread_id.to_string()], |row| {
                    row.get::<_, String>(0)
                })?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|error| TerminalError::Execution(error.to_string()))?;
    payloads
        .into_iter()
        .map(|payload| {
            serde_json::from_str(&payload)
                .map_err(|error| TerminalError::Execution(error.to_string()))
        })
        .collect()
}

fn promoted_for_block(
    database: &Database,
    thread_id: Uuid,
    block_id: Uuid,
) -> Result<Option<PromotedView>, TerminalError> {
    let payload = database
        .with_connection(|connection| {
            connection
                .query_row(
                    "SELECT payload FROM view_artifacts
                     WHERE thread_id = ?1 AND source_block_id = ?2",
                    params![thread_id.to_string(), block_id.to_string()],
                    |row| row.get::<_, String>(0),
                )
                .optional()
        })
        .map_err(|error| TerminalError::Execution(error.to_string()))?;
    payload
        .map(|payload| {
            serde_json::from_str(&payload)
                .map_err(|error| TerminalError::Execution(error.to_string()))
        })
        .transpose()
}

pub(crate) fn load_persisted_block(
    database: &Database,
    thread_id: Uuid,
    block_id: Uuid,
) -> Result<TerminalBlock, TerminalError> {
    let payload = database
        .with_connection(|connection| {
            connection
                .query_row(
                    "SELECT payload FROM thread_blocks WHERE id = ?1 AND thread_id = ?2",
                    params![block_id.to_string(), thread_id.to_string()],
                    |row| row.get::<_, String>(0),
                )
                .optional()
        })
        .map_err(|error| TerminalError::Execution(error.to_string()))?
        .ok_or(TerminalError::BlockNotFound(block_id))?;
    serde_json::from_str(&payload).map_err(|error| TerminalError::Execution(error.to_string()))
}

pub(crate) fn is_receiptable_numeric(field: &str, value: &str) -> bool {
    let field = field.to_ascii_lowercase();
    if matches!(
        field.as_str(),
        "period"
            | "page"
            | "scale"
            | "tolerance"
            | "max_age_days"
            | "entity"
            | "counterparty"
            | "from"
            | "to"
            | "source"
            | "comparison_with"
            | "selected_claim"
    ) || field.ends_with("_id")
        || field.contains("fingerprint")
    {
        return false;
    }
    let trimmed = value.trim();
    let trimmed = trimmed.strip_suffix('%').unwrap_or(trimmed);
    let normalized = if trimmed.starts_with('(') && trimmed.ends_with(')') {
        format!("-{}", &trimmed[1..trimmed.len() - 1])
    } else {
        trimmed.to_owned()
    };
    crate::models::exact_value::Value::parse_result(&normalized).is_ok()
}

/// Numeric columns produced by the closed native query grammar, rather than
/// copied from an observation. Citations do not turn a calculation into a source.
pub(crate) fn is_derived_numeric_field(field: &str) -> bool {
    matches!(
        field,
        "spread"
            | "delta"
            | "total"
            | "confirmed"
            | "contradicted"
            | "unsupported"
            | "not_checked"
            | "entities"
            | "relationships"
            | "claim_count"
            | "age_days"
    )
}

pub fn refresh_pinned_thread(
    database: &Database,
    thread_id: Uuid,
) -> Result<Option<PinnedViewRefresh>, TerminalError> {
    refresh_pinned_with_reference(database, None, None, thread_id)
}

pub fn pinned_refresh_plan(
    database: &Database,
    thread_id: Uuid,
) -> Result<Option<(ViewManifest, Option<String>)>, TerminalError> {
    let stored = database
        .with_connection(|connection| {
            connection
                .query_row(
                    "SELECT pinned, manifest, period FROM threads WHERE id = ?1",
                    params![thread_id.to_string()],
                    |row| {
                        Ok((
                            row.get::<_, i64>(0)?,
                            row.get::<_, Option<String>>(1)?,
                            row.get::<_, Option<String>>(2)?,
                        ))
                    },
                )
                .optional()
        })
        .map_err(|error| TerminalError::Execution(error.to_string()))?
        .ok_or(TerminalError::ThreadNotFound(thread_id))?;
    let (pinned, Some(manifest), thread_period) = stored else {
        return Ok(None);
    };
    if pinned != 1 {
        return Ok(None);
    }
    let manifest: ViewManifest = serde_json::from_str(&manifest).map_err(|error| {
        TerminalError::Execution(format!("pinned manifest was invalid: {error}"))
    })?;
    if !manifest.refresh.on_open {
        return Ok(None);
    }
    let parsed = parse(&manifest.title)?;
    if !manifest_matches_command(&manifest, &parsed) {
        return Err(TerminalError::Execution(
            "pinned manifest no longer matches its canonical command".into(),
        ));
    }
    Ok(Some((manifest, thread_period)))
}

pub fn refresh_pinned_with_reference(
    database: &Database,
    reference: Option<&Database>,
    reference_error: Option<&str>,
    thread_id: Uuid,
) -> Result<Option<PinnedViewRefresh>, TerminalError> {
    let Some((manifest, thread_period)) = pinned_refresh_plan(database, thread_id)? else {
        return Ok(None);
    };
    let parsed = parse(&manifest.title)?;
    let public =
        public_query(&parsed.canonical).is_some() || public_integrity(&parsed.canonical, reference);
    let block = if public {
        execute_public_block(
            database,
            reference,
            reference_error,
            thread_id,
            &manifest.title,
            &manifest.title,
            false,
        )?
    } else {
        execute_block(database, thread_id, &manifest.title, &manifest.title, false)?
    };
    let current_period = if public {
        thread_period
    } else {
        latest_period(database)?.or(thread_period)
    };
    let stale = match (manifest.scope.period.as_deref(), current_period.as_deref()) {
        (Some(manifest_period), Some(current_period)) => {
            let manifest_ordinal = super::surveillance::period_ordinal(manifest_period);
            let current_ordinal = super::surveillance::period_ordinal(current_period);
            manifest_ordinal > 0 && current_ordinal > manifest_ordinal
        }
        _ => false,
    };
    Ok(Some(PinnedViewRefresh {
        block,
        stale,
        current_period,
    }))
}

fn latest_period(database: &Database) -> Result<Option<String>, TerminalError> {
    let periods = database
        .with_connection(|connection| {
            let mut statement = connection.prepare(
                "SELECT period FROM facts_compat
                 UNION SELECT period FROM edges WHERE period IS NOT NULL",
            )?;
            statement
                .query_map([], |row| row.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|error| TerminalError::Execution(error.to_string()))?;
    Ok(periods.into_iter().max_by(|left, right| {
        super::surveillance::period_ordinal(left)
            .cmp(&super::surveillance::period_ordinal(right))
            .then_with(|| left.cmp(right))
    }))
}

fn persist_block(
    database: &Database,
    thread_id: Uuid,
    block: &TerminalBlock,
) -> Result<(), TerminalError> {
    persist_block_with_manifest(database, thread_id, block, None)
}

fn persist_block_with_manifest(
    database: &Database,
    thread_id: Uuid,
    block: &TerminalBlock,
    manifest: Option<&ViewManifest>,
) -> Result<(), TerminalError> {
    let payload = serde_json::to_string(block)
        .map_err(|error| TerminalError::Execution(error.to_string()))?;
    let manifest = manifest
        .map(serde_json::to_string)
        .transpose()
        .map_err(|error| TerminalError::Execution(error.to_string()))?;
    database
        .with_connection(|connection| {
            let transaction = connection.transaction()?;
            let ordinal: i64 = transaction.query_row(
                "SELECT COALESCE(MAX(ordinal), -1) + 1 FROM thread_blocks WHERE thread_id = ?1",
                params![thread_id.to_string()],
                |row| row.get(0),
            )?;
            transaction.execute(
                "INSERT INTO thread_blocks (id, thread_id, ordinal, payload, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    block.id.to_string(),
                    thread_id.to_string(),
                    ordinal,
                    payload,
                    block.created_at.timestamp()
                ],
            )?;
            if let Some(manifest) = manifest {
                transaction.execute(
                    "UPDATE threads SET manifest = ?2, updated_at = ?3 WHERE id = ?1",
                    params![
                        thread_id.to_string(),
                        manifest,
                        block.created_at.timestamp()
                    ],
                )?;
            } else {
                transaction.execute(
                    "UPDATE threads SET updated_at = ?2 WHERE id = ?1",
                    params![thread_id.to_string(), block.created_at.timestamp()],
                )?;
            }
            transaction.commit()
        })
        .map_err(|error| TerminalError::Execution(error.to_string()))?;
    Ok(())
}

fn terminal_access(database: &Database, scope: &str) -> Result<TerminalAccess, TerminalError> {
    let mut scopes = BTreeSet::from([terminal_symbol(scope)]);
    let names = database
        .with_connection(|connection| {
            let mut statement = connection.prepare(
                "SELECT id, canonical_name FROM entities WHERE in_portfolio = 1
                 ORDER BY id COLLATE BINARY",
            )?;
            statement
                .query_map([], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                })?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|error| TerminalError::Execution(error.to_string()))?;
    for (id, name) in names {
        scopes.insert(terminal_symbol(&id));
        scopes.insert(terminal_symbol(&name));
    }
    let aliases = database
        .with_connection(|connection| {
            let mut statement = connection.prepare(
                "SELECT alias FROM alias_decisions
                 WHERE entity_id IN (SELECT id FROM entities WHERE in_portfolio = 1)
                 ORDER BY alias COLLATE BINARY",
            )?;
            statement
                .query_map([], |row| row.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|error| TerminalError::Execution(error.to_string()))?;
    scopes.extend(aliases.into_iter().map(|alias| terminal_symbol(&alias)));
    Ok(TerminalAccess {
        scopes,
        public_scopes: public_scopes(),
    })
}

fn execute_tool(
    database: &Database,
    thread_id: Uuid,
    thread_scope: &str,
    call: &ToolCall,
    prepared_check: Option<Uuid>,
) -> Result<(TerminalOutput, Vec<Citation>), TerminalError> {
    match call {
        ToolCall::IntegrityQuery { command } => {
            if let TerminalCommand::Dataset { entity, dataset } = command {
                let output = super::analyst_datasets::query(
                    database,
                    thread_id,
                    thread_scope,
                    entity,
                    dataset,
                )
                .map_err(TerminalError::Execution)?;
                let citations = aggregate_row_citations(&output.row_citations);
                return Ok((output, citations));
            }
            if matches!(command, TerminalCommand::Check { .. }) {
                let output =
                    super::terminal_check::execute(database, thread_id, command, prepared_check)
                        .map_err(TerminalError::Execution)?;
                let citations = aggregate_row_citations(&output.row_citations);
                return Ok((output, citations));
            }
            let output = super::integrity_terminal::query(database, thread_scope, command)?;
            let citations = aggregate_row_citations(&output.row_citations);
            Ok((output, citations))
        }
        ToolCall::QueryFacts {
            entity,
            metric,
            period,
        } => query_facts(database, thread_scope, entity, metric, period),
        ToolCall::QueryGraph {
            entities,
            edge_kinds,
            period,
        } => query_graph(
            database,
            thread_scope,
            entities,
            edge_kinds,
            period.as_deref(),
        ),
        ToolCall::RunDetector { detector_id, .. } => {
            query_findings(database, thread_id, detector_id)
        }
        ToolCall::SearchIndex { query } => {
            query_documents(database, thread_id, thread_scope, query)
        }
        _ => Err(TerminalError::Execution(
            "terminal dispatch produced an unsupported read tool".into(),
        )),
    }
}

type FactRecord = (
    String,
    String,
    String,
    String,
    String,
    Option<String>,
    String,
    String,
    u32,
    String,
    i64,
    String,
    Option<String>,
);

fn query_facts(
    database: &Database,
    thread_scope: &str,
    entity: &str,
    metric: &str,
    period: &str,
) -> Result<(TerminalOutput, Vec<Citation>), TerminalError> {
    let requested: BTreeSet<String> = entity.split(',').map(terminal_symbol).collect();
    let whole_scope = requested.contains(&terminal_symbol(thread_scope));
    let records: Vec<FactRecord> = database
        .with_connection(|connection| {
            let mut statement = connection.prepare(
                "SELECT fact.company_id, entity.canonical_name, fact.metric, fact.period,
                        fact.value, fact.unit, fact.backend_record_id, fact.source_document_id,
                        fact.source_page, fact.source_bbox, fact.fetched_at,
                        fact.provenance, fact.analyst_source
                 FROM facts_compat fact
                 JOIN entities entity ON entity.id = fact.company_id
                 WHERE entity.in_portfolio = 1
                 ORDER BY fact.company_id COLLATE BINARY, fact.metric COLLATE BINARY,
                          fact.period COLLATE BINARY DESC, fact.id",
            )?;
            statement
                .query_map([], |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                        row.get(6)?,
                        row.get(7)?,
                        row.get(8)?,
                        row.get(9)?,
                        row.get(10)?,
                        row.get(11)?,
                        row.get(12)?,
                    ))
                })?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|error| TerminalError::Execution(error.to_string()))?;
    let mut rows = Vec::new();
    let mut citations = Vec::new();
    let mut row_citations = Vec::new();
    let mut latest = BTreeSet::new();
    for (
        company_id,
        company_name,
        stored_metric,
        stored_period,
        value,
        unit,
        backend_record_id,
        document_id,
        page,
        bbox,
        fetched_at,
        provenance,
        analyst_source,
    ) in records
    {
        if !whole_scope
            && !requested.contains(&terminal_symbol(&company_id))
            && !requested.contains(&terminal_symbol(&company_name))
        {
            continue;
        }
        if metric != "all_financial_metrics" && stored_metric != metric {
            continue;
        }
        if period != "latest" && stored_period != period {
            continue;
        }
        if period == "latest" && !latest.insert((company_id.clone(), stored_metric.clone())) {
            continue;
        }
        rows.push(BTreeMap::from([
            ("company".into(), company_name),
            ("company_id".into(), company_id),
            ("metric".into(), stored_metric),
            ("period".into(), stored_period),
            ("value".into(), value),
            ("unit".into(), unit.unwrap_or_default()),
            ("provenance".into(), provenance),
            ("analyst_source".into(), analyst_source.unwrap_or_default()),
        ]));
        let source = citation(document_id, backend_record_id, page, &bbox, fetched_at)?;
        push_citation(&mut citations, source.clone());
        row_citations.push(vec![source]);
        if rows.len() == 200 {
            break;
        }
    }
    let message = result_message(rows.len(), "financial fact", "financial facts");
    Ok((
        TerminalOutput {
            export_block_reason: None,
            column_labels: Default::default(),
            column_provenance: BTreeMap::new(),
            column_units: BTreeMap::new(),
            chart: None,
            chart_note: None,
            reason: None,
            next_action: None,
            columns: vec![
                "company".into(),
                "metric".into(),
                "period".into(),
                "value".into(),
                "unit".into(),
                "provenance".into(),
            ],
            rows,
            row_citations,
            message,
        },
        citations,
    ))
}

type EdgeRecord = (
    String,
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    f64,
    String,
    String,
    u32,
    String,
    i64,
    String,
    Option<String>,
);

fn query_graph(
    database: &Database,
    thread_scope: &str,
    entities: &[String],
    edge_kinds: &[String],
    period: Option<&str>,
) -> Result<(TerminalOutput, Vec<Citation>), TerminalError> {
    let requested: BTreeSet<String> = entities
        .iter()
        .map(|value| terminal_symbol(value))
        .collect();
    let whole_scope = requested.contains(&terminal_symbol(thread_scope));
    let records: Vec<EdgeRecord> = database
        .with_connection(|connection| {
            let mut statement = connection.prepare(
                "SELECT edge.src, edge.dst, edge.kind, edge.period, edge.value, edge.unit,
                        edge.confidence, edge.citation_record_id, edge.source_document_id,
                        edge.source_page, edge.source_bbox, edge.citation_as_of,
                        edge.extraction_method, edge.verbatim
                 FROM edges_cited edge
                 JOIN entities src_entity ON src_entity.id = edge.src
                 JOIN entities dst_entity ON dst_entity.id = edge.dst
                 WHERE src_entity.in_portfolio = 1 OR dst_entity.in_portfolio = 1
                 ORDER BY edge.kind COLLATE BINARY, edge.src COLLATE BINARY,
                          edge.dst COLLATE BINARY, edge.id",
            )?;
            statement
                .query_map([], |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                        row.get(6)?,
                        row.get(7)?,
                        row.get(8)?,
                        row.get(9)?,
                        row.get(10)?,
                        row.get(11)?,
                        row.get(12)?,
                        row.get(13)?,
                    ))
                })?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|error| TerminalError::Execution(error.to_string()))?;
    let mut rows = Vec::new();
    let mut citations = Vec::new();
    let mut row_citations = Vec::new();
    for (
        src,
        dst,
        kind,
        stored_period,
        value,
        unit,
        confidence,
        record,
        document,
        page,
        bbox,
        as_of,
        extraction_method,
        verbatim,
    ) in records
    {
        if !whole_scope
            && !requested.contains(&terminal_symbol(&src))
            && !requested.contains(&terminal_symbol(&dst))
        {
            continue;
        }
        if !edge_kinds.is_empty() && !edge_kinds.contains(&kind) {
            continue;
        }
        if period.is_some_and(|requested_period| stored_period.as_deref() != Some(requested_period))
        {
            continue;
        }
        rows.push(BTreeMap::from([
            ("source".into(), src),
            ("target".into(), dst),
            ("relationship".into(), kind),
            ("period".into(), stored_period.unwrap_or_default()),
            ("value".into(), value.unwrap_or_default()),
            ("unit".into(), unit.unwrap_or_default()),
            ("confidence".into(), confidence.to_string()),
            ("extraction_method".into(), extraction_method),
            ("verbatim".into(), verbatim.unwrap_or_default()),
        ]));
        let source = citation(document, record, page, &bbox, as_of)?;
        push_citation(&mut citations, source.clone());
        row_citations.push(vec![source]);
        if rows.len() == 200 {
            break;
        }
    }
    let message = result_message(rows.len(), "relationship", "relationships");
    Ok((
        TerminalOutput {
            export_block_reason: None,
            column_labels: Default::default(),
            column_provenance: BTreeMap::new(),
            column_units: BTreeMap::new(),
            chart: None,
            chart_note: None,
            reason: None,
            next_action: None,
            columns: vec![
                "source".into(),
                "relationship".into(),
                "target".into(),
                "period".into(),
                "value".into(),
                "unit".into(),
                "confidence".into(),
                "extraction_method".into(),
                "verbatim".into(),
            ],
            rows,
            row_citations,
            message,
        },
        citations,
    ))
}

fn query_findings(
    database: &Database,
    thread_id: Uuid,
    detector_id: &str,
) -> Result<(TerminalOutput, Vec<Citation>), TerminalError> {
    let run_id = database
        .with_connection(|connection| {
            connection
                .query_row(
                    "SELECT run.id FROM runs run
                     WHERE run.thread_id = ?1
                       AND EXISTS (
                         SELECT 1 FROM run_steps step
                         WHERE step.run_id = run.id AND step.kind = 'review'
                           AND step.status = 'completed'
                       )
                     ORDER BY run.created_at DESC, run.id COLLATE BINARY DESC
                     LIMIT 1",
                    params![thread_id.to_string()],
                    |row| row.get::<_, String>(0),
                )
                .optional()
        })
        .map_err(|error| TerminalError::Execution(error.to_string()))?
        .ok_or(TerminalError::PreflightRequired)?;
    let run_id =
        Uuid::parse_str(&run_id).map_err(|error| TerminalError::Execution(error.to_string()))?;
    let findings = super::findings::list_for_run(database, run_id)
        .map_err(|error| TerminalError::Execution(error.to_string()))?;
    let selected: Vec<Finding> = findings
        .into_iter()
        .filter(|finding| detector_id == "surveillance_report" || finding.detector == detector_id)
        .collect();
    let mut rows = Vec::new();
    let mut citations = Vec::new();
    let mut row_citations = Vec::new();
    for finding in selected {
        let mut row_sources = Vec::new();
        for row in finding.evidence.rows() {
            push_citation(&mut row_sources, row.citation.clone());
            for value in row.cells.values() {
                push_citation(&mut row_sources, value.citation.clone());
            }
        }
        for source in &row_sources {
            push_citation(&mut citations, source.clone());
        }
        rows.push(BTreeMap::from([
            ("finding".into(), finding.headline),
            ("detector".into(), finding.detector),
            (
                "severity".into(),
                format!("{:?}", finding.severity).to_ascii_lowercase(),
            ),
            (
                "lifecycle".into(),
                format!("{:?}", finding.lifecycle).to_ascii_lowercase(),
            ),
            ("verdict".into(), verdict_name(finding.verdict).into()),
            ("entities".into(), finding.entities.join(", ")),
            ("fingerprint".into(), finding.fingerprint),
        ]));
        row_citations.push(row_sources);
    }
    let message = result_message(rows.len(), "finding", "findings");
    Ok((
        TerminalOutput {
            export_block_reason: None,
            column_labels: Default::default(),
            column_provenance: BTreeMap::new(),
            column_units: BTreeMap::new(),
            chart: None,
            chart_note: None,
            reason: None,
            next_action: None,
            columns: vec![
                "severity".into(),
                "finding".into(),
                "detector".into(),
                "lifecycle".into(),
                "verdict".into(),
                "entities".into(),
            ],
            rows,
            row_citations,
            message,
        },
        citations,
    ))
}

fn query_documents(
    database: &Database,
    thread_id: Uuid,
    thread_scope: &str,
    query: &str,
) -> Result<(TerminalOutput, Vec<Citation>), TerminalError> {
    let fields: BTreeMap<&str, &str> = query
        .split_whitespace()
        .filter_map(|part| part.split_once(':'))
        .collect();
    let entity = fields.get("entity").copied().unwrap_or(thread_scope);
    let document = fields.get("document").copied();
    let page = fields
        .get("page")
        .and_then(|value| value.parse::<u32>().ok());
    let whole_scope = terminal_symbol(entity) == terminal_symbol(thread_scope);
    let allowed_company_ids = if whole_scope {
        BTreeSet::new()
    } else {
        resolve_terminal_entities(database, entity)?
    };
    let search_text = fields.get("query").copied().unwrap_or(entity);
    let query_embedding = DeterministicLocalEmbedder
        .embed(search_text)
        .map_err(TerminalError::Execution)?;
    let hits = hybrid_search(database, search_text, &query_embedding, 50)
        .map_err(|error| TerminalError::Execution(error.to_string()))?;
    let metadata: DocumentMetadata = database
        .with_connection(|connection| {
            let mut statement = connection.prepare(
                "SELECT document.id, document.backend_record_id,
                        COALESCE(document.fetched_at, 0), document.company_id,
                        EXISTS(
                          SELECT 1 FROM thread_documents scoped
                          WHERE scoped.document_id = document.id
                        ),
                        EXISTS(
                          SELECT 1 FROM thread_documents attached
                          WHERE attached.document_id = document.id AND attached.thread_id = ?1
                        )
                 FROM documents document ORDER BY document.id COLLATE BINARY",
            )?;
            statement
                .query_map(params![thread_id.to_string()], |row| {
                    Ok((
                        row.get(0)?,
                        (
                            row.get(1)?,
                            row.get(2)?,
                            row.get(3)?,
                            row.get(4)?,
                            row.get(5)?,
                        ),
                    ))
                })?
                .collect::<Result<BTreeMap<_, _>, _>>()
        })
        .map_err(|error| TerminalError::Execution(error.to_string()))?;
    let mut rows = Vec::new();
    let mut citations = Vec::new();
    let mut row_citations = Vec::new();
    for hit in hits {
        let Some((record, as_of, company_id, thread_scoped, attached_to_thread)) =
            metadata.get(&hit.document_id)
        else {
            continue;
        };
        if *thread_scoped && !*attached_to_thread {
            continue;
        }
        if !whole_scope
            && company_id
                .as_ref()
                .is_none_or(|id| !allowed_company_ids.contains(id))
        {
            continue;
        }
        if document.is_some_and(|requested| {
            terminal_symbol(requested) != terminal_symbol(&hit.document_id)
        }) {
            continue;
        }
        if page.is_some_and(|requested| hit.page != Some(requested)) {
            continue;
        }
        rows.push(BTreeMap::from([
            ("document_id".into(), hit.document_id.clone()),
            (
                "page".into(),
                hit.page.map(|value| value.to_string()).unwrap_or_default(),
            ),
            ("text".into(), hit.text),
            ("retrieval".into(), "hybrid".into()),
        ]));
        let mut row_sources = Vec::new();
        if let (Some(stored_page), Some(bbox), Some(record)) = (hit.page, hit.bbox, record) {
            let source = citation(hit.document_id, record.clone(), stored_page, &bbox, *as_of)?;
            push_citation(&mut citations, source.clone());
            row_sources.push(source);
        }
        row_citations.push(row_sources);
    }
    let message = format!(
        "{} · hybrid lexical + local vector retrieval",
        result_message(rows.len(), "document passage", "document passages")
    );
    Ok((
        TerminalOutput {
            export_block_reason: None,
            column_labels: Default::default(),
            column_provenance: BTreeMap::new(),
            column_units: BTreeMap::new(),
            chart: None,
            chart_note: None,
            reason: None,
            next_action: None,
            columns: vec![
                "document_id".into(),
                "page".into(),
                "text".into(),
                "retrieval".into(),
            ],
            rows,
            row_citations,
            message,
        },
        citations,
    ))
}

fn resolve_terminal_entities(
    database: &Database,
    requested: &str,
) -> Result<BTreeSet<String>, TerminalError> {
    let requested = terminal_symbol(requested);
    database
        .with_connection(|connection| {
            let mut ids = BTreeSet::new();
            let mut entities = connection.prepare(
                "SELECT id, canonical_name FROM entities WHERE in_portfolio = 1
                 ORDER BY id COLLATE BINARY",
            )?;
            for row in entities.query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })? {
                let (id, name) = row?;
                if terminal_symbol(&id) == requested || terminal_symbol(&name) == requested {
                    ids.insert(id);
                }
            }
            let mut aliases = connection.prepare(
                "SELECT alias, entity_id FROM alias_decisions
                 ORDER BY alias COLLATE BINARY, entity_id COLLATE BINARY",
            )?;
            for row in aliases.query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })? {
                let (alias, entity_id) = row?;
                if terminal_symbol(&alias) == requested {
                    ids.insert(entity_id);
                }
            }
            Ok(ids)
        })
        .map_err(|error| TerminalError::Execution(error.to_string()))
}

fn citation(
    document_id: String,
    backend_record_id: String,
    page: u32,
    bbox: &str,
    fetched_at: i64,
) -> Result<Citation, TerminalError> {
    Ok(Citation {
        document_id,
        backend_record_id,
        page,
        bbox: serde_json::from_str::<BBox>(bbox)
            .map_err(|error| TerminalError::Execution(error.to_string()))?,
        record_as_of: Utc
            .timestamp_opt(fetched_at, 0)
            .single()
            .ok_or_else(|| TerminalError::Execution("source timestamp was invalid".into()))?,
    })
}

fn push_citation(citations: &mut Vec<Citation>, citation: Citation) {
    if !citations.iter().any(|existing| {
        existing.document_id == citation.document_id
            && existing.backend_record_id == citation.backend_record_id
            && existing.page == citation.page
            && existing.bbox == citation.bbox
    }) {
        citations.push(citation);
    }
}

fn aggregate_row_citations(row_citations: &[Vec<Citation>]) -> Vec<Citation> {
    let mut citations = Vec::new();
    for row in row_citations {
        for citation in row {
            push_citation(&mut citations, citation.clone());
        }
    }
    citations
}

pub(crate) fn apply_pipeline(
    output: &mut TerminalOutput,
    operators: &[PipelineOperator],
) -> Result<(), TerminalError> {
    let mut staged = output.clone();
    apply_pipeline_staged(&mut staged, operators)?;
    *output = staged;
    Ok(())
}

fn apply_pipeline_staged(
    output: &mut TerminalOutput,
    operators: &[PipelineOperator],
) -> Result<(), TerminalError> {
    if output.columns.iter().any(|c| c == "value") && !output.column_units.contains_key("value") {
        let units = output
            .rows
            .iter()
            .filter_map(|r| r.get("unit"))
            .filter(|u| !u.is_empty())
            .collect::<BTreeSet<_>>();
        if units.len() == 1 {
            output
                .column_units
                .insert("value".into(), (*units.first().expect("one unit")).clone());
        }
        if units.len() > 1 {
            output.column_units.insert("value".into(), "mixed".into());
        }
    }
    if output.row_citations.len() != output.rows.len() {
        return Err(TerminalError::Execution(
            "tool output did not carry row-aligned provenance".into(),
        ));
    }
    for operator in operators {
        let fields = match operator {
            PipelineOperator::Where { field, .. } | PipelineOperator::Sort { field, .. } => {
                std::slice::from_ref(field)
            }
            PipelineOperator::Select { fields } => fields.as_slice(),
            _ => &[],
        };
        for field in fields {
            if !output.columns.contains(field) {
                return Err(TerminalError::Execution(format!(
                    "Unknown pipeline column: {field}"
                )));
            }
        }
        match operator {
            PipelineOperator::Where {
                field,
                comparison,
                value,
            } => {
                let rows = std::mem::take(&mut output.rows);
                let sources = std::mem::take(&mut output.row_citations);
                for (row, row_sources) in rows.into_iter().zip(sources) {
                    if row
                        .get(field)
                        .is_some_and(|actual| compare_values(actual, value, *comparison))
                    {
                        output.rows.push(row);
                        output.row_citations.push(row_sources);
                    }
                }
            }
            PipelineOperator::Sort { field, descending } => {
                let mut aligned: Vec<_> = std::mem::take(&mut output.rows)
                    .into_iter()
                    .zip(std::mem::take(&mut output.row_citations))
                    .collect();
                aligned.sort_by(|(left, _), (right, _)| {
                    let order = compare_order(
                        left.get(field).map(String::as_str).unwrap_or_default(),
                        right.get(field).map(String::as_str).unwrap_or_default(),
                    );
                    if *descending { order.reverse() } else { order }
                });
                (output.rows, output.row_citations) = aligned.into_iter().unzip();
            }
            PipelineOperator::Limit { count } => {
                output.rows.truncate(*count as usize);
                output.row_citations.truncate(*count as usize);
            }
            PipelineOperator::Select { fields } => {
                for row in &mut output.rows {
                    row.retain(|field, _| fields.contains(field) || field == "provenance");
                }
                output.columns.retain(|field| fields.contains(field));
                output
                    .column_labels
                    .retain(|field, _| fields.contains(field));
                output
                    .column_units
                    .retain(|field, _| fields.contains(field));
                output
                    .column_provenance
                    .retain(|field, _| fields.contains(field));
            }
            PipelineOperator::Group { by, aggregates } => transform::group(output, by, aggregates)?,
            PipelineOperator::Bucket {
                field,
                unit,
                as_field,
            } => transform::bucket(output, field, *unit, as_field)?,
            PipelineOperator::Derive {
                field,
                op,
                as_field,
            } => transform::derive(output, field, *op, as_field)?,
            PipelineOperator::Chart | PipelineOperator::Table | PipelineOperator::Export => {}
        }
    }
    output.message = result_message(output.rows.len(), "result", "results");
    if operators
        .iter()
        .rev()
        .find_map(|op| match op {
            PipelineOperator::Chart => Some(true),
            PipelineOperator::Table => Some(false),
            _ => None,
        })
        .unwrap_or(false)
    {
        let planned = crate::charts::plan::plan(output, "Evidence chart", None)
            .map_err(TerminalError::Execution)?;
        output.chart = planned.chart;
        output.chart_note = Some(planned.reason);
    }
    Ok(())
}

fn compare_values(actual: &str, expected: &str, comparison: Comparison) -> bool {
    let order = compare_order(actual, expected);
    match comparison {
        Comparison::Equal => order == Ordering::Equal,
        Comparison::NotEqual => order != Ordering::Equal,
        Comparison::GreaterThan => order == Ordering::Greater,
        Comparison::GreaterThanOrEqual => order != Ordering::Less,
        Comparison::LessThan => order == Ordering::Less,
        Comparison::LessThanOrEqual => order != Ordering::Greater,
    }
}

fn compare_order(left: &str, right: &str) -> Ordering {
    match (
        crate::models::exact_value::Value::parse_result(left),
        crate::models::exact_value::Value::parse_result(right),
    ) {
        (Ok(left), Ok(right)) => left
            .compare(right)
            .expect("exact ordering has no arithmetic overflow"),
        // Keep numeric and categorical values in separate ordered groups.
        // A lexical fallback for mixed pairs makes 2 < 10 < 1a < 2.
        (Ok(_), Err(_)) => Ordering::Less,
        (Err(_), Ok(_)) => Ordering::Greater,
        (Err(_), Err(_)) => left.as_bytes().cmp(right.as_bytes()),
    }
}

fn result_message(count: usize, singular: &str, plural: &str) -> String {
    format!("{count} {}", if count == 1 { singular } else { plural })
}

fn verdict_name(verdict: Verdict) -> &'static str {
    match verdict {
        Verdict::Confirmed => "confirmed",
        Verdict::Contradicted => "contradicted",
        Verdict::Unsupported => "unsupported",
        Verdict::NotChecked => "not_checked",
    }
}

pub(crate) fn terminal_symbol(value: &str) -> String {
    if valid_public_symbol(value) {
        return value.to_ascii_uppercase();
    }
    let mut result = String::new();
    let mut separator = false;
    for character in value.trim().chars() {
        if character.is_alphanumeric() || "_.-".contains(character) {
            if separator && !result.is_empty() {
                result.push('_');
            }
            separator = false;
            result.extend(character.to_uppercase());
        } else {
            separator = true;
        }
    }
    result
}

fn parse_command(input: &str) -> Result<TerminalCommand, TerminalError> {
    let tokens: Vec<&str> = input.split_whitespace().collect();
    if tokens.len() < 2 {
        return Err(TerminalError::Parse(
            "command requires a scope and mnemonic".into(),
        ));
    }
    let upper: Vec<String> = tokens
        .iter()
        .map(|token| token.to_ascii_uppercase())
        .collect();
    if matches!(
        upper[0].as_str(),
        "SQL" | "EVAL" | "EXEC" | "BASH" | "SHELL"
    ) {
        return Err(TerminalError::Unsupported(upper[0].clone()));
    }
    let (subject, mnemonic, arguments) = if is_mnemonic(&upper[0]) {
        (upper[1].clone(), upper[0].as_str(), &upper[2..])
    } else {
        (upper[0].clone(), upper[1].as_str(), &upper[2..])
    };
    let raw_subject = if is_mnemonic(&upper[0]) {
        tokens[1]
    } else {
        tokens[0]
    };
    let raw_arguments = &tokens[2..];
    if matches!(mnemonic, "TRACE" | "WHY" | "DIFF" | "VERIFY") {
        validate_reference(raw_subject)?;
    } else {
        validate_symbol(&subject)?;
    }
    match mnemonic {
        "DATASET" if arguments.len() == 1 => {
            let dataset = Uuid::parse_str(raw_arguments[0]).map_err(|_| {
                TerminalError::Parse("DATASET requires an imported dataset UUID".into())
            })?;
            Ok(TerminalCommand::Dataset {
                entity: subject,
                dataset: dataset.to_string(),
            })
        }
        "CHECK" if arguments.len() <= 1 => {
            if let Some(suite) = arguments.first() {
                validate_field(suite)?;
            }
            Ok(TerminalCommand::Check {
                portfolio: subject,
                suite: arguments.first().map(|s| s.to_ascii_lowercase()),
            })
        }
        "RECON" if (1..=2).contains(&arguments.len()) => {
            let model = arguments[0].to_ascii_lowercase();
            if crate::models::registry::lookup(&model).is_none() {
                return Err(TerminalError::Parse(format!(
                    "unknown canonical model {model}"
                )));
            }
            if let Some(period) = arguments.get(1) {
                validate_reference(period)?;
            }
            Ok(TerminalCommand::Reconcile {
                entity: subject,
                model,
                period: arguments.get(1).cloned(),
            })
        }
        "SOURCES" if arguments.is_empty() => Ok(TerminalCommand::Sources { entity: subject }),
        "FRESH" if arguments.is_empty() => Ok(TerminalCommand::Fresh { portfolio: subject }),
        "TRACE" | "WHY" => {
            let check_run_id = if arguments.is_empty() {
                None
            } else if arguments.len() == 2 && arguments[0] == "--RUN" {
                Uuid::parse_str(raw_arguments[1]).map_err(|_| {
                    TerminalError::Parse("--run requires a saved check or workflow UUID".into())
                })?;
                Some(raw_arguments[1].into())
            } else {
                return Err(TerminalError::Parse(format!(
                    "{mnemonic} accepts only an optional --run <saved-run-id>"
                )));
            };
            if mnemonic == "TRACE" {
                Ok(TerminalCommand::Trace {
                    cell_ref: raw_subject.into(),
                    check_run_id,
                })
            } else {
                Ok(TerminalCommand::Why {
                    finding_fingerprint: raw_subject.into(),
                    check_run_id,
                })
            }
        }
        "VERIFY" if arguments.is_empty() => Ok(TerminalCommand::Verify {
            document: raw_subject.into(),
        }),
        "DIFF" if arguments.len() == 1 => {
            Uuid::parse_str(raw_subject)
                .and_then(|_| Uuid::parse_str(raw_arguments[0]))
                .map_err(|_| TerminalError::Parse("DIFF requires two saved run IDs".into()))?;
            Ok(TerminalCommand::Diff {
                run_a: raw_subject.into(),
                run_b: raw_arguments[0].into(),
            })
        }
        "DES" if arguments.is_empty() => Ok(TerminalCommand::Description { entity: subject }),
        "FA" if arguments.len() <= 1 => Ok(TerminalCommand::FinancialAnalysis {
            entity: subject,
            period: arguments.first().cloned(),
        }),
        "CP" if arguments.is_empty() => Ok(TerminalCommand::Counterparties { entity: subject }),
        "VS" if arguments.len() == 1 => {
            validate_symbol(&arguments[0])?;
            Ok(TerminalCommand::Compare {
                left: subject,
                right: arguments[0].clone(),
            })
        }
        "CYCLE" if arguments.is_empty() => {
            Ok(TerminalCommand::CircularRevenue { portfolio: subject })
        }
        "CONC" => Ok(TerminalCommand::Concentration {
            portfolio: subject,
            threshold: parse_threshold(arguments)?,
        }),
        "COVERAGE" if arguments.is_empty() => Ok(TerminalCommand::Coverage { portfolio: subject }),
        "REPORT" if arguments.len() <= 1 => Ok(TerminalCommand::Report {
            portfolio: subject,
            period: arguments.first().cloned(),
        }),
        "DOC" if (1..=2).contains(&arguments.len()) => {
            validate_symbol(&arguments[0])?;
            let page = arguments
                .get(1)
                .map(|value| {
                    value
                        .strip_prefix('P')
                        .ok_or_else(|| TerminalError::Parse("page must use P<number>".into()))?
                        .parse::<u32>()
                        .map_err(|_| TerminalError::Parse("page must use P<number>".into()))
                })
                .transpose()?;
            Ok(TerminalCommand::Document {
                entity: subject,
                document: arguments[0].clone(),
                page,
            })
        }
        _ => Err(TerminalError::Unsupported(mnemonic.into())),
    }
}

fn parse_operator(input: &str) -> Result<PipelineOperator, TerminalError> {
    let tokens: Vec<&str> = input.split_ascii_whitespace().collect();
    let Some(name) = tokens.first().map(|value| value.to_ascii_lowercase()) else {
        return Err(TerminalError::Parse("empty operator".into()));
    };
    match (name.as_str(), &tokens[1..]) {
        ("where", [field, comparison, value]) => {
            validate_field(field)?;
            validate_literal(value)?;
            Ok(PipelineOperator::Where {
                field: (*field).into(),
                comparison: parse_comparison(comparison)?,
                value: (*value).into(),
            })
        }
        ("sort", [field]) => {
            validate_field(field)?;
            Ok(PipelineOperator::Sort {
                field: (*field).into(),
                descending: false,
            })
        }
        ("sort", [field, direction]) if direction.eq_ignore_ascii_case("desc") => {
            validate_field(field)?;
            Ok(PipelineOperator::Sort {
                field: (*field).into(),
                descending: true,
            })
        }
        ("sort", [field, direction]) if direction.eq_ignore_ascii_case("asc") => {
            validate_field(field)?;
            Ok(PipelineOperator::Sort {
                field: (*field).into(),
                descending: false,
            })
        }
        ("limit", [count]) => {
            let count = count
                .parse::<u32>()
                .map_err(|_| TerminalError::Parse("limit must be an integer".into()))?;
            if count == 0 || count > 1_000 {
                return Err(TerminalError::Parse(
                    "limit must be between 1 and 1000".into(),
                ));
            }
            Ok(PipelineOperator::Limit { count })
        }
        ("select", [fields]) => {
            let fields = fields
                .split(',')
                .map(|field| {
                    validate_field(field)?;
                    Ok(field.to_owned())
                })
                .collect::<Result<Vec<_>, TerminalError>>()?;
            Ok(PipelineOperator::Select { fields })
        }
        ("group", arguments) if arguments.len() >= 5 && (arguments.len() - 1) % 4 == 0 => {
            let by = arguments[0]
                .split(',')
                .map(str::to_owned)
                .collect::<Vec<_>>();
            if by.iter().any(|v| !transform::identifier(v)) {
                return Err(TerminalError::Parse("group requires identifiers".into()));
            }
            let aggregates = arguments[1..]
                .chunks_exact(4)
                .map(|a| {
                    if a[2] != "as" || !transform::identifier(a[1]) || !transform::identifier(a[3])
                    {
                        return Err(TerminalError::Parse(
                            "aggregate syntax: sum|avg|min|max|count field as alias".into(),
                        ));
                    }
                    let op = match a[0] {
                        "sum" => AggregateOp::Sum,
                        "avg" => AggregateOp::Avg,
                        "min" => AggregateOp::Min,
                        "max" => AggregateOp::Max,
                        "count" => AggregateOp::Count,
                        _ => return Err(TerminalError::Parse("unknown aggregate".into())),
                    };
                    Ok(Aggregate {
                        field: a[1].into(),
                        op,
                        as_field: a[3].into(),
                    })
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok(PipelineOperator::Group { by, aggregates })
        }
        ("bucket", [field, unit, "as", as_field])
            if transform::identifier(field) && transform::identifier(as_field) =>
        {
            let unit = match *unit {
                "day" => DateUnit::Day,
                "week" => DateUnit::Week,
                "month" => DateUnit::Month,
                "quarter" => DateUnit::Quarter,
                "year" => DateUnit::Year,
                _ => return Err(TerminalError::Parse("unknown date bucket".into())),
            };
            Ok(PipelineOperator::Bucket {
                field: (*field).into(),
                unit,
                as_field: (*as_field).into(),
            })
        }
        ("derive", [field, op, "as", as_field])
            if transform::identifier(field) && transform::identifier(as_field) =>
        {
            let op = match *op {
                "percent_of_total" => DerivedOp::PercentOfTotal,
                "percent_change" => DerivedOp::PercentChange,
                _ => return Err(TerminalError::Parse("unknown derived operation".into())),
            };
            Ok(PipelineOperator::Derive {
                field: (*field).into(),
                op,
                as_field: (*as_field).into(),
            })
        }
        ("chart", []) => Ok(PipelineOperator::Chart),
        ("table", []) => Ok(PipelineOperator::Table),
        ("export", []) => Ok(PipelineOperator::Export),
        _ => Err(TerminalError::Unsupported(format!(
            "pipeline operator {name}"
        ))),
    }
}

fn validate_input(input: &str) -> Result<(), TerminalError> {
    let trimmed = input.trim();
    if trimmed.is_empty() || trimmed.len() > 500 || trimmed.contains(['\0', '\r', '\n']) {
        return Err(TerminalError::Parse(
            "command must be 1-500 single-line bytes".into(),
        ));
    }
    for forbidden in [
        ";", "&&", "||", "$", "`", "\\", "../", "..\\", "{", "}", "(", ")",
    ] {
        if trimmed.contains(forbidden) {
            return Err(TerminalError::UnsafeInput(forbidden.into()));
        }
    }
    Ok(())
}

fn validate_symbol(value: &str) -> Result<(), TerminalError> {
    if valid_public_symbol(value) {
        return Ok(());
    }
    if value.is_empty()
        || value.len() > 80
        || !value
            .chars()
            .all(|character| character.is_alphanumeric() || "_.-".contains(character))
    {
        return Err(TerminalError::Parse(format!(
            "invalid scope or entity {value}"
        )));
    }
    Ok(())
}

fn validate_reference(value: &str) -> Result<(), TerminalError> {
    if value.is_empty()
        || value.len() > 180
        || !value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.:-/".contains(&b))
    {
        Err(TerminalError::Parse(
            "reference must be a stored identifier".into(),
        ))
    } else {
        Ok(())
    }
}
fn validate_field(value: &str) -> Result<(), TerminalError> {
    if value.is_empty()
        || value.len() > 80
        || !value
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '_')
    {
        return Err(TerminalError::Parse(format!("invalid field {value}")));
    }
    Ok(())
}

fn validate_literal(value: &str) -> Result<(), TerminalError> {
    if value.is_empty()
        || value.len() > 100
        || !value
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "_.:%+-".contains(character))
    {
        return Err(TerminalError::Parse("invalid filter literal".into()));
    }
    Ok(())
}

fn parse_threshold(arguments: &[String]) -> Result<Option<String>, TerminalError> {
    match arguments {
        [] => Ok(None),
        [flag, value] if flag == "--THRESHOLD" => {
            validate_literal(value)?;
            Ok(Some(value.clone()))
        }
        _ => Err(TerminalError::Parse(
            "CONC accepts only --threshold <exact-value>".into(),
        )),
    }
}

fn parse_comparison(value: &str) -> Result<Comparison, TerminalError> {
    match value {
        "=" | "==" => Ok(Comparison::Equal),
        "!=" => Ok(Comparison::NotEqual),
        ">" => Ok(Comparison::GreaterThan),
        ">=" => Ok(Comparison::GreaterThanOrEqual),
        "<" => Ok(Comparison::LessThan),
        "<=" => Ok(Comparison::LessThanOrEqual),
        _ => Err(TerminalError::Parse("unknown comparison operator".into())),
    }
}

fn run_argument(id: &Option<String>) -> String {
    id.as_ref()
        .map(|id| format!(" --run {id}"))
        .unwrap_or_default()
}

fn canonical_text(command: &TerminalCommand, pipeline: &[PipelineOperator]) -> String {
    let base = match command {
        TerminalCommand::Dataset { entity, dataset } => format!("{entity} DATASET {dataset}"),
        TerminalCommand::Check { portfolio, suite } => {
            format!("{portfolio} CHECK{}", optional_argument(suite))
        }
        TerminalCommand::Reconcile {
            entity,
            model,
            period,
        } => format!("{entity} RECON {model}{}", optional_argument(period)),
        TerminalCommand::Sources { entity } => format!("{entity} SOURCES"),
        TerminalCommand::Fresh { portfolio } => format!("{portfolio} FRESH"),
        TerminalCommand::Trace {
            cell_ref,
            check_run_id,
        } => format!("TRACE {cell_ref}{}", run_argument(check_run_id)),
        TerminalCommand::Why {
            finding_fingerprint,
            check_run_id,
        } => format!("WHY {finding_fingerprint}{}", run_argument(check_run_id)),
        TerminalCommand::Diff { run_a, run_b } => format!("DIFF {run_a} {run_b}"),
        TerminalCommand::Verify { document } => format!("{document} VERIFY"),
        TerminalCommand::Description { entity } => format!("{entity} DES"),
        TerminalCommand::FinancialAnalysis { entity, period } => {
            format!("{entity} FA{}", optional_argument(period))
        }
        TerminalCommand::Counterparties { entity } => format!("{entity} CP"),
        TerminalCommand::Compare { left, right } => format!("{left} VS {right}"),
        TerminalCommand::CircularRevenue { portfolio } => format!("{portfolio} CYCLE"),
        TerminalCommand::Concentration {
            portfolio,
            threshold,
        } => format!(
            "{portfolio} CONC{}",
            threshold
                .as_ref()
                .map(|value| format!(" --threshold {value}"))
                .unwrap_or_default()
        ),
        TerminalCommand::Coverage { portfolio } => format!("{portfolio} COVERAGE"),
        TerminalCommand::Report { portfolio, period } => {
            format!("{portfolio} REPORT{}", optional_argument(period))
        }
        TerminalCommand::Document {
            entity,
            document,
            page,
        } => format!(
            "{entity} DOC {document}{}",
            page.map(|value| format!(" P{value}")).unwrap_or_default()
        ),
    };
    pipeline.iter().fold(base, |text, operator| {
        format!("{text} | {}", operator_text(operator))
    })
}

pub(crate) fn operator_text(operator: &PipelineOperator) -> String {
    match operator {
        PipelineOperator::Where {
            field,
            comparison,
            value,
        } => format!("where {field} {} {value}", comparison_text(*comparison)),
        PipelineOperator::Sort { field, descending } => {
            format!("sort {field} {}", if *descending { "desc" } else { "asc" })
        }
        PipelineOperator::Limit { count } => format!("limit {count}"),
        PipelineOperator::Select { fields } => format!("select {}", fields.join(",")),
        PipelineOperator::Group { by, aggregates } => format!(
            "group {} {}",
            by.join(","),
            aggregates
                .iter()
                .map(|a| format!(
                    "{} {} as {}",
                    match a.op {
                        AggregateOp::Sum => "sum",
                        AggregateOp::Avg => "avg",
                        AggregateOp::Min => "min",
                        AggregateOp::Max => "max",
                        AggregateOp::Count => "count",
                    },
                    a.field,
                    a.as_field
                ))
                .collect::<Vec<_>>()
                .join(" ")
        ),
        PipelineOperator::Bucket {
            field,
            unit,
            as_field,
        } => format!(
            "bucket {field} {} as {as_field}",
            match unit {
                DateUnit::Day => "day",
                DateUnit::Week => "week",
                DateUnit::Month => "month",
                DateUnit::Quarter => "quarter",
                DateUnit::Year => "year",
            }
        ),
        PipelineOperator::Derive {
            field,
            op,
            as_field,
        } => format!(
            "derive {field} {} as {as_field}",
            match op {
                DerivedOp::PercentOfTotal => "percent_of_total",
                DerivedOp::PercentChange => "percent_change",
            }
        ),
        PipelineOperator::Chart => "chart".into(),
        PipelineOperator::Table => "table".into(),
        PipelineOperator::Export => "export".into(),
    }
}

fn comparison_text(comparison: Comparison) -> &'static str {
    match comparison {
        Comparison::Equal => "=",
        Comparison::NotEqual => "!=",
        Comparison::GreaterThan => ">",
        Comparison::GreaterThanOrEqual => ">=",
        Comparison::LessThan => "<",
        Comparison::LessThanOrEqual => "<=",
    }
}

fn command_scopes(command: &TerminalCommand) -> Vec<&str> {
    match command {
        TerminalCommand::Check { portfolio, .. } | TerminalCommand::Fresh { portfolio } => {
            vec![portfolio]
        }
        TerminalCommand::Reconcile { entity, .. } | TerminalCommand::Sources { entity } => {
            vec![entity]
        }
        TerminalCommand::Trace { .. }
        | TerminalCommand::Why { .. }
        | TerminalCommand::Diff { .. }
        | TerminalCommand::Verify { .. } => vec![],
        TerminalCommand::Dataset { entity, .. }
        | TerminalCommand::Description { entity }
        | TerminalCommand::FinancialAnalysis { entity, .. }
        | TerminalCommand::Counterparties { entity }
        | TerminalCommand::Document { entity, .. } => vec![entity],
        TerminalCommand::Compare { left, right } => vec![left, right],
        TerminalCommand::CircularRevenue { portfolio }
        | TerminalCommand::Concentration { portfolio, .. }
        | TerminalCommand::Coverage { portfolio }
        | TerminalCommand::Report { portfolio, .. } => vec![portfolio],
    }
}

fn command_period(command: &TerminalCommand) -> Option<String> {
    match command {
        TerminalCommand::FinancialAnalysis { period, .. }
        | TerminalCommand::Reconcile { period, .. }
        | TerminalCommand::Report { period, .. } => period.clone(),
        _ => None,
    }
}

fn detector_manifest_parts(
    portfolio: &str,
    detector: &str,
    threshold: Option<&str>,
    block: BlockType,
) -> (String, BindingTool, BTreeMap<String, String>, BlockType) {
    let mut params = BTreeMap::from([("detector".into(), detector.into())]);
    if let Some(threshold) = threshold {
        params.insert("threshold".into(), threshold.into());
    }
    (portfolio.into(), BindingTool::RunDetector, params, block)
}

fn optional_argument(value: &Option<String>) -> String {
    value
        .as_ref()
        .map(|value| format!(" {value}"))
        .unwrap_or_default()
}

fn is_mnemonic(value: &str) -> bool {
    matches!(
        value,
        "DATASET"
            | "DES"
            | "FA"
            | "CP"
            | "VS"
            | "CYCLE"
            | "CONC"
            | "COVERAGE"
            | "REPORT"
            | "DOC"
            | "CHECK"
            | "RECON"
            | "SOURCES"
            | "TRACE"
            | "FRESH"
            | "DIFF"
            | "WHY"
            | "VERIFY"
    )
}

pub fn is_integrity(command: &TerminalCommand) -> bool {
    matches!(
        command,
        TerminalCommand::Check { .. }
            | TerminalCommand::Reconcile { .. }
            | TerminalCommand::Sources { .. }
            | TerminalCommand::Trace { .. }
            | TerminalCommand::Fresh { .. }
            | TerminalCommand::Diff { .. }
            | TerminalCommand::Why { .. }
            | TerminalCommand::Verify { .. }
            | TerminalCommand::Coverage { .. }
    )
}
pub fn public_integrity(command: &TerminalCommand, reference: Option<&Database>) -> bool {
    if !is_integrity(command) {
        return false;
    }
    if command_scopes(command)
        .iter()
        .any(|s| valid_public_symbol(s))
    {
        return true;
    }
    reference.is_some_and(|db| {
        super::integrity_terminal::has_public_reference(db, command).unwrap_or(false)
    })
}
pub(crate) fn authorize_scope(
    database: &Database,
    thread_scope: &str,
    scope: &str,
) -> Result<(), TerminalError> {
    let access = terminal_access(database, thread_scope)?;
    let parsed = parse(&format!("{} DES", terminal_symbol(scope)))?;
    dispatch(&parsed, &access).map(|_| ())
}

#[derive(Debug, thiserror::Error)]
pub enum TerminalError {
    #[error("terminal command could not be parsed: {0}")]
    Parse(String),
    #[error("terminal input contained a forbidden sequence: {0}")]
    UnsafeInput(String),
    #[error("terminal command is not supported: {0}")]
    Unsupported(String),
    #[error("terminal scope is not authorized: {0}")]
    ScopeDenied(String),
    #[error(
        "the portfolio is empty; import a workbook or enter portfolio entities before querying this subject"
    )]
    EmptyPortfolio,
    #[error("terminal tool permission was refused: {0}")]
    Permission(String),
    #[error("terminal thread {0} was not found")]
    ThreadNotFound(Uuid),
    #[error("terminal block {0} was not found")]
    BlockNotFound(Uuid),
    #[error("run preflight and complete detector review before using this command")]
    PreflightRequired,
    #[error("terminal execution failed: {0}")]
    Execution(String),
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;
    use crate::contracts::{DocumentScope, FollowUpAction, NewThreadInput, ThreadKind};
    use crate::index::ingest::{ChunkInput, DocumentInput, ingest_document};

    #[test]
    fn receipt_numeric_classification_preserves_exact_results_and_excludes_identifiers() {
        for value in [
            "2/3",
            "-1/30000000000000000000000000000",
            "158456325028528675187087900670",
            "10000000000000000000000000000.00001",
            "1,000.00001",
            "(1,000.00001)",
            "0.125%",
        ] {
            assert!(is_receiptable_numeric("value", value), "{value}");
        }
        for value in [
            "1/0",
            "1/-3",
            "1/2/3",
            "1,2",
            "1.2,000",
            "NaN",
            "1e3",
            "3%%",
            "340282366920938463463374607431768211455",
        ] {
            assert!(!is_receiptable_numeric("value", value), "{value}");
        }
        for field in [
            "comparison_with",
            "selected_claim",
            "claim_id",
            "Period",
            "Scale",
            "From",
            "To",
            "entity",
            "counterparty",
        ] {
            assert!(!is_receiptable_numeric(field, "2025"), "{field}");
        }
        assert!(crate::models::exact_value::Value::parse("2/3").is_err());
    }

    #[test]
    fn fresh_profile_empty_results_name_the_missing_precondition() {
        let database = Database::open_in_memory().unwrap();
        let thread = super::super::threads::create(
            &database,
            NewThreadInput {
                title: "Readiness".into(),
                kind: ThreadKind::Terminal,
                scope: "CORE".into(),
                period: None,
            },
        )
        .unwrap();
        let block = execute_and_persist(&database, thread.id, "CORE FA", "CORE FA").unwrap();
        assert_eq!(
            block.output.next_action,
            Some(TerminalNextAction::ImportPortfolio)
        );
        assert!(block.output.reason.unwrap().contains("portfolio is empty"));
        assert!(matches!(
            execute_and_persist(&database, thread.id, "OTHER FA", "OTHER FA"),
            Err(TerminalError::EmptyPortfolio)
        ));
        database.with_connection(|connection| {
            connection.execute("INSERT INTO entities(id, kind, canonical_name, in_portfolio) VALUES ('alpha', 'company', 'Alpha', 1)", [])?;
            Ok(())
        }).unwrap();
        assert!(matches!(
            execute_and_persist(&database, thread.id, "OTHER FA", "OTHER FA"),
            Err(TerminalError::ScopeDenied(_))
        ));
        for (command, action, expected) in [
            ("CORE FA", TerminalNextAction::SyncSources, "No facts"),
            (
                "CORE DES",
                TerminalNextAction::IndexDocuments,
                "No documents",
            ),
            (
                "CORE CP",
                TerminalNextAction::SyncSources,
                "No indexed relationships",
            ),
            (
                "CORE CYCLE",
                TerminalNextAction::RunDetection,
                "No completed detection run",
            ),
            (
                "CORE CONC",
                TerminalNextAction::RunDetection,
                "No completed detection run",
            ),
            (
                "CORE REPORT",
                TerminalNextAction::RunDetection,
                "No completed detection run",
            ),
        ] {
            let block = execute_and_persist(&database, thread.id, command, command).unwrap();
            assert!(block.output.rows.is_empty());
            assert_eq!(block.output.next_action, Some(action), "{command}");
            assert!(block.output.reason.unwrap().contains(expected), "{command}");
        }
        assert_eq!(list_blocks(&database, thread.id).unwrap().len(), 7);
    }

    #[test]
    fn entity_first_and_verb_first_commands_share_a_canonical_form() {
        let entity_first = parse("NORTHERN CYCLE").unwrap();
        let verb_first = parse("cycle northern").unwrap();
        assert_eq!(entity_first, verb_first);
        assert_eq!(entity_first.canonical_text, "NORTHERN CYCLE");
        for (a, b) in [
            ("ACME CHECK quarterly_close", "check acme quarterly_close"),
            (
                "ACME RECON income_statement.revenue FY2025",
                "recon acme income_statement.revenue FY2025",
            ),
            ("ACME SOURCES", "sources acme"),
            ("PORTFOLIO FRESH", "fresh portfolio"),
            ("claim:Abc TRACE", "TRACE claim:Abc"),
            ("sha256:aBc WHY", "WHY sha256:aBc"),
            ("document-AbC VERIFY", "verify document-AbC"),
            (
                "00000000-0000-0000-0000-000000000000 DIFF 00000000-0000-0000-0000-000000000001",
                "DIFF 00000000-0000-0000-0000-000000000000 00000000-0000-0000-0000-000000000001",
            ),
        ] {
            assert_eq!(parse(a).unwrap(), parse(b).unwrap());
        }
    }

    #[test]
    fn private_dataset_commands_never_route_to_public_connectors() {
        let id = "00000000-0000-0000-0000-000000000001";
        let parsed = parse(&format!("SEC:AAPL DATASET {id}")).unwrap();
        assert!(matches!(parsed.canonical, TerminalCommand::Dataset { .. }));
        assert!(public_query(&parsed.canonical).is_none());
    }

    #[test]
    fn terminal_rejects_shell_sql_eval_and_metacharacter_injection() {
        for input in [
            "SQL SELECT * FROM facts",
            "eval 1+1",
            "NORTHERN CYCLE; whoami",
            "NORTHERN CYCLE && curl example.com",
            "NORTHERN CYCLE | powershell -c calc",
            "ACME DOC ../secret P1",
            "ACME DES `whoami`",
            "ACME DES $(whoami)",
        ] {
            assert!(parse(input).is_err(), "accepted unsafe input: {input}");
        }
    }

    #[test]
    fn pipeline_operators_are_closed_and_never_accept_expressions() {
        let parsed =
            parse("NORTHERN CYCLE | where value > 100M | sort severity desc | limit 5").unwrap();
        assert_eq!(parsed.pipeline.len(), 3);
        assert!(parse("NORTHERN CYCLE | map value*2").is_err());
        assert!(parse("NORTHERN CYCLE | where value > 1 + 1").is_err());
        assert!(parse("NORTHERN CYCLE | sort severity;drop").is_err());
    }

    #[test]
    fn pipeline_sort_filter_and_limit_keep_provenance_aligned_to_rows() {
        let source = |id: &str| Citation {
            document_id: id.into(),
            backend_record_id: format!("record-{id}"),
            page: 1,
            bbox: BBox {
                x1: 0.1,
                y1: 0.2,
                x2: 0.3,
                y2: 0.4,
            },
            record_as_of: Utc::now(),
        };
        let mut output = TerminalOutput {
            export_block_reason: None,
            column_labels: Default::default(),
            column_provenance: BTreeMap::new(),
            column_units: BTreeMap::new(),
            chart: None,
            chart_note: None,
            reason: None,
            next_action: None,
            columns: vec!["value".into()],
            rows: vec![
                BTreeMap::from([("value".into(), "20".into())]),
                BTreeMap::from([("value".into(), "10".into())]),
            ],
            row_citations: vec![vec![source("doc-20")], vec![source("doc-10")]],
            message: "2 results".into(),
        };
        apply_pipeline(
            &mut output,
            &[
                PipelineOperator::Where {
                    field: "value".into(),
                    comparison: Comparison::GreaterThanOrEqual,
                    value: "10".into(),
                },
                PipelineOperator::Sort {
                    field: "value".into(),
                    descending: false,
                },
                PipelineOperator::Limit { count: 1 },
            ],
        )
        .unwrap();
        assert_eq!(output.rows[0]["value"], "10");
        assert_eq!(output.row_citations[0][0].document_id, "doc-10");
        assert_eq!(
            aggregate_row_citations(&output.row_citations)[0].document_id,
            "doc-10"
        );
    }

    #[test]
    fn prompt_view_uses_the_same_cited_block_model_and_refuses_unsupported_visuals() {
        let database = Database::open_in_memory().unwrap();
        let thread = super::super::threads::create(
            &database,
            NewThreadInput {
                title: "Financial evidence view".into(),
                kind: ThreadKind::View,
                scope: "Northern Portfolio".into(),
                period: Some("FY2025".into()),
            },
        )
        .unwrap();
        database
            .with_connection(|connection| {
                connection.execute(
                    "INSERT INTO entities (id, kind, canonical_name, in_portfolio)
                     VALUES ('acme', 'company', 'Acme Company', 1)",
                    [],
                )?;
                connection.execute(
                    "INSERT INTO documents (
                        id, source, company_id, backend_record_id, content_hash, fetched_at
                     ) VALUES ('doc-acme', 'local', 'acme', 'doc-acme', 'sha256:doc', 100)",
                    [],
                )?;
                connection.execute(
                    "INSERT INTO facts (
                        backend_record_id, company_id, metric, period, value, unit,
                        source_document_id, source_page, source_bbox, fetched_at,
                        adapter_id, adapter_version, provenance, analyst_source
                     ) VALUES (
                        'fact-acme', 'acme', 'revenue', 'FY2025', '412', 'SARm',
                        'doc-acme', 7, '{\"x1\":0.1,\"y1\":0.2,\"x2\":0.8,\"y2\":0.3}',
                        100, 'fixture', '1', 'sourced', NULL
                     )",
                    [],
                )?;
                Ok(())
            })
            .unwrap();

        let planned = plan_prompt_view(
            &database,
            thread.id,
            "Show the financial facts for this period",
        )
        .unwrap();
        let artifact = planned.artifact.unwrap();
        let block = planned.block.unwrap();
        assert!(!artifact.reportable);
        assert!(artifact.receipt.is_none());
        assert_eq!(artifact.manifest, block.manifest);
        assert_eq!(block.output.rows[0]["value"], "412");
        assert_eq!(
            block.output.row_citations[0][0].backend_record_id,
            "fact-acme"
        );
        assert_eq!(list_blocks(&database, thread.id).unwrap(), vec![block]);
        let stored_manifest: Option<String> = database
            .with_connection(|connection| {
                connection.query_row(
                    "SELECT manifest FROM threads WHERE id = ?1",
                    params![thread.id.to_string()],
                    |row| row.get(0),
                )
            })
            .unwrap();
        assert!(stored_manifest.is_some());

        let unsupported = plan_prompt_view(
            &database,
            thread.id,
            "Turn this into a heatmap and email it",
        )
        .unwrap();
        assert!(unsupported.artifact.is_none());
        assert!(unsupported.block.is_none());
        assert!(unsupported.explanation.contains("read-only"));
        assert!(unsupported.suggested_alternative.is_some());
        assert_eq!(list_blocks(&database, thread.id).unwrap().len(), 1);
        let chart = plan_prompt_view(
            &database,
            thread.id,
            "Show a financial chart for this period",
        )
        .unwrap()
        .block
        .unwrap();
        assert!(matches!(
            chart.canonical.pipeline.last(),
            Some(PipelineOperator::Chart)
        ));
        assert!(chart.output.chart.is_some());
        assert_eq!(chart.output.rows[0]["value"], "412");
    }

    #[test]
    fn dispatch_refuses_an_unauthorized_scope_before_tool_execution() {
        let parsed = parse("SOUTHERN CYCLE").unwrap();
        let access = TerminalAccess {
            public_scopes: public_scopes(),
            scopes: BTreeSet::from(["NORTHERN".into()]),
        };
        assert!(matches!(
            dispatch(&parsed, &access),
            Err(TerminalError::ScopeDenied(scope)) if scope == "SOUTHERN"
        ));
    }

    #[test]
    fn document_tool_uses_live_hybrid_retrieval_with_row_provenance() {
        let database = Database::open_in_memory().unwrap();
        database
            .with_connection(|connection| {
                connection.execute(
                    "INSERT INTO entities (id, kind, canonical_name, in_portfolio)
                     VALUES ('acme', 'company', 'ACME Company', 1)",
                    [],
                )?;
                Ok(())
            })
            .unwrap();
        for (id, text) in [
            ("acme-source", "ACME CR-77891 covenant disclosure"),
            ("other-source", "unrelated board biography"),
        ] {
            ingest_document(
                &database,
                &DocumentInput {
                    id: id.into(),
                    source: "local".into(),
                    company_id: Some("acme".into()),
                    relative_path: None,
                    backend_record_id: Some(format!("record-{id}")),
                    raw_content: text.as_bytes().to_vec(),
                    page_count: Some(1),
                    fetched_at: 100,
                    chunks: vec![ChunkInput {
                        text: text.into(),
                        page: Some(1),
                        bbox: Some(BBox {
                            x1: 0.1,
                            y1: 0.2,
                            x2: 0.8,
                            y2: 0.3,
                        }),
                        section: None,
                        token_count: None,
                    }],
                },
                &DeterministicLocalEmbedder,
            )
            .unwrap();
        }

        let attached_thread = super::super::threads::create(
            &database,
            NewThreadInput {
                title: "Attached sources".into(),
                kind: ThreadKind::View,
                scope: "Northern Portfolio".into(),
                period: None,
            },
        )
        .unwrap();
        let unrelated_thread = super::super::threads::create(
            &database,
            NewThreadInput {
                title: "Other thread".into(),
                kind: ThreadKind::View,
                scope: "Northern Portfolio".into(),
                period: None,
            },
        )
        .unwrap();
        database
            .with_connection(|connection| {
                for document_id in ["acme-source", "other-source"] {
                    connection.execute(
                        "INSERT INTO thread_documents (thread_id, document_id, attached_at)
                         VALUES (?1, ?2, 100)",
                        params![attached_thread.id.to_string(), document_id],
                    )?;
                }
                Ok(())
            })
            .unwrap();

        let (output, citations) = query_documents(
            &database,
            attached_thread.id,
            "Northern Portfolio",
            "entity:ACME",
        )
        .unwrap();
        assert_eq!(output.rows[0]["document_id"], "acme-source");
        assert_eq!(output.rows[0]["retrieval"], "hybrid");
        assert!(output.message.contains("hybrid lexical + local vector"));
        assert_eq!(
            output.row_citations[0][0].backend_record_id,
            "record-acme-source"
        );
        assert_eq!(citations[0], output.row_citations[0][0]);
        let (unrelated, _) = query_documents(
            &database,
            unrelated_thread.id,
            "Northern Portfolio",
            "entity:ACME",
        )
        .unwrap();
        assert!(unrelated.rows.is_empty());
    }

    #[test]
    fn pinned_terminal_block_reuses_the_exact_view_manifest() {
        let parsed = parse("NORTHERN CONC --threshold 0.4").unwrap();
        let manifest = block_manifest(&parsed);
        let block = TerminalBlock {
            id: Uuid::new_v4(),
            input: "which companies depend on one customer?".into(),
            canonical: parsed,
            manifest: manifest.clone(),
            output: TerminalOutput {
                export_block_reason: None,
                column_labels: Default::default(),
                column_provenance: BTreeMap::new(),
                column_units: BTreeMap::new(),
                chart: None,
                chart_note: None,
                reason: None,
                next_action: None,
                columns: Vec::new(),
                rows: Vec::new(),
                row_citations: Vec::new(),
                message: "0 results".into(),
            },
            citations: Vec::new(),
            fingerprint: "sha256:block".into(),
            duration_ms: 14,
            status: TerminalBlockStatus::Completed,
            follow_ups: Vec::new(),
            created_at: Utc::now(),
        };
        assert_eq!(pin_block(&block), manifest);
    }

    #[test]
    fn executed_blocks_are_cited_persisted_and_pinnable() {
        let database = Database::open_in_memory().unwrap();
        let thread = super::super::threads::create(
            &database,
            NewThreadInput {
                title: "Financial review".into(),
                kind: ThreadKind::Terminal,
                scope: "Northern Portfolio".into(),
                period: Some("FY2025".into()),
            },
        )
        .unwrap();
        database
            .with_connection(|connection| {
                connection.execute(
                    "INSERT INTO documents (
                        id, source, company_id, relative_path, backend_record_id,
                        content_hash, fetched_at
                     ) VALUES (
                        'doc-acme', 'local', 'acme', NULL, 'backend-doc-acme',
                        'sha256:doc', 100
                     )",
                    [],
                )?;
                connection.execute(
                    "INSERT INTO entities (
                        id, kind, canonical_name, in_portfolio
                     ) VALUES ('acme', 'company', 'Acme Company', 1)",
                    [],
                )?;
                connection.execute(
                    "INSERT INTO facts (
                        backend_record_id, company_id, metric, period, value, unit,
                        source_document_id, source_page, source_bbox, fetched_at,
                        adapter_id, adapter_version, provenance, analyst_source
                     ) VALUES (
                        'fact-acme-revenue', 'acme', 'revenue', 'FY2025', '412', 'SARm',
                        'doc-acme', 7, '{\"x1\":0.1,\"y1\":0.2,\"x2\":0.8,\"y2\":0.3}',
                        100, 'fixture', '1', 'sourced', NULL
                     )",
                    [],
                )?;
                Ok(())
            })
            .unwrap();

        let block = execute_and_persist(
            &database,
            thread.id,
            "show financials above the threshold",
            "NORTHERN_PORTFOLIO FA | where value > 100 | limit 1",
        )
        .unwrap();
        assert_eq!(block.output.rows.len(), 1);
        assert_eq!(block.output.rows[0]["value"], "412");
        assert_eq!(block.citations[0].document_id, "doc-acme");
        assert!(block.follow_ups.iter().any(|item| {
            item.label == "Chart this table"
                && matches!(item.action, FollowUpAction::Terminal { .. })
        }));
        assert!(block.follow_ups.iter().any(|item| {
            item.label == "Export this table to Excel"
                && matches!(
                    item.action,
                    FollowUpAction::ComposeDocument {
                        scope: DocumentScope::TerminalBlock { block_id },
                        ..
                    } if block_id == block.id
                )
        }));
        assert!(block.follow_ups.iter().any(|item| {
            item.label == "Save as live view"
                && matches!(
                    &item.action,
                    FollowUpAction::RunSkill {
                        skill_id,
                        params,
                        ..
                    } if skill_id == "saved_view"
                        && params.get("blockId") == Some(&serde_json::json!(block.id))
                )
        }));
        assert_eq!(
            list_blocks(&database, thread.id).unwrap(),
            vec![block.clone()]
        );

        assert_eq!(
            pin_persisted_block(&database, thread.id, block.id).unwrap(),
            block.manifest
        );
        let (pinned, manifest): (i64, Option<String>) = database
            .with_connection(|connection| {
                connection.query_row(
                    "SELECT pinned, manifest FROM threads WHERE id = ?1",
                    params![thread.id.to_string()],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
            })
            .unwrap();
        assert_eq!(pinned, 1);
        assert!(manifest.is_some());

        let promoted = promote_persisted_block(
            &database,
            thread.id,
            block.id,
            ReceiptActor {
                user_id: "usr-1".into(),
                org_id: "org-1".into(),
            },
        )
        .unwrap();
        assert!(promoted.artifact.reportable);
        assert_eq!(promoted.artifact.manifest, block.manifest);
        let receipt = promoted.artifact.receipt.as_ref().unwrap();
        let verification_document = promoted.verification_document.as_deref().unwrap();
        assert_eq!(receipt.receipt_version, 2);
        assert_eq!(
            receipt::verify_document(
                receipt,
                &block.manifest.title,
                verification_document.as_bytes()
            ),
            receipt::ReceiptVerification::Match
        );
        let mut changed = receipt.clone();
        changed.entries[0].value = "413".into();
        assert_eq!(
            receipt::verify_document(
                &changed,
                &block.manifest.title,
                verification_document.as_bytes()
            ),
            receipt::ReceiptVerification::Altered
        );
        assert_eq!(
            promoted.artifact.fingerprint.as_ref(),
            Some(&receipt.fingerprint)
        );
        assert_eq!(receipt.entries.len(), 1);
        assert_eq!(receipt.entries[0].value, "412");
        assert_eq!(
            receipt.entries[0].sources[0].backend_record_id,
            "fact-acme-revenue"
        );

        database
            .with_connection(|connection| {
                connection.execute(
                    "UPDATE facts SET value = '999' WHERE backend_record_id = 'fact-acme-revenue'",
                    [],
                )?;
                Ok(())
            })
            .unwrap();
        let repeated = promote_persisted_block(
            &database,
            thread.id,
            block.id,
            ReceiptActor {
                user_id: "usr-1".into(),
                org_id: "org-1".into(),
            },
        )
        .unwrap();
        assert_eq!(repeated, promoted);
        assert_eq!(
            list_promoted_views(&database, thread.id).unwrap(),
            vec![promoted]
        );
    }

    #[test]
    fn reopening_a_pinned_view_refreshes_without_mutating_history_and_labels_staleness() {
        let database = Database::open_in_memory().unwrap();
        let thread = super::super::threads::create(
            &database,
            NewThreadInput {
                title: "Pinned financial view".into(),
                kind: ThreadKind::Terminal,
                scope: "Northern Portfolio".into(),
                period: Some("FY2025".into()),
            },
        )
        .unwrap();
        database
            .with_connection(|connection| {
                connection.execute(
                    "INSERT INTO entities (id, kind, canonical_name, in_portfolio)
                     VALUES ('acme', 'company', 'Acme Company', 1)",
                    [],
                )?;
                connection.execute(
                    "INSERT INTO documents (
                        id, source, company_id, backend_record_id, content_hash, fetched_at
                     ) VALUES ('doc-acme', 'local', 'acme', 'doc-acme', 'sha256:doc', 100)",
                    [],
                )?;
                connection.execute(
                    "INSERT INTO facts (
                        backend_record_id, company_id, metric, period, value, unit,
                        source_document_id, source_page, source_bbox, fetched_at,
                        adapter_id, adapter_version, provenance, analyst_source
                     ) VALUES (
                        'fact-2025', 'acme', 'revenue', 'FY2025', '412', 'SARm',
                        'doc-acme', 7, '{\"x1\":0.1,\"y1\":0.2,\"x2\":0.8,\"y2\":0.3}',
                        100, 'fixture', '1', 'sourced', NULL
                     )",
                    [],
                )?;
                Ok(())
            })
            .unwrap();
        let original =
            execute_and_persist(&database, thread.id, "ACME FA FY2025", "ACME FA FY2025").unwrap();
        pin_persisted_block(&database, thread.id, original.id).unwrap();
        database
            .with_connection(|connection| {
                connection.execute(
                    "UPDATE facts SET value = '500' WHERE backend_record_id = 'fact-2025'",
                    [],
                )?;
                connection.execute(
                    "INSERT INTO facts (
                        backend_record_id, company_id, metric, period, value, unit,
                        source_document_id, source_page, source_bbox, fetched_at,
                        adapter_id, adapter_version, provenance, analyst_source
                     ) VALUES (
                        'fact-2026', 'acme', 'revenue', 'FY2026', '620', 'SARm',
                        'doc-acme', 8, '{\"x1\":0.1,\"y1\":0.4,\"x2\":0.8,\"y2\":0.5}',
                        200, 'fixture', '1', 'sourced', NULL
                     )",
                    [],
                )?;
                Ok(())
            })
            .unwrap();

        let refreshed = refresh_pinned_thread(&database, thread.id)
            .unwrap()
            .unwrap();
        assert_eq!(refreshed.block.output.rows[0]["value"], "500");
        assert_ne!(refreshed.block.fingerprint, original.fingerprint);
        assert!(refreshed.stale);
        assert_eq!(refreshed.current_period.as_deref(), Some("FY2026"));
        assert_eq!(list_blocks(&database, thread.id).unwrap(), vec![original]);
    }

    #[test]
    fn cache_warm_parse_and_dispatch_stay_well_under_one_hundred_ms() {
        let access = TerminalAccess {
            public_scopes: public_scopes(),
            scopes: BTreeSet::from(["NORTHERN".into()]),
        };
        let started = Instant::now();
        for _ in 0..100 {
            let parsed = parse("NORTHERN CYCLE | limit 5").unwrap();
            dispatch(&parsed, &access).unwrap();
        }
        assert!(started.elapsed() < Duration::from_millis(100));
    }
}
