use std::collections::BTreeSet;

use rusqlite::{OptionalExtension, params};

use crate::index::database::Database;
use crate::index::{
    embedding::DeterministicLocalEmbedder,
    ingest::{Embedder, f32_blob},
};

use super::{
    CatalogueCategorySummary, CatalogueDataset, CatalogueResource, CoverageLevel, DatasetAccess,
    LicenceClass,
};

pub fn begin_sync(database: &Database, source_id: &str, now: &str) -> Result<(), String> {
    database
        .with_connection(|connection| {
            connection.execute(
                "INSERT INTO catalogue_sources(id,status,last_attempt_at) VALUES(?1,'syncing',?2)
                 ON CONFLICT(id) DO UPDATE SET status='syncing',last_attempt_at=excluded.last_attempt_at,message=NULL",
                params![source_id, now],
            )?;
            Ok(())
        })
        .map_err(|error| error.to_string())
}

pub fn fail_sync(
    database: &Database,
    source_id: &str,
    status: &str,
    message: &str,
    now: &str,
) -> Result<(), String> {
    if !matches!(status, "blocked" | "unreachable" | "failed" | "partial") {
        return Err(format!("invalid catalogue failure status {status}"));
    }
    database
        .with_connection(|connection| {
            connection.execute(
                "INSERT INTO catalogue_sources(id,status,last_attempt_at,message) VALUES(?1,?2,?3,?4)
                 ON CONFLICT(id) DO UPDATE SET status=excluded.status,last_attempt_at=excluded.last_attempt_at,message=excluded.message",
                params![source_id, status, now, message],
            )?;
            Ok(())
        })
        .map_err(|error| error.to_string())
}

pub fn persist_page(
    database: &Database,
    source_id: &str,
    page_key: &str,
    snapshot_sha256: &str,
    fetched_at: &str,
    records: &[CatalogueDataset],
) -> Result<(), String> {
    database
        .with_connection(|connection| {
            let transaction = connection.unchecked_transaction()?;
            transaction.execute(
                "INSERT OR IGNORE INTO catalogue_snapshots(source_id,page_key,snapshot_sha256,fetched_at) VALUES(?1,?2,?3,?4)",
                params![source_id, page_key, snapshot_sha256, fetched_at],
            )?;
            for record in records {
                if record.source_id != source_id {
                    return Err(rusqlite::Error::InvalidParameterName(format!(
                        "catalogue row {} belongs to {}, not {source_id}",
                        record.dataset_id, record.source_id
                    )));
                }
                let resources = serde_json::to_string(&record.resources)
                    .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
                let categories = serde_json::to_string(&record.categories)
                    .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
                let tags = serde_json::to_string(&record.tags)
                    .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
                transaction.execute(
                    "INSERT INTO dataset_catalogue(
                       dataset_id,source_id,native_id,publisher_id,publisher_name_en,publisher_name_ar,
                       title_en,title_ar,description_en,description_ar,categories_json,tags_json,frequency,
                       time_coverage,updated_at,resources_json,licence,licence_class,access,level,
                       first_seen_at,last_seen_at,removed_at
                     ) VALUES(
                       ?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,NULL
                     ) ON CONFLICT(dataset_id) DO UPDATE SET
                       publisher_id=excluded.publisher_id,publisher_name_en=excluded.publisher_name_en,
                       publisher_name_ar=excluded.publisher_name_ar,title_en=excluded.title_en,title_ar=excluded.title_ar,
                       description_en=excluded.description_en,description_ar=excluded.description_ar,
                       categories_json=excluded.categories_json,tags_json=excluded.tags_json,frequency=excluded.frequency,
                       time_coverage=excluded.time_coverage,updated_at=excluded.updated_at,
                       resources_json=excluded.resources_json,licence=excluded.licence,
                       licence_class=excluded.licence_class,access=excluded.access,
                       level=CASE dataset_catalogue.level WHEN 'L3' THEN 'L3' WHEN 'L2' THEN 'L2' ELSE excluded.level END,
                       last_seen_at=excluded.last_seen_at,removed_at=NULL",
                    params![
                        record.dataset_id,
                        record.source_id,
                        record.native_id,
                        record.publisher_id,
                        record.publisher_name_en,
                        record.publisher_name_ar,
                        record.title_en,
                        record.title_ar,
                        record.description_en,
                        record.description_ar,
                        categories,
                        tags,
                        normalise_frequency(&record.frequency),
                        record.time_coverage,
                        record.updated_at,
                        resources,
                        record.licence,
                        licence_db(record.licence_class),
                        access_db(record.access),
                        level_db(record.level),
                        record.first_seen_at,
                        fetched_at,
                    ],
                )?;
                let rowid = transaction.query_row(
                    "SELECT rowid FROM dataset_catalogue WHERE dataset_id=?1",
                    [&record.dataset_id],
                    |row| row.get::<_, i64>(0),
                )?;
                let searchable = [
                    record.title_en.as_deref().unwrap_or_default(),
                    record.title_ar.as_deref().unwrap_or_default(),
                    record.description_en.as_deref().unwrap_or_default(),
                    record.description_ar.as_deref().unwrap_or_default(),
                    record.publisher_name_en.as_deref().unwrap_or_default(),
                    record.publisher_name_ar.as_deref().unwrap_or_default(),
                    &record.categories.join(" "),
                    &record.tags.join(" "),
                ]
                .join(" ");
                let embedding = DeterministicLocalEmbedder
                    .embed(&searchable)
                    .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(std::io::Error::other(error))))?;
                transaction.execute(
                    "DELETE FROM dataset_catalogue_vec WHERE dataset_rowid=?1",
                    [rowid],
                )?;
                transaction.execute(
                    "INSERT INTO dataset_catalogue_vec(dataset_rowid,embedding) VALUES(?1,?2)",
                    params![rowid, f32_blob(&embedding)],
                )?;
            }
            transaction.commit()
        })
        .map_err(|error| error.to_string())
}

