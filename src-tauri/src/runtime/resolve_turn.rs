use rusqlite::params;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::{
    contracts::{
        CarriedSlot, CarriedSlotKind, Intent, IntentFrame, MetricId, ResolvedTurn, RouteHint,
        SlotSource,
    },
    index::database::Database,
    llm::{
        client::ChatMessage,
        policy::{CallSite, DataClass},
        preflight::InferenceManager,
    },
};

use super::{router, thread_state};

pub fn resolve(database: &Database, thread_id: Uuid, input: &str) -> Result<ResolvedTurn, String> {
    let original = input.trim().to_owned();
    if original.is_empty() {
        return Err("input cannot be empty".into());
    }
    let state = thread_state::current(database, thread_id)?;
    let subject = thread_state::effective_subject(&state);
    let mut frame = router::frame(&original, "");
    frame.entities = catalogue_matches(database, &original)?;
    let normalized = router::normalize(&original);
    let national_scope = names_national_scope(&normalized);
    let meta = is_meta(&normalized);
    let points_back = points_back(&normalized);
    let subject_reference = has_subject_reference(&normalized);
    let action = starts_with_action(&normalized);
    let current_data = asks_for_current_data(&normalized);
    if frame.entities.is_empty()
        && !points_back
        && !action
        && !meta
        && let Some(candidate) = router::public_entity_candidate(&original)
    {
        frame.entities.push(candidate);
        frame.confidence = 0.6;
    }
    let missing_subject = frame.entities.is_empty()
        && (!frame.metrics.is_empty()
            || !frame.periods.is_empty()
            || action
            || current_data
            || meta);
    let incomplete_comparison = frame.intent == Intent::Compare && frame.entities.len() < 2;
    let depends_on_context = points_back || missing_subject || incomplete_comparison || meta;
    let subject_empty = subject.entities.is_empty()
        && subject.metrics.is_empty()
        && subject.periods.is_empty()
        && subject.countries.is_empty()
        && subject.concepts.is_empty();

    if frame.entities.is_empty()
        && (!depends_on_context || subject_empty)
        && let Some(candidate) = router::public_entity_candidate(&original)
    {
        frame.entities.push(candidate);
        frame.confidence = 0.6;
    }

    let mut carried = Vec::new();
    if depends_on_context && !subject_empty {
        if frame.entities.is_empty() && !national_scope {
            carry_entities(&subject.entities, &mut frame, &mut carried);
        }
        if frame.metrics.is_empty() {
            for slot in subject
                .metrics
                .iter()
                .filter(|slot| slot.salience > 0)
                .take(4)
            {
                if let Some(metric) = parse_metric(&slot.value)
                    && !frame.metrics.contains(&metric)
                {
                    frame.metrics.push(metric);
                    carried.push(CarriedSlot {
                        kind: CarriedSlotKind::Metric,
                        value: slot.value.clone(),
                        source: carried_source(slot.source),
                    });
                }
            }
        }
        if frame.periods.is_empty() {
            let relative = relative_period_request(&normalized);
            let periods = if relative {
                state
                    .focus
                    .as_ref()
                    .map(|focus| {
                        focus
                            .series
                            .iter()
                            .map(|series| series.period.as_str())
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default()
            } else {
                subject
                    .periods
                    .iter()
                    .filter(|slot| slot.salience > 0)
                    .map(|slot| slot.value.as_str())
                    .collect::<Vec<_>>()
            };
            for period in periods.into_iter().take(8) {
                if !frame.periods.iter().any(|value| value == period) {
                    frame.periods.push(period.to_owned());
                    carried.push(CarriedSlot {
                        kind: CarriedSlotKind::Period,
                        value: period.to_owned(),
                        source: SlotSource::Carried,
                    });
                }
            }
        }
        if frame.countries.is_empty() {
            for slot in subject
                .countries
                .iter()
                .filter(|slot| slot.salience > 0)
                .take(4)
            {
                frame.countries.push(slot.value.clone());
                carried.push(CarriedSlot {
                    kind: CarriedSlotKind::Country,
                    value: slot.value.clone(),
                    source: carried_source(slot.source),
                });
            }
        }
        if frame.concepts.is_empty() {
            for slot in subject
                .concepts
                .iter()
                .filter(|slot| slot.salience > 0)
                .take(4)
            {
                frame.concepts.push(slot.value.clone());
                carried.push(CarriedSlot {
                    kind: CarriedSlotKind::Concept,
                    value: slot.value.clone(),
                    source: carried_source(slot.source),
                });
            }
        }
    }

    let company_context = !frame.entities.is_empty() || !subject.entities.is_empty();
    if company_context && depends_on_context && !national_scope {
        frame.concepts.clear();
        frame.countries.retain(|country| country != "SAU");
        frame.sources.retain(|source| source != "saudi_pack");
    }

    frame.entities.sort();
    frame.entities.dedup();
    frame.entities.truncate(4);
    frame.metrics.sort_by_key(metric_order);
    frame.metrics.dedup();
    frame.periods.sort();
    frame.periods.dedup();
    frame.countries.sort();
    frame.countries.dedup();
    frame.concepts.sort();
    frame.concepts.dedup();

    let conceptual_state = subject.entities.is_empty()
        && (!subject.metrics.is_empty() || !subject.concepts.is_empty());
    let conceptual_followup = points_back && conceptual_state && frame.entities.is_empty();
    let education = is_education(&normalized) || conceptual_followup;
    // A request about the connection between two named companies needs both
    // endpoints. Do not force the user to choose one and discard the other.
    let comparison = is_comparative(&normalized);
    let relationship =
        !comparison && frame.entities.len() == 2 && asks_about_relationship(&normalized);
    if relationship {
        frame.intent = Intent::Relationships;
    } else if comparison && frame.entities.len() == 2 {
        frame.intent = Intent::Compare;
    }
    let ambiguous_subject = frame.entities.len() > 1 && !comparison && !relationship;
    let unresolved_subject = frame.entities.is_empty()
        && !national_scope
        && (current_data
            || (subject_reference && subject_empty)
            || (!education
                && (action
                    || !frame.periods.is_empty()
                    || (!frame.metrics.is_empty() && !(points_back && conceptual_state)))));
    let route_hint = if meta {
        RouteHint::Meta
    } else if ambiguous_subject || unresolved_subject {
        RouteHint::Clarify
    } else if national_scope && !frame.concepts.is_empty() {
        RouteHint::Concept {
            id: frame.concepts[0].clone(),
        }
    } else if !frame.entities.is_empty()
        || (!education && (!frame.metrics.is_empty() || !frame.periods.is_empty()))
    {
        RouteHint::Research
    } else {
        RouteHint::General
    };
    if matches!(route_hint, RouteHint::Research) && frame.intent == Intent::Concept {
        frame.intent = Intent::Lookup;
    }
    if matches!(route_hint, RouteHint::General) {
        frame.intent = Intent::Concept;
        frame.sources.clear();
    }
    let confidence = if ambiguous_subject {
        0.55
    } else if !carried.is_empty() {
        0.8
    } else if !frame.entities.is_empty()
        || !frame.metrics.is_empty()
        || !frame.periods.is_empty()
        || !frame.countries.is_empty()
    {
        1.0
    } else {
        0.65
    };
    frame.confidence = confidence;
    let standalone = standalone(&original, &frame);
    Ok(ResolvedTurn {
        original,
        standalone,
        frame,
        carried,
        route_hint,
        confidence,
    })
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum ResolveRoute {
    Research,
    Concept,
    General,
    Clarify,
    Meta,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ResolveArguments {
    depends_on_context: bool,
    entity: String,
    metric: String,
    period: String,
    route: ResolveRoute,
}

pub async fn resolve_with_model(
    database: &Database,
    inference: &InferenceManager,
    thread_id: Uuid,
    input: &str,
    cancellation: &CancellationToken,
) -> Result<ResolvedTurn, String> {
    let deterministic = resolve(database, thread_id, input)?;
    if deterministic.confidence >= 0.8 {
        return Ok(deterministic);
    }
    let state = thread_state::current(database, thread_id)?;
    let subject = thread_state::effective_subject(&state);
    let mut entities = deterministic.frame.entities.clone();
    entities.extend(subject.entities.iter().map(|slot| slot.value.name.clone()));
    entities.sort();
    entities.dedup();
    entities.truncate(12);
    let mut metrics = deterministic.frame.metrics.clone();
    metrics.extend(
        subject
            .metrics
            .iter()
            .filter_map(|slot| parse_metric(&slot.value)),
    );
    metrics.sort_by_key(metric_order);
    metrics.dedup();
    metrics.truncate(12);
    let mut periods = deterministic.frame.periods.clone();
    periods.extend(subject.periods.iter().map(|slot| slot.value.clone()));
    periods.sort();
    periods.dedup();
    periods.truncate(8);
    let numbered = |prefix: char, values: &[String]| {
        values
            .iter()
            .enumerate()
            .map(|(index, value)| format!("{prefix}{} {value}", index + 1))
            .collect::<Vec<_>>()
            .join(" | ")
    };
    let entity_candidates = numbered('C', &entities);
    let metric_values = metrics.iter().map(metric_order).collect::<Vec<_>>();
    let metric_candidates = numbered('M', &metric_values);
    let period_candidates = numbered('P', &periods);
    let previous = state
        .turns
        .last()
        .map_or("none", |turn| turn.resolved_text.as_str());
    let messages = vec![
        ChatMessage {
            role: "system".into(),
            content: crate::llm::prompts::RESOLVE.system.into(),
        },
        ChatMessage {
            role: "user".into(),
            content: format!(
                "Thread subject: {}\nEntities: {}\nMetrics: {}\nPeriods: {}\nPrevious question: {}\nMessage: {}",
                subject
                    .entities
                    .iter()
                    .map(|slot| slot.value.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", "),
                if entity_candidates.is_empty() {
                    "none"
                } else {
                    &entity_candidates
                },
                if metric_candidates.is_empty() {
                    "none"
                } else {
                    &metric_candidates
                },
                if period_candidates.is_empty() {
                    "none"
                } else {
                    &period_candidates
                },
                previous,
                deterministic.original
            ),
        },
    ];
    let Ok(completion) = inference
        .execute_required_tool::<ResolveArguments>(
            database,
            None,
            CallSite::Resolve,
            DataClass::Confidential,
            messages,
            "resolve_turn",
            "Choose only the offered candidate IDs and route for this turn.",
            cancellation,
        )
        .await
    else {
        return Ok(deterministic);
    };
    let output = completion.output;
    let selected_entity = offered(&output.entity, 'C', &entities);
    let selected_metric = offered(&output.metric, 'M', &metrics);
    let selected_period = offered(&output.period, 'P', &periods);
    if output.entity != "none" && selected_entity.is_none()
        || output.metric != "none" && selected_metric.is_none()
        || output.period != "none" && selected_period.is_none()
    {
        return Ok(deterministic);
    }

    let mut resolved = deterministic;
    if let Some(entity) = selected_entity {
        resolved.frame.entities = vec![entity.clone()];
        if !resolved.carried.iter().any(|slot| slot.value == entity) {
            resolved.carried.push(CarriedSlot {
                kind: CarriedSlotKind::Entity,
                value: entity,
                source: SlotSource::Model,
            });
        }
    }
    if let Some(metric) = selected_metric {
        resolved.frame.metrics = vec![metric];
    }
    if let Some(period) = selected_period {
        resolved.frame.periods = vec![period];
    }
    resolved.route_hint = match output.route {
        ResolveRoute::Research => RouteHint::Research,
        ResolveRoute::Concept => resolved
            .frame
            .concepts
            .first()
            .cloned()
            .map_or(RouteHint::Clarify, |id| RouteHint::Concept { id }),
        ResolveRoute::General => RouteHint::General,
        ResolveRoute::Clarify => RouteHint::Clarify,
        ResolveRoute::Meta => RouteHint::Meta,
    };
    resolved.confidence = 0.82;
    resolved.frame.confidence = resolved.confidence;
    resolved.standalone = standalone(&resolved.original, &resolved.frame);
    Ok(resolved)
}

fn offered<T: Clone>(id: &str, prefix: char, values: &[T]) -> Option<T> {
    if id == "none" {
        return None;
    }
    let index = id.strip_prefix(prefix)?.parse::<usize>().ok()?;
    values.get(index.checked_sub(1)?).cloned()
}

pub(super) fn catalogue_matches(database: &Database, input: &str) -> Result<Vec<String>, String> {
    database
        .with_connection(|connection| catalogue_names(connection, input))
        .map_err(|error| error.to_string())
}

pub(super) fn catalogue_names(
    connection: &rusqlite::Connection,
    input: &str,
) -> rusqlite::Result<Vec<String>> {
    let haystack = format!(" {} ", words(input));
    // Numeric tickers can also be periods or amounts. Only treat a symbol
    // as a company when it was explicitly marked as a mention.
    let symbols = input
        .split_whitespace()
        .filter_map(|token| token.strip_prefix('@'))
        .map(|token| token.trim_end_matches(['.', ',', '?', '!', '،', '؟', ')']))
        .filter(|symbol| !symbol.is_empty())
        .collect::<Vec<_>>();
    let mut statement = connection.prepare(
        "SELECT canonical_name,aliases,CAST(json_extract(ids,'$.name_ar') AS TEXT),
                CAST(json_extract(ids,'$.ticker') AS TEXT),
                CAST(json_extract(ids,'$.symbol') AS TEXT),
                CAST(json_extract(ids,'$.tadawul_symbol') AS TEXT)
         FROM (SELECT canonical_name,aliases,
                      CASE WHEN json_valid(external_ids) THEN external_ids ELSE '{}' END AS ids
               FROM entities WHERE kind='company')",
    )?;
    let mut found = Vec::new();
    let mut rows = statement.query(params![])?;
    while let Some(row) = rows.next()? {
        let name = row.get::<_, String>(0)?;
        let aliases: Vec<String> =
            serde_json::from_str(&row.get::<_, String>(1)?).unwrap_or_default();
        let arabic = row.get::<_, Option<String>>(2)?;
        let mentioned = std::iter::once(name.as_str())
            .chain(aliases.iter().map(String::as_str))
            .chain(arabic.as_deref())
            .any(|candidate| {
                let candidate = words(candidate);
                candidate.chars().count() >= 2 && haystack.contains(&format!(" {candidate} "))
            });
        if mentioned {
            found.push(name);
        } else if !symbols.is_empty() {
            for column in 3_usize..=5 {
                if let Some(id) = row.get::<_, Option<String>>(column)?
                    && symbols
                        .iter()
                        .any(|symbol| symbol.eq_ignore_ascii_case(&id))
                {
                    found.push(name);
                    break;
                }
            }
        }
    }
    found.sort();
    found.dedup();
    Ok(found)
}

fn carry_entities(
    slots: &[crate::contracts::Slot<crate::contracts::EntityRef>],
    frame: &mut IntentFrame,
    carried: &mut Vec<CarriedSlot>,
) {
    for slot in slots.iter().filter(|slot| slot.salience > 0).take(4) {
        frame.entities.push(slot.value.name.clone());
        carried.push(CarriedSlot {
            kind: CarriedSlotKind::Entity,
            value: slot.value.name.clone(),
            source: carried_source(slot.source),
        });
    }
}

fn carried_source(source: SlotSource) -> SlotSource {
    if source == SlotSource::Pinned {
        SlotSource::Pinned
    } else {
        SlotSource::Carried
    }
}

fn parse_metric(value: &str) -> Option<MetricId> {
    serde_json::from_value(serde_json::Value::String(value.to_owned())).ok()
}

fn metric_order(metric: &MetricId) -> String {
    serde_json::to_value(metric)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_default()
}

fn standalone(original: &str, frame: &IntentFrame) -> String {
    let mut parts = Vec::new();
    parts.extend(frame.entities.iter().cloned());
    parts.extend(frame.metrics.iter().map(metric_order));
    if !frame.periods.is_empty() {
        parts.push(format!("periods {}", frame.periods.join(", ")));
    }
    if !frame.countries.is_empty() {
        parts.push(format!("countries {}", frame.countries.join(", ")));
    }
    if !frame.concepts.is_empty() {
        parts.push(format!("concepts {}", frame.concepts.join(", ")));
    }
    if parts.is_empty() {
        original.to_owned()
    } else {
        format!("{original}\nAbout: {}", parts.join(" · "))
    }
}

fn words(value: &str) -> String {
    router::normalize(value)
        .replace(|character: char| !character.is_alphanumeric(), " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn contains_phrase(value: &str, phrases: &[&str]) -> bool {
    let haystack = format!(" {} ", words(value));
    phrases
        .iter()
        .any(|phrase| haystack.contains(&format!(" {} ", words(phrase))))
}

fn points_back(value: &str) -> bool {
    contains_phrase(
        value,
        &[
            "it",
            "its",
            "they",
            "them",
            "their",
            "this",
            "that",
            "these",
            "those",
            "same",
            "above",
            "here",
            "former",
            "latter",
            "the company",
            "the firm",
            "the group",
            "what about",
            "هذا",
            "هذه",
            "ذلك",
            "تلك",
            "نفس",
            "الشركة",
        ],
    ) || relative_period_request(value)
}

fn has_subject_reference(value: &str) -> bool {
    contains_phrase(
        value,
        &[
            "its",
            "they",
            "them",
            "their",
            "this",
            "that",
            "these",
            "those",
            "same",
            "above",
            "former",
            "latter",
            "the company",
            "the firm",
            "the group",
            "what about",
            "هذا",
            "هذه",
            "ذلك",
            "تلك",
            "نفس",
            "الشركة",
        ],
    ) || (contains_phrase(value, &["it"]) && words(value).split_whitespace().count() <= 5)
}

fn relative_period_request(value: &str) -> bool {
    contains_phrase(
        value,
        &[
            "last year",
            "this year",
            "previous quarter",
            "same period",
            "prior year",
            "العام الماضي",
            "نفس الفترة",
        ],
    )
}

fn starts_with_action(value: &str) -> bool {
    value.split_whitespace().next().is_some_and(|first| {
        matches!(
            first,
            "check"
                | "chart"
                | "plot"
                | "verify"
                | "reconcile"
                | "list"
                | "find"
                | "run"
                | "open"
                | "draft"
                | "export"
                | "track"
                | "watch"
                | "compare"
                | "why"
                | "افحص"
                | "قارن"
        )
    })
}

fn asks_for_current_data(value: &str) -> bool {
    contains_phrase(
        value,
        &[
            "current",
            "latest",
            "today",
            "right now",
            "as of now",
            "حاليا",
            "الآن",
            "احدث",
        ],
    )
}

fn is_meta(value: &str) -> bool {
    contains_phrase(
        value,
        &[
            "name the entity",
            "be more specific",
            "what did you find",
            "summarise this thread",
            "summarize this thread",
            "what should i check next",
            "ماذا وجدت",
            "لخص هذه المحادثة",
        ],
    )
}

pub fn asks_for_next_step(value: &str) -> bool {
    let value = router::normalize(value);
    contains_phrase(
        &value,
        &[
            "suggest",
            "next check",
            "what should i check",
            "what should i look at next",
            "اقترح",
            "الخطوة التالية",
        ],
    )
}

fn names_national_scope(value: &str) -> bool {
    contains_phrase(
        value,
        &[
            "saudi",
            "ksa",
            "the economy",
            "the kingdom",
            "national",
            "nationwide",
            "السعودية",
            "الاقتصاد",
            "المملكة",
            "وطني",
        ],
    )
}

fn is_education(value: &str) -> bool {
    contains_phrase(
        value,
        &[
            "explain",
            "define",
            "what is",
            "what are",
            "how does",
            "how do",
            "why does",
            "why do",
            "why is",
            "why are",
            "walk me through",
            "talk me through",
            "help me understand",
            "teach me",
            "describe",
            "give me an overview",
            "should i",
            "اشرح",
            "ما هو",
            "ما هي",
        ],
    ) || (value.starts_with("can ") && contains_phrase(value, &["be"]))
}

pub(super) fn asks_about_relationship(value: &str) -> bool {
    contains_phrase(
        value,
        &[
            "relationship",
            "relationships",
            "relate to",
            "related to",
            "related party",
            "linked to",
            "connected to",
            "ownership",
            "subsidiary",
            "supplier",
            "customer",
            "counterparty",
            "العلاقة بين",
            "علاقة",
            "ملكية",
        ],
    )
}

pub(super) fn is_comparative(value: &str) -> bool {
    contains_phrase(
        value,
        &[
            "compare",
            "comparison",
            "versus",
            "vs",
            "against",
            "peers",
            "difference between",
            "side by side",
            "قارن",
            "مقارنة",
            "الفرق بين",
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contracts::{
        EntityOrigin, EntityRef, NewThreadInput, Slot, SlotSource, SubjectState, ThreadKind,
    };

    fn thread(database: &Database) -> Uuid {
        super::super::threads::create(
            database,
            NewThreadInput {
                title: "Resolver".into(),
                kind: ThreadKind::View,
                scope: "New analysis".into(),
                period: None,
            },
        )
        .unwrap()
        .id
    }

    #[test]
    fn capitalized_action_and_metric_are_not_an_entity() {
        let database = Database::open_in_memory().unwrap();
        let resolved =
            resolve(&database, thread(&database), "Check EPS against net profit").unwrap();
        assert!(
            !resolved
                .frame
                .entities
                .iter()
                .any(|entity| entity == "Check EPS")
        );
    }

    #[test]
    fn meta_turn_is_not_general_chat() {
        let database = Database::open_in_memory().unwrap();
        let resolved = resolve(
            &database,
            thread(&database),
            "Name the entity, metric, and period explicitly",
        )
        .unwrap();
        assert_eq!(resolved.route_hint, RouteHint::Meta);
    }

    #[test]
    fn named_relationship_and_comparison_ideas_keep_both_companies() {
        let db = Database::open_in_memory().unwrap();
        db.with_connection(|conn| {
            conn.execute_batch(
                "INSERT INTO entities(id,kind,canonical_name,aliases,in_portfolio) VALUES
                ('a','company','North Works','[]',1),
                ('b','company','South Glass','[]',1);",
            )
        })
        .unwrap();
        let thread_id = thread(&db);
        for (prompt, intent) in [
            (
                "What changed for North Works and how does it relate to South Glass?",
                Intent::Relationships,
            ),
            (
                "Show the group relationship between South Glass and North Works, then summarize fresh evidence.",
                Intent::Relationships,
            ),
            (
                "A comparison of North Works and South Glass.",
                Intent::Compare,
            ),
            ("ما الفرق بين North Works و South Glass؟", Intent::Compare),
        ] {
            let result = resolve(&db, thread_id, prompt).unwrap();
            assert_eq!(result.route_hint, RouteHint::Research, "{prompt}");
            assert_eq!(result.frame.intent, intent, "{prompt}");
            assert_eq!(result.frame.entities, vec!["North Works", "South Glass"]);
        }
        let unclear = resolve(
            &db,
            thread_id,
            "Show revenue for North Works or South Glass.",
        )
        .unwrap();
        assert_eq!(unclear.route_hint, RouteHint::Clarify);
    }

    #[test]
    fn named_company_start_idea_reaches_research() {
        let database = Database::open_in_memory().unwrap();
        let thread_id = thread(&database);
        let resolved = resolve(
            &database,
            thread_id,
            "Show what exists for Al Yamamah Steel Industries Co. and suggest the next useful check.",
        )
        .unwrap();

        assert_eq!(resolved.route_hint, RouteHint::Research);
        assert_eq!(
            resolved.frame.entities,
            vec!["Al Yamamah Steel Industries Co"]
        );
        assert!(
            resolved
                .standalone
                .contains("Al Yamamah Steel Industries Co.")
        );

        let meta = resolve(&database, thread_id, "What should I check next?").unwrap();
        assert_eq!(meta.route_hint, RouteHint::Meta);
    }

    #[test]
    fn pinned_company_survives_meta_general_and_company_concept_collisions() {
        let database = Database::open_in_memory().unwrap();
        let thread_id = thread(&database);
        let turn = Uuid::new_v4();
        let mut pins = SubjectState::default();
        pins.entities.push(Slot {
            value: EntityRef {
                id: Some("al-kuzama".into()),
                name: "Al Kuzama Trading Co.".into(),
                origin: EntityOrigin::User,
            },
            source: SlotSource::Typed,
            turn,
            salience: 3,
        });
        pins.metrics.push(Slot {
            value: "net_income".into(),
            source: SlotSource::Typed,
            turn,
            salience: 3,
        });
        thread_state::set_pins(&database, thread_id, pins).unwrap();

        for request in [
            "What about its cash flow?",
            "Why did net profit fall in 2025?",
            "Check EPS against net profit",
            "Is this consistent with the annual figures?",
            "Compare with last year",
            "Are its prices rising?",
        ] {
            let resolved = resolve(&database, thread_id, request).unwrap();
            assert_eq!(resolved.route_hint, RouteHint::Research, "{request}");
            assert!(
                resolved
                    .frame
                    .entities
                    .contains(&"Al Kuzama Trading Co.".to_owned()),
                "{request}"
            );
            assert!(resolved.standalone.contains("Al Kuzama Trading Co."));
        }

        let meta = resolve(
            &database,
            thread_id,
            "Name the entity, metric, and period explicitly",
        )
        .unwrap();
        assert_eq!(meta.route_hint, RouteHint::Meta);
        assert!(
            meta.frame
                .entities
                .contains(&"Al Kuzama Trading Co.".into())
        );
    }
}
