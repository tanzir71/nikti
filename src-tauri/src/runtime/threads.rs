use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
};

use chrono::{TimeZone, Utc};
use rusqlite::{OptionalExtension, params};
use thiserror::Error;
use uuid::Uuid;

use crate::{
    contracts::{
        EvidenceCard, GroundedAnswer, NewThreadInput, QuestionMode, ResponseContext, SkillDataset,
        ThreadKind, ThreadMessage, ThreadMessageRole, ThreadSummary,
    },
    index::database::{Database, DatabaseError},
};

#[derive(Debug, Error)]
pub enum ThreadError {
    #[error("thread data is invalid: {0}")]
    Invalid(String),
    #[error(transparent)]
    Database(#[from] DatabaseError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversationContext {
    pub text: String,
    pub source_count: usize,
    pub stale_notices: Vec<String>,
}

pub fn list(database: &Database) -> Result<Vec<ThreadSummary>, ThreadError> {
    database
        .with_connection(|connection| {
            let mut statement = connection.prepare(
                "SELECT id, title, kind, pinned, scope, period, updated_at
                 FROM threads
                 WHERE archived_at IS NULL
                 ORDER BY pinned DESC, updated_at DESC, id COLLATE BINARY",
            )?;
            statement
                .query_map(params![], thread_from_row)?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(Into::into)
}

pub fn create(database: &Database, input: NewThreadInput) -> Result<ThreadSummary, ThreadError> {
    let title = bounded_text("title", input.title, 1, 120)?;
    let scope = bounded_text("scope", input.scope, 1, 160)?;
    let period = input
        .period
        .map(|value| bounded_text("period", value, 1, 80))
        .transpose()?;
    let id = Uuid::new_v4();
    let now = Utc
        .timestamp_opt(Utc::now().timestamp(), 0)
        .single()
        .expect("current timestamp is representable");
    let kind = kind_name(input.kind);
    database.with_connection(|connection| {
        connection.execute(
            "INSERT INTO threads (
                id, title, kind, manifest, pinned, scope, period, schedule,
                created_by, created_at, updated_at
             ) VALUES (?1, ?2, ?3, NULL, 0, ?4, ?5, NULL, 'local-user', ?6, ?6)",
            params![id.to_string(), title, kind, scope, period, now.timestamp()],
        )?;
        Ok(())
    })?;
    Ok(ThreadSummary {
        id,
        title,
        kind: input.kind,
        pinned: false,
        scope,
        period,
        updated_at: now,
    })
}

pub fn set_pinned(
    database: &Database,
    thread_id: Uuid,
    pinned: bool,
) -> Result<ThreadSummary, ThreadError> {
    let now = Utc::now().timestamp();
    database
        .with_connection(|connection| {
            let changed = connection.execute(
                "UPDATE threads SET pinned = ?2, updated_at = ?3
                 WHERE id = ?1 AND archived_at IS NULL",
                params![thread_id.to_string(), i64::from(pinned), now],
            )?;
            if changed == 0 {
                return Err(rusqlite::Error::QueryReturnedNoRows);
            }
            connection.query_row(
                "SELECT id, title, kind, pinned, scope, period, updated_at
             FROM threads WHERE id = ?1 AND archived_at IS NULL",
                params![thread_id.to_string()],
                thread_from_row,
            )
        })
        .map_err(Into::into)
}

pub fn get(database: &Database, thread_id: Uuid) -> Result<Option<ThreadSummary>, ThreadError> {
    database
        .with_connection(|connection| {
            connection
                .query_row(
                    "SELECT id, title, kind, pinned, scope, period, updated_at
                     FROM threads WHERE id = ?1 AND archived_at IS NULL",
                    params![thread_id.to_string()],
                    thread_from_row,
                )
                .optional()
        })
        .map_err(Into::into)
}

pub fn messages(database: &Database, thread_id: Uuid) -> Result<Vec<ThreadMessage>, ThreadError> {
    let mut messages = database
        .with_connection(|connection| {
            let mut statement = connection.prepare(
                "SELECT message.id, message.thread_id, message.role,
                        COALESCE(message.display_content, message.content),
                        message.created_at, message.via_follow_up, grounding.grounding,
                        response.mode, response.discovery
                 FROM thread_messages message
                 LEFT JOIN thread_message_grounding grounding ON grounding.message_id = message.id
                 LEFT JOIN thread_message_response response ON response.message_id = message.id
                 WHERE message.thread_id = ?1 ORDER BY message.ordinal",
            )?;
            let mut messages = statement
                .query_map(params![thread_id.to_string()], grounded_message_from_row)?
                .collect::<Result<Vec<_>, _>>()?;
            drop(statement);
            let mut artifact_statement = connection.prepare(
                "SELECT id, dataset FROM artifacts
                 WHERE thread_id = ?1 AND archived_at IS NULL ORDER BY created_at, id",
            )?;
            let artifacts = artifact_statement
                .query_map(params![thread_id.to_string()], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            let mut used_by = BTreeMap::<String, BTreeSet<Uuid>>::new();
            for (artifact_id, payload) in artifacts {
                let artifact_id = parse_uuid(&artifact_id, 0)?;
                let dataset: SkillDataset = serde_json::from_str(&payload).map_err(|error| {
                    rusqlite::Error::FromSqlConversionFailure(
                        1,
                        rusqlite::types::Type::Text,
                        Box::new(error),
                    )
                })?;
                for card in dataset.provenance {
                    used_by
                        .entry(evidence_identity(&card))
                        .or_default()
                        .insert(artifact_id);
                }
            }
            for message in &mut messages {
                message.follow_ups = crate::runtime::follow_ups::load_message_from_connection(
                    connection, message.id,
                )?;
                if let Some(answer) = &mut message.grounding {
                    for card in &mut answer.cards {
                        card.used_by = used_by
                            .get(&evidence_identity(card))
                            .map(|ids| ids.iter().copied().collect())
                            .unwrap_or_default();
                    }
                }
            }
            Ok(messages)
        })
        .map_err(ThreadError::from)?;
    if let Some(message) = messages
        .iter_mut()
        .rev()
        .find(|message| message.role == ThreadMessageRole::Assistant)
    {
        let stale = database.with_connection(|connection| {
            connection.query_row(
                "SELECT
                   (SELECT value FROM data_epoch WHERE id=1) >
                   COALESCE((SELECT MAX(data_epoch) FROM follow_ups
                             WHERE anchor_kind='message' AND anchor_id=?1), -1)",
                [message.id.to_string()],
                |row| row.get::<_, bool>(0),
            )
        })?;
        if stale {
            message.follow_ups =
                crate::runtime::follow_ups::plan_and_store_message(database, message)
                    .map_err(ThreadError::Invalid)?;
        }
    }
    Ok(messages)
}

fn evidence_identity(card: &EvidenceCard) -> String {
    card.citation.as_ref().map_or_else(
        || {
            card.series_key.as_ref().map_or_else(
                || format!("{:?}:{}", card.source_kind, card.label),
                |key| format!("{}:{}:{}", key.entity_id, key.metric, key.period),
            )
        },
        |citation| {
            format!(
                "{:?}:{:?}:{}:{:?}:{}",
                citation.document_id,
                citation.backend_record_id,
                citation.page,
                citation.bbox,
                citation.record_as_of
            )
        },
    )
}

pub fn append_message(
    database: &Database,
    thread_id: Uuid,
    role: ThreadMessageRole,
    content: &str,
) -> Result<ThreadMessage, ThreadError> {
    append_message_record(database, thread_id, role, content, None, None, false)
}

pub fn append_suggested_message(
    database: &Database,
    thread_id: Uuid,
    content: &str,
) -> Result<ThreadMessage, ThreadError> {
    append_message_record(
        database,
        thread_id,
        ThreadMessageRole::User,
        content,
        None,
        None,
        true,
    )
}

pub fn mark_suggested_display(
    database: &Database,
    message_id: Uuid,
    label: &str,
) -> Result<(), ThreadError> {
    let label = bounded_message(label)?;
    database.with_connection(|connection| {
        let changed = connection.execute(
            "UPDATE thread_messages
             SET via_follow_up=1, display_content=?2
             WHERE id=?1 AND role='user'",
            params![message_id.to_string(), label],
        )?;
        if changed == 0 {
            return Err(rusqlite::Error::QueryReturnedNoRows);
        }
        Ok(())
    })?;
    Ok(())
}

/// Store a verified first answer and all its local evidence in the caller's
/// transaction, so the review cannot outlive a failed source check.
pub(crate) fn insert_review(
    tx: &rusqlite::Transaction<'_>,
    thread: &ThreadSummary,
    result: &GroundedAnswer,
    question: &str,
    lead: &str,
) -> rusqlite::Result<()> {
    use crate::models::store::json_error;
    let at = thread.updated_at.timestamp();
    let key = thread.id.to_string();
    tx.execute(
        "INSERT INTO threads(id,title,kind,pinned,scope,period,created_by,created_at,updated_at)
             VALUES(?1,?2,'review',0,?3,?4,'local-user',?5,?5)",
        params![key, thread.title, thread.scope, thread.period, at],
    )?;
    for card in &result.cards {
        if let Some(cite) = &card.citation {
            tx.execute(
                    "INSERT OR IGNORE INTO thread_documents(thread_id,document_id,attached_at) VALUES(?1,?2,?3)",
                    params![key, cite.document_id, at],
                )?;
        }
    }
    let response = Uuid::new_v4().to_string();
    let statement = result
        .claims
        .iter()
        .map(|claim| {
            let mut line = claim.text.as_str().to_owned();
            for (key, value) in &claim.figures {
                line = line.replace(&format!("{{{key}}}"), value);
            }
            line
        })
        .collect::<Vec<_>>()
        .join(" ");
    tx.execute(
        "INSERT INTO thread_messages(id,thread_id,ordinal,role,content,created_at)
             VALUES(?1,?2,0,'user',?3,?4),(?5,?2,1,'assistant',?6,?4)",
        params![
            Uuid::new_v4().to_string(),
            key,
            question,
            at,
            response,
            format!("{lead}{statement}")
        ],
    )?;
    tx.execute(
        "INSERT INTO thread_message_grounding(message_id,grounding,created_at) VALUES(?1,?2,?3)",
        params![
            response,
            serde_json::to_string(&result).map_err(json_error)?,
            at
        ],
    )?;
    Ok(())
}

pub fn append_grounded_message(
    database: &Database,
    thread_id: Uuid,
    content: &str,
    grounding: &GroundedAnswer,
) -> Result<ThreadMessage, ThreadError> {
    append_message_record(
        database,
        thread_id,
        ThreadMessageRole::Assistant,
        content,
        Some(grounding),
        Some(ResponseContext {
            mode: QuestionMode::Research,
            discovery: None,
        }),
        false,
    )
}

pub fn append_contextual_message(
    database: &Database,
    thread_id: Uuid,
    content: &str,
    response_context: ResponseContext,
) -> Result<ThreadMessage, ThreadError> {
    append_message_record(
        database,
        thread_id,
        ThreadMessageRole::Assistant,
        content,
        None,
        Some(response_context),
        false,
    )
}

fn append_message_record(
    database: &Database,
    thread_id: Uuid,
    role: ThreadMessageRole,
    content: &str,
    grounding: Option<&GroundedAnswer>,
    response_context: Option<ResponseContext>,
    via_follow_up: bool,
) -> Result<ThreadMessage, ThreadError> {
    let content = bounded_message(content)?;
    let mut message = ThreadMessage {
        id: Uuid::new_v4(),
        thread_id,
        role,
        content,
        grounding: grounding.cloned(),
        response_context,
        follow_ups: Vec::new(),
        via_follow_up,
        created_at: Utc
            .timestamp_opt(Utc::now().timestamp(), 0)
            .single()
            .expect("current timestamp is representable"),
    };
    database.with_connection(|connection| {
        let transaction = connection.transaction()?;
        let ordinal: i64 = transaction.query_row(
            "SELECT COALESCE(MAX(ordinal), -1) + 1 FROM thread_messages WHERE thread_id = ?1",
            params![thread_id.to_string()],
            |row| row.get(0),
        )?;
        let changed = transaction.execute(
            "INSERT INTO thread_messages (
               id, thread_id, ordinal, role, content, created_at, via_follow_up
             ) SELECT ?1, id, ?3, ?4, ?5, ?6, ?7 FROM threads WHERE id = ?2",
            params![
                message.id.to_string(),
                thread_id.to_string(),
                ordinal,
                message_role_name(role),
                message.content,
                message.created_at.timestamp(),
                i64::from(message.via_follow_up),
            ],
        )?;
        if changed == 0 {
            return Err(rusqlite::Error::QueryReturnedNoRows);
        }
        if let Some(grounding) = grounding {
            let encoded = serde_json::to_string(grounding).map_err(json_to_sql_error)?;
            transaction.execute(
                "INSERT INTO thread_message_grounding (message_id, grounding, created_at)
                 VALUES (?1, ?2, ?3)",
                params![
                    message.id.to_string(),
                    encoded,
                    message.created_at.timestamp(),
                ],
            )?;
        }
        transaction.execute(
            "UPDATE threads SET updated_at = ?2 WHERE id = ?1",
            params![thread_id.to_string(), message.created_at.timestamp()],
        )?;
        if let Some(context) = &message.response_context {
            transaction.execute(
                "INSERT INTO thread_message_response(message_id,mode,discovery) VALUES(?1,?2,?3)",
                params![
                    message.id.to_string(),
                    serde_json::to_value(context.mode)
                        .map_err(json_to_sql_error)?
                        .as_str(),
                    context.discovery.map(|value| serde_json::to_value(value)
                        .unwrap()
                        .as_str()
                        .unwrap()
                        .to_owned())
                ],
            )?;
        }
        transaction.commit()?;
        Ok(())
    })?;
    if message.role == ThreadMessageRole::Assistant {
        message.follow_ups = crate::runtime::follow_ups::plan_and_store_message(database, &message)
            .map_err(ThreadError::Invalid)?;
    }
    Ok(message)
}

pub fn begin_conversation_turn(
    database: &Database,
    thread_id: Uuid,
    message_id: Uuid,
    content: &str,
    deep_research: bool,
) -> Result<(ThreadMessage, Option<ThreadMessage>), ThreadError> {
    let content = bounded_message(content)?;
    let created_at = Utc
        .timestamp_opt(Utc::now().timestamp(), 0)
        .single()
        .expect("current timestamp is representable");
    database
        .with_connection(|connection| {
            let transaction = connection.transaction()?;
            let fallback_title = content.chars().take(80).collect::<String>();
            transaction.execute(
                "INSERT INTO threads (
                    id, title, kind, manifest, pinned, scope, period, schedule,
                    created_by, created_at, updated_at
                 ) VALUES (?1, ?2, 'view', NULL, 0, 'New analysis', NULL, NULL,
                           'local-user', ?3, ?3)
                 ON CONFLICT(id) DO NOTHING",
                params![thread_id.to_string(), fallback_title, created_at.timestamp()],
            )?;
            let existing = transaction
                .query_row(
                    "SELECT id, thread_id, role, content, created_at, via_follow_up
                     FROM thread_messages WHERE id = ?1",
                    params![message_id.to_string()],
                    message_from_row,
                )
                .optional()?;
            let user = if let Some(existing) = existing {
                if existing.thread_id != thread_id
                    || existing.role != ThreadMessageRole::User
                    || existing.content != content
                {
                    return Err(rusqlite::Error::InvalidQuery);
                }
                existing
            } else {
                let ordinal: i64 = transaction.query_row(
                    "SELECT COALESCE(MAX(ordinal), -1) + 1 FROM thread_messages WHERE thread_id = ?1",
                    params![thread_id.to_string()],
                    |row| row.get(0),
                )?;
                let changed = transaction.execute(
                    "INSERT INTO thread_messages (id, thread_id, ordinal, role, content, created_at)
                     SELECT ?1, id, ?3, 'user', ?4, ?5 FROM threads WHERE id = ?2",
                    params![
                        message_id.to_string(),
                        thread_id.to_string(),
                        ordinal,
                        content,
                        created_at.timestamp(),
                    ],
                )?;
                if changed == 0 {
                    return Err(rusqlite::Error::QueryReturnedNoRows);
                }
                ThreadMessage {
                    id: message_id,
                    thread_id,
                    role: ThreadMessageRole::User,
                    content: content.clone(),
                    grounding: None,
                    response_context: None,
                    follow_ups: Vec::new(),
                    via_follow_up: false,
                    created_at,
                }
            };
            let mut assistant = transaction
                .query_row(
                    "SELECT message.id, message.thread_id, message.role, message.content,
                            message.created_at, message.via_follow_up, grounding.grounding,
                            response.mode, response.discovery
                     FROM conversation_turns turn
                     JOIN thread_messages message ON message.id = turn.assistant_message_id
                     LEFT JOIN thread_message_grounding grounding
                       ON grounding.message_id = message.id
                     LEFT JOIN thread_message_response response ON response.message_id = message.id
                     WHERE turn.user_message_id = ?1 AND turn.state = 'completed'",
                    params![message_id.to_string()],
                    grounded_message_from_row,
                )
                .optional()?;
            if let Some(message) = &mut assistant {
                message.follow_ups = crate::runtime::follow_ups::load_message_from_connection(
                    &transaction,
                    message.id,
                )?;
            }
            if assistant.is_none() {
                transaction.execute(
                    "INSERT INTO conversation_turns (
                        user_message_id, thread_id, assistant_message_id, deep_research,
                        state, source_count, freshness, error_message, started_at, completed_at
                     ) VALUES (?1, ?2, NULL, ?3, 'pending', 0, '[]', NULL, ?4, NULL)
                     ON CONFLICT(user_message_id) DO UPDATE SET
                        deep_research = excluded.deep_research,
                        state = 'pending',
                        error_message = NULL,
                        started_at = excluded.started_at,
                        completed_at = NULL",
                    params![
                        message_id.to_string(),
                        thread_id.to_string(),
                        i64::from(deep_research),
                        created_at.timestamp(),
                    ],
                )?;
            }
            transaction.execute(
                "UPDATE threads SET updated_at = ?2 WHERE id = ?1",
                params![thread_id.to_string(), created_at.timestamp()],
            )?;
            transaction.commit()?;
            Ok((user, assistant))
        })
        .map_err(Into::into)
}

