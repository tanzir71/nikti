use super::{
    Check, CheckContext, CheckOutcome, citations, compare::NumericComparison, not_checked, outcome,
    result, subject,
};
use crate::contracts::{CheckSubject, Verdict};
pub fn run(check: &dyn Check, ctx: &CheckContext<'_>) -> CheckOutcome {
    let mut results = Vec::new();
    match check.id() {
        "source_staleness" => {
            for source in &ctx.snapshot.sources {
                let subject = CheckSubject {
                    label: source.id.clone(),
                    ..Default::default()
                };
                if let Some(error) = &source.error {
                    results.push(not_checked(check, subject, error));
                    continue;
                }
                let Some(as_of) = source.as_of else {
                    results.push(not_checked(
                        check,
                        subject,
                        "Source has never supplied a snapshot",
                    ));
                    continue;
                };
                let limit = ctx
                    .params
                    .get("maxAgeDays")
                    .and_then(|v| v.parse::<i64>().ok())
                    .unwrap_or_else(|| {
                        source
                            .max_age_days
                            .map(i64::from)
                            .or_else(|| {
                                ctx.sources
                                    .get(&source.id)
                                    .map(|s| i64::from(s.max_age_days))
                            })
                            .unwrap_or(95)
                    });
                let age = (ctx.as_of - as_of).num_days();
                if as_of > ctx.as_of {
                    results.push(not_checked(
                        check,
                        subject,
                        "Source timestamp is later than the check snapshot",
                    ));
                    continue;
                }
                let sources = ctx
                    .facts
                    .iter()
                    .flat_map(|f| &f.claims)
                    .filter(|c| c.source_id == source.id)
                    .map(|c| c.citation.clone())
                    .collect();
                results.push(result(
                    check,
                    subject,
                    NumericComparison {
                        verdict: if age <= limit {
                            Verdict::Confirmed
                        } else {
                            Verdict::Contradicted
                        },
                        claim: age.to_string(),
                        fact: limit.to_string(),
                        delta: Some((age - limit).max(0).to_string()),
                        note: None,
                    },
                    sources,
                    None,
                ));
            }
        }
        "filing_freshness" => {
            for entity in &ctx.snapshot.entities {
                let latest = ctx
                    .facts
                    .iter()
                    .filter(|f| {
                        f.entity_id == *entity
                            && (f.model_id.starts_with("income_statement.")
                                || f.model_id.starts_with("balance_sheet.")
                                || f.model_id.starts_with("cash_flow."))
                    })
                    .max_by_key(|f| super::consistency::period_end(&f.period));
                let Some(fact) = latest else {
                    results.push(not_checked(
                        check,
                        CheckSubject {
                            label: entity.clone(),
                            entity_id: Some(entity.clone()),
                            ..Default::default()
                        },
                        "No financial filing is available",
                    ));
                    continue;
                };
                let Some(end) = super::consistency::period_end(&fact.period) else {
                    results.push(not_checked(
                        check,
                        subject(fact),
                        "Filing period boundary is unknown",
                    ));
                    continue;
                };
                let age = (ctx.as_of.date_naive() - end).num_days();
                let limit = ctx
                    .params
                    .get("maxAgeDays")
                    .and_then(|v| v.parse::<i64>().ok())
                    .unwrap_or(95);
                if age < 0 {
                    results.push(not_checked(
                        check,
                        subject(fact),
                        "Filing period ends after the check date",
                    ));
                    continue;
                }
                results.push(result(
                    check,
                    subject(fact),
                    NumericComparison {
                        verdict: if age <= limit {
                            Verdict::Confirmed
                        } else {
                            Verdict::Contradicted
                        },
                        claim: age.to_string(),
                        fact: limit.to_string(),
                        delta: Some((age - limit).max(0).to_string()),
                        note: None,
                    },
                    citations(fact),
                    None,
                ));
            }
        }
        "coverage_completeness" => {
            let mut reported = std::collections::BTreeSet::new();
            for claim in ctx.facts.iter().flat_map(|fact| &fact.claims) {
                if let Some(gap) = claim.extra.get("coverage_gaps") {
                    if reported.insert((
                        claim.entity_id.clone(),
                        claim.source_id.clone(),
                        gap.clone(),
                    )) {
                        let mut draft = not_checked(
                            check,
                            CheckSubject {
                                label: format!("{} {} coverage", claim.entity_id, claim.source_id),
                                entity_id: Some(claim.entity_id.clone()),
                                ..Default::default()
                            },
                            gap,
                        )
                        .data()
                        .clone();
                        draft.citations = vec![claim.citation.clone()];
                        results.push(
                            crate::contracts::CheckResult::new(draft).expect("reason is present"),
                        );
                    }
                }
            }
            for entity in &ctx.snapshot.entities {
                for model in crate::sources::registry::ALL_FINANCIAL_MODELS {
                    let facts: Vec<_> = ctx
                        .facts
                        .iter()
                        .filter(|f| f.entity_id == *entity && f.model_id == *model)
                        .collect();
                    let subject = CheckSubject {
                        label: format!("{entity} {model}"),
                        entity_id: Some(entity.clone()),
                        model_id: Some((*model).into()),
                        ..Default::default()
                    };
                    if facts.is_empty() {
                        results.push(not_checked(
                            check,
                            subject,
                            "No source covers this required canonical model",
                        ));
                    } else {
                        results.push(result(
                            check,
                            subject,
                            NumericComparison {
                                verdict: Verdict::Confirmed,
                                claim: facts.len().to_string(),
                                fact: "at least one sourced observation".into(),
                                delta: None,
                                note: None,
                            },
                            facts.iter().flat_map(|f| citations(f)).collect(),
                            None,
                        ));
                    }
                }
            }
        }
        _ => {}
    }
    if results.is_empty() {
        results.push(not_checked(
            check,
            CheckSubject {
                label: ctx.scope.portfolio.clone(),
                ..Default::default()
            },
            "No eligible source or entity is available for the freshness check",
        ));
    }
    outcome(results)
}
