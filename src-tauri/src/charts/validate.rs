use super::spec::{ChartDraft, ChartKind, number};
use crate::contracts::ProvenanceClass;
use std::collections::BTreeSet;

pub fn validate(d: &ChartDraft) -> Result<(), String> {
    if d.version != 1 || d.title.trim().is_empty() || d.title.len() > 160 {
        return Err("Chart version or title is invalid".into());
    }
    if d.data.is_empty()
        || d.data.len() > 1000
        || d.columns.is_empty()
        || d.columns.len() > 50
        || d.series.len() > 50
    {
        return Err("Chart requires 1–1000 rows, 1–50 columns, and at most 50 series".into());
    }
    let columns: BTreeSet<_> = d.columns.iter().collect();
    if columns.len() != d.columns.len()
        || d.columns.iter().any(|k| {
            k.is_empty()
                || k.len() > 64
                || matches!(k.as_str(), "__proto__" | "constructor" | "prototype")
        })
    {
        return Err("Chart columns must be unique safe keys".into());
    }
    if d.data
        .iter()
        .any(|r| r.keys().any(|k| !columns.contains(k)))
    {
        return Err("Chart data contains an undeclared column".into());
    }
    if d.row_citations.len() != d.data.len() {
        return Err("Chart citations must align with every data row".into());
    }
    let key = |k: &String| -> Result<(), String> {
        if columns.contains(k) {
            Ok(())
        } else {
            Err(format!("Unknown chart key: {k}"))
        }
    };
    let numeric = |k: &String| -> Result<(), String> {
        key(k)?;
        let mut nonnull = false;
        for row in &d.data {
            if let Some(v) = row.get(k).and_then(|v| v.as_deref()) {
                number(
                    v,
                    d.series
                        .iter()
                        .find(|s| s.key == *k)
                        .map(|s| s.provenance)
                        .unwrap_or(ProvenanceClass::Sourced),
                )?;
                nonnull = true;
            }
        }
        if nonnull {
            Ok(())
        } else {
            Err(format!("Chart series {k} has no numeric observations"))
        }
    };
    let mut series_keys = BTreeSet::new();
    for s in &d.series {
        numeric(&s.key)?;
        if !series_keys.insert(&s.key)
            || s.label.is_empty()
            || s.label.len() > 120
            || s.provenance == ProvenanceClass::Composed
        {
            return Err("Invalid, duplicate, or model-composed chart series".into());
        }
        for (row, citations) in d.data.iter().zip(&d.row_citations) {
            if s.provenance == ProvenanceClass::Sourced
                && row.get(&s.key).and_then(|v| v.as_ref()).is_some()
                && citations.is_empty()
            {
                return Err(format!(
                    "Sourced chart series {} has an uncited observation",
                    s.key
                ));
            }
        }
    }
    let value = |k: &String| -> Result<(), String> {
        numeric(k)?;
        if series_keys.contains(k) {
            Ok(())
        } else {
            Err(format!(
                "Chart value {k} requires explicit series provenance"
            ))
        }
    };
    match &d.kind {
        ChartKind::Table => {}
        ChartKind::Kpi { value_key } => {
            value(value_key)?;
            if d.data.len() != 1 || d.series.len() != 1 {
                return Err("KPI requires one observation and one series".into());
            }
        }
        ChartKind::Line { x_key }
        | ChartKind::Area { x_key }
        | ChartKind::Bar { x_key }
        | ChartKind::StackedBar { x_key } => {
            key(x_key)?;
            if d.series.is_empty() {
                return Err("Cartesian chart requires series".into());
            }
            if matches!(d.kind, ChartKind::StackedBar { .. })
                && d.series
                    .iter()
                    .any(|s| s.stack_id.as_ref().is_none_or(|id| id.trim().is_empty()))
            {
                return Err("Every stacked series needs a stack id".into());
            }
        }
        ChartKind::Pie {
            category_key,
            value_key,
        }
        | ChartKind::Donut {
            category_key,
            value_key,
        } => {
            key(category_key)?;
            value(value_key)?;
            if d.series.len() != 1 {
                return Err("Pie and donut charts require exactly one series".into());
            }
            for row in &d.data {
                if row
                    .get(value_key)
                    .and_then(|v| v.as_deref())
                    .is_some_and(|v| {
                        number(v, d.series[0].provenance)
                            .is_ok_and(|value| !value.positive() && !value.zero())
                    })
                {
                    return Err("Pie values cannot be negative".into());
                }
            }
        }
        ChartKind::Scatter { x_key } => {
            value(x_key)?;
            if d.series.len() < 2 {
                return Err("Scatter requires cited X and Y series".into());
            }
        }
    }
    Ok(())
}
