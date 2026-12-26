use std::collections::BTreeMap;

use chrono::{TimeZone, Utc};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::{
    concepts,
    contracts::{
        BBox, Citation, EvidenceCard, EvidenceKind, GroundedAnswer, GroundingCoverage, SeriesKey,
        SourceKind,
    },
    index::database::Database,
    opendata::packs::{
        CardValue, derive, period,
        readiness::{self, ReadinessState},
        reconcile::{self, ReconciliationVerdict},
        store,
    },
    runtime::grounding,
};

use super::{bind::BoundPlaybook, graph};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ConceptPoint {
    pub period: String,
    pub value: CardValue,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ConceptAnswer {
    pub concept_id: String,
    pub label: String,
    pub label_ar: String,
    pub period: String,
    pub value: CardValue,
    pub previous_year: Option<CardValue>,
    pub direction: String,
    pub source_line: String,
    pub publisher_as_of: Option<String>,
    pub checked_at: Option<i64>,
    pub stale: bool,
    pub revised_from: Option<String>,
    pub reconciliation: Option<ReconciliationVerdict>,
    pub formula: Option<String>,
    pub points: Vec<ConceptPoint>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlaybookResult {
    pub playbook_id: String,
    pub title: String,
    pub answer: Option<ConceptAnswer>,
    pub answers: Vec<ConceptAnswer>,
    pub grounding: GroundedAnswer,
    pub defaults_used: Vec<String>,
    pub gaps: Vec<String>,
    pub follow_ups: Vec<crate::contracts::FollowUp>,
}

pub fn execute(database: &Database, bound: &BoundPlaybook) -> Result<PlaybookResult, String> {
    match bound.id.as_str() {
        "concept_answer" => run_concept(database, bound),
        "macro_snapshot" => run_macro(database, bound),
        "concept_compare" => run_compare(database, bound),
        "facet_breakdown" => run_concept(database, bound),
        "sector_environment" => run_concept_set(
            database,
            bound,
            &[
                "tasi_sector_index",
                "gva_by_activity",
                "pos_spending",
                "bank_credit",
            ],
            None,
        ),
        "rate_environment" => run_concept_set(database, bound, &["saibor", "repo_rate"], None),
        "fiscal_tracker" => run_concept_set(
            database,
            bound,
            &[
                "gov_revenue",
                "gov_expenditure",
                "fiscal_balance",
                "gov_debt_total",
            ],
            None,
        ),
        "regulation_lookup" => run_regulation(database, bound),
        "what_changed" => run_what_changed(database, bound),
        "auditor_check" => run_auditor_check(database, bound),
        "growth_vs_sector" | "government_exposure" | "counterparty_licences" => run_gap(
            bound,
            "This workflow needs company or register inputs before it can run.",
        ),
        _ => Err(format!("unknown playbook {}", bound.id)),
    }
}

pub fn render(result: &PlaybookResult, arabic: bool) -> String {
    if let Some(answer) = &result.answer {
        let previous = answer
            .previous_year
            .as_ref()
            .map(|value| value.display.as_str())
            .unwrap_or("—");
        if arabic {
            let direction = match answer.direction.as_str() {
                "up" => "ارتفاعاً",
                "down" => "انخفاضاً",
                _ => "دون تغيير",
            };
            return format!(
                "بلغ {} {}{} في {}، {} من {}{} قبل عام. المصدر: {}.",
                answer.label,
                answer.value.display,
                answer.value.unit_label,
                answer.period,
                direction,
                previous,
                answer.value.unit_label,
                answer.source_line
            );
        }
        return format!(
            "{} was {}{} in {}, {} from {}{} a year earlier. Source: {}.",
            answer.label,
            answer.value.display,
            answer.value.unit_label,
            answer.period,
            answer.direction,
            previous,
            answer.value.unit_label,
            answer.source_line
        );
    }
    if !result.answers.is_empty() {
        let rows = result
            .answers
            .iter()
            .map(|answer| {
                format!(
                    "- {}: {}{} ({})",
                    answer.label, answer.value.display, answer.value.unit_label, answer.period
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        return format!("{}\n\n{rows}", result.title);
    }
    if result.playbook_id == "regulation_lookup" && !result.grounding.cards.is_empty() {
        return result
            .grounding
            .cards
            .iter()
            .map(|card| format!("{} · {}", card.label, card.summary))
            .collect::<Vec<_>>()
            .join("\n\n");
    }
    if !result.gaps.is_empty() {
        return result.gaps.join(" ");
    }
    if arabic {
        "البيانات السعودية المطلوبة غير جاهزة بعد. حدّثها من شاشة المصادر، وستبقى آخر نسخة جيدة متاحة دون اتصال.".into()
    } else {
        "That Saudi series is not ready yet. Refresh Saudi data in Sources; the last good version remains available offline.".into()
    }
}

fn run_concept(database: &Database, bound: &BoundPlaybook) -> Result<PlaybookResult, String> {
    let concept_id = bound
        .concept_id
        .as_deref()
        .ok_or("concept_answer requires a concept")?;
    let answer = concept_answer(database, concept_id, bound.window, bound.arabic)?;
    let cards = answer
        .as_ref()
        .map(|answer| cards_for_answer(database, answer))
        .transpose()?
        .unwrap_or_default();
    let mut grounding = GroundedAnswer {
        claims: Vec::new(),
        cards: cards.clone(),
        charts: Vec::new(),
        unsupported: Vec::new(),
        coverage: GroundingCoverage {
            cards_offered: cards.len() as u32,
            cards_cited: cards.len() as u32,
            ..GroundingCoverage::default()
        },
    };
    grounding.charts = grounding::conversation_charts(&grounding, &cards, concept_id);
    let gaps = answer
        .is_none()
        .then(|| {
            format!("Saudi data for {concept_id} is not ready. Refresh Saudi data in Sources.")
        })
        .into_iter()
        .collect();
    Ok(PlaybookResult {
        playbook_id: bound.id.clone(),
        title: super::schema::get(&bound.id)
            .map(|definition| {
                if bound.arabic {
                    definition.title.ar.clone()
                } else {
                    definition.title.en.clone()
                }
            })
            .unwrap_or_else(|| bound.id.clone()),
        answer: answer.clone(),
        answers: answer.into_iter().collect(),
        grounding,
        defaults_used: bound.defaults_used.clone(),
        gaps,
        follow_ups: graph::concept_follow_ups(concept_id, bound.arabic),
    })
}

fn run_macro(database: &Database, bound: &BoundPlaybook) -> Result<PlaybookResult, String> {
    let ids = [
        "gdp_real_growth",
        "non_oil_gdp_growth",
        "inflation_cpi",
        "unemployment_saudis",
        "repo_rate",
        "saibor",
        "pos_spending",
        "pmi",
    ];
    let mut answers = Vec::new();
    let mut gaps = Vec::new();
    for id in ids {
        match concept_answer(
            database,
            id,
            concepts::get(id).map_or(12, |concept| concept.default_window),
            bound.arabic,
        )? {
            Some(answer) => answers.push(answer),
            None => gaps.push(format!("{id} is not ready")),
        }
    }
    let mut cards = Vec::new();
    for answer in &answers {
        cards.extend(cards_for_answer(database, answer)?);
    }
    let mut grounding = GroundedAnswer {
        claims: Vec::new(),
        cards: cards.clone(),
        charts: Vec::new(),
        unsupported: gaps.clone(),
        coverage: GroundingCoverage {
            cards_offered: cards.len() as u32,
            cards_cited: cards.len() as u32,
            ..GroundingCoverage::default()
        },
    };
    grounding.charts = grounding::suggest_charts(&grounding, &cards, None)
        .into_iter()
        .take(4)
        .collect();
    Ok(PlaybookResult {
        playbook_id: bound.id.clone(),
        title: if bound.arabic {
            "لمحة عن الاقتصاد السعودي".into()
        } else {
            "Saudi macro snapshot".into()
        },
        answer: None,
        answers,
        grounding,
        defaults_used: bound.defaults_used.clone(),
        gaps,
        follow_ups: graph::concept_follow_ups("inflation_cpi", bound.arabic),
    })
}

fn run_compare(database: &Database, bound: &BoundPlaybook) -> Result<PlaybookResult, String> {
    let first = bound.concept_id.as_deref().unwrap_or("inflation_cpi");
    let second = concepts::get(first)
        .and_then(|concept| concept.related.first())
        .map(String::as_str)
        .unwrap_or("repo_rate");
    run_concept_set(database, bound, &[first, second], None)
}

fn run_concept_set(
    database: &Database,
    bound: &BoundPlaybook,
    ids: &[&str],
    gap: Option<&str>,
) -> Result<PlaybookResult, String> {
    let mut answers = Vec::new();
    let mut gaps = Vec::new();
    let mut cards = Vec::new();
    for id in ids {
        match concept_answer(
            database,
            id,
            concepts::get(id).map_or(bound.window, |concept| concept.default_window),
            bound.arabic,
        )? {
            Some(answer) => {
                cards.extend(cards_for_answer(database, &answer)?);
                answers.push(answer);
            }
            None => gaps.push(format!("{id} is not ready")),
        }
    }
    if let Some(gap) = gap {
        gaps.push(gap.into());
    }
    let mut grounding = GroundedAnswer {
        claims: Vec::new(),
        cards: cards.clone(),
        charts: Vec::new(),
        unsupported: gaps.clone(),
        coverage: GroundingCoverage {
            cards_offered: cards.len() as u32,
            cards_cited: cards.len() as u32,
            ..GroundingCoverage::default()
        },
    };
    grounding.charts = grounding::suggest_charts(&grounding, &cards, None)
        .into_iter()
        .take(4)
        .collect();
    let title = super::schema::get(&bound.id)
        .map(|definition| {
            if bound.arabic {
                definition.title.ar.clone()
            } else {
                definition.title.en.clone()
            }
        })
        .unwrap_or_else(|| bound.id.clone());
    Ok(PlaybookResult {
        playbook_id: bound.id.clone(),
        title,
        answer: None,
        answers,
        grounding,
        defaults_used: bound.defaults_used.clone(),
        gaps,
        follow_ups: graph::generic_follow_ups(&bound.id, bound.arabic),
    })
}

fn run_regulation(database: &Database, bound: &BoundPlaybook) -> Result<PlaybookResult, String> {
    let query = bound
        .concept_id
        .as_deref()
        .unwrap_or("related party transactions");
    let hits = crate::library::search::search(
        database,
        query,
        &crate::library::LibraryFilter::default(),
        5,
    )?;
    let cards = hits
        .iter()
        .map(crate::library::search::evidence_card)
        .collect::<Vec<_>>();
    let gaps=cards.is_empty().then(||"No matching government-library passage is indexed. Import or refresh the document library.".into()).into_iter().collect::<Vec<_>>();
    let grounding = GroundedAnswer {
        claims: Vec::new(),
        cards: cards.clone(),
        charts: Vec::new(),
        unsupported: gaps.clone(),
        coverage: GroundingCoverage {
            cards_offered: cards.len() as u32,
            cards_cited: cards.len() as u32,
            ..GroundingCoverage::default()
        },
    };
    let title = if bound.arabic {
        "البحث في الأنظمة السعودية"
    } else {
        "Saudi regulation lookup"
    };
    Ok(PlaybookResult {
        playbook_id: bound.id.clone(),
        title: title.into(),
        answer: None,
        answers: Vec::new(),
        grounding,
        defaults_used: bound.defaults_used.clone(),
        gaps,
        follow_ups: graph::generic_follow_ups(&bound.id, bound.arabic),
    })
}

fn run_what_changed(database: &Database, bound: &BoundPlaybook) -> Result<PlaybookResult, String> {
    let ids = database
        .with_connection(|connection| {
            let mut statement = connection.prepare(
                "SELECT DISTINCT series_id FROM pack_revisions ORDER BY detected_at DESC LIMIT 5",
            )?;
            statement
                .query_map([], |row| row.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|error| error.to_string())?;
    let concepts = crate::concepts::catalogue()
        .iter()
        .filter(|concept| concept.series.iter().any(|series| ids.contains(series)))
        .map(|concept| concept.id.as_str())
        .take(5)
        .collect::<Vec<_>>();
    if concepts.is_empty() {
        return run_concept_set(
            database,
            bound,
            &["inflation_cpi", "repo_rate"],
            Some("No official-data revisions have been detected since the stored snapshots."),
        );
    }
    run_concept_set(database, bound, &concepts, None)
}

fn run_gap(bound: &BoundPlaybook, message: &str) -> Result<PlaybookResult, String> {
    let gaps = vec![message.into()];
    Ok(PlaybookResult {
        playbook_id: bound.id.clone(),
        title: super::schema::get(&bound.id)
            .map(|definition| {
                if bound.arabic {
                    definition.title.ar.clone()
                } else {
                    definition.title.en.clone()
                }
            })
            .unwrap_or_else(|| bound.id.clone()),
        answer: None,
        answers: Vec::new(),
        grounding: GroundedAnswer {
            claims: Vec::new(),
            cards: Vec::new(),
            charts: Vec::new(),
            unsupported: gaps.clone(),
            coverage: GroundingCoverage::default(),
        },
        defaults_used: bound.defaults_used.clone(),
        gaps,
        follow_ups: graph::generic_follow_ups(&bound.id, bound.arabic),
    })
}

fn run_auditor_check(database: &Database, bound: &BoundPlaybook) -> Result<PlaybookResult, String> {
    let Some(auditor) = bound.concept_id.as_deref() else {
        return run_gap(
            bound,
            "Name the auditor from the filing to check the latest CMA register snapshot.",
        );
    };
    let check = crate::runtime::public_detectors::auditor_registration_check(database, auditor)?;
    let cards = check.evidence.into_iter().collect::<Vec<_>>();
    let gaps = cards
        .is_empty()
        .then(|| format!("{} {}", check.review_text, check.blind_spot))
        .into_iter()
        .collect::<Vec<_>>();
    let grounding = GroundedAnswer {
        claims: Vec::new(),
        cards: cards.clone(),
        charts: Vec::new(),
        unsupported: gaps.clone(),
        coverage: GroundingCoverage {
            cards_offered: cards.len() as u32,
            cards_cited: cards.len() as u32,
            ..GroundingCoverage::default()
        },
    };
    Ok(PlaybookResult {
        playbook_id: bound.id.clone(),
        title: if bound.arabic {
            "التحقق من تسجيل المراجع".into()
        } else {
            "Auditor registration check".into()
        },
        answer: None,
        answers: Vec::new(),
        grounding,
        defaults_used: bound.defaults_used.clone(),
        gaps,
        follow_ups: graph::generic_follow_ups(&bound.id, bound.arabic),
    })
}

fn concept_answer(
    database: &Database,
    concept_id: &str,
    window: u32,
    arabic: bool,
) -> Result<Option<ConceptAnswer>, String> {
    let concept =
        concepts::get(concept_id).ok_or_else(|| format!("unknown Saudi concept {concept_id}"))?;
    let ready = readiness::get(database, concept_id)?;
    let Some(series_id) = ready.best_series_id.as_deref() else {
        return Ok(None);
    };
    let metadata = metadata(database, series_id)?;
    let use_derived_yoy = concept.headline == "yoy"
        && !matches!(
            metadata.value_kind.as_str(),
            "percent" | "fraction" | "ratio"
        );
    let raw_points = if series_id.starts_with("derived:") {
        derived_points(database, series_id, "sum", window as usize)?
    } else if use_derived_yoy {
        derived_points(database, series_id, "yoy", window as usize)?
    } else {
        store::points(database, series_id, window as usize)?
            .into_iter()
            .map(|point| {
                (
                    point.period,
                    point.value,
                    point.snapshot_sha256,
                    point.locator,
                )
            })
            .collect()
    };
    let Some((latest_period, latest_literal, _, _)) = raw_points.first().cloned() else {
        return Ok(None);
    };
    let output_kind = if use_derived_yoy {
        "percent"
    } else {
        metadata.value_kind.as_str()
    };
    let unit = if use_derived_yoy {
        "% y/y"
    } else {
        metadata.unit.as_deref().unwrap_or("")
    };
    let value = derive::card_value(
        &latest_literal,
        output_kind,
        if use_derived_yoy {
            2
        } else {
            metadata.display_precision
        },
        unit,
    )?;
    let prior_period = period::year_earlier(&latest_period);
    let previous_year = prior_period
        .as_ref()
        .and_then(|prior| raw_points.iter().find(|(period, ..)| period == prior))
        .map(|(_, literal, ..)| {
            derive::card_value(
                literal,
                output_kind,
                if use_derived_yoy {
                    2
                } else {
                    metadata.display_precision
                },
                unit,
            )
        })
        .transpose()?;
    let direction = previous_year
        .as_ref()
        .map_or("unchanged", |prior| {
            let current = derive::decimal(&value.display.replace(',', "")).unwrap_or_default();
            let prior = derive::decimal(&prior.display.replace(',', "")).unwrap_or_default();
            if current > prior {
                "up"
            } else if current < prior {
                "down"
            } else {
                "unchanged"
            }
        })
        .to_owned();
    let points = raw_points
        .iter()
        .rev()
        .map(|(period, literal, ..)| {
            Ok(ConceptPoint {
                period: period.clone(),
                value: derive::card_value(
                    literal,
                    output_kind,
                    if use_derived_yoy {
                        2
                    } else {
                        metadata.display_precision
                    },
                    unit,
                )?,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    let source_line = if metadata.aggregator.is_some() {
        format!("{} via DataSaudi", metadata.publisher)
    } else {
        format!("{} (NSDP)", metadata.publisher)
    };
    let revised_from = database.with_connection(|connection| connection.query_row(
        "SELECT old_value FROM pack_revisions WHERE series_id=?1 AND period=?2 ORDER BY detected_at DESC LIMIT 1", params![series_id,latest_period], |row| row.get::<_,String>(0)
    ).optional()).map_err(|error| error.to_string())?;
    let formula = series_id
        .starts_with("derived:")
        .then(|| "SAU_CGD_TDD_XDC + SAU_CGD_TDF_XDC".into())
        .or_else(|| use_derived_yoy.then(|| "(x_t / x_t-1y - 1) × 100".into()));
    Ok(Some(ConceptAnswer {
        concept_id: concept_id.into(),
        label: if arabic {
            concept.label_ar.clone()
        } else {
            concept.label_en.clone()
        },
        label_ar: concept.label_ar.clone(),
        period: latest_period.clone(),
        value,
        previous_year,
        direction,
        source_line,
        publisher_as_of: ready.last_period.clone(),
        checked_at: metadata.checked_at,
        stale: ready.state == ReadinessState::Stale,
        revised_from,
        reconciliation: reconcile::latest(database, concept_id, &latest_period)?,
        formula,
        points,
    }))
}

struct SeriesMetadata {
    value_kind: String,
    unit: Option<String>,
    display_precision: u32,
    publisher: String,
    aggregator: Option<String>,
    checked_at: Option<i64>,
}

fn metadata(database: &Database, series_id: &str) -> Result<SeriesMetadata, String> {
    if series_id.starts_with("derived:") {
        return Ok(SeriesMetadata {
            value_kind: "amount".into(),
            unit: Some("SAR million".into()),
            display_precision: 0,
            publisher: "Saudi Arabia NSDP (Ministry of Finance)".into(),
            aggregator: None,
            checked_at: None,
        });
    }
    database.with_connection(|connection| connection.query_row(
        "SELECT series.value_kind,series.unit,series.display_precision,series.publisher,series.aggregator,source.last_success_at FROM pack_series series JOIN pack_sources source ON source.id=series.source_id WHERE series.series_id=?1",
        [series_id], |row| Ok(SeriesMetadata { value_kind: row.get(0)?, unit: row.get(1)?, display_precision: row.get::<_,i64>(2)? as u32, publisher: row.get(3)?, aggregator: row.get(4)?, checked_at: row.get(5)? })
    )).map_err(|error| error.to_string())
}

fn derived_points(
    database: &Database,
    series_id: &str,
    kind: &str,
    limit: usize,
) -> Result<Vec<(String, String, String, String)>, String> {
    let rows: Vec<(String,String,String,String)> = database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT period,value,inputs_json FROM pack_derived derived WHERE series_id=?1 AND kind=?2 AND epoch=(SELECT MAX(epoch) FROM pack_derived WHERE series_id=?1 AND kind=?2) ORDER BY period DESC LIMIT ?3"
        )?;
        statement.query_map(params![series_id,kind,limit as i64], |row| Ok((row.get(0)?,row.get(1)?,String::new(),row.get(2)?)))?.collect()
    }).map_err(|error| error.to_string())?;
    rows.into_iter()
        .map(|(period, value, _, inputs_json)| {
            let inputs: serde_json::Value =
                serde_json::from_str(&inputs_json).map_err(|error| error.to_string())?;
            let input = inputs
                .as_array()
                .and_then(|values| values.first())
                .ok_or("derived point has no source input")?;
            let input_series = input
                .get("series_id")
                .and_then(serde_json::Value::as_str)
                .ok_or("derived input has no series_id")?;
            let input_period = input
                .get("period")
                .and_then(serde_json::Value::as_str)
                .ok_or("derived input has no period")?;
            let source = database
                .with_connection(|connection| {
                    connection.query_row(
            "SELECT snapshot_sha256,locator FROM pack_current WHERE series_id=?1 AND period=?2",
            params![input_series,input_period],
            |row| Ok((row.get::<_,String>(0)?,row.get::<_,String>(1)?)),
        ).optional()
                })
                .map_err(|error| error.to_string())?
                .ok_or_else(|| {
                    format!("derived input {input_series} {input_period} has no source observation")
                })?;
            Ok((
                period,
                value,
                source.0,
                format!("{inputs_json}; source_locator={}", source.1),
            ))
        })
        .collect()
}

fn cards_for_answer(
    database: &Database,
    answer: &ConceptAnswer,
) -> Result<Vec<EvidenceCard>, String> {
    let concept = concepts::get(&answer.concept_id).ok_or("concept disappeared")?;
    let ready = readiness::get(database, &answer.concept_id)?;
    let Some(series_id) = ready.best_series_id else {
        return Ok(Vec::new());
    };
    let metadata = metadata(database, &series_id)?;
    let points = if series_id.starts_with("derived:") {
        derived_points(database, &series_id, "sum", answer.points.len())?
    } else if answer
        .formula
        .as_deref()
        .is_some_and(|formula| formula.starts_with("(x_t"))
    {
        derived_points(database, &series_id, "yoy", answer.points.len())?
    } else {
        store::points(database, &series_id, answer.points.len())?
            .into_iter()
            .map(|point| {
                (
                    point.period,
                    point.value,
                    point.snapshot_sha256,
                    point.locator,
                )
            })
            .collect()
    };
    points
        .into_iter()
        .map(|(period, literal, snapshot, locator)| {
            let point = answer
                .points
                .iter()
                .find(|point| point.period == period)
                .ok_or_else(|| format!("missing formatted point {period}"))?;
            let mut values = BTreeMap::new();
            values.insert("exact".into(), literal);
            values.insert("display".into(), point.value.display.clone());
            values.insert("unitLabel".into(), point.value.unit_label.clone());
            values.insert("period".into(), period.clone());
            values.insert("publisher".into(), metadata.publisher.clone());
            values.insert("sourceLine".into(), answer.source_line.clone());
            if let Some(formula) = &answer.formula {
                values.insert("formula".into(), formula.clone());
            }
            values.insert("stale".into(), answer.stale.to_string());
            if period == answer.period {
                values.insert("direction".into(), answer.direction.clone());
                if let Some(previous) = &answer.previous_year {
                    values.insert("previousYear".into(), previous.display.clone());
                }
                if let Some(publisher_as_of) = &answer.publisher_as_of {
                    values.insert("publisherAsOf".into(), publisher_as_of.clone());
                }
                if let Some(checked_at) = answer.checked_at {
                    values.insert("checkedAt".into(), checked_at.to_string());
                }
                if let Some(revised_from) = &answer.revised_from {
                    values.insert("revisedFrom".into(), revised_from.clone());
                }
                if let Some(reconciliation) = answer.reconciliation {
                    values.insert(
                        "reconciliation".into(),
                        match reconciliation {
                            ReconciliationVerdict::Match => "match",
                            ReconciliationVerdict::WithinTolerance => "within_tolerance",
                            ReconciliationVerdict::Mismatch => "mismatch",
                        }
                        .into(),
                    );
                }
            }
            let record_as_of = period_date(&period);
            Ok(EvidenceCard {
                id: format!("pack:{}:{series_id}:{period}", answer.concept_id),
                kind: EvidenceKind::PublicObservation,
                label: concept.label_en.clone(),
                summary: format!(
                    "{} · {}{}",
                    period, point.value.display, point.value.unit_label
                ),
                values,
                series_key: Some(SeriesKey {
                    entity_id: "SAU".into(),
                    entity_name: "Saudi Arabia".into(),
                    metric: answer.concept_id.clone(),
                    period: period.clone(),
                    period_ordinal: period::ordinal(&period).unwrap_or(0),
                    unit: Some(point.value.unit_label.clone()),
                }),
                citation: (!snapshot.is_empty()).then(|| Citation {
                    document_id: format!(
                        "{}:{snapshot}",
                        if series_id.starts_with("datasaudi:") {
                            "datasaudi"
                        } else {
                            "nsdp_sdmx"
                        }
                    ),
                    backend_record_id: locator,
                    page: 0,
                    bbox: BBox {
                        x1: 0.0,
                        y1: 0.0,
                        x2: 0.0,
                        y2: 0.0,
                    },
                    record_as_of,
                }),
                source_kind: SourceKind::PublicDataset,
                as_of: record_as_of,
                confidence: 1.0,
                used_by: Vec::new(),
            })
        })
        .collect()
}

fn period_date(period: &str) -> chrono::DateTime<Utc> {
    let year = period
        .get(..4)
        .and_then(|value| value.parse().ok())
        .unwrap_or(1970);
    let month = if period.contains("-Q") {
        period
            .get(6..7)
            .and_then(|value| value.parse::<u32>().ok())
            .map(|quarter| quarter * 3)
            .unwrap_or(1)
    } else {
        period
            .get(5..7)
            .and_then(|value| value.parse().ok())
            .unwrap_or(1)
    };
    Utc.with_ymd_and_hms(year, month.clamp(1, 12), 1, 0, 0, 0)
        .single()
        .unwrap_or_else(Utc::now)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        contracts::FollowUpReadiness,
        index::database::Database,
        playbooks::{bind, schema},
    };

    #[test]
    fn every_playbook_has_a_never_stuck_offline_result() {
        let database = Database::open_in_memory().unwrap();

        for definition in schema::catalogue() {
            let concept_id = matches!(
                definition.id.as_str(),
                "concept_answer" | "concept_compare" | "facet_breakdown"
            )
            .then_some("inflation_cpi");
            let bound = bind::playbook(&definition.id, concept_id, None, false).unwrap();
            let result = execute(&database, &bound)
                .unwrap_or_else(|error| panic!("{} failed offline: {error}", definition.id));

            assert_eq!(result.playbook_id, definition.id);
            assert!(
                result.follow_ups.len() >= usize::from(definition.min_follow_ups),
                "{} returned only {} follow-ups",
                definition.id,
                result.follow_ups.len()
            );
            assert!(
                result.follow_ups.iter().any(|follow_up| matches!(
                    follow_up.readiness,
                    FollowUpReadiness::Ready { .. }
                )),
                "{} has no Ready follow-up",
                definition.id
            );
        }
    }

    #[test]
    fn regulation_lookup_returns_verbatim_anchored_passages() {
        let database = Database::open_reference_in_memory().unwrap();
        database.with_connection(|connection| {
            connection.execute("INSERT INTO opendata_snapshots(sha256,connector_id,url,status,content_type,byte_len,payload,retrieved_at,origin) VALUES('law','saudi_documents','user-import://law',NULL,'application/pdf',1,x'25',1,'user_import')", [])?;
            connection.execute("INSERT INTO library_meta(document_id,pack_id,doc_type,issuer,period,language,url,sha256,version_date) VALUES('companies-law-v1','saudi_documents','law','Bureau of Experts','2022','en','https://example.invalid','law','2022-06-30')", [])?;
            connection.execute("INSERT INTO library_passages(document_id,ordinal,text,page,anchor_kind,anchor_label,snapshot_sha256) VALUES('companies-law-v1',1,'A director shall disclose any direct or indirect interest in related party transactions.',34,'article','Article 71','law')", [])?;
            Ok(())
        }).unwrap();
        let bound = bind::playbook(
            "regulation_lookup",
            Some("related party transactions"),
            None,
            false,
        )
        .unwrap();
        let result = execute(&database, &bound).unwrap();
        let output = render(&result, false);
        assert!(output.contains("Article 71"));
        assert!(output.contains("A director shall disclose"));
        assert_eq!(result.grounding.cards.len(), 1);
    }

    #[test]
    fn auditor_playbook_returns_cited_register_evidence() {
        let database = Database::open_reference_in_memory().unwrap();
        database.with_connection(|connection| connection.execute("INSERT INTO opendata_snapshots(sha256,connector_id,url,status,content_type,byte_len,payload,retrieved_at,origin) VALUES('register','saudi_registers','user-import://cma',NULL,'text/html',1,x'25',1,'user_import')", [])).unwrap();
        let entries = crate::opendata::connectors::saudi::register_html::parse_table(
            br#"<table><tr><td>Example &amp; Co. Certified Public Accountants</td><td>CPA-1234</td></tr></table>"#,
        )
        .unwrap();
        crate::opendata::connectors::saudi::register_html::persist(
            &database,
            "cma_registered_accounting_firms",
            "register",
            &entries,
        )
        .unwrap();
        let bound = bind::playbook("auditor_check", Some("Example CPAs"), None, false).unwrap();
        let result = execute(&database, &bound).unwrap();
        assert!(result.gaps.is_empty());
        assert_eq!(result.grounding.cards.len(), 1);
        assert!(result.grounding.cards[0].citation.is_some());
    }
}