pub fn complete_conversation_turn(
    database: &Database,
    user_message_id: Uuid,
    assistant_message_id: Uuid,
    source_count: usize,
    freshness: &str,
) -> Result<(), ThreadError> {
    database.with_connection(|connection| {
        let changed = connection.execute(
            "UPDATE conversation_turns
             SET assistant_message_id = ?2, state = 'completed', source_count = ?3,
                 freshness = ?4, error_message = NULL, completed_at = ?5
             WHERE user_message_id = ?1",
            params![
                user_message_id.to_string(),
                assistant_message_id.to_string(),
                source_count as i64,
                freshness,
                Utc::now().timestamp(),
            ],
        )?;
        if changed == 0 {
            return Err(rusqlite::Error::QueryReturnedNoRows);
        }
        Ok(())
    })?;
    Ok(())
}

pub fn fail_conversation_turn(
    database: &Database,
    user_message_id: Uuid,
    error: &str,
) -> Result<(), ThreadError> {
    let error = error
        .chars()
        .filter(|character| !character.is_control() || *character == ' ')
        .take(1_000)
        .collect::<String>();
    database.with_connection(|connection| {
        connection.execute(
            "UPDATE conversation_turns
             SET state = 'failed', error_message = ?2, completed_at = ?3
             WHERE user_message_id = ?1",
            params![user_message_id.to_string(), error, Utc::now().timestamp()],
        )?;
        Ok(())
    })?;
    Ok(())
}

