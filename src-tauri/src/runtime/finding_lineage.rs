//! Contributions are matched against frozen evidence, never today's source rows.
use super::{
    lineage::{self, SavedCheck},
    run::RunStepKind,
    run_integrity,
};
use crate::{
    contracts::{Citation, Finding},
    index::database::Database,
};
use rusqlite::OptionalExtension;
use std::collections::BTreeMap;

pub(crate) struct Contribution {
    pub kind: &'static str,
    pub reference: String,
    pub claim_id: Option<String>,
    pub fields: BTreeMap<String, String>,
    pub citations: Vec<Citation>,
    pub reason: Option<String>,
}

pub(crate) fn load(
    db: &Database,
    fingerprint: &str,
    selected: Option<&str>,
) -> Result<Option<(SavedCheck, Finding)>, String> {
    let reference = if let Some(id) = selected {
        Some(id.to_owned())
    } else {
        db.with_connection(|c| {
            let private: bool = c.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='run_steps')", [], |r| r.get(0))?;
            let detection = if private { " OR EXISTS(SELECT 1 FROM run_steps step,json_each(step.output,'$.findings') finding WHERE step.run_id=check_runs.run_id AND step.kind='detect' AND step.status='completed' AND json_extract(finding.value,'$.fingerprint')=?1)" } else { "" };
            let sql = format!("SELECT id FROM check_runs WHERE status IN ('completed','failed') AND (EXISTS(SELECT 1 FROM json_each(outcome,'$.outcome.findings') finding WHERE json_extract(finding.value,'$.fingerprint')=?1){detection}) ORDER BY started_at DESC,rowid DESC LIMIT 1");
            c.query_row(&sql, [fingerprint], |r| r.get::<_,String>(0)).optional()
        }).map_err(|e| e.to_string())?
    };
    let Some(reference) = reference else {
        return Ok(None);
    };
    let saved = lineage::load(db, &reference)?;
    let mut findings = saved.check.outcome.findings.clone();
    if let Some(output) = saved
        .workflow
        .as_ref()
        .and_then(|w| run_integrity::completed(w, RunStepKind::Detect))
    {
        let detected: Vec<Finding> = serde_json::from_value(
            output
                .get("findings")
                .cloned()
                .unwrap_or(serde_json::json!([])),
        )
        .map_err(|e| e.to_string())?;
        findings.extend(detected);
    }
    let matching = findings
        .into_iter()
        .filter(|f| f.fingerprint == fingerprint)
        .collect::<Vec<_>>();
    if matching.windows(2).any(|pair| pair[0] != pair[1]) {
        return Err("The selected run contains conflicting findings with this fingerprint".into());
    }
    Ok(matching.into_iter().next().map(|finding| (saved, finding)))
}

