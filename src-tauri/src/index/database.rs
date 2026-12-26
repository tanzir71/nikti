use std::{
    path::{Path, PathBuf},
    sync::{
        Mutex, Once,
        atomic::{AtomicU8, Ordering},
    },
};

use rusqlite::{
    Connection, OpenFlags, OptionalExtension,
    ffi::{sqlite3, sqlite3_api_routines, sqlite3_auto_extension},
};
use sqlite_vec::sqlite3_vec_init;
use thiserror::Error;

use super::{
    embedding::DeterministicLocalEmbedder,
    ingest::{Embedder, f32_blob},
};
use crate::contracts::WorkspaceId;

static REGISTER_SQLITE_VEC: Once = Once::new();
#[path = "schema.rs"]
pub(crate) mod schema;

#[cfg(test)]
#[path = "integrity_tests.rs"]
mod integrity_tests;

#[derive(Debug, Error)]
pub enum DatabaseError {
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("filesystem error: {0}")]
    Io(#[from] std::io::Error),
    #[error("document paths must be relative to the application data directory")]
    AbsoluteDocumentPath,
    #[error("local search embedding failed: {0}")]
    Embedding(String),
    #[error("sample workspace fixture failed: {0}")]
    SampleFixture(String),
}

pub struct Database {
    primary_connection: Mutex<Connection>,
    sample_connection: Mutex<Option<Connection>>,
    sample_path: Option<PathBuf>,
    active_workspace: AtomicU8,
}

impl Database {
    pub fn open_reference(path: &Path) -> Result<Self, DatabaseError> {
        register_sqlite_vec();
        let connection = Connection::open(path)?;
        schema::reference_version(&connection)?;
        Self::configure(&connection)?;
        Self::migrate_reference(&connection)?;
        Ok(Self {
            primary_connection: Mutex::new(connection),
            sample_connection: Mutex::new(None),
            sample_path: None,
            active_workspace: AtomicU8::new(0),
        })
    }

    pub fn open_reference_in_memory() -> Result<Self, DatabaseError> {
        register_sqlite_vec();
        let connection = Connection::open_in_memory()?;
        Self::configure(&connection)?;
        Self::migrate_reference(&connection)?;
        Ok(Self {
            primary_connection: Mutex::new(connection),
            sample_connection: Mutex::new(None),
            sample_path: None,
            active_workspace: AtomicU8::new(0),
        })
    }

    fn migrate_reference(connection: &Connection) -> rusqlite::Result<()> {
        let transaction = connection.unchecked_transaction()?;
        let version=schema::reference_version(&transaction)?;
        if version == 0 {
            transaction.execute_batch(include_str!("../../migrations/0001_reference.sql"))?;
        }
        if version < 2 {
            transaction.execute_batch(include_str!("../../migrations/0002_reference.sql"))?;
        }
        if version < 3 {
            transaction.execute_batch(include_str!("../../migrations/0003_reference.sql"))?;
        }
        if version < 4 {
            transaction.execute_batch(include_str!("../../migrations/0004_reference.sql"))?;
        }
        if version < 5 {
            transaction.execute_batch(include_str!("../../migrations/0005_reference.sql"))?;
        }
        if version < 6 {
            transaction.execute_batch(include_str!("../../migrations/0006_reference.sql"))?;
        }
        if version < 7 {
            transaction.execute_batch(include_str!("../../migrations/0007_reference.sql"))?;
            transaction.pragma_update(None, "user_version", schema::REFERENCE_VERSION)?;
        }
        crate::models::registry::seed(&transaction)?;
        crate::sources::registry::seed(&transaction)?;
        crate::coverage::register::seed_reachability(&transaction)?;
        crate::egress::seed(&transaction)?;
        schema::reference_version(&transaction)?;
        Self::commit_schema(transaction)
    }