pub fn complete_sync(
    database: &Database,
    source_id: &str,
    seen_ids: &BTreeSet<String>,
    now: &str,
) -> Result<(), String> {
    database
        .with_connection(|connection| {
            let transaction = connection.unchecked_transaction()?;
            {
                let mut statement = transaction.prepare(
                    "SELECT dataset_id FROM dataset_catalogue WHERE source_id=?1 AND removed_at IS NULL",
                )?;
                let existing = statement
                    .query_map([source_id], |row| row.get::<_, String>(0))?
                    .collect::<Result<Vec<_>, _>>()?;
                for dataset_id in existing {
                    if !seen_ids.contains(&dataset_id) {
                        transaction.execute(
                            "UPDATE dataset_catalogue SET removed_at=?2 WHERE dataset_id=?1 AND removed_at IS NULL",
                            params![dataset_id, now],
                        )?;
                    }
                }
            }
            transaction.execute(
                "INSERT INTO catalogue_sources(id,status,last_attempt_at,last_success_at,records,message,checkpoint)
                 VALUES(?1,'ready',?2,?2,?3,NULL,NULL)
                 ON CONFLICT(id) DO UPDATE SET status='ready',last_attempt_at=excluded.last_attempt_at,
                   last_success_at=excluded.last_success_at,records=excluded.records,message=NULL,checkpoint=NULL",
                params![source_id, now, seen_ids.len() as i64],
            )?;
            transaction.commit()
        })
        .map_err(|error| error.to_string())
}

pub fn get(database: &Database, dataset_id: &str) -> Result<Option<CatalogueDataset>, String> {
    database
        .with_connection(|connection| {
            connection
                .query_row(
                    "SELECT dataset_id,source_id,native_id,publisher_id,publisher_name_en,publisher_name_ar,
                            title_en,title_ar,description_en,description_ar,categories_json,tags_json,frequency,
                            time_coverage,updated_at,resources_json,licence,licence_class,access,level,
                            first_seen_at,last_seen_at,removed_at
                     FROM dataset_catalogue WHERE dataset_id=?1",
                    [dataset_id],
                    row_to_dataset,
                )
                .optional()
        })
        .map_err(|error| error.to_string())
}

pub fn list(
    database: &Database,
    source_id: Option<&str>,
    include_removed: bool,
    limit: usize,
) -> Result<Vec<CatalogueDataset>, String> {
    let limit = limit.clamp(1, 2_000) as i64;
    database
        .with_connection(|connection| {
            let mut statement = connection.prepare(
                "SELECT dataset_id,source_id,native_id,publisher_id,publisher_name_en,publisher_name_ar,
                        title_en,title_ar,description_en,description_ar,categories_json,tags_json,frequency,
                        time_coverage,updated_at,resources_json,licence,licence_class,access,level,
                        first_seen_at,last_seen_at,removed_at
                 FROM dataset_catalogue
                 WHERE (?1 IS NULL OR source_id=?1) AND (?2=1 OR removed_at IS NULL)
                 ORDER BY COALESCE(updated_at,'') DESC,dataset_id LIMIT ?3",
            )?;
            statement
                .query_map(params![source_id, i64::from(include_removed), limit], row_to_dataset)?
                .collect()
        })
        .map_err(|error| error.to_string())
}

pub fn categories(
    database: &Database,
    source_id: Option<&str>,
) -> Result<Vec<CatalogueCategorySummary>, String> {
    super::browser::page(
        database,
        &super::browser::CatalogueBrowseOptions {
            source_id: source_id.map(str::to_owned),
            ..Default::default()
        },
    )
    .map(|page| page.categories)
}

