//! Run comparisons consume immutable check and detector outputs. Current facts,
//! mutable finding dismissals and today's clock never alter a historical DIFF.
use super::{authorize, empty, push, table, tag};
use crate::{
    checks::{
        engine::{self, CheckRun},
        snapshot::{CheckSnapshot, SourceSnapshot},
    },
    contracts::{
        BlindSpot, CheckResult, Citation, Finding, FindingLifecycle, ResolvedFact, Verdict,
    },
    index::database::Database,
    models::store,
    runtime::{findings, run, run_integrity, terminal::TerminalOutput},
};
use rust_decimal::Decimal;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Detection {
    findings: Vec<Finding>,
    blind_spots: Vec<BlindSpot>,
    #[serde(default)]
    detectors_checked: Vec<String>,
    #[serde(default)]
    period: Option<String>,
    #[serde(default)]
    detector_versions: BTreeMap<String, u32>,
}
struct Saved {
    run: CheckRun,
    snapshot: CheckSnapshot,
    detection: Detection,
    graph: Option<crate::graph::PortfolioGraph>,
}
fn saved(db: &Database, id: &str, require_review: bool) -> Result<Saved, String> {
    let workflow = if !super::is_public(db)? {
        Uuid::parse_str(id)
            .ok()
            .map(|id| run::get(db, id).map_err(|e| e.to_string()))
            .transpose()?
            .flatten()
    } else {
        None
    };
    let lookup = if let Some(workflow) = &workflow {
        run_integrity::saved_check(workflow)?
            .ok_or("Run has no completed integrity check snapshot")?
            .id
    } else {
        id.into()
    };
    let (checked, snapshot, owner): (CheckRun, CheckSnapshot, Option<String>) = db
        .with_connection(|c| {
            c.query_row(
                "SELECT outcome,snapshot,run_id FROM check_runs WHERE id=?1 AND status='completed'",
                [&lookup],
                |r| {
                    Ok((
                        serde_json::from_str(&r.get::<_, String>(0)?).map_err(store::json_error)?,
                        serde_json::from_str(&r.get::<_, String>(1)?).map_err(store::json_error)?,
                        r.get(2)?,
                    ))
                },
            )
        })
        .map_err(|e| format!("Saved integrity snapshot {id} unavailable: {e}"))?;
    let workflow = match (workflow, owner) {
        (Some(workflow), _) => Some(workflow),
        (None, Some(id)) => Some(
            run::get(db, Uuid::parse_str(&id).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?
                .ok_or("Owning workflow is missing")?,
        ),
        _ => None,
    };
    let graph = workflow
        .as_ref()
        .and_then(|workflow| run_integrity::completed(workflow, run::RunStepKind::Reconcile))
        .and_then(|output| output.get("graph"))
        .map(|graph| serde_json::from_value(graph.clone()).map_err(|e| e.to_string()))
        .transpose()?;
    let detection = if let Some(workflow) = workflow {
        if !crate::checks::snapshot::same_scope(&workflow.scope, &checked.scope) {
            return Err("Workflow and check snapshot scopes do not match".into());
        }
        if require_review && run_integrity::completed(&workflow, run::RunStepKind::Review).is_none()
        {
            return Err("DIFF requires a workflow that has completed Review".into());
        }
        let output = run_integrity::completed(&workflow, run::RunStepKind::Detect)
            .ok_or("Run has no completed detector snapshot")?;
        let mut detection: Detection =
            serde_json::from_value(output.clone()).map_err(|e| e.to_string())?;
        detection
            .blind_spots
            .extend(run_integrity::sync_blind_spots(&workflow));
        detection
    } else {
        Detection::default()
    };
    Ok(Saved {
        run: checked,
        snapshot,
        detection,
        graph,
    })
}

pub(super) fn query(
    db: &Database,
    thread: &str,
    a: &str,
    b: &str,
) -> Result<TerminalOutput, String> {
    let left = saved(db, a, true)?;
    let right = saved(db, b, true)?;
    authorize(db, thread, &left.run.scope)?;
    authorize(db, thread, &right.run.scope)?;
    if !crate::checks::snapshot::same_scope(&left.run.scope, &right.run.scope) {
        return Err("DIFF requires runs with the same scope".into());
    }
    let mut output = table(&[
        "kind",
        "reference",
        "before",
        "after",
        "change",
        "delta",
        "detail",
        "before_fingerprint",
        "after_fingerprint",
        "provenance",
    ]);
    facts(&mut output, &left.snapshot, &right.snapshot);
    checks(&mut output, &left, &right)?;
    sources(&mut output, &left, &right);
    findings(&mut output, &left, &right)?;
    if output.rows.is_empty() {
        return Ok(empty(
            "The saved snapshots contain no changed facts, checks or source health and no findings to compare.",
        ));
    }
    output.message = format!(
        "{} comparisons from saved check snapshots {} to {}; source ages use each run's saved date and threshold",
        output.rows.len(),
        left.run.id,
        right.run.id
    );
    Ok(output)
}
#[allow(clippy::too_many_arguments)]
fn row(
    output: &mut TerminalOutput,
    kind: &str,
    reference: String,
    before: String,
    after: String,
    change: &str,
    delta: Option<String>,
    detail: String,
    fingerprints: (&str, &str),
    citations: Vec<Citation>,
) {
    push(
        output,
        vec![
            kind.into(),
            reference,
            before,
            after,
            change.into(),
            delta.unwrap_or_default(),
            detail,
            fingerprints.0.into(),
            fingerprints.1.into(),
            "derived".into(),
        ],
        citations,
    );
}
fn cite<'a>(citations: impl Iterator<Item = &'a Citation>) -> Vec<Citation> {
    crate::charts::transform::citations(&citations.map(|c| vec![c.clone()]).collect::<Vec<_>>())
}
fn facts(output: &mut TerminalOutput, a: &CheckSnapshot, b: &CheckSnapshot) {
    fn map(
        snapshot: &CheckSnapshot,
    ) -> BTreeMap<(String, String, String, String, String), &ResolvedFact> {
        snapshot
            .facts
            .iter()
            .map(|f| {
                (
                    (
                        f.entity_id.clone(),
                        f.model_id.clone(),
                        f.period.clone(),
                        tag(&f.basis),
                        f.currency.clone(),
                    ),
                    f,
                )
            })
            .collect()
    }
    let left = map(a);
    let right = map(b);
    for key in left.keys().chain(right.keys()).collect::<BTreeSet<_>>() {
        let l = left.get(key).copied();
        let r = right.get(key).copied();
        let fingerprint = |f: &&ResolvedFact| {
            (
                f.value.clone(),
                f.unit.clone(),
                f.scale,
                f.method,
                store::input_fingerprint(&f.claims),
            )
        };
        if l.as_ref().map(fingerprint) == r.as_ref().map(fingerprint) {
            continue;
        }
        let (delta, detail) = match (l, r) {
            (Some(l), Some(r))
                if l.unit.is_some()
                    && l.scale.is_some()
                    && l.unit == r.unit
                    && l.scale == r.scale =>
            {
                let delta = l
                    .value
                    .as_ref()
                    .zip(r.value.as_ref())
                    .and_then(|(l, r)| {
                        r.replace(',', "")
                            .parse::<Decimal>()
                            .ok()?
                            .checked_sub(l.replace(',', "").parse::<Decimal>().ok()?)
                    })
                    .map(|d| d.to_string());
                let detail = if delta.is_some() {
                    format!(
                        "After minus before; unit {}; scale {:?}; original strings retained",
                        l.unit.as_deref().unwrap_or("unspecified"),
                        l.scale
                    )
                } else {
                    "No numeric delta: an input is unresolved, nonnumeric or exceeds Decimal bounds"
                        .into()
                };
                (delta, detail)
            }
            (Some(l), Some(r)) => (
                None,
                format!(
                    "Unit or scale changed or is unspecified: {:?}/{:?} to {:?}/{:?}; no conversion assumed",
                    l.unit, l.scale, r.unit, r.scale
                ),
            ),
            _ => (None, "Fact is present in only one snapshot".into()),
        };
        row(
            output,
            "fact",
            format!("{} / {} / {} / {} / {}", key.0, key.1, key.2, key.3, key.4),
            l.and_then(|f| f.value.clone()).unwrap_or_default(),
            r.and_then(|f| f.value.clone()).unwrap_or_default(),
            if l.is_none() {
                "added"
            } else if r.is_none() {
                "removed"
            } else {
                "changed"
            },
            delta,
            detail,
            ("", ""),
            cite(
                l.into_iter()
                    .chain(r)
                    .flat_map(|f| f.claims.iter().map(|c| &c.citation)),
            ),
        );
    }
}
fn check_map(saved: &Saved) -> Result<BTreeMap<String, &CheckResult>, String> {
    let mut map = BTreeMap::new();
    for result in &saved.run.outcome.results {
        if let Some(previous) = map.insert(engine::finding_key(result, &saved.snapshot), result) {
            if previous != result {
                return Err(format!(
                    "Saved run {} contains ambiguous repeated results for {} / {}; the comparison cannot identify a unique check",
                    saved.run.id, result.check_id, result.subject.label
                ));
            }
        }
    }
    Ok(map)
}
fn check_description(c: &CheckResult) -> String {
    format!(
        "{}; observed {}; expected {}{}",
        tag(&c.verdict),
        c.observed.as_deref().unwrap_or("unspecified"),
        c.expected.as_deref().unwrap_or("unspecified"),
        c.not_checked_reason
            .as_ref()
            .map(|s| format!("; {s}"))
            .unwrap_or_default()
    )
}
fn checks(output: &mut TerminalOutput, a: &Saved, b: &Saved) -> Result<(), String> {
    let left = check_map(a)?;
    let right = check_map(b)?;
    for key in left.keys().chain(right.keys()).collect::<BTreeSet<_>>() {
        let l = left.get(key).copied();
        let r = right.get(key).copied();
        if l == r {
            continue;
        }
        let c = r.or(l).expect("union key");
        row(
            output,
            "check",
            format!("{} v{} / {}", c.check_id, c.check_version, c.subject.label),
            l.map(check_description)
                .unwrap_or_else(|| "Not run in A".into()),
            r.map(check_description)
                .unwrap_or_else(|| "Not run in B".into()),
            if l.is_none() {
                "not_run_in_a"
            } else if r.is_none() {
                "not_run_in_b"
            } else {
                "changed"
            },
            None,
            "A missing check is not a clean result".into(),
            ("", ""),
            cite(l.into_iter().chain(r).flat_map(|c| c.citations.iter())),
        );
    }
    Ok(())
}
fn health(source: &SourceSnapshot, saved: &Saved) -> (String, String) {
    if let Some(reason) = &source.error {
        return ("not_checked".into(), reason.clone());
    }
    let Some(as_of) = source.as_of else {
        return ("never_fetched".into(), "No saved source observation".into());
    };
    let limit = saved
        .run
        .outcome
        .results
        .iter()
        .find(|c| {
            c.check_id == "source_staleness"
                && c.subject.label == source.id
                && c.verdict != Verdict::NotChecked
        })
        .and_then(|c| c.expected.as_ref()?.parse::<u32>().ok())
        .or(source.max_age_days);
    let Some(limit) = limit else {
        return (
            "not_checked".into(),
            "This older snapshot did not preserve a freshness threshold".into(),
        );
    };
    let age = (saved.snapshot.as_of - as_of).num_days();
    if as_of > saved.snapshot.as_of {
        return (
            "not_checked".into(),
            "Source observation is later than the saved run".into(),
        );
    }
    (
        if age > i64::from(limit) {
            "stale"
        } else {
            "fresh"
        }
        .into(),
        format!(
            "Source as of {as_of}; age {age} days at {}; limit {limit} days",
            saved.snapshot.as_of
        ),
    )
}
fn sources(output: &mut TerminalOutput, a: &Saved, b: &Saved) {
    let left = a
        .snapshot
        .sources
        .iter()
        .map(|s| (&s.id, s))
        .collect::<BTreeMap<_, _>>();
    let right = b
        .snapshot
        .sources
        .iter()
        .map(|s| (&s.id, s))
        .collect::<BTreeMap<_, _>>();
    for id in left.keys().chain(right.keys()).collect::<BTreeSet<_>>() {
        let l = left.get(id).copied();
        let r = right.get(id).copied();
        let (ls, ld) = l
            .map(|s| health(s, a))
            .unwrap_or(("not_recorded".into(), "Source absent from A".into()));
        let (rs, rd) = r
            .map(|s| health(s, b))
            .unwrap_or(("not_recorded".into(), "Source absent from B".into()));
        if ls == rs && l == r {
            continue;
        }
        let change = if rs == "stale" && ls != "stale" {
            "newly_stale"
        } else if ls == "stale" && rs == "fresh" {
            "refreshed"
        } else if l.is_none() {
            "not_recorded_in_a"
        } else if r.is_none() {
            "not_recorded_in_b"
        } else if ls != rs {
            "health_changed"
        } else {
            "updated"
        };
        row(
            output,
            "source",
            (*id).clone(),
            ls,
            rs,
            change,
            None,
            format!("A: {ld}; B: {rd}"),
            ("", ""),
            cite(
                a.snapshot
                    .facts
                    .iter()
                    .chain(&b.snapshot.facts)
                    .flat_map(|f| &f.claims)
                    .chain(a.snapshot.fx_rates.iter())
                    .chain(b.snapshot.fx_rates.iter())
                    .filter(|c| c.source_id == **id)
                    .map(|c| &c.citation),
            ),
        );
    }
}

