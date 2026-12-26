use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    time::{Duration, Instant},
};

use chrono::{TimeZone, Utc};
use nikti_lib::{
    contracts::{
        ActionOutcome, BBox, Citation, EvidenceCard, EvidenceKind, FollowUpAction, FollowUpAnchor,
        FollowUpEvent, FollowUpReadiness, GroundedAnswer, GroundingCoverage, NewThreadInput,
        QuestionMode, ResponseContext, SeriesKey, SourceKind, ThreadKind, ThreadMessageRole,
    },
    index::{database::Database, sample},
    opendata::{FetchReceipt, FetchReport, FetchStatus, NextAction},
    runtime::{follow_ups, paste, threads},
};
use rusqlite::{OptionalExtension, params};

const MAX_DEPTH: u8 = 4;

#[derive(Debug, Clone, Copy)]
enum FixtureData {
    Empty,
    Watchlist,
    Pasted,
    Sample,
    Portfolio,
    HistoryHeavy,
}

#[derive(Debug, Clone, Copy)]
struct AvailabilityFixture {
    name: &'static str,
    data: FixtureData,
    online: bool,
    connectors: bool,
    model_ready: bool,
}

const FIXTURES: [AvailabilityFixture; 7] = [
    AvailabilityFixture {
        name: "fresh_offline",
        data: FixtureData::Empty,
        online: false,
        connectors: false,
        model_ready: false,
    },
    AvailabilityFixture {
        name: "fresh_online",
        data: FixtureData::Empty,
        online: true,
        connectors: true,
        model_ready: false,
    },
    AvailabilityFixture {
        name: "watchlist_only",
        data: FixtureData::Watchlist,
        online: true,
        connectors: true,
        model_ready: true,
    },
    AvailabilityFixture {
        name: "pasted_only",
        data: FixtureData::Pasted,
        online: false,
        connectors: false,
        model_ready: false,
    },
    AvailabilityFixture {
        name: "sample",
        data: FixtureData::Sample,
        online: false,
        connectors: false,
        model_ready: true,
    },
    AvailabilityFixture {
        name: "portfolio",
        data: FixtureData::Portfolio,
        online: true,
        connectors: true,
        model_ready: true,
    },
    AvailabilityFixture {
        name: "history_heavy",
        data: FixtureData::HistoryHeavy,
        online: true,
        connectors: true,
        model_ready: true,
    },
];

#[derive(Clone)]
struct WalkState {
    depth: u8,
    anchor: FollowUpAnchor,
    produced_by: Option<FollowUpAction>,
}

#[test]
fn never_stuck_walk() {
    let mut timings = Vec::new();
    let mut executed = 0_usize;
    for fixture in FIXTURES {
        let temp = tempfile::tempdir().expect("fixture directory is created");
        let database = Database::open_in_memory().expect("fixture database opens");
        let thread = threads::create(
            &database,
            NewThreadInput {
                title: fixture.name.into(),
                kind: ThreadKind::Review,
                scope: "fixture".into(),
                period: None,
            },
        )
        .expect("fixture thread is created");
        seed_fixture(&database, temp.path(), thread.id, fixture);
        let question = seed_question(&database, thread.id, fixture.name, !fixture.online);

        let mut queue = VecDeque::from([
            WalkState {
                depth: 0,
                anchor: FollowUpAnchor::Start,
                produced_by: None,
            },
            WalkState {
                depth: 0,
                anchor: FollowUpAnchor::Message {
                    message_id: question,
                },
                produced_by: None,
            },
        ]);
        let mut visited = BTreeSet::new();
        while let Some(state) = queue.pop_front() {
            let state_key = serde_json::to_string(&state.anchor).unwrap();
            if !visited.insert(state_key) {
                continue;
            }
            let started = Instant::now();
            let planned = follow_ups::plan_and_store(&database, Some(thread.id), &state.anchor)
                .unwrap_or_else(|error| panic!("{}: planning failed: {error}", fixture.name));
            timings.push(started.elapsed());
            assert_anchor_invariant(fixture.name, &planned, state.produced_by.as_ref());
            if let FollowUpAnchor::Message { message_id } = state.anchor {
                assert_eq!(
                    follow_ups::load_message(&database, message_id).unwrap(),
                    planned,
                    "{}: the persisted anchor snapshot differed after reload",
                    fixture.name
                );
            }

            for item in planned
                .iter()
                .filter(|item| matches!(item.readiness, FollowUpReadiness::Ready { .. }))
            {
                follow_ups::record_event(
                    &database,
                    &item.id,
                    Some(thread.id),
                    FollowUpEvent::Clicked,
                )
                .expect("click event is recorded");
                let outcome =
                    follow_ups::run_for_evaluation(&database, temp.path(), thread.id, &item.id)
                        .unwrap_or_else(|error| {
                            panic!(
                                "{}: Ready action {} failed: {error}",
                                fixture.name, item.label
                            )
                        });
                executed += 1;
                accept_outcome(fixture.name, state.depth, &item.action, outcome, &mut queue);
            }
        }
    }

    let walk_p95 = percentile_95(&mut timings);
    assert!(
        walk_p95 <= Duration::from_millis(40),
        "never-stuck walk plan p95 was {walk_p95:?}"
    );
    let loaded_p95 = loaded_plan_p95();
    assert!(
        loaded_p95 <= Duration::from_millis(40),
        "10k-fact/200-document plan p95 was {loaded_p95:?}"
    );
    println!(
        "never-stuck: {} fixtures, {executed} Ready actions, walk p95 {walk_p95:?}, loaded p95 {loaded_p95:?}",
        FIXTURES.len()
    );
}

