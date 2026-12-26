use std::collections::BTreeMap;

use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SamaTable {
    pub request_id: Option<String>,
    pub table_name: String,
    pub columns: Vec<String>,
    pub rows: Vec<BTreeMap<String, String>>,
    pub footnotes: Vec<String>,
    pub horizontal: bool,
}

pub fn parse(body: &[u8], expected_columns: &[String]) -> Result<SamaTable, String> {
    super::challenge::detect("application/json", body, false)
        .map(|challenge| {
            Err(format!(
                "SAMA statistical API returned a challenge: {challenge:?}"
            ))
        })
        .unwrap_or(Ok(()))?;
    let root: Value =
        serde_json::from_slice(body).map_err(|error| format!("invalid SAMA JSON: {error}"))?;
    let level = root
        .pointer("/d/Result")
        .ok_or("SAMA response is missing d.Result")?;
    if level.get("HasError").and_then(Value::as_bool) == Some(true) {
        return Err(level
            .get("Message")
            .and_then(Value::as_str)
            .unwrap_or("SAMA returned an error")
            .into());
    }
    let table = level.get("Result").unwrap_or(level);
    let owned;
    let table = if let Some(encoded) = table.as_str() {
        owned = serde_json::from_str::<Value>(encoded)
            .map_err(|error| format!("invalid nested SAMA result: {error}"))?;
        &owned
    } else {
        table
    };
    let columns = table
        .get("ColumnsDef")
        .and_then(Value::as_array)
        .map(|columns| {
            columns
                .iter()
                .filter_map(|column| {
                    ["ColTitle", "ColumnTitle", "Name", "name"]
                        .into_iter()
                        .find_map(|key| scalar(column.get(key)))
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    if !expected_columns.is_empty() && expected_columns != columns.as_slice() {
        return Err(format!(
            "SAMA table shape drift: expected {expected_columns:?}, received {columns:?}"
        ));
    }
    let empty_rows = Vec::new();
    let rows = table
        .get("RowsData")
        .and_then(Value::as_array)
        .unwrap_or(&empty_rows)
        .iter()
        .map(|row| {
            if let Some(object) = row.as_object() {
                return object
                    .iter()
                    .filter_map(|(key, value)| {
                        scalar(Some(value)).map(|value| (key.clone(), value))
                    })
                    .collect();
            }
            row.as_array()
                .map(|values| {
                    values
                        .iter()
                        .enumerate()
                        .filter_map(|(index, value)| {
                            scalar(Some(value)).map(|value| {
                                (
                                    columns
                                        .get(index)
                                        .cloned()
                                        .unwrap_or_else(|| format!("column_{index}")),
                                    value,
                                )
                            })
                        })
                        .collect()
                })
                .unwrap_or_default()
        })
        .collect::<Vec<_>>();
    if columns.is_empty() || rows.is_empty() {
        return Err("SAMA statistical table is empty".into());
    }
    Ok(SamaTable {
        request_id: scalar(table.get("RequestId")),
        table_name: scalar(table.get("TableName"))
            .unwrap_or_else(|| "SAMA statistical table".into()),
        columns,
        rows,
        footnotes: table
            .get("FootNotes")
            .and_then(Value::as_array)
            .map(|values| {
                values
                    .iter()
                    .filter_map(|value| scalar(Some(value)))
                    .collect()
            })
            .unwrap_or_default(),
        horizontal: table
            .get("IsHorizontal")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    })
}

fn scalar(value: Option<&Value>) -> Option<String> {
    match value? {
        Value::String(value) => Some(value.trim().into()),
        Value::Number(value) => Some(value.to_string()),
        Value::Bool(value) => Some(value.to_string()),
        object => object.get("Value").and_then(|value| scalar(Some(value))),
    }
    .filter(|value| !value.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unwraps_dotnet_result_and_preserves_string_values() {
        let body=br#"{"d":{"Result":{"HasError":false,"Result":{"RequestId":"r1","TableName":"Monthly Avg. 3M SAIBOR","ColumnsDef":[{"ColTitle":"Month"},{"ColTitle":"Value"}],"RowsData":[["2026-08","4.833819"]],"FootNotes":["Average"],"IsHorizontal":false}}}}"#;
        let table = parse(body, &["Month".into(), "Value".into()]).unwrap();
        assert_eq!(table.rows[0]["Value"], "4.833819");
        assert!(!table.horizontal);
    }
}
