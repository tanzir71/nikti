use crate::{
    contracts::{DocumentDepth, FollowUpAction, SkillDataset},
    documents::{
        CalloutKind, ComposedDocument, DocBlock, DocColumn, DocColumnKind, DocRow, DocSection,
        DocTable, Run, SectionState, SlotOrigin, SlotRecord,
        plan::{CoverageProbe, PlannedNode, PlannedNodeState, compile},
    },
};

use super::templates::TemplateSection;

pub fn apply_integrity_blueprint(document: &mut ComposedDocument, dataset: &SkillDataset) {
    let plan = compile(
        document.template,
        document.options.depth,
        CoverageProbe::from_dataset(dataset),
    );
    document
        .sections
        .retain(|section| plan.nodes.iter().any(|node| node.id == section.id));
    for section in &mut document.sections {
        let Some(planned) = plan.nodes.iter().find(|node| node.id == section.id) else {
            continue;
        };
        section.number = planned.number.clone();
        section.children = materialise_children(planned, &section.blocks, document.options.depth);
        if planned.state == PlannedNodeState::Stub
            && !section
                .blocks
                .iter()
                .any(|block| matches!(block, DocBlock::Stub { .. }))
        {
            section.blocks = vec![planned_stub(planned)];
            section.state = SectionState::Stub;
        }
        if !matches!(document.options.depth, DocumentDepth::Brief) {
            section.blocks.push(DocBlock::PageBreak);
        }
    }
    document.composition_notes.push(format!(
        "Outline compiled from coverage: {} ready, {} partial, {} stubbed nodes; estimated {}–{} pages.",
        plan.ready, plan.partial, plan.stub, plan.estimated_pages_min, plan.estimated_pages_max
    ));
}

fn materialise_children(
    node: &PlannedNode,
    parent_blocks: &[DocBlock],
    depth: DocumentDepth,
) -> Vec<DocSection> {
    let mut available = parent_blocks
        .iter()
        .filter(|block| !matches!(block, DocBlock::PageBreak | DocBlock::Stub { .. }))
        .cloned()
        .collect::<Vec<_>>()
        .into_iter();
    node.children
        .iter()
        .enumerate()
        .map(|(index, child)| {
            let mut blocks = Vec::new();
            let state = if child.state == PlannedNodeState::Stub {
                blocks.push(planned_stub(child));
                SectionState::Stub
            } else if let Some(block) = available.next() {
                blocks.push(block);
                if child.state == PlannedNodeState::Partial {
                    blocks.push(partial_callout(child));
                    SectionState::Partial
                } else {
                    SectionState::Filled
                }
            } else {
                // A coverage probe may make a producer eligible before its
                // specialised resolver emits output. Preserve the node as an
                // explicit gap instead of inventing analysis.
                blocks.push(planned_stub(child));
                SectionState::Stub
            };
            if matches!(depth, DocumentDepth::Full | DocumentDepth::Exhaustive)
                && (matches!(depth, DocumentDepth::Exhaustive)
                    || index % 2 == 1
                    || index + 1 == node.children.len())
            {
                blocks.push(DocBlock::PageBreak);
            }
            DocSection {
                number: child.number.clone(),
                id: child.id.clone(),
                title: child.title.clone(),
                state,
                blocks,
                children: materialise_children(child, &[], depth),
            }
        })
        .collect()
}

fn planned_stub(node: &PlannedNode) -> DocBlock {
    DocBlock::Stub {
        title: node.title.clone(),
        would_contain: node.would_contain.clone(),
        unlock: node.unlock.clone().unwrap_or_else(|| FollowUpAction::Ask {
            text: "Provide the missing evidence".into(),
            frame: None,
        }),
    }
}

fn partial_callout(node: &PlannedNode) -> DocBlock {
    DocBlock::Callout {
        kind: CalloutKind::DataGap,
        title: "Partial coverage".into(),
        items: vec![vec![Run::text(format!(
            "{} is partially supported. The missing inputs remain listed in Appendix E.",
            node.title
        ))]],
    }
}

