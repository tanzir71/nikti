mod context;
mod copy;
mod floor;
mod probe;
mod rank;
mod signals;
mod templates;

use std::collections::BTreeSet;

use chrono::Utc;
use rusqlite::{OptionalExtension, params};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{
    contracts::{
        ActionOutcome, FollowUp, FollowUpAction, FollowUpAnchor, FollowUpCategory, FollowUpCost,
        FollowUpEvent, FollowUpReadiness, ThreadMessage, ThreadMessageRole,
    },
    index::database::Database,
};

pub fn plan_and_store_message(
    database: &Database,
    message: &ThreadMessage,
) -> Result<Vec<FollowUp>, String> {
    if message.role != ThreadMessageRole::Assistant {
        return Ok(Vec::new());
    }
    let fetch_report = crate::opendata::report(database, message.id)?;
    let gap_report = fetch_report
        .as_ref()
        .filter(|report| report_is_gap(message, report));
    let mut context = gap_report.map_or_else(
        || context::TurnContext::message(message),
        |report| context::TurnContext::gap(message, report),
    );
    context.fill_from_thread_state(database);
    let probes = probe::gather(database, &context)?;
    let mut planned = gap_report.map_or_else(
        || templates::for_context(&context, &probes, message),
        |report| templates::for_gap(&context, report),
    );
    if gap_report.is_none() {
        planned.splice(0..0, signals::from_message(message));
        if let Some(report) = fetch_report.as_ref() {
            let mut recovery = templates::for_gap(&context, report);
            recovery.sort_by_key(|item| {
                if matches!(
                    item.action,
                    FollowUpAction::Next {
                        action: crate::opendata::NextAction::EnableSource { .. }
                    }
                ) {
                    0
                } else {
                    1
                }
            });
            if let Some(item) = recovery.into_iter().next() {
                planned.push(item);
            }
        }
    }
    floor::fill_context(&mut planned, &context);
    let planned = rank::select(database, context.thread_id, planned)?;
    validate(&planned)?;
    store(
        database,
        "message",
        &message.id.to_string(),
        Some(message.thread_id),
        &planned,
    )?;
    Ok(planned)
}

pub fn store_message_follow_ups(
    database: &Database,
    message: &ThreadMessage,
    follow_ups: &[FollowUp],
) -> Result<(), String> {
    validate(follow_ups)?;
    store(
        database,
        "message",
        &message.id.to_string(),
        Some(message.thread_id),
        follow_ups,
    )
}

fn report_is_gap(message: &ThreadMessage, report: &crate::opendata::FetchReport) -> bool {
    let evidence_count = message
        .grounding
        .as_ref()
        .map_or(0, |answer| answer.cards.len());
    evidence_count == 0 && !report.receipts.iter().any(|receipt| receipt.rows > 0)
}

pub fn plan_and_store_terminal(
    database: &Database,
    thread_id: Uuid,
    block: &crate::runtime::terminal::TerminalBlock,
) -> Result<Vec<FollowUp>, String> {
    let context = context::TurnContext::terminal(thread_id, block);
    let mut planned = templates::for_terminal(
        &context,
        &block.canonical.canonical_text,
        &block.output.columns,
        block.output.chart.is_some(),
    );
    floor::fill_context(&mut planned, &context);
    let planned = rank::select(database, Some(thread_id), planned)?;
    validate(&planned)?;
    store(
        database,
        "terminal_block",
        &context.anchor_id,
        Some(thread_id),
        &planned,
    )?;
    Ok(planned)
}

pub fn plan_and_store_run_step(
    database: &Database,
    thread_id: Option<Uuid>,
    step: &crate::runtime::run::PersistedRunStep,
) -> Result<Vec<FollowUp>, String> {
    let context = context::TurnContext::run_step(thread_id, step);
    let mut planned = templates::for_run_step(&context);
    floor::fill_context(&mut planned, &context);
    let planned = rank::select(database, thread_id, planned)?;
    validate(&planned)?;
    store(
        database,
        "run_step",
        &context.anchor_id,
        thread_id,
        &planned,
    )?;
    Ok(planned)
}