fn assert_anchor_invariant(
    fixture: &str,
    planned: &[nikti_lib::contracts::FollowUp],
    produced_by: Option<&FollowUpAction>,
) {
    assert!(planned.len() >= 2, "{fixture}: fewer than two follow-ups");
    assert!(
        planned
            .iter()
            .any(|item| matches!(item.readiness, FollowUpReadiness::Ready { .. })),
        "{fixture}: no Ready follow-up"
    );
    assert!(
        matches!(planned[0].readiness, FollowUpReadiness::Ready { .. }),
        "{fixture}: primary follow-up is not Ready"
    );
    let mut labels = BTreeSet::new();
    for item in planned {
        assert!(
            labels.insert(item.label.to_lowercase()),
            "{fixture}: duplicate follow-up label {:?}",
            item.label
        );
        assert_ne!(
            produced_by,
            Some(&item.action),
            "{fixture}: producing action was immediately repeated"
        );
    }
}

fn accept_outcome(
    fixture: &str,
    depth: u8,
    action: &FollowUpAction,
    outcome: ActionOutcome,
    queue: &mut VecDeque<WalkState>,
) {
    match outcome {
        ActionOutcome::Navigate { .. } | ActionOutcome::Next { .. } => {}
        ActionOutcome::Turn { turn } => {
            let cited = turn
                .assistant
                .grounding
                .as_ref()
                .is_some_and(|answer| !answer.cards.is_empty());
            assert!(
                cited || turn.assistant.follow_ups.len() >= 2,
                "{fixture}: Ready turn produced neither cited evidence nor a never-stuck gap"
            );
            if depth < MAX_DEPTH {
                queue.push_back(WalkState {
                    depth: depth + 1,
                    anchor: FollowUpAnchor::Message {
                        message_id: turn.assistant.id,
                    },
                    produced_by: Some(action.clone()),
                });
            }
        }
        ActionOutcome::Terminal { block } => {
            assert!(
                !block.citations.is_empty() || !block.follow_ups.is_empty(),
                "{fixture}: Ready terminal action produced no evidence or gap"
            );
            if depth < MAX_DEPTH {
                queue.push_back(WalkState {
                    depth: depth + 1,
                    anchor: FollowUpAnchor::TerminalBlock { block_id: block.id },
                    produced_by: Some(action.clone()),
                });
            }
        }
        ActionOutcome::Artifacts { artifacts } => {
            assert!(
                !artifacts.is_empty(),
                "{fixture}: document action made no artifact"
            );
            if depth < MAX_DEPTH {
                queue.extend(artifacts.into_iter().map(|artifact| WalkState {
                    depth: depth + 1,
                    anchor: FollowUpAnchor::Artifact {
                        artifact_id: artifact.id,
                    },
                    produced_by: Some(action.clone()),
                }));
            }
        }
        ActionOutcome::Run { run } => {
            assert!(!run.steps.is_empty(), "{fixture}: run action made no steps");
            if depth < MAX_DEPTH {
                queue.extend(run.steps.into_iter().map(|step| WalkState {
                    depth: depth + 1,
                    anchor: FollowUpAnchor::RunStep { step_id: step.id },
                    produced_by: Some(action.clone()),
                }));
            }
        }
        ActionOutcome::PlanToConfirm { .. } | ActionOutcome::DatasetFetched { .. } => {
            // Both outcomes open a typed confirmation/status surface in the app.
        }
        ActionOutcome::Unavailable { message } => {
            panic!("{fixture}: Ready action returned unavailable: {message}")
        }
    }
}