pub fn conversation_turn_input(
    database: &Database,
    thread_id: Uuid,
    user_message_id: Uuid,
) -> Result<(String, bool), ThreadError> {
    database
        .with_connection(|connection| {
            connection.query_row(
                "SELECT message.content, COALESCE(turn.deep_research, 0)
                 FROM thread_messages message
                 LEFT JOIN conversation_turns turn ON turn.user_message_id = message.id
                 WHERE message.id = ?1 AND message.thread_id = ?2
                   AND message.role = 'user'",
                params![user_message_id.to_string(), thread_id.to_string()],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, bool>(1)?)),
            )
        })
        .map_err(Into::into)
}

pub fn delete(database: &Database, thread_id: Uuid) -> Result<(), ThreadError> {
    database.with_connection(|connection| {
        let now = Utc::now().timestamp();
        let changed = connection.execute(
            "UPDATE threads
             SET archived_at = ?2, pinned = 0, updated_at = ?2
             WHERE id = ?1 AND archived_at IS NULL",
            params![thread_id.to_string(), now],
        )?;
        if changed == 0 {
            return Err(rusqlite::Error::QueryReturnedNoRows);
        }
        Ok(())
    })?;
    Ok(())
}

pub fn conversation_context(
    database: &Database,
    thread_id: Uuid,
    token_budget: usize,
    deep_research: bool,
) -> Result<ConversationContext, ThreadError> {
    database
        .with_connection(|connection| {
            let mut context = String::from("LOCAL CONTEXT AVAILABLE ON THIS DEVICE\n");
            let latest_query = connection
                .query_row(
                    "SELECT content FROM thread_messages
                     WHERE thread_id = ?1 AND role = 'user'
                     ORDER BY ordinal DESC LIMIT 1",
                    params![thread_id.to_string()],
                    |row| row.get::<_, String>(0),
                )
                .optional()?
                .unwrap_or_default();
            if !query_requests_local_context(&latest_query, deep_research) {
                return Ok(ConversationContext {
                    text: String::new(),
                    source_count: 0,
                    stale_notices: Vec::new(),
                });
            }
            let include_documents = deep_research || query_requests_filing_evidence(&latest_query);
            let named = super::resolve_turn::catalogue_names(connection, &latest_query)?;
            let inventory = query_requests_portfolio_inventory(&latest_query);
            let mut mentioned_company_ids = BTreeSet::new();
            let mut entities = connection.prepare(
                "SELECT entity.id, entity.canonical_name, entity.aliases
                 FROM entities entity
                 WHERE entity.in_portfolio = 1
                 ORDER BY canonical_name COLLATE NOCASE",
            )?;
            for row in entities.query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })? {
                let (id, name, entity_aliases) = row?;
                let mentioned = if named.is_empty() {
                    company_matches_query(&name, &latest_query)
                        || aliases_match_query(&entity_aliases, &latest_query)
                } else {
                    named.contains(&name)
                };
                if mentioned || (inventory && named.is_empty()) {
                    let _ = writeln!(context, "Company: {name} [id:{id}]");
                }
                if mentioned {
                    mentioned_company_ids.insert(id);
                }
            }

            let mut facts = connection.prepare(
                "SELECT company_id, canonical_name, metric, period, value, unit,
                        source_document_id, source_page, analyst_source
                 FROM (
                    SELECT fact.company_id, entity.canonical_name, fact.metric, fact.period,
                           fact.value, fact.unit, fact.source_document_id, fact.source_page,
                           fact.analyst_source,
                           ROW_NUMBER() OVER (
                               PARTITION BY fact.company_id
                               ORDER BY fact.period DESC, fact.metric COLLATE NOCASE
                           ) AS company_rank
                    FROM workspace_facts fact
                    JOIN entities entity ON entity.id = fact.company_id
                    WHERE entity.in_portfolio = 1
                 )
                 WHERE company_rank <= 800",
            )?;
            let mut fact_rows = facts
                .query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, Option<String>>(5)?,
                        row.get::<_, String>(6)?,
                        row.get::<_, u32>(7)?,
                        row.get::<_, Option<String>>(8)?,
                    ))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            fact_rows.retain(|row| mentioned_company_ids.contains(&row.0));
            fact_rows.sort_by(|left, right| {
                fact_query_score(&right.2, &latest_query)
                    .cmp(&fact_query_score(&left.2, &latest_query))
                    .then_with(|| right.3.cmp(&left.3))
                    .then_with(|| left.1.cmp(&right.1))
                    .then_with(|| left.2.cmp(&right.2))
            });
            if normalize_search_text(&latest_query)
                .split_whitespace()
                .any(|token| matches!(token, "latest" | "compare" | "comparison"))
            {
                let mut periods_by_metric = std::collections::BTreeMap::<
                    (String, String),
                    BTreeSet<String>,
                >::new();
                fact_rows.retain(|row| {
                    let periods = periods_by_metric
                        .entry((row.0.clone(), row.2.clone()))
                        .or_default();
                    periods.contains(&row.3)
                        || periods.len() < 2 && {
                            periods.insert(row.3.clone());
                            true
                        }
                });
            }
            for (
                _,
                company,
                metric,
                period,
                value,
                unit,
                document,
                page,
                analyst_source,
            ) in fact_rows.into_iter().take(160)
            {
                    let _ = writeln!(
                        context,
                        "Fact: {company} | {metric} | {period} | {value} {} | source {document} p.{page} {}",
                        unit.as_deref().unwrap_or(""), analyst_source.as_deref().unwrap_or("")
                    );
            }

            if query_requests_relationships(&latest_query) {
                // Restrict both endpoints before the limit so unrelated links cannot
                // crowd out a named pair. A single issuer can appear on either side.
                let scope = serde_json::json!(named).to_string();
                let mut edges = connection.prepare(
                "WITH requested(name) AS (SELECT value FROM json_each(?1))
                 SELECT source.canonical_name, edge.kind, target.canonical_name,
                        edge.period, edge.value, edge.unit,
                        edge.source_document_id, edge.source_page
                 FROM edges edge
                 JOIN entities source ON source.id = edge.src
                 JOIN entities target ON target.id = edge.dst
                 JOIN documents document ON document.id = edge.source_document_id
                 WHERE (source.in_portfolio = 1 OR target.in_portfolio = 1)
                   AND document.stale = 0 AND edge.extraction_method != 'model_extracted'
                   AND (?2 = 0 OR source.canonical_name IN requested OR target.canonical_name IN requested)
                   AND (?2 < 2 OR (source.canonical_name IN requested AND target.canonical_name IN requested
                                    AND source.canonical_name != target.canonical_name))
                 ORDER BY source.canonical_name COLLATE NOCASE, edge.period DESC
                 LIMIT 180",
            )?;
                for row in edges.query_map(params![scope, named.len() as i64], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, Option<String>>(4)?,
                    row.get::<_, Option<String>>(5)?,
                    row.get::<_, String>(6)?,
                    row.get::<_, u32>(7)?,
                ))
                })? {
                    let (source, kind, target, period, value, unit, document, page) = row?;
                    let _ = writeln!(
                        context,
                        "Relationship: {source} | {kind} | {target} | {} | {} {} | source {document} p.{page}",
                        period.as_deref().unwrap_or("period unavailable"),
                        value.as_deref().unwrap_or("value unavailable"),
                        unit.as_deref().unwrap_or("")
                    );
                }
            }

            if include_documents {
                let mut chunks = connection.prepare(
                "SELECT document_id, page, excerpt, ordinal
                 FROM (
                    SELECT chunk.document_id, chunk.page, chunk.ordinal,
                           substr(chunk.text, 1, 1400) AS excerpt,
                           ROW_NUMBER() OVER (
                               PARTITION BY chunk.document_id ORDER BY chunk.ordinal
                           ) AS document_rank
                    FROM thread_documents scoped
                    JOIN chunks chunk ON chunk.document_id = scoped.document_id
                    WHERE scoped.thread_id = ?1
                 )
                 WHERE document_rank <= 24
                 ORDER BY document_id COLLATE BINARY, ordinal
                 LIMIT 192",
                )?;
                let mut excerpts = chunks
                    .query_map(params![thread_id.to_string()], |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, Option<u32>>(1)?,
                            row.get::<_, String>(2)?,
                            row.get::<_, i64>(3)?,
                        ))
                    })?
                    .collect::<Result<Vec<_>, _>>()?;
                excerpts.sort_by(|left, right| {
                    excerpt_query_score(&right.2, &latest_query)
                        .cmp(&excerpt_query_score(&left.2, &latest_query))
                        .then_with(|| left.0.cmp(&right.0))
                        .then_with(|| left.3.cmp(&right.3))
                });
                let mut per_document = std::collections::BTreeMap::<String, usize>::new();
                let mut selected = 0_usize;
                for (document, page, text, _) in excerpts {
                    let count = per_document.entry(document.clone()).or_default();
                    if *count >= if deep_research { 4 } else { 8 }
                        || selected >= if deep_research { 32 } else { 16 }
                    {
                        continue;
                    }
                    let _ = writeln!(
                        context,
                        "Document excerpt [{document} p.{}]: {text}",
                        page.map_or_else(|| "?".into(), |value| value.to_string())
                    );
                    *count += 1;
                    selected += 1;
                }
            }
            let text = fit_context_to_budget(&context, token_budget, deep_research);
            let source_count = text
                .lines()
                .filter_map(context_source_key)
                .collect::<BTreeSet<_>>()
                .len();
            Ok(ConversationContext {
                text,
                source_count,
                stale_notices: Vec::new(),
            })
        })
        .map_err(Into::into)
}

