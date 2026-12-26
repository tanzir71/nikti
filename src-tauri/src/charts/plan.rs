use super::spec::*;
use crate::{contracts::ProvenanceClass, runtime::terminal::TerminalOutput};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ChartPlan {
    pub chart: Option<ChartSpecV1>,
    pub reason: String,
}

pub fn plan(
    output: &TerminalOutput,
    title: &str,
    suggestion: Option<&ChartKind>,
) -> Result<ChartPlan, String> {
    if output.rows.is_empty() {
        return Ok(ChartPlan {
            chart: None,
            reason: "No observations are available to chart.".into(),
        });
    }
    if output.rows.len() > 1000 || output.columns.len() > 50 {
        return Ok(ChartPlan {
            chart: None,
            reason: "Result exceeds chart limits; the complete evidence table is retained.".into(),
        });
    }
    let numeric: Vec<_> = output
        .columns
        .iter()
        .filter(|key| {
            !matches!(
                key.as_str(),
                "page"
                    | "scale"
                    | "period"
                    | "claim_count"
                    | "age_days"
                    | "max_age_days"
                    | "tolerance"
            ) && !key.ends_with("_id")
                && !key.contains("fingerprint")
                && output
                    .rows
                    .iter()
                    .any(|r| r.get(*key).is_some_and(|v| !v.is_empty()))
                && output.rows.iter().all(|r| {
                    r.get(*key).is_none_or(|v| {
                        v.is_empty() || number(v, output.cell_provenance(r, key)).is_ok()
                    })
                })
        })
        .cloned()
        .collect();
    for (row, citations) in output.rows.iter().zip(&output.row_citations) {
        if citations.is_empty()
            && numeric.iter().any(|k| {
                output.cell_provenance(row, k) == ProvenanceClass::Sourced
                    && row.get(k).is_some_and(|v| !v.is_empty())
            })
        {
            return Err(
                "A sourced numeric observation has no citation; it cannot be charted".into(),
            );
        }
    }
    let series = numeric
        .iter()
        .map(|key| Series {
            key: key.clone(),
            label: output
                .column_units
                .get(key)
                .map(|unit| format!("{} ({unit})", output.column_labels.get(key).unwrap_or(key)))
                .unwrap_or_else(|| output.column_labels.get(key).unwrap_or(key).clone()),
            stack_id: None,
            provenance: if output
                .rows
                .iter()
                .any(|r| output.cell_provenance(r, key) == ProvenanceClass::Composed)
            {
                ProvenanceClass::Composed
            } else if output
                .rows
                .iter()
                .any(|r| output.cell_provenance(r, key) == ProvenanceClass::Derived)
            {
                ProvenanceClass::Derived
            } else if output
                .rows
                .iter()
                .any(|r| output.cell_provenance(r, key) == ProvenanceClass::Analyst)
            {
                ProvenanceClass::Analyst
            } else {
                ProvenanceClass::Sourced
            },
        })
        .collect::<Vec<_>>();
    let dimensions = output
        .columns
        .iter()
        .filter(|key| {
            !numeric.contains(key)
                && output
                    .rows
                    .iter()
                    .filter_map(|r| r.get(*key))
                    .collect::<BTreeSet<_>>()
                    .len()
                    > 1
        })
        .collect::<Vec<_>>();
    let series_units = numeric
        .iter()
        .map(|k| {
            output
                .column_units
                .get(k)
                .map(String::as_str)
                .unwrap_or("unspecified")
        })
        .collect::<BTreeSet<_>>();
    let comparable = !series_units.contains("mixed")
        && series_units.len() <= 1
        && ["unit", "currency", "scale", "basis"].iter().all(|key| {
            output
                .rows
                .iter()
                .map(|r| r.get(*key))
                .collect::<BTreeSet<_>>()
                .len()
                <= 1
        });
    let dimension = dimensions
        .iter()
        .copied()
        .find(|key| {
            output.rows.iter().all(|r| {
                r.get(*key)
                    .is_some_and(|v| super::transform::date(v).is_some())
            })
        })
        .or_else(|| {
            dimensions.iter().copied().find(|key| {
                matches!(
                    key.as_str(),
                    "entity"
                        | "company"
                        | "model"
                        | "metric"
                        | "period"
                        | "region"
                        | "category"
                        | "label"
                )
            })
        });
    let (kind, why) = if numeric.len() == 1 && output.rows.len() == 1 {
        (
            ChartKind::Kpi {
                value_key: numeric[0].clone(),
            },
            "One numeric observation produces a KPI.",
        )
    } else if let Some(key) = dimension.filter(|_| comparable && !numeric.is_empty()) {
        let unique = output
            .rows
            .iter()
            .filter_map(|r| r.get(key))
            .collect::<BTreeSet<_>>()
            .len()
            == output.rows.len();
        if unique
            && output.rows.iter().all(|r| {
                r.get(key)
                    .is_some_and(|v| super::transform::date(v).is_some())
            })
        {
            (
                ChartKind::Line { x_key: key.clone() },
                "Unique dates and compatible numeric series produce a line chart.",
            )
        } else if unique && output.rows.len() <= 20 {
            (
                ChartKind::Bar { x_key: key.clone() },
                "At most twenty unique categories produce a bar chart.",
            )
        } else {
            (
                ChartKind::Table,
                "Repeated dimensions or category count require an evidence table.",
            )
        }
    } else {
        (
            ChartKind::Table,
            "The result has no unambiguous comparable chart dimension; the evidence table is retained.",
        )
    };
    let mut reason = why.to_string();
    if suggestion.is_some_and(|s| std::mem::discriminant(s) != std::mem::discriminant(&kind)) {
        reason.push_str(
            " The suggested chart type was overridden by deterministic shape validation.",
        );
    }
    let mut data: Vec<BTreeMap<String, Option<String>>> = output
        .rows
        .iter()
        .map(|r| {
            output
                .columns
                .iter()
                .map(|key| (key.clone(), r.get(key).filter(|v| !v.is_empty()).cloned()))
                .collect()
        })
        .collect();
    let mut row_citations = output.row_citations.clone();
    if let ChartKind::Line { x_key } = &kind {
        let mut aligned = data.into_iter().zip(row_citations).collect::<Vec<_>>();
        aligned.sort_by_key(|(r, _)| {
            r.get(x_key)
                .and_then(|v| v.as_deref())
                .and_then(super::transform::date)
        });
        (data, row_citations) = aligned.into_iter().unzip();
    }
    let draft = ChartDraft {
        version: 1,
        title: title.chars().take(160).collect(),
        columns: output.columns.clone(),
        data,
        row_citations,
        series,
        kind,
    };
    Ok(ChartPlan {
        chart: Some(ChartSpecV1::new(draft)?),
        reason,
    })
}