pub fn plan_and_store(
    database: &Database,
    thread_id: Option<Uuid>,
    anchor: &FollowUpAnchor,
) -> Result<Vec<FollowUp>, String> {
    match anchor {
        FollowUpAnchor::Message { message_id } => {
            let thread_id =
                thread_id.ok_or_else(|| "thread id is required for a message anchor".to_owned())?;
            let message = crate::runtime::threads::messages(database, thread_id)
                .map_err(|error| error.to_string())?
                .into_iter()
                .find(|message| message.id == *message_id)
                .ok_or_else(|| "follow-up anchor message was not found".to_owned())?;
            plan_and_store_message(database, &message)
        }
        FollowUpAnchor::Start => {
            let anchor_id = thread_id.map_or_else(|| "global".to_owned(), |id| id.to_string());
            let planned = rank::select(database, thread_id, floor::for_start(&anchor_id))?;
            validate(&planned)?;
            store(database, "start", &anchor_id, thread_id, &planned)?;
            Ok(planned)
        }
        FollowUpAnchor::TerminalBlock { block_id } => {
            let thread_id = thread_id
                .ok_or_else(|| "thread id is required for a terminal anchor".to_owned())?;
            let block = crate::runtime::terminal::list_blocks(database, thread_id)
                .map_err(|error| error.to_string())?
                .into_iter()
                .find(|block| block.id == *block_id)
                .ok_or_else(|| "terminal block was not found".to_owned())?;
            plan_and_store_terminal(database, thread_id, &block)
        }
        FollowUpAnchor::RunStep { step_id } => {
            let step = crate::runtime::run::get_step(database, *step_id)
                .map_err(|error| error.to_string())?
                .ok_or_else(|| "run step was not found".to_owned())?;
            let run = crate::runtime::run::get(database, step.run_id)
                .map_err(|error| error.to_string())?
                .ok_or_else(|| "run was not found".to_owned())?;
            plan_and_store_run_step(database, run.thread_id.or(thread_id), &step)
        }
        FollowUpAnchor::Artifact { artifact_id } => {
            let artifact = crate::skills::store::get(database, *artifact_id)
                .map_err(|error| error.to_string())?;
            let (composed, is_revision) = database
                .with_connection(|connection| {
                    connection.query_row(
                        "SELECT document_template IS NOT NULL, parent_artifact_id IS NOT NULL
                         FROM artifacts WHERE id=?1",
                        [artifact_id.to_string()],
                        |row| Ok((row.get::<_, bool>(0)?, row.get::<_, bool>(1)?)),
                    )
                })
                .map_err(|error| error.to_string())?;
            let context = if composed {
                context::TurnContext::document(&artifact, is_revision)
            } else {
                context::TurnContext::skill(&artifact)
            };
            let mut planned = if composed {
                templates::for_document(&context)
            } else {
                templates::for_skill(&context)
            };
            floor::fill_context(&mut planned, &context);
            let planned = rank::select(database, context.thread_id, planned)?;
            validate(&planned)?;
            store(
                database,
                "artifact",
                &context.anchor_id,
                context.thread_id,
                &planned,
            )?;
            Ok(planned)
        }
    }
}

pub fn load_message(database: &Database, message_id: Uuid) -> Result<Vec<FollowUp>, String> {
    load_anchor(database, "message", &message_id.to_string())
}

