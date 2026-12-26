use crate::{AppState, Database, contracts::WorkspaceId, identity::USER_ID};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use tauri::State;
use uuid::Uuid;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Match {
    pub entity_id: String,
    source: String,
    pub record_id: String,
    fingerprint: String,
    company: Value,
    entry: Value,
    pub decision: Option<bool>,
}

fn key(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}
fn err(e: impl ToString) -> String {
    e.to_string()
}
fn fields(name: &str, data: &Value) -> Value {
    json!({"name":name,"country":data.get("country").or_else(||data.get("jurisdiction")),
        "registered":data.get("registered").or_else(||data.get("registration_year")),
        "identifier":data.get("identifier").or_else(||data.get("lei")).or_else(||data.get("cr"))})
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Screening {
    pub companies: usize,
    pub lists: BTreeMap<String, i64>,
    pub stale: Vec<String>,
    pub hits: Vec<Match>,
}

pub(crate) fn matches(state: &AppState, only: Option<&str>) -> Result<Screening, String> {
    let Some(reference) = &state.reference else {
        return Ok(Screening::default());
    };
    if state.database.active_workspace() == WorkspaceId::Sample {
        return Ok(Screening::default());
    }
    let screening = state
        .database
        .with_connection(|db| screen(db, Some(reference), only))
        .map_err(err)?;
    Ok(screening)
}

// The caller already holds the portfolio connection, including during a scheduled
// run. Only the independent public database is opened inside this function.
pub(crate) fn screen(
    db: &Connection,
    reference: Option<&Database>,
    only: Option<&str>,
) -> rusqlite::Result<Screening> {
    let selected = only.map(|id| BTreeSet::from([id.to_owned()]));
    screen_selected(db, reference, selected.as_ref())
}

/// Look up the graph's named entities against one cached list snapshot.
/// None retains the watchlist scope. An explicit empty set matches nothing.
pub(super) fn screen_selected(
    db: &Connection,
    reference: Option<&Database>,
    ids: Option<&BTreeSet<String>>,
) -> rusqlite::Result<Screening> {
    let selected = ids.map(|set| json!(set).to_string());
    let mut names = BTreeMap::<String, Vec<(String, Value)>>::new();
    let mut query = db.prepare(
        "SELECT id, canonical_name, external_ids FROM entities
         WHERE (?1 IS NULL AND in_portfolio=1) OR id IN (SELECT value FROM json_each(?1)) ORDER BY id",
    )?;
    let mut rows = query.query([selected])?;
    while let Some(r) = rows.next()? {
        let name: String = r.get(1)?;
        let normalized = key(&name);
        if normalized.is_empty() {
            continue;
        }
        let data = serde_json::from_str(&r.get::<_, String>(2)?).unwrap_or(Value::Null);
        names
            .entry(normalized)
            .or_default()
            .push((r.get(0)?, fields(&name, &data)));
    }

    let mut result = Screening {
        companies: names.values().map(Vec::len).sum(),
        ..Default::default()
    };
    let Some(reference) = reference else {
        return Ok(result);
    };
    if names.is_empty() {
        return Ok(result);
    }
    // The connectors ingest a complete list at a single fetch time. Older
    // snapshots can contain removed names and must not resurrect an old match.
    reference.with_connection(|public| {
        let mut query=public.prepare(
            "WITH latest AS (
                SELECT source_id, max(fetched_at) AS fetched_at FROM fact_claims
                WHERE active=1 AND model_id='sanctions.designation' AND source_id IN ('ofac','un_sanctions')
                GROUP BY source_id
            )
            SELECT source_id, entity_id, value, extra_json, fetched_at FROM fact_claims
            JOIN latest USING (source_id, fetched_at)
            WHERE active=1 AND model_id='sanctions.designation' ORDER BY source_id, entity_id"
        )?;
        let mut rows = query.query([])?;
        let mut found = BTreeSet::new();
        while let Some(r) = rows.next()? {
            let source: String = r.get(0)?;
            result.lists.insert(source.clone(), r.get(4)?);
            let record: String = r.get(1)?;
            let primary: String = r.get(2)?;
            let data: Value = serde_json::from_str(&r.get::<_, String>(3)?).unwrap_or(Value::Null);
            let aliases: Vec<String> = match &data["aliases"] {
                Value::String(encoded) => serde_json::from_str(encoded).unwrap_or_default(),
                Value::Array(values) => values.iter().filter_map(Value::as_str).map(str::to_owned).collect(),
                _ => vec![],
            };
            for name in std::iter::once(&primary).chain(aliases.iter()) {
                let Some(people) = names.get(&key(name)) else { continue; };
                for (id, company) in people {
                    if !found.insert((id.clone(), source.clone(), record.clone())) { continue; }
                    let entry = fields(&primary, &data);
                    let fingerprint = hex::encode(Sha256::digest(
                        json!([id,company,source,record,entry,data]).to_string()
                    ));
                    result.hits.push(Match {
                        entity_id: id.clone(), source: source.clone(), record_id: record.clone(),
                        fingerprint, company: company.clone(), entry, decision: None,
                    });
                }
            }
        }
        Ok(())
    }).map_err(|e| rusqlite::Error::InvalidParameterName(e.to_string()))?;
    let now = chrono::Utc::now().timestamp();
    for (source, &at) in &result.lists {
        if !current(at, now) {
            result.stale.push(source.clone());
        }
    }
    let mut decisions = db.prepare(
        "SELECT same_entity FROM sanction_match_reviews
        WHERE entity_id=?1 AND source=?2 AND record_id=?3 AND fingerprint=?4
        ORDER BY decided_at DESC,rowid DESC LIMIT 1",
    )?;
    for hit in &mut result.hits {
        hit.decision = decisions
            .query_row(
                params![hit.entity_id, hit.source, hit.record_id, hit.fingerprint],
                |r| r.get(0),
            )
            .optional()?;
    }
    Ok(result)
}

