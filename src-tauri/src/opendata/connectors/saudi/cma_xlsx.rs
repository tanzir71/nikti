use std::io::Cursor;

use calamine::{Data, Reader, Xlsx};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetRecipe {
    pub series_id: String,
    pub sheet: String,
    pub label_column: usize,
    pub value_kind: String,
    pub unit: String,
    pub scale: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CmaObservation {
    pub label_en: Option<String>,
    pub label_ar: Option<String>,
    pub period: String,
    pub value: String,
    pub note: Option<String>,
}

pub fn parse(bytes: &[u8], recipe: &SheetRecipe) -> Result<Vec<CmaObservation>, String> {
    if bytes.is_empty() || bytes.len() > 10 * 1024 * 1024 {
        return Err("CMA workbook must be between 1 byte and 10 MB".into());
    }
    if recipe.sheet.to_ascii_lowercase().contains("growth") || recipe.sheet.contains("نمو") {
        return Err("CMA growth sheets are reconciliation-only; derive growth locally".into());
    }
    let mut workbook: Xlsx<_> = Xlsx::new(Cursor::new(bytes)).map_err(|error| error.to_string())?;
    let range = workbook
        .worksheet_range(&recipe.sheet)
        .map_err(|error| error.to_string())?;
    let rows = range.rows().collect::<Vec<_>>();
    let (header_index, periods) = rows
        .iter()
        .take(20)
        .enumerate()
        .find_map(|(index, row)| {
            let found = row
                .iter()
                .enumerate()
                .filter_map(|(column, cell)| {
                    crate::opendata::packs::period::canonical(&cell_text(cell))
                        .map(|period| (column, period))
                })
                .collect::<Vec<_>>();
            (found.len() >= 1).then_some((index, found))
        })
        .ok_or("CMA sheet has no recognizable period header")?;
    let mut output = Vec::new();
    let mut notes = Vec::new();
    for row in rows.into_iter().skip(header_index + 1) {
        let label = cell_text(row.get(recipe.label_column).unwrap_or(&Data::Empty))
            .trim()
            .to_owned();
        if label.starts_with('*') {
            notes.push(label);
            continue;
        }
        if label.is_empty() {
            continue;
        }
        let (label_en, label_ar) = split_bilingual(&label);
        for (column, period) in &periods {
            let value = cell_text(row.get(*column).unwrap_or(&Data::Empty))
                .replace(',', "")
                .trim()
                .to_owned();
            if value.is_empty() || value == "-" {
                continue;
            }
            if rust_decimal::Decimal::from_str_exact(&value).is_err() {
                continue;
            }
            output.push(CmaObservation {
                label_en: label_en.clone(),
                label_ar: label_ar.clone(),
                period: period.clone(),
                value,
                note: None,
            });
        }
    }
    if !notes.is_empty() {
        let note = notes.join(" ");
        for observation in &mut output {
            observation.note = Some(note.clone());
        }
    }
    if output.is_empty() {
        return Err("CMA sheet contained no numeric observations".into());
    }
    Ok(output)
}

fn split_bilingual(value: &str) -> (Option<String>, Option<String>) {
    let parts = value
        .split(['\r', '\n'])
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>();
    let arabic = parts
        .iter()
        .find(|part| {
            part.chars()
                .any(|character| ('\u{0600}'..='\u{06ff}').contains(&character))
        })
        .map(|part| (*part).into());
    let english = parts
        .iter()
        .find(|part| {
            part.chars()
                .any(|character| character.is_ascii_alphabetic())
        })
        .map(|part| (*part).into());
    (english, arabic)
}
fn cell_text(cell: &Data) -> String {
    match cell {
        Data::Empty => String::new(),
        Data::String(value) => value.clone(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bilingual_headers_split_and_period_words_parse() {
        let (en, ar) = split_bilingual("الفترة\r\nPeriod");
        assert_eq!(en.as_deref(), Some("Period"));
        assert_eq!(ar.as_deref(), Some("الفترة"));
        assert_eq!(
            crate::opendata::packs::period::canonical("الربع الثالث عام ٢٠١٥م").as_deref(),
            Some("2015-Q3")
        );
    }
}
