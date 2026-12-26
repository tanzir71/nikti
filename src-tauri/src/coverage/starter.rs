//! Portable, checksummed public-reference records, not a developer database.
use crate::index::database::Database;
use rusqlite::{OptionalExtension, params, types::Value as SqlValue};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    io::{Cursor, Read},
    path::Path,
};
const TABLES: &[&str] = &[
    "sources",
    "catalogue_sources",
    "opendata_snapshots",
    "pack_sources",
    "pack_series",
    "pack_observations",
    "dataset_catalogue",
    "dataset_tables",
    "dataset_rows",
];
#[derive(Debug, Serialize, Deserialize)]
pub struct StarterManifest {
    pub version: String,
    pub captured_at: String,
    pub datasets: Vec<String>,
    pub sectors: Vec<String>,
    pub licences: BTreeMap<String, String>,
    pub files: BTreeMap<String, String>,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct StarterTable {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<StarterCell>>,
}
#[derive(Debug, Serialize, Deserialize)]
pub enum StarterCell {
    Null,
    Integer(i64),
    Real(f64),
    Text(String),
    Blob(Vec<u8>),
}
impl StarterCell {
    fn sql(&self) -> SqlValue {
        match self {
            Self::Null => SqlValue::Null,
            Self::Integer(v) => SqlValue::Integer(*v),
            Self::Real(v) => SqlValue::Real(*v),
            Self::Text(v) => SqlValue::Text(v.clone()),
            Self::Blob(v) => SqlValue::Blob(v.clone()),
        }
    }
}
pub fn export_tables(db: &Database) -> Result<BTreeMap<String, Vec<u8>>, String> {
    db.with_connection(|c| {
        let mut out = BTreeMap::new();
        for table in TABLES {
            let filter = if matches!(*table, "sources" | "catalogue_sources") {
                " WHERE id IN (SELECT source_id FROM dataset_catalogue)"
            } else {
                ""
            };
            let mut stmt = c.prepare(&format!("SELECT * FROM {table}{filter}"))?;
            let columns = stmt
                .column_names()
                .into_iter()
                .map(str::to_owned)
                .collect::<Vec<_>>();
            let n = columns.len();
            let rows = stmt
                .query_map([], |r| {
                    (0..n)
                        .map(|i| {
                            Ok(match r.get_ref(i)? {
                                rusqlite::types::ValueRef::Null => StarterCell::Null,
                                rusqlite::types::ValueRef::Integer(v) => StarterCell::Integer(v),
                                rusqlite::types::ValueRef::Real(v) => StarterCell::Real(v),
                                rusqlite::types::ValueRef::Text(v) => {
                                    StarterCell::Text(String::from_utf8_lossy(v).into())
                                }
                                rusqlite::types::ValueRef::Blob(v) => StarterCell::Blob(v.into()),
                            })
                        })
                        .collect::<Result<Vec<_>, rusqlite::Error>>()
                })?
                .collect::<Result<Vec<_>, _>>()?;
            let bytes = serde_json::to_vec(&StarterTable { columns, rows })
                .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
            out.insert(format!("{table}.json"), bytes);
        }
        Ok(out)
    })
    .map_err(|e| e.to_string())
}
pub fn install(db: &Database, bytes: &[u8]) -> Result<usize, String> {
    if bytes.len() > 50 * 1024 * 1024 {
        return Err("Starter ZIP exceeds 50 MB".into());
    }
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
    fn entry(zip: &mut zip::ZipArchive<Cursor<&[u8]>>, name: &str) -> Result<Vec<u8>, String> {
        let file = zip.by_name(name).map_err(|e| e.to_string())?;
        if file.size() > 150 * 1024 * 1024 {
            return Err("Starter entry exceeds its size limit".into());
        }
        let mut bytes = Vec::new();
        file.take(150 * 1024 * 1024 + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        Ok(bytes)
    }
    let manifest_bytes = entry(&mut zip, "manifest.json")?;
    let manifest: StarterManifest =
        serde_json::from_slice(&manifest_bytes).map_err(|e| e.to_string())?;
    let datasets = manifest
        .datasets
        .iter()
        .collect::<std::collections::BTreeSet<_>>();
    let sectors = manifest
        .sectors
        .iter()
        .collect::<std::collections::BTreeSet<_>>();
    if !(20..=30).contains(&datasets.len())
        || datasets.len() != manifest.datasets.len()
        || sectors.len() < 10
        || manifest.datasets.iter().any(|id| {
            manifest
                .licences
                .get(id)
                .is_none_or(|notice| notice.trim().is_empty())
        })
    {
        return Err(
            "Starter pack lacks the required real dataset coverage and licence evidence".into(),
        );
    }
    let mut records = BTreeMap::new();
    let mut total = 0;
    if zip.len() != manifest.files.len() + 1 {
        return Err("Starter archive has unexpected or duplicate entries".into());
    }
    for (name, digest) in &manifest.files {
        let bytes = entry(&mut zip, name)?;
        total += bytes.len();
        if total > 200 * 1024 * 1024 {
            return Err("Starter expansion exceeds 200 MB".into());
        }
        if *digest != hex::encode(Sha256::digest(&bytes)) {
            return Err(format!("Starter checksum mismatch: {name}"));
        }
        if let Some(table) = TABLES.iter().find(|table| name == &format!("{table}.json")) {
            records.insert(
                *table,
                serde_json::from_slice::<StarterTable>(&bytes).map_err(|e| e.to_string())?,
            );
        }
    }
    if records.len() != TABLES.len() {
        return Err("Starter archive is missing required public data tables".into());
    }
    let count=db.with_connection(|c|{
  let tx=c.unchecked_transaction()?;
  let digest=hex::encode(Sha256::digest(&manifest_bytes));
  if let Some(existing)=tx.query_row("SELECT manifest_sha256 FROM bundled_data_imports WHERE version=?1",[&manifest.version],|r|r.get::<_,String>(0)).optional()?{
   if existing!=digest{return Err(rusqlite::Error::InvalidParameterName("Starter version was reused with different content".into()));}return Ok(0);
  }
  let existing_tables=tx.prepare("SELECT table_id,dataset_id FROM dataset_tables t WHERE n_rows>0 AND EXISTS(SELECT 1 FROM dataset_rows r WHERE r.table_id=t.table_id AND r.row_number>0)")?.query_map([],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?)))?.collect::<Result<Vec<_>,_>>()?;
  for table in TABLES{let data=&records[table];
   let mut columns=tx.prepare(&format!("SELECT name FROM pragma_table_info('{table}')"))?.query_map([],|r|r.get::<_,String>(0))?.collect::<Result<Vec<_>,_>>()?;
   // Exported columns are data, never executable SQL; require exact schema membership.
   if data.columns.is_empty()||data.columns.iter().collect::<std::collections::BTreeSet<_>>().len()!=data.columns.len()||data.columns.iter().any(|col|!columns.contains(col))||columns.iter().any(|col|!data.columns.contains(col)){return Err(rusqlite::Error::InvalidParameterName(format!("Invalid starter columns for {table}")));}columns=data.columns.clone();
   let placeholders=(1..=columns.len()).map(|i|format!("?{i}")).collect::<Vec<_>>().join(",");
   let sql=format!("INSERT OR IGNORE INTO {table}({}) VALUES({placeholders})",columns.join(","));
   for row in &data.rows {if row.len()!=columns.len(){return Err(rusqlite::Error::InvalidParameterName("Malformed starter row".into()));}
    let mut values=row.iter().map(StarterCell::sql).collect::<Vec<_>>();
    if *table=="pack_observations"{let sid=columns.iter().position(|c|c=="series_id").unwrap();let period=columns.iter().position(|c|c=="period").unwrap();if tx.query_row("SELECT 1 FROM pack_current WHERE series_id=?1 AND period=?2",params![&values[sid],&values[period]],|_|Ok(())).optional()?.is_some(){continue;}}
    if *table=="dataset_tables"{let i=columns.iter().position(|c|c=="dataset_id").unwrap();if existing_tables.iter().any(|(_,id)|values[i]==SqlValue::Text(id.clone())){continue;}}
    if *table=="dataset_rows"{let i=columns.iter().position(|c|c=="table_id").unwrap();if existing_tables.iter().any(|(table_id,_)|values[i]==SqlValue::Text(table_id.clone()))||tx.query_row("SELECT 1 FROM dataset_tables WHERE table_id=?1",params![values[i]],|_|Ok(())).optional()?.is_none(){continue;}}
    if *table=="opendata_snapshots"{let i=columns.iter().position(|c|c=="origin").unwrap();values[i]=SqlValue::Text("bundled_seed".into());
     let sha=columns.iter().position(|c|c=="sha256").unwrap();let payload=columns.iter().position(|c|c=="payload").unwrap();if let (SqlValue::Text(hash),SqlValue::Blob(bytes))=(&values[sha],&values[payload]){if *hash!=hex::encode(Sha256::digest(bytes)){return Err(rusqlite::Error::InvalidParameterName("Starter original payload hash mismatch".into()));}}else{return Err(rusqlite::Error::InvalidParameterName("Starter payload or digest has an invalid type".into()));}
    }
    if *table=="catalogue_sources"||*table=="pack_sources"{for (i,col) in columns.iter().enumerate(){if matches!(col.as_str(),"last_attempt_at"|"last_success_at"){values[i]=SqlValue::Null;}}}
    tx.execute(&sql,rusqlite::params_from_iter(values))?;
   }
  }
  for id in &manifest.datasets {
   let readable=tx.query_row("SELECT EXISTS(SELECT 1 FROM dataset_tables t JOIN dataset_rows r ON r.table_id=t.table_id WHERE t.dataset_id=?1 AND r.row_number>0)",[id],|r|r.get::<_,bool>(0))?;
   if !readable{return Err(rusqlite::Error::InvalidParameterName(format!("Starter dataset {id} has no stored table rows")));}
  }
  tx.execute("INSERT INTO bundled_data_imports(version,manifest_sha256,imported_at) VALUES(?1,?2,?3)",params![manifest.version,digest,chrono::Utc::now().to_rfc3339()])?;
  tx.commit()?;Ok(manifest.datasets.len())
 }).map_err(|e|e.to_string())?;
    // Catalogue FTS triggers operate during import. Vector indexes are optional and
    // can be rebuilt later; the compact browser uses exact metadata and stored rows.
    super::sync::seed_prepared(db)?;
    crate::opendata::packs::readiness::recompute(db)?;
    Ok(count)
}
pub fn install_file(db: &Database, path: &Path) -> Result<usize, String> {
    let bytes =
        std::fs::read(path).map_err(|e| format!("Could not read bundled starter pack: {e}"))?;
    install(db, &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn checked_in_public_starter_works_on_a_clean_offline_device() {
        let bytes = std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/resources/saudi-starter-v2.zip"
        ))
        .unwrap();
        let mut archive = zip::ZipArchive::new(Cursor::new(&bytes)).unwrap();
        let mut manifest = String::new();
        archive
            .by_name("manifest.json")
            .unwrap()
            .read_to_string(&mut manifest)
            .unwrap();
        let manifest: StarterManifest = serde_json::from_str(&manifest).unwrap();
        assert_eq!(manifest.datasets.len(), 22);
        assert_eq!(manifest.sectors.len(), 11);
        let db = Database::open_reference_in_memory().unwrap();
        crate::opendata::set_offline(&db, true).unwrap();
        assert_eq!(install(&db, &bytes).unwrap(), 22);
        assert_eq!(install(&db, &bytes).unwrap(), 0);
        super::super::government::seed(&db).unwrap();
        let typed=super::super::items::page(&db,&super::super::items::SourceBrowseOptions {local_only:true,limit:Some(100),..Default::default()}).unwrap();
        assert_eq!(typed.total,22);
        assert!(typed.items.iter().all(|item|matches!(item,super::super::items::SourceItem::Dataset {local:true,..})));
        let local = super::super::browser::page(
            &db,
            &super::super::browser::CatalogueBrowseOptions {
                local_only: true,
                ..Default::default()
            },
        )
        .unwrap();
        for id in &manifest.datasets {
            assert!(
                local.local_dataset_ids.contains(id),
                "Missing local dataset {id}"
            );
            let answer = super::super::fetch::answer(&db, id).unwrap();
            assert!(!answer.imported, "Public bundle is not a private import");
            assert!(!answer.tables.is_empty(), "Empty preview {id}");
            for table in &answer.tables {
                let rows = super::super::browser::rows(&db, id, &table.table_id, 0, 2).unwrap();
                assert!(!rows.rows.is_empty(), "Empty sheet {}", table.table_id);
                assert_eq!(rows.origins.len(), rows.rows.len());
                assert!(
                    rows.origins
                        .iter()
                        .all(|row| row.snapshot_sha256.len() == 64 && !row.locator.is_empty())
                );
                if rows.total > 2 {
                    assert!(
                        !super::super::browser::rows(&db, id, &table.table_id, 2, 2)
                            .unwrap()
                            .rows
                            .is_empty()
                    );
                }
            }
        }
        db.with_connection(|c|{
            for table in ["pack_sources","catalogue_sources"] {assert_eq!(c.query_row(&format!("SELECT COUNT(*) FROM {table} WHERE last_attempt_at IS NOT NULL"),[],|r|r.get::<_,i64>(0))?,0);}
            assert_eq!(c.query_row("SELECT COUNT(*) FROM fetch_log",[],|r|r.get::<_,i64>(0))?,0);
            assert!(c.query_row("SELECT COUNT(*) FROM pack_current WHERE series_id LIKE 'datasaudi:gastat_inflation:%'",[],|r|r.get::<_,i64>(0))?>0,"CPI observations must be usable by the question pipeline");
            assert!(c.query_row("SELECT COUNT(*) FROM pack_series WHERE unit='SAR'",[],|r|r.get::<_,i64>(0))?>0,"Published money units must survive preparation");
            Ok(())
        }).unwrap();
        eprintln!(
            "Verified {} real starter datasets, {} sectors; offline previews, pagination, provenance and zero network attempts",
            manifest.datasets.len(),
            manifest.sectors.len()
        );
    }

    // Synthetic records exercise the transport only; never ship this archive.
    fn fixture(version: &str, corrupt: bool) -> Vec<u8> {
        let staging = Database::open_reference_in_memory().unwrap();
        let mut ids = Vec::new();
        for index in 0..20 {
            let cube = format!("test_fixture_{index}");
            let metadata=serde_json::to_vec(&serde_json::json!({"cubes":[{"name":cube,"annotations":{"table_en":"TEST FIXTURE","source_name":"GASTAT"},"measures":[{"name":"Value"}],"dimensions":[{"name":"Year","type":"time","hierarchies":[{"name":"Year","levels":[{"name":"Year"}]}]}]}]})).unwrap();
            let dataset =
                super::super::connectors::datasaudi_catalogue::parse(&metadata, "2025-01-01")
                    .unwrap()
                    .remove(0);
            let payload =
                format!(r#"{{"data":[{{"Year":"2024","Value":"1.2300","Fixture":"{index}"}}]}}"#)
                    .into_bytes();
            let hash = hex::encode(Sha256::digest(&payload));
            staging.with_connection(|c|{
                c.execute("INSERT OR IGNORE INTO catalogue_sources(id,status) VALUES('datasaudi','ready')",[])?;
                c.execute("INSERT INTO opendata_snapshots(sha256,connector_id,url,status,content_type,byte_len,payload,retrieved_at,origin) VALUES(?1,'datasaudi','https://api.datasaudi.sa/test-fixture',200,'application/json',?2,?3,1,'network')",params![hash,payload.len() as i64,payload])?;Ok(())
            }).unwrap();
            super::super::catalogue::persist_page(
                &staging,
                "datasaudi",
                &cube,
                &hash,
                "2025-01-01",
                std::slice::from_ref(&dataset),
            )
            .unwrap();
            super::super::profile::profile_and_store(
                &staging,
                &dataset,
                &cube,
                &hash,
                super::super::readers::read("json", &payload).unwrap(),
                "2025-01-01",
            )
            .unwrap();
            ids.push(dataset.dataset_id);
        }
        let mut files = export_tables(&staging).unwrap();
        let manifest = StarterManifest {
            version: version.into(),
            captured_at: "2025-01-01".into(),
            licences: ids
                .iter()
                .map(|id| {
                    (
                        id.clone(),
                        "TEST ONLY fixture; not redistributable real data".into(),
                    )
                })
                .collect(),
            datasets: ids,
            sectors: (0..10).map(|i| format!("fixture-sector-{i}")).collect(),
            files: files
                .iter()
                .map(|(name, bytes)| (name.clone(), hex::encode(Sha256::digest(bytes))))
                .collect(),
        };
        if corrupt {
            files.get_mut("dataset_rows.json").unwrap().push(b' ');
        }
        files.insert(
            "manifest.json".into(),
            serde_json::to_vec(&manifest).unwrap(),
        );
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut cursor);
            for (name, bytes) in files {
                writer
                    .start_file(
                        name,
                        zip::write::SimpleFileOptions::default()
                            .compression_method(zip::CompressionMethod::Deflated),
                    )
                    .unwrap();
                writer.write_all(&bytes).unwrap();
            }
            writer.finish().unwrap();
        }
        cursor.into_inner()
    }
    #[test]
    fn transactional_seed_is_offline_exact_idempotent_and_has_no_device_attempt() {
        let bytes = fixture("fixture-v1", false);
        let db = Database::open_reference_in_memory().unwrap();
        assert_eq!(install(&db, &bytes).unwrap(), 20);
        assert_eq!(install(&db, &bytes).unwrap(), 0);
        let page = super::super::browser::page(
            &db,
            &super::super::browser::CatalogueBrowseOptions {
                local_only: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(page.total, 20);
        db.with_connection(|c| {
            assert_eq!(
                c.query_row("SELECT COUNT(*) FROM bundled_data_imports", [], |r| r
                    .get::<_, i64>(0))?,
                1
            );
            assert_eq!(
                c.query_row(
                    "SELECT COUNT(*) FROM pack_sources WHERE last_attempt_at IS NOT NULL",
                    [],
                    |r| r.get::<_, i64>(0)
                )?,
                0
            );
            let row: String = c.query_row(
                "SELECT cells_json FROM dataset_rows WHERE row_number=1 LIMIT 1",
                [],
                |r| r.get(0),
            )?;
            assert!(row.contains("1.2300"));
            Ok(())
        })
        .unwrap();
    }
    #[test]
    fn checksum_failure_leaves_no_partial_import_then_retry_succeeds() {
        let db = Database::open_reference_in_memory().unwrap();
        assert!(
            install(&db, &fixture("fixture-v1", true))
                .unwrap_err()
                .contains("checksum")
        );
        db.with_connection(|c| {
            assert_eq!(
                c.query_row("SELECT COUNT(*) FROM dataset_tables", [], |r| r
                    .get::<_, i64>(0))?,
                0
            );
            assert_eq!(
                c.query_row("SELECT COUNT(*) FROM bundled_data_imports", [], |r| r
                    .get::<_, i64>(0))?,
                0
            );
            Ok(())
        })
        .unwrap();
        assert_eq!(install(&db, &fixture("fixture-v1", false)).unwrap(), 20);
    }
    #[test]
    fn an_empty_existing_table_does_not_block_missing_public_data() {
        let bytes = fixture("fixture-v1", false);
        let db = Database::open_reference_in_memory().unwrap();
        let mut archive = zip::ZipArchive::new(Cursor::new(&bytes)).unwrap();
        let mut metadata = String::new();
        archive
            .by_name("dataset_catalogue.json")
            .unwrap()
            .read_to_string(&mut metadata)
            .unwrap();
        let metadata: StarterTable = serde_json::from_str(&metadata).unwrap();
        let id = metadata
            .columns
            .iter()
            .position(|column| column == "dataset_id")
            .unwrap();
        let row = metadata
            .rows
            .iter()
            .find(|row| row[id].sql() == SqlValue::Text("datasaudi:test_fixture_0".into()))
            .unwrap();
        db.with_connection(|c|{
            c.execute("INSERT OR IGNORE INTO catalogue_sources(id,status) VALUES('datasaudi','idle')",[])?;
            let placeholders=(0..metadata.columns.len()).map(|_|"?").collect::<Vec<_>>().join(",");
            c.execute(&format!("INSERT INTO dataset_catalogue({}) VALUES({placeholders})",metadata.columns.join(",")),rusqlite::params_from_iter(row.iter().map(StarterCell::sql)))?;
            c.execute("INSERT INTO opendata_snapshots(sha256,connector_id,url,content_type,byte_len,payload,retrieved_at,origin) VALUES('empty-fixture','datasaudi','user-import://empty','text/csv',2,x'7b7d',1,'user_import')",[])?;
            c.execute("INSERT INTO dataset_tables(table_id,dataset_id,resource_id,sheet,shape,snapshot_sha256,n_rows,n_cols,header_json,profile_json,created_at) VALUES('private-empty','datasaudi:test_fixture_0','private-file','Empty','unstructured','empty-fixture',0,0,'[]','{}','2026-01-01')",[])?;
            Ok(())
        }).unwrap();
        assert_eq!(install(&db, &bytes).unwrap(), 20);
        let local = super::super::browser::page(
            &db,
            &super::super::browser::CatalogueBrowseOptions {
                local_only: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(local.total, 20);
        assert!(
            super::super::fetch::answer(&db, "datasaudi:test_fixture_0")
                .unwrap()
                .tables
                .iter()
                .all(|table| table.n_rows > 0)
        );
    }
    #[test]
    fn upgrade_does_not_replace_a_newer_or_private_observation() {
        let db = Database::open_reference_in_memory().unwrap();
        install(&db, &fixture("fixture-v1", false)).unwrap();
        let (series,period)=db.with_connection(|c|{
            let row=c.query_row("SELECT series_id,period FROM pack_current LIMIT 1",[],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?)))?;
            c.execute("INSERT INTO opendata_snapshots(sha256,connector_id,url,content_type,byte_len,payload,retrieved_at,origin) VALUES('private-fixture','datasaudi','user-import://private','application/json',2,x'7b7d',999,'user_import')",[])?;
            c.execute("INSERT INTO pack_observations(series_id,period,value,snapshot_sha256,locator,first_seen_at) VALUES(?1,?2,'99.0000','private-fixture','row:1',9999999999)",params![row.0,row.1])?;Ok(row)
        }).unwrap();
        let private_table=db.with_connection(|c|{
            let table:String=c.query_row("SELECT table_id FROM dataset_tables LIMIT 1",[],|r|r.get(0))?;
            c.execute("INSERT INTO dataset_rows(table_id,row_number,cells_json) VALUES(?1,2,'[\"PRIVATE exact 99.0000\"]')",[&table])?;Ok(table)
        }).unwrap();
        install(&db, &fixture("fixture-v2", false)).unwrap();
        let value = db
            .with_connection(|c| {
                c.query_row(
                    "SELECT value FROM pack_current WHERE series_id=?1 AND period=?2",
                    params![series, period],
                    |r| r.get::<_, String>(0),
                )
            })
            .unwrap();
        assert_eq!(value, "99.0000");
        db.with_connection(|c| {
            assert_eq!(
                c.query_row(
                    "SELECT COUNT(*) FROM dataset_rows WHERE table_id=?1 AND row_number>0",
                    [private_table],
                    |r| r.get::<_, i64>(0)
                )?,
                2
            );
            Ok(())
        })
        .unwrap();
    }
}
