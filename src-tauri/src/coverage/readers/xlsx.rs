use std::io::Cursor;

use calamine::{Data, Reader, SheetVisible, open_workbook_auto_from_rs};

use crate::coverage::{RawTable, ReadTables};

const MAX_CELLS: usize = 2_000_000;

pub fn read(body: &[u8]) -> Result<ReadTables, String> {
    let mut workbook = open_workbook_auto_from_rs(Cursor::new(body.to_vec()))
        .map_err(|error| format!("invalid workbook: {error}"))?;
    let metadata = workbook.sheets_metadata().to_vec();
    let mut tables = Vec::new();
    let mut hidden_sheets = Vec::new();
    for sheet in metadata {
        if sheet.visible != SheetVisible::Visible {
            hidden_sheets.push(sheet.name);
            continue;
        }
        let range = workbook
            .worksheet_range(&sheet.name)
            .map_err(|error| format!("could not read sheet {}: {error}", sheet.name))?;
        if range.height().saturating_mul(range.width()) > MAX_CELLS {
            return Err(format!(
                "sheet {} is too large to preview ({} cells)",
                sheet.name,
                range.height().saturating_mul(range.width())
            ));
        }
        let width = range.width();
        let mut rows = range
            .rows()
            .map(|row| {
                let mut cells = row.iter().map(cell_text).collect::<Vec<_>>();
                cells.resize(width, String::new());
                cells
            })
            .collect::<Vec<_>>();
        fill_merged_header_blanks(&mut rows);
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
        tables.push(RawTable {
            sheet: Some(sheet.name),
            rows,
            footnote_rows,
        });
    }
    Ok(ReadTables {
        tables,
        hidden_sheets,
        encoding: None,
    })
}

fn cell_text(cell: &Data) -> String {
    match cell {
        Data::Empty => String::new(),
        Data::String(value) => value.clone(),
        Data::Int(value) => value.to_string(),
        Data::Float(value) => value.to_string(),
        Data::Bool(value) => value.to_string(),
        Data::DateTime(value) => value.to_string(),
        Data::DateTimeIso(value) | Data::DurationIso(value) => value.clone(),
        Data::Error(value) => format!("#{value:?}"),
    }
}

fn fill_merged_header_blanks(rows: &mut [Vec<String>]) {
    for row in rows.iter_mut().take(10) {
        let nonempty = row.iter().filter(|cell| !cell.trim().is_empty()).count();
        let numeric = row
            .iter()
            .filter(|cell| crate::coverage::profile::numeric_literal(cell).is_some())
            .count();
        if nonempty == 0 || numeric * 2 > nonempty {
            continue;
        }
        let mut previous = String::new();
        for cell in row {
            if cell.trim().is_empty() && !previous.is_empty() {
                *cell = previous.clone();
            } else if !cell.trim().is_empty() {
                previous = cell.clone();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_xlsxwriter::Workbook;

    #[test]
    fn skips_hidden_sheets_and_keeps_bilingual_headers_and_footnotes() {
        let mut workbook = Workbook::new();
        let sheet = workbook.add_worksheet();
        sheet.set_name("بيانات Data").unwrap();
        sheet
            .merge_range(0, 0, 0, 1, "القيمة\r\nValue", &Default::default())
            .unwrap();
        sheet.write_string(1, 0, "SEP 2025").unwrap();
        sheet.write_number(1, 1, 10).unwrap();
        sheet.write_string(2, 0, "* ملاحظة").unwrap();
        let hidden = workbook.add_worksheet();
        hidden.set_name("hidden").unwrap();
        hidden.set_hidden(true);
        let bytes = workbook.save_to_buffer().unwrap();
        let result = read(&bytes).unwrap();
        assert_eq!(result.tables.len(), 1);
        assert_eq!(result.hidden_sheets, ["hidden"]);
        assert_eq!(result.tables[0].rows[0][1], "القيمة\r\nValue");
        assert_eq!(result.tables[0].footnote_rows, [2]);
    }
}
