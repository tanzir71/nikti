use std::collections::{BTreeMap, BTreeSet};

use regex::Regex;
use rusqlite::params;
use rust_decimal::Decimal;
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::{
    coverage::{
        CatalogueDataset, CoverageLevel, DatasetColumnKind, DatasetColumnProfile,
        DatasetTableSummary, ReadTables, catalogue, search,
    },
    index::database::Database,
    opendata::packs::{
        manifest::SourceTier,
        store::{self, ObservationInput, SeriesInput},
    },
};

const MAX_GENERIC_SERIES: usize = 500;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileOutcome {
    pub tables: Vec<DatasetTableSummary>,
    pub series_ids: Vec<String>,
    pub series_capped: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PeriodValue {
    value: String,
    frequency: &'static str,
    hijri: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct StoredProfile<'a> {
    header_row: usize,
    footnote_rows: &'a [usize],
    hidden_sheets: &'a [String],
    encoding: &'a Option<String>,
    unparsed_rows: u64,
    series_capped: bool,
    series_count: usize,
    columns: &'a [DatasetColumnProfile],
    preview_rows: &'a [Vec<String>],
}

#[derive(Debug, Clone)]
struct LongValue {
    period: PeriodValue,
    measure_index: usize,
    measure: String,
    dimensions: Vec<(String, String)>,
    value: String,
    row_number: usize,
}

/// Profiles every visible table, stores its original text rows, and registers
/// generic time series where the shape can be interpreted deterministically.
pub fn profile_and_store(
    database: &Database,
    dataset: &CatalogueDataset,
    resource_id: &str,
    snapshot_sha256: &str,
    read: ReadTables,
    created_at: &str,
) -> Result<ProfileOutcome, String> {
    if catalogue::get(database, &dataset.dataset_id)?.is_none() {
        return Err(format!("unknown catalogue dataset {}", dataset.dataset_id));
    }
    let mut summaries = Vec::new();
    let mut all_series = Vec::new();
    let mut all_observations = Vec::new();
    let mut capped = false;

    for (table_number, raw) in read.tables.iter().enumerate() {
        if raw.rows.is_empty() {
            continue;
        }
        let header_row = detect_header_row(&raw.rows);
        let width = raw.rows.iter().map(Vec::len).max().unwrap_or_default();
        let headers = normalized_headers(
            raw.rows.get(header_row).map(Vec::as_slice).unwrap_or(&[]),
            width,
        );
        let data = raw
            .rows
            .iter()
            .enumerate()
            .skip(header_row + 1)
            .filter(|(index, _)| !raw.footnote_rows.contains(index))
            .collect::<Vec<_>>();
        let columns = profile_columns(&headers, &data, dataset);
        let shape = table_shape(&headers, &columns);
        let (mut values, unparsed_rows) = melt(&shape, &headers, &columns, &data);
        if dataset.source_id == "datasaudi" {
            // API decimal strings are already unambiguous. Preserve their
            // precision exactly; parsed/normalised copies only classify shape.
            for point in &mut values {
                if let Some(literal)=raw.rows.get(point.row_number).and_then(|row|row.get(point.measure_index))
                    && literal.parse::<rust_decimal::Decimal>().is_ok() {point.value=literal.clone();}
            }
        }
        let table_id = table_id(
            &dataset.dataset_id,
            resource_id,
            raw.sheet.as_deref(),
            table_number,
            snapshot_sha256,
        );
        let period_range = period_range(&values);
        let preview_rows = preview(&raw.rows);

        let candidates = build_series(
            dataset,
            resource_id,
            snapshot_sha256,
            &table_id,
            &columns,
            &values,
        );
        let series_capped = candidates.0.len() > MAX_GENERIC_SERIES;
        if series_capped {
            capped = true;
        } else {
            all_series.extend(candidates.0);
            all_observations.extend(candidates.1);
        }

        let summary = DatasetTableSummary {
            table_id: table_id.clone(),
            sheet: raw.sheet.clone(),
            shape: shape.clone(),
            n_rows: raw.rows.len().saturating_sub(header_row + 1) as u64,
            n_cols: width as u64,
            period_range,
            columns,
            unparsed_rows,
            preview_rows,
        };
        let header_json = serde_json::to_string(&headers).map_err(|error| error.to_string())?;
        let profile_json = serde_json::to_string(&StoredProfile {
            header_row,
            footnote_rows: &raw.footnote_rows,
            hidden_sheets: &read.hidden_sheets,
            encoding: &read.encoding,
            unparsed_rows,
            series_capped,
            series_count: if series_capped { 0 } else { candidates.2 },
            columns: &summary.columns,
            preview_rows: &summary.preview_rows,
        })
        .map_err(|error| error.to_string())?;
        let summary_period = summary.period_range.clone();
        database
            .with_connection(|connection| {
                let transaction = connection.unchecked_transaction()?;
                transaction.execute(
                    "INSERT OR IGNORE INTO dataset_tables(
                       table_id,dataset_id,resource_id,sheet,shape,n_rows,n_cols,period_range,
                       header_json,profile_json,snapshot_sha256,created_at
                     ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
                    params![
                        table_id,
                        dataset.dataset_id,
                        resource_id,
                        raw.sheet,
                        shape,
                        summary.n_rows as i64,
                        summary.n_cols as i64,
                        summary_period,
                        header_json,
                        profile_json,
                        snapshot_sha256,
                        created_at,
                    ],
                )?;
                for (row_number, row) in raw.rows.iter().enumerate() {
                    transaction.execute(
                        "INSERT OR IGNORE INTO dataset_rows(table_id,row_number,cells_json) VALUES(?1,?2,?3)",
                        params![
                            table_id,
                            row_number as i64,
                            serde_json::to_string(row).map_err(|error| {
                                rusqlite::Error::ToSqlConversionFailure(Box::new(error))
                            })?,
                        ],
                    )?;
                }
                transaction.commit()
            })
            .map_err(|error| error.to_string())?;
        summaries.push(summary);
    }

    if !all_series.is_empty() {
        store::persist(
            database,
            &dataset.source_id,
            "coverage-generic-v1",
            SourceTier::B,
            dataset.updated_at.as_deref(),
            &all_series,
            &all_observations,
        )?;
    }
    if !summaries.is_empty() {
        catalogue::mark_level(database, &dataset.dataset_id, CoverageLevel::L2)?;
        let ranges = summaries
            .iter()
            .filter_map(|table| table.period_range.as_deref())
            .filter_map(|range| range.split_once('–'))
            .collect::<Vec<_>>();
        if let (Some(first), Some(last)) = (
            ranges.iter().map(|(first, _)| *first).min(),
            ranges.iter().map(|(_, last)| *last).max(),
        ) {
            database
                .with_connection(|connection| {
                    connection
                        .execute(
                            "UPDATE dataset_catalogue SET time_coverage=?2 WHERE dataset_id=?1",
                            params![dataset.dataset_id, format!("{first}–{last}")],
                        )
                        .map(|_| ())
                })
                .map_err(|error| error.to_string())?;
        }
    }
    let series_ids = all_series
        .into_iter()
        .map(|series| series.series_id)
        .collect();
    Ok(ProfileOutcome {
        tables: summaries,
        series_ids,
        series_capped: capped,
    })
}

pub fn summaries(
    database: &Database,
    dataset_id: &str,
) -> Result<Vec<DatasetTableSummary>, String> {
    database
        .with_connection(|connection| {
            let mut statement = connection.prepare(
                "SELECT table_id,sheet,shape,n_rows,n_cols,period_range,profile_json
                 FROM dataset_tables t WHERE dataset_id=?1
                   AND NOT EXISTS(SELECT 1 FROM dataset_tables newer WHERE newer.dataset_id=t.dataset_id
                     AND newer.resource_id=t.resource_id AND newer.snapshot_sha256<>t.snapshot_sha256
                     AND (newer.created_at>t.created_at OR (newer.created_at=t.created_at AND newer.rowid>t.rowid)))
                 ORDER BY created_at DESC,table_id",
            )?;
            statement
                .query_map([dataset_id], |row| {
                    let table_id: String = row.get(0)?;
                    let profile_json: String = row.get(6)?;
                    let profile: serde_json::Value =
                        serde_json::from_str(&profile_json).unwrap_or_default();
                    let columns = profile
                        .get("columns")
                        .cloned()
                        .and_then(|value| serde_json::from_value(value).ok())
                        .unwrap_or_default();
                    let preview_rows = profile
                        .get("previewRows")
                        .cloned()
                        .and_then(|value| serde_json::from_value(value).ok())
                        .unwrap_or_default();
                    Ok(DatasetTableSummary {
                        table_id: table_id.clone(),
                        sheet: row.get(1)?,
                        shape: row.get(2)?,
                        n_rows: row.get::<_, i64>(3)? as u64,
                        n_cols: row.get::<_, i64>(4)? as u64,
                        period_range: row.get(5)?,
                        columns,
                        unparsed_rows: profile
                            .get("unparsedRows")
                            .and_then(serde_json::Value::as_u64)
                            .unwrap_or_default(),
                        preview_rows,
                    })
                })?
                .collect()
        })
        .map_err(|error| error.to_string())
}

pub fn numeric_literal(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || matches!(trimmed, "-" | "—" | "–" | ".." | "…" | "N/A" | "n/a") {
        return None;
    }
    let mut value = ascii_digits(trimmed)
        .replace(['\u{066C}', ',', '\u{00A0}', ' '], "")
        .replace('\u{066B}', ".");
    let negative = value.starts_with('(') && value.ends_with(')');
    if negative {
        value = value[1..value.len() - 1].to_owned();
    }
    if value.ends_with('%') {
        value.pop();
    }
    let parsed = value.parse::<Decimal>().ok()?;
    let parsed = if negative { -parsed } else { parsed };
    Some(parsed.normalize().to_string())
}

fn detect_header_row(rows: &[Vec<String>]) -> usize {
    rows.iter()
        .take(20)
        .position(|row| {
            let cells = row
                .iter()
                .map(|cell| cell.trim())
                .filter(|cell| !cell.is_empty())
                .collect::<Vec<_>>();
            if cells.len() < 2 {
                return false;
            }
            let text = cells
                .iter()
                .filter(|cell| numeric_literal(cell).is_none() && period_literal(cell).is_none())
                .count();
            let periods = cells
                .iter()
                .filter(|cell| period_literal(cell).is_some())
                .count();
            text * 2 >= cells.len() || (text >= 1 && periods >= 2)
        })
        .unwrap_or_default()
}

#[derive(Debug, Clone, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Header {
    key: String,
    label_en: String,
    label_ar: Option<String>,
}

