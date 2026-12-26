use std::{collections::BTreeMap, io::Cursor, path::Path};

use calamine::{Data, Reader, Xlsx};
use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use ts_rs::TS;

use crate::{
    contracts::{
        BBox, CellValue, DataGap, DatasetColumn, EvidenceCard, EvidenceKind, Finding, SkillDataset,
        SourceKind,
    },
    index::database::{Database, DatabaseError},
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WorkbookCellSource {
    pub sheet: String,
    pub cell: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WorkbookEntity {
    pub id: String,
    pub name: String,
    pub cr_number: Option<String>,
    pub tadawul_symbol: Option<String>,
    #[serde(skip)]
    #[ts(skip)]
    pub weight: Option<String>,
    pub source: WorkbookCellSource,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WorkbookFact {
    pub entity_id: String,
    pub metric: String,
    pub period: String,
    pub value: String,
    pub unit: Option<String>,
    pub scale: Option<i32>,
    pub source: WorkbookCellSource,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WorkbookExposure {
    pub src_entity_id: String,
    pub dst_entity_id: String,
    pub dst_name: String,
    pub kind: String,
    pub period: Option<String>,
    pub value: String,
    pub unit: Option<String>,
    pub source: WorkbookCellSource,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WorkbookPortfolio {
    pub sheet: String,
    pub entities: Vec<WorkbookEntity>,
    pub facts: Vec<WorkbookFact>,
    pub exposures: Vec<WorkbookExposure>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ImportedWorkbook {
    pub document_id: String,
    pub portfolio: WorkbookPortfolio,
}

pub fn parse_portfolio(
    bytes: &[u8],
    requested_sheet: Option<&str>,
) -> Result<WorkbookPortfolio, WorkbookError> {
    if bytes.is_empty() || bytes.len() > 100 * 1024 * 1024 {
        return Err(WorkbookError::Invalid(
            "workbook must be between 1 byte and 100 MB".into(),
        ));
    }
    let mut workbook: Xlsx<_> =
        Xlsx::new(Cursor::new(bytes)).map_err(|error| WorkbookError::Read(error.to_string()))?;
    let sheet = requested_sheet
        .map(str::to_owned)
        .or_else(|| workbook.sheet_names().first().cloned())
        .ok_or_else(|| WorkbookError::Invalid("workbook contains no sheets".into()))?;
    let range = workbook
        .worksheet_range(&sheet)
        .map_err(|error| WorkbookError::Read(error.to_string()))?;
    let mut rows = range.rows();
    let header_row = rows
        .next()
        .ok_or_else(|| WorkbookError::Invalid("portfolio sheet is empty".into()))?;
    let mut headers = BTreeMap::new();
    for (column, cell) in header_row.iter().enumerate() {
        let header = normalize_header(&cell_text(cell));
        if header.is_empty() {
            continue;
        }
        if headers.insert(header.clone(), column).is_some() {
            return Err(WorkbookError::Invalid(format!(
                "duplicate workbook header {header}"
            )));
        }
    }
    let company_column =
        find_header(&headers, &["company", "entity", "company_name"]).ok_or_else(|| {
            WorkbookError::Invalid("portfolio sheet requires a Company column".into())
        })?;
    let company_id_column = find_header(&headers, &["company_id", "entity_id"]);
    let cr_column = find_header(&headers, &["cr_number", "commercial_registration"]);
    let symbol_column = find_header(&headers, &["tadawul_symbol", "symbol"]);
    let weight_column = find_header(&headers, &["weight", "weight_percent", "allocation"]);
    let metric_column = find_header(&headers, &["metric"]);
    let period_column = find_header(&headers, &["period"]);
    let value_column = find_header(&headers, &["value"]);
    let unit_column = find_header(&headers, &["unit"]);
    let scale_column = find_header(&headers, &["scale"]);
    let counterparty_column = find_header(&headers, &["counterparty"]);
    let exposure_column = find_header(&headers, &["exposure", "facility_amount"]);
    let relationship_column = find_header(&headers, &["relationship_kind", "edge_kind"]);

    let mut entities = BTreeMap::new();
    let mut facts = Vec::new();
    let mut exposures = Vec::new();
    let mut warnings = Vec::new();
    for (offset, row) in rows.enumerate() {
        let row_index = offset + 2;
        let company = value_at(row, company_column);
        if company.is_empty() {
            if row.iter().any(|cell| !cell_text(cell).trim().is_empty()) {
                warnings.push(format!(
                    "row {row_index}: skipped because Company was empty"
                ));
            }
            continue;
        }
        let cr_number = optional_at(row, cr_column);
        let symbol = optional_at(row, symbol_column);
        let explicit_id = optional_at(row, company_id_column);
        let entity_id = derive_entity_id(
            &company,
            explicit_id.as_deref(),
            cr_number.as_deref(),
            symbol.as_deref(),
        );
        let company_source = WorkbookCellSource {
            sheet: sheet.clone(),
            cell: cell_address(row_index, company_column),
        };
        entities.entry(entity_id.clone()).or_insert(WorkbookEntity {
            id: entity_id.clone(),
            name: company.clone(),
            cr_number,
            tadawul_symbol: symbol,
            weight: optional_at(row, weight_column),
            source: company_source,
        });

        if let Some(metric) = optional_at(row, metric_column) {
            let Some(period) = optional_at(row, period_column) else {
                warnings.push(format!("row {row_index}: metric {metric} had no Period"));
                continue;
            };
            let Some(value) = optional_at(row, value_column) else {
                warnings.push(format!("row {row_index}: metric {metric} had no Value"));
                continue;
            };
            let scale = optional_at(row, scale_column)
                .map(|value| {
                    value.parse::<i32>().map_err(|_| {
                        WorkbookError::Invalid(format!(
                            "row {row_index}: Scale must be an exact integer"
                        ))
                    })
                })
                .transpose()?;
            let source_column = value_column.unwrap_or(metric_column.unwrap_or(company_column));
            facts.push(WorkbookFact {
                entity_id: entity_id.clone(),
                metric: normalize_metric(&metric),
                period,
                value,
                unit: optional_at(row, unit_column),
                scale,
                source: WorkbookCellSource {
                    sheet: sheet.clone(),
                    cell: cell_address(row_index, source_column),
                },
            });
        }

        if let Some(counterparty) = optional_at(row, counterparty_column) {
            let Some(value) = optional_at(row, exposure_column) else {
                warnings.push(format!(
                    "row {row_index}: counterparty {counterparty} had no Exposure"
                ));
                continue;
            };
            let destination_id = derive_entity_id(&counterparty, None, None, None);
            entities
                .entry(destination_id.clone())
                .or_insert(WorkbookEntity {
                    id: destination_id.clone(),
                    name: counterparty.clone(),
                    cr_number: None,
                    tadawul_symbol: None,
                    weight: None,
                    source: WorkbookCellSource {
                        sheet: sheet.clone(),
                        cell: cell_address(
                            row_index,
                            counterparty_column.unwrap_or(company_column),
                        ),
                    },
                });
            let kind = optional_at(row, relationship_column)
                .map(|value| normalize_relationship(&value))
                .transpose()?
                .unwrap_or_else(|| "counterparty_in".into());
            exposures.push(WorkbookExposure {
                src_entity_id: entity_id,
                dst_entity_id: destination_id,
                dst_name: counterparty,
                kind,
                period: optional_at(row, period_column),
                value,
                unit: optional_at(row, unit_column),
                source: WorkbookCellSource {
                    sheet: sheet.clone(),
                    cell: cell_address(row_index, exposure_column.unwrap_or(company_column)),
                },
            });
        }
    }
    let mut entities: Vec<WorkbookEntity> = entities.into_values().collect();
    entities.sort_by(|left, right| left.id.cmp(&right.id));
    facts.sort_by(|left, right| {
        left.entity_id
            .cmp(&right.entity_id)
            .then_with(|| left.metric.cmp(&right.metric))
            .then_with(|| left.period.cmp(&right.period))
    });
    exposures.sort_by(|left, right| {
        left.src_entity_id
            .cmp(&right.src_entity_id)
            .then_with(|| left.dst_entity_id.cmp(&right.dst_entity_id))
            .then_with(|| left.kind.cmp(&right.kind))
            .then_with(|| left.period.cmp(&right.period))
    });
    Ok(WorkbookPortfolio {
        sheet,
        entities,
        facts,
        exposures,
        warnings,
    })
}

pub fn persist_portfolio(
    database: &Database,
    relative_path: &Path,
    bytes: &[u8],
    portfolio: &WorkbookPortfolio,
) -> Result<String, WorkbookError> {
    Database::ensure_relative_path(relative_path)?;
    let path = relative_path.to_string_lossy().replace('\\', "/");
    if path.is_empty() || path.starts_with("../") || path.contains("/../") {
        return Err(WorkbookError::Invalid(
            "workbook storage path must remain under application data".into(),
        ));
    }
    let content_hash = format!("sha256:{}", hex::encode(Sha256::digest(bytes)));
    let document_id = format!("workbook:{content_hash}");
    let fetched_at = Utc::now().timestamp();
    let sheet_page = 1_u32;
    database.with_connection(|connection| {
        let transaction = connection.transaction()?;
        transaction.execute(
            "INSERT INTO documents (
                id, source, relative_path, backend_record_id, content_hash, page_count,
                indexed_at, fetched_at, stale
             ) VALUES (?1, 'local', ?2, NULL, ?3, 1, ?4, ?4, 0)
             ON CONFLICT(id) DO UPDATE SET
                relative_path = excluded.relative_path,
                content_hash = excluded.content_hash,
                indexed_at = excluded.indexed_at,
                fetched_at = excluded.fetched_at,
                stale = 0",
            params![document_id, path, content_hash, fetched_at],
        )?;
        for entity in &portfolio.entities {
            let external_ids = serde_json::to_string(&BTreeMap::from_iter(
                entity
                    .cr_number
                    .iter()
                    .map(|value| ("cr_number".to_owned(), value.clone()))
                    .chain(entity.weight.iter().map(|value| ("weight".to_owned(),value.trim_end_matches('%').to_string())))
                    .chain(
                        entity
                            .tadawul_symbol
                            .iter()
                            .map(|value| ("tadawul_symbol".to_owned(), value.clone())),
                    ),
            ))
            .map_err(json_to_sql_error)?;
            transaction.execute(
                "INSERT INTO entities (
                    id, kind, canonical_name, aliases, external_ids, in_portfolio
                 ) VALUES (?1, 'company', ?2, '[]', ?3, 1)
                 ON CONFLICT(id) DO UPDATE SET
                    canonical_name = excluded.canonical_name,
                    external_ids = json_patch(entities.external_ids, excluded.external_ids),
                    in_portfolio = 1",
                params![entity.id, entity.name, external_ids],
            )?;
        }
        transaction.execute(
            "UPDATE fact_claims SET active=0 WHERE source_document_id = ?1 AND provenance = 'analyst'",
            params![document_id],
        )?;
        transaction.execute(
            "DELETE FROM edges WHERE source_document_id = ?1 AND extraction_method = 'analyst_confirmed'",
            params![document_id],
        )?;
        for fact in &portfolio.facts {
            let bbox = source_bbox(&fact.source)?;
            let record_id = format!("analyst:{document_id}:{}", fact.source.cell);
            let source = format!("{}!{}", fact.source.sheet, fact.source.cell);
            crate::models::store::persist_adapter_fact(
                &transaction,
                &crate::models::DerivedFact {
                    backend_record_id: record_id.clone(), company_id: fact.entity_id.clone(),
                    metric: fact.metric.clone(), period: fact.period.clone(), value: fact.value.clone(),
                    unit: fact.unit.clone(), scale: fact.scale,
                    citation: crate::contracts::Citation {
                        document_id: document_id.clone(), backend_record_id: record_id, page: sheet_page,
                        bbox: serde_json::from_str(&bbox).map_err(json_to_sql_error)?,
                        record_as_of: chrono::DateTime::from_timestamp(fetched_at, 0).expect("current time is valid"),
                    },
                }, "analyst", "workbook_portfolio", "1", crate::contracts::ProvenanceClass::Analyst, Some(&source),
            )?;
        }
        for exposure in &portfolio.exposures {
            let bbox = source_bbox(&exposure.source)?;
            transaction.execute(
                "INSERT INTO edges (
                    src, dst, kind, period, value, unit, scale, confidence,
                    extraction_method, verbatim, backend_record_id, source_document_id,
                    source_page, source_bbox, fetched_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, 1,
                           'analyst_confirmed', NULL, ?7, ?8, ?9, ?10, ?11)",
                params![
                    exposure.src_entity_id,
                    exposure.dst_entity_id,
                    exposure.kind,
                    exposure.period,
                    exposure.value,
                    exposure.unit,
                    format!("analyst:{}", exposure.source.cell),
                    document_id,
                    sheet_page,
                    bbox,
                    fetched_at,
                ],
            )?;
        }
        crate::models::store::refresh_resolutions(&transaction, fetched_at)?;
        transaction.commit()
    })?;
    Ok(document_id)
}

pub fn persist_manual_entities(
    database: &Database,
    names: Vec<String>,
) -> Result<Vec<WorkbookEntity>, WorkbookError> {
    if names.is_empty() || names.len() > 500 {
        return Err(WorkbookError::Invalid(
            "manual portfolio must contain 1-500 company names".into(),
        ));
    }
    let mut entities = names
        .into_iter()
        .map(|name| name.trim().to_owned())
        .map(|name| {
            if name.is_empty() || name.chars().count() > 240 || name.contains(['\0', '\r', '\n']) {
                return Err(WorkbookError::Invalid(
                    "manual company names must be 1-240 single-line characters".into(),
                ));
            }
            Ok(WorkbookEntity {
                id: derive_entity_id(&name, None, None, None),
                name,
                cr_number: None,
                tadawul_symbol: None,
                weight: None,
                source: WorkbookCellSource {
                    sheet: "Manual".into(),
                    cell: "A1".into(),
                },
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    entities.sort_by(|left, right| {
        left.id
            .cmp(&right.id)
            .then_with(|| left.name.cmp(&right.name))
    });
    entities.dedup_by(|left, right| left.id == right.id);
    for (index, entity) in entities.iter_mut().enumerate() {
        entity.source.cell = format!("A{}", index + 1);
    }
    database.with_connection(|connection| {
        let transaction = connection.transaction()?;
        for entity in &entities {
            transaction.execute(
                "INSERT INTO entities (
                    id, kind, canonical_name, aliases, external_ids, in_portfolio
                 ) VALUES (?1, 'company', ?2, '[]', '{}', 1)
                 ON CONFLICT(id) DO UPDATE SET
                    canonical_name = excluded.canonical_name,
                    in_portfolio = 1",
                params![entity.id, entity.name],
            )?;
        }
        transaction.commit()
    })?;
    Ok(entities)
}

pub fn export_findings(findings: &[Finding]) -> Result<Vec<u8>, WorkbookError> {
    crate::skills::render::xlsx::render("Findings", &findings_dataset(findings))
        .map_err(WorkbookError::Write)
}

pub fn findings_dataset(findings: &[Finding]) -> SkillDataset {
    let mut rows = Vec::new();
    let mut provenance = Vec::new();
    for finding in findings {
        let mut produced_evidence_row = false;
        for evidence_row in finding.evidence.rows() {
            for (column, value) in &evidence_row.cells {
                produced_evidence_row = true;
                let card_id = format!("E{}", provenance.len() + 1);
                provenance.push(EvidenceCard {
                    id: card_id.clone(),
                    kind: EvidenceKind::Finding,
                    label: format!("{} · {}", finding.headline, column),
                    summary: format!("{} · {} · {{V1}}", finding.headline, column),
                    values: BTreeMap::from([("V1".into(), value.value.clone())]),
                    series_key: None,
                    citation: Some(value.citation.clone()),
                    source_kind: SourceKind::LocalDocument,
                    as_of: finding.evidence.as_of,
                    confidence: finding.weakest_link_confidence,
                    used_by: Vec::new(),
                });
                rows.push(vec![
                    CellValue::Text {
                        value: finding.headline.clone(),
                    },
                    CellValue::Text {
                        value: finding.detector.clone(),
                    },
                    CellValue::Text {
                        value: enum_text(&finding.severity).unwrap_or_else(|_| "unknown".into()),
                    },
                    CellValue::Text {
                        value: enum_text(&finding.lifecycle).unwrap_or_else(|_| "unknown".into()),
                    },
                    CellValue::Text {
                        value: finding.entities.join(", "),
                    },
                    CellValue::Text {
                        value: column.clone(),
                    },
                    CellValue::Exact {
                        value: value.value.clone(),
                        card_id: Some(card_id),
                    },
                    CellValue::Text {
                        value: format!(
                            "{} · page {}",
                            value.citation.document_id, value.citation.page
                        ),
                    },
                ]);
            }
        }
        if !produced_evidence_row {
            for (metric, value) in &finding.metrics {
                rows.push(vec![
                    CellValue::Text {
                        value: finding.headline.clone(),
                    },
                    CellValue::Text {
                        value: finding.detector.clone(),
                    },
                    CellValue::Text {
                        value: enum_text(&finding.severity).unwrap_or_else(|_| "unknown".into()),
                    },
                    CellValue::Text {
                        value: enum_text(&finding.lifecycle).unwrap_or_else(|_| "unknown".into()),
                    },
                    CellValue::Text {
                        value: finding.entities.join(", "),
                    },
                    CellValue::Text {
                        value: metric.clone(),
                    },
                    CellValue::Derived {
                        value: value.clone(),
                        expression: format!("detector:{}:{}", finding.detector, metric),
                    },
                    CellValue::Text {
                        value: "deterministic detector output".into(),
                    },
                ]);
            }
        }
    }
    let gaps = findings.is_empty().then(|| DataGap {
        key: "findings".into(),
        reason: "No findings were produced for the governed run snapshot".into(),
    });
    SkillDataset {
        columns: [
            "Finding",
            "Detector",
            "Severity",
            "Lifecycle",
            "Entities",
            "Metric",
            "Exact value",
            "Evidence",
        ]
        .into_iter()
        .map(|label| DatasetColumn {
            id: label.to_ascii_lowercase().replace(' ', "_"),
            label: label.into(),
            unit: None,
        })
        .collect(),
        rows,
        provenance,
        gaps: gaps.into_iter().collect(),
        charts: Vec::new(),
        computed_at: Utc::now(),
        methodology: "Formal findings are projected into the shared SkillDataset contract. Sourced values remain exact, detector values retain their deterministic expression, and every evidence cell carries its source card.".into(),
    }
}

fn cell_text(cell: &Data) -> String {
    match cell {
        Data::Empty => String::new(),
        Data::String(value) => value.clone(),
        other => other.to_string(),
    }
}

fn value_at(row: &[Data], column: usize) -> String {
    row.get(column)
        .map(cell_text)
        .unwrap_or_default()
        .trim()
        .to_owned()
}

fn optional_at(row: &[Data], column: Option<usize>) -> Option<String> {
    let value = column.map(|column| value_at(row, column))?;
    (!value.is_empty()).then_some(value)
}

fn normalize_header(value: &str) -> String {
    value
        .trim()
        .to_lowercase()
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character
            } else {
                '_'
            }
        })
        .collect::<String>()
        .split('_')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("_")
}

fn find_header(headers: &BTreeMap<String, usize>, names: &[&str]) -> Option<usize> {
    names.iter().find_map(|name| headers.get(*name).copied())
}

fn normalize_metric(value: &str) -> String {
    normalize_header(value)
}

fn normalize_relationship(value: &str) -> Result<String, WorkbookError> {
    let normalized = normalize_header(value);
    match normalized.as_str() {
        "revenue_from" | "receivable_from" | "payable_to" | "counterparty_in" | "owns"
        | "director_of" | "guarantees" => Ok(normalized),
        _ => Err(WorkbookError::Invalid(format!(
            "unknown workbook relationship kind {value}"
        ))),
    }
}

pub(crate) fn derive_entity_id(
    name: &str,
    explicit_id: Option<&str>,
    cr_number: Option<&str>,
    symbol: Option<&str>,
) -> String {
    if let Some(value) = explicit_id {
        return value.into();
    }
    if let Some(value) = cr_number {
        return format!("cr:{value}");
    }
    if let Some(value) = symbol {
        return format!("tadawul:{}", value.to_uppercase());
    }
    let normalized = name.trim().to_lowercase();
    format!(
        "name:{}",
        hex::encode(Sha256::digest(normalized.as_bytes()))
    )
}

fn source_bbox(source: &WorkbookCellSource) -> Result<String, rusqlite::Error> {
    let (column, row) = parse_cell(&source.cell).ok_or_else(|| {
        rusqlite::Error::ToSqlConversionFailure(Box::new(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "invalid workbook cell pointer",
        )))
    })?;
    serde_json::to_string(&BBox {
        x1: column as f64,
        y1: row as f64,
        x2: (column + 1) as f64,
        y2: (row + 1) as f64,
    })
    .map_err(json_to_sql_error)
}

fn cell_address(row: usize, column: usize) -> String {
    format!("{}{}", column_name(column), row)
}

fn column_name(mut column: usize) -> String {
    let mut name = String::new();
    loop {
        name.insert(0, (b'A' + (column % 26) as u8) as char);
        if column < 26 {
            break;
        }
        column = column / 26 - 1;
    }
    name
}

fn parse_cell(value: &str) -> Option<(u32, u32)> {
    let split = value.find(|character: char| character.is_ascii_digit())?;
    let (letters, digits) = value.split_at(split);
    let mut column = 0_u32;
    for letter in letters.chars() {
        if !letter.is_ascii_uppercase() {
            return None;
        }
        column = column
            .checked_mul(26)?
            .checked_add(letter as u32 - 'A' as u32 + 1)?;
    }
    let row = digits.parse::<u32>().ok()?;
    Some((column.checked_sub(1)?, row.checked_sub(1)?))
}

fn enum_text<T: Serialize>(value: &T) -> Result<String, WorkbookError> {
    Ok(serde_json::to_string(value)?.trim_matches('"').into())
}

fn json_to_sql_error(error: serde_json::Error) -> rusqlite::Error {
    rusqlite::Error::ToSqlConversionFailure(Box::new(error))
}

#[derive(Debug, thiserror::Error)]
pub enum WorkbookError {
    #[error("workbook could not be read: {0}")]
    Read(String),
    #[error("workbook could not be written: {0}")]
    Write(String),
    #[error("workbook is invalid: {0}")]
    Invalid(String),
    #[error(transparent)]
    Database(#[from] DatabaseError),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workbook_bytes() -> Vec<u8> {
        let mut workbook = rust_xlsxwriter::Workbook::new();
        let worksheet = workbook.add_worksheet();
        worksheet.set_name("Portfolio").unwrap();
        for (column, heading) in [
            "Company",
            "CR Number",
            "Metric",
            "Period",
            "Value",
            "Unit",
            "Scale",
            "Counterparty",
            "Exposure",
            "Relationship Kind",
        ]
        .iter()
        .enumerate()
        {
            worksheet.write_string(0, column as u16, *heading).unwrap();
        }
        for (column, value) in [
            "Alpha Co",
            "1010",
            "Revenue",
            "FY2025",
            "88,400,000",
            "SAR",
            "1",
            "Beta Co",
            "12,500,000",
            "revenue_from",
        ]
        .iter()
        .enumerate()
        {
            worksheet.write_string(1, column as u16, *value).unwrap();
        }
        workbook.save_to_buffer().unwrap()
    }

    #[test]
    fn workbook_import_preserves_exact_values_and_cell_provenance() {
        let bytes = workbook_bytes();
        let portfolio = parse_portfolio(&bytes, Some("Portfolio")).unwrap();
        assert_eq!(portfolio.facts[0].value, "88,400,000");
        assert_eq!(portfolio.facts[0].source.cell, "E2");
        assert_eq!(portfolio.exposures[0].value, "12,500,000");
        assert_eq!(portfolio.exposures[0].source.cell, "I2");
        assert_eq!(portfolio.entities.len(), 2);
    }

    #[test]
    fn persisted_workbook_uses_only_relative_paths_and_analyst_provenance() {
        let database = Database::open_in_memory().unwrap();
        let bytes = workbook_bytes();
        let portfolio = parse_portfolio(&bytes, None).unwrap();
        persist_portfolio(
            &database,
            Path::new("imports/portfolio.xlsx"),
            &bytes,
            &portfolio,
        )
        .unwrap();
        let (value, provenance, source, path): (String, String, String, String) = database
            .with_connection(|connection| {
                connection.query_row(
                    "SELECT fact.value, fact.provenance, fact.analyst_source, document.relative_path
                     FROM facts_compat fact JOIN documents document ON document.id = fact.source_document_id",
                    [],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
                )
            })
            .unwrap();
        assert_eq!(value, "88,400,000");
        assert_eq!(provenance, "analyst");
        assert_eq!(source, "Portfolio!E2");
        assert_eq!(path, "imports/portfolio.xlsx");
        assert!(!Path::new(&path).is_absolute());

        use crate::contracts::{NewThreadInput, ThreadKind, ThreadMessageRole};
        use crate::runtime::threads;
        let thread = threads::create(
            &database,
            NewThreadInput {
                title: "Alpha Co".into(),
                kind: ThreadKind::Surveillance,
                scope: "Portfolio".into(),
                period: Some("FY2025".into()),
            },
        )
        .unwrap();
        threads::append_message(
            &database,
            thread.id,
            ThreadMessageRole::User,
            "Compare the latest financial facts for Alpha Co",
        )
        .unwrap();
        let context = threads::conversation_context(&database, thread.id, 2_000, false).unwrap();
        assert!(context.text.contains(&value));
        assert!(context.text.contains(&source));
    }

    #[test]
    fn absolute_workbook_storage_path_is_rejected() {
        let database = Database::open_in_memory().unwrap();
        let bytes = workbook_bytes();
        let portfolio = parse_portfolio(&bytes, None).unwrap();
        assert!(
            persist_portfolio(&database, Path::new("C:/outside.xlsx"), &bytes, &portfolio).is_err()
        );
    }

    #[test]
    fn manual_entity_fallback_persists_a_deterministic_portfolio() {
        let database = Database::open_in_memory().unwrap();
        let first = persist_manual_entities(
            &database,
            vec!["Beta Industries".into(), "Alpha Trading".into()],
        )
        .unwrap();
        let second = persist_manual_entities(
            &database,
            vec!["Alpha Trading".into(), "Beta Industries".into()],
        )
        .unwrap();
        assert_eq!(first, second);
        assert_eq!(first.len(), 2);
        let count: i64 = database
            .with_connection(|connection| {
                connection.query_row(
                    "SELECT COUNT(*) FROM entities WHERE in_portfolio = 1",
                    [],
                    |row| row.get(0),
                )
            })
            .unwrap();
        assert_eq!(count, 2);
    }

    #[test]
    fn workbook_column_names_are_stable_past_z() {
        assert_eq!(column_name(0), "A");
        assert_eq!(column_name(25), "Z");
        assert_eq!(column_name(26), "AA");
        assert_eq!(column_name(701), "ZZ");
    }

    #[test]
    fn findings_export_uses_the_shared_dataset_renderer_with_evidence_columns() {
        let bytes = export_findings(&[]).unwrap();
        let mut workbook: Xlsx<_> = Xlsx::new(Cursor::new(bytes)).unwrap();
        let sheet = workbook.sheet_names()[0].clone();
        let range = workbook.worksheet_range(&sheet).unwrap();
        let headers: Vec<String> = range.rows().nth(2).unwrap().iter().map(cell_text).collect();
        assert_eq!(headers[5], "Metric");
        assert_eq!(headers[6], "Exact value");
        assert_eq!(headers[7], "Evidence");
    }
}
