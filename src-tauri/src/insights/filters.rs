//! Saved Library views belong to the active portfolio, including a separate
//! set for the sample workspace. A filter contains no cached search results.
use crate::AppState;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::State;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ShelfFilter {
    group: String,
    collection: String,
    query: String,
    order: String,
}

impl ShelfFilter {
    fn validate(&self) -> Result<(), String> {
        if !matches!(
            self.collection.as_str(),
            "Everything" | "Filings" | "Transcripts" | "Calls" | "My uploads" | "Open data"
        ) || !matches!(
            self.order.as_str(),
            "Biggest change" | "Newest" | "Most opened"
        ) || self.group.len() > 512
            || self.query.chars().count() > 500
            || self
                .group
                .chars()
                .chain(self.query.chars())
                .any(char::is_control)
            || !(matches!(self.group.as_str(), "" | "public" | "unassigned")
                || self
                    .group
                    .strip_prefix("company/")
                    .is_some_and(|id| !id.trim().is_empty()))
        {
            return Err(
                "Choose a valid Library filter and limit the search to 500 characters.".into(),
            );
        }
        Ok(())
    }
}

fn read(db: &Connection) -> rusqlite::Result<Vec<ShelfFilter>> {
    let mut q = db.prepare(
        "SELECT value FROM app_metadata WHERE key GLOB 'library.filter.*' ORDER BY rowid DESC",
    )?;
    q.query_map([], |r| {
        let json: String = r.get(0)?;
        serde_json::from_str(&json).map_err(crate::models::store::json_error)
    })?
    .collect()
}

fn store(
    db: &mut Connection,
    filter: &ShelfFilter,
    save: bool,
) -> rusqlite::Result<Vec<ShelfFilter>> {
    let value = serde_json::to_string(filter).map_err(crate::models::store::json_error)?;
    let key = format!(
        "library.filter.{}",
        hex::encode(Sha256::digest(value.as_bytes()))
    );
    let tx = db.transaction()?;
    if save {
        tx.execute(
            "INSERT INTO app_metadata(key,value) VALUES(?1,?2) ON CONFLICT(key) DO NOTHING",
            params![key, value],
        )?;
    } else {
        tx.execute(
            "DELETE FROM app_metadata WHERE key=?1 AND value=?2",
            params![key, value],
        )?;
    }
    let filters = read(&tx)?;
    tx.commit()?;
    Ok(filters)
}

#[tauri::command]
pub fn shelf_filters(
    state: State<'_, AppState>,
    filter: Option<ShelfFilter>,
    save: Option<bool>,
) -> Result<Vec<ShelfFilter>, String> {
    state.require_portfolio()?;
    match (filter, save) {
        (None, None) => state.database.with_connection(|db| read(db)),
        (Some(filter), Some(save)) => {
            filter.validate()?;
            state
                .database
                .with_connection(|db| store(db, &filter, save))
        }
        _ => return Err("Choose a Library filter to save or remove.".into()),
    }
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_identity_includes_company_and_order_and_removes_only_that_filter() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE app_metadata(key TEXT PRIMARY KEY,value TEXT NOT NULL);
                         INSERT INTO app_metadata VALUES('other','unrelated');",
        )
        .unwrap();
        let a = ShelfFilter {
            group: "company/a".into(),
            collection: "Filings".into(),
            query: "net sales".into(),
            order: "Newest".into(),
        };
        let b = ShelfFilter {
            group: "company/b".into(),
            ..a.clone()
        };
        let c = ShelfFilter {
            order: "Most opened".into(),
            ..a.clone()
        };
        a.validate().unwrap();
        assert_eq!(store(&mut db, &a, true).unwrap(), vec![a.clone()]);
        assert_eq!(store(&mut db, &a, true).unwrap().len(), 1);
        store(&mut db, &b, true).unwrap();
        store(&mut db, &c, true).unwrap();
        assert_eq!(store(&mut db, &a, false).unwrap(), vec![c, b]);
        assert!(
            ShelfFilter {
                group: "other".into(),
                ..a
            }
            .validate()
            .is_err()
        );
    }
}