fn normalized_headers(row: &[String], width: usize) -> Vec<Header> {
    (0..width)
        .map(|index| {
            let original = row.get(index).map_or("", String::as_str).trim();
            let pieces = original
                .split(['\r', '\n'])
                .map(str::trim)
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>();
            let arabic = pieces.iter().find(|part| contains_arabic(part)).copied();
            let english = pieces
                .iter()
                .find(|part| !contains_arabic(part))
                .copied()
                .or_else(|| arabic)
                .unwrap_or(original);
            let fallback = format!("column_{}", index + 1);
            Header {
                key: slug(if english.is_empty() {
                    &fallback
                } else {
                    english
                }),
                label_en: if english.is_empty() {
                    fallback
                } else {
                    english.to_owned()
                },
                label_ar: arabic.map(str::to_owned),
            }
        })
        .collect()
}

fn profile_columns(
    headers: &[Header],
    rows: &[(usize, &Vec<String>)],
    dataset: &CatalogueDataset,
) -> Vec<DatasetColumnProfile> {
    headers
        .iter()
        .enumerate()
        .map(|(index, header)| {
            let values = rows
                .iter()
                .filter_map(|(_, row)| row.get(index))
                .map(|value| value.trim())
                .filter(|value| !value.is_empty() && !is_null(value))
                .collect::<Vec<_>>();
            let name = format!(
                "{} {}",
                header.label_en,
                header.label_ar.as_deref().unwrap_or_default()
            );
            let period_name = period_name(&name);
            let parsed = values
                .iter()
                .filter_map(|value| period_literal(value))
                .collect::<Vec<_>>();
            let parsed_periods = parsed.len();
            let hijri = !values.is_empty()
                && parsed.len() == values.len()
                && parsed.iter().all(|period| period.hijri);
            let numeric = values
                .iter()
                .filter(|value| numeric_literal(value).is_some())
                .count();
            let distinct = values.iter().copied().collect::<BTreeSet<_>>().len();
            let kind = if hijri {
                DatasetColumnKind::HijriYear
            } else if period_name || (!values.is_empty() && parsed_periods * 5 >= values.len() * 3)
            {
                DatasetColumnKind::Period
            } else if !values.is_empty() && numeric * 5 >= values.len() * 3 {
                DatasetColumnKind::Numeric
            } else if !values.is_empty() && distinct <= 50 && distinct * 2 <= values.len().max(2) {
                DatasetColumnKind::Dimension
            } else {
                DatasetColumnKind::FreeText
            };
            let context = format!(
                "{} {} {}",
                name,
                dataset.title_en.as_deref().unwrap_or_default(),
                dataset.title_ar.as_deref().unwrap_or_default()
            );
            let metadata=dataset.tags.iter().find_map(|tag|tag.strip_prefix("measure_metadata:")).and_then(|json|serde_json::from_str::<serde_json::Value>(json).ok());
            let published=metadata.as_ref().and_then(|v|v.as_array()).and_then(|items|items.iter().find(|m|m["name"].as_str()==Some(header.label_en.as_str())));
            let unit_context=published.and_then(|m|m["caption"].as_str()).unwrap_or(&context);
            let (mut unit, scale, base_period) = infer_unit(unit_context);
            if unit=="unknown" {if let Some(published)=published.and_then(|m|m["annotations"]["units_of_measurement"].as_str()) {unit=published.into();}}
            DatasetColumnProfile {
                key: header.key.clone(),
                label_en: header.label_en.clone(),
                label_ar: header.label_ar.clone(),
                kind,
                unit,
                scale,
                base_period,
                nulls: rows
                    .iter()
                    .filter(|(_, row)| row.get(index).is_none_or(|value| is_null(value)))
                    .count() as u64,
            }
        })
        .collect()
}

