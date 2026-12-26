use chrono::Utc;
use rusqlite::{OptionalExtension, params};
use serde::{Serialize, de::DeserializeOwned};
use uuid::Uuid;

use crate::{
    contracts::{
        ContextTrace, EntityOrigin, EntityRef, FocusState, Intent, MessageContextDetails,
        QuestionMode, ResolvedTurn, Slot, SlotSource, SubjectState, ThreadContextView,
        ThreadMessage, ThreadState, TurnDigest, TurnOutcome,
    },
    index::database::Database,
};

pub fn current(database: &Database, thread_id: Uuid) -> Result<ThreadState, String> {
    database
        .with_connection(|connection| {
            connection
                .query_row(
                    "SELECT state_json FROM thread_state_versions
                     WHERE thread_id=?1 ORDER BY version DESC LIMIT 1",
                    [thread_id.to_string()],
                    |row| row.get::<_, String>(0),
                )
                .optional()
        })
        .map_err(|error| error.to_string())?
        .map(|encoded| serde_json::from_str(&encoded).map_err(|error| error.to_string()))
        .transpose()
        .map(|state| state.unwrap_or_default())
}

pub fn view(database: &Database, thread_id: Uuid) -> Result<ThreadContextView, String> {
    Ok(ThreadContextView {
        state: current(database, thread_id)?,
        latest_resolution: resolution_for_thread(database, thread_id)?,
    })
}

pub fn set_pins(
    database: &Database,
    thread_id: Uuid,
    mut pins: SubjectState,
) -> Result<ThreadContextView, String> {
    fn normalize<T>(slots: &mut [Slot<T>]) {
        for slot in slots {
            slot.source = SlotSource::Pinned;
            slot.salience = 3;
        }
    }
    normalize(&mut pins.entities);
    normalize(&mut pins.metrics);
    normalize(&mut pins.periods);
    normalize(&mut pins.countries);
    normalize(&mut pins.concepts);

    let mut state = current(database, thread_id)?;
    state.pins = pins;
    state.version = state.version.saturating_add(1).max(1);
    persist(database, thread_id, &state)?;
    view(database, thread_id)
}

pub fn save_resolution(
    database: &Database,
    message_id: Uuid,
    resolution: &ResolvedTurn,
) -> Result<(), String> {
    let encoded = serde_json::to_string(resolution).map_err(|error| error.to_string())?;
    database
        .with_connection(|connection| {
            connection.execute(
                "INSERT OR IGNORE INTO thread_message_resolution(message_id,resolution_json,created_at)
                 VALUES(?1,?2,?3)",
                params![message_id.to_string(), encoded, Utc::now().timestamp()],
            )?;
            Ok(())
        })
        .map_err(|error| error.to_string())
}

pub fn resolution(database: &Database, message_id: Uuid) -> Result<Option<ResolvedTurn>, String> {
    database
        .with_connection(|connection| {
            connection
                .query_row(
                    "SELECT resolution_json FROM thread_message_resolution WHERE message_id=?1",
                    [message_id.to_string()],
                    |row| row.get::<_, String>(0),
                )
                .optional()
        })
        .map_err(|error| error.to_string())?
        .map(|encoded| serde_json::from_str(&encoded).map_err(|error| error.to_string()))
        .transpose()
}

pub fn resolution_for_thread(
    database: &Database,
    thread_id: Uuid,
) -> Result<Option<ResolvedTurn>, String> {
    database
        .with_connection(|connection| {
            connection
                .query_row(
                    "SELECT resolution.resolution_json
                     FROM thread_message_resolution resolution
                     JOIN thread_messages message ON message.id=resolution.message_id
                     WHERE message.thread_id=?1 ORDER BY message.ordinal DESC LIMIT 1",
                    [thread_id.to_string()],
                    |row| row.get::<_, String>(0),
                )
                .optional()
        })
        .map_err(|error| error.to_string())?
        .map(|encoded| serde_json::from_str(&encoded).map_err(|error| error.to_string()))
        .transpose()
}