fn seed_fixture(
    database: &Database,
    app_data_dir: &std::path::Path,
    thread_id: uuid::Uuid,
    fixture: AvailabilityFixture,
) {
    database
        .with_connection(|connection| {
            connection.execute(
                "INSERT INTO app_metadata(key,value) VALUES(?1,?2)",
                params![
                    format!("harness:{}", fixture.name),
                    serde_json::json!({
                        "online": fixture.online,
                        "connectors": fixture.connectors,
                        "modelReady": fixture.model_ready,
                    })
                    .to_string()
                ],
            )?;
            Ok(())
        })
        .expect("fixture flags are stored");
    match fixture.data {
        FixtureData::Empty => {}
        FixtureData::Watchlist => database
            .with_connection(|connection| {
                connection.execute_batch(
                    "INSERT INTO entities(id,kind,canonical_name,aliases,external_ids,in_portfolio)
                     VALUES('watch-alpha','company','Watch Alpha','[]','{}',0),
                           ('watch-beta','company','Watch Beta','[]','{}',0),
                           ('watch-gamma','company','Watch Gamma','[]','{}',0);",
                )
            })
            .expect("watchlist fixture is seeded"),
        FixtureData::Pasted => {
            paste::import(
                database,
                app_data_dir,
                thread_id,
                "Metric\tFY2022\tFY2023\tFY2024\nRevenue\t10\t12\t15\nMargin\t20\t21\t22".into(),
                vec![
                    vec![
                        "Metric".into(),
                        "FY2022".into(),
                        "FY2023".into(),
                        "FY2024".into(),
                    ],
                    vec!["Revenue".into(), "10".into(), "12".into(), "15".into()],
                    vec!["Margin".into(), "20".into(), "21".into(), "22".into()],
                ],
                None,
            )
            .expect("pasted fixture is seeded");
        }
        FixtureData::Sample => database
            .with_connection(|connection| sample::seed(connection))
            .expect("sample fixture is seeded"),
        FixtureData::Portfolio => seed_portfolio(database),
        FixtureData::HistoryHeavy => {
            database
                .with_connection(|connection| sample::seed(connection))
                .expect("sample-like fixture is seeded");
            seed_history(database);
        }
    }
}

fn seed_portfolio(database: &Database) {
    let now = Utc::now().timestamp();
    database
        .with_connection(|connection| {
            connection.execute_batch(
                "INSERT INTO entities(id,kind,canonical_name,aliases,external_ids,in_portfolio)
                 VALUES('portfolio-alpha','company','Portfolio Alpha','[]','{}',1),
                       ('portfolio-beta','company','Portfolio Beta','[]','{}',1),
                       ('portfolio-gamma','company','Portfolio Gamma','[]','{}',1);
                 INSERT INTO documents(id,source,company_id,relative_path,backend_record_id,content_hash)
                 VALUES('portfolio-workbook','local','portfolio-alpha','portfolio.xlsx','workbook','hash-workbook'),
                       ('portfolio-filing-alpha','local','portfolio-alpha','alpha.pdf','filing-alpha','hash-alpha'),
                       ('portfolio-filing-beta','local','portfolio-beta','beta.pdf','filing-beta','hash-beta');",
            )?;
            for (company, document, value) in [
                ("portfolio-alpha", "portfolio-filing-alpha", "125"),
                ("portfolio-beta", "portfolio-filing-beta", "110"),
                ("portfolio-gamma", "portfolio-workbook", "95"),
            ] {
                connection.execute(
                    "INSERT INTO facts(backend_record_id,company_id,metric,period,value,unit,scale,
                     source_document_id,source_page,source_bbox,fetched_at,adapter_id,adapter_version)
                     VALUES(?1,?2,'revenue','FY2024',?3,'SAR',0,?4,1,'{}',?5,'harness','1')",
                    params![format!("fact-{company}"), company, value, document, now],
                )?;
            }
            Ok(())
        })
        .expect("portfolio fixture is seeded");
}

