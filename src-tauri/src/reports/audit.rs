use crate::contracts::{Artifact, CellValue, EvidenceCard};
use crate::documents::{ComposedDocument, DocBlock, DocSection, Run, qa};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Trace {
    figures: usize,
    traced: usize,
    statements: Vec<(u32, String)>,
    pub(super) issues: Vec<String>,
}

struct Audit<'a> {
    document: &'a ComposedDocument,
    artifact: &'a Artifact,
    sources: BTreeMap<u32, &'a EvidenceCard>,
    trace: Trace,
}

impl Audit<'_> {
    fn record(&mut self, exact: &str, cited: bool) {
        if !exact.chars().any(|c| c.is_ascii_digit()) {
            return;
        }
        self.trace.figures += 1;
        if cited {
            self.trace.traced += 1;
        }
    }

    fn cards(&self, ids: &[String]) -> bool {
        !ids.is_empty()
            && ids
                .iter()
                .all(|id| self.sources.values().any(|card| &card.id == id))
    }

    fn runs(&mut self, runs: &[Run], backed: bool) {
        let referenced = backed
            || runs
                .iter()
                .any(|run| matches!(run,Run::Cite{number} if self.sources.contains_key(number)));
        for run in runs {
            if let Run::Value { exact, cite } = run {
                self.record(
                    exact,
                    cite.map_or(referenced, |n| self.sources.contains_key(&n)),
                );
            }
        }
    }

    fn inspect(&mut self, sections: &[DocSection]) {
        for section in sections {
            for block in &section.blocks {
                match block {
                    DocBlock::Paragraph(runs) => self.runs(runs, false),
                    DocBlock::NarrativeSlot { sentences, .. } => {
                        for sentence in sentences {
                            let insights: Vec<_> = self
                                .document
                                .insights
                                .iter()
                                .filter(|i| sentence.insight_ids.contains(&i.id))
                                .collect();
                            for token in qa::numeric_tokens(&sentence.text) {
                                let traced = insights.iter().any(|i| {
                                    self.cards(&i.card_ids)
                                        && i.values
                                            .values()
                                            .chain(i.subject.periods.iter())
                                            .any(|v| qa::numeric_tokens(v).contains(&token))
                                        || (self.cards(&i.card_ids)
                                            && i.derived.iter().any(|v| {
                                                qa::numeric_tokens(&v.value.to_string())
                                                    .contains(&token)
                                            }))
                                });
                                self.record(&token, traced);
                            }
                        }
                    }
                    DocBlock::Claims(claims) => {
                        for claim in claims {
                            self.runs(&claim.runs, self.cards(&claim.card_ids));
                        }
                    }
                    DocBlock::Table(table) => {
                        for (r, row) in table.rows.iter().enumerate() {
                            for (c, cell) in row.cells.iter().enumerate() {
                                let derived = table.id == "resolved-data"
                                    && matches!(self.artifact.dataset.rows.get(r).and_then(|row|row.get(c)),
                                    Some(CellValue::Derived{value,expression}) if !expression.is_empty() &&
                                        matches!(cell.as_slice(),[Run::Value{exact,..}] if value==exact) && !self.sources.is_empty());
                                self.runs(cell, derived);
                            }
                        }
                    }
                    DocBlock::Chart(chart) => {
                        for point in chart.series().iter().flat_map(|s| &s.points) {
                            if let Some(y) = &point.y {
                                let backed = point.card_id.as_ref().map_or_else(
                                    || self.cards(chart.card_ids()),
                                    |id| self.sources.values().any(|card| &card.id == id),
                                );
                                self.record(y, backed);
                            }
                        }
                    }
                    DocBlock::Flags(lines) => {
                        for line in lines {
                            self.runs(
                                &line.runs,
                                line.cites.iter().any(|n| self.sources.contains_key(n)),
                            );
                        }
                    }
                    DocBlock::Callout { items, .. } => {
                        for runs in items {
                            self.runs(runs, false);
                        }
                    }
                    DocBlock::KeyValues(items) => {
                        for (label, runs) in items {
                            if !is_count(label) {
                                self.runs(runs, false);
                            }
                        }
                    }
                    DocBlock::Scorecard(items) => {
                        for row in items {
                            self.runs(&row.basis, false);
                        }
                    }
                    DocBlock::Quote { text, cite, .. } => {
                        if let Some(source) = self.sources.get(cite) {
                            if ["speaker", "transcriptId", "callId"]
                                .iter()
                                .any(|k| source.values.contains_key(*k))
                            {
                                self.trace.statements.push((*cite, text.clone()));
                            }
                        }
                    }
                    DocBlock::PageBreak | DocBlock::Stub { .. } => {}
                }
            }
            self.inspect(&section.children);
        }
    }
}

// The two non-financial summary counters are calculated by the composer itself.
fn is_count(label: &str) -> bool {
    matches!(label, "Findings" | "Open questions")
}

pub(super) fn inspect(artifact: &Artifact, document: &ComposedDocument) -> Trace {
    let sources = document
        .sources
        .iter()
        .filter_map(|source| {
            artifact
                .dataset
                .provenance
                .iter()
                .find(|c| c.id == source.card_id)
                .map(|c| (source.number, c))
        })
        .collect();
    let mut audit = Audit {
        artifact,
        document,
        sources,
        trace: Trace::default(),
    };
    for key in &document.key_figures {
        if !is_count(&key.label) {
            audit.record(
                &key.value,
                key.cite.is_some_and(|n| audit.sources.contains_key(&n)),
            );
        }
    }
    audit.inspect(&document.sections);
    let mut trace = audit.trace;
    trace.issues = qa::validate_document(document, None).errors;
    if document.verification.figures_by_model != 0 {
        trace
            .issues
            .push("Remove model-written numbers before exporting.".into());
    }
    if audit.sources.len() != document.sources.len() {
        trace
            .issues
            .push("A cited source is missing from the saved evidence.".into());
    }
    if trace.figures != trace.traced {
        trace.issues.push(format!(
            "{} figures still need a source.",
            trace.figures - trace.traced
        ));
    }
    trace
}