pub fn store_context_trace(
    database: &Database,
    thread_id: Uuid,
    trace: &ContextTrace,
) -> Result<(), String> {
    let encoded = serde_json::to_string(trace).map_err(|error| error.to_string())?;
    database
        .with_connection(|connection| {
            connection.execute(
                "UPDATE conversation_turns SET context_trace=?2
                 WHERE user_message_id=(
                   SELECT user_message_id FROM conversation_turns
                   WHERE thread_id=?1 AND state='pending' ORDER BY started_at DESC LIMIT 1
                 )",
                params![thread_id.to_string(), encoded],
            )?;
            Ok(())
        })
        .map_err(|error| error.to_string())
}

pub fn context_trace(
    database: &Database,
    message_id: Uuid,
) -> Result<Option<ContextTrace>, String> {
    database
        .with_connection(|connection| {
            connection
                .query_row(
                    "SELECT trace_json FROM thread_message_context_trace WHERE message_id=?1",
                    [message_id.to_string()],
                    |row| row.get::<_, String>(0),
                )
                .optional()
        })
        .map_err(|error| error.to_string())?
        .map(|encoded| serde_json::from_str(&encoded).map_err(|error| error.to_string()))
        .transpose()
}

pub fn message_details(
    database: &Database,
    message_id: Uuid,
) -> Result<MessageContextDetails, String> {
    let user_message_id = database
        .with_connection(|connection| {
            connection
                .query_row(
                    "SELECT user_message_id FROM conversation_turns WHERE assistant_message_id=?1",
                    [message_id.to_string()],
                    |row| row.get::<_, String>(0),
                )
                .optional()
        })
        .map_err(|error| error.to_string())?
        .and_then(|id| Uuid::parse_str(&id).ok())
        .unwrap_or(message_id);
    Ok(MessageContextDetails {
        resolution: resolution(database, user_message_id)?,
        trace: context_trace(database, message_id)?,
    })
}

