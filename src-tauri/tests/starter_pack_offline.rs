//! Release-resource integration check; no HTTP client or private store is opened.
use nikti_lib::{coverage, index::database::Database, opendata, playbooks};
#[test]
fn bundled_starter_answers_inflation_without_a_network_or_model_call() {
    let path = std::env::var(nikti_lib::setting_name!("TEST_STARTER_ZIP")).unwrap_or_else(|_| {
        format!(
            "{}/resources/saudi-starter-v2.zip",
            env!("CARGO_MANIFEST_DIR")
        )
    });
    let db = Database::open_reference_in_memory().unwrap();
    opendata::set_offline(&db, true).unwrap();
    assert_eq!(
        coverage::starter::install_file(&db, std::path::Path::new(&path)).unwrap(),
        22
    );
    let datasets = coverage::browser::page(
        &db,
        &coverage::browser::CatalogueBrowseOptions {
            source_id: Some("datasaudi".into()),
            local_only: true,
            limit: Some(100),
            ..Default::default()
        },
    )
    .unwrap();
    let mixed = datasets
        .datasets
        .iter()
        .filter_map(|d| {
            let answer = coverage::fetch::answer(&db, &d.dataset_id).unwrap();
            (answer
                .tables
                .iter()
                .any(|t| t.table_id.starts_with("prepared:"))
                && answer
                    .tables
                    .iter()
                    .any(|t| !t.table_id.starts_with("prepared:")))
            .then_some(answer)
        })
        .next()
        .expect("Stored workbook tables must not hide current prepared observations");
    for table in mixed
        .tables
        .iter()
        .filter(|t| t.table_id.starts_with("prepared:"))
        .take(1)
    {
        let rows =
            coverage::browser::rows(&db, &mixed.dataset.dataset_id, &table.table_id, 0, 5).unwrap();
        assert!(!rows.rows.is_empty());
        assert!(
            rows.origins
                .iter()
                .all(|origin| !origin.snapshot_sha256.is_empty())
        );
    }
    let bound = playbooks::bind::concept_answer("inflation_cpi", None, false).unwrap();
    let result = playbooks::run::execute(&db, &bound).unwrap();
    assert!(
        result.answer.is_some(),
        "Real bundled CPI must support questions, not just previews: {:?}",
        result.gaps
    );
    assert!(!result.grounding.cards.is_empty());
    assert!(
        result
            .grounding
            .cards
            .iter()
            .all(|card| card.citation.is_some())
    );
    let reply = playbooks::run::render(&result, false);
    assert!(!reply.trim().is_empty());
    db.with_connection(|c| {
        assert_eq!(
            c.query_row("SELECT COUNT(*) FROM fetch_log", [], |r| r.get::<_, i64>(0))?,
            0
        );
        Ok(())
    })
    .unwrap();
}
