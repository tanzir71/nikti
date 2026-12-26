use crate::contracts::{
    CellValue, EvidenceCard, EvidenceKind, GroundedClaim, Severity, SkillDataset,
};

use super::{
    super::contracts::{
        ClaimLine, DocBlock, DocColumn, DocColumnKind, DocRow, DocTable, FlagLine, Run, SourceEntry,
    },
    cite::CitationRegistry,
    pivot::humanize,
};

pub fn claims(
    claims: &[GroundedClaim],
    cards: &[EvidenceCard],
    citations: &mut CitationRegistry,
) -> Vec<ClaimLine> {
    claims
        .iter()
        .map(|claim| {
            let cites = claim
                .card_ids
                .iter()
                .filter_map(|card_id| citations.cite_id(card_id, cards))
                .collect::<Vec<_>>();
            let value_cite = cites.first().copied();
            let runs = substitute_figures(claim.text.as_str(), &claim.figures, value_cite);
            ClaimLine {
                runs: append_citations(runs, &cites),
                card_ids: claim.card_ids.clone(),
            }
        })
        .collect()
}

pub fn dataset_table(
    dataset: &SkillDataset,
    cards: &[EvidenceCard],
    citations: &mut CitationRegistry,
) -> Option<DocTable> {
    if dataset.columns.is_empty() {
        return None;
    }
    let columns = dataset
        .columns
        .iter()
        .enumerate()
        .map(|(index, column)| DocColumn {
            label: column.label.clone(),
            kind: if is_numeric_column(dataset, index) {
                DocColumnKind::Number
            } else {
                DocColumnKind::Text
            },
        })
        .collect::<Vec<_>>();
    let rows = dataset
        .rows
        .iter()
        .map(|row| DocRow {
            cells: row
                .iter()
                .map(|cell| match cell {
                    CellValue::Exact { value, card_id } => vec![Run::Value {
                        exact: value.clone(),
                        cite: card_id
                            .as_deref()
                            .and_then(|card_id| citations.cite_id(card_id, cards)),
                    }],
                    CellValue::Derived { value, .. } => vec![Run::Value {
                        exact: value.clone(),
                        cite: None,
                    }],
                    CellValue::Text { value } => vec![Run::text(value)],
                    CellValue::Missing { .. } => vec![Run::text("—")],
                })
                .collect(),
        })
        .collect();
    Some(DocTable {
        id: "resolved-data".into(),
        title: "Resolved data".into(),
        columns,
        rows,
        footnote: dataset
            .rows
            .iter()
            .flatten()
            .any(|cell| matches!(cell, CellValue::Missing { .. }))
            .then(|| "— denotes a value that was not available; see Data gaps.".into()),
    })
}

pub fn flags(cards: &[EvidenceCard], citations: &mut CitationRegistry) -> Vec<FlagLine> {
    let mut flags = cards
        .iter()
        .filter(|card| card.kind == EvidenceKind::Finding)
        .map(|card| {
            let cite = citations.cite(card);
            FlagLine {
                severity: card_severity(card),
                runs: vec![
                    Run::text(expanded_summary(card)),
                    Run::Cite { number: cite },
                ],
                cites: vec![cite],
            }
        })
        .collect::<Vec<_>>();
    flags.sort_by_key(|flag| match flag.severity {
        Severity::High => 0,
        Severity::Medium => 1,
        Severity::Low => 2,
    });
    flags
}

pub fn quotes(cards: &[EvidenceCard], citations: &mut CitationRegistry) -> Vec<DocBlock> {
    cards
        .iter()
        .filter(|card| card.kind == EvidenceKind::Chunk || card.values.contains_key("quote"))
        .map(|card| {
            let cite = citations.cite(card);
            let locator = card
                .citation
                .as_ref()
                .map(|citation| format!("p. {}", citation.page))
                .unwrap_or_else(|| "Local source".into());
            DocBlock::Quote {
                text: ellipsize(
                    card.values
                        .get("quote")
                        .map(String::as_str)
                        .unwrap_or_else(|| card.summary.as_str()),
                    240,
                ),
                locator,
                cite,
            }
        })
        .collect()
}