fn seed_history(database: &Database) {
    let now = Utc::now().timestamp();
    database
        .with_connection(|connection| {
            for day in 0..30_i64 {
                for (sector, entity) in [
                    ("materials", "sample-meridian-materials"),
                    ("logistics", "sample-horizon-logistics"),
                    ("retail", "sample-cedar-retail"),
                ] {
                    connection.execute(
                        "INSERT INTO interest_events(id,entity_id,kind,weight,at)
                         VALUES(?1,?2,?3,'1',?4)",
                        params![
                            format!("history-{day}-{sector}"),
                            entity,
                            format!("view_{sector}"),
                            now - day * 86_400
                        ],
                    )?;
                }
            }
            connection.execute(
                "INSERT OR IGNORE INTO universe_companies(
                   id,symbol,name_en,sector,wikidata_qid,news_query
                 ) VALUES('sample-meridian-materials','SMM','Sample Meridian Materials',
                          'materials','Q1','Sample Meridian Materials')",
                [],
            )?;
            connection.execute(
                "INSERT INTO trend_signals(
                   universe_id,signal,window_end,value,baseline,ratio,snapshot_sha256,source,detail
                 ) VALUES('sample-meridian-materials','pageviews',?1,'240','100','2.4',
                          'harness-snapshot','wikimedia','Recorded harness trend')",
                [now],
            )?;
            Ok(())
        })
        .expect("history-heavy fixture is seeded");
}

fn seed_question(
    database: &Database,
    thread_id: uuid::Uuid,
    fixture: &str,
    offline: bool,
) -> uuid::Uuid {
    threads::append_message(
        database,
        thread_id,
        ThreadMessageRole::User,
        "How is the company performing?",
    )
    .expect("fixture question is stored");
    let card = first_fact_card(database);
    let (message, gap) = if let Some(card) = card {
        threads::append_grounded_message(
            database,
            thread_id,
            "The available source record is shown below.",
            &GroundedAnswer {
                claims: Vec::new(),
                cards: vec![card],
                charts: Vec::new(),
                unsupported: Vec::new(),
                coverage: GroundingCoverage {
                    cards_offered: 1,
                    cards_cited: 1,
                    ..GroundingCoverage::default()
                },
            },
        )
        .map(|message| (message, false))
        .expect("grounded fixture answer is stored")
    } else {
        threads::append_contextual_message(
            database,
            thread_id,
            &format!("No local evidence is available in the {fixture} fixture."),
            ResponseContext {
                mode: QuestionMode::Research,
                discovery: None,
            },
        )
        .map(|message| (message, true))
        .expect("gap fixture answer is stored")
    };
    if gap {
        let report = FetchReport {
            frame: nikti_lib::contracts::IntentFrame {
                intent: nikti_lib::contracts::Intent::Lookup,
                entities: vec!["Meridian Materials".into()],
                metrics: vec![nikti_lib::contracts::MetricId::Revenue],
                concepts: vec![],
                periods: vec!["FY2024".into()],
                countries: vec!["Saudi Arabia".into()],
                skill: None,
                sources: vec!["local".into()],
                confidence: 1.0,
            },
            receipts: vec![FetchReceipt {
                source: "local".into(),
                status: FetchStatus::Empty,
                rows: 0,
                as_of: None,
                message: Some("No matching cached evidence".into()),
                licence: "Local".into(),
                attribution: "Analyst workspace".into(),
            }],
            next_actions: vec![NextAction::AttachFiling, NextAction::ImportWorkbook],
            offline,
        };
        database
            .with_connection(|connection| {
                connection.execute(
                    "INSERT INTO thread_message_fetch_reports(message_id,report_json,created_at)
                     VALUES(?1,?2,unixepoch())",
                    params![
                        message.id.to_string(),
                        serde_json::to_string(&report).unwrap()
                    ],
                )?;
                Ok(())
            })
            .expect("gap report is stored");
    }
    message.id
}

