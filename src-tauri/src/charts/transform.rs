//! Closed exact transforms. Source decimals stay unchanged; nonterminating
//! derived values remain fractions. Empty cells represent null, never zero.
use crate::{
    contracts::{Citation, ProvenanceClass},
    models::exact_value::Value,
    runtime::terminal::{TerminalError, TerminalOutput},
};
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum AggregateOp {
    Sum,
    Avg,
    Min,
    Max,
    Count,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct Aggregate {
    pub field: String,
    pub op: AggregateOp,
    pub as_field: String,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DateUnit {
    Day,
    Week,
    Month,
    Quarter,
    Year,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DerivedOp {
    PercentOfTotal,
    PercentChange,
}

fn error(message: impl Into<String>) -> TerminalError {
    TerminalError::Execution(message.into())
}
pub fn identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        && !matches!(
            value,
            "__proto__" | "prototype" | "constructor" | "provenance"
        )
}
fn require(output: &TerminalOutput, field: &str) -> Result<(), TerminalError> {
    if output.columns.iter().any(|c| c == field) {
        Ok(())
    } else {
        Err(error(format!("Unknown transform column: {field}")))
    }
}
fn alias(output: &TerminalOutput, name: &str) -> Result<(), TerminalError> {
    if !identifier(name) || output.columns.iter().any(|c| c == name) {
        return Err(error(format!("Invalid or duplicate output alias: {name}")));
    }
    if output.columns.len() >= 50 {
        return Err(error("Transform output cannot exceed 50 columns"));
    }
    Ok(())
}
fn values(output: &TerminalOutput, field: &str) -> Result<Vec<Option<Value>>, TerminalError> {
    require(output, field)?;
    output
        .rows
        .iter()
        .map(|r| match r.get(field).filter(|s| !s.is_empty()) {
            None => Ok(None),
            Some(value) => match output.cell_provenance(r, field) {
                ProvenanceClass::Derived => Value::parse_result(value),
                ProvenanceClass::Composed => Err("Composed text cannot supply a number".into()),
                _ => Value::parse(value),
            }
            .map(Some)
            .map_err(|reason| {
                error(format!(
                    "Column {field} must contain exact numeric values or empty cells: {reason}"
                ))
            }),
        })
        .collect()
}
fn sum(values: impl IntoIterator<Item = Value>) -> Result<Value, TerminalError> {
    values
        .into_iter()
        .try_fold(Value::integer(0), |a, b| a.add(b).map_err(error))
}
pub fn citations(rows: &[Vec<Citation>]) -> Vec<Citation> {
    let mut seen = BTreeSet::new();
    let mut result = Vec::new();
    for citation in rows.iter().flatten() {
        if seen.insert(serde_json::to_string(citation).expect("citation serializes")) {
            result.push(citation.clone());
        }
    }
    result
}
fn compatible(output: &TerminalOutput, indices: &[usize]) -> Result<(), TerminalError> {
    for dimension in ["currency", "unit", "scale", "basis"] {
        let distinct: BTreeSet<_> = indices
            .iter()
            .map(|i| output.rows[*i].get(dimension))
            .collect();
        if distinct.len() > 1 {
            return Err(error(format!(
                "Cannot aggregate incompatible {dimension} values; group by that dimension first"
            )));
        }
    }
    Ok(())
}
fn derived(output: &mut TerminalOutput) {
    if !output.columns.iter().any(|c| c == "provenance") {
        output.columns.push("provenance".into());
    }
    for row in &mut output.rows {
        row.insert("provenance".into(), "derived".into());
    }
}

pub fn group(
    output: &mut TerminalOutput,
    by: &[String],
    aggregates: &[Aggregate],
) -> Result<(), TerminalError> {
    if aggregates.is_empty() || by.len() + aggregates.len() + 1 > 50 {
        return Err(error(
            "Group requires aggregates and at most 50 output columns",
        ));
    }
    let mut names = BTreeSet::new();
    for field in by {
        require(output, field)?;
        if !names.insert(field.clone()) {
            return Err(error("Duplicate grouping field"));
        }
    }
    let mut numeric = BTreeMap::new();
    let units = aggregates
        .iter()
        .filter_map(|a| {
            if a.op == AggregateOp::Count {
                Some((a.as_field.clone(), "count".into()))
            } else {
                output
                    .column_units
                    .get(&a.field)
                    .map(|unit| (a.as_field.clone(), unit.clone()))
            }
        })
        .collect();
    for a in aggregates {
        require(output, &a.field)?;
        if !identifier(&a.as_field) || !names.insert(a.as_field.clone()) {
            return Err(error("Invalid or duplicate aggregate alias"));
        }
        if a.op != AggregateOp::Count {
            numeric.insert(a.field.clone(), values(output, &a.field)?);
        }
    }
    // Preserve first-seen ordering, as in the reference transform contract.
    let mut index: BTreeMap<Vec<String>, usize> = BTreeMap::new();
    let mut groups: Vec<(Vec<String>, Vec<usize>)> = Vec::new();
    for (i, row) in output.rows.iter().enumerate() {
        let keys = by
            .iter()
            .map(|k| row.get(k).cloned().unwrap_or_default())
            .collect::<Vec<_>>();
        let next = groups.len();
        let entry = *index.entry(keys.clone()).or_insert(next);
        if entry == next {
            groups.push((keys, vec![]));
        }
        groups[entry].1.push(i);
    }
    let mut rows = Vec::new();
    let mut sources = Vec::new();
    for (keys, indices) in groups {
        if aggregates.iter().any(|a| a.op != AggregateOp::Count) {
            compatible(output, &indices)?;
        }
        let mut row: BTreeMap<_, _> = by.iter().cloned().zip(keys).collect();
        for dimension in ["currency", "unit", "scale", "basis"] {
            if let Some(value) = indices.first().and_then(|i| output.rows[*i].get(dimension)) {
                row.entry(dimension.into()).or_insert_with(|| value.clone());
            }
        }
        for a in aggregates {
            let value = if a.op == AggregateOp::Count {
                Some(Value::integer(
                    indices
                        .iter()
                        .filter(|i| {
                            output.rows[**i]
                                .get(&a.field)
                                .is_some_and(|v| !v.is_empty())
                        })
                        .count() as i128,
                ))
            } else {
                let v: Vec<_> = indices
                    .iter()
                    .filter_map(|i| numeric[&a.field][*i])
                    .collect();
                if v.len() != indices.len() {
                    None
                } else {
                    match a.op {
                        AggregateOp::Sum => Some(sum(v)?),
                        AggregateOp::Avg => Some(
                            sum(v.iter().copied())?
                                .divide(Value::integer(v.len() as i128))
                                .map_err(error)?,
                        ),
                        AggregateOp::Min => v.into_iter().min(),
                        AggregateOp::Max => v.into_iter().max(),
                        AggregateOp::Count => unreachable!(),
                    }
                }
            };
            if value.is_none() {
                output.reason=Some("Some calculations are undefined because an input is missing or a denominator is zero. Empty calculated cells are not zero.".into());
            }
            row.insert(
                a.as_field.clone(),
                value.map(Value::text).unwrap_or_default(),
            );
        }
        sources.push(citations(
            &indices
                .iter()
                .map(|i| output.row_citations[*i].clone())
                .collect::<Vec<_>>(),
        ));
        rows.push(row);
    }
    output.column_labels.retain(|key, _| by.contains(key));
    output.column_units = units;
    let group_provenance = by
        .iter()
        .filter_map(|key| {
            output
                .column_provenance
                .get(key)
                .map(|provenance| (key.clone(), *provenance))
        })
        .collect::<Vec<_>>();
    output.column_provenance = aggregates
        .iter()
        .map(|a| (a.as_field.clone(), ProvenanceClass::Derived))
        .chain(group_provenance)
        .collect();
    output.rows = rows;
    output.row_citations = sources;
    output.columns = by
        .iter()
        .cloned()
        .chain(aggregates.iter().map(|a| a.as_field.clone()))
        .collect();
    derived(output);
    Ok(())
}

pub fn date(value: &str) -> Option<NaiveDate> {
    if value.len() == 10 {
        NaiveDate::parse_from_str(value, "%Y-%m-%d").ok()
    } else {
        DateTime::parse_from_rfc3339(value)
            .ok()
            .map(|d| d.with_timezone(&Utc).date_naive())
    }
}
pub fn bucket(
    output: &mut TerminalOutput,
    field: &str,
    unit: DateUnit,
    as_field: &str,
) -> Result<(), TerminalError> {
    require(output, field)?;
    alias(output, as_field)?;
    let bucketed = output
        .rows
        .iter()
        .map(|row| {
            let value = row.get(field).map(String::as_str).unwrap_or_default();
            if value.is_empty() {
                return Ok(String::new());
            }
            let d = date(value).ok_or_else(|| {
                error(format!(
                    "Column {field} must contain ISO dates or timestamps with an explicit timezone"
                ))
            })?;
            let d = match unit {
                DateUnit::Day => Some(d),
                DateUnit::Week => d.checked_sub_signed(chrono::Duration::days(
                    d.weekday().num_days_from_monday().into(),
                )),
                DateUnit::Month => d.with_day(1),
                DateUnit::Quarter => {
                    NaiveDate::from_ymd_opt(d.year(), ((d.month() - 1) / 3) * 3 + 1, 1)
                }
                DateUnit::Year => NaiveDate::from_ymd_opt(d.year(), 1, 1),
            }
            .ok_or_else(|| error("Date bucket overflow"))?;
            Ok(d.to_string())
        })
        .collect::<Result<Vec<_>, TerminalError>>()?;
    for (row, value) in output.rows.iter_mut().zip(bucketed) {
        row.insert(as_field.into(), value);
    }
    output.columns.push(as_field.into());
    output
        .column_provenance
        .insert(as_field.into(), ProvenanceClass::Derived);
    Ok(())
}
pub fn derive(
    output: &mut TerminalOutput,
    field: &str,
    op: DerivedOp,
    as_field: &str,
) -> Result<(), TerminalError> {
    alias(output, as_field)?;
    let values = values(output, field)?;
    compatible(output, &(0..output.rows.len()).collect::<Vec<_>>())?;
    let total = if op == DerivedOp::PercentOfTotal && values.iter().all(Option::is_some) {
        Some(sum(values.iter().flatten().copied())?)
    } else {
        None
    };
    let source_rows = output.row_citations.clone();
    let all = citations(&source_rows);
    for (i, row) in output.rows.iter_mut().enumerate() {
        let numerator = match op {
            DerivedOp::PercentOfTotal => values[i],
            DerivedOp::PercentChange => values[i]
                .zip(i.checked_sub(1).and_then(|j| values[j]))
                .map(|(a, b)| a.subtract(b).map_err(error))
                .transpose()?,
        };
        let denominator = match op {
            DerivedOp::PercentOfTotal => total,
            DerivedOp::PercentChange => i.checked_sub(1).and_then(|j| values[j]),
        };
        let value = match numerator.zip(denominator).filter(|(_, d)| !d.zero()) {
            Some((n, d)) => {
                let n = if d.positive() {
                    n
                } else {
                    n.multiply(Value::integer(-1)).map_err(error)?
                };
                Some(
                    n.divide(d.abs().map_err(error)?)
                        .and_then(|v| v.multiply(Value::integer(100)))
                        .map_err(error)?,
                )
            }
            None => None,
        };
        if value.is_none() {
            output.reason=Some("Some calculations are undefined because an input is missing or a denominator is zero. Empty calculated cells are not zero.".into());
        }
        row.insert(as_field.into(), value.map(Value::text).unwrap_or_default());
        output.row_citations[i] = match op {
            DerivedOp::PercentOfTotal => all.clone(),
            DerivedOp::PercentChange => citations(&source_rows[i.saturating_sub(1)..=i]),
        };
    }
    output.columns.push(as_field.into());
    output.column_units.insert(as_field.into(), "%".into());
    output
        .column_provenance
        .insert(as_field.into(), ProvenanceClass::Derived);
    Ok(())
}
