use std::collections::{BTreeMap, BTreeSet};

use rusqlite::params;
use uuid::Uuid;

use crate::{
    contracts::{FollowUp, FollowUpCategory, FollowUpCost, FollowUpReadiness, WorkspaceId},
    index::database::Database,
};

pub(super) fn select(
    database: &Database,
    thread_id: Option<Uuid>,
    mut candidates: Vec<FollowUp>,
) -> Result<Vec<FollowUp>, String> {
    if database.active_workspace() == WorkspaceId::Sample {
        candidates.retain(|candidate| candidate.template_id != "floor.sample");
    }
    let history = history(database, thread_id)?;
    let request = latest_request(database, thread_id).unwrap_or_default();
    let has_content = candidates
        .iter()
        .filter(|candidate| !candidate.template_id.starts_with("floor."))
        .count()
        >= 2;
    let mut scored = candidates
        .into_iter()
        .enumerate()
        .map(|(ordinal, candidate)| {
            let ready = match candidate.readiness {
                FollowUpReadiness::Ready { .. } => 2.0,
                FollowUpReadiness::Unlockable { .. } => 0.8,
                FollowUpReadiness::NeedsModel => 0.0,
            };
            let novelty = if history.shown.contains(&candidate.template_id) {
                0.0
            } else {
                1.0
            };
            let repeat = if history.clicked.contains(&candidate.template_id) {
                2.0
            } else {
                0.0
            };
            let cost = match candidate.cost {
                FollowUpCost::Network => 0.3,
                FollowUpCost::Model => 0.5,
                _ => 0.0,
            };
            let relevance = relevance(candidate.category, &request);
            let signal_strength = if candidate.template_id.starts_with("signal.") {
                1.5
            } else {
                0.0
            };
            let floor_penalty = if has_content && candidate.template_id.starts_with("floor.") {
                1.0
            } else if candidate.template_id.starts_with("gap.recovery.") {
                1.25
            } else {
                0.0
            };
            (
                ready + novelty - repeat - cost + relevance + signal_strength - floor_penalty,
                ordinal,
                candidate,
            )
        })
        .collect::<Vec<_>>();
    scored.sort_by(|left, right| {
        right
            .0
            .partial_cmp(&left.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(left.1.cmp(&right.1))
    });

    let mut selected = Vec::new();
    let mut categories = BTreeSet::new();
    for (_, _, candidate) in &scored {
        if selected.len() >= 4 {
            break;
        }
        if categories.insert(category_key(candidate.category)) {
            selected.push(candidate.clone());
        }
    }
    for (_, _, candidate) in scored {
        if selected.len() >= 5 {
            break;
        }
        if !selected.iter().any(|item| item.id == candidate.id) {
            selected.push(candidate);
        }
    }
    Ok(selected)
}

fn latest_request(database: &Database, thread_id: Option<Uuid>) -> Result<String, String> {
    let Some(thread_id) = thread_id else {
        return Ok(String::new());
    };
    database
        .with_connection(|connection| {
            connection.query_row(
                "SELECT resolution_json FROM thread_message_resolution resolution
                 JOIN thread_messages message ON message.id=resolution.message_id
                 WHERE message.thread_id=?1 ORDER BY message.ordinal DESC LIMIT 1",
                [thread_id.to_string()],
                |row| row.get::<_, String>(0),
            )
        })
        .map_err(|error| error.to_string())
        .and_then(|encoded| {
            serde_json::from_str::<crate::contracts::ResolvedTurn>(&encoded)
                .map(|resolved| resolved.original.to_ascii_lowercase())
                .map_err(|error| error.to_string())
        })
}

fn relevance(category: FollowUpCategory, request: &str) -> f32 {
    let contains = |needles: &[&str]| needles.iter().any(|needle| request.contains(needle));
    match category {
        FollowUpCategory::Verify if contains(&["check", "verify", "reconcile"]) => 1.5,
        FollowUpCategory::Deepen if contains(&["trend", "over time", "why"]) => 1.25,
        FollowUpCategory::Compare if contains(&["compare", "peers", " vs "]) => 1.25,
        FollowUpCategory::Visualize if contains(&["chart", "plot", "visual"]) => 1.5,
        _ => 0.0,
    }
}

#[derive(Default)]
struct History {
    shown: BTreeSet<String>,
    clicked: BTreeSet<String>,
}

fn history(database: &Database, thread_id: Option<Uuid>) -> Result<History, String> {
    let Some(thread_id) = thread_id else {
        return Ok(History::default());
    };
    database
        .with_connection(|connection| {
            let mut history = History::default();
            let mut statement = connection.prepare(
                "SELECT f.payload,
                        MAX(CASE WHEN e.event='clicked' THEN 1 ELSE 0 END)
                 FROM follow_ups f LEFT JOIN follow_up_events e
                   ON e.follow_up_id=f.id AND e.thread_id=f.thread_id
                 WHERE f.thread_id=?1
                 GROUP BY f.anchor_kind,f.anchor_id,f.id,f.data_epoch
                 ORDER BY f.created_at DESC LIMIT 15",
            )?;
            let rows = statement
                .query_map(params![thread_id.to_string()], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)? == 1))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            let mut latest = BTreeMap::<String, bool>::new();
            for (payload, clicked) in rows {
                if let Ok(follow_up) = serde_json::from_str::<FollowUp>(&payload) {
                    history.shown.insert(follow_up.template_id.clone());
                    latest
                        .entry(follow_up.template_id)
                        .and_modify(|value| *value |= clicked)
                        .or_insert(clicked);
                }
            }
            history.clicked.extend(
                latest
                    .into_iter()
                    .filter_map(|(template, clicked)| clicked.then_some(template)),
            );
            Ok(history)
        })
        .map_err(|error| error.to_string())
}

fn category_key(category: FollowUpCategory) -> u8 {
    match category {
        FollowUpCategory::Deepen => 0,
        FollowUpCategory::Compare => 1,
        FollowUpCategory::Verify => 2,
        FollowUpCategory::Visualize => 3,
        FollowUpCategory::Produce => 4,
        FollowUpCategory::Monitor => 5,
        FollowUpCategory::Unblock => 6,
        FollowUpCategory::Explore => 7,
    }
}
