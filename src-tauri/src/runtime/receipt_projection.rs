//! Numeric export projection from the same frozen inputs used by TRACE and WHY.
use super::{ReceiptDecision, ReceiptEntry, ReceiptSource, VerificationReceipt};
use crate::{
    contracts::{Disagreement, FactClaim, Finding, ProvenanceClass, Verdict},
    index::database::Database,
    runtime::{
        finding_lineage,
        lineage::{self, SavedCheck},
        run::{PersistedRun, RunStepKind},
        run_integrity,
    },
};
use std::collections::BTreeMap;

pub(crate) fn enrich_for_run(
    db: &Database,
    run: &PersistedRun,
    findings: &[Finding],
    receipt: &mut VerificationReceipt,
    gaps: u32,
) -> Result<(), String> {
    super::validate_minimal_disclosure(receipt).map_err(|e| e.to_string())?;
    let checked = run_integrity::saved_check(run)?;
    let saved = checked
        .as_ref()
        .map(|_| lineage::load(db, &run.id.to_string()))
        .transpose()?;
    receipt.checks = checked.as_ref().map(super::ReceiptChecks::from);
    let mut entries: BTreeMap<_, _> = receipt
        .entries
        .drain(..)
        .map(|e| (e.slot.clone(), e))
        .collect();
    let mut historical = BTreeMap::new();
    if let Some(saved) = &saved {
        if let Some(output) = run_integrity::completed(run, RunStepKind::Reconcile) {
            let reconciled: run_integrity::ReconcileOutput =
                serde_json::from_value(output.clone()).map_err(|e| e.to_string())?;
            if reconciled.checks != saved.snapshot {
                return Err("Report reconciliation differs from the saved check snapshot".into());
            }
        }
        for finding in findings {
            if observed(saved, finding)? {
                link_finding(saved, finding, &mut entries)?;
            } else if let Some(id) =
                crate::runtime::findings::receipt_observation(db, run.id, finding)
                    .map_err(|e| e.to_string())?
            {
                if !historical.contains_key(&id) {
                    historical.insert(id, lineage::load(db, &id.to_string())?);
                }
                let old = &historical[&id];
                if observed(old, finding)? {
                    link_finding(old, finding, &mut entries)?;
                } else {
                    mark_missing(finding, &mut entries);
                }
            } else {
                mark_missing(finding, &mut entries);
            }
        }
        project_currency(saved, &mut entries)?;
        project_decisions(saved, receipt)?;
        let counts = crate::checks::engine::coverage(&saved.check.outcome.results);
        for (name, value) in [
            ("confirmed", counts.confirmed),
            ("contradicted", counts.contradicted),
            ("unsupported", counts.unsupported),
            ("not_checked", counts.not_checked),
        ] {
            let slot = format!("check:{}:coverage:{name}", saved.check.id);
            entries.insert(
                slot.clone(),
                super::derived_entry(
                    slot,
                    value.to_string(),
                    &[format!("snapshot:{}", saved.check.snapshot_fingerprint)],
                    &[],
                    Verdict::Confirmed,
                ),
            );
        }
    }
    for name in [
        "totalEntities",
        "indexedEntities",
        "missingFilings",
        "unresolvedAliases",
    ] {
        if let Some(value) = run.coverage.get(name) {
            let value = value
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| value.to_string());
            if !numeric(&value) {
                continue;
            }
            let slot = format!("run:{}:coverage:{name}", run.id);
            entries.insert(
                slot.clone(),
                super::derived_entry(
                    slot,
                    value,
                    &[format!("run:{}:step:preflight", run.id)],
                    &[],
                    Verdict::Confirmed,
                ),
            );
        }
    }
    receipt.entries = entries.into_values().collect();
    super::refresh_coverage(receipt, gaps);
    super::validate_minimal_disclosure(receipt).map_err(|e| e.to_string())
}

fn numeric(value: &str) -> bool {
    crate::runtime::terminal::is_receiptable_numeric("value", value)
}
fn observed(saved: &SavedCheck, finding: &Finding) -> Result<bool, String> {
    let mut originals = saved.check.outcome.findings.clone();
    if let Some(output) = saved
        .workflow
        .as_ref()
        .and_then(|w| run_integrity::completed(w, RunStepKind::Detect))
    {
        originals.extend(
            serde_json::from_value::<Vec<Finding>>(
                output
                    .get("findings")
                    .cloned()
                    .unwrap_or(serde_json::json!([])),
            )
            .map_err(|e| e.to_string())?,
        );
    }
    let matches = originals
        .iter()
        .filter(|f| f.fingerprint == finding.fingerprint)
        .collect::<Vec<_>>();
    if matches
        .iter()
        .any(|f| f.evidence != finding.evidence || f.metrics != finding.metrics)
    {
        return Err("Rendered finding differs from its frozen evidence or metrics".into());
    }
    Ok(!matches.is_empty())
}

