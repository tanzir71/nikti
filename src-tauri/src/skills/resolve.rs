use std::{collections::BTreeMap, str::FromStr};

use chrono::{TimeZone, Utc};
use rusqlite::params;
use rust_decimal::Decimal;
use sha2::{Digest, Sha256};

use crate::{
    contracts::{
        Annotation, AnswerChartKind, AxisSpec, BBox, CellValue, ChartSpec, Citation, DataGap,
        DataPoint, DatasetColumn, EvidenceCard, EvidenceKind, Finding, GroundedAnswer,
        GroundingCoverage, NumberFormat, SeriesKey, SeriesSpec, SkillDataset, SkillPlan,
        SourceKind, canonical_period_ordinal,
    },
    index::database::{Database, DatabaseError},
    runtime::{
        grounding,
        tools::{self, ArithmeticExpression},
    },
};

#[derive(Debug, thiserror::Error)]
pub enum ResolveError {
    #[error(transparent)]
    Database(#[from] DatabaseError),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Grounding(#[from] grounding::GroundingError),
    #[error("skill {0} does not have an executable local resolver yet")]
    Unsupported(String),
    #[error("variance bridge does not close: target delta {target_delta}, drivers {driver_total}")]
    BridgeDoesNotClose {
        target_delta: String,
        driver_total: String,
    },
    #[error("concentration shares do not reconcile to one: {share_total}")]
    ConcentrationDoesNotReconcile { share_total: String },
    #[error("DuPont identity does not reconcile: computed {computed}, return on equity {roe}")]
    DupontDoesNotReconcile { computed: String, roe: String },
    #[error("portfolio weights do not reconcile to one or one hundred: {weight_total}")]
    PortfolioDoesNotReconcile { weight_total: String },
}

pub fn resolve(database: &Database, plan: &SkillPlan) -> Result<SkillDataset, ResolveError> {
    match plan.skill_id.as_str() {
        "coverage_report" => coverage_report(database),
        "source_coverage_map" => source_coverage_map(database),
        "data_room_index" => data_room_index(database),
        "citation_audit" => citation_audit(database, plan),
        "export_workbook" => export_workbook(database, plan),
        "peer_comparison" => peer_comparison(database, plan),
        "ratio_analysis" => ratio_analysis(database, plan),
        "period_delta" => period_delta(database, plan),
        "generate_chart" => generate_chart(database, plan),
        "common_size" => common_size(database, plan),
        "trend_analysis" => trend_analysis(database, plan),
        "dupont_decomposition" => dupont_decomposition(database, plan),
        "working_capital_analysis" => working_capital_analysis(database, plan),
        "cash_flow_quality" => cash_flow_quality(database, plan),
        "earnings_quality_screen" => earnings_quality_screen(database, plan),
        "anomaly_timeline" => anomaly_timeline(database, plan),
        "going_concern_screen" => going_concern_screen(database, plan),
        "growth_decomposition" => variance_bridge(database, plan),
        "red_flag_checklist" => red_flag_checklist(database, plan),
        "filing_diff" => filing_diff(database, plan),
        "export_memo" => export_memo(database, plan),
        "variance_bridge" => variance_bridge(database, plan),
        "dcf_scaffold" => dcf_scaffold(database, plan),
        "extract_matrix" => extract_matrix(database, plan),
        "table_extraction" => table_extraction(database, plan),
        "normalize_statements" => normalize_statements(database, plan),
        "reconcile_sources" => reconcile_sources(database, plan),
        "related_party_map" => related_party_map(database, plan),
        "concentration_analysis" => concentration_analysis(database, plan),
        "covenant_monitor" => covenant_monitor(database, plan),
        "investment_memo" => investment_memo(database, plan),
        "comps_table" => peer_comparison(database, plan),
        "scenario_model" => dcf_scaffold(database, plan),
        "blind_spot_report" => blind_spot_report(database, plan),
        "audit_receipt" => audit_receipt(database, plan),
        "thematic_search" => extract_matrix(database, plan),
        "summarize_filing" => summarize_filing(database, plan),
        "transcript_analysis" => transcript_analysis(database, plan),
        "export_report_pdf" | "draft_summary_email" => export_memo(database, plan),
        "credit_memo" | "ic_paper" | "company_profile" | "pitch_pack" => {
            investment_memo(database, plan)
        }
        "artifact_compare" => artifact_compare(database, plan),
        "beneficial_ownership_trace" => beneficial_ownership_trace(database, plan),
        "circular_transaction_trace" => circular_transaction_trace(database, plan),
        "extract_financials" => peer_comparison(database, plan),
        "segment_analysis" => segment_analysis(database, plan),
        "sensitivity_table" => sensitivity_table(plan),
        "portfolio_one_pager" => portfolio_one_pager(database, plan),
        "entity_resolution_review" => entity_resolution_review(database),
        "ocr_backfill" => ocr_backfill(database, plan),
        "document_qa" => document_qa(database, plan),
        "board_deck" => investment_memo(database, plan),
        "scheduled_surveillance" => scheduled_surveillance(database, plan),
        "watchlist_monitor" => watchlist_monitor(database, plan),
        "saved_view" => saved_view(database, plan),
        "batch_apply" => batch_apply(database, plan),
        "skill_recipe" => skill_recipe(plan),
        other => Err(ResolveError::Unsupported(other.into())),
    }
}

fn structured_cards(
    database: &Database,
    plan: &SkillPlan,
) -> Result<Vec<EvidenceCard>, ResolveError> {
    Ok(
        grounding::collect_cards(database, plan.thread_id, &plan.request, false, 20)?
            .into_iter()
            .filter(|card| card.series_key.is_some() && primary_value(card).is_some())
            .collect(),
    )
}

fn all_fact_cards(database: &Database) -> Result<Vec<EvidenceCard>, ResolveError> {
    let facts = database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT fact.company_id, entity.canonical_name, fact.metric, fact.period,
                    fact.value, fact.unit, fact.source_document_id, fact.source_page,
                    fact.source_bbox, fact.fetched_at,
                    COALESCE(fact.backend_record_id, document.backend_record_id, document.id)
             FROM workspace_facts fact
             JOIN entities entity ON entity.id = fact.company_id
             JOIN documents document ON document.id = fact.source_document_id
             WHERE entity.in_portfolio = 1
             ORDER BY entity.canonical_name COLLATE NOCASE, fact.metric COLLATE BINARY,
                      fact.period COLLATE BINARY, fact.id
             LIMIT 5000",
        )?;
        statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, Option<String>>(5)?,
                    row.get::<_, String>(6)?,
                    row.get::<_, u32>(7)?,
                    row.get::<_, String>(8)?,
                    row.get::<_, i64>(9)?,
                    row.get::<_, String>(10)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()
    })?;
    Ok(facts
        .into_iter()
        .enumerate()
        .map(
            |(
                index,
                (
                    entity_id,
                    entity_name,
                    metric,
                    period,
                    value,
                    unit,
                    document_id,
                    page,
                    bbox,
                    fetched_at,
                    backend_record_id,
                ),
            )| {
                let display_value = unit
                    .as_deref()
                    .filter(|unit| !unit.trim().is_empty())
                    .map_or_else(|| value.clone(), |unit| format!("{value} {unit}"));
                let citation = Some(Citation {
                    document_id: document_id.clone(),
                    backend_record_id,
                    page,
                    bbox: serde_json::from_str(&bbox).unwrap_or(BBox {
                        x1: 0.0,
                        y1: 0.0,
                        x2: 0.0,
                        y2: 0.0,
                    }),
                    record_as_of: timestamp_datetime(fetched_at),
                });
                EvidenceCard {
                    id: format!("E{}", index + 1),
                    kind: EvidenceKind::Fact,
                    label: format!("{entity_name} · {metric} · {period}"),
                    summary: format!("{entity_name} · {metric} · {period} · {{V1}}"),
                    values: BTreeMap::from([("V1".into(), display_value)]),
                    series_key: canonical_period_ordinal(&period).map(|period_ordinal| SeriesKey {
                        entity_id,
                        entity_name,
                        metric,
                        period,
                        period_ordinal,
                        unit,
                    }),
                    citation,
                    source_kind: SourceKind::LocalDocument,
                    as_of: timestamp_datetime(fetched_at),
                    confidence: 1.0,
                    used_by: Vec::new(),
                }
            },
        )
        .collect())
}

fn peer_comparison(database: &Database, plan: &SkillPlan) -> Result<SkillDataset, ResolveError> {
    let cards = structured_cards(database, plan)?;
    let entities = cards
        .iter()
        .filter_map(|card| card.series_key.as_ref().map(|key| key.entity_id.clone()))
        .collect::<std::collections::BTreeSet<_>>();
    let mut gaps = (entities.len() < 2)
        .then(|| DataGap {
            key: "peer_set".into(),
            reason: "Fewer than two resolvable entities matched the request".into(),
        })
        .into_iter()
        .collect::<Vec<_>>();
    let requested_entities = database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT id, canonical_name FROM entities WHERE in_portfolio = 1 ORDER BY id",
        )?;
        statement
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?
            .collect::<Result<Vec<_>, _>>()
    })?;
    for (entity_id, entity_name) in requested_entities {
        if request_mentions(&plan.request, &entity_name) && !entities.contains(&entity_id) {
            gaps.push(DataGap {
                key: format!("peer:{entity_id}"),
                reason: format!(
                    "No exact metric-period facts resolved for requested peer {entity_name}"
                ),
            });
        }
    }
    let rows = cards
        .iter()
        .filter_map(|card| {
            let key = card.series_key.as_ref()?;
            Some(vec![
                text(key.entity_name.clone()),
                text(key.metric.clone()),
                text(key.period.clone()),
                exact(primary_value(card)?.clone(), Some(card.id.clone())),
                text(key.unit.clone().unwrap_or_default()),
            ])
        })
        .collect();
    let empty = GroundedAnswer {
        claims: Vec::new(),
        cards: Vec::new(),
        charts: Vec::new(),
        unsupported: Vec::new(),
        coverage: GroundingCoverage::default(),
    };
    let charts = grounding::suggest_charts(&empty, &cards, None);
    let mut output = dataset(
        ["entity", "metric", "period", "exact value", "unit"],
        rows,
        cards,
        gaps,
        "Peers are the entities explicitly resolved from the request. Values remain byte-identical to local facts.",
    );
    output.charts = charts;
    Ok(output)
}

struct RatioDefinition {
    label: &'static str,
    numerator: &'static str,
    denominator: &'static str,
}

const RATIOS: &[RatioDefinition] = &[
    RatioDefinition {
        label: "net margin",
        numerator: "net_income",
        denominator: "revenue",
    },
    RatioDefinition {
        label: "return on assets",
        numerator: "net_income",
        denominator: "total_assets",
    },
    RatioDefinition {
        label: "current ratio",
        numerator: "current_assets",
        denominator: "current_liabilities",
    },
    RatioDefinition {
        label: "debt to equity",
        numerator: "total_debt",
        denominator: "total_equity",
    },
];

fn ratio_analysis(database: &Database, plan: &SkillPlan) -> Result<SkillDataset, ResolveError> {
    let requested = plan.request.to_ascii_lowercase();
    let definitions = RATIOS
        .iter()
        .filter(|definition| {
            requested.contains(definition.label)
                || requested.contains(&definition.numerator.replace('_', " "))
                || requested.contains(&definition.denominator.replace('_', " "))
        })
        .collect::<Vec<_>>();
    if definitions.is_empty() {
        return Ok(dataset(
            ["entity", "period", "ratio", "value"],
            Vec::new(),
            Vec::new(),
            vec![DataGap {
                key: "ratio_family".into(),
                reason: "Name a governed ratio such as net margin, return on assets, current ratio, or debt to equity".into(),
            }],
            "Only ratios from the governed Rust definition table are eligible.",
        ));
    }
    let cards = structured_cards(database, plan)?;
    let mut coordinates = BTreeMap::new();
    for card in &cards {
        let Some(key) = &card.series_key else {
            continue;
        };
        coordinates.insert(
            (
                key.entity_id.clone(),
                key.period.clone(),
                key.metric.clone(),
            ),
            card,
        );
    }
    let entity_periods = cards
        .iter()
        .filter_map(|card| {
            let key = card.series_key.as_ref()?;
            Some((
                key.entity_id.clone(),
                key.entity_name.clone(),
                key.period.clone(),
            ))
        })
        .collect::<std::collections::BTreeSet<_>>();
    let mut rows = Vec::new();
    let mut gaps = Vec::new();
    for (entity_id, entity_name, period) in entity_periods {
        for definition in &definitions {
            let numerator = coordinates.get(&(
                entity_id.clone(),
                period.clone(),
                definition.numerator.into(),
            ));
            let denominator = coordinates.get(&(
                entity_id.clone(),
                period.clone(),
                definition.denominator.into(),
            ));
            let (Some(numerator), Some(denominator)) = (numerator, denominator) else {
                gaps.push(DataGap {
                    key: format!("{entity_id}:{period}:{}", definition.label),
                    reason: format!(
                        "Missing {} or {}",
                        definition.numerator, definition.denominator
                    ),
                });
                continue;
            };
            let numerator_value =
                numeric_input(primary_value(numerator).expect("structured card has value"));
            let denominator_value =
                numeric_input(primary_value(denominator).expect("structured card has value"));
            let (Some(numerator_value), Some(denominator_value)) =
                (numerator_value, denominator_value)
            else {
                gaps.push(DataGap {
                    key: format!("{entity_id}:{period}:{}", definition.label),
                    reason: "One input is not an exact decimal".into(),
                });
                continue;
            };
            match tools::evaluate(&ArithmeticExpression::Divide {
                numerator: numerator_value.clone(),
                denominator: denominator_value.clone(),
            }) {
                Ok(value) => rows.push(vec![
                    text(entity_name.clone()),
                    text(period.clone()),
                    text(definition.label),
                    CellValue::Derived {
                        value,
                        expression: format!("{numerator_value}/{denominator_value}"),
                    },
                ]),
                Err(error) => gaps.push(DataGap {
                    key: format!("{entity_id}:{period}:{}", definition.label),
                    reason: error.to_string(),
                }),
            }
        }
    }
    Ok(dataset(
        ["entity", "period", "ratio", "value"],
        rows,
        cards,
        gaps,
        "Ratios use immutable Rust definitions and exact-decimal arithmetic; no model-authored formula is accepted.",
    ))
}

fn period_delta(database: &Database, plan: &SkillPlan) -> Result<SkillDataset, ResolveError> {
    let cards = structured_cards(database, plan)?;
    let mut groups = BTreeMap::<(String, String), Vec<&EvidenceCard>>::new();
    for card in &cards {
        let Some(key) = &card.series_key else {
            continue;
        };
        groups
            .entry((key.entity_id.clone(), key.metric.clone()))
            .or_default()
            .push(card);
    }
    let mut rows = Vec::new();
    let mut gaps = Vec::new();
    for ((entity_id, metric), mut values) in groups {
        values.sort_by_key(|card| {
            card.series_key
                .as_ref()
                .map(|key| key.period_ordinal)
                .unwrap_or_default()
        });
        values.dedup_by_key(|card| {
            card.series_key
                .as_ref()
                .map(|key| key.period_ordinal)
                .unwrap_or_default()
        });
        if values.len() != 2 {
            gaps.push(DataGap {
                key: format!("{entity_id}:{metric}"),
                reason: format!(
                    "Expected exactly two resolved periods; found {}",
                    values.len()
                ),
            });
            continue;
        }
        let earlier = values[0];
        let later = values[1];
        let Some(earlier_numeric) = primary_value(earlier).and_then(|value| numeric_input(value))
        else {
            continue;
        };
        let Some(later_numeric) = primary_value(later).and_then(|value| numeric_input(value))
        else {
            continue;
        };
        let delta = tools::evaluate(&ArithmeticExpression::Subtract {
            left: later_numeric.clone(),
            right: earlier_numeric.clone(),
        })
        .map_err(|error| ResolveError::Unsupported(error.to_string()))?;
        let entity_name = earlier
            .series_key
            .as_ref()
            .expect("series card has key")
            .entity_name
            .clone();
        let earlier_period = earlier
            .series_key
            .as_ref()
            .expect("series card has key")
            .period
            .clone();
        let later_period = later
            .series_key
            .as_ref()
            .expect("series card has key")
            .period
            .clone();
        rows.push(vec![
            text(entity_name),
            text(metric),
            text(earlier_period),
            exact(
                primary_value(earlier).expect("value").clone(),
                Some(earlier.id.clone()),
            ),
            text(later_period),
            exact(
                primary_value(later).expect("value").clone(),
                Some(later.id.clone()),
            ),
            CellValue::Derived {
                value: delta,
                expression: format!("{later_numeric}-{earlier_numeric}"),
            },
        ]);
    }
    Ok(dataset(
        [
            "entity",
            "metric",
            "earlier period",
            "earlier value",
            "later period",
            "later value",
            "absolute delta",
        ],
        rows,
        cards,
        gaps,
        "Absolute deltas are computed in Rust from exactly two resolved periods using exact decimals.",
    ))
}

fn common_size(database: &Database, plan: &SkillPlan) -> Result<SkillDataset, ResolveError> {
    let request = plan.request.to_ascii_lowercase().replace(' ', "_");
    let base_metric = ["revenue", "total_assets", "total_equity"]
        .into_iter()
        .find(|metric| request.contains(metric));
    let Some(base_metric) = base_metric else {
        return Ok(dataset(
            ["entity", "period", "metric", "exact value", "share of base"],
            Vec::new(),
            Vec::new(),
            vec![DataGap {
                key: "base_metric".into(),
                reason: "Specify revenue, total assets, or total equity as the common-size base"
                    .into(),
            }],
            "Common-size analysis requires an explicit governed base metric.",
        ));
    };
    let cards = structured_cards(database, plan)?;
    let bases = cards
        .iter()
        .filter_map(|card| {
            let key = card.series_key.as_ref()?;
            (key.metric == base_metric).then(|| ((key.entity_id.clone(), key.period.clone()), card))
        })
        .collect::<BTreeMap<_, _>>();
    let mut rows = Vec::new();
    let mut gaps = Vec::new();
    for card in &cards {
        let Some(key) = &card.series_key else {
            continue;
        };
        let Some(base) = bases.get(&(key.entity_id.clone(), key.period.clone())) else {
            gaps.push(DataGap {
                key: format!("{}:{}", key.entity_id, key.period),
                reason: format!("Base metric {base_metric} is missing"),
            });
            continue;
        };
        let Some(value) = primary_value(card).and_then(|value| numeric_input(value)) else {
            continue;
        };
        let Some(base_value) = primary_value(base).and_then(|value| numeric_input(value)) else {
            continue;
        };
        match tools::evaluate(&ArithmeticExpression::Divide {
            numerator: value.clone(),
            denominator: base_value.clone(),
        }) {
            Ok(share) => rows.push(vec![
                text(key.entity_name.clone()),
                text(key.period.clone()),
                text(key.metric.clone()),
                exact(
                    primary_value(card).expect("value").clone(),
                    Some(card.id.clone()),
                ),
                CellValue::Derived {
                    value: share,
                    expression: format!("{value}/{base_value}"),
                },
            ]),
            Err(error) => gaps.push(DataGap {
                key: format!("{}:{}:{}", key.entity_id, key.period, key.metric),
                reason: error.to_string(),
            }),
        }
    }
    Ok(dataset(
        ["entity", "period", "metric", "exact value", "share of base"],
        rows,
        cards,
        gaps,
        &format!(
            "Every line is divided by the exact {base_metric} value for the same entity and period."
        ),
    ))
}

