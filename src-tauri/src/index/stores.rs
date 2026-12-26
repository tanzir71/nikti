//! Portfolio and public-reference databases have independent failure domains.
use std::{path::Path, sync::Arc};

use super::database::{Database, DatabaseError};

pub struct Stores {
    pub portfolio: Arc<Database>,
    pub portfolio_error: Option<String>,
    pub reference: Option<Arc<Database>>,
    pub reference_error: Option<String>,
}

impl Stores {
    pub fn open(directory: &Path) -> Result<Self, DatabaseError> {
        // Open reference first; a failed portfolio migration must not disable it.
        let reference_path = directory.join("reference.sqlite");
        let (reference, reference_error) = match Database::open_reference(&reference_path) {
            Ok(database) => (Some(Arc::new(database)), None),
            Err(error) => (None, Some(error.to_string())),
        };
        let sample_path = directory.join("sample").join(crate::brand::SAMPLE_DATABASE);
        let (portfolio, portfolio_error) =
            match Database::open_with_sample(&directory.join(crate::brand::DATABASE), &sample_path)
            {
                Ok(database) => match crate::runtime::run::resume_interrupted(&database) {
                    Ok(_) => (Arc::new(database), None),
                    Err(error) => (
                        Arc::new(Database::open_in_memory()?),
                        Some(error.to_string()),
                    ),
                },
                Err(error) => (
                    Arc::new(Database::open_in_memory()?),
                    Some(error.to_string()),
                ),
            };
        // The fallback supports only temporary UI sessions. Portfolio writes are
        // guarded at IPC; it never replaces, deletes, or repairs the original file.
        if reference.is_some() {
            // Consumers use the independent handle if optional attachment fails.
            // The temporary UI store can read public evidence too; it never replaces
            // or writes to the unavailable portfolio file.
            let _ = portfolio.attach_reference(&reference_path);
        }
        Ok(Self {
            portfolio,
            portfolio_error,
            reference,
            reference_error,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corrupt_portfolio_preserves_original_and_public_reference() {
        let directory = tempfile::tempdir().unwrap();
        let corrupt = directory.path().join(crate::brand::DATABASE);
        std::fs::write(&corrupt, b"deliberately corrupt portfolio").unwrap();
        let stores = Stores::open(directory.path()).unwrap();
        assert!(stores.portfolio_error.is_some());
        let reference = stores.reference.unwrap();
        reference
            .with_connection(|connection| {
                let version: u32 =
                    connection.pragma_query_value(None, "user_version", |r| r.get(0))?;
                assert_eq!(
                    version,
                    super::super::database::schema::REFERENCE_VERSION as u32
                );
                let count: u32 =
                    connection
                        .query_row("SELECT count(*) FROM standard_models", [], |r| r.get(0))?;
                assert!(count > 50);
                let runs: u32 = connection.query_row(
                    "SELECT count(*) FROM sqlite_master WHERE name='runs'",
                    [],
                    |r| r.get(0),
                )?;
                assert_eq!(runs, 0, "reference must not run portfolio migrations");
                Ok(())
            })
            .unwrap();
        stores
            .portfolio
            .with_connection(|connection| {
                let public_models: i64 = connection.query_row(
                    "SELECT count(*) FROM reference.standard_models",
                    [],
                    |row| row.get(0),
                )?;
                assert!(
                    public_models > 50,
                    "temporary UI store retains independent public evidence"
                );
                Ok(())
            })
            .unwrap();
        assert_eq!(
            std::fs::read(corrupt).unwrap(),
            b"deliberately corrupt portfolio"
        );
    }

    #[test]
    fn corrupt_reference_does_not_disable_portfolio() {
        let directory = tempfile::tempdir().unwrap();
        std::fs::write(
            directory.path().join("reference.sqlite"),
            b"corrupt reference",
        )
        .unwrap();
        let stores = Stores::open(directory.path()).unwrap();
        assert!(stores.portfolio_error.is_none());
        assert!(stores.reference.is_none());
        assert!(stores.reference_error.is_some());
    }
}
