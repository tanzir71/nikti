use super::*;

#[test]
fn stores_have_independent_baselines_and_reopen_without_resetting_data() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("portfolio.sqlite");
    let reference_path = directory.path().join("reference.sqlite");
    {
        let db = Database::open(&path).unwrap();
        db.with_connection(|c| {
            assert_eq!(schema::migration_version(c)?, schema::CURRENT_VERSION);
            assert!(!schema::has_table(c, "response_cache")?);
            c.execute("INSERT INTO entities(id,kind,canonical_name) VALUES('example','company','Example')", [])?;
            Ok(())
        }).unwrap();
        let reference = Database::open_reference(&reference_path).unwrap();
        crate::opendata::set_offline(&reference, false).unwrap();
    }
    assert!(Database::open_reference(&path).is_err());
    assert!(Database::open(&reference_path).is_err());
    for _ in 0..2 {
        let db = Database::open(&path).unwrap();
        db.with_connection(|c| {
            let name: String = c.query_row(
                "SELECT canonical_name FROM entities WHERE id='example'",
                [],
                |r| r.get(0),
            )?;
            assert_eq!(name, "Example");
            Ok(())
        })
        .unwrap();
        let reference = Database::open_reference(&reference_path).unwrap();
        reference
            .with_connection(|c| {
                assert_eq!(schema::reference_version(c)?, schema::REFERENCE_VERSION);
                assert!(!schema::has_table(c, "threads")?);
                Ok(())
            })
            .unwrap();
        assert!(!crate::opendata::offline(&reference).unwrap());
    }
}

#[test]
fn failed_baseline_is_atomic_and_retryable() {
    register_sqlite_vec();
    let connection = Connection::open_in_memory().unwrap();
    Database::configure(&connection).unwrap();
    connection
        .execute_batch("CREATE TEMP VIEW standard_models AS SELECT 1 AS invalid;")
        .unwrap();
    assert!(Database::migrate(&connection).is_err());
    assert_eq!(schema::migration_version(&connection).unwrap(), 0);
    assert!(!schema::has_table(&connection, "entities").unwrap());
    connection
        .execute_batch("DROP VIEW temp.standard_models;")
        .unwrap();
    Database::migrate(&connection).unwrap();
    assert_eq!(
        schema::migration_version(&connection).unwrap(),
        schema::CURRENT_VERSION
    );
}

#[test]
fn independent_source_conflict_is_unresolved_and_cannot_leak_through_compatibility_view() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(crate::brand::DATABASE);
    let database = Database::open(&path).unwrap();
    database
        .with_connection(|connection| {
            connection.execute_batch(
                "INSERT INTO entities (id, kind, canonical_name, in_portfolio) VALUES ('company','company','Company',1);
                 INSERT INTO documents (id, source, content_hash) VALUES ('filing','local','hash');
                 INSERT INTO fact_claims (
                    id,entity_id,model_id,period,currency,value,unit,scale,source_id,authority,provenance,
                    backend_record_id,source_document_id,source_page,source_bbox,adapter_id,adapter_version,
                    fetched_at,record_as_of
                 ) VALUES ('revenue:1','company','income_statement.revenue','FY2025','SAR','1,000.00','SAR',1,
                    'local_pdf','primary','sourced','revenue-row','filing',4,json_object('x1',0,'y1',0,'x2',1,'y2',1),'local_pdf','1',1700000000,1700000000);"
            )?;
            let original = crate::models::store::claims(connection)?.remove(0);
            crate::models::store::archive_claim(connection, &original)?;
            let mut refreshed = original.clone();
            refreshed.id = "new-adapter-id".into();
            refreshed.value = "1,100.00".into();
            crate::models::store::persist_claim(connection, &refreshed)?;
            let refreshed = crate::models::store::claims(connection)?.remove(0);
            assert_eq!(refreshed.id, "revenue:1");
            assert_eq!(refreshed.value, "1,100.00");
            let mut independent = original;
            independent.id = "sec:revenue".into();
            independent.source_id = "sec_edgar".into();
            independent.authority = crate::contracts::AuthorityTier::Primary;
            independent.value = "1,200.00".into();
            independent.citation.backend_record_id = "sec:record".into();
            crate::models::store::persist_claim(connection, &independent)?;
            crate::models::store::refresh_resolutions(connection, 1700000000)?;
            let (count, value, method): (u32, Option<String>, String) = connection.query_row(
                "SELECT (SELECT COUNT(*) FROM fact_claims), value, method FROM resolved_facts",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )?;
            assert_eq!(count, 2);
            assert_eq!(value, None);
            assert_eq!(method, "unresolved");
            // Even a previously cached raw row must not override the conflict.
            connection.execute(
                "INSERT INTO facts(backend_record_id,company_id,metric,period,value,unit,scale,
                         source_document_id,source_page,source_bbox,fetched_at,adapter_id,adapter_version)
                 VALUES ('revenue-row','company','Revenue','FY2025','1,000.00','SAR',1,'filing',4,
                         json_object('x1',0,'y1',0,'x2',1,'y2',1),1700000000,'local_pdf','1')",
                [],
            )?;
            let visible: u32 =
                connection.query_row("SELECT COUNT(*) FROM facts_compat", [], |row| row.get(0))?;
            assert_eq!(visible, 0);
            let in_context: u32 = connection.query_row(
                "SELECT COUNT(*) FROM workspace_facts", [], |row| row.get(0),
            )?;
            assert_eq!(in_context, 0);
            let versions: u32 = connection.query_row(
                "SELECT COUNT(*) FROM fact_claim_versions WHERE claim_id='revenue:1'",
                [],
                |row| row.get(0),
            )?;
            assert_eq!(versions, 2);
            Ok(())
        })
        .unwrap();
}

#[test]
fn unknown_schema_is_rejected_without_changing_the_original() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("portfolio.sqlite");
    let connection = Connection::open(&path).unwrap();
    connection
        .execute_batch("CREATE TABLE unrelated(value TEXT); PRAGMA user_version=21;")
        .unwrap();
    drop(connection);
    let before = std::fs::read(&path).unwrap();
    assert!(Database::open(&path).is_err());
    assert_eq!(before, std::fs::read(&path).unwrap());
}

#[test]
fn incomplete_canonical_schema_preserves_original_with_a_diagnostic() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("portfolio.sqlite");
    {
        Database::open(&path).unwrap();
    }
    {
        let connection = Connection::open(&path).unwrap();
        connection
            .execute_batch("DROP TABLE check_results;")
            .unwrap();
    }
    let before = std::fs::read(&path).unwrap();
    let error = Database::open(&path)
        .err()
        .expect("invalid schema must be rejected");
    assert!(error.to_string().contains("missing check_results"));
    assert_eq!(before, std::fs::read(&path).unwrap());
}