pub fn complete(
    database: &Database,
    user_message_id: Uuid,
    assistant: &ThreadMessage,
) -> Result<ThreadState, String> {
    let Some(resolved) = resolution(database, user_message_id)? else {
        return current(database, assistant.thread_id);
    };
    database
        .with_connection(|connection| {
            if let Some(trace) = connection
                .query_row(
                    "SELECT context_trace FROM conversation_turns WHERE user_message_id=?1",
                    [user_message_id.to_string()],
                    |row| row.get::<_, Option<String>>(0),
                )?
            {
                connection.execute(
                    "INSERT OR IGNORE INTO thread_message_context_trace(message_id,trace_json,created_at)
                     VALUES(?1,?2,?3)",
                    params![assistant.id.to_string(), trace, Utc::now().timestamp()],
                )?;
            }
            Ok(())
        })
        .map_err(|error| error.to_string())?;
    let mut state = current(database, assistant.thread_id)?;
    let mode = assistant
        .response_context
        .as_ref()
        .map(|context| context.mode)
        .unwrap_or_else(|| {
            if assistant.grounding.is_some() {
                QuestionMode::Research
            } else {
                QuestionMode::General
            }
        });
    let cards = assistant
        .grounding
        .as_ref()
        .map_or(&[][..], |grounding| grounding.cards.as_slice());
    let outcome = match mode {
        QuestionMode::General | QuestionMode::Discovery => TurnOutcome::General,
        QuestionMode::Clarification => TurnOutcome::Clarified,
        QuestionMode::Research if cards.is_empty() => TurnOutcome::Gap,
        QuestionMode::Research => TurnOutcome::Answered { cards: cards.len() },
    };

    let carried = resolved
        .carried
        .iter()
        .map(|slot| slot.value.to_ascii_lowercase())
        .collect::<std::collections::BTreeSet<_>>();
    let comparative = resolved.frame.intent == Intent::Compare;
    let typed_entities = resolved
        .frame
        .entities
        .iter()
        .filter(|name| !carried.contains(&name.to_ascii_lowercase()))
        .cloned()
        .collect::<Vec<_>>();
    if !typed_entities.is_empty() && !comparative {
        state.subject.entities.clear();
    }
    for name in typed_entities {
        upsert(
            &mut state.subject.entities,
            EntityRef {
                id: catalogue_id(database, &name)?,
                name,
                origin: EntityOrigin::User,
            },
            SlotSource::Typed,
            user_message_id,
        );
    }
    for metric in resolved.frame.metrics.iter().map(metric_name) {
        if !carried.contains(&metric.to_ascii_lowercase()) {
            upsert(
                &mut state.subject.metrics,
                metric,
                SlotSource::Typed,
                user_message_id,
            );
        }
    }
    for period in &resolved.frame.periods {
        if !carried.contains(&period.to_ascii_lowercase()) {
            upsert(
                &mut state.subject.periods,
                period.clone(),
                SlotSource::Typed,
                user_message_id,
            );
        }
    }
    for country in &resolved.frame.countries {
        if !carried.contains(&country.to_ascii_lowercase()) {
            upsert(
                &mut state.subject.countries,
                country.clone(),
                SlotSource::Typed,
                user_message_id,
            );
        }
    }
    for concept in &resolved.frame.concepts {
        if !carried.contains(&concept.to_ascii_lowercase()) {
            upsert(
                &mut state.subject.concepts,
                concept.clone(),
                SlotSource::Typed,
                user_message_id,
            );
        }
    }

    if cards.is_empty() {
        decay(&mut state.subject);
    } else {
        let series = cards
            .iter()
            .filter(|card| card.source_kind != crate::contracts::SourceKind::Derived)
            .filter_map(|card| card.series_key.clone())
            .collect::<Vec<_>>();
        for key in &series {
            upsert(
                &mut state.subject.entities,
                EntityRef {
                    id: (!key.entity_id.trim().is_empty()).then(|| key.entity_id.clone()),
                    name: key.entity_name.clone(),
                    origin: EntityOrigin::Evidence,
                },
                SlotSource::Evidence,
                user_message_id,
            );
            upsert(
                &mut state.subject.metrics,
                key.metric.clone(),
                SlotSource::Evidence,
                user_message_id,
            );
            upsert(
                &mut state.subject.periods,
                key.period.clone(),
                SlotSource::Evidence,
                user_message_id,
            );
        }
        state.focus = Some(FocusState {
            message_id: assistant.id,
            cited_card_ids: cards.iter().map(|card| card.id.clone()).collect(),
            series,
        });
    }

    let claims = assistant
        .grounding
        .as_ref()
        .into_iter()
        .flat_map(|grounding| grounding.claims.iter())
        .map(|claim| claim.text.as_str().to_owned())
        .take(4)
        .collect();
    state.turns.push(TurnDigest {
        user_message_id,
        resolved_text: resolved.standalone.clone(),
        mode,
        outcome,
        claims,
    });
    state.version = state.version.saturating_add(1);
    persist(database, assistant.thread_id, &state)?;
    Ok(state)
}

pub fn effective_subject(state: &ThreadState) -> SubjectState {
    let mut subject = state.subject.clone();
    overlay(&mut subject.entities, &state.pins.entities);
    overlay(&mut subject.metrics, &state.pins.metrics);
    overlay(&mut subject.periods, &state.pins.periods);
    overlay(&mut subject.countries, &state.pins.countries);
    overlay(&mut subject.concepts, &state.pins.concepts);
    subject
}

