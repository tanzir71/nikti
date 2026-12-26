use crate::contracts::{
    ArtifactKind, DocumentChange, DocumentScope, DocumentTemplateId, FollowUp, FollowUpAction,
    FollowUpCategory, FollowUpCost, FollowUpReadiness, RetryMode, Surface, ThreadMessage,
};
use crate::opendata::{FetchReport, NextAction};

use super::{
    build,
    context::{AnchorKind, TurnContext},
    probe::ProbeSnapshot,
};

#[cfg(test)]
pub(super) fn for_message(message: &ThreadMessage, probes: &ProbeSnapshot) -> Vec<FollowUp> {
    for_context(&TurnContext::message(message), probes, message)
}

pub(super) fn for_gap(context: &TurnContext, report: &FetchReport) -> Vec<FollowUp> {
    let mut planned = Vec::new();
    for (index, action) in report.next_actions.iter().enumerate() {
        if planned.iter().any(|item: &FollowUp| {
            item.action
                == FollowUpAction::Next {
                    action: action.clone(),
                }
        }) {
            continue;
        }
        let (label, detail, cost) = match action {
            NextAction::AttachFiling => (
                "Attach a filing".to_owned(),
                "Open the attachment picker and index a local filing as evidence.".to_owned(),
                FollowUpCost::Local,
            ),
            NextAction::ImportWorkbook => (
                "Import a workbook".to_owned(),
                "Open the attachment picker and map a local workbook into addressable facts."
                    .to_owned(),
                FollowUpCost::Local,
            ),
            NextAction::EnableSource { .. } => (
                "Review public source access".to_owned(),
                "Open source settings and choose whether this public connector may run.".to_owned(),
                FollowUpCost::Instant,
            ),
            NextAction::ConfirmEntity { .. } => (
                "Confirm the company".to_owned(),
                "Choose the intended company before searching the available evidence again."
                    .to_owned(),
                FollowUpCost::Instant,
            ),
            NextAction::RunSkill { .. } => (
                "Choose an analysis".to_owned(),
                "Open the suggested analysis in the composer so its scope can be confirmed."
                    .to_owned(),
                FollowUpCost::Instant,
            ),
            NextAction::AskAsGeneral => (
                "Ask as a general question".to_owned(),
                "Continue without evidence and label the response as uncited general knowledge."
                    .to_owned(),
                FollowUpCost::Model,
            ),
            NextAction::Rephrase { .. } => (
                "Try a clearer question".to_owned(),
                "Prefill a question with a more explicit company, metric, and period.".to_owned(),
                FollowUpCost::Instant,
            ),
        };
        planned.push(build(
            &context.anchor_id,
            &label,
            &detail,
            FollowUpCategory::Unblock,
            FollowUpAction::Next {
                action: action.clone(),
            },
            FollowUpReadiness::Ready { expected: None },
            cost,
            &format!("gap.recovery.{index}"),
        ));
    }
    planned
}