struct FindingRef<'a> {
    finding: &'a Finding,
    check: Option<String>,
}
fn finding_map(saved: &Saved) -> BTreeMap<String, FindingRef<'_>> {
    let mut result = saved
        .detection
        .findings
        .iter()
        .map(|f| {
            (
                format!("detector:{}", f.fingerprint),
                FindingRef {
                    finding: f,
                    check: None,
                },
            )
        })
        .collect::<BTreeMap<_, _>>();
    let keys = saved
        .run
        .outcome
        .results
        .iter()
        .map(|c| {
            let key = engine::finding_key(c, &saved.snapshot);
            let legacy = hex::encode(Sha256::digest(
                serde_json::to_vec(c).expect("check serializes"),
            ));
            (key, legacy)
        })
        .collect::<Vec<_>>();
    for f in &saved.run.outcome.findings {
        let key = keys
            .iter()
            .find(|(key, legacy)| f.fingerprint == *key || f.fingerprint == *legacy)
            .map(|(key, _)| key.clone());
        let identity = key
            .as_ref()
            .map(|k| format!("check:{k}"))
            .unwrap_or_else(|| format!("legacy-check:{}", f.fingerprint));
        result.insert(
            identity,
            FindingRef {
                finding: f,
                check: key,
            },
        );
    }
    result
}
fn absent_reason(f: &FindingRef<'_>, previous: &Saved, saved: &Saved) -> Option<String> {
    if let Some(key) = &f.check {
        let map = match check_map(saved) {
            Ok(map) => map,
            Err(reason) => return Some(reason),
        };
        return match map.get(key) {
            Some(c) if c.verdict == Verdict::Confirmed => None,
            Some(c) => Some(format!(
                "Check {} is {}; {}",
                c.check_id,
                tag(&c.verdict),
                c.not_checked_reason
                    .as_deref()
                    .unwrap_or("no cited finding was produced")
            )),
            None => Some(format!(
                "Check {} was not run for this subject",
                f.finding.detector
            )),
        };
    }
    if f.finding
        .entities
        .iter()
        .any(|e| !saved.snapshot.all_entities.contains(e))
        || !f
            .finding
            .entities
            .iter()
            .any(|e| saved.snapshot.entities.contains(e))
    {
        return Some("A finding entity is outside the later run's saved evidence scope".into());
    }
    if previous.detection.period != saved.detection.period {
        return Some("The later detector run used a different reporting period".into());
    }
    let version = |d: &Detection| {
        d.detector_versions
            .get(&f.finding.detector)
            .copied()
            .unwrap_or(1)
    };
    if version(&previous.detection) != version(&saved.detection) {
        return Some("The detector methodology changed; absence under a different version does not establish resolution".into());
    }
    if !saved
        .detection
        .detectors_checked
        .contains(&f.finding.detector)
    {
        return Some(format!(
            "The saved run does not establish that detector {} checked this subject",
            f.finding.detector
        ));
    }
    // Source failures may be recorded by Sync rather than the detector. They
    // cannot turn the disappearance of a finding into a verified resolution.
    if let Some(gap) = saved.detection.blind_spots.iter().find(|g| {
        (g.detector == f.finding.detector || g.detector.starts_with("sync/"))
            && (g.affected_entities.is_empty()
                || g.affected_entities
                    .iter()
                    .any(|e| f.finding.entities.contains(e)))
    }) {
        return Some(gap.reason.clone());
    }
    if let Some(reason) = saved.snapshot.sources.iter().find_map(|s| {
        s.error
            .as_ref()
            .map(|reason| format!("Source {} is unavailable: {reason}", s.id))
    }) {
        return Some(reason);
    }
    let evidence = cite(f.finding.evidence.rows().flat_map(|r| {
        r.cells
            .values()
            .map(|c| &c.citation)
            .chain(std::iter::once(&r.citation))
    }));
    if matches!(
        f.finding.detector.as_str(),
        "circular_revenue" | "counterparty_concentration" | "contagion_exposure"
    ) {
        if let Some(reason) = graph_absence_reason(
            f.finding,
            &evidence,
            previous.graph.as_ref(),
            saved.graph.as_ref(),
        ) {
            return Some(reason);
        }
    }
    for former in previous.snapshot.facts.iter().filter(|fact| {
        fact.claims
            .iter()
            .any(|claim| evidence.contains(&claim.citation))
    }) {
        if !saved.snapshot.facts.iter().any(|fact| {
            fact.entity_id == former.entity_id
                && fact.model_id == former.model_id
                && fact.period == former.period
                && fact.basis == former.basis
                && fact.currency == former.currency
                && fact.value.is_some()
        }) {
            return Some(format!(
                "The later run lacks a resolved input for {} / {} / {}",
                former.entity_id, former.model_id, former.period
            ));
        }
    }
    None
}