fn persist(database: &Database, thread_id: Uuid, state: &ThreadState) -> Result<(), String> {
    let encoded = serde_json::to_string(state).map_err(|error| error.to_string())?;
    let scope = effective_subject(state)
        .entities
        .first()
        .map(|slot| slot.value.name.clone());
    database
        .with_connection(|connection| {
            let transaction = connection.transaction()?;
            transaction.execute(
                "INSERT INTO thread_state_versions(thread_id,version,state_json,created_at)
                 VALUES(?1,?2,?3,?4)",
                params![
                    thread_id.to_string(),
                    i64::from(state.version),
                    encoded,
                    Utc::now().timestamp()
                ],
            )?;
            if let Some(scope) = scope {
                transaction.execute(
                    "UPDATE threads SET scope=?2 WHERE id=?1",
                    params![thread_id.to_string(), scope],
                )?;
            }
            transaction.commit()?;
            Ok(())
        })
        .map_err(|error| error.to_string())
}

fn catalogue_id(database: &Database, name: &str) -> Result<Option<String>, String> {
    database
        .with_connection(|connection| {
            connection
                .query_row(
                    "SELECT id FROM entities WHERE lower(canonical_name)=lower(?1)
                     LIMIT 1",
                    [name],
                    |row| row.get(0),
                )
                .optional()
        })
        .map_err(|error| error.to_string())
}

fn metric_name(metric: &crate::contracts::MetricId) -> String {
    serde_json::to_value(metric)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_else(|| format!("{metric:?}").to_ascii_lowercase())
}

fn upsert<T>(slots: &mut Vec<Slot<T>>, value: T, source: SlotSource, turn: Uuid)
where
    T: Clone + PartialEq + Serialize + DeserializeOwned,
{
    if let Some(existing) = slots.iter_mut().find(|slot| slot.value == value) {
        existing.salience = 3;
        if priority(source) >= priority(existing.source) {
            existing.source = source;
            existing.turn = turn;
        }
        return;
    }
    slots.push(Slot {
        value,
        source,
        turn,
        salience: 3,
    });
}

fn overlay<T: Clone + PartialEq>(target: &mut Vec<Slot<T>>, pins: &[Slot<T>]) {
    for pin in pins {
        target.retain(|slot| slot.value != pin.value);
        let mut pin = pin.clone();
        pin.source = SlotSource::Pinned;
        pin.salience = 3;
        target.insert(0, pin);
    }
}

fn priority(source: SlotSource) -> u8 {
    match source {
        SlotSource::Evidence => 1,
        SlotSource::Model => 2,
        SlotSource::Carried => 3,
        SlotSource::Typed => 4,
        SlotSource::Pinned => 5,
    }
}

fn decay(subject: &mut SubjectState) {
    fn lower<T>(slots: &mut [Slot<T>]) {
        let only = slots.len() == 1;
        for slot in slots {
            slot.salience = if only {
                slot.salience.saturating_sub(1).max(1)
            } else {
                slot.salience.saturating_sub(1)
            };
        }
    }
    lower(&mut subject.entities);
    lower(&mut subject.metrics);
    lower(&mut subject.periods);
    lower(&mut subject.countries);
    lower(&mut subject.concepts);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contracts::{NewThreadInput, ThreadKind};

    #[test]
    fn state_versions_are_append_only_and_scope_tracks_the_subject() {
        let database = Database::open_in_memory().unwrap();
        let thread = crate::runtime::threads::create(
            &database,
            NewThreadInput {
                title: "Context".into(),
                kind: ThreadKind::View,
                scope: "New analysis".into(),
                period: None,
            },
        )
        .unwrap();
        let turn = Uuid::new_v4();
        let mut state = ThreadState::default();
        state.version = 1;
        upsert(
            &mut state.subject.entities,
            EntityRef {
                id: None,
                name: "Al Kuzama Trading Co.".into(),
                origin: EntityOrigin::User,
            },
            SlotSource::Typed,
            turn,
        );
        persist(&database, thread.id, &state).unwrap();
        assert_eq!(current(&database, thread.id).unwrap(), state);
        assert_eq!(
            crate::runtime::threads::get(&database, thread.id)
                .unwrap()
                .unwrap()
                .scope,
            "Al Kuzama Trading Co."
        );
    }
}