fn generate_chart(database: &Database, plan: &SkillPlan) -> Result<SkillDataset, ResolveError> {
    let mut output = peer_comparison(database, plan)?;
    if output.charts.is_empty() {
        output.gaps.push(DataGap { key: "chart_shape".into(), reason: "The resolved data did not contain a safe two-point series or three-entity comparison".into() });
    }
    output.methodology = "Chart shape, axes, points, and exact tooltips are derived deterministically from verified series coordinates.".into();
    Ok(output)
}

fn trend_analysis(database: &Database, plan: &SkillPlan) -> Result<SkillDataset, ResolveError> {
    let cards = structured_cards(database, plan)?;
    let mut groups = BTreeMap::<(String, String, Option<String>), Vec<&EvidenceCard>>::new();
    for card in &cards {
        let Some(key) = &card.series_key else {
            continue;
        };
        groups
            .entry((key.entity_id.clone(), key.metric.clone(), key.unit.clone()))
            .or_default()
            .push(card);
    }
    let mut rows = Vec::new();
    let mut gaps = Vec::new();
    for ((entity_id, metric, _unit), mut series) in groups {
        series.sort_by_key(|card| {
            card.series_key
                .as_ref()
                .map(|key| key.period_ordinal)
                .unwrap_or_default()
        });
        series.dedup_by_key(|card| {
            card.series_key
                .as_ref()
                .map(|key| key.period_ordinal)
                .unwrap_or_default()
        });
        if series.len() < 3 {
            gaps.push(DataGap {
                key: format!("{entity_id}:{metric}"),
                reason: format!(
                    "At least three resolved periods are required for a trend; found {}",
                    series.len()
                ),
            });
            continue;
        }
        for pair in series.windows(2) {
            let earlier = pair[0];
            let later = pair[1];
            let Some(earlier_numeric) =
                primary_value(earlier).and_then(|value| numeric_input(value))
            else {
                continue;
            };
            let Some(later_numeric) = primary_value(later).and_then(|value| numeric_input(value))
            else {
                continue;
            };
            let delta = tools::evaluate(&ArithmeticExpression::Subtract {
                left: later_numeric.clone(),
                right: earlier_numeric.clone(),
            })
            .map_err(|error| ResolveError::Unsupported(error.to_string()))?;
            let relative = tools::evaluate(&ArithmeticExpression::Divide {
                numerator: delta.clone(),
                denominator: earlier_numeric.clone(),
            });
            let earlier_key = earlier.series_key.as_ref().expect("series card has key");
            let later_key = later.series_key.as_ref().expect("series card has key");
            rows.push(vec![
                text(earlier_key.entity_name.clone()),
                text(metric.clone()),
                text(earlier_key.period.clone()),
                exact(
                    primary_value(earlier)
                        .expect("series card has value")
                        .clone(),
                    Some(earlier.id.clone()),
                ),
                text(later_key.period.clone()),
                exact(
                    primary_value(later).expect("series card has value").clone(),
                    Some(later.id.clone()),
                ),
                CellValue::Derived {
                    value: delta.clone(),
                    expression: format!("{later_numeric}-{earlier_numeric}"),
                },
                relative.map_or_else(
                    |error| missing(error.to_string()),
                    |value| CellValue::Derived {
                        value,
                        expression: format!("{delta}/{earlier_numeric}"),
                    },
                ),
            ]);
        }
    }
    let empty = GroundedAnswer {
        claims: Vec::new(),
        cards: Vec::new(),
        charts: Vec::new(),
        unsupported: Vec::new(),
        coverage: GroundingCoverage::default(),
    };
    let charts = grounding::suggest_charts(&empty, &cards, None);
    let mut output = dataset(
        [
            "entity",
            "metric",
            "earlier period",
            "earlier value",
            "later period",
            "later value",
            "absolute change",
            "relative change",
        ],
        rows,
        cards,
        gaps,
        "Adjacent-period changes use exact-decimal Rust arithmetic. Series with fewer than three periods are gaps; missing periods are never interpolated.",
    );
    output.charts = charts;
    Ok(output)
}

type MetricCoordinates<'a> = BTreeMap<(String, String, String), &'a EvidenceCard>;

fn metric_coordinates(cards: &[EvidenceCard]) -> MetricCoordinates<'_> {
    cards
        .iter()
        .filter_map(|card| {
            let key = card.series_key.as_ref()?;
            Some((
                (
                    key.entity_id.clone(),
                    key.period.clone(),
                    canonical_metric(&key.metric),
                ),
                card,
            ))
        })
        .collect()
}

fn entity_periods(cards: &[EvidenceCard]) -> BTreeMap<String, Vec<(i64, String, String)>> {
    let mut groups = BTreeMap::<String, BTreeMap<i64, (String, String)>>::new();
    for card in cards {
        let Some(key) = &card.series_key else {
            continue;
        };
        groups.entry(key.entity_id.clone()).or_default().insert(
            key.period_ordinal,
            (key.period.clone(), key.entity_name.clone()),
        );
    }
    groups
        .into_iter()
        .map(|(entity, periods)| {
            (
                entity,
                periods
                    .into_iter()
                    .map(|(ordinal, (period, name))| (ordinal, period, name))
                    .collect(),
            )
        })
        .collect()
}

fn canonical_metric(metric: &str) -> String {
    match metric
        .to_ascii_lowercase()
        .replace([' ', '-'], "_")
        .as_str()
    {
        "receivables" | "trade_receivables" | "accounts_receivables" => {
            "accounts_receivable".into()
        }
        "payables" | "trade_payables" | "accounts_payables" => "accounts_payable".into(),
        "cogs" | "cost_of_revenue" | "cost_of_sales" => "cost_of_goods_sold".into(),
        "cfo" | "cash_from_operations" | "cash_flow_from_operations" => {
            "operating_cash_flow".into()
        }
        "capex" | "capital_expenditures" => "capital_expenditure".into(),
        "shareholders_equity" | "stockholders_equity" => "total_equity".into(),
        "assets" => "total_assets".into(),
        "pretax_profit" | "income_before_tax" => "pretax_income".into(),
        "operating_income" => "ebit".into(),
        other => other.into(),
    }
}

fn decimal_card(card: &&EvidenceCard) -> Option<Decimal> {
    Decimal::from_str(&numeric_input(primary_value(card)?)?).ok()
}

fn decimal_text(value: Decimal) -> String {
    value.normalize().to_string()
}

fn derived_decimal(value: Decimal, expression: impl Into<String>) -> CellValue {
    CellValue::Derived {
        value: decimal_text(value),
        expression: expression.into(),
    }
}

fn dupont_decomposition(
    database: &Database,
    plan: &SkillPlan,
) -> Result<SkillDataset, ResolveError> {
    let cards = structured_cards(database, plan)?;
    let coordinates = metric_coordinates(&cards);
    let periods = entity_periods(&cards);
    let five_step = plan.request.to_ascii_lowercase().contains("5-step")
        || plan.request.to_ascii_lowercase().contains("five-step");
    let mut rows = Vec::new();
    let mut gaps = Vec::new();
    for (entity_id, series) in periods {
        for window in series.windows(2) {
            let (_, previous_period, _) = &window[0];
            let (_, period, entity_name) = &window[1];
            let card = |metric: &str, selected_period: &str| {
                coordinates.get(&(
                    entity_id.clone(),
                    selected_period.to_owned(),
                    metric.to_owned(),
                ))
            };
            let required = [
                ("net_income", period.as_str()),
                ("revenue", period.as_str()),
                ("total_assets", previous_period.as_str()),
                ("total_assets", period.as_str()),
                ("total_equity", previous_period.as_str()),
                ("total_equity", period.as_str()),
            ];
            if required.iter().any(|(metric, selected_period)| {
                card(metric, selected_period)
                    .and_then(decimal_card)
                    .is_none()
            }) {
                gaps.push(DataGap {
                    key: format!("{entity_id}:{period}:dupont"),
                    reason: "DuPont requires exact net income, revenue, and current/prior assets and equity".into(),
                });
                continue;
            }
            let net_income = card("net_income", period).and_then(decimal_card).unwrap();
            let revenue = card("revenue", period).and_then(decimal_card).unwrap();
            let assets_previous = card("total_assets", previous_period)
                .and_then(decimal_card)
                .unwrap();
            let assets_current = card("total_assets", period).and_then(decimal_card).unwrap();
            let equity_previous = card("total_equity", previous_period)
                .and_then(decimal_card)
                .unwrap();
            let equity_current = card("total_equity", period).and_then(decimal_card).unwrap();
            let average_assets = (assets_previous + assets_current) / Decimal::TWO;
            let average_equity = (equity_previous + equity_current) / Decimal::TWO;
            if revenue.is_zero() || average_assets.is_zero() || average_equity.is_zero() {
                gaps.push(DataGap {
                    key: format!("{entity_id}:{period}:dupont_denominator"),
                    reason: "A governed DuPont denominator is zero".into(),
                });
                continue;
            }
            let mut factors = if five_step {
                let (Some(pretax), Some(ebit)) = (
                    card("pretax_income", period).and_then(decimal_card),
                    card("ebit", period).and_then(decimal_card),
                ) else {
                    gaps.push(DataGap {
                        key: format!("{entity_id}:{period}:dupont_5_step"),
                        reason: "Five-step DuPont also requires exact pretax income and EBIT"
                            .into(),
                    });
                    continue;
                };
                if pretax.is_zero() || ebit.is_zero() {
                    gaps.push(DataGap {
                        key: format!("{entity_id}:{period}:dupont_5_step_denominator"),
                        reason: "Pretax income or EBIT is zero".into(),
                    });
                    continue;
                }
                vec![
                    (
                        "tax burden",
                        net_income / pretax,
                        format!("{net_income}/{pretax}"),
                    ),
                    ("interest burden", pretax / ebit, format!("{pretax}/{ebit}")),
                    (
                        "operating margin",
                        ebit / revenue,
                        format!("{ebit}/{revenue}"),
                    ),
                    (
                        "asset turnover",
                        revenue / average_assets,
                        format!("{revenue}/{average_assets}"),
                    ),
                    (
                        "equity multiplier",
                        average_assets / average_equity,
                        format!("{average_assets}/{average_equity}"),
                    ),
                ]
            } else {
                vec![
                    (
                        "net margin",
                        net_income / revenue,
                        format!("{net_income}/{revenue}"),
                    ),
                    (
                        "asset turnover",
                        revenue / average_assets,
                        format!("{revenue}/{average_assets}"),
                    ),
                    (
                        "equity multiplier",
                        average_assets / average_equity,
                        format!("{average_assets}/{average_equity}"),
                    ),
                ]
            };
            let computed = factors
                .iter()
                .fold(Decimal::ONE, |value, (_, factor, _)| value * *factor);
            let roe = net_income / average_equity;
            if (computed - roe).abs() > Decimal::new(1, 24) {
                return Err(ResolveError::DupontDoesNotReconcile {
                    computed: decimal_text(computed),
                    roe: decimal_text(roe),
                });
            }
            for (factor, value, expression) in factors.drain(..) {
                rows.push(vec![
                    text(entity_name.clone()),
                    text(period.clone()),
                    text(factor),
                    derived_decimal(value, expression),
                    text(if five_step { "5-step" } else { "3-step" }),
                ]);
            }
            rows.push(vec![
                text(entity_name.clone()),
                text(period.clone()),
                text("return on equity identity"),
                derived_decimal(roe, format!("{net_income}/{average_equity}")),
                text("reconciled"),
            ]);
        }
    }
    Ok(dataset(
        ["entity", "period", "factor", "value", "identity status"],
        rows,
        cards,
        gaps,
        "DuPont factors use exact current-period flows and prior/current average balance-sheet values. The factor product must reconcile to return on equity or execution hard-fails.",
    ))
}

fn working_capital_analysis(
    database: &Database,
    plan: &SkillPlan,
) -> Result<SkillDataset, ResolveError> {
    let cards = structured_cards(database, plan)?;
    let coordinates = metric_coordinates(&cards);
    let periods = entity_periods(&cards);
    let mut rows = Vec::new();
    let mut gaps = Vec::new();
    for (entity_id, series) in periods {
        for window in series.windows(2) {
            let (_, previous_period, _) = &window[0];
            let (_, period, entity_name) = &window[1];
            let value = |metric: &str, selected_period: &str| {
                coordinates
                    .get(&(
                        entity_id.clone(),
                        selected_period.to_owned(),
                        metric.to_owned(),
                    ))
                    .and_then(decimal_card)
            };
            let average = |metric: &str| {
                Some((value(metric, previous_period)? + value(metric, period)?) / Decimal::TWO)
            };
            let revenue = value("revenue", period);
            let cogs = value("cost_of_goods_sold", period).map(|value| value.abs());
            let dso = average("accounts_receivable")
                .zip(revenue)
                .filter(|(_, denominator)| !denominator.is_zero())
                .map(|(balance, denominator)| (balance / denominator) * Decimal::from(365));
            let dio = average("inventory")
                .zip(cogs)
                .filter(|(_, denominator)| !denominator.is_zero())
                .map(|(balance, denominator)| (balance / denominator) * Decimal::from(365));
            let dpo = average("accounts_payable")
                .zip(cogs)
                .filter(|(_, denominator)| !denominator.is_zero())
                .map(|(balance, denominator)| (balance / denominator) * Decimal::from(365));
            for (metric, result, expression) in [
                ("DSO", dso, "avg(accounts_receivable)/revenue*365"),
                ("DIO", dio, "avg(inventory)/abs(cost_of_goods_sold)*365"),
                (
                    "DPO",
                    dpo,
                    "avg(accounts_payable)/abs(cost_of_goods_sold)*365",
                ),
            ] {
                if let Some(result) = result {
                    rows.push(vec![
                        text(entity_name.clone()),
                        text(period.clone()),
                        text(metric),
                        derived_decimal(result, expression),
                        text("days"),
                    ]);
                } else {
                    gaps.push(DataGap {
                        key: format!("{entity_id}:{period}:{metric}"),
                        reason: format!("Missing or zero exact inputs for {metric}"),
                    });
                }
            }
            if let (Some(dso), Some(dio), Some(dpo)) = (dso, dio, dpo) {
                rows.push(vec![
                    text(entity_name.clone()),
                    text(period.clone()),
                    text("cash conversion cycle"),
                    derived_decimal(dso + dio - dpo, "DSO+DIO-DPO"),
                    text("days"),
                ]);
            }
        }
    }
    Ok(dataset(
        ["entity", "period", "metric", "value", "unit"],
        rows,
        cards,
        gaps,
        "DSO, DIO, and DPO use exact current-period flows and exact prior/current average balances with a governed 365-day convention. Missing inputs remain gaps.",
    ))
}

fn cash_flow_quality(database: &Database, plan: &SkillPlan) -> Result<SkillDataset, ResolveError> {
    let cards = structured_cards(database, plan)?;
    let coordinates = metric_coordinates(&cards);
    let periods = entity_periods(&cards);
    let mut rows = Vec::new();
    let mut gaps = Vec::new();
    for (entity_id, series) in periods {
        for (index, (_, period, entity_name)) in series.iter().enumerate() {
            let value = |metric: &str, selected_period: &str| {
                coordinates
                    .get(&(
                        entity_id.clone(),
                        selected_period.to_owned(),
                        metric.to_owned(),
                    ))
                    .and_then(decimal_card)
            };
            let net_income = value("net_income", period);
            let cfo = value("operating_cash_flow", period);
            if index > 0
                && let (Some(net_income), Some(cfo), Some(previous_assets), Some(current_assets)) = (
                    net_income,
                    cfo,
                    value("total_assets", &series[index - 1].1),
                    value("total_assets", period),
                )
            {
                let average_assets = (previous_assets + current_assets) / Decimal::TWO;
                if !average_assets.is_zero() {
                    let ratio = (net_income - cfo) / average_assets;
                    rows.push(quality_row(
                        entity_name,
                        period,
                        "accruals ratio",
                        ratio,
                        "abs(value) <= 0.10",
                        ratio.abs() > Decimal::new(10, 2),
                        "(net_income-operating_cash_flow)/avg(total_assets)",
                    ));
                }
            }
            if let (Some(net_income), Some(cfo)) = (net_income, cfo) {
                if !net_income.is_zero() {
                    let divergence = (cfo - net_income) / net_income.abs();
                    rows.push(quality_row(
                        entity_name,
                        period,
                        "CFO vs net income divergence",
                        divergence,
                        "value >= 0",
                        divergence < Decimal::ZERO,
                        "(operating_cash_flow-net_income)/abs(net_income)",
                    ));
                }
            } else {
                gaps.push(DataGap {
                    key: format!("{entity_id}:{period}:cash_conversion"),
                    reason: "Net income or operating cash flow is missing".into(),
                });
            }
            if let (Some(capex), Some(revenue)) = (
                value("capital_expenditure", period),
                value("revenue", period),
            ) {
                if !revenue.is_zero() {
                    let intensity = capex.abs() / revenue.abs();
                    rows.push(quality_row(
                        entity_name,
                        period,
                        "capex intensity",
                        intensity,
                        "value <= 0.15",
                        intensity > Decimal::new(15, 2),
                        "abs(capital_expenditure)/abs(revenue)",
                    ));
                }
            } else {
                gaps.push(DataGap {
                    key: format!("{entity_id}:{period}:capex_intensity"),
                    reason: "Capital expenditure or revenue is missing".into(),
                });
            }
        }
    }
    Ok(dataset(
        [
            "entity",
            "period",
            "indicator",
            "value",
            "threshold",
            "status",
        ],
        rows,
        cards,
        gaps,
        "Quality indicators and flags are computed in Rust from exact facts. Governed screen constants are 10% absolute accruals and 15% capex intensity; narration cannot invent a flag.",
    ))
}