fn thread_from_row(row: &rusqlite::Row<'_>) -> Result<ThreadSummary, rusqlite::Error> {
    let id: String = row.get(0)?;
    let kind: String = row.get(2)?;
    Ok(ThreadSummary {
        id: Uuid::parse_str(&id).map_err(|error| {
            rusqlite::Error::FromSqlConversionFailure(
                36,
                rusqlite::types::Type::Text,
                Box::new(error),
            )
        })?,
        title: row.get(1)?,
        kind: parse_kind(&kind)?,
        pinned: row.get::<_, i64>(3)? == 1,
        scope: row.get(4)?,
        period: row.get(5)?,
        updated_at: Utc
            .timestamp_opt(row.get::<_, i64>(6)?, 0)
            .single()
            .ok_or_else(|| rusqlite::Error::IntegralValueOutOfRange(6, i64::MAX))?,
    })
}

fn message_from_row(row: &rusqlite::Row<'_>) -> Result<ThreadMessage, rusqlite::Error> {
    let id: String = row.get(0)?;
    let thread_id: String = row.get(1)?;
    let role: String = row.get(2)?;
    Ok(ThreadMessage {
        id: parse_uuid(&id, 0)?,
        thread_id: parse_uuid(&thread_id, 1)?,
        role: parse_message_role(&role)?,
        content: row.get(3)?,
        grounding: None,
        response_context: None,
        follow_ups: Vec::new(),
        via_follow_up: row.get::<_, i64>(5)? == 1,
        created_at: Utc
            .timestamp_opt(row.get::<_, i64>(4)?, 0)
            .single()
            .ok_or_else(|| rusqlite::Error::IntegralValueOutOfRange(4, i64::MAX))?,
    })
}