pub fn relationships(cards: &[EvidenceCard], citations: &mut CitationRegistry) -> Option<DocTable> {
    let edges = cards
        .iter()
        .filter(|card| card.kind == EvidenceKind::Edge)
        .collect::<Vec<_>>();
    if edges.is_empty() {
        return None;
    }
    let rows = edges
        .into_iter()
        .map(|card| {
            let cite = citations.cite(card);
            let from = value_by_names(card, &["from", "src", "source"]);
            let to = value_by_names(card, &["to", "dst", "target"]);
            let relationship = value_by_names(card, &["relationship", "kind", "type"])
                .unwrap_or_else(|| card.label.clone());
            DocRow {
                cells: vec![
                    vec![Run::text(from.unwrap_or_else(|| "—".into()))],
                    vec![Run::text(to.unwrap_or_else(|| "—".into()))],
                    vec![Run::text(relationship)],
                    vec![Run::Cite { number: cite }],
                ],
            }
        })
        .collect();
    Some(DocTable {
        id: "relationships".into(),
        title: "Relationships".into(),
        columns: vec![
            column("From", DocColumnKind::Text),
            column("To", DocColumnKind::Text),
            column("Relationship", DocColumnKind::Text),
            column("Source", DocColumnKind::Source),
        ],
        rows,
        footnote: None,
    })
}

pub fn sources_table(sources: &[SourceEntry]) -> DocTable {
    DocTable {
        id: "sources".into(),
        title: "Sources".into(),
        columns: vec![
            column("No.", DocColumnKind::Number),
            column("Source", DocColumnKind::Source),
            column("Locator", DocColumnKind::Text),
            column("Retrieved", DocColumnKind::Period),
        ],
        rows: sources
            .iter()
            .map(|source| DocRow {
                cells: vec![
                    vec![Run::text(source.number.to_string())],
                    vec![Run::text(&source.label)],
                    vec![Run::text(&source.locator)],
                    vec![Run::text(
                        source.retrieved_at.format("%d %b %Y").to_string(),
                    )],
                ],
            })
            .collect(),
        footnote: None,
    }
}

pub fn card_severity(card: &EvidenceCard) -> Severity {
    let value = card
        .values
        .get("severity")
        .or_else(|| card.values.get("Severity"))
        .map(String::as_str)
        .unwrap_or(&card.summary)
        .to_ascii_lowercase();
    if value.contains("high") || value.contains("critical") {
        Severity::High
    } else if value.contains("medium") || value.contains("warning") {
        Severity::Medium
    } else {
        Severity::Low
    }
}

pub fn expanded_summary(card: &EvidenceCard) -> String {
    let mut output = card.summary.clone();
    for (key, value) in &card.values {
        output = output.replace(&format!("{{{key}}}"), value);
    }
    output
}

fn substitute_figures(
    text: &str,
    figures: &std::collections::BTreeMap<String, String>,
    cite: Option<u32>,
) -> Vec<Run> {
    let mut runs = vec![Run::text(text)];
    for (key, value) in figures {
        let needle = format!("{{{key}}}");
        let mut next = Vec::new();
        for run in runs {
            match run {
                Run::Text { text, emphasis } if text.contains(&needle) => {
                    let mut parts = text.split(&needle).peekable();
                    while let Some(part) = parts.next() {
                        if !part.is_empty() {
                            next.push(Run::Text {
                                text: part.to_owned(),
                                emphasis,
                            });
                        }
                        if parts.peek().is_some() {
                            next.push(Run::Value {
                                exact: value.clone(),
                                cite,
                            });
                        }
                    }
                }
                other => next.push(other),
            }
        }
        runs = next;
    }
    runs
}

fn append_citations(mut runs: Vec<Run>, citations: &[u32]) -> Vec<Run> {
    for number in citations {
        runs.push(Run::Cite { number: *number });
    }
    runs
}

fn is_numeric_column(dataset: &SkillDataset, index: usize) -> bool {
    let cells = dataset
        .rows
        .iter()
        .filter_map(|row| row.get(index))
        .collect::<Vec<_>>();
    cells
        .iter()
        .any(|cell| matches!(cell, CellValue::Exact { .. } | CellValue::Derived { .. }))
        && cells.iter().all(|cell| {
            matches!(
                cell,
                CellValue::Exact { .. } | CellValue::Derived { .. } | CellValue::Missing { .. }
            )
        })
}

fn value_by_names(card: &EvidenceCard, names: &[&str]) -> Option<String> {
    names.iter().find_map(|name| {
        card.values
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.clone())
    })
}

fn column(label: &str, kind: DocColumnKind) -> DocColumn {
    DocColumn {
        label: label.into(),
        kind,
    }
}

fn ellipsize(value: &str, limit: usize) -> String {
    if value.chars().count() <= limit {
        return value.to_owned();
    }
    let mut output = value
        .chars()
        .take(limit.saturating_sub(1))
        .collect::<String>();
    output.push('…');
    output
}

pub fn human_card_label(card: &EvidenceCard) -> String {
    card.series_key.as_ref().map_or_else(
        || card.label.clone(),
        |key| format!("{} · {}", humanize(&key.metric), key.period),
    )
}