fn first_fact_card(database: &Database) -> Option<EvidenceCard> {
    let row = database
        .with_connection(|connection| {
            connection
                .query_row(
                    "SELECT f.company_id,e.canonical_name,f.metric,f.period,f.value,
                            f.source_document_id,f.source_page,f.fetched_at
                     FROM facts f JOIN entities e ON e.id=f.company_id
                     ORDER BY f.company_id,f.metric,f.period LIMIT 1",
                    [],
                    |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, String>(1)?,
                            row.get::<_, String>(2)?,
                            row.get::<_, String>(3)?,
                            row.get::<_, String>(4)?,
                            row.get::<_, String>(5)?,
                            row.get::<_, u32>(6)?,
                            row.get::<_, Option<i64>>(7)?.unwrap_or_default(),
                        ))
                    },
                )
                .optional()
        })
        .expect("fixture fact lookup succeeds")?;
    let (entity_id, entity_name, metric, period, value, document_id, page, fetched_at) = row;
    let as_of = Utc
        .timestamp_opt(fetched_at.max(0), 0)
        .single()
        .unwrap_or_else(Utc::now);
    Some(EvidenceCard {
        id: "harness-evidence".into(),
        kind: EvidenceKind::Fact,
        label: format!("{entity_name} · {metric} · {period}"),
        summary: format!("{metric} {{V1}} in {period}"),
        values: BTreeMap::from([("V1".into(), value)]),
        series_key: Some(SeriesKey {
            entity_id,
            entity_name,
            metric,
            period,
            period_ordinal: 1,
            unit: Some("SAR".into()),
        }),
        citation: Some(Citation {
            document_id,
            backend_record_id: "harness-record".into(),
            page,
            bbox: BBox {
                x1: 0.0,
                y1: 0.0,
                x2: 1.0,
                y2: 1.0,
            },
            record_as_of: as_of,
        }),
        source_kind: SourceKind::LocalDocument,
        as_of,
        confidence: 1.0,
        used_by: Vec::new(),
    })
}

fn loaded_plan_p95() -> Duration {
    let database = Database::open_in_memory().expect("loaded database opens");
    seed_loaded_database(&database);
    let thread = threads::create(
        &database,
        NewThreadInput {
            title: "Planner budget".into(),
            kind: ThreadKind::Review,
            scope: "performance fixture".into(),
            period: None,
        },
    )
    .expect("performance thread is created");
    let message_id = seed_question(&database, thread.id, "history_heavy", false);
    let anchor = FollowUpAnchor::Message { message_id };
    let mut timings = Vec::with_capacity(100);
    for _ in 0..100 {
        let started = Instant::now();
        follow_ups::plan_and_store(&database, Some(thread.id), &anchor)
            .expect("loaded follow-up plan succeeds");
        timings.push(started.elapsed());
    }
    percentile_95(&mut timings)
}

fn seed_loaded_database(database: &Database) {
    let now = Utc::now().timestamp();
    database
        .with_connection(|connection| {
            let transaction = connection.transaction()?;
            for company in 0..50 {
                transaction.execute(
                    "INSERT INTO entities(id,kind,canonical_name,aliases,external_ids,in_portfolio)
                     VALUES(?1,'company',?2,'[]','{}',1)",
                    params![format!("loaded-company-{company}"), format!("Loaded Company {company}")],
                )?;
            }
            for document in 0..200 {
                transaction.execute(
                    "INSERT INTO documents(id,source,company_id,content_hash,fetched_at)
                     VALUES(?1,'local',?2,?3,?4)",
                    params![
                        format!("loaded-document-{document}"),
                        format!("loaded-company-{}", document % 50),
                        format!("loaded-hash-{document}"),
                        now
                    ],
                )?;
            }
            for company in 0..50 {
                for metric in 0..10 {
                    for period in 0..20 {
                        let document = (company * 4 + period % 4) % 200;
                        transaction.execute(
                            "INSERT INTO facts(backend_record_id,company_id,metric,period,value,unit,
                             scale,source_document_id,source_page,source_bbox,fetched_at,adapter_id,adapter_version)
                             VALUES(?1,?2,?3,?4,?5,'SAR',0,?6,1,'{}',?7,'harness','1')",
                            params![
                                format!("loaded-fact-{company}-{metric}-{period}"),
                                format!("loaded-company-{company}"),
                                format!("metric-{metric}"),
                                format!("FY{}", 2005 + period),
                                (company * 1_000 + metric * 100 + period).to_string(),
                                format!("loaded-document-{document}"),
                                now
                            ],
                        )?;
                    }
                }
            }
            transaction.commit()
        })
        .expect("loaded planner fixture is seeded");
}

fn percentile_95(values: &mut [Duration]) -> Duration {
    assert!(!values.is_empty());
    values.sort_unstable();
    let index = ((values.len() * 95).div_ceil(100)).saturating_sub(1);
    values[index]
}