pub(super) fn for_context(
    context: &TurnContext,
    probes: &ProbeSnapshot,
    message: &ThreadMessage,
) -> Vec<FollowUp> {
    let mut planned = Vec::new();
    let entity = context.primary_entity();
    let entity_id = entity.map(|entity| entity.id.clone());

    if context.kind == AnchorKind::Error {
        if let Ok(message_id) = uuid::Uuid::parse_str(&context.anchor_id) {
            planned.push(build(
                &context.anchor_id,
                "Retry this answer",
                "Try the same question again and keep the previous attempt unchanged.",
                FollowUpCategory::Unblock,
                FollowUpAction::Retry {
                    message_id,
                    mode: RetryMode::Same,
                },
                FollowUpReadiness::Ready { expected: None },
                FollowUpCost::Model,
                "error.retry",
            ));
            planned.push(build(
                &context.anchor_id,
                "Retry without the model",
                "Use deterministic local evidence only and keep the previous attempt unchanged.",
                FollowUpCategory::Verify,
                FollowUpAction::Retry {
                    message_id,
                    mode: RetryMode::DeterministicOnly,
                },
                FollowUpReadiness::Ready { expected: None },
                FollowUpCost::Local,
                "error.retry_deterministic",
            ));
        }
    }

    if context.kind == AnchorKind::Answer {
        if let Some(card) = message
            .grounding
            .as_ref()
            .and_then(|answer| answer.cards.iter().find(|card| card.citation.is_some()))
        {
            planned.push(build(
                &context.anchor_id,
                "Check the source record",
                "Open the cited evidence record at its saved locator.",
                FollowUpCategory::Verify,
                FollowUpAction::Open {
                    surface: Surface::Evidence {
                        card_id: card.id.clone(),
                    },
                },
                FollowUpReadiness::Ready {
                    expected: Some("one source".into()),
                },
                FollowUpCost::Instant,
                "answer.verify.page",
            ));
        }
        if context.verified_cards >= 3 && !probes.has_document_artifact {
            planned.push(create_report(
                context,
                entity_id.clone(),
                "Draft an investment memo",
            ));
        }
        if let (Some(entity), Some(metric)) = (entity, context.primary_metric()) {
            let metric_label = metric.replace('_', " ");
            if probes.series_periods >= 2 {
                planned.push(build(
                    &context.anchor_id,
                    &format!("Show {metric_label} over time"),
                    "Ask for every locally available period of the same verified metric.",
                    FollowUpCategory::Deepen,
                    FollowUpAction::Ask {
                        text: format!(
                            "Show {metric_label} over every available period for {}.",
                            entity.name
                        ),
                        frame: None,
                    },
                    FollowUpReadiness::Ready {
                        expected: Some(format!("{} periods", probes.series_periods)),
                    },
                    FollowUpCost::Local,
                    "answer.deepen.trend",
                ));
                planned.push(build(
                    &context.anchor_id,
                    "Chart this series",
                    "Create a deterministic chart from the same verified local series.",
                    FollowUpCategory::Visualize,
                    FollowUpAction::Ask {
                        text: format!(
                            "Chart {metric_label} over every available period for {}.",
                            entity.name
                        ),
                        frame: None,
                    },
                    FollowUpReadiness::Ready {
                        expected: Some(format!("{} points", probes.series_periods)),
                    },
                    FollowUpCost::Local,
                    "answer.visualize.chart",
                ));
            }
            if let Some(alternative) = probes.metric_alternative.as_deref() {
                let alternative_label = alternative.replace('_', " ");
                planned.push(build(
                    &context.anchor_id,
                    &format!("Add {alternative_label}"),
                    "Ask for another locally available metric for the same company.",
                    FollowUpCategory::Deepen,
                    FollowUpAction::Ask {
                        text: format!("Add {alternative_label} for {}.", entity.name),
                        frame: None,
                    },
                    FollowUpReadiness::Ready {
                        expected: Some("one additional metric".into()),
                    },
                    FollowUpCost::Local,
                    "answer.deepen.add_metric",
                ));
            }
        }
        if let Some(entity) = entity {
            planned.push(build(
                &context.anchor_id,
                &format!("Companies like {}", entity.name),
                "Open six locally planned company ideas related to this company.",
                FollowUpCategory::Explore,
                FollowUpAction::Open {
                    surface: Surface::IdeaSheet {
                        entity_id: Some(entity.id.clone()),
                    },
                },
                FollowUpReadiness::Ready { expected: None },
                FollowUpCost::Instant,
                "answer.explore.related",
            ));
            if probes.peers >= 2 {
                planned.push(build(
                    &context.anchor_id,
                    &format!("Compare {} with peers", entity.name),
                    "Open the peer set using companies with matching local facts.",
                    FollowUpCategory::Compare,
                    FollowUpAction::Open {
                        surface: Surface::PeerPicker {
                            entity_id: entity.id.clone(),
                        },
                    },
                    FollowUpReadiness::Ready {
                        expected: Some(format!("{} peers", probes.peers)),
                    },
                    FollowUpCost::Instant,
                    "answer.compare.peers",
                ));
            } else {
                planned.push(build(
                    &context.anchor_id,
                    "Pick companies to compare",
                    "Choose peers before running a like-for-like comparison.",
                    FollowUpCategory::Compare,
                    FollowUpAction::RunSkill {
                        skill_id: "peer_comparison".into(),
                        request: format!("Compare {} with the selected peers", entity.name),
                        params: serde_json::json!({ "entityId": entity.id }),
                    },
                    FollowUpReadiness::Unlockable {
                        needs: "pick peers".into(),
                        unlock: Box::new(FollowUpAction::Open {
                            surface: Surface::PeerPicker {
                                entity_id: entity.id.clone(),
                            },
                        }),
                    },
                    FollowUpCost::Instant,
                    "answer.compare.pick_peers",
                ));
            }
        }
        if let (Some(entity), Some(metric)) = (entity, context.primary_metric()) {
            let metric_label = metric.replace('_', " ");
            planned.push(build(
                &context.anchor_id,
                "Export figures to Excel",
                "Create a spreadsheet from the verified figures in this answer.",
                FollowUpCategory::Produce,
                FollowUpAction::ComposeDocument {
                    template: DocumentTemplateId::DataAppendix,
                    scope: DocumentScope::Message {
                        message_id: message.id,
                    },
                    formats: vec![ArtifactKind::Xlsx],
                },
                FollowUpReadiness::Ready {
                    expected: Some(format!("{} verified cards", context.verified_cards)),
                },
                FollowUpCost::Local,
                "answer.produce.excel",
            ));
            planned.push(build(
                &context.anchor_id,
                &format!("Check {metric_label} across sources"),
                "Compare independently sourced values for the same company and metric.",
                FollowUpCategory::Verify,
                FollowUpAction::RunSkill {
                    skill_id: "reconcile_sources".into(),
                    request: format!("Reconcile {metric_label} for {}.", entity.name),
                    params: serde_json::json!({
                        "entityId": entity.id,
                        "metric": metric,
                    }),
                },
                if probes.sources >= 2 {
                    FollowUpReadiness::Ready {
                        expected: Some(format!("{} sources", probes.sources)),
                    }
                } else {
                    FollowUpReadiness::Unlockable {
                        needs: "needs a second source".into(),
                        unlock: Box::new(FollowUpAction::Next {
                            action: NextAction::AttachFiling,
                        }),
                    }
                },
                FollowUpCost::Local,
                "answer.verify.reconcile",
            ));
            planned.push(build(
                &context.anchor_id,
                &format!("Watch {metric_label} for changes"),
                "Save a local threshold monitor for this company and metric.",
                FollowUpCategory::Monitor,
                FollowUpAction::RunSkill {
                    skill_id: "watchlist_monitor".into(),
                    request: format!("Watch {metric_label} for {}.", entity.name),
                    params: serde_json::json!({
                        "entityId": entity.id,
                        "metric": metric,
                    }),
                },
                if probes.watched {
                    FollowUpReadiness::Ready {
                        expected: Some("one local monitor".into()),
                    }
                } else {
                    FollowUpReadiness::Unlockable {
                        needs: "add to watchlist".into(),
                        unlock: Box::new(FollowUpAction::Open {
                            surface: Surface::WatchlistEditor,
                        }),
                    }
                },
                FollowUpCost::Local,
                "answer.monitor.watch",
            ));
        }
    }

    if matches!(
        context.kind,
        AnchorKind::Gap | AnchorKind::General | AnchorKind::Error
    ) {
        planned.push(build(
            &context.anchor_id,
            concat!("How ", crate::brand::product_name!(), " checks this"),
            "Open the local capability catalogue and verification guide.",
            FollowUpCategory::Explore,
            FollowUpAction::Open {
                surface: Surface::Catalogue,
            },
            FollowUpReadiness::Ready { expected: None },
            FollowUpCost::Instant,
            "general.how",
        ));
    }

    planned
}