fn grounded_message_from_row(row: &rusqlite::Row<'_>) -> Result<ThreadMessage, rusqlite::Error> {
    let mut message = message_from_row(row)?;
    let grounding: Option<String> = row.get(6)?;
    message.grounding = grounding
        .map(|value| {
            serde_json::from_str(&value).map_err(|error| {
                rusqlite::Error::FromSqlConversionFailure(
                    6,
                    rusqlite::types::Type::Text,
                    Box::new(error),
                )
            })
        })
        .transpose()?;
    if let Some(mode) = row.get::<_, Option<String>>(7)? {
        let discovery: Option<String> = row.get(8)?;
        let context =
            serde_json::from_value(serde_json::json!({"mode": mode, "discovery": discovery}))
                .map_err(|error| {
                    rusqlite::Error::FromSqlConversionFailure(
                        7,
                        rusqlite::types::Type::Text,
                        Box::new(error),
                    )
                })?;
        message.response_context = Some(context);
    }
    Ok(message)
}

fn json_to_sql_error(error: serde_json::Error) -> rusqlite::Error {
    rusqlite::Error::ToSqlConversionFailure(Box::new(error))
}

fn parse_uuid(value: &str, column: usize) -> Result<Uuid, rusqlite::Error> {
    Uuid::parse_str(value).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(
            column,
            rusqlite::types::Type::Text,
            Box::new(error),
        )
    })
}

fn message_role_name(role: ThreadMessageRole) -> &'static str {
    match role {
        ThreadMessageRole::User => "user",
        ThreadMessageRole::Assistant => "assistant",
    }
}

fn parse_message_role(value: &str) -> Result<ThreadMessageRole, rusqlite::Error> {
    match value {
        "user" => Ok(ThreadMessageRole::User),
        "assistant" => Ok(ThreadMessageRole::Assistant),
        _ => Err(rusqlite::Error::InvalidColumnType(
            2,
            "role".into(),
            rusqlite::types::Type::Text,
        )),
    }
}