pub(crate) fn load_message_from_connection(
    connection: &rusqlite::Connection,
    message_id: Uuid,
) -> Result<Vec<FollowUp>, rusqlite::Error> {
    let anchor_id = message_id.to_string();
    let epoch = connection
        .query_row(
            "SELECT MAX(data_epoch) FROM follow_ups WHERE anchor_kind='message' AND anchor_id=?1",
            params![anchor_id],
            |row| row.get::<_, Option<i64>>(0),
        )?
        .unwrap_or_default();
    let mut statement = connection.prepare(
        "SELECT payload FROM follow_ups
         WHERE anchor_kind='message' AND anchor_id=?1 AND data_epoch=?2 ORDER BY ordinal",
    )?;
    statement
        .query_map(params![message_id.to_string(), epoch], |row| {
            row.get::<_, String>(0)
        })?
        .map(|payload| {
            let payload = payload?;
            serde_json::from_str(&payload).map_err(|error| {
                rusqlite::Error::FromSqlConversionFailure(
                    0,
                    rusqlite::types::Type::Text,
                    Box::new(error),
                )
            })
        })
        .collect()
}

pub fn run(
    database: &Database,
    thread_id: Uuid,
    follow_up_id: &str,
) -> Result<ActionOutcome, String> {
    let (follow_up, action) = resolve(database, thread_id, follow_up_id)?;
    Ok(match action {
        FollowUpAction::Open { surface } => ActionOutcome::Navigate { surface },
        FollowUpAction::Next { action } => ActionOutcome::Next { action },
        _ => ActionOutcome::Unavailable {
            message: format!(
                "{} is not available from this surface yet.",
                follow_up.label
            ),
        },
    })
}