fn table_shape(headers: &[Header], columns: &[DatasetColumnProfile]) -> String {
    let period_headers = headers
        .iter()
        .filter(|header| period_literal(&header.label_en).is_some())
        .count();
    if period_headers >= 2 {
        "wide_by_period".into()
    } else {
        let periods = columns
            .iter()
            .filter(|column| {
                matches!(
                    column.kind,
                    DatasetColumnKind::Period | DatasetColumnKind::HijriYear
                )
            })
            .count();
        let numerics = columns
            .iter()
            .filter(|column| column.kind == DatasetColumnKind::Numeric)
            .count();
        match (periods > 0, numerics) {
            (true, 1) => "long".into(),
            (true, 2..) => "wide_by_measure".into(),
            _ => "unstructured".into(),
        }
    }
}

fn melt(
    shape: &str,
    headers: &[Header],
    columns: &[DatasetColumnProfile],
    rows: &[(usize, &Vec<String>)],
) -> (Vec<LongValue>, u64) {
    let mut values = Vec::new();
    let mut unparsed = 0u64;
    if shape == "wide_by_period" {
        let period_columns = headers
            .iter()
            .enumerate()
            .filter_map(|(index, header)| {
                period_literal(&header.label_en).map(|period| (index, period))
            })
            .collect::<Vec<_>>();
        let dimension_columns = (0..headers.len())
            .filter(|index| {
                !period_columns
                    .iter()
                    .any(|(period_index, _)| period_index == index)
            })
            .collect::<Vec<_>>();
        for (row_number, row) in rows {
            let dimensions = dimension_columns
                .iter()
                .filter_map(|index| {
                    row.get(*index)
                        .filter(|value| !value.trim().is_empty())
                        .map(|value| (headers[*index].label_en.clone(), value.trim().to_owned()))
                })
                .collect::<Vec<_>>();
            let mut parsed = 0usize;
            for (index, period) in &period_columns {
                let Some(literal) = row.get(*index) else {
                    continue;
                };
                if let Some(value) = numeric_literal(literal) {
                    values.push(LongValue {
                        period: period.clone(),
                        measure_index: *index,
                        measure: "value".into(),
                        dimensions: dimensions.clone(),
                        value,
                        row_number: *row_number,
                    });
                    parsed += 1;
                }
            }
            if parsed == 0 && row.iter().any(|cell| !cell.trim().is_empty()) {
                unparsed += 1;
            }
        }
        return (values, unparsed);
    }

    let period_index = columns.iter().position(|column| {
        matches!(
            column.kind,
            DatasetColumnKind::Period | DatasetColumnKind::HijriYear
        )
    });
    let numeric_indices = columns
        .iter()
        .enumerate()
        .filter_map(|(index, column)| (column.kind == DatasetColumnKind::Numeric).then_some(index))
        .collect::<Vec<_>>();
    let dimension_indices = columns
        .iter()
        .enumerate()
        .filter_map(|(index, column)| {
            (column.kind == DatasetColumnKind::Dimension).then_some(index)
        })
        .collect::<Vec<_>>();
    let Some(period_index) = period_index else {
        return (
            values,
            rows.iter()
                .filter(|(_, row)| row.iter().any(|cell| !cell.trim().is_empty()))
                .count() as u64,
        );
    };
    for (row_number, row) in rows {
        let Some(period) = row
            .get(period_index)
            .and_then(|value| period_literal(value))
        else {
            if row.iter().any(|cell| !cell.trim().is_empty()) {
                unparsed += 1;
            }
            continue;
        };
        let dimensions = dimension_indices
            .iter()
            .filter_map(|index| {
                row.get(*index)
                    .filter(|value| !value.trim().is_empty())
                    .map(|value| (headers[*index].label_en.clone(), value.trim().to_owned()))
            })
            .collect::<Vec<_>>();
        let mut parsed = 0usize;
        for index in &numeric_indices {
            let Some(literal) = row.get(*index) else {
                continue;
            };
            if let Some(value) = numeric_literal(literal) {
                values.push(LongValue {
                    period: period.clone(),
                    measure_index: *index,
                    measure: headers[*index].label_en.clone(),
                    dimensions: dimensions.clone(),
                    value,
                    row_number: *row_number,
                });
                parsed += 1;
            }
        }
        if parsed == 0 && row.iter().any(|cell| !cell.trim().is_empty()) {
            unparsed += 1;
        }
    }
    (values, unparsed)
}

