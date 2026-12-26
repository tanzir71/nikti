use encoding_rs::WINDOWS_1256;

use crate::coverage::{RawTable, ReadTables};

pub fn read(body: &[u8]) -> Result<ReadTables, String> {
    let (text, encoding) = decode(body)?;
    let delimiter = sniff_delimiter(&text);
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .delimiter(delimiter)
        .from_reader(text.as_bytes());
    let mut rows = Vec::new();
    for row in reader.records() {
        rows.push(
            row.map_err(|error| format!("invalid CSV: {error}"))?
                .iter()
                .map(str::to_owned)
                .collect::<Vec<_>>(),
        );
    }
    let footnote_rows = rows
        .iter()
        .enumerate()
        .filter_map(|(index, row)| {
            row.iter()
                .find(|cell| !cell.trim().is_empty())
                .is_some_and(|cell| cell.trim_start().starts_with('*'))
                .then_some(index)
        })
        .collect();
    Ok(ReadTables {
        tables: vec![RawTable {
            sheet: None,
            rows,
            footnote_rows,
        }],
        hidden_sheets: Vec::new(),
        encoding: Some(encoding.into()),
    })
}

fn decode(body: &[u8]) -> Result<(String, &'static str), String> {
    if let Some(without_bom) = body.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return std::str::from_utf8(without_bom)
            .map(|value| (value.to_owned(), "utf-8-bom"))
            .map_err(|error| error.to_string());
    }
    if let Ok(value) = std::str::from_utf8(body) {
        return Ok((value.to_owned(), "utf-8"));
    }
    let (decoded, _, had_errors) = WINDOWS_1256.decode(body);
    if had_errors {
        return Err("CSV is neither UTF-8 nor valid Windows-1256".into());
    }
    Ok((decoded.into_owned(), "windows-1256"))
}

fn sniff_delimiter(text: &str) -> u8 {
    [b',', b';', b'\t']
        .into_iter()
        .max_by_key(|delimiter| {
            text.lines()
                .take(8)
                .map(|line| {
                    line.as_bytes()
                        .iter()
                        .filter(|byte| *byte == delimiter)
                        .count()
                })
                .sum::<usize>()
        })
        .unwrap_or(b',')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_windows_1256_arabic_and_sniffs_semicolon() {
        let input = "السنة;القيمة\n2025;١٬٢٣٤\n* ملاحظة;";
        let (encoded, _, _) = WINDOWS_1256.encode(input);
        let read = read(&encoded).unwrap();
        assert_eq!(read.encoding.as_deref(), Some("windows-1256"));
        assert_eq!(read.tables[0].rows[0], ["السنة", "القيمة"]);
        assert_eq!(read.tables[0].footnote_rows, [2]);
    }
}
