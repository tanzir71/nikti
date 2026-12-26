//! Currency projections are additional, explicitly derived RECON rows.
use crate::{
    checks::snapshot::CheckSnapshot, contracts::Verdict, models::currency_review,
    runtime::terminal::TerminalOutput,
};
use std::collections::BTreeMap;

pub(super) fn append(
    output: &mut TerminalOutput,
    snapshot: &CheckSnapshot,
    model: &str,
    period: Option<&str>,
) {
    let reviews = snapshot
        .currency_reviews
        .iter()
        .filter(|r| {
            r.model_id == model
                && r.currency_comparison.as_ref().is_some_and(|c| {
                    period
                        .is_none_or(|p| p == r.period || p == c.left.period || p == c.right.period)
                })
        })
        .collect::<Vec<_>>();
    if reviews.is_empty() {
        return;
    }
    output.columns.extend(
        [
            "row_kind",
            "comparison_id",
            "comparison_with",
            "verdict",
            "methodology",
            "selected_claim",
            "decision_reason",
            "decision_at",
        ]
        .map(String::from),
    );
    for row in &mut output.rows {
        for field in &output.columns {
            row.entry(field.clone()).or_default();
        }
        row.insert("row_kind".into(), "original".into());
    }
    for review in reviews {
        let Some(comparison) = &review.currency_comparison else {
            continue;
        };
        let p = comparison.projection.as_ref();
        let verdict = p.map(|p| p.verdict).unwrap_or(Verdict::NotChecked);
        for (claim, other, value) in [
            (
                &comparison.left,
                &comparison.right,
                p.map(|p| p.left_eur.as_str()),
            ),
            (
                &comparison.right,
                &comparison.left,
                p.map(|p| p.right_eur.as_str()),
            ),
        ] {
            let mut row: BTreeMap<String, String> = output
                .columns
                .iter()
                .map(|c| (c.clone(), String::new()))
                .collect();
            row.extend(
                [
                    ("row_kind", "currency_projection".into()),
                    ("claim_id", claim.id.clone()),
                    ("entity", claim.entity_id.clone()),
                    ("model", claim.model_id.clone()),
                    ("period", claim.period.clone()),
                    ("basis", super::tag(&claim.basis)),
                    ("currency", "EUR".into()),
                    (
                        "source",
                        format!("{} + ECB reference rates", claim.source_id),
                    ),
                    ("authority", "derived".into()),
                    ("value", value.unwrap_or_default().into()),
                    ("unit", "EUR".into()),
                    ("scale", "0".into()),
                    ("as_of", claim.record_as_of.to_rfc3339()),
                    ("resolution", super::tag(&review.status)),
                    ("spread", review.spread.clone().unwrap_or_default()),
                    ("decision", review.decided_by.clone().unwrap_or_default()),
                    ("provenance", "derived".into()),
                    ("comparison_id", review.id.clone()),
                    ("comparison_with", other.id.clone()),
                    ("verdict", super::tag(&verdict)),
                    (
                        "methodology",
                        p.map(|p| p.methodology.clone())
                            .unwrap_or_else(|| review.reason.clone()),
                    ),
                    (
                        "selected_claim",
                        review.resolved_claim_id.clone().unwrap_or_default(),
                    ),
                    (
                        "decision_reason",
                        review.decision_reason.clone().unwrap_or_default(),
                    ),
                    (
                        "decision_at",
                        review
                            .decided_at
                            .map(|t| t.to_rfc3339())
                            .unwrap_or_default(),
                    ),
                ]
                .map(|(k, v)| (k.into(), v)),
            );
            output.rows.push(row);
            output
                .row_citations
                .push(p.map(|p| p.citations.clone()).unwrap_or_else(|| {
                    vec![
                        comparison.left.citation.clone(),
                        comparison.right.citation.clone(),
                    ]
                }));
        }
        if currency_review::is_blocking(review) {
            output.export_block_reason=Some("Currency reconciliation is unresolved. Review the original claims and complete ECB evidence, select a source and record a reason, then refresh this result before exporting.".into());
        }
    }
}
