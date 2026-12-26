//! Verification of historical charts only; new charts use exact arithmetic.
use super::{ChartDraft, ChartKind, ChartPlot, ChartTick};
use rust_decimal::{Decimal, prelude::ToPrimitive};
use std::collections::{BTreeMap, BTreeSet};
fn decimal(value: &str) -> Result<Decimal, String> {
    value
        .replace(",", "")
        .parse()
        .map_err(|_| "Legacy chart numeric cell cannot be parsed".into())
}
pub(super) fn plot(draft: &ChartDraft) -> Result<ChartPlot, String> {
    let mut keys: BTreeSet<String> = draft.series.iter().map(|s| s.key.clone()).collect();
    if let ChartKind::Scatter { x_key } = &draft.kind {
        keys.insert(x_key.clone());
    }
    let values = draft
        .data
        .iter()
        .map(|row| {
            keys.iter()
                .map(|key| {
                    let value = row
                        .get(key)
                        .and_then(|v| v.as_deref())
                        .map(decimal)
                        .transpose()?;
                    Ok((key.clone(), value))
                })
                .collect::<Result<BTreeMap<_, _>, String>>()
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut magnitude = values
        .iter()
        .flat_map(|r| r.values().flatten())
        .map(|d| d.abs())
        .max()
        .unwrap_or(Decimal::ONE)
        .max(Decimal::ONE);
    if matches!(draft.kind, ChartKind::StackedBar { .. }) {
        for row in &values {
            let mut totals: BTreeMap<(&str, bool), Decimal> = BTreeMap::new();
            for series in &draft.series {
                if let Some(value) = row.get(&series.key).copied().flatten() {
                    let key = (
                        series.stack_id.as_deref().expect("validated stack id"),
                        value.is_sign_negative(),
                    );
                    let total = totals.entry(key).or_default();
                    *total = total
                        .checked_add(value)
                        .ok_or("Stacked chart total overflow")?;
                }
            }
            for total in totals.values() {
                magnitude = magnitude.max(total.abs());
            }
        }
    }
    let negative = values
        .iter()
        .flat_map(|r| r.values().flatten())
        .any(|v| *v < Decimal::ZERO);
    let rows = values
        .iter()
        .map(|row| {
            row.iter()
                .map(|(k, v)| {
                    let coordinate = v
                        .map(|v| {
                            v.checked_div(magnitude)
                                .and_then(|v| v.checked_mul(Decimal::from(10000)))
                                .and_then(|v| v.to_i32())
                                .ok_or_else(|| "Chart coordinate overflow".to_string())
                        })
                        .transpose()?;
                    Ok((k.clone(), coordinate))
                })
                .collect::<Result<BTreeMap<_, _>, String>>()
        })
        .collect::<Result<Vec<_>, _>>()?;
    let positions = if negative {
        vec![-10000, -5000, 0, 5000, 10000]
    } else {
        vec![0, 2500, 5000, 7500, 10000]
    };
    let ticks = positions
        .into_iter()
        .map(|position| {
            let label = magnitude
                .checked_mul(
                    Decimal::from(position)
                        .checked_div(Decimal::from(10000))
                        .expect("nonzero"),
                )
                .ok_or_else(|| "Chart axis overflow".to_string())?
                .normalize()
                .to_string();
            Ok(ChartTick { position, label })
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(ChartPlot {
        calculation_version: None,
        rows,
        ticks,
        domain: [if negative { -10000 } else { 0 }, 10000],
    })
}
