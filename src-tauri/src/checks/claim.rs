use super::{Check, CheckContext, CheckOutcome, compare, not_checked, outcome, result};
use crate::contracts::{CheckSubject, Citation, Verdict};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct ClaimAssertion {
    pub entity_id: String,
    pub model_id: String,
    pub period: String,
    pub value: String,
    pub unit: Option<String>,
    pub scale: Option<i32>,
    pub source_span: String,
    pub citation: Citation,
}
pub fn run(check: &dyn Check, ctx: &CheckContext<'_>) -> CheckOutcome {
    if ctx.snapshot.documents.is_empty() {
        return outcome(vec![not_checked(
            check,
            CheckSubject {
                label: ctx.scope.portfolio.clone(),
                ..Default::default()
            },
            "No indexed documents in scope",
        )]);
    }
    if ctx.snapshot.assertions.is_empty() {
        let gaps: Vec<_> = ctx
            .snapshot
            .sources
            .iter()
            .filter_map(|source| {
                let document = source
                    .id
                    .strip_prefix("claim_extraction:")
                    .or_else(|| source.id.strip_prefix("document_import:"))?;
                if !ctx.snapshot.documents.contains(document) {
                    return None;
                }
                Some(not_checked(
                    check,
                    CheckSubject {
                        label: document.into(),
                        document_id: Some(document.into()),
                        ..Default::default()
                    },
                    source.error.clone()?,
                ))
            })
            .collect();
        if !gaps.is_empty() {
            return outcome(gaps);
        }
        return outcome(vec![not_checked(
            check,
            CheckSubject {
                label: ctx.scope.portfolio.clone(),
                ..Default::default()
            },
            "No validated claim extraction is available for the indexed documents; extraction must complete before comparison",
        )]);
    }
    let mut results: Vec<_> = ctx
        .snapshot
        .assertions
        .iter()
        .map(|assertion| {
            let subject = CheckSubject {
                label: assertion.source_span.clone(),
                entity_id: Some(assertion.entity_id.clone()),
                model_id: Some(assertion.model_id.clone()),
                period: Some(assertion.period.clone()),
                document_id: Some(assertion.citation.document_id.clone()),
            };
            let span_valid = ctx.snapshot.texts.iter().any(|text| {
                text.document_id == assertion.citation.document_id
                    && text.page == assertion.citation.page
                    && compare::text_span(&assertion.source_span, &text.text).verdict
                        == Verdict::Confirmed
            }) && assertion.source_span.contains(&assertion.value);
            if !span_valid {
                return not_checked(
                    check,
                    subject,
                    "Extractor span or numeric value is not verbatim in the cited indexed page",
                );
            }
            let matches: Vec<_> = ctx
                .facts
                .iter()
                .filter(|fact| {
                    fact.entity_id == assertion.entity_id
                        && fact.model_id == assertion.model_id
                        && fact.period == assertion.period
                })
                .collect();
            if matches.len() != 1 {
                return not_checked(
                    check,
                    subject,
                    "A unique fact with matching entity, model, period and basis is not available",
                );
            }
            let fact = matches[0];
            let Some(value) = &fact.value else {
                return not_checked(
                    check,
                    subject,
                    "Source fact is unresolved; an analyst must review the disagreement",
                );
            };
            let selected = fact.disagreement.as_ref().and_then(|d| d.resolved_claim_id.as_deref());
            if !fact.claims.iter().any(|claim| selected.is_none_or(|id| claim.id == id) && claim.citation.document_id != assertion.citation.document_id) {
                return not_checked(check, subject, "Independent source evidence is missing; a document cannot corroborate its own extracted assertion");
            }
            let comparison = compare::exact_numeric(
                &assertion.value,
                value,
                assertion.unit.as_deref(),
                fact.unit.as_deref(),
                assertion.scale,
                fact.scale,
            );
            let mut citations = vec![assertion.citation.clone()];
            citations.extend(super::citations(fact));
            result(check, subject, comparison, citations, None)
        })
        .collect();
    for source in &ctx.snapshot.sources {
        if let Some(document) = source
            .id
            .strip_prefix("claim_extraction:")
            .or_else(|| source.id.strip_prefix("document_import:"))
        {
            if ctx.snapshot.documents.contains(document) {
                if let Some(reason) = &source.error {
                    results.push(not_checked(
                        check,
                        CheckSubject {
                            label: document.into(),
                            document_id: Some(document.into()),
                            ..Default::default()
                        },
                        reason.clone(),
                    ));
                }
            }
        }
    }
    outcome(results)
}