pub fn thresholds_table() -> DocTable {
    let rows = [
        ("EPS recomputation", "±0.005", "Exact statement consistency"),
        ("Beneish M-score", "> -1.78", "Flag for review; screen only"),
        (
            "Altman Z-double-prime",
            "> 2.6 safe; 1.1–2.6 grey; < 1.1 distress",
            "Rule-based band, not a rating",
        ),
        (
            "Benford first digit",
            "At least 300 independent values",
            "Below the floor: Not run",
        ),
        (
            "Receivables divergence",
            "> 10 pp or DSO rise > 5 days",
            "Review threshold",
        ),
        ("Cash conversion", "Fall > 0.2x", "Review threshold"),
        (
            "Maturity refinancing",
            "> 40% due and cash cover < 100%",
            "Both conditions required",
        ),
        ("Covenant headroom", "Breach or < 10%", "Review threshold"),
        ("Related-party concentration", "> 10%", "Review threshold"),
    ];
    DocTable {
        id: "review-thresholds".into(),
        title: "Definitions and thresholds used".into(),
        columns: vec![
            column("Measure"),
            column("Threshold"),
            column("Interpretation"),
        ],
        rows: rows
            .into_iter()
            .map(|(measure, threshold, interpretation)| DocRow {
                cells: vec![
                    vec![Run::text(measure)],
                    vec![Run::text(threshold)],
                    vec![Run::text(interpretation)],
                ],
            })
            .collect(),
        footnote: Some("All bands are rule-based review aids, not a credit rating.".into()),
    }
}

pub fn generation_log_table(sections: &[TemplateSection], dataset: &SkillDataset) -> DocTable {
    DocTable {
        id: "generation-log".into(),
        title: "Verification and generation log".into(),
        columns: vec![column("Section"), column("Origin"), column("Evidence"), column("Status")],
        rows: sections.iter().map(|section| DocRow {
            cells: vec![
                vec![Run::text(section.title)],
                vec![Run::text("Deterministic")],
                vec![Run::text(dataset.provenance.len().to_string())],
                vec![Run::text(if dataset.provenance.is_empty() { "Stub or gap" } else { "Composed" })],
            ],
        }).collect(),
        footnote: Some("Model enrichment is off by default. Rejected wording never replaces deterministic text.".into()),
    }
}

pub fn slot_generation_log_table(slots: &[SlotRecord]) -> DocTable {
    DocTable {
        id: "generation-log".into(),
        title: "Verification and generation log".into(),
        columns: vec![
            column("Section"),
            column("Slot"),
            column("Sentences"),
            column("Origin"),
            column("Verifier notes"),
        ],
        rows: slots
            .iter()
            .map(|slot| DocRow {
                cells: vec![
                    vec![Run::text(&slot.section)],
                    vec![Run::text(&slot.purpose)],
                    vec![Run::text(
                        slot.final_slot
                            .as_ref()
                            .map_or(0, |value| value.sentences.len())
                            .to_string(),
                    )],
                    vec![Run::text(match slot.origin {
                        SlotOrigin::Deterministic => "Deterministic",
                        SlotOrigin::Enriched => "Model-enriched (verified)",
                    })],
                    vec![Run::text(if slot.rejection_reasons.is_empty() {
                        if slot.draft.is_none() {
                            "Analyst input"
                        } else {
                            "Passed deterministic checks"
                        }
                    } else {
                        "Model wording rejected; deterministic draft retained"
                    })],
                ],
            })
            .collect(),
        footnote: Some(
            "The model can change wording only. Rust selects insights and substitutes every value after verification."
                .into(),
        ),
    }
}

fn column(label: &str) -> DocColumn {
    DocColumn {
        label: label.into(),
        kind: DocColumnKind::Text,
    }
}
