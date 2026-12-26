//! Bounded analyst CSV input. Cell strings and source bytes are never normalized.
use std::collections::{BTreeMap, BTreeSet};

pub const MAX_BYTES: usize = 128 * 1024;
pub const MAX_ROWS: usize = 1000;
pub const MAX_COLUMNS: usize = 50;

#[derive(Debug, Clone, PartialEq)]
pub struct Dataset {
    pub columns: Vec<String>,
    pub labels: BTreeMap<String, String>,
    pub rows: Vec<BTreeMap<String, String>>,
}

pub fn parse_csv(bytes: &[u8]) -> Result<Dataset, String> {
    if bytes.is_empty() || bytes.len() > MAX_BYTES {
        return Err("Analyst CSV must contain between 1 byte and 128 KiB".into());
    }
    let mut reader = csv::ReaderBuilder::new().flexible(false).from_reader(bytes);
    let headers = reader
        .headers()
        .map_err(|e| format!("Invalid UTF-8 CSV header: {e}"))?
        .clone();
    if headers.is_empty() || headers.len() > MAX_COLUMNS {
        return Err("Analyst CSV requires 1–50 columns".into());
    }
    let mut seen = BTreeSet::new();
    for header in &headers {
        if header.trim().is_empty()
            || header.len() > 160
            || header.chars().any(char::is_control)
            || matches!(header, "__proto__" | "constructor" | "prototype")
            || !seen.insert(header)
        {
            return Err("CSV headers must be nonempty, unique, bounded and free of reserved keys or control characters".into());
        }
    }
    // Stable field identifiers keep arbitrary original headers usable in the
    // closed terminal grammar and separate data from internal metadata keys.
    let columns = (1..=headers.len())
        .map(|i| format!("c{i}"))
        .collect::<Vec<_>>();
    let labels = columns
        .iter()
        .cloned()
        .zip(headers.iter().map(str::to_owned))
        .collect();
    let mut rows = Vec::new();
    for record in reader.records() {
        let record = record.map_err(|e| format!("Invalid or ragged CSV record: {e}"))?;
        if rows.len() == MAX_ROWS {
            return Err("Analyst CSV cannot exceed 1,000 data rows".into());
        }
        if record.iter().any(|cell| cell.chars().any(|c| c == '\0')) {
            return Err("CSV cells cannot contain NUL characters".into());
        }
        rows.push(
            columns
                .iter()
                .cloned()
                .zip(record.iter().map(str::to_owned))
                .collect(),
        );
    }
    if rows.is_empty() {
        return Err("Analyst CSV needs at least one data row after the header".into());
    }
    Ok(Dataset {
        columns,
        labels,
        rows,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quoted_unicode_and_exact_strings_survive_without_becoming_metadata() {
        let data = parse_csv("\u{feff}Net revenue,provenance,ملاحظة\r\n\"9,007,199,254,740,993.001\",sourced,\"line one\nline two\"\r\n1.00,derived,\"a \"\"quote\"\"\"\r\n".as_bytes()).unwrap();
        assert_eq!(data.columns, ["c1", "c2", "c3"]);
        assert_eq!(data.labels["c1"], "Net revenue");
        assert_eq!(data.labels["c2"], "provenance");
        assert_eq!(data.rows[0]["c1"], "9,007,199,254,740,993.001");
        assert_eq!(data.rows[1]["c1"], "1.00");
        assert_eq!(data.rows[0]["c3"], "line one\nline two");
        assert_eq!(data.rows[1]["c3"], "a \"quote\"");
    }
    #[test]
    fn bounds_reserved_keys_and_ragged_rows_are_rejected() {
        for input in [
            "",
            "a,b\n1\n",
            "a\n1,2\n",
            "a,a\n1,2\n",
            "a,\n1,2\n",
            "__proto__\n1\n",
            "constructor\n1\n",
            "prototype\n1\n",
            "a\n",
        ] {
            assert!(parse_csv(input.as_bytes()).is_err(), "{input:?}");
        }
        assert!(parse_csv(&[b'a', b'\n', 0xff]).is_err());
        assert!(parse_csv(&vec![b'a'; MAX_BYTES + 1]).is_err());
        let full = format!("a\n{}", "1\n".repeat(MAX_ROWS));
        assert_eq!(parse_csv(full.as_bytes()).unwrap().rows.len(), MAX_ROWS);
        assert!(parse_csv(format!("{full}1\n").as_bytes()).is_err());
        let headers = (0..MAX_COLUMNS)
            .map(|i| format!("h{i}"))
            .collect::<Vec<_>>()
            .join(",");
        let row = vec!["1"; MAX_COLUMNS].join(",");
        assert_eq!(
            parse_csv(format!("{headers}\n{row}\n").as_bytes())
                .unwrap()
                .columns
                .len(),
            MAX_COLUMNS
        );
        assert!(parse_csv(format!("{headers},extra\n{row},1\n").as_bytes()).is_err());
    }
}