pub(crate) fn contributions(
    saved: &SavedCheck,
    finding: &Finding,
) -> Result<Vec<Contribution>, String> {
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
    let mut inputs = Vec::new();
    for claim in lineage::claims(&saved.snapshot)?
        .into_iter()
        .filter(|c| citations.contains(&c.citation))
    {
        let mut fields = BTreeMap::from([
            ("entity".into(), claim.entity_id),
            ("model".into(), claim.model_id),
            ("period".into(), claim.period),
            ("value".into(), claim.value),
            ("unit".into(), claim.unit.unwrap_or_default()),
            (
                "scale".into(),
                claim.scale.map(|s| s.to_string()).unwrap_or_default(),
            ),
            ("currency".into(), claim.currency),
            ("basis".into(), tag(&claim.basis)),
            ("source".into(), claim.source_id),
            ("authority".into(), tag(&claim.authority)),
            ("provenance".into(), tag(&claim.provenance)),
        ]);
        fields.insert("source_as_of".into(), claim.record_as_of.to_rfc3339());
        inputs.push(Contribution {
            kind: "claim",
            reference: format!("check:{}:claim:{}", saved.check.id, claim.id),
            claim_id: Some(claim.id),
            fields,
            citations: vec![claim.citation],
            reason: None,
        });
    }
    if let Some(output) = saved
        .workflow
        .as_ref()
        .and_then(|w| run_integrity::completed(w, RunStepKind::Reconcile))
    {
        if let Some(graph) = output.get("graph") {
            let graph: crate::graph::PortfolioGraph =
                serde_json::from_value(graph.clone()).map_err(|e| e.to_string())?;
            for edge in graph
                .edges
                .into_iter()
                .filter(|e| citations.contains(&e.citation))
            {
                let fields = BTreeMap::from([
                    ("entity".into(), edge.src),
                    ("counterparty".into(), edge.dst),
                    ("model".into(), edge.kind.as_str().into()),
                    ("period".into(), edge.period.unwrap_or_default()),
                    ("value".into(), edge.value.unwrap_or_default()),
                    ("unit".into(), edge.unit.unwrap_or_default()),
                    (
                        "scale".into(),
                        edge.scale.map(|s| s.to_string()).unwrap_or_default(),
                    ),
                    ("provenance".into(), "sourced".into()),
                    ("extraction".into(), tag(&edge.extraction_method)),
                    ("verbatim".into(), edge.verbatim.unwrap_or_default()),
                ]);
                inputs.push(Contribution {
                    kind: "relationship",
                    reference: format!("check:{}:edge:{}", saved.check.id, edge.id),
                    claim_id: None,
                    fields,
                    citations: vec![edge.citation],
                    reason: edge.unavailable_reason,
                });
            }
        }
        if let Some(facts) = output.get("facts") {
            let facts: Vec<super::financial_detectors::FinancialFact> =
                serde_json::from_value(facts.clone()).map_err(|e| e.to_string())?;
            for fact in facts
                .into_iter()
                .filter(|f| citations.contains(&f.citation))
            {
                if inputs
                    .iter()
                    .any(|input| input.citations.contains(&fact.citation))
                {
                    continue;
                }
                inputs.push(Contribution {
                    kind: "detector_input",
                    reference: format!("check:{}:fact:{}", saved.check.id, fact.id),
                    claim_id: None,
                    fields: BTreeMap::from([
                        ("entity".into(), fact.entity_id),
                        ("model".into(), fact.metric.model_id().into()),
                        ("period".into(), fact.period),
                        ("value".into(), fact.value),
                        ("unit".into(), fact.unit.unwrap_or_default()),
                        (
                            "scale".into(),
                            fact.scale.map(|s| s.to_string()).unwrap_or_default(),
                        ),
                        ("provenance".into(), tag(&fact.provenance)),
                    ]),
                    citations: vec![fact.citation],
                    reason: Some(
                        "Legacy detector input has no canonical claim in this saved run".into(),
                    ),
                });
            }
        }
    }
    for edge in saved
        .snapshot
        .edges
        .iter()
        .filter(|e| citations.contains(&e.citation))
    {
        if inputs
            .iter()
            .any(|input| input.citations.contains(&edge.citation))
        {
            continue;
        }
        inputs.push(Contribution {
            kind: "relationship",
            reference: format!("check:{}:edge:{}", saved.check.id, edge.id),
            claim_id: None,
            fields: BTreeMap::from([
                ("entity".into(), edge.src.clone()),
                ("counterparty".into(), edge.dst.clone()),
                ("model".into(), edge.kind.clone()),
                ("provenance".into(), "sourced".into()),
            ]),
            citations: vec![edge.citation.clone()],
            reason: None,
        });
    }
    for (index, assertion) in saved
        .snapshot
        .assertions
        .iter()
        .enumerate()
        .filter(|(_, a)| citations.contains(&a.citation))
    {
        inputs.push(Contribution {
            kind: "document_assertion",
            reference: format!("check:{}:assertion:{index}", saved.check.id),
            claim_id: None,
            fields: BTreeMap::from([
                ("entity".into(), assertion.entity_id.clone()),
                ("model".into(), assertion.model_id.clone()),
                ("period".into(), assertion.period.clone()),
                ("value".into(), assertion.value.clone()),
                ("unit".into(), assertion.unit.clone().unwrap_or_default()),
                (
                    "scale".into(),
                    assertion.scale.map(|s| s.to_string()).unwrap_or_default(),
                ),
                ("verbatim".into(), assertion.source_span.clone()),
                ("provenance".into(), "sourced".into()),
            ]),
            citations: vec![assertion.citation.clone()],
            reason: None,
        });
    }
    for (index, citation) in citations.iter().enumerate() {
        if inputs
            .iter()
            .any(|input| input.citations.contains(citation))
        {
            continue;
        }
        inputs.push(Contribution { kind:"evidence", reference:format!("check:{}:citation:{index}", saved.check.id), claim_id:None, fields:BTreeMap::new(), citations:vec![citation.clone()], reason:Some("This citation has no matching claim, relationship or assertion in the saved inputs".into()) });
    }
    if inputs.is_empty() {
        inputs.push(Contribution {
            kind: "evidence",
            reference: format!("check:{}:finding:{}", saved.check.id, finding.fingerprint),
            claim_id: None,
            fields: BTreeMap::new(),
            citations: vec![],
            reason: Some("The finding has no traceable contributing inputs".into()),
        });
    }
    inputs.sort_by(|a, b| a.reference.cmp(&b.reference));
    Ok(inputs)
}

fn tag(value: &impl serde::Serialize) -> String {
    serde_json::to_value(value)
        .expect("enum serializes")
        .as_str()
        .unwrap_or_default()
        .into()
}
