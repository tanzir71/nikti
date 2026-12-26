use std::{
    fs,
    path::{Path, PathBuf},
};

use nikti_lib::{
    contracts::{
        AnswerChartKind, EvidenceCard, GroundedAnswer, NewThreadInput, RoutedInput, ThreadKind,
    },
    coverage::{
        CatalogueDataset, CatalogueResource, CoverageLevel, DatasetAccess, LicenceClass, catalogue,
    },
    index::database::Database,
    llm::preflight::{InferenceManager, InferenceState},
    runtime::grounding,
    skills,
};
use serde::Deserialize;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

#[path = "harness/never_stuck.rs"]
mod never_stuck;

#[derive(Debug, Deserialize)]
#[serde(tag = "family", rename_all = "snake_case")]
enum Case {
    CoverageRouting {
        id: String,
        query: String,
        expected_route: String,
    },
    Grounding {
        id: String,
        query: String,
        offered: Vec<EvidenceCard>,
        candidate: GroundedAnswer,
        expected: GroundingExpected,
    },
    Chart {
        id: String,
        cards: Vec<EvidenceCard>,
        hint: Option<AnswerChartKind>,
        expected: ChartExpected,
    },
    Selection {
        id: String,
        query: String,
        expected_skill: Option<String>,
        requires_confirmation: bool,
    },
    Skill {
        id: String,
        #[serde(rename = "skillId")]
        skill_id: String,
        query: String,
        fixture: SkillFixture,
        expected: SkillExpected,
    },
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GroundingExpected {
    accepted: u32,
    rejected: u32,
    cited: Vec<String>,
    reasons: Vec<String>,
    live_min_accepted: u32,
    live_max_accepted: u32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChartExpected {
    count: usize,
    first_kind: Option<AnswerChartKind>,
    first_points: Option<usize>,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum SkillFixture {
    PeerTwoPeriods,
    PeerMissingEntity,
    DcfHistoricals,
    VarianceNonClosing,
    AdvancedFinancials,
    PortfolioNonClosing,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SkillExpected {
    #[serde(default)]
    min_rows: usize,
    #[serde(default)]
    gap_keys: Vec<String>,
    #[serde(default)]
    assumptions_blank: bool,
    error_contains: Option<String>,
    #[serde(default)]
    cell_values: Vec<String>,
    #[serde(default)]
    chart_kinds: Vec<AnswerChartKind>,
    #[serde(default)]
    min_provenance: usize,
}

#[test]
fn mock_harness_cases() {
    let cases = load_cases();
    assert!(
        cases.len() >= 70,
        "the harness must keep the handoff's approximately seventy golden cases"
    );
    let coverage_fixture = coverage_routing_fixture();
    for case in cases {
        match case {
            Case::CoverageRouting {
                id,
                query,
                expected_route,
            } => {
                let routed = nikti_lib::runtime::router::route_with_catalogue(
                    &coverage_fixture.0,
                    Some(&coverage_fixture.1),
                    coverage_fixture.2,
                    &query,
                )
                .unwrap_or_else(|error| panic!("{id}: routing failed: {error}"));
                let actual = match routed {
                    RoutedInput::Coverage { .. } => "coverage",
                    RoutedInput::Dataset { .. } | RoutedInput::DatasetChoice { .. } => {
                        "dataset_or_choice"
                    }
                    RoutedInput::Question { .. } => "question",
                    RoutedInput::Terminal { .. } => "terminal",
                    RoutedInput::Skill { .. } | RoutedInput::SkillChoice { .. } => "skill",
                    RoutedInput::Surveillance { .. } => "surveillance",
                };
                assert_eq!(actual, expected_route, "{id}: {query}");
            }
            Case::Grounding {
                id,
                offered,
                candidate,
                expected,
                ..
            } => {
                let outcome = grounding::verify(&candidate, &offered);
                assert_eq!(
                    outcome.answer.coverage.claims_accepted, expected.accepted,
                    "{id}"
                );
                assert_eq!(
                    outcome.answer.coverage.claims_rejected, expected.rejected,
                    "{id}"
                );
                let cited = outcome
                    .answer
                    .cards
                    .iter()
                    .map(|card| card.id.clone())
                    .collect::<Vec<_>>();
                assert_eq!(cited, expected.cited, "{id}");
                for reason in expected.reasons {
                    assert!(
                        outcome
                            .answer
                            .coverage
                            .rejection_reasons
                            .iter()
                            .any(|actual| actual == &reason),
                        "{id}: missing {reason:?}"
                    );
                }
            }
            Case::Chart {
                id,
                cards,
                hint,
                expected,
            } => {
                let answer: GroundedAnswer = serde_json::from_value(serde_json::json!({
                    "claims": [], "cards": [], "charts": [], "unsupported": [], "coverage": {}
                }))
                .expect("empty answer fixture is valid");
                let charts = grounding::suggest_charts(&answer, &cards, hint);
                assert_eq!(charts.len(), expected.count, "{id}");
                assert_eq!(
                    charts.first().map(|chart| chart.kind()),
                    expected.first_kind,
                    "{id}"
                );
                if let Some(points) = expected.first_points {
                    assert_eq!(
                        charts
                            .first()
                            .and_then(|chart| chart.series().first())
                            .map(|series| series.points.len()),
                        Some(points),
                        "{id}"
                    );
                }
            }
            Case::Selection {
                id,
                query,
                expected_skill,
                requires_confirmation,
            } => {
                let selected = skills::select::select(&query);
                if let Some(expected_skill) = expected_skill {
                    assert_eq!(
                        selected.skill_id.as_deref(),
                        Some(expected_skill.as_str()),
                        "{id}"
                    );
                } else {
                    assert!(
                        !selected.alternatives.is_empty(),
                        "{id}: expected ranked alternatives"
                    );
                }
                assert_eq!(
                    selected.requires_confirmation, requires_confirmation,
                    "{id}"
                );
            }
            Case::Skill {
                id,
                skill_id,
                query,
                fixture,
                expected,
            } => run_skill_case(&id, &skill_id, &query, fixture, expected),
        }
    }
}

fn coverage_routing_fixture() -> (Database, Database, Uuid) {
    let primary = Database::open_in_memory().expect("coverage primary fixture opens");
    let reference = Database::open_reference_in_memory().expect("coverage reference fixture opens");
    let thread = nikti_lib::runtime::threads::create(
        &primary,
        NewThreadInput {
            title: "Coverage routing".into(),
            kind: ThreadKind::Review,
            scope: "Saudi Arabia".into(),
            period: None,
        },
    )
    .expect("coverage routing thread is created");
    let now = "2026-10-05";
    let rows = [
        CatalogueDataset {
            dataset_id: "odp:mortgage-deeds".into(),
            source_id: "odp".into(),
            native_id: "mortgage-deeds".into(),
            publisher_id: Some("moj".into()),
            publisher_name_en: Some("Ministry of Justice".into()),
            publisher_name_ar: Some("وزارة العدل".into()),
            title_en: Some("Mortgage deed transactions and housing finance".into()),
            title_ar: Some("معاملات صكوك الرهن العقاري والتمويل السكني".into()),
            description_en: Some("Quarterly Saudi real-estate mortgage data".into()),
            description_ar: Some("بيانات الرهن العقاري في السعودية".into()),
            categories: vec!["Justice and housing".into()],
            tags: vec![
                "mortgage".into(),
                "deeds".into(),
                "الرهن".into(),
                "الإسكان".into(),
            ],
            frequency: "quarterly".into(),
            time_coverage: None,
            updated_at: Some(now.into()),
            resources: vec![CatalogueResource {
                id: "csv".into(),
                name: "CSV".into(),
                format: "csv".into(),
                url: "https://open.data.gov.sa/mortgages.csv".into(),
                size: None,
                tabular: true,
            }],
            licence: None,
            licence_class: LicenceClass::Unknown,
            access: DatasetAccess::ImportOnly,
            level: CoverageLevel::L1,
            first_seen_at: now.into(),
            last_seen_at: now.into(),
            removed_at: None,
        },
        CatalogueDataset {
            dataset_id: "kapsarc:bank-credit".into(),
            source_id: "kapsarc".into(),
            native_id: "bank-credit".into(),
            publisher_id: Some("sama".into()),
            publisher_name_en: Some("Saudi Central Bank (SAMA)".into()),
            publisher_name_ar: Some("البنك المركزي السعودي".into()),
            title_en: Some("Bank credit, mortgages, insurance and inflation".into()),
            title_ar: Some("الائتمان المصرفي والرهن والتأمين والتضخم".into()),
            description_en: Some("Saudi monetary and financial indicators".into()),
            description_ar: Some("مؤشرات مالية ونقدية سعودية".into()),
            categories: vec!["Finance".into()],
            tags: vec![
                "credit".into(),
                "mortgage".into(),
                "insurance".into(),
                "inflation".into(),
                "ائتمان".into(),
                "تأمين".into(),
            ],
            frequency: "monthly".into(),
            time_coverage: None,
            updated_at: Some(now.into()),
            resources: vec![],
            licence: None,
            licence_class: LicenceClass::Unknown,
            access: DatasetAccess::ImportOnly,
            level: CoverageLevel::L1,
            first_seen_at: now.into(),
            last_seen_at: now.into(),
            removed_at: None,
        },
    ];
    for (source, hash, records) in [
        ("odp", "harness-odp", &rows[..1]),
        ("kapsarc", "harness-kapsarc", &rows[1..]),
    ] {
        catalogue::begin_sync(&reference, source, now).unwrap();
        reference.with_connection(|connection| connection.execute(
            "INSERT INTO opendata_snapshots(sha256,connector_id,url,status,content_type,byte_len,payload,retrieved_at,origin) VALUES(?1,?2,?3,200,'application/json',2,x'7B7D',1,'bundled_seed')",
            rusqlite::params![hash,source,format!("fixture://{source}")],
        ).map(|_| ())).unwrap();
        catalogue::persist_page(&reference, source, "routing", hash, now, records).unwrap();
        catalogue::complete_sync(
            &reference,
            source,
            &records.iter().map(|row| row.dataset_id.clone()).collect(),
            now,
        )
        .unwrap();
    }
    (primary, reference, thread.id)
}

#[tokio::test]
#[ignore = "requires a configured live local OpenAI-compatible endpoint"]
async fn live_grounding_eval() {
    let database = Database::open_in_memory().expect("evaluation database opens");
    let inference = InferenceManager::from_environment();
    let status = inference.refresh(&database).await;
    assert_eq!(status.state, InferenceState::Ready, "{}", status.message);
    let runs = std::env::var(nikti_lib::setting_name!("EVAL_RUNS"))
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(5)
        .max(1);
    for case in load_cases() {
        let Case::Grounding {
            id,
            query,
            offered,
            expected,
            ..
        } = case
        else {
            continue;
        };
        let mut passed = 0_usize;
        for _ in 0..runs {
            let composed = grounding::compose_grounded_answer(
                &inference,
                &database,
                Uuid::nil(),
                &query,
                &offered,
                &CancellationToken::new(),
            )
            .await;
            let Ok(composed) = composed else { continue };
            let verified = grounding::verify(&composed, &offered);
            let accepted = verified.answer.coverage.claims_accepted;
            if accepted >= expected.live_min_accepted && accepted <= expected.live_max_accepted {
                passed += 1;
            }
        }
        let rate = passed as f64 / runs as f64;
        println!("{id}: {passed}/{runs} ({:.0}%)", rate * 100.0);
        let required_rate = if expected.live_max_accepted == 0 {
            1.0
        } else {
            0.9
        };
        assert!(
            rate >= required_rate,
            "{id} fell below the {:.0}% live gate",
            required_rate * 100.0
        );
    }
}

fn load_cases() -> Vec<Case> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/harness/cases");
    let mut files = Vec::new();
    visit(&root, &mut files);
    files.sort();
    files
        .into_iter()
        .flat_map(|path| {
            let bytes =
                fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
            let value: serde_json::Value = serde_json::from_slice(&bytes)
                .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
            if value.is_array() {
                serde_json::from_value::<Vec<Case>>(value)
                    .unwrap_or_else(|error| panic!("{}: {error}", path.display()))
            } else {
                vec![
                    serde_json::from_value::<Case>(value)
                        .unwrap_or_else(|error| panic!("{}: {error}", path.display())),
                ]
            }
        })
        .collect()
}

fn visit(directory: &Path, files: &mut Vec<PathBuf>) {
    for entry in
        fs::read_dir(directory).unwrap_or_else(|error| panic!("{}: {error}", directory.display()))
    {
        let path = entry.expect("case directory entry is readable").path();
        if path.is_dir() {
            visit(&path, files);
        } else if path
            .extension()
            .is_some_and(|extension| extension == "json")
        {
            files.push(path);
        }
    }
}

fn run_skill_case(
    id: &str,
    skill_id: &str,
    query: &str,
    fixture: SkillFixture,
    expected: SkillExpected,
) {
    let database = Database::open_in_memory().expect("skill fixture database opens");
    let thread = nikti_lib::runtime::threads::create(
        &database,
        nikti_lib::contracts::NewThreadInput {
            title: id.into(),
            kind: nikti_lib::contracts::ThreadKind::Terminal,
            scope: "portfolio".into(),
            period: None,
        },
    )
    .expect("skill fixture thread is created");
    database
        .with_connection(|connection| {
            connection.execute_batch(
                "INSERT INTO entities (id, kind, canonical_name, aliases, in_portfolio)
                 VALUES ('alpha', 'company', 'Alpha', '[]', 1),
                        ('beta', 'company', 'Beta', '[]', 1),
                        ('gamma', 'company', 'Gamma', '[]', 1);
                 INSERT INTO documents (id, source, backend_record_id, content_hash, fetched_at)
                 VALUES ('doc', 'local', 'fixture-record', 'fixture-hash', 1);",
            )?;
            let facts: &[(&str, &str, &str, &str)] = match fixture {
                SkillFixture::PeerTwoPeriods | SkillFixture::PeerMissingEntity => &[
                    ("alpha", "revenue", "FY2023", "100"),
                    ("alpha", "revenue", "FY2024", "125"),
                    ("beta", "revenue", "FY2023", "80"),
                    ("beta", "revenue", "FY2024", "120"),
                ],
                SkillFixture::DcfHistoricals => &[
                    ("alpha", "revenue", "FY2022", "80"),
                    ("alpha", "revenue", "FY2023", "100"),
                    ("alpha", "net_income", "FY2023", "20"),
                ],
                SkillFixture::VarianceNonClosing => &[
                    ("alpha", "revenue", "FY2023", "100"),
                    ("alpha", "revenue", "FY2024", "125"),
                    ("alpha", "driver_price", "FY2024", "15"),
                    ("alpha", "driver_volume", "FY2024", "9"),
                ],
                SkillFixture::PortfolioNonClosing => &[
                    ("alpha", "revenue", "FY2024", "125"),
                ],
                SkillFixture::AdvancedFinancials => &[
                    ("alpha", "revenue", "FY2022", "80"),
                    ("alpha", "revenue", "FY2023", "100"),
                    ("alpha", "revenue", "FY2024", "125"),
                    ("alpha", "net_income", "FY2022", "8"),
                    ("alpha", "net_income", "FY2023", "12"),
                    ("alpha", "net_income", "FY2024", "20"),
                    ("alpha", "total_assets", "FY2022", "100"),
                    ("alpha", "total_assets", "FY2023", "120"),
                    ("alpha", "total_assets", "FY2024", "150"),
                    ("alpha", "total_equity", "FY2022", "50"),
                    ("alpha", "total_equity", "FY2023", "60"),
                    ("alpha", "total_equity", "FY2024", "75"),
                    ("alpha", "pretax_income", "FY2023", "15"),
                    ("alpha", "pretax_income", "FY2024", "25"),
                    ("alpha", "ebit", "FY2023", "18"),
                    ("alpha", "ebit", "FY2024", "30"),
                    ("alpha", "accounts_receivable", "FY2023", "14"),
                    ("alpha", "accounts_receivable", "FY2024", "20"),
                    ("alpha", "inventory", "FY2023", "18"),
                    ("alpha", "inventory", "FY2024", "21"),
                    ("alpha", "accounts_payable", "FY2023", "10"),
                    ("alpha", "accounts_payable", "FY2024", "12"),
                    ("alpha", "cost_of_goods_sold", "FY2023", "60"),
                    ("alpha", "cost_of_goods_sold", "FY2024", "75"),
                    ("alpha", "operating_cash_flow", "FY2023", "10"),
                    ("alpha", "operating_cash_flow", "FY2024", "18"),
                    ("alpha", "capital_expenditure", "FY2023", "-12"),
                    ("alpha", "capital_expenditure", "FY2024", "-20"),
                    ("alpha", "current_assets", "FY2024", "45"),
                    ("alpha", "current_liabilities", "FY2024", "40"),
                    ("alpha", "driver_price", "FY2024", "15"),
                    ("alpha", "driver_volume", "FY2024", "10"),
                    ("alpha", "segment:Retail:revenue", "FY2023", "60"),
                    ("alpha", "segment:Retail:revenue", "FY2024", "70"),
                    ("alpha", "segment:Wholesale:revenue", "FY2023", "40"),
                    ("alpha", "segment:Wholesale:revenue", "FY2024", "55"),
                ],
            };
            for (index, (entity, metric, period, value)) in facts.iter().enumerate() {
                connection.execute(
                    "INSERT INTO facts (
                       backend_record_id, company_id, metric, period, value, unit,
                       source_document_id, source_page, source_bbox, fetched_at,
                       adapter_id, adapter_version
                     ) VALUES (?1, ?2, ?3, ?4, ?5, 'SAR', 'doc', 1, '{}', 1, 'fixture', 'v1')",
                    rusqlite::params![format!("record-{index}"), entity, metric, period, value],
                )?;
            }
            if matches!(fixture, SkillFixture::AdvancedFinancials | SkillFixture::PortfolioNonClosing) {
                connection.execute(
                    "INSERT INTO chunks (
                       document_id, ordinal, text, page, bbox, section, content_hash
                     ) VALUES (
                       'doc', 0,
                       'CEO: Revenue reached 125 in FY2024.\nCFO: Cash conversion improved.',
                       1, '{\"x1\":10.0,\"y1\":20.0,\"x2\":180.0,\"y2\":36.0}',
                       'Results', 'chunk-results'
                     )",
                    [],
                )?;
                connection.execute_batch(
                    "INSERT INTO chunks (
                       document_id, ordinal, text, page, bbox, section, content_hash
                     ) VALUES
                       ('doc', 1, 'Metric    FY2023    FY2024', 2,
                        '{\"x1\":10.0,\"y1\":20.0,\"x2\":180.0,\"y2\":30.0}',
                        'Financial table', 'chunk-table-header'),
                       ('doc', 2, 'Revenue   100       125', 2,
                        '{\"x1\":10.0,\"y1\":34.0,\"x2\":180.0,\"y2\":44.0}',
                        'Financial table', 'chunk-table-row');",
                )?;
                connection.execute(
                    "INSERT INTO thread_documents (thread_id, document_id, attached_at)
                     VALUES (?1, 'doc', 1)",
                    [thread.id.to_string()],
                )?;
                let second_weight = if matches!(fixture, SkillFixture::PortfolioNonClosing) {
                    "0.5"
                } else {
                    "0.4"
                };
                for (target, weight) in [("beta", "0.6"), ("gamma", second_weight)] {
                    connection.execute(
                        "INSERT INTO edges (
                           src, dst, kind, period, value, unit, confidence, extraction_method,
                           backend_record_id, source_document_id, source_page, source_bbox, fetched_at
                         ) VALUES (
                           'alpha', ?1, 'holding', 'FY2024', ?2, 'share', 1.0, 'deterministic',
                           ?3, 'doc', 1,
                           '{\"x1\":10.0,\"y1\":20.0,\"x2\":180.0,\"y2\":36.0}', 1
                         )",
                        rusqlite::params![target, weight, format!("holding-{target}")],
                    )?;
                }
            }
            if matches!(fixture, SkillFixture::AdvancedFinancials) {
                let message_id = Uuid::new_v4();
                let grounding = serde_json::json!({
                    "claims": [],
                    "cards": [
                        {
                            "id": "E1", "kind": "fact", "label": "Alpha revenue source A",
                            "summary": "Alpha revenue {V1}", "values": {"V1": "125"},
                            "seriesKey": {"entityId":"alpha","entityName":"Alpha","metric":"revenue","period":"FY2024","periodOrdinal":32399,"unit":"SAR"},
                            "citation": null, "sourceKind": "derived", "asOf": "1970-01-01T00:00:01Z",
                            "confidence": 1.0, "usedBy": []
                        },
                        {
                            "id": "E2", "kind": "fact", "label": "Alpha revenue source B",
                            "summary": "Alpha revenue {V2}", "values": {"V2": "126"},
                            "seriesKey": {"entityId":"alpha","entityName":"Alpha","metric":"revenue","period":"FY2024","periodOrdinal":32399,"unit":"SAR"},
                            "citation": {"document_id":"doc","backend_record_id":"fixture-record","page":1,"bbox":{"x1":10.0,"y1":20.0,"x2":180.0,"y2":36.0},"record_as_of":"1970-01-01T00:00:01Z"},
                            "sourceKind": "local_document", "asOf": "1970-01-01T00:00:01Z",
                            "confidence": 1.0, "usedBy": []
                        }
                    ],
                    "charts": [], "unsupported": [], "coverage": {}
                });
                connection.execute(
                    "INSERT INTO thread_messages (id, thread_id, ordinal, role, content, created_at)
                     VALUES (?1, ?2, 0, 'assistant', 'fixture', 1)",
                    rusqlite::params![message_id.to_string(), thread.id.to_string()],
                )?;
                connection.execute(
                    "INSERT INTO thread_message_grounding (message_id, grounding, created_at)
                     VALUES (?1, ?2, 1)",
                    rusqlite::params![message_id.to_string(), grounding.to_string()],
                )?;
            }
            Ok(())
        })
        .expect("skill fixture is seeded");
    let plan = skills::plan::plan(&database, thread.id, skill_id, query)
        .expect("skill fixture plan is valid");
    let resolved = skills::resolve::resolve(&database, &plan);
    if let Some(fragment) = expected.error_contains {
        let error = resolved.expect_err("adversarial skill case must fail");
        assert!(error.to_string().contains(&fragment), "{id}: {error}");
        return;
    }
    let dataset = resolved.unwrap_or_else(|error| panic!("{id}: {error}"));
    assert!(dataset.rows.len() >= expected.min_rows, "{id}");
    assert!(
        dataset.provenance.len() >= expected.min_provenance,
        "{id}: expected at least {} provenance cards, found {}",
        expected.min_provenance,
        dataset.provenance.len()
    );
    for key in expected.gap_keys {
        assert!(
            dataset.gaps.iter().any(|gap| gap.key == key),
            "{id}: missing gap {key}"
        );
    }
    if expected.assumptions_blank {
        let assumptions = dataset.rows.iter().filter(|row| {
            matches!(row.last(), Some(nikti_lib::contracts::CellValue::Text { value }) if value == "assumption")
        }).collect::<Vec<_>>();
        assert!(!assumptions.is_empty(), "{id}: no assumption rows");
        assert!(assumptions.iter().all(|row| {
            matches!(row.get(3), Some(nikti_lib::contracts::CellValue::Text { value }) if value.is_empty())
        }), "{id}: an assumption was populated");
    }
    let values = dataset
        .rows
        .iter()
        .flatten()
        .filter_map(|cell| match cell {
            nikti_lib::contracts::CellValue::Exact { value, .. }
            | nikti_lib::contracts::CellValue::Derived { value, .. }
            | nikti_lib::contracts::CellValue::Text { value } => Some(value.as_str()),
            nikti_lib::contracts::CellValue::Missing { .. } => None,
        })
        .collect::<Vec<_>>();
    for expected_value in expected.cell_values {
        assert!(
            values.iter().any(|value| **value == expected_value),
            "{id}: missing cell value {expected_value:?}"
        );
    }
    let chart_kinds = dataset
        .charts
        .iter()
        .map(|chart| chart.kind())
        .collect::<Vec<_>>();
    for expected_kind in expected.chart_kinds {
        assert!(
            chart_kinds.contains(&expected_kind),
            "{id}: missing chart kind {expected_kind:?}"
        );
    }
}
