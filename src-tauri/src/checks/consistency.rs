use super::{
    Check, CheckContext, CheckOutcome, citations,
    compare::{self, NumericComparison},
    not_checked, outcome, result, subject,
};
use crate::{
    contracts::{Basis, CheckSubject, ResolvedFact, Verdict},
    models::{
        exact_value::Value,
        statements::{FOOTINGS, Footing},
    },
};
use std::collections::{BTreeMap, BTreeSet};

pub fn run(check: &dyn Check, ctx: &CheckContext<'_>) -> CheckOutcome {
    let results=match check.id() {
        "statement_footing"=>foot(check,ctx,FOOTINGS),
        "cross_foot"=>foot(check,ctx,&[Footing{total:"balance_sheet.total_assets",components:&[("balance_sheet.total_liabilities",1),("balance_sheet.total_equity",1)]}]),
        "unit_scale_coherence"=>coherence(check,ctx),
        "period_continuity"=>continuity(check,ctx),
        "referential_integrity"=>ctx.snapshot.edges.iter().map(|edge|{
            let subject=CheckSubject {label:format!("{}: {} -> {}",edge.id,edge.src,edge.dst),entity_id:Some(edge.src.clone()),..Default::default()};
            result(check,subject,compare::existence("edge endpoints",ctx.snapshot.all_entities.contains(&edge.src)&&ctx.snapshot.all_entities.contains(&edge.dst)),vec![edge.citation.clone()],None)
        }).collect(),
        "adapter_shape_stable"=>ctx.snapshot.adapters.iter().map(|(adapter,status)|{
            let subject=CheckSubject {label:adapter.clone(),..Default::default()};
            if status=="ok" {result(check,subject,compare::existence("adapter contract",true),vec![],None)} else {not_checked(check,subject,format!("Adapter {adapter} is {status}; claims from a changed response shape must not be checked"))}
        }).collect(),
        _=>vec![],
    };
    if results.is_empty() {
        outcome(vec![not_checked(
            check,
            CheckSubject {
                label: ctx.scope.portfolio.clone(),
                ..Default::default()
            },
            format!("No eligible observations for {}", check.id()),
        )])
    } else {
        outcome(results)
    }
}

fn foot(
    check: &dyn Check,
    ctx: &CheckContext<'_>,
    rules: &[Footing],
) -> Vec<crate::contracts::CheckResult> {
    let tolerance = ctx
        .params
        .get("tolerance")
        .cloned()
        .unwrap_or_else(|| "0".into());
    let parsed_tolerance = Value::parse(&tolerance).expect("suite validated exact tolerance");
    let mut results = Vec::new();
    for rule in rules {
        for total in ctx.facts.iter().filter(|f| f.model_id == rule.total) {
            let mut sources = citations(total);
            let mut sum = Value::integer(0);
            let mut missing = None;
            let mut mismatch = false;
            for (model, sign) in rule.components {
                let component = ctx.facts.iter().find(|f| {
                    f.entity_id == total.entity_id
                        && f.model_id == *model
                        && f.period == total.period
                        && f.basis == total.basis
                        && f.currency == total.currency
                });
                let Some(component) = component else {
                    missing = Some(format!(
                        "Required component {model} is missing; missing values are not zero"
                    ));
                    break;
                };
                sources.extend(citations(component));
                let Some(value) = component.value.as_deref() else {
                    missing = Some(format!(
                        "Required component {model} has unresolved source claims"
                    ));
                    break;
                };
                if component.unit != total.unit || component.scale != total.scale {
                    mismatch = true;
                    break;
                }
                let Ok(value) =
                    Value::parse(value).and_then(|v| v.multiply(Value::integer(i128::from(*sign))))
                else {
                    missing = Some(format!(
                        "Component {model} is not a representable exact decimal"
                    ));
                    break;
                };
                let Ok(next) = sum.add(value) else {
                    missing =
                        Some("Exact footing addition exceeds supported integer bounds".into());
                    break;
                };
                sum = next;
            }
            let Some(value) = total.value.as_deref() else {
                results.push(not_checked(
                    check,
                    subject(total),
                    "Subtotal has unresolved source claims",
                ));
                continue;
            };
            if let Some(reason) = missing {
                results.push(not_checked(check, subject(total), reason));
                continue;
            }
            if total.unit.is_none() || total.scale.is_none() || total.currency == "UNSPECIFIED" {
                results.push(not_checked(
                    check,
                    subject(total),
                    "Subtotal unit, currency, or scale is unspecified",
                ));
                continue;
            }
            let comparison = if mismatch {
                NumericComparison {
                    verdict: Verdict::Contradicted,
                    claim: value.into(),
                    fact: "identical component unit and scale".into(),
                    delta: None,
                    note: None,
                }
            } else {
                let Ok(total_value) = Value::parse(value) else {
                    results.push(not_checked(
                        check,
                        subject(total),
                        "Subtotal is not a representable exact decimal",
                    ));
                    continue;
                };
                compare::numeric_values_within(
                    value,
                    &sum.text(),
                    total_value,
                    sum,
                    parsed_tolerance,
                )
            };
            results.push(result(
                check,
                subject(total),
                comparison,
                sources,
                Some(tolerance.clone()),
            ));
        }
    }
    results
}