    pub fn attach_reference(&self, path: &Path) -> Result<(), DatabaseError> {
        self.with_connection(|connection| {
            connection
                .execute(
                    "ATTACH DATABASE ?1 AS reference",
                    [path.to_string_lossy().as_ref()],
                )
                .map(|_| ())
        })
    }

    pub fn open(path: &Path) -> Result<Self, DatabaseError> {
        Self::open_with_optional_sample(path, None)
    }

    pub fn open_with_sample(path: &Path, sample_path: &Path) -> Result<Self, DatabaseError> {
        Self::open_with_optional_sample(path, Some(sample_path.to_path_buf()))
    }

    fn open_with_optional_sample(
        path: &Path,
        sample_path: Option<PathBuf>,
    ) -> Result<Self, DatabaseError> {
        register_sqlite_vec();
        let connection = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_WRITE
                | OpenFlags::SQLITE_OPEN_CREATE
                | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        schema::migration_version(&connection)?;
        Self::configure(&connection)?;
        Self::migrate(&connection)?;
        Ok(Self {
            primary_connection: Mutex::new(connection),
            sample_connection: Mutex::new(None),
            sample_path,
            active_workspace: AtomicU8::new(0),
        })
    }

    pub fn open_in_memory() -> Result<Self, DatabaseError> {
        register_sqlite_vec();
        let connection = Connection::open_in_memory()?;
        Self::configure(&connection)?;
        Self::migrate(&connection)?;
        Ok(Self {
            primary_connection: Mutex::new(connection),
            sample_connection: Mutex::new(None),
            sample_path: None,
            active_workspace: AtomicU8::new(0),
        })
    }

    pub fn with_connection<T>(
        &self,
        operation: impl FnOnce(&mut Connection) -> Result<T, rusqlite::Error>,
    ) -> Result<T, DatabaseError> {
        match self.active_workspace() {
            WorkspaceId::Primary => {
                let mut connection = self
                    .primary_connection
                    .lock()
                    .expect("database mutex poisoned");
                Ok(operation(&mut connection)?)
            }
            WorkspaceId::Sample => {
                self.ensure_sample_connection()?;
                let mut sample = self
                    .sample_connection
                    .lock()
                    .expect("sample database mutex poisoned");
                let connection = sample
                    .as_mut()
                    .ok_or_else(|| std::io::Error::other("sample workspace did not open"))?;
                Ok(operation(connection)?)
            }
        }
    }

    pub fn active_workspace(&self) -> WorkspaceId {
        if self.active_workspace.load(Ordering::Acquire) == 1 {
            WorkspaceId::Sample
        } else {
            WorkspaceId::Primary
        }
    }

    pub fn sample_available(&self) -> bool {
        self.sample_path.is_some()
    }

    pub fn switch_workspace(&self, workspace: WorkspaceId) -> Result<(), DatabaseError> {
        if workspace == self.active_workspace() {
            return Ok(());
        }
        if workspace == WorkspaceId::Primary {
            // Returning to the user's data must not depend on a sample DB write.
            self.active_workspace.store(0, Ordering::Release);
            // Invalidate cached suggestions when possible, without trapping the user
            // in the sample if the primary database is temporarily read-only.
            let _ = self.bump_epoch_for(WorkspaceId::Primary);
            return Ok(());
        }
        self.ensure_sample_connection()?;
        self.bump_epoch_for(WorkspaceId::Sample)?;
        self.active_workspace.store(1, Ordering::Release);
        Ok(())
    }

    /// Paths stored by the sample database remain relative to the application
    /// data directory while being physically isolated under `sample/`.
    pub fn workspace_relative_path(&self, path: &Path) -> Result<PathBuf, DatabaseError> {
        Self::ensure_relative_path(path)?;
        let scoped = if self.active_workspace() == WorkspaceId::Sample {
            PathBuf::from("sample").join(path)
        } else {
            path.to_path_buf()
        };
        Self::ensure_relative_path(&scoped)?;
        Ok(scoped)
    }