fn quality_row(
    entity: &str,
    period: &str,
    indicator: &str,
    value: Decimal,
    threshold: &str,
    flagged: bool,
    expression: &str,
) -> Vec<CellValue> {
    vec![
        text(entity),
        text(period),
        text(indicator),
        derived_decimal(value, expression),
        text(threshold),
        text(if flagged { "flag" } else { "clear" }),
    ]
}

fn earnings_quality_screen(
    database: &Database,
    plan: &SkillPlan,
) -> Result<SkillDataset, ResolveError> {
    let mut output = cash_flow_quality(database, plan)?;
    let coordinates = metric_coordinates(&output.provenance);
    for (entity_id, series) in entity_periods(&output.provenance) {
        for window in series.windows(2) {
            let (_, previous_period, _) = &window[0];
            let (_, period, entity_name) = &window[1];
            let value = |metric: &str, selected_period: &str| {
                coordinates
                    .get(&(
                        entity_id.clone(),
                        selected_period.to_owned(),
                        metric.to_owned(),
                    ))
                    .and_then(decimal_card)
            };
            let (
                Some(ar_previous),
                Some(ar_current),
                Some(revenue_previous),
                Some(revenue_current),
            ) = (
                value("accounts_receivable", previous_period),
                value("accounts_receivable", period),
                value("revenue", previous_period),
                value("revenue", period),
            )
            else {
                continue;
            };
            if ar_previous.is_zero() || revenue_previous.is_zero() {
                continue;
            }
            let ar_growth = (ar_current - ar_previous) / ar_previous.abs();
            let revenue_growth = (revenue_current - revenue_previous) / revenue_previous.abs();
            let divergence = ar_growth - revenue_growth;
            output.rows.push(quality_row(
                entity_name,
                period,
                "receivables vs revenue growth",
                divergence,
                "value <= 0.10",
                divergence > Decimal::new(10, 2),
                "growth(accounts_receivable)-growth(revenue)",
            ));
        }
    }
    for card in &output.provenance {
        let Some(key) = &card.series_key else {
            continue;
        };
        let metric = canonical_metric(&key.metric);
        if metric.contains("one_off")
            || metric.contains("exceptional")
            || metric.contains("non_recurring")
        {
            output.rows.push(vec![
                text(key.entity_name.clone()),
                text(key.period.clone()),
                text("reported one-off item"),
                exact(
                    primary_value(card).cloned().unwrap_or_default(),
                    Some(card.id.clone()),
                ),
                text("manual classification required"),
                text("review"),
            ]);
        }
    }
    output.methodology = "Earnings quality combines the governed cash-flow screen with exact receivables-vs-revenue divergence and explicitly reported one-off items. Missing classifications are not inferred.".into();
    Ok(output)
}

fn anomaly_timeline(database: &Database, plan: &SkillPlan) -> Result<SkillDataset, ResolveError> {
    let cards = structured_cards(database, plan)?;
    let mut groups = BTreeMap::<(String, String, String), Vec<&EvidenceCard>>::new();
    for card in &cards {
        let Some(key) = &card.series_key else {
            continue;
        };
        groups
            .entry((
                key.entity_id.clone(),
                key.entity_name.clone(),
                key.metric.clone(),
            ))
            .or_default()
            .push(card);
    }
    let mut ranked = Vec::<(Decimal, Vec<CellValue>)>::new();
    let mut gaps = Vec::new();
    for ((entity_id, entity_name, metric), mut series) in groups {
        series.sort_by_key(|card| {
            card.series_key
                .as_ref()
                .map(|key| key.period_ordinal)
                .unwrap_or_default()
        });
        series.dedup_by_key(|card| {
            card.series_key
                .as_ref()
                .map(|key| key.period_ordinal)
                .unwrap_or_default()
        });
        let deltas = series
            .windows(2)
            .filter_map(|pair| {
                let earlier = decimal_card(&pair[0])?;
                let later = decimal_card(&pair[1])?;
                Some((pair[1], later - earlier, format!("{later}-{earlier}")))
            })
            .collect::<Vec<_>>();
        if deltas.len() < 2 {
            gaps.push(DataGap {
                key: format!("{entity_id}:{metric}"),
                reason: "At least three exact periods are required for anomaly ranking".into(),
            });
            continue;
        }
        let mean = deltas.iter().map(|(_, delta, _)| *delta).sum::<Decimal>()
            / Decimal::from(deltas.len() as u64);
        let variance = deltas
            .iter()
            .map(|(_, delta, _)| (*delta - mean) * (*delta - mean))
            .sum::<Decimal>()
            / Decimal::from(deltas.len() as u64);
        if variance.is_zero() {
            gaps.push(DataGap {
                key: format!("{entity_id}:{metric}:variance"),
                reason: "All observed changes are identical; z-score variance is zero".into(),
            });
            continue;
        }
        for (card, delta, expression) in deltas {
            let squared_score = ((delta - mean) * (delta - mean)) / variance;
            let period = card
                .series_key
                .as_ref()
                .expect("series card has key")
                .period
                .clone();
            ranked.push((
                squared_score,
                vec![
                    text(entity_name.clone()),
                    text(metric.clone()),
                    text(period),
                    derived_decimal(delta, expression),
                    derived_decimal(squared_score, "(change-mean(change))^2/variance(change)"),
                    text(if squared_score >= Decimal::from(4) {
                        "flag"
                    } else {
                        "clear"
                    }),
                ],
            ));
        }
    }
    ranked.sort_by_key(|entry| std::cmp::Reverse(entry.0));
    let empty = GroundedAnswer {
        claims: Vec::new(),
        cards: Vec::new(),
        charts: Vec::new(),
        unsupported: Vec::new(),
        coverage: GroundingCoverage::default(),
    };
    let charts = grounding::suggest_charts(&empty, &cards, None);
    let mut output = dataset(
        [
            "entity",
            "metric",
            "period",
            "change",
            "z-score squared",
            "status",
        ],
        ranked.into_iter().map(|(_, row)| row).collect(),
        cards,
        gaps,
        "Metric changes are ranked by the exact squared z-score, avoiding floating-point square roots while preserving the same anomaly ordering. A squared score of four corresponds to two standard deviations.",
    );
    output.charts = charts;
    Ok(output)
}

fn going_concern_screen(
    database: &Database,
    plan: &SkillPlan,
) -> Result<SkillDataset, ResolveError> {
    let cards = structured_cards(database, plan)?;
    let coordinates = metric_coordinates(&cards);
    let mut rows = Vec::new();
    let mut gaps = Vec::new();
    for (entity_id, series) in entity_periods(&cards) {
        let Some((_, period, entity_name)) = series.last() else {
            continue;
        };
        let value = |metric: &str| {
            coordinates
                .get(&(entity_id.clone(), period.clone(), metric.to_owned()))
                .and_then(decimal_card)
        };
        for (indicator, metric) in [
            ("negative net income", "net_income"),
            ("negative operating cash flow", "operating_cash_flow"),
            ("negative equity", "total_equity"),
        ] {
            if let Some(value) = value(metric) {
                rows.push(quality_row(
                    entity_name,
                    period,
                    indicator,
                    value,
                    "value >= 0",
                    value < Decimal::ZERO,
                    metric,
                ));
            } else {
                gaps.push(DataGap {
                    key: format!("{entity_id}:{period}:{metric}"),
                    reason: format!("Missing exact {metric}"),
                });
            }
        }
        if let (Some(current_assets), Some(current_liabilities)) =
            (value("current_assets"), value("current_liabilities"))
        {
            if !current_liabilities.is_zero() {
                let ratio = current_assets / current_liabilities;
                rows.push(quality_row(
                    entity_name,
                    period,
                    "current ratio below one",
                    ratio,
                    "value >= 1",
                    ratio < Decimal::ONE,
                    "current_assets/current_liabilities",
                ));
            }
        } else {
            gaps.push(DataGap {
                key: format!("{entity_id}:{period}:current_ratio"),
                reason: "Missing exact current assets or current liabilities".into(),
            });
        }
    }
    Ok(dataset(
        [
            "entity",
            "period",
            "indicator",
            "value",
            "threshold",
            "status",
        ],
        rows,
        cards,
        gaps,
        "The governed going-concern battery checks latest-period profitability, operating cash flow, equity, and liquidity. It is a deterministic screen, not a legal or audit conclusion.",
    ))
}

#[derive(Clone)]
struct SegmentObservation {
    entity_id: String,
    entity_name: String,
    segment: String,
    metric: String,
    period: String,
    period_ordinal: i64,
    unit: Option<String>,
    value: Decimal,
    card_id: String,
    display_value: String,
}

fn parse_segment_metric(metric: &str) -> Option<(String, String)> {
    if let Some(rest) = metric.strip_prefix("segment:") {
        let mut parts = rest.splitn(2, ':');
        let segment = parts.next()?.trim();
        let measure = parts.next()?.trim();
        return (!segment.is_empty() && !measure.is_empty())
            .then(|| (segment.to_owned(), canonical_metric(measure)));
    }
    if let Some(rest) = metric.strip_prefix("segment__") {
        let mut parts = rest.splitn(2, "__");
        let segment = parts.next()?.trim();
        let measure = parts.next()?.trim();
        return (!segment.is_empty() && !measure.is_empty())
            .then(|| (segment.to_owned(), canonical_metric(measure)));
    }
    let mut parts = metric.splitn(3, ':');
    let measure = parts.next()?.trim();
    let marker = parts.next()?.trim();
    let segment = parts.next()?.trim();
    (marker.eq_ignore_ascii_case("segment") && !measure.is_empty() && !segment.is_empty())
        .then(|| (segment.to_owned(), canonical_metric(measure)))
}

fn segment_analysis(database: &Database, _plan: &SkillPlan) -> Result<SkillDataset, ResolveError> {
    let all_cards = all_fact_cards(database)?;
    let mut cards = Vec::new();
    let mut observations = Vec::new();
    let mut gaps = Vec::new();
    for mut card in all_cards {
        let Some(key) = card.series_key.clone() else {
            continue;
        };
        let Some((segment, metric)) = parse_segment_metric(&key.metric) else {
            continue;
        };
        let Some(raw_value) = primary_value(&card).and_then(|value| numeric_input(value)) else {
            gaps.push(DataGap {
                key: format!("{}:{}:{}", key.entity_id, segment, key.period),
                reason: "Segment value is not an exact decimal".into(),
            });
            continue;
        };
        let Ok(value) = Decimal::from_str(&raw_value) else {
            continue;
        };
        card.id = format!("E{}", cards.len() + 1);
        observations.push(SegmentObservation {
            entity_id: key.entity_id,
            entity_name: key.entity_name,
            segment,
            metric,
            period: key.period,
            period_ordinal: key.period_ordinal,
            unit: key.unit,
            value,
            card_id: card.id.clone(),
            display_value: primary_value(&card).cloned().unwrap_or_default(),
        });
        cards.push(card);
    }
    let mut totals = BTreeMap::<(String, String, i64), Vec<Decimal>>::new();
    let mut histories = BTreeMap::<(String, String, String), Vec<(i64, Decimal)>>::new();
    for observation in &observations {
        totals
            .entry((
                observation.entity_id.clone(),
                observation.metric.clone(),
                observation.period_ordinal,
            ))
            .or_default()
            .push(observation.value);
        histories
            .entry((
                observation.entity_id.clone(),
                observation.segment.clone(),
                observation.metric.clone(),
            ))
            .or_default()
            .push((observation.period_ordinal, observation.value));
    }
    for history in histories.values_mut() {
        history.sort_by_key(|(period, _)| *period);
    }
    observations.sort_by(|left, right| {
        left.entity_name
            .cmp(&right.entity_name)
            .then(left.metric.cmp(&right.metric))
            .then(left.period_ordinal.cmp(&right.period_ordinal))
            .then(left.segment.cmp(&right.segment))
    });
    let mut rows = Vec::new();
    for observation in &observations {
        let values = totals
            .get(&(
                observation.entity_id.clone(),
                observation.metric.clone(),
                observation.period_ordinal,
            ))
            .expect("segment total group exists");
        let total = values.iter().copied().sum::<Decimal>();
        let contribution = if total.is_zero() {
            missing("Segment total is zero")
        } else {
            derived_decimal(
                observation.value / total,
                format!("{}/{}", observation.value, total),
            )
        };
        let history = histories
            .get(&(
                observation.entity_id.clone(),
                observation.segment.clone(),
                observation.metric.clone(),
            ))
            .expect("segment history exists");
        let growth = history
            .iter()
            .position(|(period, _)| *period == observation.period_ordinal)
            .and_then(|index| index.checked_sub(1).map(|previous| history[previous].1))
            .filter(|previous| !previous.is_zero())
            .map_or_else(
                || missing("No non-zero prior segment period"),
                |previous| {
                    derived_decimal(
                        (observation.value - previous) / previous.abs(),
                        format!("({}-{})/abs({})", observation.value, previous, previous),
                    )
                },
            );
        rows.push(vec![
            text(observation.entity_name.clone()),
            text(observation.segment.clone()),
            text(observation.metric.clone()),
            text(observation.period.clone()),
            exact(
                observation.display_value.clone(),
                Some(observation.card_id.clone()),
            ),
            derived_decimal(
                total,
                values
                    .iter()
                    .map(|value| decimal_text(*value))
                    .collect::<Vec<_>>()
                    .join("+"),
            ),
            contribution,
            growth,
            text(observation.unit.clone().unwrap_or_default()),
        ]);
    }
    if observations.is_empty() {
        gaps.push(DataGap {
            key: "reported_segments".into(),
            reason: "No exact facts use the governed segment:<segment>:<metric> coordinate format"
                .into(),
        });
    }
    let empty = GroundedAnswer {
        claims: Vec::new(),
        cards: Vec::new(),
        charts: Vec::new(),
        unsupported: Vec::new(),
        coverage: GroundingCoverage::default(),
    };
    let charts = grounding::suggest_charts(&empty, &cards, None);
    let mut output = dataset(
        [
            "entity",
            "segment",
            "metric",
            "period",
            "exact value",
            "segment total",
            "contribution",
            "growth",
            "unit",
        ],
        rows,
        cards,
        gaps,
        "The segment set is discovered only from exact governed segment coordinates. Contributions and growth are computed with exact decimals; absent prior periods and zero totals remain explicit gaps.",
    );
    output.charts = charts;
    Ok(output)
}

fn parse_decimal_parameter(value: &str) -> Option<Decimal> {
    let trimmed = value.trim();
    if let Some(percent) = trimmed.strip_suffix('%') {
        return Decimal::from_str(percent.trim())
            .ok()
            .map(|value| value / Decimal::from(100));
    }
    Decimal::from_str(trimmed).ok()
}

fn sensitivity_table(plan: &SkillPlan) -> Result<SkillDataset, ResolveError> {
    let parameters = plan
        .request
        .lines()
        .flat_map(|line| line.split(';'))
        .filter_map(|part| part.split_once('='))
        .map(|(key, value)| (key.trim().to_ascii_lowercase(), value.trim().to_owned()))
        .collect::<BTreeMap<_, _>>();
    let base = parameters
        .get("base")
        .and_then(|value| parse_decimal_parameter(value));
    let rows = parameters
        .get("rows")
        .or_else(|| parameters.get("row_values"))
        .map(|value| {
            value
                .split(',')
                .filter_map(parse_decimal_parameter)
                .collect::<Vec<_>>()
        });
    let columns = parameters
        .get("columns")
        .or_else(|| parameters.get("column_values"))
        .map(|value| {
            value
                .split(',')
                .filter_map(parse_decimal_parameter)
                .collect::<Vec<_>>()
        });
    let operation = parameters.get("operation").map(String::as_str);
    let valid = base.is_some()
        && rows
            .as_ref()
            .is_some_and(|values| !values.is_empty() && values.len() <= 25)
        && columns
            .as_ref()
            .is_some_and(|values| !values.is_empty() && values.len() <= 25)
        && matches!(operation, Some("multiplicative" | "additive"));
    if !valid {
        return Ok(dataset(
            ["row input", "column input", "computed value", "operation"],
            Vec::new(),
            Vec::new(),
            vec![DataGap {
                key: "sensitivity_parameters".into(),
                reason: "Use explicit base=<decimal>; rows=<comma-separated decimals or percentages>; columns=<...>; operation=multiplicative|additive (maximum 25 by 25)".into(),
            }],
            "Sensitivity execution requires explicit user-authored inputs and one of two governed operations; no range, base case, or formula is inferred.",
        ));
    }
    let base = base.expect("validated sensitivity base");
    let row_values = rows.expect("validated sensitivity rows");
    let column_values = columns.expect("validated sensitivity columns");
    let operation = operation.expect("validated sensitivity operation");
    let mut output_rows = Vec::new();
    for row in row_values {
        for column in &column_values {
            let (value, expression) = if operation == "multiplicative" {
                (
                    base * (Decimal::ONE + row) * (Decimal::ONE + *column),
                    format!("{base}*(1+{row})*(1+{column})"),
                )
            } else {
                (base + row + *column, format!("{base}+{row}+{column}"))
            };
            output_rows.push(vec![
                text(decimal_text(row)),
                text(decimal_text(*column)),
                derived_decimal(value, expression),
                text(operation),
            ]);
        }
    }
    Ok(dataset(
        ["row input", "column input", "computed value", "operation"],
        output_rows,
        Vec::new(),
        Vec::new(),
        "Every grid cell is computed with exact decimals from explicit user parameters. Multiplicative means base×(1+row)×(1+column); additive means base+row+column.",
    ))
}