#[allow(clippy::too_many_arguments)]
pub fn browse(
    database: &Database,
    source_id: Option<&str>,
    category: Option<&str>,
    publisher: Option<&str>,
    frequency: Option<&str>,
    level: Option<&str>,
    licence: Option<&str>,
    limit: usize,
) -> Result<Vec<CatalogueDataset>, String> {
    let limit = limit.clamp(1, 2_000) as i64;
    database
        .with_connection(|connection| {
            let mut statement = connection.prepare(
                "SELECT dataset_id,source_id,native_id,publisher_id,publisher_name_en,publisher_name_ar,
                        title_en,title_ar,description_en,description_ar,categories_json,tags_json,frequency,
                        time_coverage,updated_at,resources_json,licence,licence_class,access,level,
                        first_seen_at,last_seen_at,removed_at
                 FROM dataset_catalogue
                 WHERE removed_at IS NULL
                   AND (?1 IS NULL OR source_id=?1)
                   AND (?2 IS NULL OR EXISTS(SELECT 1 FROM json_each(categories_json) WHERE value=?2))
                   AND (?3 IS NULL OR publisher_id=?3 OR publisher_name_en=?3 OR publisher_name_ar=?3)
                   AND (?4 IS NULL OR frequency=?4)
                   AND (?5 IS NULL OR level=?5)
                   AND (?6 IS NULL OR licence_class=?6)
                 ORDER BY COALESCE(updated_at,'') DESC,dataset_id LIMIT ?7",
            )?;
            statement
                .query_map(
                    params![source_id, category, publisher, frequency, level, licence, limit],
                    row_to_dataset,
                )?
                .collect()
        })
        .map_err(|error| error.to_string())
}

pub fn mark_level(
    database: &Database,
    dataset_id: &str,
    level: CoverageLevel,
) -> Result<(), String> {
    if level == CoverageLevel::L0 {
        return Err("catalogue datasets cannot be marked L0".into());
    }
    database
        .with_connection(|connection| {
            let changed = connection.execute(
                "UPDATE dataset_catalogue SET level=?2 WHERE dataset_id=?1",
                params![dataset_id, level_db(level)],
            )?;
            if changed == 0 {
                return Err(rusqlite::Error::QueryReturnedNoRows);
            }
            Ok(())
        })
        .map_err(|error| error.to_string())
}

pub(crate) fn row_to_dataset(row: &rusqlite::Row<'_>) -> rusqlite::Result<CatalogueDataset> {
    let categories: String = row.get(10)?;
    let tags: String = row.get(11)?;
    let resources: String = row.get(15)?;
    Ok(CatalogueDataset {
        dataset_id: row.get(0)?,
        source_id: row.get(1)?,
        native_id: row.get(2)?,
        publisher_id: row.get(3)?,
        publisher_name_en: row.get(4)?,
        publisher_name_ar: row.get(5)?,
        title_en: row.get(6)?,
        title_ar: row.get(7)?,
        description_en: row.get(8)?,
        description_ar: row.get(9)?,
        categories: serde_json::from_str(&categories).unwrap_or_default(),
        tags: serde_json::from_str(&tags).unwrap_or_default(),
        frequency: row.get(12)?,
        time_coverage: row.get(13)?,
        updated_at: row.get(14)?,
        resources: serde_json::from_str::<Vec<CatalogueResource>>(&resources).unwrap_or_default(),
        licence: row.get(16)?,
        licence_class: licence_from_db(&row.get::<_, String>(17)?),
        access: access_from_db(&row.get::<_, String>(18)?),
        level: level_from_db(&row.get::<_, String>(19)?),
        first_seen_at: row.get(20)?,
        last_seen_at: row.get(21)?,
        removed_at: row.get(22)?,
    })
}

pub fn normalise_frequency(value: &str) -> &'static str {
    match value.trim().to_lowercase().as_str() {
        "d" | "day" | "daily" | "يومي" => "daily",
        "w" | "week" | "weekly" | "أسبوعي" | "اسبوعي" => "weekly",
        "m" | "month" | "monthly" | "شهري" => "monthly",
        "q" | "quarter" | "quarterly" | "ربع سنوي" => "quarterly",
        "a" | "annual" | "annually" | "yearly" | "year" | "سنوي" => "yearly",
        "irregular" => "irregular",
        "one_off" | "one-off" | "once" => "one_off",
        _ => "unknown",
    }
}

pub fn classify_licence(value: Option<&str>) -> LicenceClass {
    let normal = value.unwrap_or_default().to_lowercase();
    if normal.contains("by-nc")
        || normal.contains("non-commercial")
        || normal.contains("noncommercial")
    {
        LicenceClass::NonCommercial
    } else if normal.contains("by-nd")
        || normal.contains("no derivatives")
        || normal.contains("no-derivatives")
    {
        LicenceClass::NoDerivatives
    } else if normal.contains("restricted") || normal.contains("private") {
        LicenceClass::Restricted
    } else if normal.contains("cc by")
        || normal.contains("odc-by")
        || normal.contains("attribution")
    {
        LicenceClass::Attribution
    } else if normal.contains("public domain") || normal.contains("cc0") || normal.contains("odbl")
    {
        LicenceClass::Open
    } else {
        LicenceClass::Unknown
    }
}