fn mark_missing(finding: &Finding, entries: &mut BTreeMap<String, ReceiptEntry>) {
    for entry in entries.values_mut().filter(|e| {
        e.slot.starts_with(&format!("{}:", finding.fingerprint))
            && e.provenance == ProvenanceClass::Derived
    }) {
        entry.verdict = Verdict::NotChecked;
        entry.not_checked_reason =
            Some("The original saved calculation inputs are unavailable".into());
    }
}

fn link_finding(
    saved: &SavedCheck,
    finding: &Finding,
    entries: &mut BTreeMap<String, ReceiptEntry>,
) -> Result<(), String> {
    let inputs = finding_lineage::contributions(saved, finding)?;
    let check_result = saved
        .check
        .outcome
        .findings
        .iter()
        .any(|f| f.fingerprint == finding.fingerprint);
    let mut references = Vec::new();
    for input in &inputs {
        let sources = input
            .citations
            .iter()
            .map(ReceiptSource::from)
            .collect::<Vec<_>>();
        if let Some(value) = input.fields.get("value").filter(|v| numeric(v)) {
            let provenance = match input.fields.get("provenance").map(String::as_str) {
                Some("analyst") => ProvenanceClass::Analyst,
                Some("derived") => ProvenanceClass::Derived,
                _ => ProvenanceClass::Sourced,
            };
            let entry = ReceiptEntry {
                slot: input.reference.clone(),
                value: value.clone(),
                provenance,
                computed_from: if provenance == ProvenanceClass::Derived {
                    input
                        .citations
                        .iter()
                        .map(super::source_reference)
                        .collect()
                } else {
                    vec![]
                },
                sources: sources.clone(),
                verdict: Verdict::NotChecked,
                not_checked_reason: (input.reason.is_some()
                    || provenance == ProvenanceClass::Derived)
                    .then(|| "Original input lineage is incomplete in this saved run".into()),
            };
            insert_original(entries, entry)?;
            references.push((
                input.reference.clone(),
                sources,
                input.reason.is_some() || provenance == ProvenanceClass::Derived,
            ));
        } else {
            for citation in &input.citations {
                references.push((
                    super::source_reference(citation),
                    sources.clone(),
                    input.reason.is_some(),
                ));
            }
        }
    }
    for entry in entries.values_mut().filter(|e| {
        e.slot.starts_with(&format!("{}:", finding.fingerprint))
            && e.provenance == ProvenanceClass::Derived
    }) {
        // Check-engine rows repeat the whole check result once per citation;
        // every result therefore depends on the full cited input collection.
        let all = check_result
            || entry
                .slot
                .starts_with(&format!("{}:metric:", finding.fingerprint));
        let selected = references
            .iter()
            .filter(|(_, sources, _)| all || sources.iter().any(|s| entry.sources.contains(s)))
            .collect::<Vec<_>>();
        if selected.is_empty() {
            continue;
        }
        entry.computed_from = selected.iter().map(|(id, _, _)| id.clone()).collect();
        entry.computed_from.sort();
        entry.computed_from.dedup();
        if all {
            entry.sources = references
                .iter()
                .flat_map(|(_, sources, _)| sources.clone())
                .fold(Vec::new(), |mut all, s| {
                    if !all.contains(&s) {
                        all.push(s);
                    }
                    all
                });
        }
        let gap = selected.iter().any(|(_, _, gap)| *gap);
        entry.not_checked_reason =
            gap.then(|| "Some contributing inputs lack complete saved lineage".into());
        entry.verdict = if gap {
            Verdict::NotChecked
        } else {
            finding.verdict
        };
    }
    Ok(())
}