fn red_flag_checklist(database: &Database, plan: &SkillPlan) -> Result<SkillDataset, ResolveError> {
    let payloads = database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT finding.payload
             FROM findings finding
             JOIN runs run ON run.id = finding.run_id
             WHERE run.thread_id = ?1
               AND run.id = (
                 SELECT candidate.id FROM runs candidate
                 WHERE candidate.thread_id = ?1
                   AND EXISTS (SELECT 1 FROM findings present WHERE present.run_id = candidate.id)
                 ORDER BY candidate.created_at DESC, candidate.id DESC LIMIT 1
               )
             ORDER BY CASE finding.severity WHEN 'high' THEN 0 WHEN 'medium' THEN 1 ELSE 2 END,
                      finding.fingerprint COLLATE BINARY",
        )?;
        statement
            .query_map([plan.thread_id.to_string()], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()
    })?;
    let findings = payloads
        .into_iter()
        .map(|payload| serde_json::from_str::<Finding>(&payload))
        .collect::<Result<Vec<_>, _>>()?;
    let mut provenance = Vec::new();
    let mut rows = Vec::new();
    for (index, finding) in findings.iter().enumerate() {
        let card_id = format!("E{}", index + 1);
        let mut values = BTreeMap::new();
        for (metric_index, (key, value)) in finding.metrics.iter().enumerate() {
            values.insert(format!("V{}", metric_index + 1), value.clone());
            values.insert(format!("metric:{key}"), value.clone());
        }
        provenance.push(EvidenceCard {
            id: card_id.clone(),
            kind: EvidenceKind::Finding,
            label: finding.headline.clone(),
            summary: finding.headline.clone(),
            values,
            series_key: None,
            citation: Some(finding.evidence.first.citation.clone()),
            source_kind: SourceKind::Derived,
            as_of: finding.evidence.as_of,
            confidence: finding.weakest_link_confidence,
            used_by: Vec::new(),
        });
        let metrics = finding
            .metrics
            .iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect::<Vec<_>>()
            .join("; ");
        rows.push(vec![
            text(format!("{:?}", finding.severity).to_ascii_lowercase()),
            text(format!("{:?}", finding.lifecycle).to_ascii_lowercase()),
            text(finding.detector.clone()),
            text(finding.headline.clone()),
            text(finding.rule.clone()),
            text(finding.entities.join(", ")),
            exact(metrics, Some(card_id)),
        ]);
    }
    let gaps = findings
        .is_empty()
        .then(|| DataGap {
            key: "latest_run".into(),
            reason: "The thread has no detector findings to review".into(),
        })
        .into_iter()
        .collect();
    Ok(dataset(
        [
            "severity",
            "lifecycle",
            "detector",
            "flag",
            "rule",
            "entities",
            "exact metrics",
        ],
        rows,
        provenance,
        gaps,
        "Flags are copied only from the latest persisted detector run. Optional narration may frame a flag but cannot create, delete, or alter one.",
    ))
}

#[derive(Clone)]
struct DiffChunk {
    document_id: String,
    backend_record_id: String,
    text: String,
    page: u32,
    bbox: BBox,
    as_of: i64,
}

fn filing_diff(database: &Database, plan: &SkillPlan) -> Result<SkillDataset, ResolveError> {
    let mut documents = database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT document.id
             FROM thread_documents scoped
             JOIN documents document ON document.id = scoped.document_id
             WHERE scoped.thread_id = ?1
             ORDER BY scoped.attached_at DESC, document.id DESC LIMIT 2",
        )?;
        statement
            .query_map([plan.thread_id.to_string()], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()
    })?;
    documents.reverse();
    if documents.len() != 2 {
        return Ok(dataset(
            ["change", "position", "earlier filing", "later filing"],
            Vec::new(),
            Vec::new(),
            vec![DataGap {
                key: "filing_pair".into(),
                reason: format!(
                    "Exactly two attached filings are required; found {}",
                    documents.len()
                ),
            }],
            "The filing diff compares two thread-attached documents in attachment order.",
        ));
    }
    let load = |document_id: &str| -> Result<Vec<DiffChunk>, ResolveError> {
        Ok(database.with_connection(|connection| {
            let mut statement = connection.prepare(
                "SELECT chunk.document_id,
                        COALESCE(document.backend_record_id, document.id),
                        chunk.ordinal, chunk.text, COALESCE(chunk.page, 0),
                        COALESCE(chunk.bbox, '{}'),
                        COALESCE(document.fetched_at, document.indexed_at, 0)
                 FROM chunks chunk JOIN documents document ON document.id = chunk.document_id
                 WHERE chunk.document_id = ?1 ORDER BY chunk.ordinal",
            )?;
            statement
                .query_map([document_id], |row| {
                    let bbox = row.get::<_, String>(5)?;
                    Ok(DiffChunk {
                        document_id: row.get(0)?,
                        backend_record_id: row.get(1)?,
                        text: row.get(3)?,
                        page: row.get(4)?,
                        bbox: serde_json::from_str(&bbox).unwrap_or(BBox {
                            x1: 0.0,
                            y1: 0.0,
                            x2: 0.0,
                            y2: 0.0,
                        }),
                        as_of: row.get(6)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()
        })?)
    };
    let earlier = load(&documents[0])?;
    let later = load(&documents[1])?;
    let mut provenance = Vec::new();
    let mut rows = Vec::new();
    for index in 0..earlier.len().max(later.len()) {
        let before = earlier.get(index);
        let after = later.get(index);
        let change = match (before, after) {
            (Some(before), Some(after)) if before.text == after.text => "unchanged",
            (Some(_), Some(_)) => "changed",
            (Some(_), None) => "removed",
            (None, Some(_)) => "added",
            (None, None) => unreachable!("bounded by the longer filing"),
        };
        let before_id = before.map(|chunk| {
            let id = format!("E{}", provenance.len() + 1);
            provenance.push(diff_chunk_card(chunk, &id));
            id
        });
        let after_id = after.map(|chunk| {
            let id = format!("E{}", provenance.len() + 1);
            provenance.push(diff_chunk_card(chunk, &id));
            id
        });
        rows.push(vec![
            text(change),
            exact((index + 1).to_string(), None),
            before.map_or_else(
                || missing("Section was not present"),
                |chunk| exact(chunk.text.clone(), before_id),
            ),
            after.map_or_else(
                || missing("Section was not present"),
                |chunk| exact(chunk.text.clone(), after_id),
            ),
        ]);
    }
    let gaps = (earlier.is_empty() || later.is_empty())
        .then(|| DataGap {
            key: "indexed_text".into(),
            reason: "One or both filings have no indexed text chunks".into(),
        })
        .into_iter()
        .collect();
    Ok(dataset(
        ["change", "position", "earlier filing", "later filing"],
        rows,
        provenance,
        gaps,
        "Text chunks are aligned by deterministic document order and compared byte-for-byte. Added, removed, and changed content is never inferred by the model.",
    ))
}

fn diff_chunk_card(chunk: &DiffChunk, id: &str) -> EvidenceCard {
    EvidenceCard {
        id: id.into(),
        kind: EvidenceKind::Chunk,
        label: format!("{} · page {}", chunk.document_id, chunk.page),
        summary: "{V1}".into(),
        values: BTreeMap::from([("V1".into(), chunk.text.clone())]),
        series_key: None,
        citation: Some(Citation {
            document_id: chunk.document_id.clone(),
            backend_record_id: chunk.backend_record_id.clone(),
            page: chunk.page,
            bbox: chunk.bbox.clone(),
            record_as_of: timestamp_datetime(chunk.as_of),
        }),
        source_kind: SourceKind::LocalDocument,
        as_of: timestamp_datetime(chunk.as_of),
        confidence: 1.0,
        used_by: Vec::new(),
    }
}

fn clipped_excerpt(value: &str, limit: usize) -> String {
    let trimmed = value.trim();
    if trimmed.chars().count() <= limit {
        return trimmed.to_owned();
    }
    let mut output = trimmed.chars().take(limit).collect::<String>();
    output.push('…');
    output
}

fn exact_figure_tokens(value: &str) -> String {
    value
        .split_whitespace()
        .map(|token| {
            token.trim_matches(|character: char| {
                !character.is_ascii_alphanumeric()
                    && !matches!(character, '.' | ',' | '%' | '-' | '+' | '(' | ')')
            })
        })
        .filter(|token| token.chars().any(|character| character.is_ascii_digit()))
        .take(24)
        .collect::<Vec<_>>()
        .join(", ")
}

fn summarize_filing(database: &Database, plan: &SkillPlan) -> Result<SkillDataset, ResolveError> {
    let chunks = attached_chunks(database, plan.thread_id)?;
    let mut sections = BTreeMap::<(String, String), Vec<IndexedChunk>>::new();
    for chunk in chunks {
        let section = chunk
            .section
            .clone()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| format!("Page {}", chunk.page));
        sections
            .entry((chunk.document_id.clone(), section))
            .or_default()
            .push(chunk);
    }
    let mut rows = Vec::new();
    let mut provenance = Vec::new();
    for ((document, section), mut candidates) in sections {
        candidates.sort_by_key(|chunk| chunk.ordinal);
        let Some(representative) = candidates
            .iter()
            .find(|chunk| !chunk.text.trim().is_empty())
        else {
            continue;
        };
        let excerpt = clipped_excerpt(&representative.text, 600);
        let figures = exact_figure_tokens(&excerpt);
        let card_id = format!("E{}", provenance.len() + 1);
        provenance.push(indexed_chunk_card(
            representative,
            &card_id,
            excerpt.clone(),
        ));
        rows.push(vec![
            text(document),
            text(section),
            exact(representative.page.to_string(), Some(card_id.clone())),
            exact(excerpt, Some(card_id.clone())),
            if figures.is_empty() {
                missing("No figure token in the selected section excerpt")
            } else {
                exact(figures, Some(card_id))
            },
            exact(candidates.len().to_string(), None),
        ]);
    }
    let gaps = rows
        .is_empty()
        .then(|| DataGap {
            key: "filing_sections".into(),
            reason: "No indexed sections are attached to the thread".into(),
        })
        .into_iter()
        .collect();
    Ok(dataset(
        [
            "document",
            "section",
            "source page",
            "verbatim section digest",
            "figure tokens",
            "indexed spans",
        ],
        rows,
        provenance,
        gaps,
        "Each section is represented by a deterministic verbatim source excerpt and exact figure-token extraction. Optional prose may summarize these packets only after the grounding verifier; the resolver itself never paraphrases or invents a figure.",
    ))
}

fn transcript_speaker(line: &str) -> Option<(&str, &str)> {
    let (speaker, quote) = line.split_once(':')?;
    let speaker = speaker
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .trim();
    let quote = quote.trim();
    let valid = !speaker.is_empty()
        && speaker.chars().count() <= 80
        && speaker.chars().any(char::is_alphabetic)
        && speaker.chars().all(|character| {
            character.is_alphanumeric() || matches!(character, ' ' | '.' | '-' | '_' | '\'')
        });
    (valid && !quote.is_empty()).then_some((speaker, quote))
}

fn transcript_analysis(
    database: &Database,
    plan: &SkillPlan,
) -> Result<SkillDataset, ResolveError> {
    let chunks = attached_chunks(database, plan.thread_id)?;
    let mut rows = Vec::new();
    let mut provenance = Vec::new();
    for chunk in chunks {
        let mut byte_offset = 0_usize;
        for line in chunk.text.split_inclusive('\n') {
            let content = line.trim_end_matches(['\r', '\n']);
            if let Some((speaker, quote)) = transcript_speaker(content) {
                let quote_in_line = content.find(quote).unwrap_or_default();
                let quote_offset = byte_offset + quote_in_line;
                let card_id = format!("E{}", provenance.len() + 1);
                provenance.push(indexed_chunk_card(&chunk, &card_id, quote.to_owned()));
                rows.push(vec![
                    text(chunk.document_id.clone()),
                    exact(chunk.page.to_string(), Some(card_id.clone())),
                    text(speaker),
                    text(
                        chunk
                            .section
                            .clone()
                            .unwrap_or_else(|| "unclassified".into()),
                    ),
                    exact(quote_offset.to_string(), Some(card_id.clone())),
                    exact(quote, Some(card_id)),
                ]);
            }
            byte_offset += line.len();
        }
    }
    let gaps = rows
        .is_empty()
        .then(|| DataGap {
            key: "speaker_segments".into(),
            reason: "No indexed lines use the governed SPEAKER: quote transcript form".into(),
        })
        .into_iter()
        .collect();
    Ok(dataset(
        [
            "document",
            "page",
            "speaker",
            "topic group",
            "UTF-8 byte offset",
            "verbatim quote",
        ],
        rows,
        provenance,
        gaps,
        "Speaker turns are segmented only from explicit SPEAKER: text. Every quote is copied verbatim with its UTF-8 byte offset and source rectangle; topic grouping uses only the indexed section label.",
    ))
}

fn export_memo(database: &Database, plan: &SkillPlan) -> Result<SkillDataset, ResolveError> {
    let cards = thread_cards(database, plan.thread_id)?;
    let mut rows = Vec::new();
    for card in &cards {
        let section = match card.kind {
            EvidenceKind::Finding => "Risk flags",
            EvidenceKind::Fact | EvidenceKind::PublicObservation => "Key figures",
            EvidenceKind::Chunk | EvidenceKind::LibraryPassage => "Source notes",
            EvidenceKind::Edge => "Relationships",
            EvidenceKind::RegisterEntry => "Register evidence",
        };
        if card.values.is_empty() {
            rows.push(vec![
                text(section),
                text(card.label.clone()),
                text(card.summary.clone()),
                text(source_kind(card)),
            ]);
        } else {
            for value in card.values.values() {
                rows.push(vec![
                    text(section),
                    text(card.label.clone()),
                    exact(value.clone(), Some(card.id.clone())),
                    text(source_kind(card)),
                ]);
            }
        }
    }
    let gaps = cards
        .is_empty()
        .then(|| DataGap {
            key: "verified_thread_material".into(),
            reason: "The thread has no persisted verified evidence to export".into(),
        })
        .into_iter()
        .collect();
    let empty = GroundedAnswer {
        claims: Vec::new(),
        cards: Vec::new(),
        charts: Vec::new(),
        unsupported: Vec::new(),
        coverage: GroundingCoverage::default(),
    };
    let charts = grounding::suggest_charts(&empty, &cards, None);
    let mut output = dataset(
        ["section", "evidence", "verified content", "source"],
        rows,
        cards,
        gaps,
        "The memo is assembled from persisted, verifier-approved thread evidence and is not gated on formal run review state. Every exported figure retains its evidence-card reference.",
    );
    output.charts = charts;
    Ok(output)
}

fn variance_bridge(database: &Database, plan: &SkillPlan) -> Result<SkillDataset, ResolveError> {
    let cards = structured_cards(database, plan)?;
    let request = plan.request.to_ascii_lowercase().replace(' ', "_");
    let mut by_metric = BTreeMap::<(String, String), Vec<&EvidenceCard>>::new();
    for card in &cards {
        let Some(key) = &card.series_key else {
            continue;
        };
        by_metric
            .entry((key.entity_id.clone(), key.metric.clone()))
            .or_default()
            .push(card);
    }
    let target = by_metric
        .iter_mut()
        .filter(|((_, metric), values)| request.contains(metric) && values.len() >= 2)
        .min_by_key(|((entity, metric), _)| (entity.clone(), metric.clone()));
    let Some(((entity_id, target_metric), target_values)) = target else {
        return Ok(dataset(
            ["step", "kind", "exact value"],
            Vec::new(),
            cards,
            vec![DataGap {
                key: "bridge_target".into(),
                reason: "Name a target metric with at least two resolved periods".into(),
            }],
            "A variance bridge requires an explicit two-period target and exact driver values.",
        ));
    };
    target_values.sort_by_key(|card| {
        card.series_key
            .as_ref()
            .map(|key| key.period_ordinal)
            .unwrap_or_default()
    });
    let before = &target_values[target_values.len() - 2];
    let after = target_values.last().expect("target has two values");
    let before_key = before.series_key.as_ref().expect("series card has key");
    let after_key = after.series_key.as_ref().expect("series card has key");
    let before_numeric = primary_value(before)
        .and_then(|value| numeric_input(value))
        .ok_or_else(|| ResolveError::Unsupported("bridge target is not an exact decimal".into()))?;
    let after_numeric = primary_value(after)
        .and_then(|value| numeric_input(value))
        .ok_or_else(|| ResolveError::Unsupported("bridge target is not an exact decimal".into()))?;
    let target_delta = tools::evaluate(&ArithmeticExpression::Subtract {
        left: after_numeric.clone(),
        right: before_numeric.clone(),
    })
    .map_err(|error| ResolveError::Unsupported(error.to_string()))?;
    let mut drivers = cards
        .iter()
        .filter(|card| {
            card.series_key.as_ref().is_some_and(|key| {
                key.entity_id == *entity_id
                    && key.metric != *target_metric
                    && key.metric.starts_with("driver_")
                    && key.period_ordinal == after_key.period_ordinal
                    && key.unit == before_key.unit
            })
        })
        .collect::<Vec<_>>();
    drivers.sort_by_key(|card| {
        card.series_key
            .as_ref()
            .map(|key| key.metric.clone())
            .unwrap_or_default()
    });
    if drivers.is_empty() {
        return Ok(dataset(
            ["step", "kind", "exact value"],
            Vec::new(),
            cards,
            vec![DataGap {
                key: "bridge_drivers".into(),
                reason: "No exact driver_* metrics were resolved for the comparison period".into(),
            }],
            "A variance bridge requires explicit driver_* facts in the target unit and comparison period.",
        ));
    }
    let driver_values = drivers
        .iter()
        .map(|card| {
            primary_value(card)
                .and_then(|value| numeric_input(value))
                .ok_or_else(|| {
                    ResolveError::Unsupported("bridge driver is not an exact decimal".into())
                })
        })
        .collect::<Result<Vec<_>, _>>()?;
    let driver_total = tools::evaluate(&ArithmeticExpression::Add {
        values: driver_values.clone(),
    })
    .map_err(|error| ResolveError::Unsupported(error.to_string()))?;
    let difference = tools::evaluate(&ArithmeticExpression::Subtract {
        left: target_delta.clone(),
        right: driver_total.clone(),
    })
    .map_err(|error| ResolveError::Unsupported(error.to_string()))?;
    if difference != "0" {
        return Err(ResolveError::BridgeDoesNotClose {
            target_delta,
            driver_total,
        });
    }
    let mut rows = vec![vec![
        text(before_key.period.clone()),
        text("opening"),
        exact(
            primary_value(before).expect("target has value").clone(),
            Some(before.id.clone()),
        ),
    ]];
    for (card, value) in drivers.iter().zip(&driver_values) {
        let key = card.series_key.as_ref().expect("driver has key");
        rows.push(vec![
            text(key.metric.trim_start_matches("driver_").replace('_', " ")),
            text("driver"),
            exact(
                primary_value(card).expect("driver has value").clone(),
                Some(card.id.clone()),
            ),
        ]);
        debug_assert!(
            numeric_input(primary_value(card).expect("driver value")).as_ref() == Some(value)
        );
    }
    rows.push(vec![
        text(after_key.period.clone()),
        text("closing"),
        exact(
            primary_value(after).expect("target has value").clone(),
            Some(after.id.clone()),
        ),
    ]);
    let points = std::iter::once((
        before_key.period.clone(),
        before_numeric.clone(),
        before.id.clone(),
    ))
    .chain(drivers.iter().zip(&driver_values).map(|(card, value)| {
        (
            card.series_key
                .as_ref()
                .expect("driver has key")
                .metric
                .trim_start_matches("driver_")
                .replace('_', " "),
            value.clone(),
            card.id.clone(),
        )
    }))
    .chain(std::iter::once((
        after_key.period.clone(),
        after_numeric,
        after.id.clone(),
    )))
    .enumerate()
    .map(|(index, (label, value, card_id))| DataPoint {
        x: label,
        x_ordinal: index as i64,
        y: Some(value),
        card_id: Some(card_id),
    })
    .collect::<Vec<_>>();
    let chart = ChartSpec::new(
        format!("bridge:{entity_id}:{target_metric}:{}", after_key.period_ordinal),
        AnswerChartKind::Waterfall,
        format!("{} {} variance bridge", before_key.entity_name, target_metric),
        AxisSpec {
            id: "step".into(),
            label: "Step".into(),
            unit: None,
        },
        vec![AxisSpec {
            id: "value".into(),
            label: target_metric.clone(),
            unit: before_key.unit.clone(),
        }],
        vec![SeriesSpec {
            id: "bridge".into(),
            label: target_metric.clone(),
            points,
            kind_override: None,
            axis: 0,
        }],
        NumberFormat {
            unit: before_key.unit.clone(),
            decimals: None,
            preserve_exact: true,
        },
        "Opening value, exact drivers, and closing value; the resolver rejects any non-zero reconciliation difference.".into(),
        std::iter::once(before.id.clone())
            .chain(drivers.iter().map(|card| card.id.clone()))
            .chain(std::iter::once(after.id.clone()))
            .collect(),
    )
    .with_annotations(vec![Annotation {
        label: "Verified closing target".into(),
        x: Some(after_key.period.clone()),
        y: primary_value(after).cloned(),
    }]);
    let mut output = dataset(
        ["step", "kind", "exact value"],
        rows,
        cards,
        Vec::new(),
        "The bridge is emitted only when exact driver values sum to the exact target change. A non-closing bridge is a hard error.",
    );
    output.charts = vec![chart];
    Ok(output)
}

fn dcf_scaffold(database: &Database, plan: &SkillPlan) -> Result<SkillDataset, ResolveError> {
    let cards = structured_cards(database, plan)?;
    let mut rows = cards
        .iter()
        .filter_map(|card| {
            let key = card.series_key.as_ref()?;
            Some(vec![
                text(key.entity_name.clone()),
                text(key.period.clone()),
                text(key.metric.clone()),
                exact(primary_value(card)?.clone(), Some(card.id.clone())),
                text("historical"),
            ])
        })
        .collect::<Vec<_>>();
    for assumption in [
        "forecast revenue growth",
        "forecast operating margin",
        "WACC",
        "terminal growth",
    ] {
        rows.push(vec![
            text("User input required"),
            text("forecast"),
            text(assumption),
            text(""),
            text("assumption"),
        ]);
    }
    let gaps = cards
        .is_empty()
        .then(|| DataGap {
            key: "historicals".into(),
            reason: "No exact historical facts matched the requested DCF scope".into(),
        })
        .into_iter()
        .collect();
    Ok(dataset(
        ["entity", "period", "line item", "value", "value type"],
        rows,
        cards,
        gaps,
        "Historical cells come from exact local facts. WACC, terminal growth, and every forward operating assumption are intentionally blank for user entry.",
    ))
}

fn extract_matrix(database: &Database, plan: &SkillPlan) -> Result<SkillDataset, ResolveError> {
    let questions = plan
        .request
        .lines()
        .flat_map(|line| line.split(';'))
        .map(str::trim)
        .filter(|question| !question.is_empty())
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let documents = database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT document_id FROM thread_documents
             WHERE thread_id = ?1 ORDER BY attached_at, document_id",
        )?;
        statement
            .query_map([plan.thread_id.to_string()], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()
    })?;
    let mut rows = Vec::new();
    let mut provenance = Vec::new();
    let mut gaps = Vec::new();
    for (question_index, question) in questions.iter().enumerate() {
        let cards = grounding::collect_cards(database, plan.thread_id, question, false, 20)?;
        for document in &documents {
            let matched = cards.iter().find(|card| {
                card.kind == EvidenceKind::Chunk
                    && card
                        .citation
                        .as_ref()
                        .is_some_and(|citation| citation.document_id == *document)
            });
            match matched {
                Some(card) => {
                    let mut card = card.clone();
                    let id = format!("E{}", provenance.len() + 1);
                    card.id = id.clone();
                    let excerpt = materialize_card(&card);
                    provenance.push(card);
                    rows.push(vec![
                        text(question.clone()),
                        text(document.clone()),
                        exact(excerpt, Some(id)),
                    ]);
                }
                None => {
                    let key = format!("question:{}:{document}", question_index + 1);
                    gaps.push(DataGap {
                        key,
                        reason: "No cited indexed passage matched this question-document cell"
                            .into(),
                    });
                    rows.push(vec![
                        text(question.clone()),
                        text(document.clone()),
                        missing("No supported answer in the indexed document"),
                    ]);
                }
            }
        }
    }
    if questions.is_empty() {
        gaps.push(DataGap {
            key: "questions".into(),
            reason: "Provide at least one extraction question".into(),
        });
    }
    if documents.is_empty() {
        gaps.push(DataGap {
            key: "documents".into(),
            reason: "Attach at least one indexed document to the thread".into(),
        });
    }
    Ok(dataset(
        ["question", "document", "grounded result"],
        rows,
        provenance,
        gaps,
        "Each question-document cell contains a verbatim indexed passage with a source card, or an explicit gap. The resolver never fills an unsupported cell with prose.",
    ))
}

