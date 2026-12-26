use super::*;
use crate::contracts::{NewThreadInput, ThreadKind};

fn thread(db: &Database, scope: &str) -> Uuid {
    threads::create(
        db,
        NewThreadInput {
            title: "Analyst data".into(),
            kind: ThreadKind::Terminal,
            scope: scope.into(),
            period: None,
        },
    )
    .unwrap()
    .id
}

#[test]
fn private_store_migrates_to_latest_without_widening_the_reference_store() {
    let private = Database::open_in_memory().unwrap();
    let reference = Database::open_reference_in_memory().unwrap();
    let private_state = private
        .with_connection(|connection| {
            Ok((
                connection.pragma_query_value(None, "user_version", |row| row.get::<_, u32>(0))?,
                connection.query_row(
                    "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='analyst_datasets')",
                    [],
                    |row| row.get::<_, bool>(0),
                )?,
            ))
        })
        .unwrap();
    let reference_state = reference
        .with_connection(|connection| {
            Ok((
                connection.pragma_query_value(None, "user_version", |row| row.get::<_, u32>(0))?,
                connection.query_row(
                    "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='analyst_datasets')",
                    [],
                    |row| row.get::<_, bool>(0),
                )?,
            ))
        })
        .unwrap();
    assert_eq!(
        private_state,
        (crate::index::database::schema::CURRENT_VERSION as u32, true)
    );
    assert_eq!(
        reference_state,
        (
            crate::index::database::schema::REFERENCE_VERSION as u32,
            false
        )
    );
}

#[test]
fn import_query_and_excerpt_preserve_exact_values_and_labels() {
    let db = Database::open_in_memory().unwrap();
    let thread_id = thread(&db, "Close review");
    let bytes = "\u{feff}Net revenue,Note\r\n9,007,199,254,740,993.001,\"line one\nline two\"\r\n1.00,done\r\n";
    let bytes = bytes.replacen(
        "9,007,199,254,740,993.001",
        "\"9,007,199,254,740,993.001\"",
        1,
    );
    let imported = import(&db, thread_id, "C:\\safe\\review.csv", bytes.as_bytes()).unwrap();
    assert_eq!(imported.rows, 2);
    assert_eq!(imported.columns, 2);
    assert_eq!(
        imported.command,
        format!("CLOSE_REVIEW DATASET {}", imported.id)
    );

    let output = query(&db, thread_id, "Close review", "CLOSE_REVIEW", &imported.id).unwrap();
    assert_eq!(output.column_labels["c1"], "Net revenue");
    assert_eq!(output.column_labels["c2"], "Note");
    assert_eq!(output.rows[0]["c1"], "9,007,199,254,740,993.001");
    assert_eq!(output.rows[0]["c2"], "line one\nline two");
    assert_eq!(output.rows[1]["c1"], "1.00");
    assert!(
        output
            .column_provenance
            .values()
            .all(|value| *value == ProvenanceClass::Analyst)
    );
    assert_eq!(output.row_citations.len(), 2);

    let excerpt = excerpt(&db, &output.row_citations[0][0]).unwrap().unwrap();
    let reparsed = dataset::parse_csv(excerpt.as_bytes()).unwrap();
    assert_eq!(reparsed.labels["c1"], "Net revenue");
    assert_eq!(reparsed.rows[0]["c1"], "9,007,199,254,740,993.001");
    assert_eq!(reparsed.rows[0]["c2"], "line one\nline two");

    let duplicate = import(&db, thread_id, "renamed.csv", bytes.as_bytes()).unwrap();
    assert_eq!(duplicate.id, imported.id);
    let counts = db
        .with_connection(|connection| {
            Ok((
                connection.query_row("SELECT COUNT(*) FROM analyst_datasets", [], |row| {
                    row.get::<_, i64>(0)
                })?,
                connection.query_row(
                    "SELECT COUNT(*) FROM documents WHERE id LIKE 'analyst-csv:%'",
                    [],
                    |row| row.get::<_, i64>(0),
                )?,
            ))
        })
        .unwrap();
    assert_eq!(counts, (1, 1));
}

#[test]
fn rejected_input_is_atomic_and_dataset_ids_are_thread_bound() {
    let db = Database::open_in_memory().unwrap();
    let owner = thread(&db, "CORE");
    let other_same_scope = thread(&db, "CORE");
    assert!(import(&db, owner, "bad.csv", b"a,b\n1\n").is_err());
    let stored: i64 = db
        .with_connection(|connection| {
            connection.query_row("SELECT COUNT(*) FROM analyst_datasets", [], |row| {
                row.get(0)
            })
        })
        .unwrap();
    assert_eq!(stored, 0);

    let imported = import(&db, owner, "safe.csv", b"amount\n1.00\n").unwrap();
    assert!(
        query(&db, other_same_scope, "CORE", "CORE", &imported.id)
            .unwrap_err()
            .contains("different scope")
    );
    assert!(query(&db, owner, "OTHER", "OTHER", &imported.id).is_err());
}