fn licence_db(value: LicenceClass) -> &'static str {
    match value {
        LicenceClass::Open => "open",
        LicenceClass::Attribution => "attribution",
        LicenceClass::NonCommercial => "non_commercial",
        LicenceClass::NoDerivatives => "no_derivatives",
        LicenceClass::Restricted => "restricted",
        LicenceClass::Unknown => "unknown",
    }
}

fn licence_from_db(value: &str) -> LicenceClass {
    match value {
        "open" => LicenceClass::Open,
        "attribution" => LicenceClass::Attribution,
        "non_commercial" => LicenceClass::NonCommercial,
        "no_derivatives" => LicenceClass::NoDerivatives,
        "restricted" => LicenceClass::Restricted,
        _ => LicenceClass::Unknown,
    }
}

fn access_db(value: DatasetAccess) -> &'static str {
    match value {
        DatasetAccess::Api => "api",
        DatasetAccess::File => "file",
        DatasetAccess::Page => "page",
        DatasetAccess::ImportOnly => "import_only",
        DatasetAccess::Paid => "paid",
    }
}

fn access_from_db(value: &str) -> DatasetAccess {
    match value {
        "api" => DatasetAccess::Api,
        "file" => DatasetAccess::File,
        "page" => DatasetAccess::Page,
        "paid" => DatasetAccess::Paid,
        _ => DatasetAccess::ImportOnly,
    }
}

fn level_db(value: CoverageLevel) -> &'static str {
    match value {
        CoverageLevel::L0 => "L1",
        CoverageLevel::L1 => "L1",
        CoverageLevel::L2 => "L2",
        CoverageLevel::L3 => "L3",
    }
}

fn level_from_db(value: &str) -> CoverageLevel {
    match value {
        "L3" => CoverageLevel::L3,
        "L2" => CoverageLevel::L2,
        _ => CoverageLevel::L1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(id: &str, now: &str) -> CatalogueDataset {
        CatalogueDataset {
            dataset_id: format!("test:{id}"),
            source_id: "test".into(),
            native_id: id.into(),
            publisher_id: Some("gastat".into()),
            publisher_name_en: Some("GASTAT".into()),
            publisher_name_ar: None,
            title_en: Some(format!("Dataset {id}")),
            title_ar: None,
            description_en: None,
            description_ar: None,
            categories: vec!["Statistics".into()],
            tags: vec!["Saudi".into()],
            frequency: "Annual".into(),
            time_coverage: Some("2024".into()),
            updated_at: Some(now.into()),
            resources: vec![],
            licence: Some("CC BY-NC-ND".into()),
            licence_class: classify_licence(Some("CC BY-NC-ND")),
            access: DatasetAccess::File,
            level: CoverageLevel::L1,
            first_seen_at: now.into(),
            last_seen_at: now.into(),
            removed_at: None,
        }
    }

    #[test]
    fn rows_are_retired_not_deleted_and_snapshots_remain() {
        let database = Database::open_reference_in_memory().unwrap();
        database.with_connection(|connection| connection.execute(
            "INSERT INTO opendata_snapshots(sha256,connector_id,url,status,content_type,byte_len,payload,retrieved_at,origin)
             VALUES('snapshot','test','https://example.gov.sa/catalogue',200,'application/json',2,x'7B7D',1,'network')",
            [],
        )).unwrap();
        begin_sync(&database, "test", "2026-10-05").unwrap();
        persist_page(
            &database,
            "test",
            "0",
            "snapshot",
            "2026-10-05",
            &[record("one", "2026-10-05"), record("two", "2026-10-05")],
        )
        .unwrap();
        complete_sync(
            &database,
            "test",
            &BTreeSet::from(["test:one".into(), "test:two".into()]),
            "2026-10-05",
        )
        .unwrap();
        complete_sync(
            &database,
            "test",
            &BTreeSet::from(["test:one".into()]),
            "2026-10-12",
        )
        .unwrap();
        assert_eq!(
            get(&database, "test:two")
                .unwrap()
                .unwrap()
                .removed_at
                .as_deref(),
            Some("2026-10-12")
        );
        assert!(
            database
                .with_connection(|connection| connection.execute(
                    "DELETE FROM dataset_catalogue WHERE dataset_id='test:two'",
                    []
                ))
                .is_err()
        );
        assert_eq!(
            classify_licence(Some("CC BY-NC-ND")),
            LicenceClass::NonCommercial
        );
    }
}