fn materialize_card(card: &EvidenceCard) -> String {
    let mut value = card.summary.clone();
    let mut replacements = card.values.iter().collect::<Vec<_>>();
    replacements.sort_by_key(|(key, _)| {
        key.strip_prefix('V')
            .and_then(|number| number.parse::<u32>().ok())
            .unwrap_or(u32::MAX)
    });
    for (key, exact) in replacements {
        value = value.replace(&format!("{{{key}}}"), exact);
    }
    value
}

#[derive(Clone)]
struct IndexedChunk {
    document_id: String,
    backend_record_id: String,
    ordinal: u32,
    text: String,
    page: u32,
    bbox: BBox,
    section: Option<String>,
    as_of: i64,
}

fn attached_chunks(
    database: &Database,
    thread_id: uuid::Uuid,
) -> Result<Vec<IndexedChunk>, ResolveError> {
    Ok(database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT chunk.document_id,
                    COALESCE(document.backend_record_id, document.id),
                    chunk.ordinal, chunk.text, COALESCE(chunk.page, 0),
                    COALESCE(chunk.bbox, '{}'), chunk.section,
                    COALESCE(document.fetched_at, document.indexed_at, 0)
             FROM thread_documents scoped
             JOIN documents document ON document.id = scoped.document_id
             JOIN chunks chunk ON chunk.document_id = document.id
             WHERE scoped.thread_id = ?1
             ORDER BY scoped.attached_at, chunk.document_id, chunk.page, chunk.ordinal",
        )?;
        statement
            .query_map([thread_id.to_string()], |row| {
                let bbox = row.get::<_, String>(5)?;
                Ok(IndexedChunk {
                    document_id: row.get(0)?,
                    backend_record_id: row.get(1)?,
                    ordinal: row.get(2)?,
                    text: row.get(3)?,
                    page: row.get(4)?,
                    bbox: serde_json::from_str(&bbox).unwrap_or(BBox {
                        x1: 0.0,
                        y1: 0.0,
                        x2: 0.0,
                        y2: 0.0,
                    }),
                    section: row.get(6)?,
                    as_of: row.get(7)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()
    })?)
}

fn indexed_chunk_card(chunk: &IndexedChunk, id: &str, value: String) -> EvidenceCard {
    EvidenceCard {
        id: id.into(),
        kind: EvidenceKind::Chunk,
        label: format!(
            "{} · page {} · span {}",
            chunk.document_id, chunk.page, chunk.ordinal
        ),
        summary: "{V1}".into(),
        values: BTreeMap::from([("V1".into(), value)]),
        series_key: None,
        citation: Some(Citation {
            document_id: chunk.document_id.clone(),
            backend_record_id: chunk.backend_record_id.clone(),
            page: chunk.page,
            bbox: chunk.bbox.clone(),
            record_as_of: timestamp_datetime(chunk.as_of),
        }),
        source_kind: SourceKind::LocalDocument,
        as_of: timestamp_datetime(chunk.as_of),
        confidence: 1.0,
        used_by: Vec::new(),
    }
}

fn table_extraction(database: &Database, plan: &SkillPlan) -> Result<SkillDataset, ResolveError> {
    let chunks = attached_chunks(database, plan.thread_id)?;
    let mut documents = BTreeMap::<String, Vec<IndexedChunk>>::new();
    for chunk in chunks {
        documents
            .entry(chunk.document_id.clone())
            .or_default()
            .push(chunk);
    }
    let mut rows = Vec::new();
    let mut provenance = Vec::new();
    let mut gaps = Vec::new();
    for (document_id, document_chunks) in documents {
        for chunk in &document_chunks {
            if !(chunk.bbox.x2 > chunk.bbox.x1 && chunk.bbox.y2 > chunk.bbox.y1) {
                gaps.push(DataGap {
                    key: format!("{}:{}", chunk.document_id, chunk.ordinal),
                    reason: "Indexed span has no usable PDF rectangle".into(),
                });
            }
        }
        let spans = document_chunks
            .iter()
            .map(|chunk| crate::runtime::pdf::PdfTableSpan {
                source_ordinal: chunk.ordinal,
                page: chunk.page,
                text: chunk.text.clone(),
                bbox: chunk.bbox.clone(),
            })
            .collect::<Vec<_>>();
        let detected = crate::runtime::pdf::detect_table_cells(&spans);
        if detected.is_empty() {
            gaps.push(DataGap {
                key: document_id.clone(),
                reason: "No multi-cell geometric table rows were detected in the indexed PDF spans"
                    .into(),
            });
        }
        for cell in detected {
            let Some(source) = document_chunks
                .iter()
                .find(|chunk| chunk.ordinal == cell.source_ordinal)
            else {
                continue;
            };
            let mut source = source.clone();
            source.bbox = cell.bbox.clone();
            source.text = cell.text.clone();
            let card_id = format!("E{}", provenance.len() + 1);
            provenance.push(indexed_chunk_card(&source, &card_id, cell.text.clone()));
            rows.push(vec![
                text(document_id.clone()),
                exact(cell.page.to_string(), Some(card_id.clone())),
                exact(cell.row.to_string(), Some(card_id.clone())),
                exact(cell.column.to_string(), Some(card_id.clone())),
                exact(cell.text, Some(card_id.clone())),
                exact(
                    decimal_text(Decimal::from_f64_retain(cell.bbox.x1).unwrap_or_default()),
                    Some(card_id.clone()),
                ),
                exact(
                    decimal_text(Decimal::from_f64_retain(cell.bbox.y1).unwrap_or_default()),
                    Some(card_id.clone()),
                ),
                exact(
                    decimal_text(Decimal::from_f64_retain(cell.bbox.x2).unwrap_or_default()),
                    Some(card_id.clone()),
                ),
                exact(
                    decimal_text(Decimal::from_f64_retain(cell.bbox.y2).unwrap_or_default()),
                    Some(card_id),
                ),
            ]);
        }
    }
    if rows.is_empty() && gaps.is_empty() {
        gaps.push(DataGap {
            key: "table_geometry".into(),
            reason: "No indexed PDF spans are attached to the thread".into(),
        });
    }
    Ok(dataset(
        [
            "document",
            "page",
            "row",
            "column",
            "cell text",
            "x1",
            "y1",
            "x2",
            "y2",
        ],
        rows,
        provenance,
        gaps,
        "PDF spans are split on visual column separators, clustered into rows by baseline and span height, and accepted only when a row contains multiple cells. Every exported cell retains its own exact source rectangle; missing geometry is never synthesized.",
    ))
}

const CONTROLLED_ACCOUNTS: &[&str] = &[
    "revenue",
    "cost_of_goods_sold",
    "gross_profit",
    "ebit",
    "pretax_income",
    "net_income",
    "operating_cash_flow",
    "capital_expenditure",
    "cash_and_equivalents",
    "accounts_receivable",
    "inventory",
    "current_assets",
    "total_assets",
    "accounts_payable",
    "current_liabilities",
    "total_liabilities",
    "short_term_debt",
    "long_term_debt",
    "total_debt",
    "total_equity",
];

fn normalize_statements(
    database: &Database,
    _plan: &SkillPlan,
) -> Result<SkillDataset, ResolveError> {
    let cards = all_fact_cards(database)?;
    let mut rows = Vec::new();
    let mut gaps = Vec::new();
    for card in &cards {
        let Some(key) = &card.series_key else {
            gaps.push(DataGap {
                key: format!("card:{}:period", card.id),
                reason: "The reported period is not canonical and cannot be normalized".into(),
            });
            continue;
        };
        let canonical = canonical_metric(&key.metric);
        let mapped = CONTROLLED_ACCOUNTS.contains(&canonical.as_str());
        if !mapped {
            gaps.push(DataGap {
                key: format!("{}:{}:{}", key.entity_id, key.period, key.metric),
                reason: "Reported line is not in the controlled chart of accounts".into(),
            });
        }
        rows.push(vec![
            text(key.entity_name.clone()),
            text(key.period.clone()),
            text(key.metric.clone()),
            if mapped {
                text(canonical)
            } else {
                missing("Unmapped controlled account")
            },
            exact(
                primary_value(card).cloned().unwrap_or_default(),
                Some(card.id.clone()),
            ),
            text(if mapped { "mapped" } else { "review" }),
        ]);
    }
    Ok(dataset(
        [
            "entity",
            "period",
            "reported line",
            "canonical account",
            "exact value",
            "status",
        ],
        rows,
        cards,
        gaps,
        "Reported metrics are mapped only through the immutable Rust controlled-account table. Unknown lines remain visible review gaps; the resolver cannot extend the ontology.",
    ))
}

fn reconcile_sources(database: &Database, plan: &SkillPlan) -> Result<SkillDataset, ResolveError> {
    let cards = thread_cards(database, plan.thread_id)?;
    let mut groups = BTreeMap::<(String, String, String), Vec<&EvidenceCard>>::new();
    for card in &cards {
        let Some(key) = &card.series_key else {
            continue;
        };
        groups
            .entry((
                key.entity_name.clone(),
                canonical_metric(&key.metric),
                key.period.clone(),
            ))
            .or_default()
            .push(card);
    }
    let mut rows = Vec::new();
    let mut gaps = Vec::new();
    for ((entity, metric, period), mut observations) in groups {
        observations.sort_by(|left, right| {
            source_kind(left)
                .cmp(&source_kind(right))
                .then(left.id.cmp(&right.id))
        });
        if observations.len() < 2 {
            gaps.push(DataGap {
                key: format!("{entity}:{metric}:{period}"),
                reason: "Only one persisted source observation is available".into(),
            });
            continue;
        }
        let reference = observations[0];
        let reference_value = primary_value(reference).cloned().unwrap_or_default();
        for observation in observations.into_iter().skip(1) {
            let comparison = primary_value(observation).cloned().unwrap_or_default();
            let (delta, status) = match (
                numeric_input(&reference_value).and_then(|value| Decimal::from_str(&value).ok()),
                numeric_input(&comparison).and_then(|value| Decimal::from_str(&value).ok()),
            ) {
                (Some(reference), Some(comparison)) => {
                    let delta = comparison - reference;
                    (
                        derived_decimal(delta, format!("{comparison}-{reference}")),
                        if delta.is_zero() { "agree" } else { "disagree" },
                    )
                }
                _ if reference_value == comparison => (
                    derived_decimal(Decimal::ZERO, "exact text equality"),
                    "agree",
                ),
                _ => (
                    missing("Non-numeric values differ; no numeric delta exists"),
                    "disagree",
                ),
            };
            rows.push(vec![
                text(entity.clone()),
                text(metric.clone()),
                text(period.clone()),
                exact(reference_value.clone(), Some(reference.id.clone())),
                text(source_kind(reference)),
                exact(comparison, Some(observation.id.clone())),
                text(source_kind(observation)),
                delta,
                text(status),
            ]);
        }
    }
    if rows.is_empty() && gaps.is_empty() {
        gaps.push(DataGap {
            key: "comparable_sources".into(),
            reason: "No persisted fact coordinates have two independently cited observations"
                .into(),
        });
    }
    Ok(dataset(
        [
            "entity",
            "metric",
            "period",
            "reference",
            "reference source",
            "comparison",
            "comparison source",
            "exact delta",
            "status",
        ],
        rows,
        cards,
        gaps,
        "Persisted evidence cards are grouped by canonical entity, metric, and period. Every additional source is compared with exact decimal subtraction; disagreements are reported and never resolved by precedence.",
    ))
}

#[derive(Clone)]
struct EdgeRecord {
    id: String,
    source_id: String,
    source_name: String,
    target_id: String,
    target_name: String,
    kind: String,
    period: Option<String>,
    value: Option<String>,
    unit: Option<String>,
    confidence: f32,
    extraction_method: String,
    citation: Citation,
    source_kind: SourceKind,
}

fn edge_records(database: &Database) -> Result<Vec<EdgeRecord>, ResolveError> {
    let rows = database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT edge.id, edge.src, source.canonical_name, edge.dst, target.canonical_name,
                    edge.kind, edge.period, edge.value, edge.unit, edge.confidence,
                    edge.extraction_method, edge.source_document_id, edge.backend_record_id,
                    edge.source_page, edge.source_bbox, edge.fetched_at
             FROM edges edge
             JOIN entities source ON source.id = edge.src
             JOIN entities target ON target.id = edge.dst
             JOIN documents document ON document.id = edge.source_document_id
             WHERE source.in_portfolio = 1 OR target.in_portfolio = 1
             ORDER BY source.canonical_name COLLATE NOCASE, edge.kind,
                      target.canonical_name COLLATE NOCASE, edge.period, edge.id",
        )?;
        statement
            .query_map([], |row| {
                let bbox = row.get::<_, String>(14)?;
                Ok(EdgeRecord {
                    id: row.get::<_, i64>(0)?.to_string(),
                    source_id: row.get(1)?,
                    source_name: row.get(2)?,
                    target_id: row.get(3)?,
                    target_name: row.get(4)?,
                    kind: row.get(5)?,
                    period: row.get(6)?,
                    value: row.get(7)?,
                    unit: row.get(8)?,
                    confidence: row.get(9)?,
                    extraction_method: row.get(10)?,
                    citation: Citation {
                        document_id: row.get(11)?,
                        backend_record_id: row.get(12)?,
                        page: row.get(13)?,
                        bbox: serde_json::from_str(&bbox).unwrap_or(BBox {
                            x1: 0.0,
                            y1: 0.0,
                            x2: 0.0,
                            y2: 0.0,
                        }),
                        record_as_of: timestamp_datetime(row.get(15)?),
                    },
                    source_kind: SourceKind::LocalDocument,
                })
            })?
            .collect::<Result<Vec<_>, _>>()
    })?;
    Ok(rows)
}