fn graph_absence_reason(
    finding: &Finding,
    evidence: &[Citation],
    former: Option<&crate::graph::PortfolioGraph>,
    current: Option<&crate::graph::PortfolioGraph>,
) -> Option<String> {
    let verify = || -> Result<(), String> {
        let former = former.ok_or("Original run has no frozen graph inputs")?;
        let current = current.ok_or("Later run has no frozen graph inputs")?;
        let former_edges = former
            .edges
            .iter()
            .filter(|edge| {
                finding.evidence.rows().any(|row| row.id == edge.id)
                    || evidence.contains(&edge.citation)
            })
            .collect::<Vec<_>>();
        if former_edges.is_empty() {
            return Err("Original graph contributions could not be established".into());
        }
        let mut checked = Vec::new();
        for edge in former_edges {
            let matches = current
                .edges
                .iter()
                .filter(|candidate| {
                    candidate.src == edge.src
                        && candidate.dst == edge.dst
                        && candidate.kind == edge.kind
                        && candidate.period == edge.period
                })
                .collect::<Vec<_>>();
            if matches.len() != 1 {
                return Err(format!(
                    "Later run has missing or duplicate relationship evidence for {} to {} in {}",
                    edge.src,
                    edge.dst,
                    edge.period.as_deref().unwrap_or("unknown period")
                ));
            }
            if matches[0].unit != edge.unit || matches[0].scale != edge.scale {
                return Err(
                    "Relationship units or scales changed; absence does not establish resolution"
                        .into(),
                );
            }
            checked.push(matches[0]);
        }
        crate::runtime::detectors::inputs::amounts(&checked).map(|_| ())
    };
    verify().err()
}
/// Rank and DIFF use the same evidence requirements. Rank's current run has
/// completed Detect and Check but has not reached Review yet.
pub(crate) fn resolution_reason(
    db: &Database,
    origin: Uuid,
    current: Uuid,
    finding: &Finding,
) -> Option<String> {
    let compare = || -> Result<Option<String>, String> {
        let old = saved(db, &origin.to_string(), false)?;
        let new = saved(db, &current.to_string(), false)?;
        if !crate::checks::snapshot::same_scope(&old.run.scope, &new.run.scope) {
            return Ok(Some("The evidence scope changed".into()));
        }
        let map = finding_map(&old);
        let reference = map
            .values()
            .find(|f| f.finding.fingerprint == finding.fingerprint)
            .ok_or("The original finding has no immutable detector or check output")?;
        Ok(absent_reason(reference, &old, &new))
    };
    match compare() {
        Ok(reason) => reason,
        Err(reason) => Some(reason),
    }
}
fn findings(output: &mut TerminalOutput, a: &Saved, b: &Saved) -> Result<(), String> {
    let left = finding_map(a);
    let right = finding_map(b);
    for key in left.keys().chain(right.keys()).collect::<BTreeSet<_>>() {
        let l = left.get(key);
        let r = right.get(key);
        let (change, detail) = match (l, r) {
            (Some(l), Some(r)) => {
                let lifecycle =
                    findings::compare_lifecycle(l.finding, r.finding).map_err(|e| e.to_string())?;
                (tag(&lifecycle),"Lifecycle compares saved evidence; escalation reflects increased severity and worsened reflects changed evidence".into())
            }
            (Some(l), None) => match absent_reason(l, a, b) {
                None => (
                    tag(&FindingLifecycle::Resolved),
                    "The relevant check or detector ran without this finding".into(),
                ),
                Some(reason) => (
                    "not_checked".into(),
                    format!("Resolution cannot be established: {reason}"),
                ),
            },
            (None, Some(_)) => (tag(&FindingLifecycle::New), "Finding appears in B".into()),
            _ => unreachable!(),
        };
        row(
            output,
            "finding",
            key.clone(),
            l.map(|f| f.finding.headline.clone()).unwrap_or_default(),
            r.map(|f| f.finding.headline.clone()).unwrap_or_default(),
            &change,
            None,
            detail,
            (
                l.map(|f| f.finding.fingerprint.as_str()).unwrap_or(""),
                r.map(|f| f.finding.fingerprint.as_str()).unwrap_or(""),
            ),
            cite(
                l.into_iter()
                    .chain(r)
                    .flat_map(|f| f.finding.evidence.rows())
                    .flat_map(|r| {
                        r.cells
                            .values()
                            .map(|c| &c.citation)
                            .chain(std::iter::once(&r.citation))
                    }),
            ),
        );
    }
    Ok(())
}

#[cfg(test)]
#[path = "integrity_diff_tests.rs"]
mod tests;
