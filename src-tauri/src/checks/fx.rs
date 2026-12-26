//! Explicit derived comparisons. Original claims and their unit/scale checks
//! remain unchanged. Closing stocks and period-average flows use cited ECB rates.
use super::{Check, CheckContext, CheckOutcome, not_checked, outcome, result, subject};
use crate::contracts::{Citation, FactClaim};

fn projection(
    left: &FactClaim,
    right: &FactClaim,
    rates: &[FactClaim],
) -> Result<(super::compare::NumericComparison, Vec<Citation>), String> {
    let projection = crate::models::currency::project(left, right, rates)?;
    Ok((
        super::compare::NumericComparison {
            verdict: projection.verdict,
            claim: projection.methodology,
            fact: "Equal values after explicit, cited ECB reference-rate projection".into(),
            delta: Some(projection.delta),
            note: None,
        },
        projection.citations,
    ))
}

pub fn run(check: &dyn Check, ctx: &CheckContext<'_>) -> CheckOutcome {
    let model = ctx.params.get("model_id").map(String::as_str);
    let facts: Vec<_> = ctx
        .facts
        .iter()
        .filter(|f| {
            model.is_none_or(|m| m == f.model_id)
                && (f.model_id.starts_with("balance_sheet.")
                    || f.model_id.starts_with("income_statement.")
                    || f.model_id.starts_with("cash_flow."))
        })
        .collect();
    let mut results = vec![];
    for (i, left) in facts.iter().enumerate() {
        for right in facts.iter().skip(i + 1).filter(|r| {
            r.entity_id == left.entity_id
                && r.model_id == left.model_id
                && (r.period == left.period
                    || left
                        .claims
                        .first()
                        .zip(r.claims.first())
                        .is_some_and(|(a, b)| {
                            crate::models::currency::rate_window(a)
                                .ok()
                                .zip(crate::models::currency::rate_window(b).ok())
                                .is_some_and(|(a, b)| a == b)
                        }))
                && r.basis == left.basis
                && r.currency != left.currency
        }) {
            for a in &left.claims {
                for b in &right.claims {
                    let origin = |c: &FactClaim| {
                        c.extra
                            .get("origin_source_id")
                            .cloned()
                            .unwrap_or_else(|| c.source_id.clone())
                    };
                    if origin(a) == origin(b) {
                        continue;
                    }
                    if ctx.snapshot.sources.iter().any(|s| {
                        [a.source_id.as_str(), b.source_id.as_str(), "ecb_fx"]
                            .contains(&s.id.as_str())
                            && s.error.is_some()
                    }) {
                        results.push(not_checked(check,subject(left),"A participating source or ECB reference is unavailable; cached currency projection was not verified"));
                        continue;
                    }
                    match projection(a, b, &ctx.snapshot.fx_rates) {
                        Ok((comparison, citations)) => results.push(result(
                            check,
                            subject(left),
                            comparison,
                            citations,
                            Some("0".into()),
                        )),
                        Err(reason) => results.push(not_checked(check, subject(left), reason)),
                    }
                }
            }
        }
    }
    if results.is_empty() {
        results.push(not_checked(check,crate::contracts::CheckSubject{label:ctx.scope.portfolio.clone(),..Default::default()},"No independent cross-currency claims with matching entity, model, reporting period and basis"));
    }
    outcome(results)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contracts::Verdict;
    use crate::sources::connector;
    use std::collections::BTreeMap;
    fn claim(currency: &str, value: &str, source: &str) -> FactClaim {
        let raw = connector::fixture(b"synthetic currency evidence", "https://example.test/fx");
        connector::claim(
            source,
            "entity".into(),
            "balance_sheet.total_assets",
            "2026-09-08".into(),
            value.into(),
            currency.into(),
            Some(currency.into()),
            format!("{source}:{currency}"),
            raw.fetched_at,
            raw.fetched_at,
            &raw,
            BTreeMap::new(),
        )
    }
    #[test]
    fn cited_closing_projection_preserves_originals_and_exact_comparison() {
        let a = claim("USD", "120", "local_pdf");
        let b = claim("GBP", "80", "sec_edgar");
        let rates = [claim("USD", "1.2", "ecb_fx"), claim("GBP", "0.8", "ecb_fx")].map(|mut c| {
            c.model_id = "fx.reference_rate".into();
            c.unit = Some(format!("{}/EUR", c.currency));
            c.extra.insert("base_currency".into(), "EUR".into());
            c
        });
        let (comparison, citations) = projection(&a, &b, &rates).unwrap();
        assert_eq!(comparison.verdict, Verdict::Confirmed);
        assert_eq!(comparison.delta.as_deref(), Some("0"));
        assert_eq!(citations.len(), 4);
        assert!(comparison.claim.contains("1.2 USD/EUR"));
        assert_eq!(a.value, "120");
        let mut different = b.clone();
        different.value = "81".into();
        assert_eq!(
            projection(&a, &different, &rates).unwrap().0.verdict,
            Verdict::Contradicted
        );
        assert!(
            projection(&a, &b, &[])
                .unwrap_err()
                .contains("No cached ECB")
        );
        let mut flow = a.clone();
        flow.model_id = "income_statement.revenue".into();
        assert!(
            projection(&flow, &b, &rates)
                .unwrap_err()
                .contains("period-average")
        );
        let mut scaled = b.clone();
        scaled.scale = Some(6);
        scaled.value = "0.00008".into();
        assert_eq!(
            projection(&a, &scaled, &rates).unwrap().0.verdict,
            Verdict::Confirmed
        );
    }
}
