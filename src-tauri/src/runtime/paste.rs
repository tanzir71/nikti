//! Content-addressed import for tables pasted into a composer.
use std::path::Path;

use chrono::Utc;
use regex::Regex;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::index::database::Database;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PastedShape {
    MetricByPeriod,
    NeedsMapping,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PastedMapping {
    pub header_row: usize,
    pub metric_column: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PastedTable {
    pub id: String,
    pub document_id: String,
    pub rows: usize,
    pub columns: usize,
    pub shape: PastedShape,
    pub mapping: Option<PastedMapping>,
    pub locators: Vec<String>,
}

pub fn import(
    database: &Database,
    app_data_dir: &Path,
    thread_id: Uuid,
    raw: String,
    cells: Vec<Vec<String>>,
    entity_id: Option<String>,
) -> Result<PastedTable, String> {
    validate(&raw, &cells)?;
    let rows = cells.len();
    let columns = cells.iter().map(Vec::len).max().unwrap_or_default();
    let mapping = detect_mapping(&cells);
    let shape = if mapping.is_some() {
        PastedShape::MetricByPeriod
    } else {
        PastedShape::NeedsMapping
    };
    let raw_sha256 = hex(Sha256::digest(raw.as_bytes()).as_slice());
    let document_id = format!("pasted:{}", &raw_sha256[..24]);
    let table_id = stable_id(&format!("{thread_id}:{raw_sha256}"));
    let relative_path = format!("pasted/{raw_sha256}.txt");
    Database::ensure_relative_path(Path::new(&relative_path)).map_err(|error| error.to_string())?;
    let absolute_path = app_data_dir.join(&relative_path);
    if let Some(parent) = absolute_path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    if !absolute_path.exists() {
        std::fs::write(&absolute_path, raw.as_bytes()).map_err(|error| error.to_string())?;
    }
    let mapping_json = mapping
        .as_ref()
        .map(serde_json::to_string)
        .transpose()
        .map_err(|error| error.to_string())?;
    let now = Utc::now().timestamp();
    let locators = cells
        .iter()
        .enumerate()
        .flat_map(|(row, values)| {
            values
                .iter()
                .enumerate()
                .map(move |(column, _)| format!("R{}C{}", row + 1, column + 1))
        })
        .collect::<Vec<_>>();

    database.with_connection(|connection| {
        let transaction = connection.transaction()?;
        transaction.execute(
            "INSERT INTO documents(id,source,company_id,relative_path,content_hash,page_count,indexed_at,fetched_at)
             VALUES(?1,'local',?2,?3,?4,1,?5,?5)
             ON CONFLICT(id) DO UPDATE SET company_id=COALESCE(documents.company_id,excluded.company_id)",
            params![document_id, entity_id, relative_path, raw_sha256, now],
        )?;
        for (row_index, row) in cells.iter().enumerate() {
            for (column_index, value) in row.iter().enumerate() {
                let locator = format!("R{}C{}", row_index + 1, column_index + 1);
                let cell_hash = hex(Sha256::digest(value.as_bytes()).as_slice());
                let ordinal = (row_index * columns + column_index) as i64;
                transaction.execute(
                    "INSERT INTO chunks(document_id,ordinal,text,page,bbox,section,token_count,content_hash)
                     VALUES(?1,?2,?3,0,?4,?5,?6,?7)
                     ON CONFLICT(document_id,ordinal) DO UPDATE SET
                       text=excluded.text,bbox=excluded.bbox,section=excluded.section,
                       token_count=excluded.token_count,content_hash=excluded.content_hash",
                    params![document_id, ordinal, value, locator, locator, value.split_whitespace().count() as i64, cell_hash],
                )?;
                transaction.execute(
                    "INSERT INTO pasted_cells(table_id,row_index,column_index,locator,value)
                     VALUES(?1,?2,?3,?4,?5)
                     ON CONFLICT(table_id,row_index,column_index) DO UPDATE SET
                       locator=excluded.locator,value=excluded.value",
                    params![table_id, row_index as i64, column_index as i64, locator, value],
                )?;
            }
        }
        transaction.execute(
            "INSERT INTO pasted_tables(id,thread_id,document_id,entity_id,raw_sha256,rows,columns,shape,mapping,created_at)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)
             ON CONFLICT(thread_id,raw_sha256) DO UPDATE SET
               entity_id=COALESCE(excluded.entity_id,pasted_tables.entity_id),mapping=excluded.mapping",
            params![table_id, thread_id.to_string(), document_id, entity_id, raw_sha256, rows as i64, columns as i64, shape_name(shape), mapping_json, now],
        )?;
        transaction.execute(
            "INSERT INTO thread_documents(thread_id,document_id,attached_at) VALUES(?1,?2,?3)
             ON CONFLICT(thread_id,document_id) DO NOTHING",
            params![thread_id.to_string(), document_id, now],
        )?;
        transaction.execute("UPDATE data_epoch SET value=value+1 WHERE id=1", [])?;
        transaction.execute("DELETE FROM start_model_cache", [])?;
        transaction.commit()
    }).map_err(|error| error.to_string())?;

    Ok(PastedTable {
        id: table_id,
        document_id,
        rows,
        columns,
        shape,
        mapping,
        locators,
    })
}

fn validate(raw: &str, cells: &[Vec<String>]) -> Result<(), String> {
    if raw.is_empty() || raw.as_bytes().len() > 3_000_000 {
        return Err("pasted content must be between 1 byte and 3 MB".into());
    }
    if cells.len() < 2 || cells.len() > 200 {
        return Err("pasted tables must contain 2–200 rows".into());
    }
    let columns = cells.iter().map(Vec::len).max().unwrap_or_default();
    if columns < 2 || columns > 30 || cells.iter().any(|row| row.len() != columns) {
        return Err("pasted tables must be rectangular with 2–30 columns".into());
    }
    if cells
        .iter()
        .flatten()
        .any(|cell| cell.chars().count() > 500 || cell.contains('\0'))
    {
        return Err("each pasted cell must be at most 500 characters".into());
    }
    Ok(())
}

fn detect_mapping(cells: &[Vec<String>]) -> Option<PastedMapping> {
    let period =
        Regex::new(r"(?i)^(?:fy\s*)?\d{4}$|^(?:q[1-4]|h[12])\s*\d{4}$").expect("period regex");
    let period_count = cells
        .first()?
        .iter()
        .skip(1)
        .filter(|value| period.is_match(value.trim()))
        .count();
    const METRICS: [&str; 13] = [
        "revenue",
        "sales",
        "net income",
        "profit",
        "ebit",
        "ebitda",
        "cash",
        "debt",
        "borrowings",
        "receivables",
        "assets",
        "liabilities",
        "equity",
    ];
    let metric_count = cells
        .iter()
        .skip(1)
        .filter(|row| {
            row.first().is_some_and(|value| {
                let normalized = value.trim().to_ascii_lowercase();
                METRICS.iter().any(|metric| normalized.contains(metric))
            })
        })
        .count();
    (period_count >= 2 && metric_count >= 1).then_some(PastedMapping {
        header_row: 0,
        metric_column: 0,
    })
}

fn shape_name(shape: PastedShape) -> &'static str {
    match shape {
        PastedShape::MetricByPeriod => "metric_by_period",
        PastedShape::NeedsMapping => "needs_mapping",
    }
}

fn stable_id(value: &str) -> String {
    format!(
        "paste:{}",
        &hex(Sha256::digest(value.as_bytes()).as_slice())[..24]
    )
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        contracts::{NewThreadInput, ThreadKind},
        runtime::threads,
    };

    #[test]
    fn pasted_table_is_content_addressed_and_every_cell_has_a_locator() {
        let database = Database::open_in_memory().unwrap();
        let thread = threads::create(
            &database,
            NewThreadInput {
                title: "Paste".into(),
                kind: ThreadKind::View,
                scope: "Test".into(),
                period: None,
            },
        )
        .unwrap();
        let directory = tempfile::tempdir().unwrap();
        let cells = vec![
            vec!["Metric".into(), "FY2023".into(), "FY2024".into()],
            vec!["Revenue".into(), "10".into(), "12".into()],
        ];
        let table = import(
            &database,
            directory.path(),
            thread.id,
            "Metric\tFY2023\tFY2024\nRevenue\t10\t12".into(),
            cells,
            None,
        )
        .unwrap();
        assert_eq!(table.shape, PastedShape::MetricByPeriod);
        assert_eq!(
            table.locators,
            ["R1C1", "R1C2", "R1C3", "R2C1", "R2C2", "R2C3"]
        );
        let (pasted, chunks): (i64, i64) = database
            .with_connection(|connection| {
                Ok((
                    connection
                        .query_row("SELECT count(*) FROM pasted_tables", [], |row| row.get(0))?,
                    connection.query_row(
                        "SELECT count(*) FROM chunks WHERE document_id=?1",
                        [&table.document_id],
                        |row| row.get(0),
                    )?,
                ))
            })
            .unwrap();
        assert_eq!((pasted, chunks), (1, 6));
    }
}