fn build_series(
    dataset: &CatalogueDataset,
    resource_id: &str,
    snapshot_sha256: &str,
    table_id: &str,
    columns: &[DatasetColumnProfile],
    values: &[LongValue],
) -> (Vec<SeriesInput>, Vec<ObservationInput>, usize) {
    let chain = search::publisher_chain(dataset);
    let (publisher, aggregator) = chain
        .split_once(" via ")
        .map_or((chain.as_str(), None), |(publisher, aggregator)| {
            (publisher, Some(aggregator.to_owned()))
        });
    let mut groups = BTreeMap::<(usize, String), Vec<&LongValue>>::new();
    for value in values {
        let dimensions = serde_json::to_string(&value.dimensions).unwrap_or_default();
        groups
            .entry((value.measure_index, dimensions))
            .or_default()
            .push(value);
    }
    let group_count = groups.len();
    if group_count > MAX_GENERIC_SERIES {
        return (Vec::new(), Vec::new(), group_count);
    }
    let mut series = Vec::new();
    let mut observations = Vec::new();
    for ((measure_index, dimensions_json), points) in groups {
        let first = points[0];
        let digest = short_hash(&dimensions_json);
        let measure_slug = slug(&first.measure);
        let series_id = format!(
            "ds:{}:{}:{}:{}",
            dataset.dataset_id, resource_id, measure_slug, digest
        );
        let column = columns.get(measure_index);
        let unit = column
            .map(|column| column.unit.as_str())
            .unwrap_or("unknown");
        let value_kind = value_kind(unit);
        let dimension_suffix = first
            .dimensions
            .iter()
            .map(|(_, value)| value.as_str())
            .collect::<Vec<_>>()
            .join(" · ");
        let label = if dimension_suffix.is_empty() {
            first.measure.clone()
        } else {
            format!("{} — {}", first.measure, dimension_suffix)
        };
        let frequency = dominant_frequency(&points);
        series.push(SeriesInput {
            series_id: series_id.clone(),
            source_id: dataset.source_id.clone(),
            label_en: label,
            label_ar: column.and_then(|column| column.label_ar.clone()),
            freq: frequency.into(),
            value_kind: value_kind.into(),
            unit: (unit != "unknown").then(|| unit.to_owned()),
            scale: column.map_or(0, |column| column.scale),
            base_period: column.and_then(|column| column.base_period.clone()),
            display_precision: display_precision(value_kind),
            publisher: publisher.into(),
            publisher_ar: dataset.publisher_name_ar.clone(),
            aggregator: aggregator.clone(),
            publisher_link: dataset
                .resources
                .first()
                .map(|resource| resource.url.clone()),
            facets_json: dimensions_json,
            notes_json: serde_json::json!({
                "datasetId": dataset.dataset_id,
                "resourceId": resource_id,
                "tableId": table_id,
            })
            .to_string(),
            cadence: dataset.frequency.clone(),
            grace: "P30D".into(),
        });
        observations.extend(points.into_iter().map(|point| ObservationInput {
            series_id: series_id.clone(),
            period: point.period.value.clone(),
            value: point.value.clone(),
            snapshot_sha256: snapshot_sha256.into(),
            locator: format!("{}#row={}", table_id, point.row_number + 1),
        }));
    }
    (series, observations, group_count)
}