#[test]
fn altered_source_or_citation_is_rejected() {
    let db = Database::open_in_memory().unwrap();
    let thread_id = thread(&db, "CORE");
    let imported = import(&db, thread_id, "safe.csv", b"amount\n1.00\n").unwrap();
    let output = query(&db, thread_id, "CORE", "CORE", &imported.id).unwrap();
    let citation = output.row_citations[0][0].clone();

    let mut forged = citation.clone();
    forged.backend_record_id.push_str("-forged");
    assert!(
        excerpt(&db, &forged)
            .unwrap_err()
            .contains("does not match")
    );

    db.with_connection(|connection| {
        connection.execute(
            "UPDATE analyst_datasets SET source_bytes=?2 WHERE id=?1",
            params![imported.id, b"amount\n2.00\n".as_slice()],
        )?;
        Ok(())
    })
    .unwrap();
    assert!(
        query(&db, thread_id, "CORE", "CORE", &imported.id)
            .unwrap_err()
            .contains("hash does not match")
    );
    assert!(
        excerpt(&db, &citation)
            .unwrap_err()
            .contains("hash does not match")
    );
}

#[test]
fn dataset_pipeline_chart_research_receipt_and_refresh_keep_exact_lineage() {
    use crate::{
        research::compose,
        runtime::{receipt, terminal},
    };

    let db = Database::open_in_memory().unwrap();
    let thread_id = thread(&db, "CORE");
    let imported = import(
        &db,
        thread_id,
        "ratios.csv",
        b"label,amount\nA,1.00\nB,2.00\n",
    )
    .unwrap();
    let command = format!(
        "{} | derive c2 percent_of_total as share | chart",
        imported.command
    );
    let block = terminal::execute_and_persist(&db, thread_id, &command, &command).unwrap();
    assert_eq!(block.output.rows[0]["c2"], "1.00");
    assert_eq!(block.output.rows[0]["share"], "100/3");
    assert_eq!(block.output.rows[1]["share"], "200/3");
    assert_eq!(block.output.column_labels["c2"], "amount");
    assert_eq!(
        block.output.column_provenance["c2"],
        ProvenanceClass::Analyst
    );
    assert_eq!(
        block.output.column_provenance["share"],
        ProvenanceClass::Derived
    );
    let chart = block.output.chart.as_ref().expect("chart");
    assert!(
        chart
            .draft()
            .series
            .iter()
            .any(|series| series.key == "c2" && series.label == "amount")
    );
    assert!(
        block
            .output
            .row_citations
            .iter()
            .all(|citations| citations.len() == 2)
    );

    let answer = compose::build(&db, &db, thread_id, block.id, None, false).unwrap();
    assert!(answer.answer.cells.iter().any(|cell| {
        cell.label.ends_with("amount")
            && cell.value == "1.00"
            && cell.provenance == ProvenanceClass::Analyst
            && cell.verdict == crate::contracts::Verdict::NotChecked
    }));
    assert!(answer.answer.cells.iter().any(|cell| {
        cell.label.ends_with("share")
            && cell.value == "100/3"
            && cell.provenance == ProvenanceClass::Derived
            && cell.verdict == crate::contracts::Verdict::NotChecked
    }));

    let promoted = terminal::promote_with_evidence(
        &db,
        &db,
        thread_id,
        block.id,
        receipt::ReceiptActor {
            user_id: "test-analyst".into(),
            org_id: "test-org".into(),
        },
    )
    .unwrap();
    let receipt = promoted.artifact.receipt.as_ref().expect("receipt");
    let material = promoted
        .verification_document
        .as_deref()
        .expect("verification document");
    assert_eq!(
        receipt::verify_document(receipt, &block.manifest.title, material.as_bytes()),
        receipt::ReceiptVerification::Match
    );

    terminal::pin_persisted_block(&db, thread_id, block.id).unwrap();
    let refreshed = terminal::refresh_pinned_thread(&db, thread_id)
        .unwrap()
        .expect("refresh");
    assert_eq!(refreshed.block.output.rows, block.output.rows);
    assert_eq!(
        refreshed.block.output.row_citations,
        block.output.row_citations
    );
    assert_eq!(
        terminal::list_promoted_views(&db, thread_id).unwrap(),
        vec![promoted]
    );
}
