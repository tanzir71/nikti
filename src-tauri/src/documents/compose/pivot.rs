use std::{collections::BTreeMap, str::FromStr};

use rust_decimal::Decimal;

use crate::contracts::EvidenceCard;

use super::{
    super::contracts::{DocColumn, DocColumnKind, DocRow, DocTable, GapEntry, Run},
    cite::CitationRegistry,
};

pub struct PivotResult {
    pub tables: Vec<DocTable>,
    pub gaps: Vec<GapEntry>,
}

pub fn build(cards: &[EvidenceCard], citations: &mut CitationRegistry) -> PivotResult {
    let series = cards
        .iter()
        .filter_map(|card| card.series_key.as_ref().map(|key| (card, key)))
        .collect::<Vec<_>>();
    if series.is_empty() {
        return PivotResult {
            tables: Vec::new(),
            gaps: Vec::new(),
        };
    }
    let mut metric_order = Vec::new();
    let mut periods = BTreeMap::<i64, String>::new();
    let mut values = BTreeMap::<(String, i64), &EvidenceCard>::new();
    let mut units = BTreeMap::<String, Option<String>>::new();
    for (card, key) in series {
        if !metric_order.contains(&key.metric) {
            metric_order.push(key.metric.clone());
        }
        periods
            .entry(key.period_ordinal)
            .or_insert_with(|| key.period.clone());
        values.insert((key.metric.clone(), key.period_ordinal), card);
        units.entry(key.metric.clone()).or_insert(key.unit.clone());
    }
    let periods = periods.into_iter().collect::<Vec<_>>();
    let distinct_units = units.values().collect::<std::collections::BTreeSet<_>>();
    let mixed_units = distinct_units.len() > 1;
    let mut gaps = Vec::new();
    let tables = periods
        .chunks(6)
        .enumerate()
        .map(|(table_index, period_chunk)| {
            let mut columns = vec![DocColumn {
                label: if mixed_units {
                    "Metric".into()
                } else {
                    units
                        .values()
                        .next()
                        .and_then(|unit| unit.as_deref())
                        .map_or_else(|| "Metric".into(), |unit| format!("Metric ({unit})"))
                },
                kind: DocColumnKind::Text,
            }];
            if mixed_units {
                columns.push(DocColumn {
                    label: "Unit".into(),
                    kind: DocColumnKind::Text,
                });
            }
            columns.extend(period_chunk.iter().map(|(_, period)| DocColumn {
                label: period.clone(),
                kind: DocColumnKind::Period,
            }));
            let rows = metric_order
                .iter()
                .map(|metric| {
                    let mut cells = vec![vec![Run::text(humanize(metric))]];
                    if mixed_units {
                        cells.push(vec![Run::text(
                            units
                                .get(metric)
                                .and_then(|unit| unit.clone())
                                .unwrap_or_else(|| "—".into()),
                        )]);
                    }
                    for (period_ordinal, period) in period_chunk {
                        if let Some(card) = values.get(&(metric.clone(), *period_ordinal)) {
                            let cite = citations.cite(card);
                            cells.push(vec![Run::Value {
                                exact: exact_value(card),
                                cite: Some(cite),
                            }]);
                        } else {
                            cells.push(vec![Run::text("—")]);
                            gaps.push(GapEntry {
                                item: format!("{} · {period}", humanize(metric)),
                                reason: "No verified value was available for this period.".into(),
                                resolve: Some(format!(
                                    "Attach or connect a source containing {} for {period}",
                                    humanize(metric)
                                )),
                            });
                        }
                    }
                    DocRow { cells }
                })
                .collect();
            DocTable {
                id: format!("financial-pivot-{}", table_index + 1),
                title: if periods.len() > 6 {
                    format!("Resolved metrics · part {}", table_index + 1)
                } else {
                    "Resolved metrics".into()
                },
                columns,
                rows,
                footnote: (!gaps.is_empty())
                    .then(|| "— denotes a value that was not available; see Data gaps.".into()),
            }
        })
        .collect();
    PivotResult { tables, gaps }
}

pub fn exact_value(card: &EvidenceCard) -> String {
    let value = card
        .values
        .values()
        .next()
        .cloned()
        .unwrap_or_else(|| card.summary.clone());
    card.series_key
        .as_ref()
        .and_then(|key| key.unit.as_deref())
        .and_then(|unit| value.strip_suffix(&format!(" {unit}")))
        .unwrap_or(&value)
        .to_owned()
}

pub fn decimal_value(card: &EvidenceCard) -> Option<Decimal> {
    let normalized = exact_value(card)
        .replace(',', "")
        .replace('%', "")
        .trim()
        .to_owned();
    Decimal::from_str(&normalized).ok()
}

pub fn humanize(value: &str) -> String {
    value
        .split(['_', '-'])
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            chars.next().map_or_else(String::new, |first| {
                first.to_uppercase().collect::<String>() + chars.as_str()
            })
        })
        .collect::<Vec<_>>()
        .join(" ")
}
