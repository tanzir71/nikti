use super::{
    Check, CheckContext, CheckOutcome, citations, compare::NumericComparison, not_checked, outcome,
    result, subject,
};
use crate::contracts::{CheckSubject, Verdict};
use std::collections::BTreeSet;

pub fn run(check: &dyn Check, ctx: &CheckContext<'_>) -> CheckOutcome {
    let model = ctx
        .params
        .get("model_id")
        .map(String::as_str)
        .unwrap_or("income_statement.revenue");
    let minimum = ctx
        .params
        .get("minimumSources")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(2);
    let mut results = Vec::new();
    for entity in &ctx.snapshot.entities {
        let facts: Vec<_> = ctx
            .facts
            .iter()
            .filter(|f| f.entity_id == *entity && f.model_id == model)
            .collect();
        if facts.is_empty() {
            results.push(not_checked(
                check,
                CheckSubject {
                    label: entity.clone(),
                    entity_id: Some(entity.clone()),
                    model_id: Some(model.into()),
                    ..Default::default()
                },
                "No claims for the requested canonical model",
            ));
            continue;
        }
        for fact in facts {
            if let Some(reason) = fact
                .claims
                .iter()
                .find_map(|c| c.extra.get("unmet_identity_link"))
            {
                results.push(not_checked(check, subject(fact), reason.clone()));
                continue;
            }
            // A restated filing or two adapters for one origin never count as two sources.
            let origins: BTreeSet<_> = fact
                .claims
                .iter()
                .map(|c| {
                    c.extra
                        .get("origin_source_id")
                        .map(String::as_str)
                        .unwrap_or(&c.source_id)
                })
                .collect();
            if origins.len() < minimum {
                results.push(not_checked(
                    check,
                    subject(fact),
                    format!(
                        "Requires {minimum} independent sources; {} available",
                        origins.len()
                    ),
                ));
                continue;
            }
            if fact.claims.iter().any(|c| {
                ctx.snapshot
                    .sources
                    .iter()
                    .any(|s| s.id == c.source_id && s.error.is_some())
            }) {
                results.push(not_checked(check,subject(fact),"A participating source is unavailable or has changed shape; cached claims were not refreshed"));
                continue;
            }
            let disagreement = fact.disagreement.as_ref();
            let verdict = if disagreement.is_some_and(|d| d.reason == "not_comparable") {
                Verdict::NotChecked
            } else if disagreement.is_some() {
                Verdict::Contradicted
            } else {
                Verdict::Confirmed
            };
            let comparison = NumericComparison {
                verdict,
                claim: fact
                    .claims
                    .iter()
                    .map(|c| format!("{}={}", c.source_id, c.value))
                    .collect::<Vec<_>>()
                    .join("; "),
                fact: "agreement across independent source claims".into(),
                delta: disagreement.and_then(|d| d.spread.clone()),
                note: (verdict == Verdict::NotChecked)
                    .then(|| "Source values are not comparable exact decimals".into()),
            };
            results.push(result(
                check,
                subject(fact),
                comparison,
                citations(fact),
                Some("0".into()),
            ));
        }
    }
    if results.is_empty() {
        results.push(not_checked(
            check,
            CheckSubject {
                label: ctx.scope.portfolio.clone(),
                model_id: Some(model.into()),
                ..Default::default()
            },
            "No entities or canonical facts in scope",
        ));
    }
    outcome(results)
}
