use std::collections::{BTreeMap, BTreeSet};

use chrono::Utc;
use rusqlite::params;
use rust_decimal::Decimal;

use crate::{
    coverage::{CatalogueDataset, DatasetLink, catalogue},
    index::database::Database,
};

pub fn build_candidates(database: &Database) -> Result<usize, String> {
    let datasets = catalogue::list(database, None, false, 2_000)?;
    let mut inserted = 0usize;
    database
        .with_connection(|connection| {
            let transaction = connection.unchecked_transaction()?;
            for (index, left) in datasets.iter().enumerate() {
                for right in datasets.iter().skip(index + 1) {
                    if left.source_id == right.source_id
                        || publisher(left) != publisher(right)
                        || !frequency_compatible(&left.frequency, &right.frequency)
                    {
                        continue;
                    }
                    let score = token_similarity(&title(left), &title(right));
                    if score < 0.9 {
                        continue;
                    }
                    let (a, b) = ordered(&left.dataset_id, &right.dataset_id);
                    inserted += transaction.execute(
                        "INSERT INTO dataset_links(a,b,kind,evidence,confidence,reviewed,detail,updated_at)
                         VALUES(?1,?2,'candidate','metadata',?3,0,?4,?5)
                         ON CONFLICT(a,b) DO UPDATE SET
                           confidence=CASE WHEN dataset_links.reviewed=0 THEN excluded.confidence ELSE dataset_links.confidence END,
                           detail=CASE WHEN dataset_links.reviewed=0 THEN excluded.detail ELSE dataset_links.detail END,
                           updated_at=excluded.updated_at",
                        params![
                            a,
                            b,
                            score.to_string(),
                            "same publisher, compatible cadence and title token similarity >= 0.9",
                            Utc::now().to_rfc3339(),
                        ],
                    )?;
                }
            }
            transaction.commit()
        })
        .map_err(|error| error.to_string())?;
    Ok(inserted)
}

pub fn compare_values(database: &Database) -> Result<usize, String> {
    let candidates = links(database)?
        .into_iter()
        .filter(|link| link.kind == "candidate" && !link.reviewed)
        .collect::<Vec<_>>();
    let mut confirmed = 0usize;
    for link in candidates {
        let left = series_points(database, &link.a)?;
        let right = series_points(database, &link.b)?;
        let mut compared = 0usize;
        let mut mismatches = 0usize;
        for (label, left_series) in &left {
            let Some(right_series) = right.get(label) else {
                continue;
            };
            for (period, (left_value, left_precision)) in left_series {
                let Some((right_value, right_precision)) = right_series.get(period) else {
                    continue;
                };
                compared += 1;
                let precision = (*left_precision).min(*right_precision);
                if rounded(left_value, precision) != rounded(right_value, precision) {
                    mismatches += 1;
                }
            }
        }
        if compared == 0 {
            continue;
        }
        let (kind, confidence, detail) = if mismatches == 0 {
            confirmed += 1;
            (
                "same_as",
                "1.0",
                format!("{compared} overlapping observations match at display precision"),
            )
        } else {
            (
                "candidate",
                "0.5",
                format!("{mismatches} of {compared} overlapping observations differ"),
            )
        };
        database
            .with_connection(|connection| {
                connection.execute(
                    "UPDATE dataset_links SET kind=?3,evidence='values',confidence=?4,detail=?5,updated_at=?6
                     WHERE a=?1 AND b=?2 AND reviewed=0",
                    params![
                        link.a,
                        link.b,
                        kind,
                        confidence,
                        detail,
                        Utc::now().to_rfc3339()
                    ],
                )?;
                Ok(())
            })
            .map_err(|error| error.to_string())?;
    }
    Ok(confirmed)
}

pub fn links(database: &Database) -> Result<Vec<DatasetLink>, String> {
    database
        .with_connection(|connection| {
            let mut statement = connection.prepare(
                "SELECT a,b,kind,evidence,confidence,reviewed,detail FROM dataset_links ORDER BY a,b",
            )?;
            statement
                .query_map([], |row| {
                    let confidence: String = row.get(4)?;
                    Ok(DatasetLink {
                        a: row.get(0)?,
                        b: row.get(1)?,
                        kind: row.get(2)?,
                        evidence: row.get(3)?,
                        confidence: confidence.parse().unwrap_or_default(),
                        reviewed: row.get::<_, i64>(5)? != 0,
                        detail: row.get(6)?,
                    })
                })?
                .collect()
        })
        .map_err(|error| error.to_string())
}