/// Execute a planned action through deterministic local services.
///
/// The desktop command layer owns the live model and connector
/// integrations. The never-stuck evaluator uses this entry point instead: model
/// turns are replaced with an explicit evidence gap, while local terminal,
/// skill, and document actions use their production implementations.
pub fn run_for_evaluation(
    database: &Database,
    app_data_dir: &std::path::Path,
    thread_id: Uuid,
    follow_up_id: &str,
) -> Result<ActionOutcome, String> {
    let (follow_up, action) = resolve(database, thread_id, follow_up_id)?;
    match action {
        FollowUpAction::Open { surface } => Ok(ActionOutcome::Navigate { surface }),
        FollowUpAction::Next { action } => Ok(ActionOutcome::Next { action }),
        FollowUpAction::Terminal { command } => {
            crate::runtime::threads::append_suggested_message(
                database,
                thread_id,
                &follow_up.label,
            )
            .map_err(|error| error.to_string())?;
            let block = crate::runtime::terminal::execute_and_persist(
                database,
                thread_id,
                &follow_up.label,
                &command,
            )
            .map_err(|error| error.to_string())?;
            Ok(ActionOutcome::Terminal { block })
        }
        FollowUpAction::RunSkill {
            skill_id,
            request,
            params,
        } => {
            crate::runtime::threads::append_suggested_message(
                database,
                thread_id,
                &follow_up.label,
            )
            .map_err(|error| error.to_string())?;
            let mut plan = crate::skills::plan::plan(database, thread_id, &skill_id, &request)
                .map_err(|error| error.to_string())?;
            plan.parameters = params;
            Ok(ActionOutcome::PlanToConfirm { plan })
        }
        FollowUpAction::ComposeDocument {
            template,
            scope,
            formats,
        } => {
            crate::runtime::threads::append_suggested_message(
                database,
                thread_id,
                &follow_up.label,
            )
            .map_err(|error| error.to_string())?;
            let source = match scope {
                crate::contracts::DocumentScope::Artifact { artifact_id } => {
                    crate::skills::store::get(database, artifact_id)
                        .map_err(|error| error.to_string())?
                }
                crate::contracts::DocumentScope::TerminalBlock { block_id } => {
                    crate::commands::persist_terminal_document_source(
                        database,
                        app_data_dir,
                        thread_id,
                        block_id,
                    )?
                }
                _ => crate::commands::persist_thread_document_source(
                    database,
                    app_data_dir,
                    thread_id,
                    None,
                )?,
            };
            let mut options = crate::documents::compose::default_options(template);
            if database.active_workspace() == crate::contracts::WorkspaceId::Sample {
                options.sample = true;
                options.classification = "SAMPLE — FICTIONAL DATA".into();
            }
            let request = crate::documents::job::DocumentRequest {
                template,
                scope: crate::contracts::DocumentScope::Artifact {
                    artifact_id: source.id,
                },
                depth: options.depth,
                formats,
                options,
                improve_wording: false,
                target_node_id: None,
            };
            let result = crate::documents::job::execute_deterministic(
                database,
                app_data_dir,
                &source,
                &request,
            )
            .map_err(|error| error.to_string())?;
            Ok(ActionOutcome::Artifacts {
                artifacts: result.artifacts,
            })
        }
        FollowUpAction::ReviseDocument {
            artifact_id,
            change,
        } => {
            crate::runtime::threads::append_suggested_message(
                database,
                thread_id,
                &follow_up.label,
            )
            .map_err(|error| error.to_string())?;
            let previous = crate::skills::store::get(database, artifact_id)
                .map_err(|error| error.to_string())?;
            let composed = crate::skills::store::composition(app_data_dir, &previous)
                .map_err(|error| error.to_string())?
                .ok_or_else(|| "this artifact is not a composed document".to_owned())?;
            let artifact = crate::skills::execute::revise_document(
                database,
                app_data_dir,
                &previous,
                &composed,
                change,
            )
            .map_err(|error| error.to_string())?;
            Ok(ActionOutcome::Artifacts {
                artifacts: vec![artifact],
            })
        }
        FollowUpAction::Ask { .. } | FollowUpAction::Retry { .. } => {
            mock_model_gap(database, thread_id, &follow_up.label)
        }
        FollowUpAction::FetchDataset { .. } => Ok(ActionOutcome::Unavailable {
            message: "The offline evaluator cannot perform a network dataset fetch; import or use cached data."
                .into(),
        }),
        FollowUpAction::Surveillance { step } => {
            use crate::contracts::SurveillanceAction;

            match step {
                SurveillanceAction::Export => Ok(ActionOutcome::Navigate {
                    surface: crate::contracts::Surface::CreateReport { entity_id: None },
                }),
                SurveillanceAction::Replay => {
                    let run = crate::runtime::preflight::latest_for_thread(database, thread_id)
                        .map_err(|error| error.to_string())?
                        .ok_or_else(|| "There is no surveillance run to replay yet.".to_owned())?;
                    let run = crate::runtime::run::replay_pinned(database, run.id)
                        .map_err(|error| error.to_string())?;
                    Ok(ActionOutcome::Run { run })
                }
                SurveillanceAction::Preflight
                | SurveillanceAction::Detect
                | SurveillanceAction::Review => {
                    let run = crate::runtime::preflight::latest_for_thread(database, thread_id)
                        .map_err(|error| error.to_string())?
                        .map_or_else(
                            || crate::runtime::preflight::run_for_thread(database, thread_id),
                            Ok,
                        )
                        .map_err(|error| error.to_string())?;
                    Ok(ActionOutcome::Run { run })
                }
            }
        }
    }
}

fn mock_model_gap(
    database: &Database,
    thread_id: Uuid,
    label: &str,
) -> Result<ActionOutcome, String> {
    let user = crate::runtime::threads::append_suggested_message(database, thread_id, label)
        .map_err(|error| error.to_string())?;
    let mut assistant = crate::runtime::threads::append_contextual_message(
        database,
        thread_id,
        "The deterministic evaluator did not invent evidence for this model-backed request. Use the available local source and coverage actions to continue.",
        crate::contracts::ResponseContext {
            mode: crate::contracts::QuestionMode::Research,
            discovery: None,
        },
    )
    .map_err(|error| error.to_string())?;
    let follow_ups = plan_and_store_message(database, &assistant)?;
    assistant.follow_ups = follow_ups.clone();
    Ok(ActionOutcome::Turn {
        turn: Box::new(crate::contracts::ConversationTurn {
            user,
            assistant,
            source_count: 0,
            data_freshness: Vec::new(),
            warning: Some("Mock model returned an explicit evidence gap.".into()),
            grounding: None,
            artifacts: Vec::new(),
            follow_ups,
        }),
    })
}