fn period_literal(value: &str) -> Option<PeriodValue> {
    let value = ascii_digits(value.trim()).replace('م', "");
    if value.is_empty() {
        return None;
    }
    let iso_date = Regex::new(r"^(19|20|21)\d{2}-(0[1-9]|1[0-2])-([0-2]\d|3[01])$").unwrap();
    if iso_date.is_match(&value) {
        return Some(PeriodValue {
            value,
            frequency: "D",
            hijri: false,
        });
    }
    let year_month = Regex::new(r"^((?:19|20|21)\d{2})[-/](0?[1-9]|1[0-2])$").unwrap();
    if let Some(capture) = year_month.captures(&value) {
        return Some(PeriodValue {
            value: format!("{}-{:02}", &capture[1], capture[2].parse::<u8>().ok()?),
            frequency: "M",
            hijri: false,
        });
    }
    let quarter =
        Regex::new(r"(?i)^(?:Q([1-4])\s*((?:19|20|21)\d{2})|((?:19|20|21)\d{2})\s*Q([1-4]))$")
            .unwrap();
    if let Some(capture) = quarter.captures(&value) {
        let q = capture.get(1).or_else(|| capture.get(4))?.as_str();
        let year = capture.get(2).or_else(|| capture.get(3))?.as_str();
        return Some(PeriodValue {
            value: format!("{year}-Q{q}"),
            frequency: "Q",
            hijri: false,
        });
    }
    let half = Regex::new(r"(?i)^(?:H([12])\s*((?:19|20|21)\d{2})|((?:19|20|21)\d{2})\s*H([12]))$")
        .unwrap();
    if let Some(capture) = half.captures(&value) {
        let half = capture.get(1).or_else(|| capture.get(4))?.as_str();
        let year = capture.get(2).or_else(|| capture.get(3))?.as_str();
        return Some(PeriodValue {
            value: format!("{year}-H{half}"),
            frequency: "H",
            hijri: false,
        });
    }
    let lower = value.to_lowercase();
    let quarter_words = [
        ("first quarter", 1),
        ("second quarter", 2),
        ("third quarter", 3),
        ("fourth quarter", 4),
        ("الربع الأول", 1),
        ("الربع الاول", 1),
        ("الربع الثاني", 2),
        ("الربع الثالث", 3),
        ("الربع الرابع", 4),
    ];
    if let Some((_, quarter)) = quarter_words.iter().find(|(word, _)| lower.contains(word)) {
        if let Some(year) = find_year(&lower, 1900, 2199) {
            return Some(PeriodValue {
                value: format!("{year}-Q{quarter}"),
                frequency: "Q",
                hijri: false,
            });
        }
    }
    let months = [
        ("jan", 1),
        ("january", 1),
        ("يناير", 1),
        ("feb", 2),
        ("february", 2),
        ("فبراير", 2),
        ("mar", 3),
        ("march", 3),
        ("مارس", 3),
        ("apr", 4),
        ("april", 4),
        ("أبريل", 4),
        ("ابريل", 4),
        ("may", 5),
        ("مايو", 5),
        ("jun", 6),
        ("june", 6),
        ("يونيو", 6),
        ("jul", 7),
        ("july", 7),
        ("يوليو", 7),
        ("aug", 8),
        ("august", 8),
        ("أغسطس", 8),
        ("اغسطس", 8),
        ("sep", 9),
        ("sept", 9),
        ("september", 9),
        ("سبتمبر", 9),
        ("oct", 10),
        ("october", 10),
        ("أكتوبر", 10),
        ("اكتوبر", 10),
        ("nov", 11),
        ("november", 11),
        ("نوفمبر", 11),
        ("dec", 12),
        ("december", 12),
        ("ديسمبر", 12),
    ];
    if let Some((_, month)) = months.iter().find(|(word, _)| lower.contains(word)) {
        if let Some(year) = find_year(&lower, 1900, 2199) {
            return Some(PeriodValue {
                value: format!("{year}-{month:02}"),
                frequency: "M",
                hijri: false,
            });
        }
    }
    if let Ok(year) = value.parse::<u16>() {
        if (1900..=2199).contains(&year) {
            return Some(PeriodValue {
                value,
                frequency: "A",
                hijri: false,
            });
        }
        if (1300..=1600).contains(&year) {
            return Some(PeriodValue {
                value: format!("H{year}"),
                frequency: "A",
                hijri: true,
            });
        }
    }
    None
}