pub(super) fn for_terminal(
    context: &TurnContext,
    canonical_text: &str,
    columns: &[String],
    has_chart: bool,
) -> Vec<FollowUp> {
    let mut planned = Vec::new();
    if context.terminal_rows > 0 {
        if !has_chart && !canonical_text.is_empty() {
            planned.push(build(
                &context.anchor_id,
                "Chart this table",
                "Run the same closed terminal query and attach a deterministic native chart.",
                FollowUpCategory::Visualize,
                FollowUpAction::Terminal {
                    command: format!("{canonical_text} | chart"),
                },
                FollowUpReadiness::Ready {
                    expected: Some(format!("{} rows", context.terminal_rows)),
                },
                FollowUpCost::Local,
                "terminal.chart",
            ));
        }
        if context.terminal_rows > 1
            && !canonical_text.is_empty()
            && let Some(field) = columns
                .iter()
                .find(|field| field.as_str() == "value")
                .or_else(|| columns.first())
        {
            planned.push(build(
                &context.anchor_id,
                &format!("Sort by {}", field.replace('_', " ")),
                "Run the same closed terminal query with a deterministic descending sort.",
                FollowUpCategory::Deepen,
                FollowUpAction::Terminal {
                    command: format!("{canonical_text} | sort {field} desc"),
                },
                FollowUpReadiness::Ready {
                    expected: Some(format!("{} rows", context.terminal_rows)),
                },
                FollowUpCost::Local,
                "terminal.sort",
            ));
        }
        let block_id = uuid::Uuid::parse_str(&context.anchor_id)
            .expect("terminal follow-up anchors are block ids");
        planned.push(build(
            &context.anchor_id,
            "Export this table to Excel",
            "Create a new spreadsheet artifact from this exact cited terminal result.",
            FollowUpCategory::Produce,
            FollowUpAction::ComposeDocument {
                template: DocumentTemplateId::DataAppendix,
                scope: DocumentScope::TerminalBlock { block_id },
                formats: vec![ArtifactKind::Xlsx],
            },
            FollowUpReadiness::Ready {
                expected: Some(format!("{} rows", context.terminal_rows)),
            },
            FollowUpCost::Local,
            "terminal.export_xlsx",
        ));
        planned.push(build(
            &context.anchor_id,
            "Save as live view",
            "Promote this terminal result into a refreshable view backed by its canonical command.",
            FollowUpCategory::Monitor,
            FollowUpAction::RunSkill {
                skill_id: "saved_view".into(),
                request: "Save this terminal result as a refreshable live view.".into(),
                params: serde_json::json!({ "blockId": block_id }),
            },
            FollowUpReadiness::Ready {
                expected: Some("one refreshable view".into()),
            },
            FollowUpCost::Local,
            "terminal.save",
        ));
    } else {
        planned.push(build(
            &context.anchor_id,
            "Review source coverage",
            "Open the local coverage view to find data for this empty result.",
            FollowUpCategory::Verify,
            FollowUpAction::Open {
                surface: Surface::Coverage { entity_id: None },
            },
            FollowUpReadiness::Ready { expected: None },
            FollowUpCost::Instant,
            "terminal.coverage",
        ));
    }
    planned
}

