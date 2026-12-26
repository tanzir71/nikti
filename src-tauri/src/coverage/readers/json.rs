use std::collections::BTreeSet;

use serde_json::Value;

use crate::coverage::{RawTable, ReadTables};

pub fn read(body: &[u8]) -> Result<ReadTables, String> {
    let root: Value = serde_json::from_slice(body).map_err(|error| error.to_string())?;
    let records = match &root {
        Value::Array(records) => records,
        Value::Object(_) => ["data", "records", "results"]
            .iter()
            .find_map(|key| root.get(*key).and_then(Value::as_array))
            .ok_or("JSON does not contain an array of records")?,
        _ => return Err("JSON table must be an array or records wrapper".into()),
    };
    let mut keys = BTreeSet::new();
    for record in records {
        let object = record.as_object().ok_or("JSON record is not an object")?;
        keys.extend(object.keys().cloned());
    }
    let headers = keys.into_iter().collect::<Vec<_>>();
    let mut rows = vec![headers.clone()];
    for record in records {
        let object = record.as_object().expect("validated above");
        rows.push(
            headers
                .iter()
                .map(|key| object.get(key).map_or_else(String::new, scalar))
                .collect(),
        );
    }
    Ok(ReadTables {
        tables: vec![RawTable {
            sheet: None,
            rows,
            footnote_rows: Vec::new(),
        }],
        hidden_sheets: Vec::new(),
        encoding: Some("utf-8".into()),
    })
}

fn scalar(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(value) => value.clone(),
        Value::Number(value) => value.to_string(),
        Value::Bool(value) => value.to_string(),
        value => value.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unions_keys_and_keeps_exact_number_literals() {
        let read = read(br#"{"records":[{"period":"2026-01","value":1.2300},{"period":"2026-02","other":"x"}]}"#).unwrap();
        assert_eq!(read.tables[0].rows.len(), 3);
        let value_index = read.tables[0].rows[0]
            .iter()
            .position(|cell| cell == "value")
            .unwrap();
        assert_eq!(read.tables[0].rows[1][value_index], "1.2300");
    }
}