fn infer_unit(value: &str) -> (String, i32, Option<String>) {
    let lower = ascii_digits(&value.to_lowercase());
    let scale = if lower.contains("billion") || lower.contains("مليار") {
        9
    } else if lower.contains("million") || lower.contains("مليون") {
        6
    } else if lower.contains("thousand") || lower.contains("ألف") || lower.contains("الف") {
        3
    } else {
        0
    };
    let unit = if lower.contains('%') || lower.contains("percent") || lower.contains("نسبة مئوية")
    {
        "percent"
    } else if lower.contains("sar") || lower.contains("riyal") || lower.contains("ريال") || lower.contains('⃁') {
        "SAR"
    } else if lower.contains("index") || lower.contains("مؤشر") {
        "index"
    } else if lower.contains("count") || lower.contains("number of") || lower.contains("عدد") {
        "count"
    } else {
        "unknown"
    };
    let base = Regex::new(r"(?i)(?:index\s*)?\((\d{4})\s*=\s*100\)")
        .unwrap()
        .captures(&lower)
        .map(|capture| capture[1].to_owned());
    (unit.into(), scale, base)
}

fn period_range(values: &[LongValue]) -> Option<String> {
    let periods = values
        .iter()
        .map(|value| value.period.value.as_str())
        .collect::<BTreeSet<_>>();
    match (periods.first(), periods.last()) {
        (Some(first), Some(last)) if first == last => Some((*first).to_owned()),
        (Some(first), Some(last)) => Some(format!("{first}–{last}")),
        _ => None,
    }
}