fn current(at: i64, now: i64) -> bool {
    at > 0
        && at <= now
        && now.abs_diff(at) <= crate::sources::connectors::SANCTIONS_MAX_AGE.as_secs()
}

#[tauri::command]
pub fn sanction_match_review(
    state: State<'_, AppState>,
    entity_id: String,
    fingerprint: String,
    same: bool,
) -> Result<(), String> {
    state.require_primary_workspace()?;
    let hit = matches(&state, Some(&entity_id))?
        .hits
        .into_iter()
        .find(|h| h.fingerprint == fingerprint)
        .ok_or("The list entry has changed. Review the current record.")?;
    state
        .database
        .with_connection(|db| {
            db.execute(
                "INSERT INTO sanction_match_reviews VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
                params![
                    Uuid::new_v4().to_string(),
                    entity_id,
                    hit.source,
                    hit.record_id,
                    fingerprint,
                    same,
                    USER_ID,
                    chrono::Utc::now().timestamp()
                ],
            )
        })
        .map(|_| ())
        .map_err(err)
}

#[cfg(test)]
mod freshness_tests {
    #[test]
    fn list_age_respects_connector_limit_and_rejects_future_times() {
        let max = crate::sources::connectors::SANCTIONS_MAX_AGE.as_secs() as i64;
        let now = 2 * max;
        assert!(super::current(now - max, now));
        assert!(!super::current(now - max - 1, now));
        assert!(!super::current(now + 1, now));
        assert!(!super::current(0, now));
    }

    #[test]
    fn explicit_graph_scope_can_include_a_non_held_child_without_adding_other_holdings() {
        let db = rusqlite::Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE entities(id TEXT,canonical_name TEXT,external_ids TEXT,in_portfolio INTEGER);
            INSERT INTO entities VALUES('parent','Parent','{}',1),('child','Child','{}',0),('outside','Other','{}',1);").unwrap();
        let ids = std::collections::BTreeSet::from(["child".to_owned()]);
        assert_eq!(
            super::screen_selected(&db, None, Some(&ids))
                .unwrap()
                .companies,
            1
        );
        assert_eq!(
            super::screen_selected(&db, None, Some(&Default::default()))
                .unwrap()
                .companies,
            0
        );
        assert_eq!(super::screen(&db, None, None).unwrap().companies, 2);
    }
}