fn edge_cards(edges: &[EdgeRecord]) -> Vec<EvidenceCard> {
    edges
        .iter()
        .enumerate()
        .map(|(index, edge)| {
            let mut values = BTreeMap::new();
            if let Some(value) = &edge.value {
                values.insert("V1".into(), value.clone());
            }
            EvidenceCard {
                id: format!("E{}", index + 1),
                kind: EvidenceKind::Edge,
                label: format!(
                    "{} · {} · {}",
                    edge.source_name, edge.kind, edge.target_name
                ),
                summary: format!(
                    "{} · {} · {}{}",
                    edge.source_name,
                    edge.kind,
                    edge.target_name,
                    if edge.value.is_some() { " · {V1}" } else { "" }
                ),
                values,
                series_key: None,
                citation: Some(edge.citation.clone()),
                source_kind: edge.source_kind,
                as_of: edge.citation.record_as_of,
                confidence: edge.confidence,
                used_by: Vec::new(),
            }
        })
        .collect()
}

fn related_party_map(database: &Database, _plan: &SkillPlan) -> Result<SkillDataset, ResolveError> {
    let edges = edge_records(database)?;
    let cards = edge_cards(&edges);
    let rows = edges
        .iter()
        .zip(&cards)
        .map(|(edge, card)| {
            vec![
                text(edge.source_name.clone()),
                text(edge.kind.clone()),
                text(edge.target_name.clone()),
                edge.period
                    .clone()
                    .map_or_else(|| missing("Period unavailable"), text),
                edge.value.clone().map_or_else(
                    || missing("Exposure unavailable"),
                    |value| exact(value, Some(card.id.clone())),
                ),
                text(edge.unit.clone().unwrap_or_default()),
                exact(edge.confidence.to_string(), Some(card.id.clone())),
                text(edge.extraction_method.clone()),
            ]
        })
        .collect();
    let gaps = edges
        .is_empty()
        .then(|| DataGap {
            key: "relationships".into(),
            reason: "No reviewed relationship edges are available for the portfolio".into(),
        })
        .into_iter()
        .collect();
    Ok(dataset(
        [
            "source",
            "relationship",
            "target",
            "period",
            "exact value",
            "unit",
            "confidence",
            "provenance class",
        ],
        rows,
        cards,
        gaps,
        "The map contains only persisted relationship edges. Model-extracted edges retain their review status and verbatim source guard; the skill cannot invent a node or edge.",
    ))
}

fn beneficial_ownership_trace(
    database: &Database,
    _plan: &SkillPlan,
) -> Result<SkillDataset, ResolveError> {
    let edges = edge_records(database)?
        .into_iter()
        .filter(|edge| edge.kind == "owns")
        .collect::<Vec<_>>();
    relationship_subset(
        edges,
        "ownership_edges",
        "No reviewed ownership edges are available for the requested scope",
        "Ownership chains contain only persisted owns edges with source citations. Unknown endpoints remain gaps rather than inferred owners.",
    )
}

fn circular_transaction_trace(
    database: &Database,
    _plan: &SkillPlan,
) -> Result<SkillDataset, ResolveError> {
    let all = edge_records(database)?;
    let edges = all
        .iter()
        .filter(|edge| path_exists(&all, &edge.target_id, &edge.source_id))
        .cloned()
        .collect::<Vec<_>>();
    relationship_subset(
        edges,
        "transaction_cycles",
        "No directed relationship cycle is present in the reviewed graph",
        "An edge is exported only when a deterministic directed path returns from its target to its source. The model cannot create a cycle.",
    )
}

fn path_exists(edges: &[EdgeRecord], start: &str, target: &str) -> bool {
    let mut stack = vec![start.to_owned()];
    let mut visited = std::collections::BTreeSet::new();
    while let Some(node) = stack.pop() {
        if node == target {
            return true;
        }
        if !visited.insert(node.clone()) {
            continue;
        }
        for edge in edges.iter().filter(|edge| edge.source_id == node) {
            stack.push(edge.target_id.clone());
        }
    }
    false
}

fn relationship_subset(
    edges: Vec<EdgeRecord>,
    gap_key: &str,
    empty_reason: &str,
    methodology: &str,
) -> Result<SkillDataset, ResolveError> {
    let cards = edge_cards(&edges);
    let rows = edges
        .iter()
        .zip(&cards)
        .map(|(edge, card)| {
            vec![
                text(edge.source_name.clone()),
                text(edge.kind.clone()),
                text(edge.target_name.clone()),
                edge.period
                    .clone()
                    .map_or_else(|| missing("Period unavailable"), text),
                edge.value.clone().map_or_else(
                    || missing("Exposure unavailable"),
                    |value| exact(value, Some(card.id.clone())),
                ),
                text(edge.unit.clone().unwrap_or_default()),
                text(edge.extraction_method.clone()),
            ]
        })
        .collect();
    let gaps = edges
        .is_empty()
        .then(|| DataGap {
            key: gap_key.into(),
            reason: empty_reason.into(),
        })
        .into_iter()
        .collect();
    Ok(dataset(
        [
            "source",
            "relationship",
            "target",
            "period",
            "exact value",
            "unit",
            "provenance class",
        ],
        rows,
        cards,
        gaps,
        methodology,
    ))
}

fn concentration_analysis(
    database: &Database,
    _plan: &SkillPlan,
) -> Result<SkillDataset, ResolveError> {
    let edges = edge_records(database)?;
    let cards = edge_cards(&edges);
    let mut groups =
        BTreeMap::<(String, String, Option<String>, Option<String>), Vec<usize>>::new();
    let mut gaps = Vec::new();
    for (index, edge) in edges.iter().enumerate() {
        if !matches!(edge.kind.as_str(), "revenue_from" | "receivable_from") {
            continue;
        }
        if edge.value.as_deref().and_then(numeric_input).is_none() {
            gaps.push(DataGap {
                key: format!("edge:{}", edge.id),
                reason: "Counterparty exposure is not an exact decimal".into(),
            });
            continue;
        }
        groups
            .entry((
                edge.source_id.clone(),
                edge.source_name.clone(),
                edge.period.clone(),
                edge.unit.clone(),
            ))
            .or_default()
            .push(index);
    }
    let mut rows = Vec::new();
    for ((source_id, source_name, period, _unit), indexes) in groups {
        let values = indexes
            .iter()
            .map(|index| {
                numeric_input(
                    edges[*index]
                        .value
                        .as_deref()
                        .expect("numeric edge has value"),
                )
                .expect("numeric edge was filtered")
            })
            .collect::<Vec<_>>();
        let total = tools::evaluate(&ArithmeticExpression::Add {
            values: values.clone(),
        })
        .map_err(|error| ResolveError::Unsupported(error.to_string()))?;
        let shares = values
            .iter()
            .map(|value| {
                tools::evaluate(&ArithmeticExpression::Divide {
                    numerator: value.clone(),
                    denominator: total.clone(),
                })
                .map_err(|error| ResolveError::Unsupported(error.to_string()))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let share_total = tools::evaluate(&ArithmeticExpression::Add {
            values: shares.clone(),
        })
        .map_err(|error| ResolveError::Unsupported(error.to_string()))?;
        let share_total_decimal = Decimal::from_str(&share_total)
            .map_err(|_| ResolveError::Unsupported("invalid concentration share".into()))?;
        let tolerance = Decimal::new(1, 6);
        if (share_total_decimal - Decimal::ONE).abs() > tolerance {
            return Err(ResolveError::ConcentrationDoesNotReconcile { share_total });
        }
        let squared = shares
            .iter()
            .map(|share| {
                tools::evaluate(&ArithmeticExpression::Multiply {
                    left: share.clone(),
                    right: share.clone(),
                })
                .map_err(|error| ResolveError::Unsupported(error.to_string()))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let hhi = tools::evaluate(&ArithmeticExpression::Add {
            values: squared.clone(),
        })
        .map_err(|error| ResolveError::Unsupported(error.to_string()))?;
        for ((index, value), share) in indexes.iter().zip(&values).zip(&shares) {
            let edge = &edges[*index];
            let card = &cards[*index];
            rows.push(vec![
                text(source_name.clone()),
                text(period.clone().unwrap_or_default()),
                text(edge.target_name.clone()),
                exact(
                    edge.value.clone().expect("numeric edge has value"),
                    Some(card.id.clone()),
                ),
                CellValue::Derived {
                    value: share.clone(),
                    expression: format!("{value}/{total}"),
                },
                CellValue::Derived {
                    value: total.clone(),
                    expression: values.join("+"),
                },
                CellValue::Derived {
                    value: hhi.clone(),
                    expression: squared.join("+"),
                },
            ]);
        }
        if indexes.is_empty() {
            gaps.push(DataGap {
                key: format!("concentration:{source_id}"),
                reason: "No eligible exact exposures".into(),
            });
        }
    }
    if rows.is_empty() && gaps.is_empty() {
        gaps.push(DataGap {
            key: "counterparty_exposures".into(),
            reason: "No revenue or receivable relationship values are available".into(),
        });
    }
    Ok(dataset(
        [
            "source",
            "period",
            "counterparty",
            "exact exposure",
            "share",
            "total exposure",
            "HHI",
        ],
        rows,
        cards,
        gaps,
        "Counterparty shares and HHI are computed with exact decimals from cited edge values. Share totals must reconcile to one within a one-part-per-million tolerance.",
    ))
}

#[derive(Clone)]
struct CovenantRule {
    metric: String,
    operator: &'static str,
    threshold: Decimal,
}

fn parse_covenant_rule(value: &str) -> Option<CovenantRule> {
    for (needle, operator) in [
        ("<=", "<="),
        (">=", ">="),
        ("<", "<"),
        (">", ">"),
        ("=", "="),
    ] {
        let Some((metric, threshold)) = value.split_once(needle) else {
            continue;
        };
        let metric = canonical_metric(metric.trim());
        let threshold = parse_decimal_parameter(threshold.trim())?;
        if metric.is_empty() {
            return None;
        }
        return Some(CovenantRule {
            metric,
            operator,
            threshold,
        });
    }
    None
}

fn covenant_monitor(database: &Database, plan: &SkillPlan) -> Result<SkillDataset, ResolveError> {
    let rules = plan
        .request
        .lines()
        .flat_map(|line| line.split(';'))
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .filter_map(parse_covenant_rule)
        .take(100)
        .collect::<Vec<_>>();
    if rules.is_empty() {
        return Ok(dataset(
            ["entity", "period", "metric", "exact value", "operator", "threshold", "headroom", "status"],
            Vec::new(),
            Vec::new(),
            vec![DataGap {
                key: "covenant_rules".into(),
                reason: "Provide one or more explicit rules such as total_debt <= 300, separated by semicolons or lines".into(),
            }],
            "Covenants are parsed only from explicit user-authored metric/operator/threshold rules. The model never interprets a covenant.",
        ));
    }
    let cards = all_fact_cards(database)?;
    let entities = cards
        .iter()
        .filter_map(|card| {
            card.series_key
                .as_ref()
                .map(|key| (key.entity_id.clone(), key.entity_name.clone()))
        })
        .collect::<BTreeMap<_, _>>();
    let mut coordinates = BTreeMap::<(String, String), Vec<&EvidenceCard>>::new();
    for card in &cards {
        let Some(key) = &card.series_key else {
            continue;
        };
        coordinates
            .entry((key.entity_id.clone(), canonical_metric(&key.metric)))
            .or_default()
            .push(card);
    }
    for observations in coordinates.values_mut() {
        observations.sort_by_key(|card| {
            card.series_key
                .as_ref()
                .map(|key| key.period_ordinal)
                .unwrap_or_default()
        });
    }
    let mut rows = Vec::new();
    let mut gaps = Vec::new();
    for (entity_id, entity_name) in entities {
        for rule in &rules {
            let observation = coordinates
                .get(&(entity_id.clone(), rule.metric.clone()))
                .and_then(|observations| observations.last().copied());
            let Some(observation) = observation else {
                gaps.push(DataGap {
                    key: format!("{entity_id}:{}", rule.metric),
                    reason: "No exact fact is available for this covenant metric".into(),
                });
                continue;
            };
            let Some(value) = primary_value(observation)
                .and_then(|value| numeric_input(value))
                .and_then(|value| Decimal::from_str(&value).ok())
            else {
                gaps.push(DataGap {
                    key: format!("{entity_id}:{}:value", rule.metric),
                    reason: "Covenant fact is not an exact decimal".into(),
                });
                continue;
            };
            let (compliant, headroom, expression) = match rule.operator {
                "<=" => (
                    value <= rule.threshold,
                    rule.threshold - value,
                    format!("{}-{value}", rule.threshold),
                ),
                "<" => (
                    value < rule.threshold,
                    rule.threshold - value,
                    format!("{}-{value}", rule.threshold),
                ),
                ">=" => (
                    value >= rule.threshold,
                    value - rule.threshold,
                    format!("{value}-{}", rule.threshold),
                ),
                ">" => (
                    value > rule.threshold,
                    value - rule.threshold,
                    format!("{value}-{}", rule.threshold),
                ),
                "=" => (
                    value == rule.threshold,
                    -(value - rule.threshold).abs(),
                    format!("-abs({value}-{})", rule.threshold),
                ),
                _ => unreachable!("covenant parser restricts operators"),
            };
            let key = observation
                .series_key
                .as_ref()
                .expect("fact card has series key");
            rows.push(vec![
                text(entity_name.clone()),
                text(key.period.clone()),
                text(rule.metric.clone()),
                exact(
                    primary_value(observation).cloned().unwrap_or_default(),
                    Some(observation.id.clone()),
                ),
                text(rule.operator),
                text(decimal_text(rule.threshold)),
                derived_decimal(headroom, expression),
                text(if compliant { "compliant" } else { "breach" }),
            ]);
        }
    }
    Ok(dataset(
        [
            "entity",
            "period",
            "metric",
            "exact value",
            "operator",
            "threshold",
            "headroom",
            "status",
        ],
        rows,
        cards,
        gaps,
        "Each user-authored threshold is applied to the latest exact fact for every local entity. Positive headroom means compliant for directional covenants; equality headroom is zero only on an exact match.",
    ))
}

fn investment_memo(database: &Database, plan: &SkillPlan) -> Result<SkillDataset, ResolveError> {
    let mut output = export_memo(database, plan)?;
    output.rows.push(vec![
        text("Open questions"),
        text("Analyst thesis and recommendation"),
        missing("User judgement required; the local model is not permitted to supply an investment conclusion"),
        text("user input"),
    ]);
    output.methodology = "The memo scaffold assembles verified figures and cited source material. Unsupported claims, the thesis, and the recommendation remain visible open questions for analyst input.".into();
    Ok(output)
}

fn portfolio_one_pager(
    database: &Database,
    _plan: &SkillPlan,
) -> Result<SkillDataset, ResolveError> {
    let edges = edge_records(database)?
        .into_iter()
        .filter(|edge| {
            matches!(
                edge.kind.as_str(),
                "owns" | "holding" | "holds" | "portfolio_holding" | "invested_in"
            )
        })
        .collect::<Vec<_>>();
    let cards = edge_cards(&edges);
    let mut groups = BTreeMap::<(String, String, Option<String>), Vec<usize>>::new();
    let mut gaps = Vec::new();
    for (index, edge) in edges.iter().enumerate() {
        if edge.value.as_deref().and_then(numeric_input).is_none() {
            gaps.push(DataGap {
                key: format!("holding:{}", edge.id),
                reason: "Holding weight is missing or is not an exact decimal".into(),
            });
            continue;
        }
        groups
            .entry((
                edge.source_id.clone(),
                edge.source_name.clone(),
                edge.period.clone(),
            ))
            .or_default()
            .push(index);
    }
    let tolerance_one = Decimal::new(1, 6);
    let tolerance_hundred = Decimal::new(1, 4);
    let mut rows = Vec::new();
    let mut charts = Vec::new();
    for ((source_id, source_name, period), indexes) in groups {
        let values = indexes
            .iter()
            .map(|index| {
                let numeric = numeric_input(
                    edges[*index]
                        .value
                        .as_deref()
                        .expect("weighted holding has a value"),
                )
                .expect("weighted holding was filtered");
                Decimal::from_str(&numeric)
                    .map_err(|_| ResolveError::Unsupported("invalid holding weight".into()))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let total = values.iter().copied().sum::<Decimal>();
        let reconciles_to_one = (total - Decimal::ONE).abs() <= tolerance_one;
        let reconciles_to_hundred = (total - Decimal::from(100)).abs() <= tolerance_hundred;
        if !reconciles_to_one && !reconciles_to_hundred {
            return Err(ResolveError::PortfolioDoesNotReconcile {
                weight_total: decimal_text(total),
            });
        }
        let divisor = if reconciles_to_one {
            Decimal::ONE
        } else {
            Decimal::from(100)
        };
        let mut points = Vec::new();
        let mut chart_cards = Vec::new();
        for (position, (index, value)) in indexes.iter().zip(&values).enumerate() {
            let edge = &edges[*index];
            let card = &cards[*index];
            let normalized = *value / divisor;
            rows.push(vec![
                text(source_name.clone()),
                text(period.clone().unwrap_or_default()),
                text(edge.target_name.clone()),
                exact(
                    edge.value.clone().unwrap_or_default(),
                    Some(card.id.clone()),
                ),
                derived_decimal(normalized, format!("{value}/{divisor}")),
                derived_decimal(
                    total,
                    values
                        .iter()
                        .map(|value| decimal_text(*value))
                        .collect::<Vec<_>>()
                        .join("+"),
                ),
                missing("No exact mover series is attached to this holding edge"),
            ]);
            points.push(DataPoint {
                x: edge.target_name.clone(),
                x_ordinal: position as i64,
                y: Some(decimal_text(normalized)),
                card_id: Some(card.id.clone()),
            });
            chart_cards.push(card.id.clone());
        }
        charts.push(ChartSpec::new(
            format!(
                "portfolio:{source_id}:{}",
                period.clone().unwrap_or_default()
            ),
            AnswerChartKind::Bar,
            format!("{source_name} portfolio weights"),
            AxisSpec {
                id: "holding".into(),
                label: "Holding".into(),
                unit: None,
            },
            vec![AxisSpec {
                id: "weight".into(),
                label: "Weight".into(),
                unit: Some("share".into()),
            }],
            vec![SeriesSpec {
                id: "weight".into(),
                label: "Portfolio weight".into(),
                points,
                kind_override: None,
                axis: 0,
            }],
            NumberFormat {
                unit: Some("share".into()),
                decimals: None,
                preserve_exact: true,
            },
            "Exact persisted holding weights; source total reconciled before normalization.".into(),
            chart_cards,
        ));
    }
    if rows.is_empty() && gaps.is_empty() {
        gaps.push(DataGap {
            key: "portfolio_holdings".into(),
            reason: "No persisted holding or ownership edges are available".into(),
        });
    }
    let mut output = dataset(
        [
            "portfolio",
            "period",
            "holding",
            "reported weight",
            "normalized weight",
            "weight total",
            "top mover",
        ],
        rows,
        cards,
        gaps,
        "Only persisted holding and ownership edges are used. Reported weights must reconcile to exactly one or one hundred within governed tolerances before a normalized portfolio chart is emitted; missing mover data remains visible.",
    );
    output.charts = charts;
    Ok(output)
}

fn blind_spot_report(database: &Database, plan: &SkillPlan) -> Result<SkillDataset, ResolveError> {
    let output = database.with_connection(|connection| {
        connection
            .query_row(
                "SELECT step.output
                 FROM run_steps step JOIN runs run ON run.id = step.run_id
                 WHERE run.thread_id = ?1 AND step.kind = 'detect' AND step.output IS NOT NULL
                 ORDER BY run.created_at DESC, run.id DESC LIMIT 1",
                [plan.thread_id.to_string()],
                |row| row.get::<_, String>(0),
            )
            .optional()
    })?;
    let blind_spots = output
        .as_deref()
        .map(serde_json::from_str::<serde_json::Value>)
        .transpose()?
        .and_then(|value| value.get("blindSpots").cloned())
        .map(serde_json::from_value::<Vec<crate::contracts::BlindSpot>>)
        .transpose()?
        .unwrap_or_default();
    let rows = blind_spots
        .iter()
        .map(|spot| {
            vec![
                text(spot.detector.clone()),
                text(spot.reason.clone()),
                text(spot.affected_entities.join(", ")),
            ]
        })
        .collect();
    let gaps = blind_spots
        .is_empty()
        .then(|| DataGap {
            key: "latest_detection".into(),
            reason: "No detector-reported blind spots are available for this thread".into(),
        })
        .into_iter()
        .collect();
    Ok(dataset(
        ["detector", "blind spot", "affected entities"],
        rows,
        Vec::new(),
        gaps,
        "Blind spots are copied from the latest completed deterministic detection step; narration cannot remove or add one.",
    ))
}

fn audit_receipt(database: &Database, plan: &SkillPlan) -> Result<SkillDataset, ResolveError> {
    let cards = thread_cards(database, plan.thread_id)?;
    let mut rows = Vec::new();
    for card in &cards {
        if card.values.is_empty() {
            let hash = hex::encode(Sha256::digest(card.summary.as_bytes()));
            rows.push(vec![
                text(card.id.clone()),
                text(card.label.clone()),
                text(hash),
                text(card.citation.as_ref().map_or_else(
                    || "derived".into(),
                    |citation| format!("{}:p{}", citation.document_id, citation.page),
                )),
            ]);
        } else {
            for value in card.values.values() {
                let hash = hex::encode(Sha256::digest(value.as_bytes()));
                rows.push(vec![
                    text(card.id.clone()),
                    exact(value.clone(), Some(card.id.clone())),
                    text(hash),
                    text(card.citation.as_ref().map_or_else(
                        || "derived".into(),
                        |citation| format!("{}:p{}", citation.document_id, citation.page),
                    )),
                ]);
            }
        }
    }
    let gaps = cards
        .is_empty()
        .then(|| DataGap {
            key: "receipt_sources".into(),
            reason: "No verified evidence cards are available for a receipt".into(),
        })
        .into_iter()
        .collect();
    Ok(dataset(
        ["card", "exact disclosure", "SHA-256", "source pointer"],
        rows,
        cards,
        gaps,
        "The receipt contains only verifier-approved exact disclosures, source pointers, and SHA-256 digests. It performs no model call.",
    ))
}

fn artifact_compare(database: &Database, plan: &SkillPlan) -> Result<SkillDataset, ResolveError> {
    let records = database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT id, skill_id, title, dataset
             FROM artifacts WHERE thread_id = ?1 AND skill_id != 'artifact_compare'
             ORDER BY created_at DESC, skill_id COLLATE BINARY, id COLLATE BINARY",
        )?;
        statement
            .query_map([plan.thread_id.to_string()], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()
    })?;
    let parsed = records
        .into_iter()
        .map(|(id, skill, title, payload)| {
            Ok((
                id,
                skill,
                title,
                serde_json::from_str::<SkillDataset>(&payload)?,
            ))
        })
        .collect::<Result<Vec<_>, ResolveError>>()?;
    let mut pair = None;
    'pairs: for (left_index, left) in parsed.iter().enumerate() {
        for right in parsed.iter().skip(left_index + 1) {
            if left.1 == right.1
                && left.3.columns.iter().map(|column| &column.id).eq(right
                    .3
                    .columns
                    .iter()
                    .map(|column| &column.id))
            {
                pair.get_or_insert((left, right));
                // Prefer a useful pair over two matching empty-gap artifacts;
                // output twins make both shapes common in the store.
                if !left.3.rows.is_empty() || !right.3.rows.is_empty() {
                    pair = Some((left, right));
                    break 'pairs;
                }
            }
        }
    }
    let Some((later, earlier)) = pair else {
        return Ok(dataset(
            ["row", "column", "earlier", "later", "status"],
            Vec::new(),
            Vec::new(),
            vec![DataGap {
                key: "compatible_artifacts".into(),
                reason: "Two artifacts with the same skill and column set are required".into(),
            }],
            "Artifact comparison is cell-by-cell and requires identical skill IDs and column IDs.",
        ));
    };
    let mut rows = Vec::new();
    let row_count = earlier.3.rows.len().max(later.3.rows.len());
    for row_index in 0..row_count {
        for (column_index, column) in earlier.3.columns.iter().enumerate() {
            let before = earlier
                .3
                .rows
                .get(row_index)
                .and_then(|row| row.get(column_index));
            let after = later
                .3
                .rows
                .get(row_index)
                .and_then(|row| row.get(column_index));
            let status = match (before, after) {
                (Some(before), Some(after)) if before == after => "unchanged",
                (Some(_), Some(_)) => "changed",
                (Some(_), None) => "removed",
                (None, Some(_)) => "added",
                (None, None) => continue,
            };
            rows.push(vec![
                exact((row_index + 1).to_string(), None),
                text(column.label.clone()),
                before.map_or_else(|| missing("Cell absent"), |cell| text(cell_display(cell))),
                after.map_or_else(|| missing("Cell absent"), |cell| text(cell_display(cell))),
                text(status),
            ]);
        }
    }
    Ok(dataset(
        ["row", "column", "earlier", "later", "status"],
        rows,
        Vec::new(),
        Vec::new(),
        &format!(
            "Compared {} ({}) with {} ({}) cell by cell after verifying identical skill and column IDs.",
            earlier.2, earlier.0, later.2, later.0
        ),
    ))
}

fn entity_resolution_review(database: &Database) -> Result<SkillDataset, ResolveError> {
    let records = database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT entity.id, entity.canonical_name, entity.aliases,
                    decision.alias, decision.decided_by, decision.decided_at
             FROM entities entity
             LEFT JOIN alias_decisions decision ON decision.entity_id = entity.id
             ORDER BY entity.canonical_name COLLATE NOCASE, decision.alias COLLATE NOCASE",
        )?;
        statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, Option<String>>(4)?,
                    row.get::<_, Option<i64>>(5)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()
    })?;
    let mut rows = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for (entity_id, entity_name, aliases, decided_alias, decided_by, decided_at) in records {
        if let Some(alias) = decided_alias {
            seen.insert((entity_id.clone(), alias.clone()));
            rows.push(vec![
                text(alias),
                text(entity_id.clone()),
                text(entity_name.clone()),
                text("confirmed"),
                text(decided_by.unwrap_or_else(|| "analyst".into())),
                text(decided_at.map(timestamp).unwrap_or_default()),
            ]);
        }
        for alias in serde_json::from_str::<Vec<String>>(&aliases).unwrap_or_default() {
            if seen.insert((entity_id.clone(), alias.clone())) {
                rows.push(vec![
                    text(alias),
                    text(entity_id.clone()),
                    text(entity_name.clone()),
                    text("proposed"),
                    text("requires analyst confirmation"),
                    missing("No alias decision has been recorded"),
                ]);
            }
        }
    }
    let gaps = rows.is_empty().then(|| DataGap {
        key: "alias_review_queue".into(),
        reason: "No entity aliases are available for review".into(),
    });
    Ok(dataset(
        [
            "alias",
            "entity id",
            "canonical entity",
            "status",
            "decision owner",
            "decision time",
        ],
        rows,
        Vec::new(),
        gaps.into_iter().collect(),
        "Entity aliases are projected from the local entity registry and immutable alias-decision audit trail. Proposed aliases remain unapplied until an analyst confirms them through the existing review command.",
    ))
}