pub(super) fn for_document(context: &TurnContext) -> Vec<FollowUp> {
    let entity_id = context.primary_entity().map(|entity| entity.id.clone());
    let artifact_id = uuid::Uuid::parse_str(&context.anchor_id)
        .expect("document follow-up anchors are artifact ids");
    if context.is_revision {
        return vec![
            build(
                &context.anchor_id,
                "Check citations",
                "Run the deterministic citation audit over this document version's evidence scope.",
                FollowUpCategory::Verify,
                FollowUpAction::RunSkill {
                    skill_id: "citation_audit".into(),
                    request: "Audit the citations and unsupported claims in this document version."
                        .into(),
                    params: serde_json::json!({
                        "artifactId": artifact_id,
                        "entityId": entity_id,
                    }),
                },
                FollowUpReadiness::Ready {
                    expected: Some("citation audit".into()),
                },
                FollowUpCost::Local,
                "document.revision.citations",
            ),
            build(
                &context.anchor_id,
                "Review source coverage",
                "Open the evidence coverage used by this immutable document version.",
                FollowUpCategory::Explore,
                FollowUpAction::Open {
                    surface: Surface::Coverage { entity_id },
                },
                FollowUpReadiness::Ready { expected: None },
                FollowUpCost::Instant,
                "document.revision.coverage",
            ),
        ];
    }
    vec![
        build(
            &context.anchor_id,
            "Switch to board deck",
            "Create a light-theme board presentation as a new immutable document version.",
            FollowUpCategory::Produce,
            FollowUpAction::ReviseDocument {
                artifact_id,
                change: DocumentChange::SwitchTemplate {
                    template: DocumentTemplateId::BoardDeck,
                },
            },
            FollowUpReadiness::Ready {
                expected: Some("new PPTX version".into()),
            },
            FollowUpCost::Local,
            "document.deck",
        ),
        build(
            &context.anchor_id,
            "Refresh this report",
            "Resolve the saved plan against current local data and create a new immutable version.",
            FollowUpCategory::Deepen,
            FollowUpAction::ReviseDocument {
                artifact_id,
                change: DocumentChange::RefreshSection {
                    node_id: "document".into(),
                },
            },
            FollowUpReadiness::Ready {
                expected: Some("new version".into()),
            },
            FollowUpCost::Local,
            "document.refresh",
        ),
        build(
            &context.anchor_id,
            "Make a shorter version",
            "Create a concise PDF version while keeping this report unchanged.",
            FollowUpCategory::Produce,
            FollowUpAction::ReviseDocument {
                artifact_id,
                change: DocumentChange::Shorten,
            },
            FollowUpReadiness::Ready {
                expected: Some("new PDF version".into()),
            },
            FollowUpCost::Local,
            "document.shorten",
        ),
        build(
            &context.anchor_id,
            "Export the tables to Excel",
            "Render the same verified document data as a new spreadsheet artifact.",
            FollowUpCategory::Produce,
            FollowUpAction::ReviseDocument {
                artifact_id,
                change: DocumentChange::Export {
                    kind: ArtifactKind::Xlsx,
                },
            },
            FollowUpReadiness::Ready {
                expected: Some("one spreadsheet".into()),
            },
            FollowUpCost::Local,
            "document.export_xlsx",
        ),
        build(
            &context.anchor_id,
            "Check citations",
            "Run the deterministic citation audit over this document's evidence scope.",
            FollowUpCategory::Verify,
            FollowUpAction::RunSkill {
                skill_id: "citation_audit".into(),
                request: "Audit the citations and unsupported claims in this document.".into(),
                params: serde_json::json!({
                    "artifactId": artifact_id,
                    "entityId": entity_id,
                }),
            },
            FollowUpReadiness::Ready {
                expected: Some("citation audit".into()),
            },
            FollowUpCost::Local,
            "document.citations",
        ),
    ]
}