pub fn resolve(
    database: &Database,
    thread_id: Uuid,
    follow_up_id: &str,
) -> Result<(FollowUp, FollowUpAction), String> {
    let follow_up = database
        .with_connection(|connection| {
            connection
                .query_row(
                    "SELECT payload FROM follow_ups
                     WHERE id = ?1 AND thread_id = ?2
                     ORDER BY data_epoch DESC, created_at DESC LIMIT 1",
                    params![follow_up_id, thread_id.to_string()],
                    |row| row.get::<_, String>(0),
                )
                .optional()
        })
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "follow-up was not found for this thread".to_owned())?;
    let follow_up: FollowUp =
        serde_json::from_str(&follow_up).map_err(|error| error.to_string())?;
    let action = match &follow_up.readiness {
        FollowUpReadiness::Unlockable { unlock, .. } => (**unlock).clone(),
        FollowUpReadiness::NeedsModel => {
            return Err("Needs a model. Configure one in Model settings.".into());
        }
        FollowUpReadiness::Ready { .. } => follow_up.action.clone(),
    };
    Ok((follow_up, action))
}

pub fn record_event(
    database: &Database,
    follow_up_id: &str,
    thread_id: Option<Uuid>,
    event: FollowUpEvent,
) -> Result<(), String> {
    let event = serde_json::to_value(event)
        .map_err(|error| error.to_string())?
        .as_str()
        .ok_or_else(|| "follow-up event did not serialize as text".to_owned())?
        .to_owned();
    database
        .with_connection(|connection| {
            connection.execute(
                "INSERT INTO follow_up_events(id,follow_up_id,thread_id,event,at)
                 VALUES(?1,?2,?3,?4,?5)",
                params![
                    Uuid::new_v4().to_string(),
                    follow_up_id,
                    thread_id.map(|id| id.to_string()),
                    event,
                    Utc::now().to_rfc3339(),
                ],
            )?;
            Ok(())
        })
        .map_err(|error| error.to_string())
}

pub fn bump_data_epoch(database: &Database) -> Result<i64, String> {
    database
        .with_connection(|connection| {
            connection.execute("UPDATE data_epoch SET value=value+1 WHERE id=1", [])?;
            connection.query_row("SELECT value FROM data_epoch WHERE id=1", [], |row| {
                row.get(0)
            })
        })
        .map_err(|error| error.to_string())
}

pub(crate) fn build(
    anchor_id: &str,
    label: &str,
    detail: &str,
    category: FollowUpCategory,
    action: FollowUpAction,
    readiness: FollowUpReadiness,
    cost: FollowUpCost,
    template_id: &str,
) -> FollowUp {
    let canonical = serde_json::to_vec(&action).expect("follow-up actions are serializable");
    let mut digest = Sha256::new();
    digest.update(canonical);
    digest.update(anchor_id.as_bytes());
    let digest = digest.finalize();
    let id = digest[..8]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    FollowUp {
        id,
        label: copy::bounded(label, 48),
        detail: copy::bounded(detail, 160),
        category,
        action,
        readiness,
        cost,
        template_id: template_id.into(),
    }
}

fn current_epoch(database: &Database) -> Result<i64, String> {
    database
        .with_connection(|connection| {
            connection.query_row("SELECT value FROM data_epoch WHERE id=1", [], |row| {
                row.get(0)
            })
        })
        .map_err(|error| error.to_string())
}