    pub fn reset_sample_workspace(&self) -> Result<(), DatabaseError> {
        let sample_path = self
            .sample_path
            .as_ref()
            .ok_or_else(|| std::io::Error::other("sample workspace is unavailable"))?;
        self.active_workspace.store(0, Ordering::Release);
        let old_connection = self
            .sample_connection
            .lock()
            .expect("sample database mutex poisoned")
            .take();
        drop(old_connection);

        let sample_root = sample_path
            .parent()
            .ok_or_else(|| std::io::Error::other("sample workspace path has no parent"))?;
        if sample_root.exists() {
            let archive = sample_root.join("archive").join(format!(
                "{}-{}",
                chrono::Utc::now().format("%Y%m%dT%H%M%SZ"),
                uuid::Uuid::new_v4().simple()
            ));
            std::fs::create_dir_all(&archive)?;
            for entry in std::fs::read_dir(sample_root)? {
                let entry = entry?;
                if entry.file_name() == "archive" {
                    continue;
                }
                std::fs::rename(entry.path(), archive.join(entry.file_name()))?;
            }
        }
        self.ensure_sample_connection()?;
        self.active_workspace.store(1, Ordering::Release);
        self.bump_epoch_for(WorkspaceId::Sample)?;
        Ok(())
    }

    fn ensure_sample_connection(&self) -> Result<(), DatabaseError> {
        let mut sample = self
            .sample_connection
            .lock()
            .expect("sample database mutex poisoned");
        if sample.is_some() {
            return Ok(());
        }
        let path = self
            .sample_path
            .as_ref()
            .ok_or_else(|| std::io::Error::other("sample workspace is unavailable"))?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        register_sqlite_vec();
        let connection = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_WRITE
                | OpenFlags::SQLITE_OPEN_CREATE
                | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        schema::migration_version(&connection)?;
        Self::configure(&connection)?;
        Self::migrate(&connection)?;
        super::sample::seed(&connection)?;
        let app_data_dir = path.parent().and_then(Path::parent).ok_or_else(|| {
            std::io::Error::other("sample workspace has no application data root")
        })?;
        super::sample::seed_files(&connection, app_data_dir)
            .map_err(DatabaseError::SampleFixture)?;
        *sample = Some(connection);
        Ok(())
    }

    fn bump_epoch_for(&self, workspace: WorkspaceId) -> Result<(), DatabaseError> {
        let bump = |connection: &mut Connection| -> rusqlite::Result<()> {
            connection.execute("UPDATE data_epoch SET value=value+1 WHERE id=1", [])?;
            Ok(())
        };
        match workspace {
            WorkspaceId::Primary => {
                let mut connection = self
                    .primary_connection
                    .lock()
                    .expect("database mutex poisoned");
                Ok(bump(&mut connection)?)
            }
            WorkspaceId::Sample => {
                self.ensure_sample_connection()?;
                let mut sample = self
                    .sample_connection
                    .lock()
                    .expect("sample database mutex poisoned");
                Ok(bump(
                    sample.as_mut().expect("sample connection initialized"),
                )?)
            }
        }
    }

    pub fn ensure_relative_path(path: &Path) -> Result<(), DatabaseError> {
        let portable = path.to_string_lossy().replace('\\', "/");
        let windows_drive = portable
            .as_bytes()
            .get(1)
            .is_some_and(|character| *character == b':');
        if path.is_absolute()
            || portable.starts_with('/')
            || portable.starts_with("//")
            || windows_drive
            || portable.split('/').any(|segment| segment == "..")
        {
            return Err(DatabaseError::AbsoluteDocumentPath);
        }
        Ok(())
    }

    fn configure(connection: &Connection) -> Result<(), rusqlite::Error> {
        connection.pragma_update(None, "foreign_keys", "ON")?;
        connection.pragma_update(None, "journal_mode", "WAL")?;
        connection.pragma_update(None, "synchronous", "NORMAL")?;
        connection.busy_timeout(std::time::Duration::from_secs(5))?;
        Ok(())
    }