pub(super) fn for_skill(context: &TurnContext) -> Vec<FollowUp> {
    let artifact_id = uuid::Uuid::parse_str(&context.anchor_id)
        .expect("skill follow-up anchors are artifact ids");
    let entity_id = context.primary_entity().map(|entity| entity.id.clone());
    vec![
        build(
            &context.anchor_id,
            "Turn this into a memo",
            "Create a deterministic PDF and DOCX from this verified skill dataset.",
            FollowUpCategory::Produce,
            FollowUpAction::ComposeDocument {
                template: DocumentTemplateId::InvestmentMemo,
                scope: DocumentScope::Artifact { artifact_id },
                formats: vec![ArtifactKind::Pdf, ArtifactKind::Docx],
            },
            FollowUpReadiness::Ready {
                expected: Some(format!("{} source records", context.verified_cards)),
            },
            FollowUpCost::Local,
            "skill.memo",
        ),
        build(
            &context.anchor_id,
            "Review source coverage",
            "Open the local evidence coverage behind this skill result.",
            FollowUpCategory::Verify,
            FollowUpAction::Open {
                surface: Surface::Coverage { entity_id },
            },
            FollowUpReadiness::Ready { expected: None },
            FollowUpCost::Instant,
            "skill.coverage",
        ),
    ]
}

pub(super) fn for_run_step(context: &TurnContext) -> Vec<FollowUp> {
    vec![
        build(
            &context.anchor_id,
            if context.failed {
                "Review available evidence"
            } else {
                "Explain blind spots"
            },
            "Open local coverage and inspect what the run could and could not test.",
            FollowUpCategory::Verify,
            FollowUpAction::Open {
                surface: Surface::Coverage { entity_id: None },
            },
            FollowUpReadiness::Ready { expected: None },
            FollowUpCost::Instant,
            "run.coverage",
        ),
        build(
            &context.anchor_id,
            "Draft a red-flag report",
            "Open a report plan from the completed surveillance evidence.",
            FollowUpCategory::Produce,
            FollowUpAction::Open {
                surface: Surface::CreateReport { entity_id: None },
            },
            FollowUpReadiness::Ready { expected: None },
            FollowUpCost::Instant,
            "run.report",
        ),
    ]
}

fn create_report(context: &TurnContext, _entity_id: Option<String>, label: &str) -> FollowUp {
    build(
        &context.anchor_id,
        label,
        "Open a deterministic report plan using the verified evidence in this thread.",
        FollowUpCategory::Produce,
        FollowUpAction::ComposeDocument {
            template: DocumentTemplateId::InvestmentMemo,
            scope: DocumentScope::Thread,
            formats: vec![ArtifactKind::Pdf, ArtifactKind::Docx],
        },
        FollowUpReadiness::Ready {
            expected: Some(format!("{} verified cards", context.verified_cards)),
        },
        FollowUpCost::Instant,
        "answer.produce.memo",
    )
}