fn store(
    database: &Database,
    anchor_kind: &str,
    anchor_id: &str,
    thread_id: Option<Uuid>,
    follow_ups: &[FollowUp],
) -> Result<(), String> {
    let epoch = current_epoch(database)?;
    database
        .with_connection(|connection| {
            let transaction = connection.transaction()?;
            // Replanning can happen without a data-epoch change (for example,
            // when a FetchReport is rebound from the user turn to the assistant
            // turn). Preserve prior epochs, but replace this epoch's set as one
            // atomic snapshot so removed candidates cannot leak back on reload.
            transaction.execute(
                "DELETE FROM follow_ups
                 WHERE anchor_kind=?1 AND anchor_id=?2 AND data_epoch=?3",
                params![anchor_kind, anchor_id, epoch],
            )?;
            for (ordinal, follow_up) in follow_ups.iter().enumerate() {
                let payload = serde_json::to_string(follow_up)
                    .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
                transaction.execute(
                    "INSERT INTO follow_ups(
                       id,anchor_kind,anchor_id,thread_id,ordinal,payload,data_epoch,created_at
                     ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)
                     ON CONFLICT(anchor_kind,anchor_id,id,data_epoch) DO UPDATE SET
                       ordinal=excluded.ordinal,payload=excluded.payload",
                    params![
                        follow_up.id,
                        anchor_kind,
                        anchor_id,
                        thread_id.map(|id| id.to_string()),
                        ordinal as i64,
                        payload,
                        epoch,
                        Utc::now().to_rfc3339(),
                    ],
                )?;
            }
            transaction.commit()
        })
        .map_err(|error| error.to_string())
}