fn coherence(check: &dyn Check, ctx: &CheckContext<'_>) -> Vec<crate::contracts::CheckResult> {
    let mut groups: BTreeMap<(String, String, String, Basis), Vec<&ResolvedFact>> = BTreeMap::new();
    for fact in ctx.facts {
        if crate::models::registry::lookup(&fact.model_id).is_some_and(|m| m.unit_required) {
            groups
                .entry((
                    fact.entity_id.clone(),
                    fact.model_id.clone(),
                    fact.currency.clone(),
                    fact.basis,
                ))
                .or_default()
                .push(fact);
        }
    }
    groups
        .into_values()
        .map(|facts| {
            let claims: Vec<_> = facts.iter().flat_map(|f| &f.claims).collect();
            let first = facts[0];
            if claims
                .iter()
                .any(|c| c.unit.is_none() || c.scale.is_none() || c.currency == "UNSPECIFIED")
            {
                return not_checked(
                    check,
                    subject(first),
                    "A claim lacks an explicit unit, currency, or scale",
                );
            }
            let units: BTreeSet<_> = claims.iter().map(|c| (&c.unit, c.scale)).collect();
            result(
                check,
                subject(first),
                NumericComparison {
                    verdict: if units.len() == 1 {
                        Verdict::Confirmed
                    } else {
                        Verdict::Contradicted
                    },
                    claim: units.len().to_string(),
                    fact: "1".into(),
                    delta: None,
                    note: None,
                },
                claims.iter().map(|c| c.citation.clone()).collect(),
                None,
            )
        })
        .collect()
}

/// Only declared period formats are understood; ambiguous fiscal dates stay unknown.
pub fn period_end(period: &str) -> Option<chrono::NaiveDate> {
    let end = period.rsplit('/').next()?;
    if let Ok(date) = chrono::NaiveDate::parse_from_str(end, "%Y-%m-%d") {
        return Some(date);
    }
    if let Some(year) = period
        .strip_prefix("FY")
        .and_then(|s| s.parse::<i32>().ok())
    {
        return chrono::NaiveDate::from_ymd_opt(year, 12, 31);
    }
    let compact = period.replace('-', "");
    let (year, quarter) = compact.split_once('Q')?;
    let year = year.parse::<i32>().ok()?;
    let quarter = quarter.parse::<u32>().ok()?;
    let (month, day) = match quarter {
        1 => (3, 31),
        2 => (6, 30),
        3 => (9, 30),
        4 => (12, 31),
        _ => return None,
    };
    chrono::NaiveDate::from_ymd_opt(year, month, day)
}
fn continuity(check: &dyn Check, ctx: &CheckContext<'_>) -> Vec<crate::contracts::CheckResult> {
    let max = ctx
        .params
        .get("maxGapDays")
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(120);
    let mut groups: BTreeMap<(String, String, String, Basis), Vec<&ResolvedFact>> = BTreeMap::new();
    for fact in ctx.facts {
        groups
            .entry((
                fact.entity_id.clone(),
                fact.model_id.clone(),
                fact.currency.clone(),
                fact.basis,
            ))
            .or_default()
            .push(fact);
    }
    groups
        .into_values()
        .map(|facts| {
            let first = facts[0];
            let ends: Option<BTreeSet<_>> = facts.iter().map(|f| period_end(&f.period)).collect();
            let Some(ends) = ends else {
                return not_checked(
                    check,
                    subject(first),
                    "Period format has no explicit supported date boundary",
                );
            };
            if ends.len() < 2 {
                return not_checked(
                    check,
                    subject(first),
                    "At least two distinct periods are required to check continuity",
                );
            }
            let ends: Vec<_> = ends.into_iter().collect();
            let gap = ends
                .windows(2)
                .map(|pair| (pair[1] - pair[0]).num_days())
                .max()
                .unwrap();
            let citations = facts.iter().flat_map(|f| citations(f)).collect();
            result(
                check,
                subject(first),
                NumericComparison {
                    verdict: if gap <= max {
                        Verdict::Confirmed
                    } else {
                        Verdict::Contradicted
                    },
                    claim: gap.to_string(),
                    fact: max.to_string(),
                    delta: Some((gap - max).max(0).to_string()),
                    note: None,
                },
                citations,
                None,
            )
        })
        .collect()
}