fn preview(rows: &[Vec<String>]) -> Vec<Vec<String>> {
    // Keep the header plus the first and last ten data rows so the generic
    // table view represents both ends of a publication without loading it all.
    if rows.len() <= 21 {
        return rows.to_vec();
    }
    rows[..11]
        .iter()
        .chain(rows[rows.len() - 10..].iter())
        .cloned()
        .collect()
}

fn dominant_frequency(points: &[&LongValue]) -> &'static str {
    let mut counts = BTreeMap::<&'static str, usize>::new();
    for point in points {
        *counts.entry(point.period.frequency).or_default() += 1;
    }
    counts
        .into_iter()
        .max_by_key(|(_, count)| *count)
        .map_or("A", |(frequency, _)| frequency)
}

fn value_kind(unit: &str) -> &'static str {
    match unit {
        "percent" => "percent",
        "index" => "index",
        "SAR" => "amount",
        "count" => "count",
        _ => "amount",
    }
}

fn display_precision(value_kind: &str) -> u32 {
    match value_kind {
        "percent" | "ratio" | "index" => 2,
        _ => 0,
    }
}

fn period_name(value: &str) -> bool {
    let value = value.to_lowercase();
    [
        "year",
        "month",
        "quarter",
        "date",
        "period",
        "time",
        "السنة",
        "سنة",
        "الشهر",
        "الربع",
        "التاريخ",
        "الفترة",
    ]
    .iter()
    .any(|word| value.contains(word))
}

fn is_null(value: &str) -> bool {
    matches!(
        value.trim(),
        "" | "-" | "—" | "–" | ".." | "…" | "N/A" | "n/a"
    )
}

fn contains_arabic(value: &str) -> bool {
    value
        .chars()
        .any(|character| ('\u{0600}'..='\u{06FF}').contains(&character))
}

fn ascii_digits(value: &str) -> String {
    value
        .chars()
        .map(|character| match character {
            '٠' | '۰' => '0',
            '١' | '۱' => '1',
            '٢' | '۲' => '2',
            '٣' | '۳' => '3',
            '٤' | '۴' => '4',
            '٥' | '۵' => '5',
            '٦' | '۶' => '6',
            '٧' | '۷' => '7',
            '٨' | '۸' => '8',
            '٩' | '۹' => '9',
            other => other,
        })
        .collect()
}

fn find_year(value: &str, min: u16, max: u16) -> Option<u16> {
    Regex::new(r"\d{4}")
        .unwrap()
        .find_iter(value)
        .filter_map(|capture| capture.as_str().parse::<u16>().ok())
        .find(|year| (min..=max).contains(year))
}

fn slug(value: &str) -> String {
    let slug = value
        .to_lowercase()
        .chars()
        .map(|character| {
            if character.is_alphanumeric() {
                character
            } else {
                '_'
            }
        })
        .collect::<String>()
        .split('_')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("_");
    if slug.is_empty() {
        "value".into()
    } else {
        slug
    }
}

fn short_hash(value: &str) -> String {
    hex::encode(Sha256::digest(value.as_bytes()))[..12].to_owned()
}

