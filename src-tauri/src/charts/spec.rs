use crate::contracts::{Citation, ProvenanceClass};
use crate::models::exact_value::Value;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use ts_rs::TS;
#[path = "legacy_plot.rs"]
mod legacy;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct Series {
    pub key: String,
    pub label: String,
    pub provenance: ProvenanceClass,
    pub stack_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
#[ts(export)]
pub enum ChartKind {
    Kpi {
        value_key: String,
    },
    Table,
    Line {
        x_key: String,
    },
    Area {
        x_key: String,
    },
    Bar {
        x_key: String,
    },
    StackedBar {
        x_key: String,
    },
    Pie {
        category_key: String,
        value_key: String,
    },
    Donut {
        category_key: String,
        value_key: String,
    },
    Scatter {
        x_key: String,
    },
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct ChartDraft {
    pub version: u32,
    pub title: String,
    pub columns: Vec<String>,
    pub data: Vec<BTreeMap<String, Option<String>>>,
    pub row_citations: Vec<Vec<Citation>>,
    pub series: Vec<Series>,
    pub kind: ChartKind,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct ChartPlot {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub calculation_version: Option<u32>,
    // Bounded display coordinates, computed in Rust. Exact values remain in data.
    pub rows: Vec<BTreeMap<String, Option<i32>>>,
    pub ticks: Vec<ChartTick>,
    pub domain: [i32; 2],
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct ChartTick {
    pub position: i32,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ChartSpecV1 {
    draft: ChartDraft,
    plot: ChartPlot,
}
impl<'de> Deserialize<'de> for ChartSpecV1 {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Wire {
            draft: ChartDraft,
            plot: ChartPlot,
        }
        let wire = Wire::deserialize(deserializer)?;
        super::validate::validate(&wire.draft).map_err(serde::de::Error::custom)?;
        let plot = match wire.plot.calculation_version {
            None => legacy::plot(&wire.draft),
            Some(2) => plot(&wire.draft),
            _ => Err("Unknown chart calculation version".into()),
        }
        .map_err(serde::de::Error::custom)?;
        let spec = Self {
            draft: wire.draft,
            plot,
        };
        if spec.plot != wire.plot {
            return Err(serde::de::Error::custom(
                "Chart coordinates do not match exact source values",
            ));
        }
        Ok(spec)
    }
}
impl ChartSpecV1 {
    pub fn new(draft: ChartDraft) -> Result<Self, String> {
        super::validate::validate(&draft)?;
        let plot = plot(&draft)?;
        Ok(Self { draft, plot })
    }
    pub fn draft(&self) -> &ChartDraft {
        &self.draft
    }
    pub fn plot(&self) -> &ChartPlot {
        &self.plot
    }
}
pub(crate) fn number(value: &str, provenance: ProvenanceClass) -> Result<Value, String> {
    match provenance {
        ProvenanceClass::Derived => Value::parse_result(value),
        ProvenanceClass::Composed => Err("Composed text cannot supply chart values".into()),
        _ => Value::parse(value),
    }
    .map_err(|reason| format!("Chart numeric cell is not exact: {reason}"))
}

fn plot(draft: &ChartDraft) -> Result<ChartPlot, String> {
    let keys = draft
        .series
        .iter()
        .map(|s| (s.key.clone(), s.provenance))
        .collect::<BTreeMap<_, _>>();
    let values = draft
        .data
        .iter()
        .map(|row| {
            keys.iter()
                .map(|(key, provenance)| {
                    let value = row
                        .get(key)
                        .and_then(|v| v.as_deref())
                        .map(|v| number(v, *provenance))
                        .transpose()?;
                    Ok((key.clone(), value))
                })
                .collect::<Result<BTreeMap<_, _>, String>>()
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut magnitude = values
        .iter()
        .flat_map(|r| r.values().flatten())
        .map(|v| v.abs())
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .max()
        .unwrap_or(Value::integer(1));
    if matches!(draft.kind, ChartKind::StackedBar { .. }) {
        for row in &values {
            let mut totals: BTreeMap<(&str, bool), Value> = BTreeMap::new();
            for series in &draft.series {
                if let Some(value) = row.get(&series.key).copied().flatten() {
                    let key = (
                        series.stack_id.as_deref().expect("validated stack id"),
                        value < Value::integer(0),
                    );
                    let total = totals.entry(key).or_insert(Value::integer(0));
                    *total = total.add(value)?;
                }
            }
            for total in totals.values() {
                magnitude = magnitude.max(total.abs()?);
            }
        }
    }
    if magnitude.zero() {
        magnitude = Value::integer(1);
    }
    let negative = values
        .iter()
        .flat_map(|r| r.values().flatten())
        .any(|v| *v < Value::integer(0));
    let rows = values
        .iter()
        .map(|row| {
            row.iter()
                .map(|(key, value)| {
                    Ok((
                        key.clone(),
                        value.map(|v| coordinate(v, magnitude)).transpose()?,
                    ))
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
                .multiply(Value::integer(position.into()).divide(Value::integer(10000))?)?
                .text();
            Ok(ChartTick { position, label })
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(ChartPlot {
        calculation_version: Some(2),
        rows,
        ticks,
        domain: [if negative { -10000 } else { 0 }, 10000],
    })
}

fn coordinate(value: Value, magnitude: Value) -> Result<i32, String> {
    // Binary search the fixed display grid. Directly dividing a tiny value by
    // a huge magnitude can overflow an exact denominator despite a zero pixel.
    let absolute = value.abs()?;
    let (mut low, mut high) = (0i32, 10000i32);
    while low < high {
        let middle = (low + high + 1) / 2;
        let threshold =
            magnitude.multiply(Value::integer(middle.into()).divide(Value::integer(10000))?)?;
        if absolute < threshold {
            high = middle - 1;
        } else {
            low = middle;
        }
    }
    Ok(if value < Value::integer(0) { -low } else { low })
}