fn normalize_search_text(value: &str) -> String {
    value
        .to_lowercase()
        .chars()
        .map(|character| {
            if character.is_alphanumeric() {
                character
            } else {
                ' '
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn company_matches_query(company: &str, query: &str) -> bool {
    let company = normalize_search_text(company);
    let query = normalize_search_text(query);
    if company.is_empty() || query.is_empty() {
        return false;
    }
    if query.contains(&company) {
        return true;
    }
    let tokens = company
        .split_whitespace()
        .filter(|token| {
            token.chars().count() >= 4
                && !matches!(
                    *token,
                    "company" | "group" | "holding" | "saudi" | "arabian" | "example"
                )
        })
        .collect::<Vec<_>>();
    let overlap = tokens
        .iter()
        .filter(|token| {
            query
                .split_whitespace()
                .any(|query_token| query_token == **token)
        })
        .count();
    overlap >= 2
        || tokens
            .iter()
            .any(|token| token.chars().count() >= 7 && query.contains(token))
}

fn aliases_match_query(aliases: &str, query: &str) -> bool {
    serde_json::from_str::<Vec<String>>(aliases)
        .unwrap_or_default()
        .iter()
        .any(|alias| company_matches_query(alias, query))
}

fn fact_query_score(metric: &str, query: &str) -> usize {
    let normalized_metric = normalize_search_text(metric);
    let normalized_query = normalize_search_text(query);
    let query_score = normalized_query
        .split_whitespace()
        .filter(|token| {
            token.chars().count() >= 3
                && !matches!(
                    *token,
                    "the" | "and" | "for" | "from" | "with" | "company" | "latest"
                )
        })
        .filter(|token| {
            normalized_metric
                .split_whitespace()
                .any(|part| part == *token)
        })
        .count()
        * 100;
    let final_label = metric
        .rsplit('/')
        .next()
        .unwrap_or(metric)
        .split('[')
        .next()
        .map(str::trim)
        .unwrap_or(metric);
    let final_label = normalize_search_text(final_label);
    let key_metric_score = if [
        "revenue",
        "insurance revenue",
        "net income",
        "net profit",
        "gross profit",
        "operating profit",
        "total assets",
        "total liabilities",
        "total equity",
        "cash and cash equivalents",
        "net cash from operating activities",
        "earnings per share",
    ]
    .iter()
    .any(|label| final_label == *label)
    {
        50
    } else {
        0
    };
    let compact_path_score = 10_usize.saturating_sub(metric.matches('/').count());
    query_score + key_metric_score + compact_path_score
}

fn excerpt_query_score(excerpt: &str, query: &str) -> usize {
    let excerpt = normalize_search_text(excerpt);
    normalize_search_text(query)
        .split_whitespace()
        .filter(|token| token.chars().count() >= 4 && excerpt.contains(token))
        .count()
}

pub fn estimate_tokens(value: &str) -> usize {
    let bytes = value.len().div_ceil(3);
    let characters = value.chars().count().div_ceil(2);
    bytes.max(characters).saturating_add(8)
}

fn fit_context_to_budget(context: &str, token_budget: usize, deep_research: bool) -> String {
    let mut groups = [Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new()];
    for line in context.lines().filter(|line| !line.trim().is_empty()) {
        let priority = if line.starts_with("LOCAL ") || line.starts_with("Company:") {
            0
        } else if line.starts_with("Document excerpt") {
            if deep_research { 1 } else { 3 }
        } else if line.starts_with("Fact:") {
            if deep_research { 2 } else { 1 }
        } else if line.starts_with("Relationship:") {
            2
        } else {
            4
        };
        groups[priority].push(line);
    }
    let mut fitted = String::new();
    let mut used = 0_usize;
    for line in groups.into_iter().flatten() {
        let cost = estimate_tokens(line);
        if used.saturating_add(cost) > token_budget {
            continue;
        }
        fitted.push_str(line);
        fitted.push('\n');
        used = used.saturating_add(cost);
    }
    fitted
}

fn context_source_key(line: &str) -> Option<String> {
    if let Some(source) = line.strip_prefix("Document excerpt [") {
        return source.split_whitespace().next().map(str::to_owned);
    }
    line.split_once(" | source ").map(|(_, source)| {
        source
            .split_whitespace()
            .next()
            .unwrap_or(source)
            .to_owned()
    })
}

fn query_requests_local_context(query: &str, deep_research: bool) -> bool {
    if deep_research || query_requests_relationships(query) {
        return true;
    }
    let query = normalize_search_text(query);
    [
        "financial",
        "revenue",
        "profit",
        "income",
        "assets",
        "liabilities",
        "equity",
        "cash",
        "company",
        "portfolio",
        "filing",
        "document",
        "statement",
        "ratio",
        "compare",
        "risk",
        "counterparty",
        "related",
    ]
    .iter()
    .any(|token| query.split_whitespace().any(|part| part == *token))
}

fn query_requests_filing_evidence(query: &str) -> bool {
    let query = normalize_search_text(query);
    [
        "filing",
        "document",
        "pdf",
        "page",
        "citation",
        "source",
        "statement",
        "attached",
    ]
    .iter()
    .any(|token| query.split_whitespace().any(|part| part == *token))
}

fn query_requests_relationships(query: &str) -> bool {
    let query = normalize_search_text(query);
    super::resolve_turn::asks_about_relationship(&query)
        || query.split_whitespace().any(|token| token == "related")
}

fn query_requests_portfolio_inventory(query: &str) -> bool {
    let query = normalize_search_text(query);
    query.contains("what data")
        || query.contains("available data")
        || query.contains("portfolio companies")
}

fn kind_name(kind: ThreadKind) -> &'static str {
    match kind {
        ThreadKind::Surveillance => "surveillance",
        ThreadKind::Terminal => "terminal",
        ThreadKind::View => "view",
        ThreadKind::Review => "review",
    }
}

fn parse_kind(value: &str) -> Result<ThreadKind, rusqlite::Error> {
    match value {
        "surveillance" => Ok(ThreadKind::Surveillance),
        "terminal" => Ok(ThreadKind::Terminal),
        "view" => Ok(ThreadKind::View),
        "review" => Ok(ThreadKind::Review),
        _ => Err(rusqlite::Error::InvalidColumnType(
            2,
            "kind".into(),
            rusqlite::types::Type::Text,
        )),
    }
}

fn bounded_text(
    label: &str,
    value: String,
    minimum: usize,
    maximum: usize,
) -> Result<String, ThreadError> {
    let value = value.trim().to_owned();
    if value.len() < minimum || value.len() > maximum || value.contains(['\0', '\r', '\n']) {
        return Err(ThreadError::Invalid(format!(
            "{label} must be {minimum}-{maximum} single-line characters"
        )));
    }
    Ok(value)
}

fn bounded_message(value: &str) -> Result<String, ThreadError> {
    let value = value.replace("\r\n", "\n").replace('\r', "\n");
    let value = value.trim().to_owned();
    let characters = value.chars().count();
    if !(1..=32_000).contains(&characters) || value.contains('\0') {
        return Err(ThreadError::Invalid(
            "message must be 1-32000 characters and cannot contain NUL".into(),
        ));
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contracts::GroundingCoverage;

    fn input(title: &str) -> NewThreadInput {
        NewThreadInput {
            title: title.into(),
            kind: ThreadKind::Surveillance,
            scope: "Northern Portfolio".into(),
            period: Some("Q3 2026".into()),
        }
    }

    #[test]
    fn response_context_survives_reload_and_completed_turn_retries() {
        let database = Database::open_in_memory().unwrap();
        let thread = create(
            &database,
            NewThreadInput {
                title: "Concepts".into(),
                kind: ThreadKind::View,
                scope: "workspace".into(),
                period: None,
            },
        )
        .unwrap();
        let user_id = Uuid::new_v4();
        let (user, _) =
            begin_conversation_turn(&database, thread.id, user_id, "Explain cash flow", false)
                .unwrap();
        let context = ResponseContext {
            mode: QuestionMode::General,
            discovery: None,
        };
        let assistant = append_contextual_message(
            &database,
            thread.id,
            "Cash flow tracks cash movements.",
            context.clone(),
        )
        .unwrap();
        complete_conversation_turn(&database, user.id, assistant.id, 0, "[]").unwrap();
        assert_eq!(
            messages(&database, thread.id).unwrap()[1].response_context,
            Some(context.clone())
        );
        let (_, existing) =
            begin_conversation_turn(&database, thread.id, user_id, "Explain cash flow", false)
                .unwrap();
        assert_eq!(existing.unwrap().response_context, Some(context));
    }

    #[test]
    fn thread_creation_is_persisted_and_trimmed() {
        let database = Database::open_in_memory().unwrap();
        let created = create(&database, input("  Cycle watch  ")).unwrap();
        assert_eq!(created.title, "Cycle watch");
        assert_eq!(get(&database, created.id).unwrap(), Some(created));
    }

    #[test]
    fn pinned_threads_sort_before_recents() {
        let database = Database::open_in_memory().unwrap();
        let first = create(&database, input("First")).unwrap();
        let second = create(&database, input("Second")).unwrap();
        set_pinned(&database, first.id, true).unwrap();
        let threads = list(&database).unwrap();
        assert_eq!(threads[0].id, first.id);
        assert_eq!(threads[1].id, second.id);
    }

    #[test]
    fn multiline_or_empty_thread_fields_are_rejected() {
        let database = Database::open_in_memory().unwrap();
        assert!(create(&database, input(" ")).is_err());
        assert!(create(&database, input("bad\nheading")).is_err());
    }

    #[test]
    fn conversation_messages_persist_in_order_and_archive_with_the_thread() {
        let database = Database::open_in_memory().unwrap();
        let thread = create(&database, input("Conversation")).unwrap();
        let user = append_message(
            &database,
            thread.id,
            ThreadMessageRole::User,
            "What changed?",
        )
        .unwrap();
        let assistant = append_message(
            &database,
            thread.id,
            ThreadMessageRole::Assistant,
            "Revenue increased.\r\n\r\nCash conversion also improved.",
        )
        .unwrap();
        assert_eq!(
            assistant.content,
            "Revenue increased.\n\nCash conversion also improved."
        );
        assert_eq!(
            messages(&database, thread.id).unwrap(),
            vec![user.clone(), assistant.clone()]
        );

        delete(&database, thread.id).unwrap();
        assert_eq!(get(&database, thread.id).unwrap(), None);
        assert_eq!(
            messages(&database, thread.id).unwrap(),
            vec![user, assistant]
        );
        database
            .with_connection(|connection| {
                let retained: (i64, i64) = connection.query_row(
                    "SELECT
                       (SELECT COUNT(*) FROM threads WHERE id=?1 AND archived_at IS NOT NULL),
                       (SELECT COUNT(*) FROM thread_messages WHERE thread_id=?1)",
                    [thread.id.to_string()],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )?;
                assert_eq!(retained, (1, 2));
                assert!(
                    connection
                        .execute("DELETE FROM threads WHERE id=?1", [thread.id.to_string()])
                        .is_err()
                );
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn suggested_message_marker_survives_reload() {
        let database = Database::open_in_memory().unwrap();
        let thread = create(&database, input("Suggested action")).unwrap();
        let message =
            append_suggested_message(&database, thread.id, "Draft a one-page memo").unwrap();
        assert!(message.via_follow_up);
        let stored = messages(&database, thread.id).unwrap();
        assert_eq!(stored.len(), 1);
        assert!(stored[0].via_follow_up);
        assert_eq!(stored[0].content, "Draft a one-page memo");
    }

    #[test]
    fn suggested_display_label_does_not_replace_the_executable_question() {
        let database = Database::open_in_memory().unwrap();
        let thread = create(&database, input("Typed ask")).unwrap();
        let message_id = Uuid::new_v4();
        let (user, _) = begin_conversation_turn(
            &database,
            thread.id,
            message_id,
            "Compare operating cash flow across the available periods",
            false,
        )
        .unwrap();
        mark_suggested_display(&database, user.id, "Compare cash flow over time").unwrap();
        let displayed = messages(&database, thread.id).unwrap();
        assert_eq!(displayed[0].content, "Compare cash flow over time");
        assert!(displayed[0].via_follow_up);
        let (executable, _) = conversation_turn_input(&database, thread.id, user.id).unwrap();
        assert_eq!(
            executable,
            "Compare operating cash flow across the available periods"
        );
    }

    #[test]
    fn latest_assistant_follow_ups_replan_after_data_epoch_changes() {
        let database = Database::open_in_memory().unwrap();
        let thread = create(&database, input("Replan follow-ups")).unwrap();
        let assistant = append_contextual_message(
            &database,
            thread.id,
            "Attach evidence to continue.",
            ResponseContext {
                mode: QuestionMode::Research,
                discovery: None,
            },
        )
        .unwrap();
        assert!(!assistant.follow_ups.is_empty());
        crate::runtime::follow_ups::bump_data_epoch(&database).unwrap();

        let reloaded = messages(&database, thread.id).unwrap();
        let latest = reloaded.last().unwrap();
        assert!(!latest.follow_ups.is_empty());
        database
            .with_connection(|connection| {
                let epochs: (i64, i64) = connection.query_row(
                    "SELECT
                       (SELECT value FROM data_epoch WHERE id=1),
                       (SELECT MAX(data_epoch) FROM follow_ups
                        WHERE anchor_kind='message' AND anchor_id=?1)",
                    [latest.id.to_string()],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )?;
                assert_eq!(epochs.0, epochs.1);
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn grounding_survives_thread_reload() {
        let database = Database::open_in_memory().unwrap();
        let thread = create(&database, input("Grounded conversation")).unwrap();
        let grounding = GroundedAnswer {
            claims: Vec::new(),
            cards: Vec::new(),
            charts: Vec::new(),
            unsupported: vec!["A source is missing".into()],
            coverage: GroundingCoverage {
                cards_offered: 2,
                claims_rejected: 1,
                rejection_reasons: vec!["claim text contained a figure".into()],
                ..GroundingCoverage::default()
            },
        };
        let stored = append_grounded_message(
            &database,
            thread.id,
            "The available local evidence does not support the request.",
            &grounding,
        )
        .unwrap();
        let reloaded = messages(&database, thread.id).unwrap();
        assert_eq!(reloaded, vec![stored]);
        assert_eq!(reloaded[0].grounding.as_ref(), Some(&grounding));
    }

    #[test]
    fn conversation_turn_retry_reuses_the_user_message() {
        let database = Database::open_in_memory().unwrap();
        let thread = create(&database, input("Retry")).unwrap();
        let message_id = Uuid::new_v4();
        let (first, assistant) =
            begin_conversation_turn(&database, thread.id, message_id, "Compare revenue", true)
                .unwrap();
        assert!(assistant.is_none());
        fail_conversation_turn(&database, first.id, "temporary failure").unwrap();
        let (retried, assistant) =
            begin_conversation_turn(&database, thread.id, message_id, "Compare revenue", true)
                .unwrap();
        assert_eq!(retried, first);
        assert!(assistant.is_none());
        assert_eq!(messages(&database, thread.id).unwrap().len(), 1);
    }

    #[test]
    fn conversation_turn_self_heals_a_missing_thread_row() {
        let database = Database::open_in_memory().unwrap();
        let thread_id = Uuid::new_v4();
        let message_id = Uuid::new_v4();
        let (message, assistant) = begin_conversation_turn(
            &database,
            thread_id,
            message_id,
            "Explain the latest figures",
            false,
        )
        .unwrap();
        assert_eq!(message.thread_id, thread_id);
        assert!(assistant.is_none());
        assert_eq!(
            get(&database, thread_id).unwrap().unwrap().title,
            "Explain the latest figures"
        );
    }

    #[test]
    fn legacy_user_message_without_a_turn_can_be_retried() {
        let database = Database::open_in_memory().unwrap();
        let thread = create(&database, input("Legacy retry")).unwrap();
        let user = append_message(
            &database,
            thread.id,
            ThreadMessageRole::User,
            "Compare revenue",
        )
        .unwrap();
        assert_eq!(
            conversation_turn_input(&database, thread.id, user.id).unwrap(),
            ("Compare revenue".into(), false)
        );
        let (retried, assistant) =
            begin_conversation_turn(&database, thread.id, user.id, "Compare revenue", false)
                .unwrap();
        assert_eq!(retried, user);
        assert!(assistant.is_none());
    }

    #[test]
    fn context_budget_is_line_bounded_and_general_chat_excludes_portfolio_inventory() {
        let fitted = fit_context_to_budget(
            "LOCAL CONTEXT\nFact: Alpha | Revenue | 2025 | 100\nDocument excerpt [doc p.1]: evidence\n",
            40,
            false,
        );
        assert!(estimate_tokens(&fitted) <= 56);

        let database = Database::open_in_memory().unwrap();
        let thread = create(&database, input("General")).unwrap();
        append_message(&database, thread.id, ThreadMessageRole::User, "Hello there").unwrap();
        let context = conversation_context(&database, thread.id, 1_000, false).unwrap();
        assert!(context.text.is_empty());
    }

    #[test]
    fn relationship_context_respects_named_companies_and_aliases() {
        let database = Database::open_in_memory().unwrap();
        let thread = create(&database, input("Suppliers")).unwrap();
        database
            .with_connection(|connection| {
                connection.execute_batch(
                    r#"INSERT INTO entities(id,kind,canonical_name,aliases,in_portfolio) VALUES
                        ('a','company','Example Meridian Materials','[]',1),
                        ('b','company','Example Horizon Logistics','["EHL"]',1),
                        ('c','company','Example Cedar Retail','[]',1);
                    INSERT INTO documents(id,source,content_hash) VALUES('note','local','abc');
                    INSERT INTO edges(src,dst,kind,confidence,extraction_method,backend_record_id,
                        source_document_id,source_page,source_bbox,fetched_at) VALUES
                        ('b','a','supplier',1,'deterministic','wanted','note',1,'{}',1),
                        ('a','c','supplier',1,'deterministic','elsewhere','note',1,'{}',2),
                        ('a','b','supplier',1,'model_extracted','pending','note',1,'{}',3);"#,
                )
            })
            .unwrap();
        append_message(
            &database,
            thread.id,
            ThreadMessageRole::User,
            "What is the relationship between Example Meridian Materials and EHL?",
        )
        .unwrap();
        let context = conversation_context(&database, thread.id, 2_000, false).unwrap();
        assert!(context.text.contains("Company: Example Horizon Logistics"));
        assert!(
            context
                .text
                .contains("Example Horizon Logistics | supplier | Example Meridian Materials")
        );
        assert_eq!(context.text.matches("Relationship:").count(), 1);
        assert!(!context.text.contains("Example Cedar Retail"));
    }

    #[test]
    fn local_workbook_facts_enter_the_context() {
        let database = Database::open_in_memory().unwrap();
        let thread = create(&database, input("Aljazira")).unwrap();
        database
            .with_connection(|connection| {
                connection.execute(
                    "INSERT INTO entities (id, kind, canonical_name, aliases, external_ids, in_portfolio)
                     VALUES ('aljazira', 'company', 'Aljazira Takaful Taawuni Co.',
                             '[\"شركة الجزيرة تكافل تعاوني\"]', '{}', 1)",
                    [],
                )?;
                connection.execute(
                    "INSERT INTO documents (
                        id, source, company_id, relative_path, backend_record_id,
                        content_hash, page_count, indexed_at, fetched_at, stale
                     ) VALUES ('workbook:aljazira', 'local', 'aljazira',
                               'workbooks/hash.xlsx', 'workbook:aljazira',
                               'hash', 1, 1, 1, 0)",
                    [],
                )?;
                connection.execute(
                    "INSERT INTO facts (
                        backend_record_id, company_id, metric, period, value,
                        source_document_id, source_page, source_bbox, fetched_at,
                        adapter_id, adapter_version, provenance, analyst_source
                     ) VALUES ('revenue', 'aljazira', 'Revenue', '2025', '88400000.25',
                               'workbook:aljazira', 1, '{}', 1,
                               'workbook_portfolio', '1', 'analyst', 'Income!B4')",
                    [],
                )?;
                Ok(())
            })
            .unwrap();
        append_message(
            &database,
            thread.id,
            ThreadMessageRole::User,
            "Compare the latest financial facts for Aljazira Takaful Taawuni Co",
        )
        .unwrap();
        let context = conversation_context(&database, thread.id, 2_000, false).unwrap();
        assert!(context.text.contains("88400000.25"));
        assert!(context.text.contains("Income!B4"));
    }
}