pub fn confirmed_for(
    database: &Database,
    dataset_id: &str,
) -> Result<Vec<CatalogueDataset>, String> {
    let ids = database
        .with_connection(|connection| {
            let mut statement = connection.prepare(
                "SELECT CASE WHEN a=?1 THEN b ELSE a END FROM dataset_links
                 WHERE kind='same_as' AND (a=?1 OR b=?1) ORDER BY 1",
            )?;
            statement
                .query_map([dataset_id], |row| row.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|error| error.to_string())?;
    let mut datasets = ids
        .into_iter()
        .filter_map(|id| match catalogue::get(database, &id) {
            Ok(Some(dataset)) => Some(Ok(dataset)),
            Ok(None) => None,
            Err(error) => Some(Err(error)),
        })
        .collect::<Result<Vec<_>, _>>()?;
    datasets.sort_by(|left, right| {
        super::search::source_preference(right)
            .total_cmp(&super::search::source_preference(left))
            .then_with(|| right.updated_at.cmp(&left.updated_at))
            .then_with(|| left.dataset_id.cmp(&right.dataset_id))
    });
    Ok(datasets)
}

fn series_points(
    database: &Database,
    dataset_id: &str,
) -> Result<BTreeMap<String, BTreeMap<String, (String, u32)>>, String> {
    let dataset = catalogue::get(database, dataset_id)?
        .ok_or_else(|| format!("unknown catalogue dataset {dataset_id}"))?;
    database
        .with_connection(|connection| {
            let mut statement = connection.prepare(
                "SELECT series.series_id,series.label_en,series.display_precision,current.period,current.value
                 FROM pack_series series
                 JOIN pack_current current ON current.series_id=series.series_id
                 WHERE series.series_id=?1
                    OR json_extract(series.notes_json,'$.datasetId')=?2
                 ORDER BY series.series_id,current.period",
            )?;
            let rows = statement
                .query_map(params![dataset.native_id, dataset_id], |row| {
                    Ok((
                        row.get::<_, String>(1)?,
                        row.get::<_, u32>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                    ))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            let mut result = BTreeMap::<String, BTreeMap<String, (String, u32)>>::new();
            for (label, precision, period, value) in rows {
                result
                    .entry(normalize(&label))
                    .or_default()
                    .insert(period, (value, precision));
            }
            Ok(result)
        })
        .map_err(|error| error.to_string())
}

fn publisher(dataset: &CatalogueDataset) -> String {
    dataset
        .publisher_id
        .as_deref()
        .or(dataset.publisher_name_en.as_deref())
        .or(dataset.publisher_name_ar.as_deref())
        .map(normalize)
        .unwrap_or_default()
}

fn title(dataset: &CatalogueDataset) -> String {
    [dataset.title_en.as_deref(), dataset.title_ar.as_deref()]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" ")
}

fn token_similarity(left: &str, right: &str) -> f64 {
    let left = normalize(left)
        .split_whitespace()
        .map(str::to_owned)
        .collect::<BTreeSet<_>>();
    let right = normalize(right)
        .split_whitespace()
        .map(str::to_owned)
        .collect::<BTreeSet<_>>();
    if left.is_empty() || right.is_empty() {
        return 0.0;
    }
    let intersection = left.intersection(&right).count() as f64;
    let union = left.union(&right).count() as f64;
    intersection / union
}

fn normalize(value: &str) -> String {
    value
        .to_lowercase()
        .chars()
        .map(|character| {
            if character.is_alphanumeric() {
                character
            } else {
                ' '
            }
        })
        .collect::<String>()
        .split_whitespace()
        .filter(|word| !matches!(*word, "dataset" | "data" | "table" | "بيانات" | "جدول"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn frequency_compatible(left: &str, right: &str) -> bool {
    left == right || left == "unknown" || right == "unknown"
}

fn rounded(value: &str, precision: u32) -> Option<Decimal> {
    value
        .parse::<Decimal>()
        .ok()
        .map(|value| value.round_dp(precision))
}

fn ordered<'a>(left: &'a str, right: &'a str) -> (&'a str, &'a str) {
    if left < right {
        (left, right)
    } else {
        (right, left)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_similarity_is_token_set_based_and_order_independent() {
        assert_eq!(
            token_similarity("Consumer Price Index", "Index Consumer Price"),
            1.0
        );
        assert!(token_similarity("Consumer Price Index", "Labour force") < 0.9);
    }
}