    fn migrate(connection: &Connection) -> rusqlite::Result<()> {
        let transaction = connection.unchecked_transaction()?;
        let version = schema::migration_version(&transaction)?;
        if version == 0 {
            transaction.execute_batch(include_str!("../../migrations/0001_portfolio.sql"))?;
        }
        if version < 2 {
            transaction.execute_batch(include_str!("../../migrations/0002_portfolio.sql"))?;
        }
        if version < 3 {
            transaction.execute_batch(include_str!("../../migrations/0003_portfolio.sql"))?;
        }
        if version < 4 {
            transaction.execute_batch(include_str!("../../migrations/0004_portfolio.sql"))?;
        }
        if version < 5 {
            transaction.execute_batch(include_str!("../../migrations/0005_portfolio.sql"))?;
        }
        if version < 6 {
            transaction.execute_batch(include_str!("../../migrations/0006_portfolio.sql"))?;
        }
        if version < 7 {
            transaction.execute_batch(include_str!("../../migrations/0007_portfolio.sql"))?;
            transaction.pragma_update(None, "user_version", schema::CURRENT_VERSION)?;
        }
        crate::models::registry::seed(&transaction)?;
        crate::sources::registry::seed(&transaction)?;
        crate::coverage::register::seed_reachability(&transaction)?;
        crate::runtime::trends::seed_bundled_universe(&transaction)?;
        schema::migration_version(&transaction)?;
        Self::commit_schema(transaction)
    }

    fn commit_schema(transaction: rusqlite::Transaction<'_>) -> rusqlite::Result<()> {
        let invalid_fk = transaction
            .prepare("PRAGMA foreign_key_check")?
            .exists([])?;
        if invalid_fk {
            return Err(rusqlite::Error::InvalidParameterName(
                "migration failed foreign-key validation; original workspace preserved".into(),
            ));
        }
        transaction.commit()
    }

    pub fn apply_requested_reindex(&self, app_data_dir: &Path) -> Result<bool, DatabaseError> {
        let marker = app_data_dir.join("reindex.request");
        if !marker.is_file() {
            return Ok(false);
        }
        let embedder = DeterministicLocalEmbedder;
        let (stored_model, chunks, vector_count) = self.with_connection(|connection| {
            let stored_model = connection
                .query_row(
                    "SELECT value FROM app_metadata WHERE key = 'embedding_model'",
                    [],
                    |row| row.get::<_, String>(0),
                )
                .optional()?;
            let chunks = {
                let mut statement =
                    connection.prepare("SELECT id, text FROM chunks ORDER BY id")?;
                statement
                    .query_map([], |row| {
                        Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
                    })?
                    .collect::<Result<Vec<_>, _>>()?
            };
            let vector_count =
                connection.query_row("SELECT COUNT(*) FROM chunks_vec", [], |row| {
                    row.get::<_, i64>(0)
                })?;
            Ok((stored_model, chunks, vector_count))
        })?;
        let rebuild_vectors = stored_model.as_deref() != Some(embedder.model_id())
            || vector_count != chunks.len() as i64;
        let vectors = if rebuild_vectors {
            chunks
                .iter()
                .map(|(id, text)| {
                    embedder
                        .embed(text)
                        .map(|vector| (*id, vector))
                        .map_err(DatabaseError::Embedding)
                })
                .collect::<Result<Vec<_>, _>>()?
        } else {
            Vec::new()
        };
        self.with_connection(|connection| {
            let transaction = connection.transaction()?;
            // `chunks`, `facts`, and `edges` are the locally retained source-of-truth for
            // offline work. A search rebuild must never discard them: backend snapshots may be
            // temporarily unreachable and local PDF text is not recoverable from the PDF in
            // Rust without invoking the WebView extractor again. FTS5 can rebuild its external
            // content index directly from the canonical chunk rows. Vector replacement is also
            // atomic and only runs when the pinned model changed or a chunk is missing a vector;
            // an unchanged corpus on the current model performs zero embedding calls.
            transaction.execute("INSERT INTO chunks_fts(chunks_fts) VALUES('rebuild')", [])?;
            if rebuild_vectors {
                transaction.execute("DELETE FROM chunks_vec", [])?;
                for (chunk_id, vector) in &vectors {
                    transaction.execute(
                        "INSERT INTO chunks_vec(chunk_id, embedding) VALUES (?1, ?2)",
                        rusqlite::params![chunk_id, f32_blob(vector)],
                    )?;
                }
                transaction.execute(
                    "INSERT INTO app_metadata(key, value) VALUES ('embedding_model', ?1)
                     ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                    [embedder.model_id()],
                )?;
            }
            transaction.execute("DELETE FROM derived_cache", [])?;
            transaction.execute(
                "UPDATE documents
                 SET indexed_at = unixepoch()
                 WHERE EXISTS (
                   SELECT 1 FROM chunks WHERE chunks.document_id = documents.id
                 )",
                [],
            )?;
            transaction.execute(
                "INSERT INTO app_metadata(key, value)
                 VALUES ('last_search_reindex_at', CAST(unixepoch() AS TEXT))
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                [],
            )?;
            transaction.commit()
        })?;
        std::fs::remove_file(marker)?;
        Ok(true)
    }