fn load_anchor(
    database: &Database,
    anchor_kind: &str,
    anchor_id: &str,
) -> Result<Vec<FollowUp>, String> {
    database
        .with_connection(|connection| {
            let epoch = connection
                .query_row(
                    "SELECT MAX(data_epoch) FROM follow_ups WHERE anchor_kind=?1 AND anchor_id=?2",
                    params![anchor_kind, anchor_id],
                    |row| row.get::<_, Option<i64>>(0),
                )?
                .unwrap_or_default();
            let mut statement = connection.prepare(
                "SELECT payload FROM follow_ups
                 WHERE anchor_kind=?1 AND anchor_id=?2 AND data_epoch=?3 ORDER BY ordinal",
            )?;
            statement
                .query_map(params![anchor_kind, anchor_id, epoch], |row| {
                    row.get::<_, String>(0)
                })?
                .map(|payload| {
                    let payload = payload?;
                    serde_json::from_str(&payload).map_err(|error| {
                        rusqlite::Error::FromSqlConversionFailure(
                            0,
                            rusqlite::types::Type::Text,
                            Box::new(error),
                        )
                    })
                })
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|error| error.to_string())
}

fn validate(follow_ups: &[FollowUp]) -> Result<(), String> {
    if follow_ups.len() < 2 {
        return Err("the never-stuck floor must return at least two follow-ups".into());
    }
    if !follow_ups
        .iter()
        .any(|item| matches!(item.readiness, FollowUpReadiness::Ready { .. }))
    {
        return Err("the never-stuck floor must return at least one Ready follow-up".into());
    }
    let mut labels = BTreeSet::new();
    for follow_up in follow_ups {
        if follow_up.label.chars().count() > 48 || follow_up.detail.chars().count() > 160 {
            return Err("follow-up copy exceeds its contract limit".into());
        }
        if !labels.insert(follow_up.label.trim().to_lowercase()) {
            return Err("follow-up labels must be unique within an anchor".into());
        }
        if let FollowUpAction::Ask { text, .. } = &follow_up.action
            && has_unresolved_pointing_word(text)
        {
            return Err("executable follow-up questions must stand on their own".into());
        }
    }
    Ok(())
}

fn has_unresolved_pointing_word(value: &str) -> bool {
    let words = value
        .to_ascii_lowercase()
        .replace(|character: char| !character.is_ascii_alphanumeric(), " ");
    words.split_whitespace().any(|word| {
        matches!(
            word,
            "this" | "that" | "it" | "its" | "these" | "those" | "them" | "they"
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contracts::{ResponseContext, ThreadMessageRole};

    fn message() -> ThreadMessage {
        ThreadMessage {
            id: Uuid::new_v4(),
            thread_id: Uuid::new_v4(),
            role: ThreadMessageRole::Assistant,
            content: "Ready".into(),
            grounding: None,
            response_context: Some(ResponseContext {
                mode: crate::contracts::QuestionMode::Research,
                discovery: None,
            }),
            follow_ups: Vec::new(),
            via_follow_up: false,
            created_at: Utc::now(),
        }
    }

    #[test]
    fn fresh_offline_floor_is_never_stuck() {
        let mut message = message();
        message.content = "No evidence".into();
        let probes = probe::ProbeSnapshot::default();
        let mut planned = templates::for_message(&message, &probes);
        floor::fill_context(&mut planned, &context::TurnContext::message(&message));
        validate(&planned).unwrap();
        assert!(planned.len() >= 2);
        assert!(
            planned
                .iter()
                .any(|item| { matches!(item.readiness, FollowUpReadiness::Ready { .. }) })
        );
        assert!(planned.iter().all(|item| {
            !item
                .label
                .chars()
                .any(|character| character.is_ascii_digit())
        }));
    }

    #[test]
    fn ids_are_stable_for_the_same_anchor_and_action() {
        let one = floor::for_start("start");
        let two = floor::for_start("start");
        assert_eq!(one, two);
    }

    #[test]
    fn catalogue_labels_never_introduce_unresolved_digits() {
        let message = message();
        let contexts = [
            context::TurnContext {
                anchor_id: "answer".into(),
                thread_id: Some(message.thread_id),
                kind: context::AnchorKind::Answer,
                subject: context::Subject {
                    entities: vec![context::EntitySubject {
                        id: "company".into(),
                        name: "Meridian Materials".into(),
                    }],
                    metrics: vec!["revenue".into()],
                    periods: vec!["FY2024".into()],
                },
                verified_cards: 4,
                terminal_rows: 0,
                failed: false,
                is_revision: false,
            },
            context::TurnContext {
                anchor_id: Uuid::new_v4().to_string(),
                thread_id: Some(message.thread_id),
                kind: context::AnchorKind::Terminal,
                subject: context::Subject::default(),
                verified_cards: 0,
                terminal_rows: 12,
                failed: false,
                is_revision: false,
            },
            context::TurnContext {
                anchor_id: Uuid::new_v4().to_string(),
                thread_id: Some(message.thread_id),
                kind: context::AnchorKind::Document,
                subject: context::Subject::default(),
                verified_cards: 0,
                terminal_rows: 0,
                failed: false,
                is_revision: false,
            },
            context::TurnContext {
                anchor_id: "run".into(),
                thread_id: Some(message.thread_id),
                kind: context::AnchorKind::RunStep,
                subject: context::Subject::default(),
                verified_cards: 0,
                terminal_rows: 0,
                failed: false,
                is_revision: false,
            },
        ];
        let probes = probe::ProbeSnapshot {
            peers: 3,
            ..probe::ProbeSnapshot::default()
        };
        let mut catalogue = floor::for_start("start");
        catalogue.extend(templates::for_context(&contexts[0], &probes, &message));
        catalogue.extend(templates::for_terminal(&contexts[1], "", &[], false));
        catalogue.extend(templates::for_document(&contexts[2]));
        catalogue.extend(templates::for_run_step(&contexts[3]));
        assert!(catalogue.len() >= 15);
        assert!(catalogue.iter().all(|follow_up| {
            !follow_up
                .label
                .chars()
                .any(|character| character.is_ascii_digit())
        }));
    }

    #[test]
    fn planner_is_exhaustive_across_anchor_kinds_and_availability_bits() {
        let database = Database::open_in_memory().unwrap();
        let message = message();
        let anchor_kinds = [
            context::AnchorKind::Answer,
            context::AnchorKind::Gap,
            context::AnchorKind::General,
            context::AnchorKind::Error,
            context::AnchorKind::Terminal,
            context::AnchorKind::Skill,
            context::AnchorKind::Document,
            context::AnchorKind::RunStep,
        ];
        for kind in anchor_kinds {
            for availability in 0_u8..64 {
                let local_facts = availability & 0b00_0001 != 0;
                let documents = availability & 0b00_0010 != 0;
                let workbook = availability & 0b00_0100 != 0;
                let watchlist = availability & 0b00_1000 != 0;
                let _online = availability & 0b01_0000 != 0;
                let model = availability & 0b10_0000 != 0;
                let probes = probe::ProbeSnapshot {
                    series_periods: usize::from(local_facts) * 3,
                    metric_alternatives: usize::from(local_facts) * 2,
                    metric_alternative: local_facts.then(|| "net_income".into()),
                    sources: usize::from(documents) * 2,
                    peers: usize::from(watchlist) * 2,
                    documents: usize::from(documents) * 2 + usize::from(workbook),
                    thread_artifacts: usize::from(workbook),
                    has_document_artifact: documents && model,
                    watched: watchlist,
                };
                let context = context::TurnContext {
                    anchor_id: if matches!(
                        kind,
                        context::AnchorKind::Skill
                            | context::AnchorKind::Terminal
                            | context::AnchorKind::Document
                            | context::AnchorKind::Error
                    ) {
                        Uuid::new_v4().to_string()
                    } else {
                        format!("anchor-{kind:?}-{availability}")
                    },
                    thread_id: None,
                    kind,
                    subject: context::Subject {
                        entities: vec![context::EntitySubject {
                            id: "company".into(),
                            name: "Meridian Materials".into(),
                        }],
                        metrics: vec!["revenue".into()],
                        periods: vec!["FY2024".into()],
                    },
                    verified_cards: 4,
                    terminal_rows: if kind == context::AnchorKind::Terminal {
                        12
                    } else {
                        0
                    },
                    failed: kind == context::AnchorKind::Error,
                    is_revision: false,
                };
                let build_plan = || {
                    let mut planned = match context.kind {
                        context::AnchorKind::Answer
                        | context::AnchorKind::Gap
                        | context::AnchorKind::General
                        | context::AnchorKind::Error => {
                            templates::for_context(&context, &probes, &message)
                        }
                        context::AnchorKind::Terminal => {
                            templates::for_terminal(&context, "", &[], false)
                        }
                        context::AnchorKind::Skill => templates::for_skill(&context),
                        context::AnchorKind::Document => templates::for_document(&context),
                        context::AnchorKind::RunStep => templates::for_run_step(&context),
                    };
                    floor::fill_context(&mut planned, &context);
                    rank::select(&database, None, planned).unwrap()
                };
                let first = build_plan();
                let second = build_plan();
                validate(&first).unwrap();
                assert_eq!(first, second, "{kind:?} availability mask {availability}");
                assert!(matches!(
                    first[0].readiness,
                    FollowUpReadiness::Ready { .. }
                ));
                assert!(first.iter().all(|item| item.label.chars().count() <= 48));
                assert!(first.iter().all(|item| item.detail.chars().count() <= 160));
                assert!(first.iter().all(|item| {
                    !item
                        .label
                        .chars()
                        .any(|character| character.is_ascii_digit())
                }));
                if kind == context::AnchorKind::Error {
                    assert!(
                        first
                            .iter()
                            .any(|item| matches!(item.action, FollowUpAction::Retry { .. }))
                    );
                }
            }
        }
    }
}
