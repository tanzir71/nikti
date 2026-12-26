use schemars::JsonSchema;
use std::collections::BTreeSet;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use ts_rs::TS;
use uuid::Uuid;

use crate::contracts::{BBox, Finding, ProvenanceClass, RunFingerprint, Verdict};

#[path = "receipt_binding.rs"]
mod binding;
pub use binding::{seal_json, seal_pdf};
#[path = "receipt_projection.rs"]
mod projection;
pub(crate) use projection::enrich_for_run;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ReceiptDocument {
    pub title: String,
    pub content_hash: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ReceiptActor {
    pub user_id: String,
    pub org_id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ReceiptSource {
    pub document_id: String,
    pub backend_record_id: String,
    pub page: u32,
    pub bbox: BBox,
    #[ts(type = "string")]
    pub record_as_of: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ReceiptEntry {
    pub slot: String,
    pub value: String,
    pub provenance: ProvenanceClass,
    pub computed_from: Vec<String>,
    pub sources: Vec<ReceiptSource>,
    pub verdict: Verdict,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub not_checked_reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ReceiptCoverage {
    pub total: u32,
    pub sourced: u32,
    pub analyst: u32,
    pub gaps: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ReceiptChecks {
    pub suite_id: String,
    pub suite_version: u32,
    pub snapshot_fingerprint: String,
    pub verdict_counts: crate::contracts::Coverage,
}

/// A decision pointer and reason digest, without disclosing analyst prose.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ReceiptDecision {
    pub review_id: String,
    pub check_run_id: String,
    pub snapshot_fingerprint: String,
    pub selected_claim_id: Option<String>,
    pub status: crate::contracts::DisagreementStatus,
    pub decided_by: String,
    #[ts(type = "string")]
    pub decided_at: DateTime<Utc>,
    pub reason_hash: String,
}

impl From<&crate::checks::engine::CheckRun> for ReceiptChecks {
    fn from(run: &crate::checks::engine::CheckRun) -> Self {
        Self {
            suite_id: run.suite_id.clone(),
            suite_version: 1,
            snapshot_fingerprint: run.snapshot_fingerprint.clone(),
            verdict_counts: crate::checks::engine::coverage(&run.outcome.results),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct VerificationReceipt {
    pub receipt_version: u32,
    pub run_id: Uuid,
    pub document: ReceiptDocument,
    #[ts(type = "string")]
    pub generated_at: DateTime<Utc>,
    pub generated_by: ReceiptActor,
    pub fingerprint: RunFingerprint,
    pub entries: Vec<ReceiptEntry>,
    pub coverage: ReceiptCoverage,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checks: Option<ReceiptChecks>,
    #[serde(default)]
    pub decisions: Vec<ReceiptDecision>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub metadata_hash: Option<String>,
    pub signature: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ReceiptVerification {
    Match,
    Altered,
    Unrelated,
}

pub fn project_findings(
    run_id: Uuid,
    document_title: &str,
    document_bytes: &[u8],
    generated_by: ReceiptActor,
    fingerprint: RunFingerprint,
    findings: &[Finding],
    gaps: u32,
) -> VerificationReceipt {
    project_findings_at(
        run_id,
        document_title,
        document_bytes,
        generated_by,
        fingerprint,
        findings,
        gaps,
        Utc::now(),
    )
}

#[allow(clippy::too_many_arguments)]
pub fn project_findings_at(
    run_id: Uuid,
    document_title: &str,
    document_bytes: &[u8],
    generated_by: ReceiptActor,
    fingerprint: RunFingerprint,
    findings: &[Finding],
    gaps: u32,
    generated_at: DateTime<Utc>,
) -> VerificationReceipt {
    let entries = findings.iter().flat_map(finding_entries).collect();
    project_entries_at(
        run_id,
        document_title,
        document_bytes,
        generated_by,
        fingerprint,
        entries,
        gaps,
        generated_at,
    )
}

fn finding_entries(finding: &Finding) -> Vec<ReceiptEntry> {
    let slot = |row: &str, column: &str| format!("{}:{row}:{column}", finding.fingerprint);
    let originals = finding
        .evidence
        .rows()
        .flat_map(|row| {
            row.cells
                .iter()
                .filter(|(column, cell)| {
                    cell.provenance != ProvenanceClass::Derived
                        && super::terminal::is_receiptable_numeric(column, &cell.value)
                })
                .map(|(column, _)| slot(&row.id, column))
        })
        .collect::<Vec<_>>();
    let citations = crate::charts::transform::citations(
        &finding
            .evidence
            .rows()
            .map(|row| {
                row.cells
                    .values()
                    .map(|cell| cell.citation.clone())
                    .chain(std::iter::once(row.citation.clone()))
                    .collect()
            })
            .collect::<Vec<_>>(),
    );
    let mut entries = Vec::new();
    for row in finding.evidence.rows() {
        let row_inputs = row
            .cells
            .iter()
            .filter(|(column, cell)| {
                cell.provenance != ProvenanceClass::Derived
                    && super::terminal::is_receiptable_numeric(column, &cell.value)
            })
            .map(|(column, _)| slot(&row.id, column))
            .collect::<Vec<_>>();
        let row_citations = crate::charts::transform::citations(&[row
            .cells
            .values()
            .map(|cell| cell.citation.clone())
            .chain(std::iter::once(row.citation.clone()))
            .collect()]);
        for (column, cell) in &row.cells {
            if !super::terminal::is_receiptable_numeric(column, &cell.value) {
                continue;
            }
            if cell.provenance == ProvenanceClass::Derived {
                entries.push(derived_entry(
                    slot(&row.id, column),
                    cell.value.clone(),
                    &row_inputs,
                    &row_citations,
                    finding.verdict,
                ));
            } else {
                entries.push(ReceiptEntry {
                    slot: slot(&row.id, column),
                    value: cell.value.clone(),
                    provenance: cell.provenance,
                    computed_from: vec![],
                    sources: vec![ReceiptSource::from(&cell.citation)],
                    verdict: finding.verdict,
                    not_checked_reason: None,
                });
            }
        }
    }
    for (name, value) in &finding.metrics {
        if super::terminal::is_receiptable_numeric(name, value) {
            entries.push(derived_entry(
                format!("{}:metric:{name}", finding.fingerprint),
                value.clone(),
                &originals,
                &citations,
                finding.verdict,
            ));
        }
    }
    entries
}

pub(crate) fn derived_entry(
    slot: String,
    value: String,
    inputs: &[String],
    citations: &[crate::contracts::Citation],
    verdict: Verdict,
) -> ReceiptEntry {
    let reason = inputs
        .is_empty()
        .then(|| "Original numeric inputs are unavailable in this saved evidence".into());
    ReceiptEntry {
        slot,
        value,
        provenance: ProvenanceClass::Derived,
        computed_from: if inputs.is_empty() {
            citations.iter().map(source_reference).collect()
        } else {
            inputs.to_vec()
        },
        sources: citations.iter().map(ReceiptSource::from).collect(),
        verdict: if reason.is_some() {
            Verdict::NotChecked
        } else {
            verdict
        },
        not_checked_reason: reason,
    }
}

impl From<&crate::contracts::Citation> for ReceiptSource {
    fn from(citation: &crate::contracts::Citation) -> Self {
        Self {
            document_id: citation.document_id.clone(),
            backend_record_id: citation.backend_record_id.clone(),
            page: citation.page,
            bbox: citation.bbox.clone(),
            record_as_of: citation.record_as_of,
        }
    }
}
pub(crate) fn source_reference(citation: &crate::contracts::Citation) -> String {
    receipt_source_reference(&ReceiptSource::from(citation))
}
fn receipt_source_reference(source: &ReceiptSource) -> String {
    format!(
        "citation:{}",
        content_hash(&serde_json::to_vec(source).expect("source pointer serializes"))
    )
}
pub(crate) fn refresh_coverage(receipt: &mut VerificationReceipt, gaps: u32) {
    let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    receipt.coverage = ReceiptCoverage {
        total: count(receipt.entries.len()),
        sourced: count(
            receipt
                .entries
                .iter()
                .filter(|e| e.provenance == ProvenanceClass::Sourced)
                .count(),
        ),
        analyst: count(
            receipt
                .entries
                .iter()
                .filter(|e| e.provenance == ProvenanceClass::Analyst)
                .count(),
        ),
        gaps: gaps.saturating_add(count(
            receipt
                .entries
                .iter()
                .filter(|e| e.not_checked_reason.is_some())
                .count(),
        )),
    };
}

#[allow(clippy::too_many_arguments)]
pub fn project_entries_at(
    run_id: Uuid,
    document_title: &str,
    document_bytes: &[u8],
    generated_by: ReceiptActor,
    fingerprint: RunFingerprint,
    mut entries: Vec<ReceiptEntry>,
    gaps: u32,
    generated_at: DateTime<Utc>,
) -> VerificationReceipt {
    entries.sort_by(|left, right| left.slot.cmp(&right.slot));
    let sourced = entries
        .iter()
        .filter(|entry| entry.provenance == ProvenanceClass::Sourced)
        .count()
        .try_into()
        .unwrap_or(u32::MAX);
    let analyst = entries
        .iter()
        .filter(|entry| entry.provenance == ProvenanceClass::Analyst)
        .count()
        .try_into()
        .unwrap_or(u32::MAX);
    let total = entries.len().try_into().unwrap_or(u32::MAX);
    let mut receipt = VerificationReceipt {
        receipt_version: 1,
        run_id,
        document: ReceiptDocument {
            title: document_title.into(),
            content_hash: content_hash(document_bytes),
        },
        generated_at,
        generated_by,
        fingerprint,
        entries,
        coverage: ReceiptCoverage {
            total,
            sourced,
            analyst,
            gaps,
        },
        checks: None,
        decisions: Vec::new(),
        metadata_hash: None,
        signature: None,
    };
    refresh_coverage(&mut receipt, gaps);
    receipt
}

pub fn verify_document(
    receipt: &VerificationReceipt,
    document_title: &str,
    document_bytes: &[u8],
) -> ReceiptVerification {
    if receipt.document.content_hash == content_hash(document_bytes) {
        return if binding::matches(receipt, document_bytes)
            || (receipt.receipt_version == 1
                && receipt.metadata_hash.is_none()
                && !binding::has_marker(document_bytes))
        {
            ReceiptVerification::Match
        } else {
            ReceiptVerification::Altered
        };
    }
    if receipt.document.title == document_title {
        ReceiptVerification::Altered
    } else {
        ReceiptVerification::Unrelated
    }
}

pub fn validate_minimal_disclosure(receipt: &VerificationReceipt) -> Result<(), ReceiptError> {
    let serialized = serde_json::to_value(receipt)?;
    let forbidden = BTreeSet::from([
        "documentText",
        "document_text",
        "filingContents",
        "filing_contents",
        "headline",
        "interpretation",
        "methodology",
        "payload",
        "rule",
    ]);
    reject_forbidden_keys(&serialized, &forbidden)?;
    let mut references = receipt
        .entries
        .iter()
        .map(|entry| entry.slot.clone())
        .collect::<BTreeSet<_>>();
    if references.len() != receipt.entries.len() {
        return Err(ReceiptError::Binding(
            "Duplicate numeric receipt slots".into(),
        ));
    }
    references.extend(
        receipt
            .entries
            .iter()
            .flat_map(|entry| &entry.sources)
            .map(receipt_source_reference),
    );
    references.insert(format!("snapshot:{}", receipt.fingerprint.index_snapshot));
    references.insert(format!("run:{}:step:preflight", receipt.run_id));
    if let Some(checks) = &receipt.checks {
        references.insert(format!("snapshot:{}", checks.snapshot_fingerprint));
    }
    for entry in &receipt.entries {
        if entry.provenance == ProvenanceClass::Composed {
            return Err(ReceiptError::Binding(
                "Composed text cannot supply a receipt figure".into(),
            ));
        }
        if !super::terminal::is_receiptable_numeric("value", &entry.value) {
            return Err(ReceiptError::Binding(
                "Receipt entries may contain only exact numeric figures".into(),
            ));
        }
        if entry.provenance == ProvenanceClass::Sourced && entry.sources.is_empty() {
            return Err(ReceiptError::Binding(
                "Sourced receipt figure has no citation".into(),
            ));
        }
        if entry
            .not_checked_reason
            .as_ref()
            .is_some_and(|reason| reason.trim().is_empty() || entry.verdict != Verdict::NotChecked)
        {
            return Err(ReceiptError::Binding("Invalid receipt lineage gap".into()));
        }
        if entry.provenance == ProvenanceClass::Derived
            && entry.computed_from.is_empty()
            && entry.not_checked_reason.is_none()
        {
            return Err(ReceiptError::Binding(
                "Derived receipt figure has no input references or named gap".into(),
            ));
        }
        if entry
            .computed_from
            .iter()
            .any(|id| id == &entry.slot || !references.contains(id))
        {
            return Err(ReceiptError::Binding(
                "Receipt calculation points to an unknown or self-referencing input".into(),
            ));
        }
    }
    Ok(())
}

fn reject_forbidden_keys(
    value: &serde_json::Value,
    forbidden: &BTreeSet<&str>,
) -> Result<(), ReceiptError> {
    match value {
        serde_json::Value::Object(object) => {
            for (key, value) in object {
                if forbidden.contains(key.as_str()) {
                    return Err(ReceiptError::ForbiddenField(key.clone()));
                }
                reject_forbidden_keys(value, forbidden)?;
            }
        }
        serde_json::Value::Array(values) => {
            for value in values {
                reject_forbidden_keys(value, forbidden)?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn content_hash(bytes: &[u8]) -> String {
    format!("sha256:{}", hex::encode(Sha256::digest(bytes)))
}

#[derive(Debug, thiserror::Error)]
pub enum ReceiptError {
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error("receipt includes forbidden disclosure field {0}")]
    ForbiddenField(String),
    #[error("receipt binding failed: {0}")]
    Binding(String),
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use crate::contracts::{
        Citation, EvidenceRow, EvidenceTable, EvidenceValue, FindingLifecycle, Severity,
    };

    use super::*;

    fn citation() -> Citation {
        Citation {
            document_id: "doc-9".into(),
            backend_record_id: "record-4".into(),
            page: 34,
            bbox: BBox {
                x1: 72.0,
                y1: 410.0,
                x2: 180.0,
                y2: 424.0,
            },
            record_as_of: "2026-07-29T09:14:00Z".parse().unwrap(),
        }
    }

    fn finding() -> Finding {
        let citation = citation();
        Finding {
            id: Uuid::new_v4(),
            fingerprint: "sha256:finding".into(),
            detector: "earnings_quality".into(),
            severity: Severity::Medium,
            lifecycle: FindingLifecycle::New,
            verdict: Verdict::Confirmed,
            headline: "This text must not enter the receipt".into(),
            rule: "This rule must not enter the receipt".into(),
            entities: vec!["acme".into()],
            evidence: EvidenceTable {
                columns: vec!["Value".into()],
                first: EvidenceRow {
                    id: "row-1".into(),
                    cells: BTreeMap::from([(
                        "Value".into(),
                        EvidenceValue {
                            value: "1.42".into(),
                            provenance: ProvenanceClass::Derived,
                            citation: citation.clone(),
                        },
                    )]),
                    citation,
                },
                rest: Vec::new(),
                methodology: "This methodology must not enter the receipt".into(),
                as_of: "2026-07-29T09:14:00Z".parse().unwrap(),
            },
            metrics: BTreeMap::from([("ratio".into(), "1.42".into())]),
            interpretation: None,
            why_benign: Vec::new(),
            weakest_link_confidence: 1.0,
        }
    }

    fn fingerprint() -> RunFingerprint {
        RunFingerprint {
            index_snapshot: "sha256:index".into(),
            model: None,
            served_provider: None,
            provider_tier: None,
            prompts_version: 1,
            adapters: BTreeMap::new(),
            backend_as_of: "2026-07-29T09:14:00Z".parse().unwrap(),
        }
    }

    #[test]
    fn receipt_round_trips_and_detects_an_altered_document() {
        let receipt = project_findings(
            Uuid::new_v4(),
            "ACME memo",
            b"ratio: 1.42",
            ReceiptActor {
                user_id: "usr-1".into(),
                org_id: "org-1".into(),
            },
            fingerprint(),
            &[finding()],
            0,
        );
        let json = serde_json::to_string(&receipt).unwrap();
        let restored: VerificationReceipt = serde_json::from_str(&json).unwrap();
        assert_eq!(restored, receipt);
        assert_eq!(
            verify_document(&receipt, "ACME memo", b"ratio: 1.42"),
            ReceiptVerification::Match
        );
        assert_eq!(
            verify_document(&receipt, "ACME memo", b"ratio: 1.43"),
            ReceiptVerification::Altered
        );
        assert_eq!(
            verify_document(&receipt, "Other memo", b"unrelated"),
            ReceiptVerification::Unrelated
        );
    }

    #[test]
    fn receipt_contains_only_cited_values_and_pointers() {
        let receipt = project_findings(
            Uuid::new_v4(),
            "ACME memo",
            b"memo bytes",
            ReceiptActor {
                user_id: "usr-1".into(),
                org_id: "org-1".into(),
            },
            fingerprint(),
            &[finding()],
            2,
        );
        validate_minimal_disclosure(&receipt).unwrap();
        let json = serde_json::to_string(&receipt).unwrap();
        assert!(json.contains("1.42"));
        assert!(json.contains("doc-9"));
        assert!(!json.contains("This text"));
        assert!(!json.contains("methodology"));
        assert!(json.contains("\"signature\":null"));
    }

    fn unsealed() -> VerificationReceipt {
        project_findings(
            Uuid::new_v4(),
            "Test",
            &[],
            ReceiptActor {
                user_id: "analyst".into(),
                org_id: "local".into(),
            },
            fingerprint(),
            &[finding()],
            0,
        )
    }

    #[test]
    fn bound_pdf_detects_sidecar_metadata_edits_and_cannot_be_downgraded() {
        let mut receipt = unsealed();
        receipt.checks = Some(ReceiptChecks {
            suite_id: "close".into(),
            suite_version: 1,
            snapshot_fingerprint: "check-snapshot".into(),
            verdict_counts: crate::contracts::Coverage {
                total: 1,
                confirmed: 1,
                contradicted: 0,
                unsupported: 0,
                not_checked: 0,
            },
        });
        let mut pdf = b"%PDF-1.7\n%%EOF".to_vec();
        seal_pdf(&mut receipt, &mut pdf).unwrap();
        assert_eq!(
            verify_document(&receipt, "Test", &pdf),
            ReceiptVerification::Match
        );
        let restored: VerificationReceipt =
            serde_json::from_slice(&serde_json::to_vec_pretty(&receipt).unwrap()).unwrap();
        assert_eq!(
            verify_document(&restored, "Test", &pdf),
            ReceiptVerification::Match
        );
        for field in [
            "value",
            "parent",
            "source",
            "actor",
            "checks",
            "coverage",
            "version",
            "signature",
        ] {
            let mut edited = receipt.clone();
            match field {
                "value" => edited.entries[0].value = "2/3".into(),
                "parent" => {
                    edited.entries[0].computed_from =
                        vec![format!("snapshot:{}", edited.fingerprint.index_snapshot)]
                }
                "source" => edited.entries[0].sources[0].bbox.x1 += 1.0,
                "actor" => edited.generated_by.user_id = "someone-else".into(),
                "checks" => edited.checks.as_mut().unwrap().verdict_counts.confirmed += 1,
                "coverage" => edited.coverage.gaps += 1,
                "version" => {
                    edited.receipt_version = 1;
                    edited.metadata_hash = None;
                }
                "signature" => edited.signature = Some(serde_json::json!({"value":"forged"})),
                _ => unreachable!(),
            }
            assert_eq!(
                verify_document(&edited, "Test", &pdf),
                ReceiptVerification::Altered,
                "{field}"
            );
            if field != "version" {
                edited.metadata_hash = Some(binding::metadata_hash(&edited).unwrap());
                assert_eq!(
                    verify_document(&edited, "Test", &pdf),
                    ReceiptVerification::Altered,
                    "recomputed {field}"
                );
            }
        }
        assert!(seal_pdf(&mut receipt, &mut pdf).is_err());
        pdf.push(b' ');
        assert_eq!(
            verify_document(&receipt, "Test", &pdf),
            ReceiptVerification::Altered
        );
        assert_eq!(
            verify_document(&receipt, "Other", b"unrelated"),
            ReceiptVerification::Unrelated
        );
    }

    #[test]
    fn json_promotion_retains_exact_bound_document_and_detects_replacement() {
        let mut receipt = unsealed();
        let mut bytes = br#"{"value":"2/3","original":"79228162514264337593543950336"}"#.to_vec();
        let original: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        seal_json(&mut receipt, &mut bytes).unwrap();
        let mut envelope: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(envelope["content"], original);
        assert_eq!(
            verify_document(&receipt, "Test", &bytes),
            ReceiptVerification::Match
        );
        envelope["content"]["value"] = serde_json::json!("0.67");
        assert_eq!(
            verify_document(&receipt, "Test", &serde_json::to_vec(&envelope).unwrap()),
            ReceiptVerification::Altered
        );
    }

    #[test]
    fn numeric_projection_excludes_prose_and_identifiers_and_includes_exact_metrics() {
        let mut finding = finding();
        for (column, value) in [
            ("Verbatim", "A filing says revenue increased"),
            ("From", "100"),
            ("Period", "2026"),
            ("Scale", "6"),
            ("Amount", "2"),
        ] {
            finding.evidence.first.cells.insert(
                column.into(),
                EvidenceValue {
                    value: value.into(),
                    provenance: ProvenanceClass::Sourced,
                    citation: citation(),
                },
            );
        }
        finding.metrics.insert("exact_ratio".into(), "2/3".into());
        let receipt = project_findings(
            Uuid::new_v4(),
            "Test",
            &[],
            ReceiptActor {
                user_id: "analyst".into(),
                org_id: "local".into(),
            },
            fingerprint(),
            &[finding],
            0,
        );
        validate_minimal_disclosure(&receipt).unwrap();
        assert_eq!(receipt.entries.len(), 4);
        let ratio = receipt
            .entries
            .iter()
            .find(|e| e.slot.ends_with(":metric:exact_ratio"))
            .unwrap();
        assert_eq!(ratio.value, "2/3");
        assert_eq!(ratio.computed_from, vec!["sha256:finding:row-1:Amount"]);
        assert!(ratio.not_checked_reason.is_none());
        let json = serde_json::to_string(&receipt).unwrap();
        assert!(!json.contains("A filing says"));
        assert!(!json.contains(":Period"));
        assert!(!json.contains(":From"));
    }

    #[test]
    fn incomplete_numeric_lineage_is_named_and_invalid_references_are_rejected() {
        let receipt = unsealed();
        assert_eq!(receipt.coverage.gaps, 2);
        assert!(
            receipt
                .entries
                .iter()
                .all(|e| e.verdict == Verdict::NotChecked && e.not_checked_reason.is_some())
        );
        for invalid in [
            "prose",
            "unknown",
            "self",
            "duplicate",
            "missing",
            "composed",
        ] {
            let mut edited = receipt.clone();
            match invalid {
                "prose" => edited.entries[0].value = "Contents of a filing".into(),
                "composed" => edited.entries[0].provenance = ProvenanceClass::Composed,
                "unknown" => edited.entries[0].computed_from = vec!["unknown-claim".into()],
                "self" => edited.entries[0].computed_from = vec![edited.entries[0].slot.clone()],
                "duplicate" => edited.entries.push(edited.entries[0].clone()),
                "missing" => {
                    edited.entries[0].computed_from.clear();
                    edited.entries[0].not_checked_reason = None;
                }
                _ => unreachable!(),
            }
            assert!(validate_minimal_disclosure(&edited).is_err(), "{invalid}");
        }
    }
}
