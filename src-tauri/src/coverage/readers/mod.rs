pub mod csv;
pub mod json;
pub mod sdmx;
pub mod xlsx;

use super::ReadTables;

pub fn read(format: &str, body: &[u8]) -> Result<ReadTables, String> {
    match format.trim().to_lowercase().as_str() {
        "csv" | "tsv" | "txt" => csv::read(body),
        "json" | "jsonrecords" => json::read(body),
        "xlsx" | "xls" | "xlsb" | "ods" => xlsx::read(body),
        "xml" | "sdmx" | "sdmx-xml" => sdmx::read(body),
        other => Err(format!("unsupported tabular format {other}")),
    }
}