    pub fn reindex_requested(app_data_dir: &Path) -> bool {
        app_data_dir.join("reindex.request").is_file()
    }

    pub fn apply_requested_reindex_at(
        database_path: &Path,
        app_data_dir: &Path,
    ) -> Result<bool, DatabaseError> {
        let database = Self::open(database_path)?;
        database.apply_requested_reindex(app_data_dir)
    }
}

fn register_sqlite_vec() {
    REGISTER_SQLITE_VEC.call_once(|| unsafe {
        sqlite3_auto_extension(Some(std::mem::transmute::<
            *const (),
            unsafe extern "C" fn(*mut sqlite3, *mut *mut i8, *const sqlite3_api_routines) -> i32,
        >(sqlite3_vec_init as *const ())));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_workspace_is_a_separate_archivable_database() {
        let directory = tempfile::tempdir().unwrap();
        let primary_path = directory.path().join(crate::brand::DATABASE);
        let sample_path = directory.path().join("sample").join(crate::brand::SAMPLE_DATABASE);
        let database = Database::open_with_sample(&primary_path, &sample_path).unwrap();
        database
            .with_connection(|connection| {
                connection.execute(
                    "INSERT INTO entities(id,kind,canonical_name,aliases,external_ids)
                     VALUES('primary-only','company','Primary only','[]','{}')",
                    [],
                )?;
                Ok(())
            })
            .unwrap();

        database.switch_workspace(WorkspaceId::Sample).unwrap();
        assert_eq!(
            std::fs::read_dir(directory.path().join("sample").join("filings"))
                .unwrap()
                .filter_map(Result::ok)
                .filter(|entry| entry.path().extension().is_some_and(|value| value == "pdf"))
                .count(),
            9
        );
        assert!(
            directory
                .path()
                .join("sample")
                .join("portfolio")
                .join(crate::brand::sample_workbook(2))
                .is_file()
        );
        database
            .with_connection(|connection| {
                let primary_rows: i64 = connection.query_row(
                    "SELECT count(*) FROM entities WHERE id='primary-only'",
                    [],
                    |row| row.get(0),
                )?;
                let sample_rows: i64 = connection.query_row(
                    "SELECT count(*) FROM entities WHERE json_extract(external_ids,'$.sample')=1",
                    [],
                    |row| row.get(0),
                )?;
                assert_eq!(primary_rows, 0);
                assert_eq!(sample_rows, 3);
                connection.execute(
                    "INSERT INTO entities(id,kind,canonical_name,aliases,external_ids)
                     VALUES('sample-session-row','company','Session row','[]','{}')",
                    [],
                )?;
                Ok(())
            })
            .unwrap();

        database.switch_workspace(WorkspaceId::Primary).unwrap();
        database
            .with_connection(|connection| {
                let primary_rows: i64 = connection.query_row(
                    "SELECT count(*) FROM entities WHERE id='primary-only'",
                    [],
                    |row| row.get(0),
                )?;
                let leaked_sample_rows: i64 = connection.query_row(
                    "SELECT count(*) FROM entities WHERE id LIKE 'sample-%'",
                    [],
                    |row| row.get(0),
                )?;
                assert_eq!(primary_rows, 1);
                assert_eq!(leaked_sample_rows, 0);
                Ok(())
            })
            .unwrap();

        database.reset_sample_workspace().unwrap();
        database
            .with_connection(|connection| {
                let session_rows: i64 = connection.query_row(
                    "SELECT count(*) FROM entities WHERE id='sample-session-row'",
                    [],
                    |row| row.get(0),
                )?;
                assert_eq!(session_rows, 0);
                Ok(())
            })
            .unwrap();
        let archive_root = directory.path().join("sample").join("archive");
        assert!(archive_root.is_dir());
        assert!(std::fs::read_dir(archive_root).unwrap().next().is_some());
    }

    #[test]
    fn return_to_primary_works_when_sample_is_read_only() {
        let directory = tempfile::tempdir().unwrap();
        let primary_path = directory.path().join(crate::brand::DATABASE);
        let sample_path = directory.path().join("sample").join(crate::brand::SAMPLE_DATABASE);
        let database = Database::open_with_sample(&primary_path, &sample_path).unwrap();
        database.switch_workspace(WorkspaceId::Sample).unwrap();
        database
            .with_connection(|connection| connection.pragma_update(None, "query_only", "ON"))
            .unwrap();

        database.switch_workspace(WorkspaceId::Primary).unwrap();
        assert_eq!(database.active_workspace(), WorkspaceId::Primary);
        database
            .with_connection(|connection| {
                connection.execute("UPDATE data_epoch SET value=value+1 WHERE id=1", [])?;
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn return_to_primary_works_when_epoch_cannot_be_updated() {
        let directory = tempfile::tempdir().unwrap();
        let primary_path = directory.path().join(crate::brand::DATABASE);
        let sample_path = directory.path().join("sample").join(crate::brand::SAMPLE_DATABASE);
        let database = Database::open_with_sample(&primary_path, &sample_path).unwrap();
        database.switch_workspace(WorkspaceId::Sample).unwrap();
        database
            .primary_connection
            .lock()
            .unwrap()
            .pragma_update(None, "query_only", "ON")
            .unwrap();

        database.switch_workspace(WorkspaceId::Primary).unwrap();
        assert_eq!(database.active_workspace(), WorkspaceId::Primary);
    }

    #[test]
    fn migrations_install_fts_and_vec() {
        let database = Database::open_in_memory().unwrap();
        let (sqlite_version, vec_version): (String, String) = database
            .with_connection(|connection| {
                connection.query_row("SELECT sqlite_version(), vec_version()", [], |row| {
                    Ok((row.get(0)?, row.get(1)?))
                })
            })
            .unwrap();
        assert!(!sqlite_version.is_empty());
        assert!(vec_version.starts_with('v'));
    }

    #[test]
    fn absolute_paths_are_rejected() {
        let absolute = if cfg!(windows) {
            Path::new(r"C:\\Users\\analyst\\file.pdf")
        } else {
            Path::new("/Users/analyst/file.pdf")
        };
        assert!(matches!(
            Database::ensure_relative_path(absolute),
            Err(DatabaseError::AbsoluteDocumentPath)
        ));
        assert!(Database::ensure_relative_path(Path::new("blobs/ab/file.pdf")).is_ok());
    }

    #[test]
    fn populated_database_persists_only_relative_document_paths() {
        let database = Database::open_in_memory().unwrap();
        database
            .with_connection(|connection| {
                connection.execute(
                    "INSERT INTO documents (id, source, relative_path, content_hash)
                     VALUES ('doc', 'local', 'blobs/ab/file.pdf', 'sha256:fixture')",
                    [],
                )?;
                let path: String = connection.query_row(
                    "SELECT relative_path FROM documents WHERE id = 'doc'",
                    [],
                    |row| row.get(0),
                )?;
                assert!(Database::ensure_relative_path(Path::new(&path)).is_ok());
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn mixed_arabic_english_sorting_uses_binary_collation() {
        let database = Database::open_in_memory().unwrap();
        database
            .with_connection(|connection| {
                for (id, name) in [
                    ("4", "شركة ألفا"),
                    ("2", "Beta Co"),
                    ("3", "بيتا التجارية"),
                    ("1", "Alpha Co"),
                ] {
                    connection.execute(
                        "INSERT INTO entities (id, kind, canonical_name)
                         VALUES (?1, 'company', ?2)",
                        rusqlite::params![id, name],
                    )?;
                }
                let mut statement = connection.prepare(
                    "SELECT canonical_name FROM entities
                     ORDER BY canonical_name COLLATE BINARY, id COLLATE BINARY",
                )?;
                let names = statement
                    .query_map([], |row| row.get::<_, String>(0))?
                    .collect::<Result<Vec<_>, _>>()?;
                assert_eq!(names, ["Alpha Co", "Beta Co", "بيتا التجارية", "شركة ألفا"]);
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn explicit_reindex_rebuilds_search_without_discarding_offline_evidence() {
        let directory = tempfile::tempdir().unwrap();
        let database = Database::open_in_memory().unwrap();
        database
            .with_connection(|connection| {
                connection.execute(
                    "INSERT INTO documents (id, source, content_hash, indexed_at)
                     VALUES ('doc', 'local', 'hash', 123)",
                    [],
                )?;
                connection.execute(
                    "INSERT INTO chunks (document_id, ordinal, text, content_hash)
                     VALUES ('doc', 0, 'text', 'chunk-hash')",
                    [],
                )?;
                connection.execute(
                    "INSERT INTO chunks_vec(chunk_id, embedding)
                     SELECT id, zeroblob(3072) FROM chunks WHERE document_id = 'doc'",
                    [],
                )?;
                connection.execute(
                    "INSERT INTO entities (id, kind, canonical_name, in_portfolio)
                     VALUES ('alpha', 'company', 'Alpha', 1),
                            ('beta', 'company', 'Beta', 1)",
                    [],
                )?;
                connection.execute(
                    "INSERT INTO facts (
                        backend_record_id, company_id, metric, period, value,
                        source_document_id, source_page, source_bbox, fetched_at,
                        adapter_id, adapter_version
                     ) VALUES (
                        'record-1', 'alpha', 'revenue', 'FY2025', '1000',
                        'doc', 1, '{}', 1, 'fixture', 'v1'
                     )",
                    [],
                )?;
                connection.execute(
                    "INSERT INTO edges (
                        src, dst, kind, confidence, extraction_method,
                        backend_record_id, source_document_id, source_page,
                        source_bbox, fetched_at
                     ) VALUES (
                        'alpha', 'beta', 'supplies_to', 1.0, 'deterministic',
                        'record-2', 'doc', 1, '{}', 1
                     )",
                    [],
                )?;
                connection.execute(
                    "INSERT INTO alias_decisions (
                        alias, entity_id, normalized_alias, decided_by, decided_at, version
                     ) VALUES ('Alpha Co', 'alpha', 'alpha co', 'analyst', 1, 1)",
                    [],
                )?;
                connection.execute(
                    "INSERT INTO derived_cache (
                        cache_key, kind, input_fingerprint, payload, created_at,
                        last_accessed_at, app_schema_version
                     ) VALUES ('stale', 'detector', 'old', '{}', 1, 1, 1)",
                    [],
                )?;
                Ok(())
            })
            .unwrap();
        std::fs::write(directory.path().join("reindex.request"), "reindex-v1\n").unwrap();
        assert!(database.apply_requested_reindex(directory.path()).unwrap());
        let counts: (i64, i64, i64, i64, i64, i64, i64, Option<i64>) = database
            .with_connection(|connection| {
                connection.query_row(
                    "SELECT (SELECT COUNT(*) FROM documents),
                            (SELECT COUNT(*) FROM chunks),
                            (SELECT COUNT(*) FROM chunks_vec),
                            (SELECT COUNT(*) FROM chunks_fts WHERE chunks_fts MATCH 'text'),
                            (SELECT COUNT(*) FROM facts),
                            (SELECT COUNT(*) FROM edges),
                            (SELECT COUNT(*) FROM alias_decisions),
                            indexed_at
                     FROM documents WHERE id = 'doc'",
                    [],
                    |row| {
                        Ok((
                            row.get(0)?,
                            row.get(1)?,
                            row.get(2)?,
                            row.get(3)?,
                            row.get(4)?,
                            row.get(5)?,
                            row.get(6)?,
                            row.get(7)?,
                        ))
                    },
                )
            })
            .unwrap();
        assert_eq!(counts.0, 1);
        assert_eq!(counts.1, 1);
        assert_eq!(counts.2, 1);
        assert_eq!(counts.3, 1);
        assert_eq!(counts.4, 1);
        assert_eq!(counts.5, 1);
        assert_eq!(counts.6, 1);
        assert!(counts.7.is_some());
        let cache_count = database
            .with_connection(|connection| {
                connection.query_row("SELECT COUNT(*) FROM derived_cache", [], |row| {
                    row.get::<_, i64>(0)
                })
            })
            .unwrap();
        assert_eq!(cache_count, 0);
        assert!(!directory.path().join("reindex.request").exists());
    }

    #[test]
    fn readers_remain_responsive_while_a_reindex_transaction_is_open() {
        use std::{
            sync::{Arc, Barrier},
            time::{Duration, Instant},
        };

        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("reindex-concurrency.sqlite");
        let reader = Database::open(&path).unwrap();
        reader
            .with_connection(|connection| {
                connection.execute(
                    "INSERT INTO documents (id, source, content_hash)
                     VALUES ('doc', 'local', 'hash')",
                    [],
                )?;
                connection.execute(
                    "INSERT INTO chunks (document_id, ordinal, text, content_hash)
                     VALUES ('doc', 0, 'searchable text', 'chunk-hash')",
                    [],
                )?;
                Ok(())
            })
            .unwrap();

        let writer = Database::open(&path).unwrap();
        let transaction_open = Arc::new(Barrier::new(2));
        let release = Arc::new(Barrier::new(2));
        let writer_open = transaction_open.clone();
        let writer_release = release.clone();
        let task = std::thread::spawn(move || {
            writer
                .with_connection(|connection| {
                    let transaction = connection.transaction()?;
                    transaction
                        .execute("INSERT INTO chunks_fts(chunks_fts) VALUES('rebuild')", [])?;
                    writer_open.wait();
                    writer_release.wait();
                    transaction.commit()
                })
                .unwrap();
        });

        transaction_open.wait();
        let started = Instant::now();
        let count = reader
            .with_connection(|connection| {
                connection.query_row(
                    "SELECT COUNT(*) FROM chunks_fts WHERE chunks_fts MATCH 'searchable'",
                    [],
                    |row| row.get::<_, i64>(0),
                )
            })
            .unwrap();
        let elapsed = started.elapsed();
        release.wait();
        task.join().unwrap();

        assert_eq!(count, 1);
        assert!(
            elapsed < Duration::from_millis(100),
            "read took {elapsed:?} while the rebuild transaction was open"
        );
    }
}