fn ocr_backfill(database: &Database, plan: &SkillPlan) -> Result<SkillDataset, ResolveError> {
    let records = database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT document.id, document.source, COALESCE(document.page_count, 0),
                    COUNT(chunk.id), COALESCE(SUM(LENGTH(TRIM(chunk.text))), 0),
                    COALESCE(document.indexed_at, document.fetched_at, 0),
                    document.relative_path IS NOT NULL,
                    COALESCE(SUM(CASE WHEN chunk.extraction_method = 'ocr' THEN 1 ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN chunk.extraction_method = 'ocr'
                                      AND chunk.ocr_confidence >= ?2 THEN 1 ELSE 0 END), 0),
                    AVG(CASE WHEN chunk.extraction_method = 'ocr'
                             THEN chunk.ocr_confidence END)
             FROM documents document
             LEFT JOIN chunks chunk ON chunk.document_id = document.id
             WHERE NOT EXISTS (
                 SELECT 1 FROM thread_documents scoped WHERE scoped.thread_id = ?1
             ) OR EXISTS (
                 SELECT 1 FROM thread_documents scoped
                 WHERE scoped.thread_id = ?1 AND scoped.document_id = document.id
             )
             GROUP BY document.id
             ORDER BY document.id COLLATE BINARY",
        )?;
        statement
            .query_map(
                params![
                    plan.thread_id.to_string(),
                    crate::runtime::ocr::MIN_GROUNDING_CONFIDENCE
                ],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, u32>(2)?,
                        row.get::<_, u32>(3)?,
                        row.get::<_, i64>(4)?,
                        row.get::<_, i64>(5)?,
                        row.get::<_, bool>(6)?,
                        row.get::<_, u32>(7)?,
                        row.get::<_, u32>(8)?,
                        row.get::<_, Option<f64>>(9)?,
                    ))
                },
            )?
            .collect::<Result<Vec<_>, _>>()
    })?;
    let mut rows = Vec::new();
    let mut gaps = Vec::new();
    for (
        document,
        source,
        pages,
        chunks,
        text_chars,
        indexed_at,
        locally_cached,
        ocr_spans,
        groundable_ocr_spans,
        mean_confidence,
    ) in records
    {
        let status = if chunks == 0 || text_chars == 0 {
            gaps.push(DataGap {
                key: document.clone(),
                reason: if locally_cached {
                    "The filing has no usable text spans; run OCR backfill to index its cached pages"
                        .into()
                } else {
                    "The filing has no usable text spans and its PDF is not cached locally".into()
                },
            });
            if locally_cached {
                "requires_ocr"
            } else {
                "pdf_unavailable"
            }
        } else if ocr_spans > 0 && groundable_ocr_spans == 0 {
            gaps.push(DataGap {
                key: document.clone(),
                reason: format!(
                    "All {ocr_spans} OCR spans are below the {:.0}% grounding confidence threshold",
                    crate::runtime::ocr::MIN_GROUNDING_CONFIDENCE * 100.0
                ),
            });
            "ocr_below_threshold"
        } else if ocr_spans > 0 {
            "ocr_indexed"
        } else {
            "text_available"
        };
        rows.push(vec![
            text(document),
            text(source),
            exact(pages.to_string(), None),
            exact(chunks.to_string(), None),
            exact(text_chars.to_string(), None),
            exact(groundable_ocr_spans.to_string(), None),
            mean_confidence.map_or_else(
                || text("not applicable"),
                |confidence| exact(format!("{:.1}%", confidence * 100.0), None),
            ),
            text(status),
            text(timestamp(indexed_at)),
        ]);
    }
    Ok(dataset(
        [
            "document",
            "source",
            "pages",
            "indexed spans",
            "text characters",
            "groundable OCR spans",
            "mean OCR confidence",
            "ocr status",
            "indexed at",
        ],
        rows,
        Vec::new(),
        gaps,
        "OCR backfill rasterizes locally cached PDF pages with the bundled pure-Rust Hayro renderer, recognizes them with the packaged Windows offline OCR engine, stores page-level bounding boxes and per-span confidence, and re-indexes exact recognized text with the pinned local embedder. It only processes documents with no usable extracted text. Spans below the grounding confidence threshold remain auditable in the index but are excluded from card collection; uncached or unreadable filings remain explicit gaps. No model endpoint or network egress is used.",
    ))
}

fn document_qa(database: &Database, plan: &SkillPlan) -> Result<SkillDataset, ResolveError> {
    let cards = grounding::collect_cards(database, plan.thread_id, &plan.request, true, 20)?;
    let rows = cards
        .iter()
        .map(|card| {
            vec![
                text(card.id.clone()),
                text(card.label.clone()),
                exact(materialize_card(card), Some(card.id.clone())),
                text(source_kind(card)),
                text(card.citation.as_ref().map_or_else(
                    || "local structured cache".into(),
                    |citation| format!("{} · page {}", citation.document_id, citation.page),
                )),
            ]
        })
        .collect::<Vec<_>>();
    let gaps = rows.is_empty().then(|| DataGap {
        key: "document_qa".into(),
        reason: "No local evidence card answered the document question".into(),
    });
    Ok(dataset(
        [
            "card",
            "evidence",
            "exact content",
            "source kind",
            "location",
        ],
        rows,
        cards,
        gaps.into_iter().collect(),
        "Document QA is resolved through the same capped evidence-card collector used by chat. Exact content and source locations are exported; unsupported questions remain gaps.",
    ))
}

fn scheduled_surveillance(
    database: &Database,
    plan: &SkillPlan,
) -> Result<SkillDataset, ResolveError> {
    let record = database.with_connection(|connection| {
        connection.query_row(
            "SELECT automation.id, automation.cadence_seconds, automation.last_run_at,
                    automation.next_run_at, automation.last_error,
                    COUNT(event.id), SUM(CASE WHEN event.id IS NOT NULL AND event.notified_at IS NULL THEN 1 ELSE 0 END)
             FROM automations automation
             LEFT JOIN automation_events event ON event.automation_id = automation.id
             WHERE automation.thread_id = ?1 AND automation.kind = 'scheduled_surveillance'
             GROUP BY automation.id",
            params![plan.thread_id.to_string()],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, Option<i64>>(2)?,
                    row.get::<_, i64>(3)?,
                    row.get::<_, Option<String>>(4)?,
                    row.get::<_, i64>(5)?,
                    row.get::<_, i64>(6)?,
                ))
            },
        )
    })?;
    let gaps = record
        .4
        .as_ref()
        .map(|error| DataGap {
            key: "scheduled_surveillance_last_run".into(),
            reason: error.clone(),
        })
        .into_iter()
        .collect();
    Ok(dataset(
        [
            "automation",
            "cadence seconds",
            "last run",
            "next run",
            "new finding events",
            "pending notifications",
            "status",
        ],
        vec![vec![
            text(record.0),
            exact(record.1.to_string(), None),
            record.2.map_or_else(
                || missing("No detector run has completed yet"),
                |value| text(timestamp(value)),
            ),
            text(timestamp(record.3)),
            exact(record.5.to_string(), None),
            exact(record.6.to_string(), None),
            record.4.map_or_else(
                || text("active"),
                |error| text(format!("retry scheduled: {error}")),
            ),
        ]],
        Vec::new(),
        gaps,
        "The detector set is persisted on a local cadence. Each due run executes the governed deterministic surveillance DAG; automation events are inserted only for previously unseen finding fingerprints, and only those events are notified.",
    ))
}

