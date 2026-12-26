//! Graph amounts retain their original dimensions. No currency or scale conversion.
use super::DetectorResult;
use crate::{
    contracts::BlindSpot,
    graph::{PortfolioGraph, RelationshipEdge, RelationshipKind},
    models::exact_value::Value,
};
use rust_decimal::Decimal;
use std::collections::BTreeSet;

pub fn gap(detector: &str, reason: impl Into<String>, entities: Vec<String>) -> BlindSpot {
    BlindSpot {
        detector: detector.into(),
        reason: reason.into(),
        affected_entities: entities,
    }
}

pub fn by_period(
    graph: &PortfolioGraph,
    requested: Option<&str>,
    detector: &str,
    kinds: &[RelationshipKind],
    mut run: impl FnMut(&str) -> DetectorResult,
) -> DetectorResult {
    let mut periods = BTreeSet::new();
    let mut missing = BTreeSet::new();
    for edge in graph.edges.iter().filter(|e| kinds.contains(&e.kind)) {
        match edge.period.as_deref().filter(|p| !p.trim().is_empty()) {
            Some(period) if requested.is_none_or(|p| p == period) => {
                periods.insert(period);
            }
            Some(_) => (),
            None => {
                missing.extend([edge.src.clone(), edge.dst.clone()]);
            }
        }
    }
    let mut result = DetectorResult {
        findings: vec![],
        blind_spots: vec![],
    };
    if !missing.is_empty() {
        result.blind_spots.push(gap(detector,
            "Relationship evidence without a reporting period could not be assigned to this analysis", missing.into_iter().collect()));
    }
    if periods.is_empty() {
        result.blind_spots.push(gap(detector,
            "No cited relationships of the required kind are available for the selected reporting period", vec![]));
    }
    for period in periods {
        let next = run(period);
        result.findings.extend(next.findings);
        result.blind_spots.extend(next.blind_spots);
    }
    result
        .findings
        .sort_by(|a, b| a.fingerprint.cmp(&b.fingerprint));
    result.blind_spots.sort_by(|a, b| {
        a.reason
            .cmp(&b.reason)
            .then(a.affected_entities.cmp(&b.affected_entities))
    });
    result.blind_spots.dedup();
    result
}

pub fn threshold(value: Decimal, share: bool) -> Result<Value, String> {
    if value < Decimal::ZERO || (share && value > Decimal::ONE) {
        return Err(if share {
            "Concentration threshold must be between zero and one"
        } else {
            "Exposure threshold must be nonnegative in the original unit and scale"
        }
        .into());
    }
    Value::parse(&value.to_string())
}

pub fn amounts(edges: &[&RelationshipEdge]) -> Result<Vec<Value>, String> {
    let first = edges
        .first()
        .ok_or("No relationship evidence is available")?;
    let unit = first
        .unit
        .as_deref()
        .filter(|u| u.len() == 3 && u.bytes().all(|b| b.is_ascii_uppercase()))
        .ok_or("Exposure requires an explicit currency unit (three uppercase letters)")?;
    let scale = first
        .scale
        .filter(|s| (-28..=28).contains(s))
        .ok_or("Exposure requires an explicit original scale within -28..28")?;
    let mut relationships = BTreeSet::new();
    let mut ids = BTreeSet::new();
    edges.iter().map(|edge| {
        if let Some(reason) = &edge.unavailable_reason { return Err(format!("{}: {reason}", edge.id)); }
        if edge.unit.as_deref() != Some(unit) || edge.scale != Some(scale) {
            return Err("Original units or scales differ or are missing; review the dimension contradiction before calculating. Graph detectors do not convert units or scales.".into());
        }
        if edge.kind != first.kind || edge.period != first.period || edge.period.as_deref().is_none_or(|p| p.trim().is_empty()) {
            return Err("Relationship kinds or reporting periods are incompatible".into());
        }
        if !relationships.insert((&edge.src, &edge.dst, edge.kind, &edge.period)) || !ids.insert(&edge.id) {
            return Err(format!("Duplicate relationship evidence for {} to {}; an explicit resolution is required before aggregation", edge.src, edge.dst));
        }
        if edge.citation.document_id.is_empty() || edge.citation.backend_record_id.is_empty() {
            return Err(format!("{}: relationship source citation is missing", edge.id));
        }
        let value = Value::parse(edge.value.as_deref().ok_or_else(|| format!("{}: exact numeric value is missing", edge.id))?)
            .map_err(|reason| format!("{}: {reason}", edge.id))?;
        if !value.positive() && !value.zero() {
            return Err(format!("{}: negative exposure requires an explicit netting methodology", edge.id));
        }
        Ok(value)
    }).collect()
}

pub fn total(values: &[Value]) -> Result<Value, String> {
    values
        .iter()
        .try_fold(Value::integer(0), |sum, value| sum.add(*value))
}

pub fn exposure(edges: &[&RelationshipEdge], minimum: Decimal) -> Result<Option<Value>, String> {
    let minimum = threshold(minimum, false)?;
    let sum = total(&amounts(edges)?)?;
    Ok((sum.positive() && !sum.compare(minimum)?.is_lt()).then_some(sum))
}

pub fn concentration(
    edges: &[&RelationshipEdge],
    minimum: Decimal,
) -> Result<Option<(usize, Value, Value, Value)>, String> {
    let minimum = threshold(minimum, true)?;
    let values = amounts(edges)?;
    let sum = total(&values)?;
    if !sum.positive() {
        return Err("Concentration denominator is zero; share was not checked".into());
    }
    let mut largest = 0;
    for index in 1..values.len() {
        if values[index].compare(values[largest])?.is_gt() {
            largest = index;
        }
    }
    let share = values[largest].divide(sum)?;
    Ok((!share.compare(minimum)?.is_lt()).then_some((largest, values[largest], sum, share)))
}

pub fn methodology(algorithm: &str, edges: &[&RelationshipEdge]) -> String {
    let edge = edges[0];
    format!(
        "{algorithm}. Method version {}. Exact bounded rational arithmetic over {} in period {}, original unit {} and scale {}; no unit or scale conversion. Nonterminating results remain fractions. The total covers the cited relationships, not unobserved counterparties.",
        super::VERSION,
        edge.kind.as_str(),
        edge.period.as_deref().unwrap_or_default(),
        edge.unit.as_deref().unwrap_or_default(),
        edge.scale.unwrap_or_default()
    )
}
