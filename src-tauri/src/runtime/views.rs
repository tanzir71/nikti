use schemars::JsonSchema;
use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::contracts::RunFingerprint;

use super::receipt::VerificationReceipt;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct ManifestScope {
    pub portfolio: String,
    pub period: Option<String>,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum BindingTool {
    IntegrityQuery,
    QueryFacts,
    QueryGraph,
    RunDetector,
    SearchIndex,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct ViewBinding {
    pub id: String,
    pub tool: BindingTool,
    pub params: BTreeMap<String, String>,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum BlockType {
    MetricRow,
    FindingsList,
    EvidenceTable,
    LineChart,
    BarChart,
    EntityCard,
    GraphView,
    CoverageBar,
    TextNote,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct ViewBlock {
    #[serde(rename = "type")]
    pub block_type: BlockType,
    pub binding: Option<String>,
    pub fields: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct ViewRefresh {
    pub on_open: bool,
    pub schedule: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct ViewManifest {
    pub manifest_version: u32,
    pub title: String,
    pub scope: ManifestScope,
    pub bindings: Vec<ViewBinding>,
    pub blocks: Vec<ViewBlock>,
    pub refresh: ViewRefresh,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ViewArtifact {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub research_answer: Option<crate::research::ResearchAnswer>,
    pub manifest: ViewManifest,
    pub reportable: bool,
    pub fingerprint: Option<RunFingerprint>,
    pub receipt: Option<VerificationReceipt>,
}

#[derive(Debug, Clone)]
pub struct ManifestAccess {
    pub portfolios: BTreeSet<String>,
    pub tools: BTreeSet<BindingTool>,
    pub blocks: BTreeSet<BlockType>,
}

#[derive(Debug, Clone)]
pub struct ValidatedManifest(ViewManifest);

impl ValidatedManifest {
    pub fn as_manifest(&self) -> &ViewManifest {
        &self.0
    }

    pub fn into_manifest(self) -> ViewManifest {
        self.0
    }
}

pub fn validate_manifest(
    raw: &serde_json::Value,
    access: &ManifestAccess,
) -> Result<ValidatedManifest, ManifestError> {
    let manifest: ViewManifest = serde_json::from_value(raw.clone())?;
    validate_text(&manifest.title, "manifest title", 120)?;
    validate_text(&manifest.scope.portfolio, "portfolio", 160)?;
    if manifest.manifest_version != 1 {
        return Err(ManifestError::UnsupportedVersion(manifest.manifest_version));
    }
    if manifest.bindings.len() > 32 || manifest.blocks.len() > 64 {
        return Err(ManifestError::LimitExceeded);
    }
    if !access.portfolios.contains(&manifest.scope.portfolio) {
        return Err(ManifestError::ScopeDenied(manifest.scope.portfolio.clone()));
    }
    let mut binding_ids = BTreeSet::new();
    for binding in &manifest.bindings {
        validate_identifier(&binding.id, "binding id")?;
        if !binding_ids.insert(binding.id.clone()) {
            return Err(ManifestError::DuplicateBinding(binding.id.clone()));
        }
        if !access.tools.contains(&binding.tool) {
            return Err(ManifestError::ToolDenied(binding.tool));
        }
        validate_binding_params(binding)?;
    }
    for block in &manifest.blocks {
        if !access.blocks.contains(&block.block_type) {
            return Err(ManifestError::BlockDenied(block.block_type));
        }
        if let Some(binding) = &block.binding {
            if !binding_ids.contains(binding) {
                return Err(ManifestError::UnknownBinding(binding.clone()));
            }
        } else if block.block_type != BlockType::TextNote {
            return Err(ManifestError::MissingBinding(block.block_type));
        }
        for field in &block.fields {
            validate_identifier(field, "block field")?;
        }
    }
    if manifest.refresh.schedule.is_some() {
        return Err(ManifestError::SchedulesUnavailable);
    }
    Ok(ValidatedManifest(manifest))
}

pub fn exploratory(manifest: ValidatedManifest) -> ViewArtifact {
    ViewArtifact {
        research_answer: None,
        manifest: manifest.into_manifest(),
        reportable: false,
        fingerprint: None,
        receipt: None,
    }
}

pub fn promote(
    artifact: ViewArtifact,
    fingerprint: RunFingerprint,
    receipt: VerificationReceipt,
) -> Result<ViewArtifact, ManifestError> {
    if artifact.reportable || artifact.receipt.is_some() || artifact.fingerprint.is_some() {
        return Err(ManifestError::AlreadyPromoted);
    }
    if receipt.fingerprint != fingerprint {
        return Err(ManifestError::FingerprintMismatch);
    }
    let research_answer = artifact
        .research_answer
        .map(|answer| {
            answer
                .with_receipt(receipt.clone())
                .map_err(|_| ManifestError::FingerprintMismatch)
        })
        .transpose()?;
    Ok(ViewArtifact {
        research_answer,
        manifest: artifact.manifest,
        reportable: true,
        fingerprint: Some(fingerprint),
        receipt: Some(receipt),
    })
}

fn validate_binding_params(binding: &ViewBinding) -> Result<(), ManifestError> {
    let allowed: BTreeSet<&str> = match binding.tool {
        BindingTool::IntegrityQuery => ["command"].into_iter().collect(),
        BindingTool::QueryFacts => ["entity", "metrics", "periods"].into_iter().collect(),
        BindingTool::QueryGraph => ["entities", "edge_kinds", "period"].into_iter().collect(),
        BindingTool::RunDetector => ["detector", "threshold", "period"].into_iter().collect(),
        BindingTool::SearchIndex => ["query"].into_iter().collect(),
    };
    for (key, value) in &binding.params {
        if !allowed.contains(key.as_str()) {
            return Err(ManifestError::UnknownParameter {
                tool: binding.tool,
                parameter: key.clone(),
            });
        }
        validate_text(value, "binding parameter", 500)?;
    }
    if binding.tool == BindingTool::IntegrityQuery {
        let command = binding
            .params
            .get("command")
            .ok_or_else(|| ManifestError::InvalidText("integrity command is required".into()))?;
        let parsed = super::terminal::parse(command)
            .map_err(|e| ManifestError::InvalidText(e.to_string()))?;
        if !super::terminal::is_integrity(&parsed.canonical) {
            return Err(ManifestError::InvalidText(
                "expected an integrity command".into(),
            ));
        }
    }
    Ok(())
}

fn validate_identifier(value: &str, label: &str) -> Result<(), ManifestError> {
    if value.is_empty()
        || value.len() > 80
        || !value
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '_')
    {
        return Err(ManifestError::InvalidText(label.into()));
    }
    Ok(())
}

fn validate_text(value: &str, label: &str, maximum: usize) -> Result<(), ManifestError> {
    if value.trim().is_empty()
        || value.chars().count() > maximum
        || value.contains(['\0', '\r', '\n'])
    {
        return Err(ManifestError::InvalidText(label.into()));
    }
    Ok(())
}

#[derive(Debug, thiserror::Error)]
pub enum ManifestError {
    #[error("manifest schema was invalid: {0}")]
    Schema(#[from] serde_json::Error),
    #[error("manifest version {0} is not supported")]
    UnsupportedVersion(u32),
    #[error("manifest exceeds the binding or block limit")]
    LimitExceeded,
    #[error("manifest text was invalid: {0}")]
    InvalidText(String),
    #[error("portfolio scope is not authorized: {0}")]
    ScopeDenied(String),
    #[error("manifest tool is not authorized: {0:?}")]
    ToolDenied(BindingTool),
    #[error("manifest block is not authorized: {0:?}")]
    BlockDenied(BlockType),
    #[error("duplicate manifest binding: {0}")]
    DuplicateBinding(String),
    #[error("manifest block references unknown binding: {0}")]
    UnknownBinding(String),
    #[error("manifest block {0:?} requires a binding")]
    MissingBinding(BlockType),
    #[error("unknown parameter {parameter} for tool {tool:?}")]
    UnknownParameter {
        tool: BindingTool,
        parameter: String,
    },
    #[error("scheduled views are not available in this release")]
    SchedulesUnavailable,
    #[error("view is already reportable")]
    AlreadyPromoted,
    #[error("receipt and promoted view fingerprints do not match")]
    FingerprintMismatch,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn access() -> ManifestAccess {
        ManifestAccess {
            portfolios: BTreeSet::from(["northern".into()]),
            tools: BTreeSet::from([BindingTool::QueryFacts, BindingTool::RunDetector]),
            blocks: BTreeSet::from([
                BlockType::MetricRow,
                BlockType::FindingsList,
                BlockType::EvidenceTable,
            ]),
        }
    }

    fn manifest() -> serde_json::Value {
        serde_json::json!({
            "manifestVersion": 1,
            "title": "Receivables concentration watch",
            "scope": { "portfolio": "northern", "period": "FY2025" },
            "bindings": [{
                "id": "conc",
                "tool": "run_detector",
                "params": { "detector": "counterparty_concentration", "threshold": "0.4" }
            }],
            "blocks": [
                { "type": "findings_list", "binding": "conc", "fields": ["severity"] },
                { "type": "evidence_table", "binding": "conc", "fields": ["value"] }
            ],
            "refresh": { "onOpen": true, "schedule": null }
        })
    }

    #[test]
    fn schema_valid_manifest_is_all_or_nothing() {
        let validated = validate_manifest(&manifest(), &access()).unwrap();
        assert_eq!(validated.as_manifest().blocks.len(), 2);

        let mut invalid = manifest();
        invalid["generatedCode"] = serde_json::json!("fetch('/secrets')");
        assert!(matches!(
            validate_manifest(&invalid, &access()),
            Err(ManifestError::Schema(_))
        ));
    }

    #[test]
    fn scope_tool_and_block_permissions_are_enforced_before_render() {
        let mut denied_scope = manifest();
        denied_scope["scope"]["portfolio"] = serde_json::json!("southern");
        assert!(matches!(
            validate_manifest(&denied_scope, &access()),
            Err(ManifestError::ScopeDenied(_))
        ));

        let mut denied_tool = manifest();
        denied_tool["bindings"][0]["tool"] = serde_json::json!("query_graph");
        assert!(matches!(
            validate_manifest(&denied_tool, &access()),
            Err(ManifestError::ToolDenied(BindingTool::QueryGraph))
        ));

        let mut denied_block = manifest();
        denied_block["blocks"][0]["type"] = serde_json::json!("graph_view");
        assert!(matches!(
            validate_manifest(&denied_block, &access()),
            Err(ManifestError::BlockDenied(BlockType::GraphView))
        ));
    }

    #[test]
    fn exploratory_view_has_no_receipt_or_pinned_fingerprint() {
        let artifact = exploratory(validate_manifest(&manifest(), &access()).unwrap());
        assert!(!artifact.reportable);
        assert!(artifact.receipt.is_none());
        assert!(artifact.fingerprint.is_none());
    }
}
