use super::detectors::DetectorResult;
use crate::{
    contracts::{
        Basis, BlindSpot, Citation, EvidenceRow, EvidenceTable, EvidenceValue, Finding,
        FindingLifecycle, ProvenanceClass, Severity, Verdict,
    },
    models::exact_value::Value,
};
use chrono::Utc;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use uuid::Uuid;
#[path = "financial_inputs.rs"]
mod inputs;
use inputs::{Dimension, Pair, Period};

/// Bumped when financial pairing or arithmetic semantics change.
pub const VERSION: u32 = 2;
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FinancialMetric {
    Revenue,
    Receivables,
    OperatingCashFlow,
    NetIncome,
}
impl FinancialMetric {
    pub fn model_id(self) -> &'static str {
        match self {
            Self::Revenue => "income_statement.revenue",
            Self::Receivables => "balance_sheet.receivables",
            Self::OperatingCashFlow => "cash_flow.operating_cash_flow",
            Self::NetIncome => "income_statement.net_income",
        }
    }
    pub fn from_model_id(id: &str) -> Option<Self> {
        [
            Self::Revenue,
            Self::Receivables,
            Self::OperatingCashFlow,
            Self::NetIncome,
        ]
        .into_iter()
        .find(|m| m.model_id() == id)
    }
    fn label(self) -> &'static str {
        match self {
            Self::Revenue => "Revenue",
            Self::Receivables => "Receivables",
            Self::OperatingCashFlow => "Operating cash flow",
            Self::NetIncome => "Net income",
        }
    }
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FinancialFact {
    pub id: String,
    pub entity_id: String,
    pub metric: FinancialMetric,
    pub period: String,
    // Retained to deserialize older frozen runs; pairing uses explicit periods.
    pub period_ordinal: i64,
    pub value: String,
    pub unit: Option<String>,
    pub scale: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub currency: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub basis: Option<Basis>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub period_start: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub period_end: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub segment: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unavailable_reason: Option<String>,
    pub provenance: ProvenanceClass,
    pub citation: Citation,
}
#[derive(Debug, Clone)]
pub struct EarningsQualityParams {
    pub minimum_consecutive_periods: usize,
    pub minimum_divergence_ratio: Decimal,
}
pub struct EarningsQualityDetector;
impl EarningsQualityDetector {
    pub const ID: &'static str = "earnings_quality";
    pub fn run(&self, facts: &[FinancialFact], params: &EarningsQualityParams) -> DetectorResult {
        if params.minimum_consecutive_periods == 0
            || params.minimum_divergence_ratio < Decimal::ZERO
        {
            return invalid(
                Self::ID,
                "A positive period count and nonnegative divergence threshold are required",
            );
        }
        let threshold = Value::parse(&params.minimum_divergence_ratio.to_string())
            .expect("Decimal parameters are exact");
        let (groups, mut blind_spots) = inputs::pairs(
            facts,
            FinancialMetric::OperatingCashFlow,
            FinancialMetric::NetIncome,
            Self::ID,
        );
        let mut findings = Vec::new();
        for group in groups {
            let d = &group.dimension;
            sequence_gaps(Self::ID, d, &group.pairs, &mut blind_spots);
            if group.pairs.len() < params.minimum_consecutive_periods {
                blind_spots.push(inputs::gap(
                    Self::ID,
                    &d.entity,
                    format!(
                        "{} / {:?}: at least {} paired periods are required; {} available",
                        d.currency,
                        d.basis,
                        params.minimum_consecutive_periods,
                        group.pairs.len()
                    ),
                ));
                continue;
            }
            let mut runs: Vec<Vec<(Pair<'_>, Value)>> = Vec::new();
            for pair in group.pairs {
                let measured: Result<(Value, bool), String> = (|| {
                    inputs::compatible_scales(&[pair.left, pair.right])?;
                    let cash = inputs::amount(pair.left)?;
                    let income = inputs::amount(pair.right)?;
                    if income.zero() {
                        return Err("Divergence cannot be calculated from zero net income".into());
                    }
                    let ratio = cash.subtract(income)?.abs()?.divide(income.abs()?)?;
                    Ok((ratio, ratio.compare(threshold)? != std::cmp::Ordering::Less))
                })();
                match measured {
                    Ok((ratio, true)) => {
                        let consecutive = runs
                            .last()
                            .and_then(|r| r.last())
                            .is_some_and(|(prior, _)| prior.period.consecutive(&pair.period));
                        if consecutive {
                            runs.last_mut().expect("existing run").push((pair, ratio));
                        } else {
                            runs.push(vec![(pair, ratio)]);
                        }
                    }
                    Ok((_, false)) => {}
                    Err(reason) => blind_spots.push(inputs::gap(
                        Self::ID,
                        &d.entity,
                        format!(
                            "{} / {:?} / {}: {reason}",
                            d.currency, d.basis, pair.right.period
                        ),
                    )),
                }
            }
            for run in runs
                .into_iter()
                .filter(|r| r.len() >= params.minimum_consecutive_periods)
            {
                let maximum = run.iter().try_fold(Value::integer(0), |m, (_, v)| {
                    Ok::<_, String>(if v.compare(m)? == std::cmp::Ordering::Greater {
                        *v
                    } else {
                        m
                    })
                });
                let maximum = match maximum {
                    Ok(v) => v,
                    Err(e) => {
                        blind_spots.push(inputs::gap(Self::ID, &d.entity, e));
                        continue;
                    }
                };
                let periods = run.iter().map(|(p, _)| &p.period).collect::<Vec<_>>();
                let fingerprint = financial_fingerprint(Self::ID, d, &periods);
                findings.push(Finding {
                    id:finding_uuid(&fingerprint),fingerprint,detector:Self::ID.into(),severity:Severity::Medium,lifecycle:FindingLifecycle::New,verdict:Verdict::Confirmed,
                    headline:"Operating cash flow diverges from net income across consecutive periods".into(),
                    rule:format!("Absolute operating-cash-flow minus net-income divergence, divided by absolute net income, meets threshold {} across {} consecutive periods in {} / {:?}. Original scales must match in each calculation; detector version {VERSION}.",params.minimum_divergence_ratio,params.minimum_consecutive_periods,d.currency,d.basis),
                    entities:vec![d.entity.clone()],evidence:earnings_evidence(&run),metrics:BTreeMap::from([("period_count".into(),run.len().to_string()),("maximum_divergence_ratio".into(),maximum.text())]),interpretation:None,
                    why_benign:vec!["Working-capital timing can cause a temporary cash-flow divergence.".into(),"A disclosed non-cash charge can reduce net income without the same cash effect.".into()],weakest_link_confidence:1.0,
                });
            }
        }
        finish(findings, blind_spots)
    }
}
#[derive(Debug, Clone)]
pub struct ReceivablesVsRevenueParams {
    pub minimum_growth_gap: Decimal,
}
pub struct ReceivablesVsRevenueDetector;
impl ReceivablesVsRevenueDetector {
    pub const ID: &'static str = "receivables_vs_revenue";
    pub fn run(
        &self,
        facts: &[FinancialFact],
        params: &ReceivablesVsRevenueParams,
    ) -> DetectorResult {
        if params.minimum_growth_gap < Decimal::ZERO {
            return invalid(Self::ID, "A nonnegative growth-gap threshold is required");
        }
        let threshold = Value::parse(&params.minimum_growth_gap.to_string())
            .expect("Decimal parameters are exact");
        let (groups, mut blind_spots) = inputs::pairs(
            facts,
            FinancialMetric::Receivables,
            FinancialMetric::Revenue,
            Self::ID,
        );
        let mut findings = Vec::new();
        for group in groups {
            let d = &group.dimension;
            sequence_gaps(Self::ID, d, &group.pairs, &mut blind_spots);
            if group.pairs.len() < 2 {
                blind_spots.push(inputs::gap(Self::ID,&d.entity,format!("{} / {:?}: at least two periods with both receivables and revenue are required",d.currency,d.basis)));
                continue;
            }
            for pair in group.pairs.windows(2) {
                let (prior, current) = (&pair[0], &pair[1]);
                if !prior.period.consecutive(&current.period) {
                    continue;
                }
                let measured: Result<(Value, Value, Value, bool), String> = (|| {
                    inputs::compatible_scales(&[
                        prior.left,
                        current.left,
                        prior.right,
                        current.right,
                    ])?;
                    let p = inputs::amount(prior.left)?;
                    let c = inputs::amount(current.left)?;
                    let pr = inputs::amount(prior.right)?;
                    let cr = inputs::amount(current.right)?;
                    if p.zero() || pr.zero() {
                        return Err("Growth cannot be calculated from a zero baseline".into());
                    }
                    let receivables = c.subtract(p)?.divide(p.abs()?)?;
                    let revenue = cr.subtract(pr)?.divide(pr.abs()?)?;
                    let gap = receivables.subtract(revenue)?;
                    Ok((
                        receivables,
                        revenue,
                        gap,
                        gap.positive() && gap.compare(threshold)? != std::cmp::Ordering::Less,
                    ))
                })();
                let (receivables, revenue, gap) = match measured {
                    Ok((a, b, c, true)) => (a, b, c),
                    Ok((_, _, _, false)) => continue,
                    Err(reason) => {
                        blind_spots.push(inputs::gap(
                            Self::ID,
                            &d.entity,
                            format!(
                                "{} / {:?} / {} through {}: {reason}",
                                d.currency, d.basis, prior.right.period, current.right.period
                            ),
                        ));
                        continue;
                    }
                };
                let fingerprint =
                    financial_fingerprint(Self::ID, d, &[&prior.period, &current.period]);
                findings.push(Finding {
                    id:finding_uuid(&fingerprint),fingerprint,detector:Self::ID.into(),severity:Severity::Medium,lifecycle:FindingLifecycle::New,verdict:Verdict::Confirmed,
                    headline:"Receivables grew faster than revenue across consecutive periods".into(),
                    rule:format!("Receivables growth minus revenue growth meets threshold {} across consecutive periods in {} / {:?}. Original scales must match in each calculation; detector version {VERSION}.",params.minimum_growth_gap,d.currency,d.basis),
                    entities:vec![d.entity.clone()],evidence:growth_evidence(prior,current),metrics:BTreeMap::from([("receivables_growth".into(),receivables.text()),("revenue_growth".into(),revenue.text()),("growth_gap".into(),gap.text())]),interpretation:None,
                    why_benign:vec!["Customer payment timing or a change in payment terms may explain the difference.".into(),"A period-end billing concentration may reverse after the reporting date.".into()],weakest_link_confidence:1.0,
                });
            }
        }
        finish(findings, blind_spots)
    }
}
fn sequence_gaps(detector: &str, d: &Dimension, pairs: &[Pair<'_>], gaps: &mut Vec<BlindSpot>) {
    for pair in pairs.windows(2) {
        if !pair[0].period.consecutive(&pair[1].period) {
            gaps.push(inputs::gap(
                detector,
                &d.entity,
                format!(
                    "{} / {:?}: period sequence is not consecutive between {} and {}",
                    d.currency, d.basis, pair[0].right.period, pair[1].right.period
                ),
            ));
        }
    }
}
fn invalid(detector: &str, reason: &str) -> DetectorResult {
    DetectorResult {
        findings: vec![],
        blind_spots: vec![BlindSpot {
            detector: detector.into(),
            reason: reason.into(),
            affected_entities: vec![],
        }],
    }
}
fn finish(mut findings: Vec<Finding>, mut blind_spots: Vec<BlindSpot>) -> DetectorResult {
    findings.sort_by(|a, b| a.fingerprint.cmp(&b.fingerprint));
    blind_spots.sort_by(|a, b| {
        a.affected_entities
            .cmp(&b.affected_entities)
            .then_with(|| a.reason.cmp(&b.reason))
    });
    blind_spots.dedup();
    DetectorResult {
        findings,
        blind_spots,
    }
}
fn row(pair: &Pair<'_>) -> EvidenceRow {
    let left = pair.left;
    let right = pair.right;
    EvidenceRow {
        id: format!("{}:{}", left.id, right.id),
        citation: right.citation.clone(),
        cells: BTreeMap::from([
            ("Period".into(), sourced(&right.period, right)),
            ("Left source period".into(), sourced(&left.period, left)),
            (left.metric.label().into(), sourced(&left.value, left)),
            (right.metric.label().into(), sourced(&right.value, right)),
            (
                "Segment".into(),
                sourced(right.segment.as_deref().unwrap_or("not applicable"), right),
            ),
            (
                "Currency".into(),
                sourced(right.currency.as_deref().unwrap_or("unspecified"), right),
            ),
            (
                "Basis".into(),
                sourced(
                    &format!("{:?}", right.basis.expect("validated basis")),
                    right,
                ),
            ),
            (
                format!("{} scale", left.metric.label()),
                sourced(&left.scale.expect("validated scale").to_string(), left),
            ),
            (
                format!("{} scale", right.metric.label()),
                sourced(&right.scale.expect("validated scale").to_string(), right),
            ),
        ]),
    }
}
fn earnings_evidence(run: &[(Pair<'_>, Value)]) -> EvidenceTable {
    let rows = run
        .iter()
        .map(|(p, ratio)| {
            let mut row = row(p);
            row.cells.insert(
                "Divergence ratio".into(),
                EvidenceValue {
                    value: ratio.text(),
                    provenance: ProvenanceClass::Derived,
                    citation: p.left.citation.clone(),
                },
            );
            row
        })
        .collect();
    evidence_table(
        rows,
        "Exact bounded rational divergence over paired cited financial facts. Original scales must match; the common scale cancels in each ratio. Scale differences remain reviewable contradictions, never conversions. Nonterminating ratios retain exact fractions. Reporting periods match by explicit intervals or stated fiscal labels; currencies, bases and cadences remain separate.",
    )
}
fn growth_evidence(prior: &Pair<'_>, current: &Pair<'_>) -> EvidenceTable {
    evidence_table(
        vec![row(prior), row(current)],
        "Exact bounded rational growth over consecutive paired cited financial facts. Original scales must match; the common scale cancels in each ratio. Scale differences remain reviewable contradictions, never conversions. Nonterminating ratios retain exact fractions. Receivables closing dates match the revenue interval end; explicit intervals must be contiguous with the same cadence. Fiscal labels compare within their own annual or quarterly cadence.",
    )
}
fn sourced(value: &str, fact: &FinancialFact) -> EvidenceValue {
    EvidenceValue {
        value: value.into(),
        provenance: fact.provenance,
        citation: fact.citation.clone(),
    }
}
fn evidence_table(rows: Vec<EvidenceRow>, methodology: &str) -> EvidenceTable {
    let first = rows
        .first()
        .cloned()
        .expect("financial findings contain rows");
    let as_of = rows
        .iter()
        .flat_map(|r| r.cells.values().map(|c| c.citation.record_as_of))
        .max()
        .unwrap_or_else(Utc::now);
    EvidenceTable {
        columns: first.cells.keys().cloned().collect(),
        first,
        rest: rows.into_iter().skip(1).collect(),
        methodology: methodology.into(),
        as_of,
    }
}
fn financial_fingerprint(detector: &str, d: &Dimension, periods: &[&Period]) -> String {
    let source = serde_json::to_vec(&(
        detector,
        VERSION,
        &d.entity,
        &d.currency,
        d.basis,
        &d.segment,
        periods,
    ))
    .expect("financial key serializes");
    format!("sha256:{}", hex::encode(Sha256::digest(source)))
}
fn finding_uuid(fingerprint: &str) -> Uuid {
    Uuid::new_v5(&Uuid::NAMESPACE_URL, fingerprint.as_bytes())
}
#[cfg(test)]
#[path = "financial_detector_tests.rs"]
mod tests;