fn insert_original(
    entries: &mut BTreeMap<String, ReceiptEntry>,
    entry: ReceiptEntry,
) -> Result<(), String> {
    if let Some(previous) = entries.get(&entry.slot) {
        if previous.value != entry.value
            || previous.provenance != entry.provenance
            || previous.sources != entry.sources
        {
            return Err("Receipt input reference has conflicting frozen values".into());
        }
    } else {
        entries.insert(entry.slot.clone(), entry);
    }
    Ok(())
}
fn claim_entry(saved: &SavedCheck, claim: &FactClaim) -> ReceiptEntry {
    ReceiptEntry {
        slot: format!("check:{}:claim:{}", saved.check.id, claim.id),
        value: claim.value.clone(),
        provenance: claim.provenance,
        computed_from: if claim.provenance == ProvenanceClass::Derived {
            vec![super::source_reference(&claim.citation)]
        } else {
            vec![]
        },
        sources: vec![ReceiptSource::from(&claim.citation)],
        verdict: Verdict::NotChecked,
        not_checked_reason: (claim.provenance == ProvenanceClass::Derived)
            .then(|| "Original input lineage is incomplete in this saved run".into()),
    }
}

fn project_currency(
    saved: &SavedCheck,
    entries: &mut BTreeMap<String, ReceiptEntry>,
) -> Result<(), String> {
    let claims = lineage::claims(&saved.snapshot)?;
    for review in &saved.snapshot.currency_reviews {
        let Some(comparison) = &review.currency_comparison else {
            continue;
        };
        for claim in [&comparison.left, &comparison.right] {
            if numeric(&claim.value) {
                insert_original(entries, claim_entry(saved, claim))?;
            }
        }
        let Some(projection) = &comparison.projection else {
            continue;
        };
        let mut refs = Vec::new();
        for claim in claims
            .iter()
            .filter(|c| projection.citations.contains(&c.citation) && numeric(&c.value))
        {
            let entry = claim_entry(saved, claim);
            refs.push(entry.slot.clone());
            insert_original(entries, entry)?;
        }
        for (name, value) in [
            ("left_eur", &projection.left_eur),
            ("right_eur", &projection.right_eur),
            ("delta", &projection.delta),
        ] {
            let slot = format!("check:{}:currency:{}:{name}", saved.check.id, review.id);
            let mut entry = super::derived_entry(
                slot.clone(),
                value.clone(),
                &refs,
                &projection.citations,
                projection.verdict,
            );
            if projection
                .citations
                .iter()
                .any(|c| !claims.iter().any(|claim| &claim.citation == c))
            {
                entry.verdict = Verdict::NotChecked;
                entry.not_checked_reason =
                    Some("A currency input is missing from the saved claims".into());
            }
            entries.insert(slot, entry);
        }
    }
    Ok(())
}

fn project_decisions(saved: &SavedCheck, receipt: &mut VerificationReceipt) -> Result<(), String> {
    for review in saved
        .snapshot
        .facts
        .iter()
        .filter_map(|f| f.disagreement.as_ref())
        .chain(&saved.snapshot.currency_reviews)
    {
        add_decision(saved, review, receipt)?;
    }
    receipt
        .decisions
        .sort_by(|a, b| a.review_id.cmp(&b.review_id));
    receipt.decisions.dedup();
    Ok(())
}
fn add_decision(
    saved: &SavedCheck,
    review: &Disagreement,
    receipt: &mut VerificationReceipt,
) -> Result<(), String> {
    if review.status == crate::contracts::DisagreementStatus::Open {
        return Ok(());
    }
    // An exact automatic FX agreement is not an analyst decision.
    if review.status == crate::contracts::DisagreementStatus::Resolved
        && review.decided_by.is_none()
        && review.decided_at.is_none()
        && review.decision_reason.is_none()
        && review.resolved_claim_id.is_none()
        && review
            .currency_comparison
            .as_ref()
            .and_then(|c| c.projection.as_ref())
            .is_some_and(|p| p.verdict == Verdict::Confirmed)
    {
        return Ok(());
    }
    let (Some(actor), Some(at), Some(reason)) = (
        &review.decided_by,
        review.decided_at,
        &review.decision_reason,
    ) else {
        return Err("Saved analyst decision is missing its actor, time or reason".into());
    };
    receipt.decisions.push(ReceiptDecision {
        review_id: review.id.clone(),
        check_run_id: saved.check.id.clone(),
        snapshot_fingerprint: saved.check.snapshot_fingerprint.clone(),
        selected_claim_id: review.resolved_claim_id.clone(),
        status: review.status,
        decided_by: actor.clone(),
        decided_at: at,
        reason_hash: super::content_hash(reason.as_bytes()),
    });
    Ok(())
}
