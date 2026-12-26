use chrono::{Duration, Utc};
use rusqlite::params;

use crate::{coverage::PromotionCandidate, index::database::Database};

pub fn record_fetch(database: &Database, dataset_id: &str) -> Result<(), String> {
    let now = Utc::now();
    let window = (now - Duration::days(30)).to_rfc3339();
    database
        .with_connection(|connection| {
            connection.execute(
                "INSERT INTO promotion_queue(dataset_id,reason,uses,first_used_at,last_used_at,note)
                 VALUES(?1,'frequent_fetch',1,?2,?2,NULL)
                 ON CONFLICT(dataset_id) DO UPDATE SET
                   reason='frequent_fetch',
                   uses=CASE WHEN promotion_queue.last_used_at < ?3 THEN 1 ELSE promotion_queue.uses+1 END,
                   first_used_at=CASE WHEN promotion_queue.last_used_at < ?3 THEN ?2 ELSE promotion_queue.first_used_at END,
                   last_used_at=?2",
                params![dataset_id, now.to_rfc3339(), window],
            )?;
            Ok(())
        })
        .map_err(|error| error.to_string())
}

pub fn suggest(database: &Database, dataset_id: &str, note: Option<&str>) -> Result<(), String> {
    let now = Utc::now().to_rfc3339();
    database
        .with_connection(|connection| {
            connection.execute(
                "INSERT INTO promotion_queue(dataset_id,reason,uses,first_used_at,last_used_at,note)
                 VALUES(?1,'suggested',3,?2,?2,?3)
                 ON CONFLICT(dataset_id) DO UPDATE SET
                   reason='suggested',uses=MAX(promotion_queue.uses,3),last_used_at=?2,note=?3",
                params![dataset_id, now, note],
            )?;
            Ok(())
        })
        .map_err(|error| error.to_string())
}

pub fn list(database: &Database) -> Result<Vec<PromotionCandidate>, String> {
    database
        .with_connection(|connection| {
            let mut statement = connection.prepare(
                "SELECT dataset_id,reason,uses,first_used_at,last_used_at,note
                 FROM promotion_queue ORDER BY uses DESC,last_used_at DESC",
            )?;
            statement
                .query_map([], |row| {
                    let reason: String = row.get(1)?;
                    let uses = row.get::<_, i64>(2)? as u32;
                    Ok(PromotionCandidate {
                        dataset_id: row.get(0)?,
                        eligible: uses >= 3 || reason == "suggested",
                        reason,
                        uses,
                        first_used_at: row.get(3)?,
                        last_used_at: row.get(4)?,
                        note: row.get(5)?,
                    })
                })?
                .collect()
        })
        .map_err(|error| error.to_string())
}

pub fn export_json(database: &Database) -> Result<String, String> {
    serde_json::to_string_pretty(&list(database)?).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coverage::{
        CatalogueDataset, CoverageLevel, DatasetAccess, LicenceClass, catalogue,
    };

    #[test]
    fn third_fetch_or_one_suggestion_enters_the_queue() {
        let database = Database::open_reference_in_memory().unwrap();
        database.with_connection(|connection| connection.execute(
            "INSERT INTO opendata_snapshots(sha256,connector_id,url,status,content_type,byte_len,payload,retrieved_at,origin)
             VALUES('cat','odp','user-import://cat',NULL,'application/json',2,x'7B7D',1,'user_import')", [],
        )).unwrap();
        let dataset = CatalogueDataset {
            dataset_id: "odp:a".into(),
            source_id: "odp".into(),
            native_id: "a".into(),
            publisher_id: None,
            publisher_name_en: None,
            publisher_name_ar: None,
            title_en: Some("A".into()),
            title_ar: None,
            description_en: None,
            description_ar: None,
            categories: Vec::new(),
            tags: Vec::new(),
            frequency: "unknown".into(),
            time_coverage: None,
            updated_at: None,
            resources: Vec::new(),
            licence: None,
            licence_class: LicenceClass::Unknown,
            access: DatasetAccess::ImportOnly,
            level: CoverageLevel::L1,
            first_seen_at: "2026-10-05".into(),
            last_seen_at: "2026-10-05".into(),
            removed_at: None,
        };
        catalogue::begin_sync(&database, "odp", "2026-10-05").unwrap();
        catalogue::persist_page(&database, "odp", "cat", "cat", "2026-10-05", &[dataset]).unwrap();
        record_fetch(&database, "odp:a").unwrap();
        record_fetch(&database, "odp:a").unwrap();
        assert!(!list(&database).unwrap()[0].eligible);
        record_fetch(&database, "odp:a").unwrap();
        assert!(list(&database).unwrap()[0].eligible);
        suggest(&database, "odp:a", Some("analyst request")).unwrap();
        assert_eq!(list(&database).unwrap()[0].reason, "suggested");
        let exported: serde_json::Value =
            serde_json::from_str(&export_json(&database).unwrap()).unwrap();
        assert_eq!(exported[0]["datasetId"], "odp:a");
    }
}
