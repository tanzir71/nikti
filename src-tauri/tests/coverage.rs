use std::{collections::BTreeSet, sync::Arc};

use nikti_lib::{
    contracts::{NewThreadInput, RoutedInput, ThreadKind},
    coverage::{
        self, CatalogueDataset, CatalogueResource, CoverageLevel, DatasetAccess, DatasetColumnKind,
        DatasetFetchOutcome, HostState, LicenceClass, RawTable, ReadTables, catalogue, connectors,
        fetch, lineage, profile, reachability, search, sync,
    },
    index::database::Database,
    runtime::{router, threads},
    sources::http::HttpClient,
};
use rusqlite::params;
use rust_xlsxwriter::Workbook;

const NOW: &str = "2026-10-05T00:00:00Z";

#[test]
fn sources_filters_before_pagination_and_merges_real_topics() {
    use coverage::browser::{self, CatalogueBrowseOptions};
    let database = Database::open_reference_in_memory().unwrap();
    let mut records = (0..80)
        .map(|index| {
            let mut record = dataset(
                "datasaudi",
                &format!("cube-{index:03}"),
                if index == 79 { "cma" } else { "gastat" },
                "Official publisher",
                &format!("Indicator {index:03}"),
                None,
            );
            record.categories = vec![
                "  Capital  Markets ".into(),
                "capital markets".into(),
                "".into(),
            ];
            record
        })
        .collect::<Vec<_>>();
    // Metadata storage levels alone must not count as local data.
    records[0].level = CoverageLevel::L3;
    persist_records(&database, "datasaudi", "sources-filters", &records);
    let filtered = browser::page(
        &database,
        &CatalogueBrowseOptions {
            publisher: Some("cma".into()),
            query: Some("Indicator".into()),
            category: Some("CAPITAL MARKETS".into()),
            limit: Some(1),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(filtered.total, 1);
    assert_eq!(filtered.datasets[0].dataset_id, "datasaudi:cube-079");
    assert_eq!(filtered.categories.len(), 1);
    assert_eq!(filtered.categories[0].count, 80);
    assert_eq!(
        browser::page(
            &database,
            &CatalogueBrowseOptions {
                local_only: true,
                ..Default::default()
            }
        )
        .unwrap()
        .total,
        0
    );
    let second = browser::page(
        &database,
        &CatalogueBrowseOptions {
            offset: 50,
            limit: Some(20),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(second.total, 80);
    assert_eq!(second.datasets.len(), 20);
}

#[test]
fn sources_prepared_observations_preview_offline_and_survive_failed_updates() {
    use coverage::browser::{self, CatalogueBrowseOptions};
    use nikti_lib::opendata::packs::{
        manifest::SourceTier,
        store::{self, ObservationInput, PackSourceStatus, SeriesInput},
    };
    let database = Database::open_reference_in_memory().unwrap();
    sync::seed_static(&database).unwrap();
    let series = |id: &str, source: &str| {
        SeriesInput{
        series_id:id.into(),source_id:source.into(),label_en:"Consumer Price Index".into(),label_ar:None,freq:"M".into(),value_kind:"index".into(),unit:Some("index".into()),scale:2,base_period:Some("2018=100".into()),display_precision:3,
        publisher:"GASTAT".into(),publisher_ar:None,aggregator:None,publisher_link:Some("https://www.stats.gov.sa/en/p-statistics".into()),facets_json:"{\"members\":{\"City\":\"Riyadh\"},\"member_ids\":{\"City\":\"1\"},\"table_en\":\"CPI\"}".into(),notes_json:"[]".into(),cadence:"P1M".into(),grace:"P1M".into(),
    }
    };
    for (id, source) in [
        ("nsdp-cpi", "nsdp_sdmx"),
        ("datasaudi:gastat_inflation:Index:Riyadh", "datasaudi"),
    ] {
        let hash = format!("sources-prepared-{source}");
        database.with_connection(|connection|connection.execute("INSERT INTO opendata_snapshots(sha256,connector_id,url,status,content_type,byte_len,payload,retrieved_at,origin) VALUES(?1,?2,'fixture://data',200,'application/json',2,x'7B7D',1,'user_import')",params![hash,source]).map(|_|())).unwrap();
        let observations = (0..75)
            .map(|index| ObservationInput {
                series_id: id.into(),
                period: format!("{}-{:02}", 2020 + index / 12, index % 12 + 1),
                value: format!("12345678901234567890.{index:03}"),
                snapshot_sha256: hash.clone(),
                locator: format!("record:{index}"),
            })
            .collect::<Vec<_>>();
        store::persist(
            &database,
            source,
            "test",
            SourceTier::A,
            Some("2026-03"),
            &[series(id, source)],
            &observations,
        )
        .unwrap();
    }
    sync::seed_prepared(&database).unwrap();
    let local = browser::page(
        &database,
        &CatalogueBrowseOptions {
            local_only: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(local.total, 2);
    for dataset in &local.datasets {
        let answer = fetch::answer(&database, &dataset.dataset_id).unwrap();
        assert_eq!(answer.tables.len(), 1);
        assert_eq!(answer.tables[0].columns[1].unit, "index");
        assert_eq!(answer.tables[0].columns[1].scale, 2);
        let first = browser::rows(
            &database,
            &dataset.dataset_id,
            &answer.tables[0].table_id,
            0,
            50,
        )
        .unwrap();
        let last = browser::rows(
            &database,
            &dataset.dataset_id,
            &answer.tables[0].table_id,
            50,
            50,
        )
        .unwrap();
        assert_eq!(first.total, 75);
        assert_eq!(first.rows.len(), 50);
        assert_eq!(last.rows.len(), 25);
        assert_eq!(first.rows[0][1], "12345678901234567890.074");
        assert_eq!(first.rows[0][2], "Riyadh");
        assert_eq!(first.origins[0].locator, "record:74");
        assert!(
            browser::rows(
                &database,
                &dataset.dataset_id,
                "prepared:other-series",
                0,
                50
            )
            .is_err()
        );
    }
    store::mark_source(
        &database,
        "nsdp_sdmx",
        "test",
        SourceTier::A,
        PackSourceStatus::Unreachable,
        None,
        Some("Test failure"),
    )
    .unwrap();
    let answer = fetch::answer(&database, "nsdp:nsdp-cpi").unwrap();
    assert!(answer.stale);
    assert_eq!(answer.tables[0].n_rows, 75);
    let calls = database
        .with_connection(|connection| {
            connection.query_row("SELECT COUNT(*) FROM fetch_log", [], |row| {
                row.get::<_, i64>(0)
            })
        })
        .unwrap();
    assert_eq!(calls, 0);
    let statuses = store::statuses(&database).unwrap();
    let empty = statuses
        .iter()
        .find(|item| item.id == "saudi_documents")
        .unwrap();
    assert!(empty.last_attempt_at.is_none());
    assert_eq!(empty.observation_count, 0);
}

#[test]
fn sources_imports_expose_rows_and_exact_dataset_question_selection() {
    use coverage::browser::{self, CatalogueBrowseOptions};
    let reference = Database::open_reference_in_memory().unwrap();
    let a = dataset("datasaudi", "one", "gastat", "GASTAT", "Same title", None);
    let b = dataset("datasaudi", "two", "gastat", "GASTAT", "Same title", None);
    persist_records(
        &reference,
        "datasaudi",
        "sources-import",
        &[a.clone(), b.clone()],
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cpi.csv");
    std::fs::write(
        &path,
        "Period,Value\n2026-01,123456789.000123\n2026-02,99.0100\n",
    )
    .unwrap();
    assert!(matches!(
        fetch::import_dataset_file(&reference, &b.dataset_id, None, &path).unwrap(),
        DatasetFetchOutcome::Ready { .. }
    ));
    let local = browser::page(
        &reference,
        &CatalogueBrowseOptions {
            local_only: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(local.local_dataset_ids, vec![b.dataset_id.clone()]);
    let answer = fetch::answer(&reference, &b.dataset_id).unwrap();
    let rows = browser::rows(&reference, &b.dataset_id, &answer.tables[0].table_id, 1, 1).unwrap();
    assert_eq!(rows.total, 2);
    assert_eq!(rows.rows[0][1], "99.0100");
    assert!(rows.origins[0].locator.contains("#row=3"));
    assert!(answer.imported);
    // A successful HTTP/file read with an empty payload is not a data refresh.
    // It must never supersede the usable snapshot in the preview.
    std::fs::write(&path, "Period,Value\n").unwrap();
    assert!(fetch::import_dataset_file(&reference, &b.dataset_id, None, &path).is_err());
    let retained = fetch::answer(&reference, &b.dataset_id).unwrap();
    assert_eq!(retained.tables[0].table_id, answer.tables[0].table_id);
    assert_eq!(retained.tables[0].n_rows, 2);
    let primary = Database::open_in_memory().unwrap();
    let thread = threads::create(
        &primary,
        NewThreadInput {
            title: "Test".into(),
            kind: ThreadKind::Review,
            scope: "Official data".into(),
            period: None,
        },
    )
    .unwrap();
    let RoutedInput::Dataset { hit } = router::route_with_catalogue(
        &primary,
        Some(&reference),
        thread.id,
        "Explain the latest trend in Same title [dataset:datasaudi:two]",
    )
    .unwrap() else {
        panic!("Expected exact dataset route");
    };
    assert_eq!(hit.dataset.dataset_id, b.dataset_id);
}

#[tokio::test]
#[ignore = "bounded live Sources connector verification; explicitly requested only"]
async fn sources_live_cma_workbook_and_datasaudi_cpi_preview() {
    let database = Arc::new(Database::open_reference_in_memory().unwrap());
    sync::seed_static(&database).unwrap();
    let http = HttpClient::new(database.clone()).unwrap();
    let cma = tokio::time::timeout(
        std::time::Duration::from_secs(40),
        sync::refresh_cma(&database, &http, false),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(cma.status, "ready", "{:?}", cma.message);
    let equities = catalogue::get(&database, "cma_odl:workbook-2")
        .unwrap()
        .unwrap();
    assert!(equities.resources[0].tabular);
    let result = tokio::time::timeout(
        std::time::Duration::from_secs(40),
        fetch::fetch_dataset(&database, &http, &equities.dataset_id, None, false),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(
        matches!(result, DatasetFetchOutcome::Ready { .. }),
        "{result:?}"
    );
    let preview = fetch::answer(&database, &equities.dataset_id).unwrap();
    assert!(preview.tables.iter().any(|table| table.n_rows > 0));
    let meta = tokio::time::timeout(
        std::time::Duration::from_secs(40),
        sync::refresh_datasaudi(&database, &http, true, false),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(meta.status, "ready", "{:?}", meta.message);
    let cpi = catalogue::get(&database, "datasaudi:gastat_inflation")
        .unwrap()
        .unwrap();
    let mut bounded = cpi.clone();
    let mut url = url::Url::parse(&bounded.resources[0].url).unwrap();
    let pairs = url
        .query_pairs()
        .filter(|(key, _)| key != "limit")
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect::<Vec<_>>();
    url.set_query(None);
    url.query_pairs_mut()
        .extend_pairs(pairs)
        .append_pair("limit", "2");
    bounded.resources[0].url = url.into();
    // Limit the live data request, while exercising the production query builder,
    // host permissions, reader, profiler and row endpoint end to end.
    persist_records(&database, "datasaudi", "sources-live", &[bounded]);
    let result = tokio::time::timeout(
        std::time::Duration::from_secs(40),
        fetch::fetch_dataset(&database, &http, &cpi.dataset_id, None, false),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(
        matches!(result, DatasetFetchOutcome::Ready { .. }),
        "{result:?}"
    );
    let answer = fetch::answer(&database, &cpi.dataset_id).unwrap();
    let rows = coverage::browser::rows(
        &database,
        &cpi.dataset_id,
        &answer.tables[0].table_id,
        0,
        50,
    )
    .unwrap();
    assert!(rows.total > 0 && rows.total <= 2);
    assert!(!rows.rows[0].is_empty());
    println!(
        "CMA equities: {} sheets. DataSaudi CPI: {} rows. Metadata: {} catalogue entries.",
        preview.tables.len(),
        rows.total,
        meta.records
    );
}

fn dataset(
    source: &str,
    native_id: &str,
    publisher_id: &str,
    publisher: &str,
    title_en: &str,
    title_ar: Option<&str>,
) -> CatalogueDataset {
    CatalogueDataset {
        dataset_id: format!("{source}:{native_id}"),
        source_id: source.into(),
        native_id: native_id.into(),
        publisher_id: Some(publisher_id.into()),
        publisher_name_en: Some(publisher.into()),
        publisher_name_ar: None,
        title_en: Some(title_en.into()),
        title_ar: title_ar.map(str::to_owned),
        description_en: None,
        description_ar: None,
        categories: vec!["Prices and finance".into()],
        tags: vec!["mortgage".into(), "الرهن العقاري".into(), "credit".into()],
        frequency: "monthly".into(),
        time_coverage: Some("2024-2026".into()),
        updated_at: Some("2026-09-01".into()),
        resources: vec![CatalogueResource {
            id: "data".into(),
            name: "Official data".into(),
            format: "csv".into(),
            url: match source {
                "odp" => "https://open.data.gov.sa/resource.csv",
                "kapsarc" => "https://datasource.kapsarc.org/resource.csv",
                "datasaudi" => "https://api.datasaudi.sa/resource.json",
                "gastat_pubs" => "https://www.stats.gov.sa/documents/resource.xlsx",
                _ => "https://www.mof.gov.sa/resource.csv",
            }
            .into(),
            size: None,
            tabular: true,
        }],
        licence: Some("CC BY 4.0".into()),
        licence_class: LicenceClass::Attribution,
        access: DatasetAccess::File,
        level: CoverageLevel::L1,
        first_seen_at: NOW.into(),
        last_seen_at: NOW.into(),
        removed_at: None,
    }
}

fn persist_records(database: &Database, source: &str, hash: &str, records: &[CatalogueDataset]) {
    catalogue::begin_sync(database, source, NOW).unwrap();
    database
        .with_connection(|connection| {
            connection.execute(
                "INSERT OR IGNORE INTO opendata_snapshots(
                   sha256,connector_id,url,status,content_type,byte_len,payload,retrieved_at,origin
                 ) VALUES(?1,?2,?3,200,'application/json',2,x'7B7D',1,'bundled_seed')",
                params![hash, source, format!("fixture://coverage/{source}/{hash}")],
            )?;
            Ok(())
        })
        .unwrap();
    catalogue::persist_page(database, source, "fixture", hash, NOW, records).unwrap();
    catalogue::complete_sync(
        database,
        source,
        &records
            .iter()
            .map(|record| record.dataset_id.clone())
            .collect(),
        NOW,
    )
    .unwrap();
}

fn raw_long(rows: Vec<Vec<String>>) -> ReadTables {
    ReadTables {
        tables: vec![RawTable {
            sheet: Some("Data".into()),
            rows,
            footnote_rows: Vec::new(),
        }],
        hidden_sheets: Vec::new(),
        encoding: Some("utf-8".into()),
    }
}

#[test]
fn sc1_first_catalogue_sync_exposes_counts_and_import_only_odp() {
    let database = Database::open_reference_in_memory().unwrap();
    sync::seed_static(&database).unwrap();

    let cubes = (0..278)
        .map(|index| {
            serde_json::json!({
                "name": format!("cube-{index:03}"),
                "annotations": {
                    "table_en": format!("Saudi indicator {index}"),
                    "source_name": "General Authority for Statistics (GASTAT)",
                    "topic_en": "Statistics"
                }
            })
        })
        .collect::<Vec<_>>();
    let datasaudi = connectors::datasaudi_catalogue::parse(
        &serde_json::to_vec(&serde_json::json!({"cubes": cubes})).unwrap(),
        NOW,
    )
    .unwrap();
    assert_eq!(datasaudi.len(), 278);
    persist_records(&database, "datasaudi", "sc1-datasaudi", &datasaudi);

    let kapsarc_rows = (0..447)
        .map(|index| {
            serde_json::json!({
                "dataset_id": format!("saudi-{index:03}"),
                "metas": {"default": {
                    "title": format!("Saudi Arabia indicator {index}"),
                    "publisher": "Saudi Central Bank (SAMA)",
                    "keyword": ["Saudi Arabia"]
                }}
            })
        })
        .collect::<Vec<_>>();
    assert_eq!(
        connectors::kapsarc::parse_page(
            &serde_json::to_vec(&serde_json::json!({"results": kapsarc_rows})).unwrap(),
            NOW,
            false,
        )
        .unwrap()
        .len(),
        447
    );

    let statuses = sync::statuses(&database).unwrap();
    let source = |id: &str| statuses.iter().find(|source| source.id == id).unwrap();
    assert_eq!(source("datasaudi").records, 278);
    assert_eq!(source("gastat_pubs").records, 26);
    // A bundled catalogue cannot establish reachability on a new device.
    for portal in ["kapsarc", "odp"] {
        assert_eq!(source(portal).status, "idle");
        assert!(source(portal).last_attempt_at.is_none());
        assert!(source(portal).message.is_none());
    }

    // A subsequent launch must preserve genuine device results and import guidance.
    database.with_connection(|connection| {
        for (id, status, message) in [
            ("kapsarc", "blocked", "Access blocked by robots policy."),
            ("odp", "unreachable", "Import an official catalogue export."),
        ] {
            connection.execute(
                "UPDATE catalogue_sources SET status=?2, message=?3, last_attempt_at=?4 WHERE id=?1",
                params![id, status, message, NOW],
            )?;
        }
        Ok(())
    }).unwrap();
    sync::seed_static(&database).unwrap();
    let statuses = sync::statuses(&database).unwrap();
    let source = |id: &str| statuses.iter().find(|source| source.id == id).unwrap();
    assert_eq!(source("kapsarc").status, "blocked");
    assert_eq!(source("odp").status, "unreachable");
    assert!(source("odp").message.as_deref().unwrap().contains("Import"));
}

#[test]
fn sc2_mortgage_coverage_is_bilingual_and_routes_without_a_model() {
    let reference = Database::open_reference_in_memory().unwrap();
    let mut moj = dataset(
        "odp",
        "mortgage-deeds",
        "moj",
        "Ministry of Justice",
        "Mortgage deed transactions",
        Some("معاملات صكوك الرهن العقاري"),
    );
    moj.access = DatasetAccess::ImportOnly;
    let sama = dataset(
        "kapsarc",
        "mortgage-credit",
        "sama",
        "Saudi Central Bank (SAMA)",
        "Bank credit for mortgages",
        Some("الائتمان المصرفي للرهن العقاري"),
    );
    persist_records(&reference, "odp", "sc2-odp", &[moj]);
    persist_records(&reference, "kapsarc", "sc2-kapsarc", &[sama]);

    let primary = Database::open_in_memory().unwrap();
    let thread = threads::create(
        &primary,
        NewThreadInput {
            title: "Coverage".into(),
            kind: ThreadKind::Review,
            scope: "Saudi Arabia".into(),
            period: None,
        },
    )
    .unwrap();
    for query in [
        "What data is there on mortgages?",
        "ما البيانات المتوفرة عن الرهن العقاري؟",
    ] {
        let RoutedInput::Coverage { card } =
            router::route_with_catalogue(&primary, Some(&reference), thread.id, query).unwrap()
        else {
            panic!("{query:?} did not take the deterministic coverage route")
        };
        let ids = card
            .groups
            .iter()
            .flat_map(|group| group.datasets.iter())
            .map(|hit| hit.dataset.dataset_id.as_str())
            .collect::<BTreeSet<_>>();
        assert!(ids.contains("odp:mortgage-deeds"), "{query}");
        assert!(ids.contains("kapsarc:mortgage-credit"), "{query}");
        assert!(
            card.groups
                .iter()
                .flat_map(|group| &group.datasets)
                .all(|hit| hit.dataset.level == CoverageLevel::L1)
        );
    }
}

#[test]
fn sc3_kapsarc_credit_profiles_seventeen_series_with_source_chain() {
    let database = Database::open_reference_in_memory().unwrap();
    let credit = dataset(
        "kapsarc",
        "bank-credit-by-economic-activity-17-sectors",
        "sama",
        "SAMA",
        "Bank Credit by Economic Activity 17 sectors",
        None,
    );
    persist_records(
        &database,
        "kapsarc",
        "sc3-credit",
        std::slice::from_ref(&credit),
    );
    let mut rows = vec![vec![
        "date_object".into(),
        "economic_activity".into(),
        "value".into(),
    ]];
    for month in ["2026-01", "2026-02"] {
        for sector in 0..17 {
            rows.push(vec![
                month.into(),
                if sector == 0 {
                    "Total".into()
                } else {
                    format!("Sector {sector}")
                },
                (1000 + sector).to_string(),
            ]);
        }
    }
    let outcome =
        profile::profile_and_store(&database, &credit, "csv", "sc3-credit", raw_long(rows), NOW)
            .unwrap();
    let columns = &outcome.tables[0].columns;
    assert_eq!(
        columns
            .iter()
            .find(|column| column.key == "date_object")
            .unwrap()
            .kind,
        DatasetColumnKind::Period
    );
    assert_eq!(
        columns
            .iter()
            .find(|column| column.key == "economic_activity")
            .unwrap()
            .kind,
        DatasetColumnKind::Dimension
    );
    assert_eq!(
        columns
            .iter()
            .find(|column| column.key == "value")
            .unwrap()
            .kind,
        DatasetColumnKind::Numeric
    );
    assert!(outcome.series_ids.len() >= 17);
    let answer = fetch::answer(&database, &credit.dataset_id).unwrap();
    assert_eq!(answer.publisher_chain, "SAMA via KAPSARC");
}

#[test]
fn sc4_gastat_bilingual_xlsx_keeps_footnotes_periods_and_all_raw_rows() {
    let database = Database::open_reference_in_memory().unwrap();
    let cpi = dataset(
        "gastat_pubs",
        "cpi-ar-en",
        "gastat",
        "General Authority for Statistics",
        "Consumer Price Index",
        Some("الرقم القياسي لأسعار المستهلك"),
    );
    persist_records(
        &database,
        "gastat_pubs",
        "sc4-cpi",
        std::slice::from_ref(&cpi),
    );
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    sheet.set_name("CPI AR-EN").unwrap();
    sheet.write_string(0, 0, "Period\nالفترة").unwrap();
    sheet
        .write_string(
            0,
            1,
            "Consumer Price Index (2023=100)\nالرقم القياسي لأسعار المستهلك",
        )
        .unwrap();
    sheet.write_string(1, 0, "SEP 2025").unwrap();
    sheet.write_number(1, 1, 110.2).unwrap();
    sheet.write_string(2, 0, "الربع الأول 2024م").unwrap();
    sheet.write_number(2, 1, 105.0).unwrap();
    sheet.write_string(3, 0, "* ملاحظة: provisional").unwrap();
    let bytes = workbook.save_to_buffer().unwrap();
    let read = coverage::readers::xlsx::read(&bytes).unwrap();
    assert_eq!(read.tables[0].footnote_rows, [3]);
    let outcome =
        profile::profile_and_store(&database, &cpi, "xlsx", "sc4-cpi", read, NOW).unwrap();
    assert!(
        outcome.tables[0]
            .columns
            .iter()
            .all(|column| column.label_ar.is_some())
    );
    assert_eq!(outcome.tables[0].unparsed_rows, 0);
    assert!(outcome.tables[0].period_range.is_some());
    let stored_rows: u32 = database
        .with_connection(|connection| {
            connection.query_row(
                "SELECT count(*) FROM dataset_rows WHERE table_id=?1",
                [&outcome.tables[0].table_id],
                |row| row.get(0),
            )
        })
        .unwrap();
    assert_eq!(
        stored_rows, 4,
        "the footnote and every source row remain stored"
    );
}

#[test]
fn sc5_no_derivatives_dataset_is_viewable_but_cannot_enter_a_report() {
    let database = Database::open_reference_in_memory().unwrap();
    let mut restricted = dataset(
        "kapsarc",
        "licensed-view-only",
        "sama",
        "SAMA",
        "Licensed dataset",
        None,
    );
    restricted.licence = Some("CC BY-NC-ND 4.0".into());
    restricted.licence_class = catalogue::classify_licence(restricted.licence.as_deref());
    persist_records(
        &database,
        "kapsarc",
        "sc5-licence",
        std::slice::from_ref(&restricted),
    );
    let answer = fetch::answer(&database, &restricted.dataset_id).unwrap();
    assert_eq!(answer.dataset.licence_class, LicenceClass::NonCommercial);
    assert!(!answer.export_allowed);
}

#[test]
fn sc6_geo_fence_requires_two_launches_and_offers_import() {
    let database = Database::open_reference_in_memory().unwrap();
    assert_eq!(
        reachability::record_timeout(&database, "geo.example", true, "timeout", NOW, "launch-a")
            .unwrap()
            .state,
        HostState::Unknown
    );
    let second = reachability::record_timeout(
        &database,
        "geo.example",
        true,
        "tcp timeout 20s x2",
        "2026-10-06T00:00:00Z",
        "launch-b",
    )
    .unwrap();
    assert_eq!(second.state, HostState::GeoFenced);
    let (message, actions) = reachability::user_message(second.state, false);
    assert!(message.contains("inside Saudi Arabia"));
    assert!(actions.contains(&"Import a file"));
}

#[test]
fn sc7_cpi_value_pass_links_three_publishers_and_surfaces_also_published_by() {
    let database = Database::open_reference_in_memory().unwrap();
    let records = [
        dataset(
            "nsdp",
            "cpi",
            "gastat",
            "GASTAT",
            "Consumer Price Index",
            None,
        ),
        dataset(
            "datasaudi",
            "cpi",
            "gastat",
            "GASTAT",
            "Consumer Price Index",
            None,
        ),
        dataset(
            "gastat_pubs",
            "cpi",
            "gastat",
            "GASTAT",
            "Consumer Price Index",
            None,
        ),
    ];
    for (index, record) in records.iter().enumerate() {
        let hash = format!("sc7-cpi-{index}");
        persist_records(
            &database,
            &record.source_id,
            &hash,
            std::slice::from_ref(record),
        );
        profile::profile_and_store(
            &database,
            record,
            "csv",
            &hash,
            raw_long(vec![
                vec!["Period".into(), "CPI Index (2023=100)".into()],
                vec!["2026-01".into(), "110.24".into()],
                vec!["2026-02".into(), "110.26".into()],
            ]),
            NOW,
        )
        .unwrap();
    }
    assert_eq!(lineage::build_candidates(&database).unwrap(), 3);
    assert_eq!(lineage::compare_values(&database).unwrap(), 3);
    assert!(
        lineage::links(&database)
            .unwrap()
            .iter()
            .all(|link| link.kind == "same_as" && link.evidence == "values")
    );
    let answer = fetch::answer(&database, "gastat_pubs:cpi").unwrap();
    assert_eq!(answer.also_published_by.len(), 2);
}

#[test]
fn sc8_retirement_keeps_catalogue_snapshot_rows_and_series() {
    let database = Database::open_reference_in_memory().unwrap();
    let record = dataset(
        "datasaudi",
        "retired-cube",
        "gastat",
        "GASTAT",
        "Retired indicator",
        None,
    );
    persist_records(
        &database,
        "datasaudi",
        "sc8-retired",
        std::slice::from_ref(&record),
    );
    profile::profile_and_store(
        &database,
        &record,
        "csv",
        "sc8-retired",
        raw_long(vec![
            vec!["Period".into(), "Value".into()],
            vec!["2025".into(), "1".into()],
        ]),
        NOW,
    )
    .unwrap();
    catalogue::complete_sync(&database, "datasaudi", &BTreeSet::new(), "2026-10-12").unwrap();
    assert_eq!(
        catalogue::get(&database, &record.dataset_id)
            .unwrap()
            .unwrap()
            .removed_at
            .as_deref(),
        Some("2026-10-12")
    );
    database
        .with_connection(|connection| {
            let snapshots: u32 = connection.query_row(
                "SELECT count(*) FROM catalogue_snapshots WHERE source_id='datasaudi'",
                [],
                |row| row.get(0),
            )?;
            let tables: u32 = connection.query_row(
                "SELECT count(*) FROM dataset_tables WHERE dataset_id=?1",
                [&record.dataset_id],
                |row| row.get(0),
            )?;
            let series: u32 = connection.query_row(
                "SELECT count(*) FROM pack_series WHERE json_extract(notes_json,'$.datasetId')=?1",
                [&record.dataset_id],
                |row| row.get(0),
            )?;
            assert_eq!((snapshots, tables, series), (1, 1, 1));
            Ok(())
        })
        .unwrap();
}

#[tokio::test]
async fn sc9_dataset_and_coverage_answers_never_stick_when_offline() {
    let database = Arc::new(Database::open_reference_in_memory().unwrap());
    let mut record = dataset(
        "odp",
        "offline-mortgages",
        "moj",
        "Ministry of Justice",
        "Mortgage deed transactions",
        Some("معاملات صكوك الرهن العقاري"),
    );
    record.access = DatasetAccess::ImportOnly;
    persist_records(
        &database,
        "odp",
        "sc9-offline",
        std::slice::from_ref(&record),
    );
    let card = search::coverage_for(&database, "mortgages", false).unwrap();
    assert!(card.dataset_count >= 1);
    assert!(!card.groups.is_empty());
    let http = HttpClient::new(database.clone()).unwrap();
    let outcome = fetch::fetch_dataset(&database, &http, &record.dataset_id, None, true)
        .await
        .unwrap();
    let DatasetFetchOutcome::Blocked { import_hint, .. } = outcome else {
        panic!("offline import-only data must produce an actionable block")
    };
    assert!(!import_hint.message.is_empty());
    assert!(import_hint.accepted_formats.contains(&"csv".to_owned()));
    assert!(import_hint.official_url.is_some());
}

#[test]
fn sc10_register_and_verifier_cover_every_shipped_host() {
    let entries = coverage::register::entries();
    assert_eq!(entries.len(), 75);
    assert!(entries.iter().all(|entry| {
        !entry.hosts.is_empty()
            && !entry.routes.is_empty()
            && !entry.observed.date.is_empty()
            && !entry.observed.evidence.is_empty()
    }));
    let xtask = include_str!("../../xtask/src/main.rs");
    assert!(xtask.contains("discover-archive"));
    assert!(xtask.contains("saudi-record [--geo]"));
    assert!(xtask.contains("target/saudi-verify.json"));
    assert!(
        xtask.contains(
            "| Source | Host | Registered state | Observed now | robots.txt | Evidence |"
        )
    );
}