fn table_id(
    dataset_id: &str,
    resource_id: &str,
    sheet: Option<&str>,
    table_number: usize,
    snapshot_sha256: &str,
) -> String {
    let material = format!(
        "{dataset_id}\0{resource_id}\0{}\0{table_number}\0{snapshot_sha256}",
        sheet.unwrap_or_default()
    );
    format!("dt:{}", short_hash(&material))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coverage::{CatalogueResource, DatasetAccess, LicenceClass, RawTable, catalogue};

    #[test]
    fn parses_saudi_numbers_and_period_goldens_without_silent_hijri_conversion() {
        assert_eq!(numeric_literal("١٬٢٣٤٫٥٠"), Some("1234.5".into()));
        assert_eq!(numeric_literal("(1,234)"), Some("-1234".into()));
        assert_eq!(numeric_literal("-"), None);
        assert_eq!(period_literal("SEP 2025").unwrap().value, "2025-09");
        assert_eq!(period_literal("الربع الأول 2024م").unwrap().value, "2024-Q1");
        let hijri = period_literal("1445").unwrap();
        assert_eq!(hijri.value, "H1445");
        assert!(hijri.hijri);
    }

    #[test]
    fn wide_by_period_melts_without_changing_values() {
        let headers = normalized_headers(&["sector".into(), "2024".into(), "2025".into()], 3);
        let columns = vec![
            column("sector", DatasetColumnKind::Dimension),
            column("2024", DatasetColumnKind::Numeric),
            column("2025", DatasetColumnKind::Numeric),
        ];
        let rows = vec![vec!["Trade".into(), "1.2300".into(), "(2,000)".into()]];
        let rows = vec![(1, &rows[0])];
        let (melted, unparsed) = melt("wide_by_period", &headers, &columns, &rows);
        assert_eq!(unparsed, 0);
        assert_eq!(
            melted
                .iter()
                .map(|value| value.value.as_str())
                .collect::<Vec<_>>(),
            ["1.23", "-2000"]
        );
        assert_eq!(
            melted
                .iter()
                .map(|value| value.period.value.as_str())
                .collect::<Vec<_>>(),
            ["2024", "2025"]
        );
    }

    #[test]
    fn kapsarc_credit_shape_registers_one_series_per_activity() {
        let database = Database::open_reference_in_memory().unwrap();
        database.with_connection(|connection| connection.execute(
            "INSERT INTO opendata_snapshots(sha256,connector_id,url,status,content_type,byte_len,payload,retrieved_at,origin)
             VALUES('credit-snapshot','kapsarc','user-import://credit.csv',NULL,'text/csv',2,x'7B7D',1,'user_import')", [],
        )).unwrap();
        let dataset = fixture_dataset();
        catalogue::begin_sync(&database, "kapsarc", "2026-10-05").unwrap();
        catalogue::persist_page(
            &database,
            "kapsarc",
            "fixture",
            "credit-snapshot",
            "2026-10-05",
            std::slice::from_ref(&dataset),
        )
        .unwrap();
        let mut rows = vec![vec![
            "date_object".into(),
            "economic_activity".into(),
            "value".into(),
        ]];
        for activity in 1..=17 {
            rows.push(vec![
                "2026-01".into(),
                format!("Sector {activity}"),
                format!("{activity}"),
            ]);
            rows.push(vec![
                "2026-02".into(),
                format!("Sector {activity}"),
                format!("{}", activity + 1),
            ]);
        }
        let outcome = profile_and_store(
            &database,
            &dataset,
            "csv",
            "credit-snapshot",
            ReadTables {
                tables: vec![RawTable {
                    sheet: None,
                    rows,
                    footnote_rows: Vec::new(),
                }],
                hidden_sheets: Vec::new(),
                encoding: Some("utf-8".into()),
            },
            "2026-10-05",
        )
        .unwrap();
        assert_eq!(outcome.series_ids.len(), 17);
        assert_eq!(outcome.tables[0].shape, "long");
        assert_eq!(outcome.tables[0].columns[0].kind, DatasetColumnKind::Period);
        assert_eq!(
            outcome.tables[0].columns[1].kind,
            DatasetColumnKind::Dimension
        );
        let source_line: String = database
            .with_connection(|connection| {
                connection.query_row(
                    "SELECT publisher || ' via ' || aggregator FROM pack_series LIMIT 1",
                    [],
                    |row| row.get(0),
                )
            })
            .unwrap();
        assert_eq!(source_line, "SAMA via KAPSARC");
    }

    fn column(label: &str, kind: DatasetColumnKind) -> DatasetColumnProfile {
        DatasetColumnProfile {
            key: slug(label),
            label_en: label.into(),
            label_ar: None,
            kind,
            unit: "unknown".into(),
            scale: 0,
            base_period: None,
            nulls: 0,
        }
    }

    fn fixture_dataset() -> CatalogueDataset {
        CatalogueDataset {
            dataset_id: "kapsarc:bank-credit-by-economic-activity-17-sectors".into(),
            source_id: "kapsarc".into(),
            native_id: "bank-credit-by-economic-activity-17-sectors".into(),
            publisher_id: Some("sama".into()),
            publisher_name_en: Some("SAMA".into()),
            publisher_name_ar: Some("البنك المركزي السعودي".into()),
            title_en: Some("Bank Credit by Economic Activity 17 sectors (Million SAR)".into()),
            title_ar: None,
            description_en: None,
            description_ar: None,
            categories: vec!["Finance".into()],
            tags: vec!["credit".into()],
            frequency: "monthly".into(),
            time_coverage: None,
            updated_at: Some("2026-07-31".into()),
            resources: vec![CatalogueResource {
                id: "csv".into(),
                name: "CSV".into(),
                format: "csv".into(),
                url: "https://datasource.kapsarc.org/credit.csv".into(),
                size: None,
                tabular: true,
            }],
            licence: Some("Open Government Licence".into()),
            licence_class: LicenceClass::Attribution,
            access: DatasetAccess::ImportOnly,
            level: CoverageLevel::L1,
            first_seen_at: "2026-10-05".into(),
            last_seen_at: "2026-10-05".into(),
            removed_at: None,
        }
    }
}