fn watchlist_monitor(database: &Database, plan: &SkillPlan) -> Result<SkillDataset, ResolveError> {
    let mut result = covenant_monitor(database, plan)?;
    let status = database.with_connection(|connection| {
        connection.query_row(
            "SELECT cadence_seconds, last_run_at, next_run_at, last_error
             FROM automations
             WHERE thread_id = ?1 AND kind = 'watchlist_monitor'",
            params![plan.thread_id.to_string()],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, Option<i64>>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, Option<String>>(3)?,
                ))
            },
        )
    })?;
    result.methodology = format!(
        "{} The validated threshold list is persisted and checked every {} seconds; last run {}, next run {}. Notifications are emitted only on false-to-true threshold transitions.{}",
        result.methodology,
        status.0,
        status.1.map(timestamp).unwrap_or_else(|| "not yet".into()),
        timestamp(status.2),
        status
            .3
            .map(|error| format!(" Last run error: {error}"))
            .unwrap_or_default(),
    );
    Ok(result)
}

fn saved_view(database: &Database, plan: &SkillPlan) -> Result<SkillDataset, ResolveError> {
    let records = database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT block.id, block.ordinal, block.created_at,
                    CASE WHEN view.id IS NULL THEN 'saved_block' ELSE 'promoted_live_view' END,
                    COALESCE(view.id, '')
             FROM thread_blocks block
             LEFT JOIN view_artifacts view ON view.source_block_id = block.id
             WHERE block.thread_id = ?1
             ORDER BY block.ordinal",
        )?;
        statement
            .query_map(params![plan.thread_id.to_string()], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, u32>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()
    })?;
    let rows = records
        .into_iter()
        .map(|(block, ordinal, created_at, status, view)| {
            vec![
                text(block),
                exact(ordinal.to_string(), None),
                text(status),
                if view.is_empty() {
                    missing("Not promoted yet")
                } else {
                    text(view)
                },
                text(timestamp(created_at)),
            ]
        })
        .collect::<Vec<_>>();
    let gaps = rows.is_empty().then(|| DataGap {
        key: "saved_view".into(),
        reason: "This thread has no terminal block to save or promote".into(),
    });
    Ok(dataset(
        [
            "terminal block",
            "ordinal",
            "status",
            "view artifact",
            "created at",
        ],
        rows,
        Vec::new(),
        gaps.into_iter().collect(),
        "Saved views reuse the existing typed terminal-block and promoted-view store. This projection never interprets or re-executes arbitrary text.",
    ))
}

fn batch_apply(database: &Database, plan: &SkillPlan) -> Result<SkillDataset, ResolveError> {
    let child = super::registry::list()
        .into_iter()
        .filter(|manifest| !matches!(manifest.id.as_str(), "batch_apply" | "skill_recipe"))
        .find(|manifest| request_mentions(&plan.request, &manifest.id))
        .map(|manifest| manifest.id)
        .unwrap_or_else(|| "coverage_report".into());
    let records = database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT entity.id, entity.canonical_name, COUNT(fact.id),
                    COUNT(DISTINCT fact.metric), COUNT(DISTINCT fact.period)
             FROM entities entity
             LEFT JOIN facts fact ON fact.company_id = entity.id
             WHERE entity.in_portfolio = 1
             GROUP BY entity.id
             ORDER BY entity.canonical_name COLLATE NOCASE",
        )?;
        statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, u32>(2)?,
                    row.get::<_, u32>(3)?,
                    row.get::<_, u32>(4)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()
    })?;
    let mut gaps = Vec::new();
    let mut rows = Vec::new();
    let mut provenance = BTreeMap::<String, EvidenceCard>::new();
    for (entity, name, facts, metrics, periods) in records {
        if facts == 0 {
            gaps.push(DataGap {
                key: format!("{child}:{entity}"),
                reason: "The child skill has no structured facts for this entity".into(),
            });
            rows.push(vec![
                text(child.clone()),
                text(entity),
                text(name),
                exact(facts.to_string(), None),
                exact(metrics.to_string(), None),
                exact(periods.to_string(), None),
                missing("The child skill has no structured facts for this entity"),
                text("gap"),
            ]);
            continue;
        }
        let mut child_plan = plan.clone();
        child_plan.id = uuid::Uuid::new_v4();
        child_plan.skill_id = child.clone();
        child_plan.request = format!(
            "Run {} for {} using entity id {}. {}",
            child.replace('_', " "),
            name,
            entity,
            plan.request
        );
        child_plan.parameters = serde_json::json!({
            "request": child_plan.request,
            "entityId": entity,
            "entityName": name,
            "batchParentPlanId": plan.id,
        });
        match resolve(database, &child_plan) {
            Ok(child_dataset) => {
                for card in child_dataset.provenance {
                    provenance.entry(card.id.clone()).or_insert(card);
                }
                for gap in child_dataset.gaps {
                    gaps.push(DataGap {
                        key: format!("{child}:{entity}:{}", gap.key),
                        reason: gap.reason,
                    });
                }
                let matching_rows = child_dataset
                    .rows
                    .iter()
                    .filter(|row| {
                        row.iter().any(|cell| {
                            let value = cell_display(cell);
                            value.eq_ignore_ascii_case(&name) || value == entity
                        })
                    })
                    .collect::<Vec<_>>();
                let selected_rows = if matching_rows.is_empty() {
                    child_dataset.rows.iter().collect::<Vec<_>>()
                } else {
                    matching_rows
                };
                if selected_rows.is_empty() {
                    gaps.push(DataGap {
                        key: format!("{child}:{entity}"),
                        reason: "The child skill completed but returned no rows for this entity"
                            .into(),
                    });
                    rows.push(vec![
                        text(child.clone()),
                        text(entity),
                        text(name),
                        exact(facts.to_string(), None),
                        exact(metrics.to_string(), None),
                        exact(periods.to_string(), None),
                        missing("The child skill returned no rows"),
                        text("gap"),
                    ]);
                } else {
                    for child_row in selected_rows {
                        rows.push(vec![
                            text(child.clone()),
                            text(entity.clone()),
                            text(name.clone()),
                            exact(facts.to_string(), None),
                            exact(metrics.to_string(), None),
                            exact(periods.to_string(), None),
                            text(
                                child_row
                                    .iter()
                                    .map(cell_display)
                                    .collect::<Vec<_>>()
                                    .join(" | "),
                            ),
                            text("completed"),
                        ]);
                    }
                }
            }
            Err(error) => {
                gaps.push(DataGap {
                    key: format!("{child}:{entity}"),
                    reason: error.to_string(),
                });
                rows.push(vec![
                    text(child.clone()),
                    text(entity),
                    text(name),
                    exact(facts.to_string(), None),
                    exact(metrics.to_string(), None),
                    exact(periods.to_string(), None),
                    missing(error.to_string()),
                    text("gap"),
                ]);
            }
        }
    }
    Ok(dataset(
        [
            "skill",
            "entity id",
            "entity",
            "facts",
            "metrics",
            "periods",
            "child result row",
            "status",
        ],
        rows,
        provenance.into_values().collect(),
        gaps,
        "Batch application validates one registered child skill, executes its deterministic resolver once per portfolio entity, and assembles every returned row into one artifact. Per-entity failures are retained as DataGaps rather than omitted.",
    ))
}

fn skill_recipe(plan: &SkillPlan) -> Result<SkillDataset, ResolveError> {
    let manifests = super::registry::list();
    let selected = crate::runtime::automation::recipe_steps(plan)
        .map_err(|error| ResolveError::Unsupported(error.to_string()))?;
    let rows = selected
        .iter()
        .enumerate()
        .map(|(index, step)| {
            let manifest = manifests
                .iter()
                .find(|manifest| manifest.id == step.skill_id)
                .unwrap();
            vec![
                exact((index + 1).to_string(), None),
                text(step.skill_id.clone()),
                text(manifest.title.clone()),
                text(if manifest.requires_inference {
                    "model-assisted"
                } else {
                    "offline"
                }),
                text(
                    manifest
                        .outputs
                        .iter()
                        .map(|kind| format!("{kind:?}"))
                        .collect::<Vec<_>>()
                        .join(", "),
                ),
                text(step.bound_params.to_string()),
            ]
        })
        .collect::<Vec<_>>();
    Ok(dataset(
        [
            "step",
            "skill id",
            "skill",
            "execution mode",
            "outputs",
            "bound parameters",
        ],
        rows,
        Vec::new(),
        Vec::new(),
        "The recipe was validated and persisted as a declarative ordered list of registry IDs and bound parameter objects. It cannot contain code, shell commands, or an unregistered capability; each step inherits its own resolver and verifier guards.",
    ))
}

fn cell_display(cell: &CellValue) -> String {
    match cell {
        CellValue::Exact { value, .. }
        | CellValue::Derived { value, .. }
        | CellValue::Text { value } => value.clone(),
        CellValue::Missing { reason } => format!("Missing: {reason}"),
    }
}

fn coverage_report(database: &Database) -> Result<SkillDataset, ResolveError> {
    let records = database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT entity.id, entity.canonical_name,
                    COUNT(DISTINCT fact.metric), COUNT(DISTINCT fact.period),
                    COUNT(DISTINCT fact.source_document_id), MAX(fact.fetched_at)
             FROM entities entity
             LEFT JOIN facts fact ON fact.company_id = entity.id
             WHERE entity.in_portfolio = 1
             GROUP BY entity.id, entity.canonical_name
             ORDER BY entity.canonical_name COLLATE NOCASE",
        )?;
        statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, i64>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, Option<i64>>(5)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()
    })?;
    let gaps = records
        .iter()
        .filter(|record| record.2 == 0)
        .map(|record| DataGap {
            key: record.0.clone(),
            reason: "No structured financial facts are available".into(),
        })
        .collect();
    Ok(dataset(
        ["entity", "metrics", "periods", "documents", "last checked"],
        records
            .into_iter()
            .map(|(_, name, metrics, periods, documents, checked)| {
                vec![
                    text(name),
                    exact(metrics.to_string(), None),
                    exact(periods.to_string(), None),
                    exact(documents.to_string(), None),
                    checked.map_or_else(
                        || missing("No source has been checked"),
                        |value| text(timestamp(value)),
                    ),
                ]
            })
            .collect(),
        Vec::new(),
        gaps,
        "Counts are grouped directly from local entities, facts, periods, and source documents.",
    ))
}

fn source_coverage_map(database: &Database) -> Result<SkillDataset, ResolveError> {
    let records = database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT entity.canonical_name, fact.period,
                    COUNT(DISTINCT fact.metric), COUNT(DISTINCT fact.source_document_id)
             FROM workspace_facts fact JOIN entities entity ON entity.id = fact.company_id
             WHERE entity.in_portfolio = 1
             GROUP BY entity.id, entity.canonical_name, fact.period
             ORDER BY entity.canonical_name COLLATE NOCASE, fact.period",
        )?;
        statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, i64>(3)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()
    })?;
    Ok(dataset(
        ["entity", "period", "metrics", "source documents"],
        records
            .into_iter()
            .map(|(entity, period, metrics, documents)| {
                vec![
                    text(entity),
                    text(period),
                    exact(metrics.to_string(), None),
                    exact(documents.to_string(), None),
                ]
            })
            .collect(),
        Vec::new(),
        Vec::new(),
        "Coverage is a direct inventory of locally stored fact coordinates.",
    ))
}

fn data_room_index(database: &Database) -> Result<SkillDataset, ResolveError> {
    let records = database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT document.id, document.source, COALESCE(entity.canonical_name, ''),
                    COALESCE(document.backend_record_id, ''), document.content_hash,
                    document.page_count, document.indexed_at, document.stale
             FROM documents document
             LEFT JOIN entities entity ON entity.id = document.company_id
             ORDER BY document.id COLLATE BINARY",
        )?;
        statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, Option<i64>>(5)?,
                    row.get::<_, Option<i64>>(6)?,
                    row.get::<_, bool>(7)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()
    })?;
    Ok(dataset(
        [
            "document",
            "source",
            "entity",
            "record",
            "content hash",
            "pages",
            "indexed",
            "stale",
        ],
        records
            .into_iter()
            .map(|record| {
                vec![
                    text(record.0),
                    text(record.1),
                    text(record.2),
                    text(record.3),
                    text(record.4),
                    record.5.map_or_else(
                        || missing("Page count unavailable"),
                        |value| exact(value.to_string(), None),
                    ),
                    record
                        .6
                        .map_or_else(|| missing("Not indexed"), |value| text(timestamp(value))),
                    text(if record.7 { "yes" } else { "no" }),
                ]
            })
            .collect(),
        Vec::new(),
        Vec::new(),
        "The index is read directly from the local documents table; hashes are preserved verbatim.",
    ))
}

fn citation_audit(database: &Database, plan: &SkillPlan) -> Result<SkillDataset, ResolveError> {
    let cards = thread_cards(database, plan.thread_id)?;
    let mut rows = Vec::new();
    let mut gaps = Vec::new();
    for card in &cards {
        if let Some(citation) = &card.citation {
            let status = database.with_connection(|connection| {
                connection
                    .query_row(
                        "SELECT stale FROM documents WHERE id = ?1",
                        [&citation.document_id],
                        |row| row.get::<_, bool>(0),
                    )
                    .optional()
            })?;
            let label = match status {
                Some(true) => "stale",
                Some(false) => "resolved",
                None => {
                    gaps.push(DataGap {
                        key: card.id.clone(),
                        reason: "Cited document is missing".into(),
                    });
                    "missing"
                }
            };
            rows.push(vec![
                text(card.label.clone()),
                text(citation.document_id.clone()),
                exact(citation.page.to_string(), Some(card.id.clone())),
                text(label),
            ]);
        }
    }
    Ok(dataset(
        ["evidence", "document", "page", "status"],
        rows,
        cards,
        gaps,
        "Every persisted citation was re-resolved against the current local document inventory.",
    ))
}

fn export_workbook(database: &Database, plan: &SkillPlan) -> Result<SkillDataset, ResolveError> {
    let cards = thread_cards(database, plan.thread_id)?;
    let mut rows = Vec::new();
    for card in &cards {
        for (key, value) in &card.values {
            rows.push(vec![
                text(card.id.clone()),
                text(card.label.clone()),
                text(key.clone()),
                exact(value.clone(), Some(card.id.clone())),
                text(source_kind(card)),
            ]);
        }
    }
    let empty = GroundedAnswer {
        claims: Vec::new(),
        cards: Vec::new(),
        charts: Vec::new(),
        unsupported: Vec::new(),
        coverage: GroundingCoverage::default(),
    };
    let charts = grounding::suggest_charts(&empty, &cards, None);
    let mut output = dataset(
        ["card", "label", "value key", "exact value", "source"],
        rows,
        cards,
        Vec::new(),
        "Exact evidence-card values are exported without rounding, normalization, or unit conversion.",
    );
    output.charts = charts;
    Ok(output)
}

fn thread_cards(
    database: &Database,
    thread_id: uuid::Uuid,
) -> Result<Vec<EvidenceCard>, ResolveError> {
    let payloads = database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT grounding.grounding FROM thread_message_grounding grounding
             JOIN thread_messages message ON message.id = grounding.message_id
             WHERE message.thread_id = ?1 ORDER BY message.ordinal",
        )?;
        statement
            .query_map(params![thread_id.to_string()], |row| {
                row.get::<_, String>(0)
            })?
            .collect::<Result<Vec<_>, _>>()
    })?;
    let mut cards = BTreeMap::new();
    for payload in payloads {
        let answer: GroundedAnswer = serde_json::from_str(&payload)?;
        for card in answer.cards {
            let identity = card.citation.as_ref().map_or_else(
                || format!("{}:{}", card.source_kind as u8, card.label),
                |citation| {
                    format!(
                        "{}:{}:{:?}",
                        citation.document_id, citation.page, citation.bbox
                    )
                },
            );
            cards.entry(identity).or_insert(card);
        }
    }
    Ok(cards.into_values().collect())
}

fn dataset<const N: usize>(
    columns: [&str; N],
    rows: Vec<Vec<CellValue>>,
    provenance: Vec<EvidenceCard>,
    gaps: Vec<DataGap>,
    methodology: &str,
) -> SkillDataset {
    SkillDataset {
        columns: columns
            .into_iter()
            .map(|label| DatasetColumn {
                id: label.replace(' ', "_"),
                label: label.into(),
                unit: None,
            })
            .collect(),
        rows,
        provenance,
        gaps,
        charts: Vec::new(),
        computed_at: Utc::now(),
        methodology: methodology.into(),
    }
}

fn text(value: impl Into<String>) -> CellValue {
    CellValue::Text {
        value: value.into(),
    }
}
fn exact(value: impl Into<String>, card_id: Option<String>) -> CellValue {
    CellValue::Exact {
        value: value.into(),
        card_id,
    }
}
fn missing(reason: impl Into<String>) -> CellValue {
    CellValue::Missing {
        reason: reason.into(),
    }
}
fn timestamp(value: i64) -> String {
    timestamp_datetime(value).to_rfc3339()
}

fn timestamp_datetime(value: i64) -> DateTime<Utc> {
    Utc.timestamp_opt(value, 0)
        .single()
        .unwrap_or(DateTime::<Utc>::UNIX_EPOCH)
}
fn source_kind(card: &EvidenceCard) -> String {
    format!("{:?}", card.source_kind).to_ascii_lowercase()
}

fn primary_value(card: &EvidenceCard) -> Option<&String> {
    card.values
        .iter()
        .min_by_key(|(key, _)| {
            key.strip_prefix('V')
                .and_then(|value| value.parse::<u32>().ok())
                .unwrap_or(u32::MAX)
        })
        .map(|(_, value)| value)
}

fn numeric_input(value: &str) -> Option<String> {
    let trimmed = value.trim();
    let negative = trimmed.starts_with('(');
    let candidate = trimmed.trim_start_matches(['-', '(']);
    let numeric = candidate
        .chars()
        .take_while(|character| character.is_ascii_digit() || matches!(character, ',' | '.'))
        .collect::<String>();
    if numeric.is_empty() || numeric == "." {
        return None;
    }
    Some(format!(
        "{}{}",
        if negative || trimmed.starts_with('-') {
            "-"
        } else {
            ""
        },
        numeric
    ))
}

fn request_mentions(request: &str, candidate: &str) -> bool {
    let normalize = |value: &str| {
        value
            .to_ascii_lowercase()
            .chars()
            .map(|character| {
                if character.is_ascii_alphanumeric() {
                    character
                } else {
                    ' '
                }
            })
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let request = format!(" {} ", normalize(request));
    let candidate = normalize(candidate);
    !candidate.is_empty() && request.contains(&format!(" {candidate} "))
}

use chrono::DateTime;
use rusqlite::OptionalExtension;
