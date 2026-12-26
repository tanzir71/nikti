pub const GENERAL_QUESTION_PROMPT: &str = crate::llm::prompts::GENERAL.system;

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, TimeZone, Utc};
use regex::Regex;
use rust_decimal::Decimal;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::{
    contracts::{
        AnswerChartKind, AxisSpec, BBox, ChartSpec, Citation, ComposedText, ContextBlockKind,
        DataPoint, EvidenceCard, EvidenceKind, GroundedAnswer, GroundedClaim, GroundingCoverage,
        NumberFormat, SeriesKey, SeriesSpec, SourceKind, canonical_period_ordinal,
    },
    index::{
        database::{Database, DatabaseError},
        embedding::DeterministicLocalEmbedder,
        ingest::Embedder,
        search::{SearchError, hybrid_search},
    },
    llm::{
        context::{Block, TokenBudget, assemble},
        policy::{CallSite, DataClass},
        preflight::{InferenceCallError, InferenceManager},
        prompts,
        tokens::EstimatedTokenCounter,
    },
    runtime::tools::{
        AgentRole, ArithmeticExpression, ExactComparison, ToolCall, authorize_tool, compare_exact,
        evaluate, resolve_entity,
    },
};

const TOOL_NAME: &str = "emit_grounded_answer";
const DEFAULT_CARD_LIMIT: usize = 12;
const HARD_CARD_LIMIT: usize = 20;

#[derive(Debug, thiserror::Error)]
pub enum GroundingError {
    #[error(transparent)]
    Database(#[from] DatabaseError),
    #[error(transparent)]
    Search(#[from] SearchError),
    #[error(transparent)]
    Inference(#[from] InferenceCallError),
    #[error(transparent)]
    Client(#[from] crate::llm::client::ClientError),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Tool(#[from] crate::runtime::tools::ToolError),
    #[error("grounding output was invalid: {0}")]
    InvalidOutput(String),
}

#[derive(Debug, Clone)]
struct PendingCard {
    kind: EvidenceKind,
    label: String,
    raw_summary: String,
    exact_value: Option<String>,
    series_key: Option<SeriesKey>,
    citation: Option<Citation>,
    source_kind: SourceKind,
    as_of: DateTime<Utc>,
    confidence: f32,
    relevance: i32,
    dedup_key: String,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct GroundedAnswerToolArguments {
    claims: Vec<GroundedClaimArgument>,
    unsupported: Vec<String>,
    preferred_chart: PreferredChartKind,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct GroundedClaimArgument {
    text: String,
    cards: String,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum PreferredChartKind {
    None,
    Line,
    Bar,
    GroupedBar,
    StackedBar,
    Donut,
    Waterfall,
}

impl From<PreferredChartKind> for AnswerChartKind {
    fn from(value: PreferredChartKind) -> Self {
        match value {
            PreferredChartKind::None => Self::Line,
            PreferredChartKind::Line => Self::Line,
            PreferredChartKind::Bar => Self::Bar,
            PreferredChartKind::GroupedBar => Self::GroupedBar,
            PreferredChartKind::StackedBar => Self::StackedBar,
            PreferredChartKind::Donut => Self::Donut,
            PreferredChartKind::Waterfall => Self::Waterfall,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct VerificationOutcome {
    pub answer: GroundedAnswer,
    pub all_claims_rejected: bool,
}

/// Phase one: collect a small, ranked set of addressable cards without putting
/// exact figures into the text that will be sent to the model.
pub fn collect_cards(
    database: &Database,
    thread_id: Uuid,
    query: &str,
    deep_research: bool,
    limit: usize,
) -> Result<Vec<EvidenceCard>, GroundingError> {
    let requested_limit = if limit == 0 {
        DEFAULT_CARD_LIMIT
    } else {
        limit.min(HARD_CARD_LIMIT)
    };
    let selected_document = crate::coverage::publications::selected_document(query);
    let relationships = selected_document.is_none() && query_requests_relationships(query);
    let comparative = selected_document.is_none() && query_requests_comparison(query);
    let pair: Option<[String; 2]> = if relationships || comparative {
        super::resolve_turn::catalogue_matches(database, query)
            .map_err(GroundingError::InvalidOutput)?
            .try_into()
            .ok()
    } else {
        None
    };
    let pair_relationship =
        relationships && pair.is_some() && !super::resolve_turn::is_comparative(query);
    let mut candidates = if let Some(id) = selected_document {
        collect_selected_publication(database, id, query)?
    } else if pair_relationship {
        // A mention of either company alone is not evidence of a connection.
        // Require an actual link before adding context to a multi-part idea.
        let mut edges = collect_edge_cards(database, query, pair.as_ref())?;
        let question = normalize(query);
        if !edges.is_empty()
            && (question.contains("what changed") || question.contains("fresh evidence"))
        {
            edges.extend(collect_fact_cards(database, query)?);
        }
        edges
    } else {
        collect_fact_cards(database, query)?
    };
    if selected_document.is_none() && !pair_relationship {
        candidates.extend(collect_public_cards(database, query)?);
        candidates.extend(collect_chunk_cards(
            database,
            thread_id,
            query,
            if deep_research { 8 } else { 4 },
        )?);
        if relationships {
            candidates.extend(collect_edge_cards(database, query, pair.as_ref())?);
        }
        candidates.extend(collect_finding_cards(database, thread_id, query)?);
    }

    candidates.sort_by(|left, right| {
        right
            .relevance
            .cmp(&left.relevance)
            .then_with(|| right.confidence.total_cmp(&left.confidence))
            .then_with(|| right.as_of.cmp(&left.as_of))
            .then_with(|| left.label.cmp(&right.label))
    });
    let mut dedup = BTreeSet::new();
    candidates.retain(|card| dedup.insert(card.dedup_key.clone()));
    if pair_relationship {
        candidates.sort_by_key(|candidate| candidate.kind != EvidenceKind::Edge);
    }
    let comparative = comparative
        && !pair_relationship
        && match pair.as_ref() {
            Some(names) => promote_pair(&mut candidates, names, query),
            None => true,
        };
    candidates.truncate(
        requested_limit
            .saturating_sub(usize::from(comparative))
            .max(1),
    );

    let mut value_index = 1_u32;
    let mut cards = candidates
        .into_iter()
        .enumerate()
        .map(|(index, card)| {
            let (summary, values) = mask_summary(
                &card.raw_summary,
                card.exact_value.as_deref(),
                &mut value_index,
            );
            EvidenceCard {
                id: format!("E{}", index + 1),
                kind: card.kind,
                label: card.label,
                summary,
                values,
                series_key: card.series_key,
                citation: card.citation,
                source_kind: card.source_kind,
                as_of: card.as_of,
                confidence: card.confidence,
                used_by: Vec::new(),
            }
        })
        .collect::<Vec<_>>();
    if comparative
        && let Some(mut comparison) = comparison_card(&cards, query_requests_computation(query))
    {
        comparison.id = format!("E{}", cards.len() + 1);
        cards.push(comparison);
    }
    Ok(cards)
}

// Choose both sides before applying the evidence budget. An older period for
// the first company is not a replacement for the second company's filing.
fn promote_pair(candidates: &mut [PendingCard], names: &[String; 2], query: &str) -> bool {
    #[derive(Default)]
    struct Observations {
        indices: [Option<usize>; 2],
        conflict: bool,
    }
    let mut pairs = BTreeMap::new();
    let requested = super::router::metric_ids(query);
    let periods = super::router::period_tokens(query)
        .into_iter()
        .filter(|period| period != "LATEST")
        .map(|period| period.replace(' ', ""))
        .collect::<BTreeSet<_>>();
    let mut eligible_metrics = BTreeMap::new();
    for (index, card) in candidates.iter().enumerate() {
        let Some(series) = &card.series_key else {
            continue;
        };
        let Some(side) = names.iter().position(|name| name == &series.entity_name) else {
            continue;
        };
        if !periods.is_empty() {
            let period = series.period.to_ascii_uppercase().replace(' ', "");
            let year = period.strip_prefix("FY").unwrap_or(&period);
            if !periods.contains(&period)
                && !(year.len() == 4 && (periods.contains(year) || periods.contains(&format!("FY{year}")))) {
                continue;
            }
        }
        if !requested.is_empty() && !*eligible_metrics.entry(series.metric.as_str()).or_insert_with(|| {
            super::router::metric_ids(&series.metric).iter().any(|metric| requested.contains(metric))
        }) {
            continue;
        }
        let Some(value) = card
            .exact_value
            .as_deref()
            .and_then(|text| super::tools::parse_exact_decimal(text).ok())
        else {
            continue;
        };
        let key = (&series.metric, &series.period, &series.unit);
        let observations = pairs.entry(key).or_insert_with(Observations::default);
        if let Some(previous) = observations.indices[side] {
            let earlier = &candidates[previous];
            if earlier
                .exact_value
                .as_deref()
                .and_then(|text| super::tools::parse_exact_decimal(text).ok())
                != Some(value)
                || earlier
                    .series_key
                    .as_ref()
                    .is_none_or(|key| key.entity_id != series.entity_id)
            {
                observations.conflict = true;
            }
        } else {
            observations.indices[side] = Some(index);
        }
    }
    let best = pairs
        .into_values()
        .filter(|obs| !obs.conflict)
        .filter_map(|obs| {
            let [Some(a), Some(b)] = obs.indices else {
                return None;
            };
            let left = &candidates[a];
            let right = &candidates[b];
            let series = left.series_key.as_ref()?;
            if series.entity_id == right.series_key.as_ref()?.entity_id {
                return None;
            }
            Some((
                (left.relevance + right.relevance, series.period_ordinal),
                [a, b],
            ))
        })
        .max_by_key(|(rank, _)| *rank);
    let Some((_, [mut a, mut b])) = best else {
        return false;
    };
    let text = normalize(query);
    drop(eligible_metrics);
    if let (Some(first), Some(second)) = (
        text.find(&normalize(&names[0])),
        text.find(&normalize(&names[1])),
    ) && second < first
    {
        std::mem::swap(&mut a, &mut b);
    }
    candidates.swap(0, a);
    candidates.swap(1, if b == 0 { a } else { b });
    true
}

fn collect_selected_publication(
    database: &Database,
    id: &str,
    query: &str,
) -> Result<Vec<PendingCard>, GroundingError> {
    database.with_connection(|c|{
        let attached=c.prepare("PRAGMA database_list")?.query_map([],|r|r.get::<_,String>(1))?.collect::<Result<Vec<_>,_>>()?.iter().any(|name|name=="reference");
        let schema=if attached {"reference."} else {""};
        let mut stmt=c.prepare(&format!("SELECT p.id,p.text,p.page,p.anchor_label,p.snapshot_sha256,m.version_date,m.issuer FROM {schema}library_passages p JOIN {schema}library_meta m ON m.document_id=p.document_id WHERE p.document_id=?1 ORDER BY p.ordinal LIMIT 10000"))?;
        let visible_query=query.replace(&format!("[document:{id}]"), "");
        let terms=visible_query.split_whitespace().filter(|t|t.len()>2).map(str::to_lowercase).take(20).collect::<Vec<_>>();
        let rows=stmt.query_map([id],|r|{
            let text:String=r.get(1)?;let page:u32=r.get::<_,i64>(2)? as u32;let anchor:Option<String>=r.get(3)?;let version:Option<String>=r.get(5)?;
            let as_of=version.as_deref().and_then(|d|chrono::NaiveDate::parse_from_str(d,"%Y-%m-%d").ok()).and_then(|d|d.and_hms_opt(0,0,0)).map(|d|Utc.from_utc_datetime(&d)).unwrap_or_else(Utc::now);
            let relevance=terms.iter().filter(|t|text.to_lowercase().contains(t.as_str())).count() as i32;
            Ok(PendingCard{kind:EvidenceKind::LibraryPassage,label:format!("{} · {}",r.get::<_,String>(6)?,anchor.unwrap_or_else(||format!("Page {page}"))),raw_summary:text,exact_value:None,series_key:None,citation:Some(Citation{document_id:id.into(),backend_record_id:r.get(4)?,page,bbox:BBox{x1:0.0,y1:0.0,x2:0.0,y2:0.0},record_as_of:as_of}),source_kind:SourceKind::PublicDataset,as_of,confidence:1.0,relevance,dedup_key:format!("{id}:{}",r.get::<_,i64>(0)?)})
        })?.collect::<Result<Vec<_>,_>>()?;Ok(rows)
    }).map_err(GroundingError::Database)
}

/// Add exact Rust-derived change cards without exposing their values to the
/// model. Each derived placeholder is backed by the two offered source cards.
pub fn with_derived_cards(mut cards: Vec<EvidenceCard>) -> Vec<EvidenceCard> {
    let mut grouped = BTreeMap::<(String, String, String), Vec<(usize, Decimal)>>::new();
    for (index, card) in cards.iter().enumerate() {
        let Some(key) = card.series_key.as_ref() else {
            continue;
        };
        let Some(value) = card_decimal(card) else {
            continue;
        };
        grouped
            .entry((
                key.entity_id.clone(),
                key.metric.clone(),
                period_family_name(&key.period),
            ))
            .or_default()
            .push((index, value));
    }
    let mut derived = Vec::new();
    for series in grouped.values_mut() {
        series.sort_by_key(|(index, _)| {
            cards[*index]
                .series_key
                .as_ref()
                .map_or(0, |key| key.period_ordinal)
        });
        for pair in series.windows(2) {
            let (prior_index, prior) = pair[0];
            let (current_index, current) = pair[1];
            if prior.is_zero() {
                continue;
            }
            let prior_card = &cards[prior_index];
            let current_card = &cards[current_index];
            let Some(prior_key) = prior_card.series_key.as_ref() else {
                continue;
            };
            let Some(current_key) = current_card.series_key.as_ref() else {
                continue;
            };
            if current_key.unit != prior_key.unit
                || current_key.period_ordinal == prior_key.period_ordinal
            {
                continue;
            }
            let change = (current - prior) / prior.abs() * Decimal::ONE_HUNDRED;
            let id = format!("D{}", derived.len() + 1);
            let direction = if change.is_sign_negative() {
                "down"
            } else if change.is_zero() {
                "unchanged"
            } else {
                "up"
            };
            let rendered = format!("{}%", change.round_dp(2).normalize());
            derived.push(EvidenceCard {
                id: id.clone(),
                kind: EvidenceKind::Fact,
                label: format!("{} change", current_key.metric),
                summary: format!(
                    "{} · {} · {} vs {} · change {{{id}}} · direction: {direction} | from {}, {}",
                    current_key.entity_name,
                    current_key.metric,
                    current_key.period,
                    prior_key.period,
                    prior_card.id,
                    current_card.id,
                ),
                values: [(id, rendered)].into(),
                series_key: Some(current_key.clone()),
                citation: None,
                source_kind: SourceKind::Derived,
                as_of: current_card.as_of,
                confidence: prior_card.confidence.min(current_card.confidence),
                used_by: Vec::new(),
            });
        }
    }

    let mut coordinates = BTreeMap::<(String, String), Vec<(usize, String, Decimal)>>::new();
    for (index, card) in cards.iter().enumerate() {
        let (Some(key), Some(value)) = (card.series_key.as_ref(), card_decimal(card)) else {
            continue;
        };
        coordinates
            .entry((key.entity_id.clone(), key.period.clone()))
            .or_default()
            .push((index, normalize_metric_name(&key.metric), value));
    }
    for entries in coordinates.values() {
        let find = |names: &[&str]| {
            entries
                .iter()
                .find(|(_, metric, _)| names.iter().any(|name| metric == name))
        };
        if let (Some((profit_index, _, profit)), Some((eps_index, _, eps))) = (
            find(&["netprofit", "netincome"]),
            find(&["eps", "earningspershare"]),
        ) && !eps.is_zero()
        {
            let profit_card = &cards[*profit_index];
            let eps_card = &cards[*eps_index];
            let key = profit_card
                .series_key
                .as_ref()
                .expect("coordinate has a key");
            push_derived(
                &mut derived,
                "EPS implied shares",
                format!(
                    "{} · EPS × implied shares · {} · implied shares",
                    key.entity_name, key.period
                ),
                format!("{} shares", (*profit / *eps).normalize()),
                key,
                &[profit_card, eps_card],
            );
        }
        if let (Some((tci_index, _, tci)), Some((profit_index, _, profit))) = (
            find(&["totalcomprehensiveincome", "comprehensiveincome", "tci"]),
            find(&["netprofit", "netincome"]),
        ) {
            let tci_card = &cards[*tci_index];
            let profit_card = &cards[*profit_index];
            let key = tci_card.series_key.as_ref().expect("coordinate has a key");
            if let Some((oci_index, _, oci)) = find(&["othercomprehensiveincome", "oci"]) {
                let oci_card = &cards[*oci_index];
                push_derived(
                    &mut derived,
                    "Comprehensive income identity",
                    format!(
                        "{} · total comprehensive income minus net profit minus OCI · {} · identity difference",
                        key.entity_name, key.period
                    ),
                    (*tci - *profit - *oci).normalize().to_string(),
                    key,
                    &[tci_card, profit_card, oci_card],
                );
            } else {
                push_derived(
                    &mut derived,
                    "Implied other comprehensive income",
                    format!(
                        "{} · total comprehensive income minus net profit · {} · implied OCI",
                        key.entity_name, key.period
                    ),
                    (*tci - *profit).normalize().to_string(),
                    key,
                    &[tci_card, profit_card],
                );
            }
        }
    }

    let mut annual_groups = BTreeMap::<(String, String, String), Vec<(usize, Decimal)>>::new();
    for (index, card) in cards.iter().enumerate() {
        let (Some(key), Some(value), Some(year)) = (
            card.series_key.as_ref(),
            card_decimal(card),
            period_year(
                card.series_key
                    .as_ref()
                    .map_or("", |key| key.period.as_str()),
            ),
        ) else {
            continue;
        };
        annual_groups
            .entry((key.entity_id.clone(), key.metric.clone(), year))
            .or_default()
            .push((index, value));
    }
    for observations in annual_groups.values() {
        let annual = observations.iter().find(|(index, _)| {
            cards[*index]
                .series_key
                .as_ref()
                .is_some_and(|key| period_family_name(&key.period) == "FY")
        });
        let Some((annual_index, annual_value)) = annual else {
            continue;
        };
        if annual_value.is_zero() {
            continue;
        }
        for (quarter_index, quarter_value) in observations.iter().filter(|(index, _)| {
            cards[*index]
                .series_key
                .as_ref()
                .is_some_and(|key| period_family_name(&key.period).starts_with('Q'))
        }) {
            let annual_card = &cards[*annual_index];
            let quarter_card = &cards[*quarter_index];
            let key = quarter_card
                .series_key
                .as_ref()
                .expect("coordinate has a key");
            push_derived(
                &mut derived,
                "Quarter share of annual figure",
                format!(
                    "{} · {} · {} vs annual figure · share of annual",
                    key.entity_name, key.metric, key.period
                ),
                format!(
                    "{}%",
                    (*quarter_value / *annual_value * Decimal::ONE_HUNDRED)
                        .round_dp(2)
                        .normalize()
                ),
                key,
                &[quarter_card, annual_card],
            );
        }
    }

    let mut cross_section =
        BTreeMap::<(String, String, Option<String>), Vec<(usize, Decimal)>>::new();
    for (index, card) in cards.iter().enumerate() {
        let (Some(key), Some(value)) = (card.series_key.as_ref(), card_decimal(card)) else {
            continue;
        };
        cross_section
            .entry((key.metric.clone(), key.period.clone(), key.unit.clone()))
            .or_default()
            .push((index, value));
    }
    for observations in cross_section
        .values()
        .filter(|values| (2..=6).contains(&values.len()))
    {
        let total = observations
            .iter()
            .map(|(_, value)| *value)
            .sum::<Decimal>();
        if total.is_zero() {
            continue;
        }
        let sources = observations
            .iter()
            .map(|(index, _)| &cards[*index])
            .collect::<Vec<_>>();
        for (index, value) in observations {
            let card = &cards[*index];
            let key = card.series_key.as_ref().expect("coordinate has a key");
            push_derived(
                &mut derived,
                "Share of offered total",
                format!(
                    "{} · {} · {} · share of the offered peer total",
                    key.entity_name, key.metric, key.period
                ),
                format!(
                    "{}%",
                    (*value / total * Decimal::ONE_HUNDRED)
                        .round_dp(2)
                        .normalize()
                ),
                key,
                &sources,
            );
        }
    }
    cards.extend(derived);
    cards
}

fn push_derived(
    derived: &mut Vec<EvidenceCard>,
    label: &str,
    summary: String,
    value: String,
    key: &SeriesKey,
    sources: &[&EvidenceCard],
) {
    let id = format!("D{}", derived.len() + 1);
    let source_ids = sources
        .iter()
        .map(|card| card.id.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    derived.push(EvidenceCard {
        id: id.clone(),
        kind: EvidenceKind::Fact,
        label: label.into(),
        summary: format!("{summary} {{{id}}} | from {source_ids}"),
        values: [(id, value)].into(),
        series_key: Some(key.clone()),
        citation: None,
        source_kind: SourceKind::Derived,
        as_of: sources
            .iter()
            .map(|card| card.as_of)
            .max()
            .unwrap_or_else(Utc::now),
        confidence: sources
            .iter()
            .map(|card| card.confidence)
            .reduce(f32::min)
            .unwrap_or(1.0),
        used_by: Vec::new(),
    });
}

fn normalize_metric_name(value: &str) -> String {
    value
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn period_year(period: &str) -> Option<String> {
    Regex::new(r"20\d{2}\b")
        .expect("static period year regex is valid")
        .find(period)
        .map(|value| value.as_str().to_owned())
}

fn card_decimal(card: &EvidenceCard) -> Option<Decimal> {
    // mask_summary assigns the amount before any numbers in the period,
    // issuer or label. BTreeMap lexical order would put V10 before V9.
    let value = primary_value(card).or_else(|| {
        (card.source_kind == SourceKind::Derived)
            .then(|| card.values.get(&card.id))
            .flatten()
    })?;
    super::tools::parse_exact_decimal(value).ok()
}

fn period_family_name(period: &str) -> String {
    let period = period.to_ascii_uppercase();
    ["Q1", "Q2", "Q3", "Q4", "H1", "H2"]
        .into_iter()
        .find(|token| period.contains(token))
        .unwrap_or("FY")
        .into()
}

fn comparison_card(cards: &[EvidenceCard], include_delta: bool) -> Option<EvidenceCard> {
    let figure_pattern =
        Regex::new(r"[-+]?\d[\d,.%]*").expect("static comparison figure regex is valid");
    for (index, left) in cards.iter().enumerate() {
        let Some(left_key) = left.series_key.as_ref() else {
            continue;
        };
        let Some(left_value) = primary_value(left) else {
            continue;
        };
        for right in cards.iter().skip(index + 1) {
            let Some(right_key) = right.series_key.as_ref() else {
                continue;
            };
            let Some(right_value) = primary_value(right) else {
                continue;
            };
            let cross_section = left_key.metric == right_key.metric
                && left_key.period == right_key.period
                && left_key.unit == right_key.unit
                && left_key.entity_id != right_key.entity_id;
            let time_comparison = left_key.entity_id == right_key.entity_id
                && left_key.metric == right_key.metric
                && left_key.unit == right_key.unit
                && left_key.period_ordinal != right_key.period_ordinal;
            if !cross_section && !time_comparison {
                continue;
            }
            let call = ToolCall::Compare {
                left: left_value.clone(),
                right: right_value.clone(),
                tolerance: None,
            };
            authorize_tool(AgentRole::Chat, &call).ok()?;
            let comparison = compare_exact(left_value, right_value, None).ok()?;
            let relation = match comparison {
                ExactComparison::Less => "is lower than",
                ExactComparison::Equal => "is equal to",
                ExactComparison::Greater => "is higher than",
            };
            let mut summary = if cross_section {
                format!(
                    "{} {} {} {} {}",
                    left_key.entity_name,
                    left_key.metric,
                    relation,
                    right_key.entity_name,
                    right_key.metric
                )
            } else {
                let (earlier, later, ordering) =
                    if left_key.period_ordinal < right_key.period_ordinal {
                        (left, right, comparison)
                    } else {
                        (
                            right,
                            left,
                            match comparison {
                                ExactComparison::Less => ExactComparison::Greater,
                                ExactComparison::Equal => ExactComparison::Equal,
                                ExactComparison::Greater => ExactComparison::Less,
                            },
                        )
                    };
                let relation = match ordering {
                    ExactComparison::Less => "is lower than",
                    ExactComparison::Equal => "is equal to",
                    ExactComparison::Greater => "is higher than",
                };
                format!(
                    "{} {} earlier observation {} later observation",
                    earlier.series_key.as_ref()?.entity_name,
                    later.series_key.as_ref()?.metric,
                    relation
                )
            };
            summary = figure_pattern
                .replace_all(&summary, "")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            let mut values = BTreeMap::new();
            if include_delta {
                let expression = ArithmeticExpression::Subtract {
                    left: left_value.clone(),
                    right: right_value.clone(),
                };
                let call = ToolCall::Compute {
                    expression: expression.clone(),
                };
                authorize_tool(AgentRole::Chat, &call).ok()?;
                let delta = evaluate(&expression).ok()?;
                let value_index = cards
                    .iter()
                    .flat_map(|card| card.values.keys())
                    .filter_map(|key| key.strip_prefix('V')?.parse::<u32>().ok())
                    .max()
                    .unwrap_or(0)
                    + 1;
                let key = format!("V{value_index}");
                let unit = left_key.unit.as_deref().unwrap_or_default();
                values.insert(
                    key.clone(),
                    if unit.is_empty() {
                        delta
                    } else {
                        format!("{delta} {unit}")
                    },
                );
                summary.push_str(&format!(" and their exact difference is {{{key}}}"));
            }
            return Some(EvidenceCard {
                id: String::new(),
                kind: EvidenceKind::Fact,
                label: format!("Deterministic comparison · {}", left_key.metric),
                summary: format!("{summary} | from {}, {}", left.id, right.id),
                values,
                series_key: None,
                citation: None,
                source_kind: SourceKind::Derived,
                as_of: left.as_of.max(right.as_of),
                confidence: left.confidence.min(right.confidence),
                used_by: Vec::new(),
            });
        }
    }
    None
}

fn query_requests_comparison(query: &str) -> bool {
    if super::resolve_turn::is_comparative(query) {
        return true;
    }
    let normalized = normalize(query);
    [
        "compare",
        "higher",
        "lower",
        "larger",
        "smaller",
        "greater",
        "less than",
        "which is",
        "difference",
        "delta",
        "change",
        "by how much",
    ]
    .iter()
    .any(|needle| normalized.contains(needle))
}

fn query_requests_computation(query: &str) -> bool {
    let normalized = normalize(query);
    ["difference", "delta", "change", "by how much"]
        .iter()
        .any(|needle| normalized.contains(needle))
}

/// Phase two: one constrained call. The model can select card IDs and write
/// qualitative text, but exact values remain outside its prompt.
pub async fn compose_grounded_answer(
    inference: &InferenceManager,
    database: &Database,
    thread_id: Uuid,
    query: &str,
    cards: &[EvidenceCard],
    cancellation: &CancellationToken,
) -> Result<GroundedAnswer, GroundingError> {
    compose_grounded_answer_with_progress(
        inference,
        database,
        thread_id,
        query,
        cards,
        cancellation,
        |_| {},
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn compose_grounded_answer_with_progress<F>(
    inference: &InferenceManager,
    database: &Database,
    thread_id: Uuid,
    query: &str,
    cards: &[EvidenceCard],
    cancellation: &CancellationToken,
    on_progress: F,
) -> Result<GroundedAnswer, GroundingError>
where
    F: FnMut(usize),
{
    if cards.is_empty() {
        return Err(GroundingError::InvalidOutput(
            "grounded composition requires at least one evidence card".into(),
        ));
    }
    let card_line = |card: &EvidenceCard| {
        format!(
            "{} | {} | {}, as of {}",
            card.id,
            card.summary,
            source_kind_label(card.source_kind),
            card.as_of.format("%Y-%m-%d")
        )
    };
    let card_lines = cards
        .iter()
        .filter(|card| card.source_kind != SourceKind::Derived)
        .map(card_line)
        .collect::<Vec<_>>();
    let derived_lines = cards
        .iter()
        .filter(|card| card.source_kind == SourceKind::Derived)
        .map(card_line)
        .collect::<Vec<_>>();
    let state = crate::runtime::thread_state::current(database, thread_id).unwrap_or_default();
    let subject = crate::runtime::thread_state::effective_subject(&state);
    let state_line = format!(
        "{}; metrics {}; periods {}",
        subject
            .entities
            .iter()
            .map(|slot| slot.value.name.as_str())
            .collect::<Vec<_>>()
            .join(", "),
        subject
            .metrics
            .iter()
            .map(|slot| slot.value.as_str())
            .collect::<Vec<_>>()
            .join(", "),
        subject
            .periods
            .iter()
            .map(|slot| slot.value.as_str())
            .collect::<Vec<_>>()
            .join(", "),
    );
    let current_resolution =
        crate::runtime::thread_state::resolution_for_thread(database, thread_id)
            .ok()
            .flatten();
    let resolved = current_resolution
        .as_ref()
        .map_or(query, |turn| turn.standalone.as_str());
    let carried = current_resolution
        .as_ref()
        .map_or_else(Vec::new, |turn| turn.carried.clone());
    let prior_claims = current_resolution
        .as_ref()
        .filter(|turn| turn.frame.intent == crate::contracts::Intent::Compare)
        .and_then(|_| state.turns.last())
        .map_or_else(Vec::new, |turn| turn.claims.clone());
    let (messages, trace) = assemble(
        CallSite::Grounding,
        &prompts::GROUNDING,
        vec![
            Block {
                kind: ContextBlockKind::ThreadState,
                priority: 1,
                items: vec![state_line],
            },
            Block {
                kind: ContextBlockKind::Evidence,
                priority: 2,
                items: card_lines,
            },
            Block {
                kind: ContextBlockKind::DerivedFacts,
                priority: 3,
                items: derived_lines,
            },
            Block {
                kind: ContextBlockKind::PriorClaims,
                priority: 4,
                items: prior_claims,
            },
            Block {
                kind: ContextBlockKind::Question,
                priority: 0,
                items: vec![query.to_owned()],
            },
        ],
        TokenBudget {
            input: inference.input_budget(CallSite::Grounding),
        },
        &EstimatedTokenCounter,
        resolved,
        &carried,
    )?;
    crate::runtime::thread_state::store_context_trace(database, thread_id, &trace)
        .map_err(GroundingError::InvalidOutput)?;
    let completion = inference
        .execute_required_tool_with_progress::<GroundedAnswerToolArguments, _>(
            database,
            None,
            CallSite::Grounding,
            DataClass::Confidential,
            messages,
            TOOL_NAME,
            "Return figure-free claims, each bound to the evidence card IDs that support it.",
            cancellation,
            on_progress,
        )
        .await?;

    let preferred_chart = match completion.output.preferred_chart {
        PreferredChartKind::None => None,
        value => Some(AnswerChartKind::from(value)),
    };
    let claims = completion
        .output
        .claims
        .into_iter()
        .take(8)
        .map(|claim| GroundedClaim {
            text: ComposedText::unverified(claim.text.trim()),
            card_ids: claim
                .cards
                .split(',')
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .take(4)
                .map(str::to_owned)
                .collect(),
            figures: BTreeMap::new(),
        })
        .collect::<Vec<_>>();
    let mut answer = GroundedAnswer {
        claims,
        cards: Vec::new(),
        charts: Vec::new(),
        unsupported: completion
            .output
            .unsupported
            .into_iter()
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
            .take(4)
            .collect(),
        coverage: GroundingCoverage {
            cards_offered: cards.len() as u32,
            ..GroundingCoverage::default()
        },
    };
    if let Some(hint) = preferred_chart {
        let derived = suggest_charts(&answer, cards, Some(hint));
        answer.coverage.chart_hint_overridden =
            derived.first().is_some_and(|chart| chart.kind() != hint);
    }
    Ok(answer)
}

/// Phase three: reject, rather than repair, every model claim that violates the
/// local grounding invariant.
pub fn verify(answer: &GroundedAnswer, offered: &[EvidenceCard]) -> VerificationOutcome {
    let offered_by_id = offered
        .iter()
        .map(|card| (card.id.as_str(), card))
        .collect::<BTreeMap<_, _>>();
    let original_claim_count = answer.claims.len();
    let mut accepted = Vec::new();
    let mut reasons = Vec::new();
    let mut seen = BTreeSet::new();
    let placeholder = Regex::new(r"\{([VD]\d+)\}").expect("static placeholder regex is valid");
    let unresolved_entity =
        Regex::new(r"\[E\d+\]").expect("static entity placeholder regex is valid");

    for claim in &answer.claims {
        let text = claim.text.as_str().trim();
        let reject = if claim.card_ids.is_empty()
            || claim
                .card_ids
                .iter()
                .any(|id| !offered_by_id.contains_key(id.as_str()))
        {
            Some("cited an evidence card that was not offered")
        } else if claim
            .card_ids
            .iter()
            .filter_map(|id| offered_by_id.get(id.as_str()).copied())
            .any(|card| {
                !derived_sources(card)
                    .iter()
                    .all(|id| offered_by_id.contains_key(id.as_str()))
            })
        {
            Some("cited a derived card whose source cards were not offered")
        } else if ComposedText::new(text).is_err() {
            Some("claim text contained a figure")
        } else if text.is_empty() || text.chars().count() > 320 || text.contains(['\r', '\n']) {
            Some("claim must be one non-empty line")
        } else if text.contains('|') {
            Some("claim attempted inline table syntax")
        } else if unresolved_entity.is_match(text) {
            Some("claim contained an unknown entity placeholder")
        } else if !seen.insert(text.as_bytes().to_vec()) {
            Some("duplicate claim")
        } else {
            let available = claim
                .card_ids
                .iter()
                .filter_map(|id| offered_by_id.get(id.as_str()).copied())
                .flat_map(|card| card.values.keys().cloned())
                .collect::<BTreeSet<_>>();
            placeholder
                .captures_iter(text)
                .filter_map(|capture| capture.get(1).map(|value| value.as_str()))
                .any(|key| !available.contains(key))
                .then_some("referenced an unknown value placeholder")
        };
        if let Some(reason) = reject {
            reasons.push(reason.to_owned());
            continue;
        }

        let figures = claim
            .card_ids
            .iter()
            .filter_map(|id| offered_by_id.get(id.as_str()).copied())
            .flat_map(|card| card.values.iter())
            .filter(|(key, _)| text.contains(&format!("{{{key}}}")))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        accepted.push(GroundedClaim {
            text: ComposedText::new(text).expect("the composed-text guard was checked"),
            card_ids: claim.card_ids.clone(),
            figures,
        });
    }

    let mut cited_ids = accepted
        .iter()
        .flat_map(|claim| claim.card_ids.iter().cloned())
        .collect::<BTreeSet<_>>();
    for source_id in cited_ids
        .clone()
        .into_iter()
        .filter_map(|id| offered_by_id.get(id.as_str()).copied())
        .flat_map(derived_sources)
    {
        cited_ids.insert(source_id);
    }
    let cards = offered
        .iter()
        .filter(|card| cited_ids.contains(&card.id))
        .cloned()
        .collect::<Vec<_>>();
    if accepted.is_empty() && answer.unsupported.is_empty() {
        reasons.push("answer contained neither a verified claim nor an unsupported item".into());
    }
    let all_claims_rejected = original_claim_count > 0 && accepted.is_empty();
    let mut verified = answer.clone();
    verified.claims = accepted;
    verified.cards = if all_claims_rejected {
        offered.to_vec()
    } else {
        cards
    };
    verified.charts.clear();
    verified.coverage.cards_offered = offered.len() as u32;
    verified.coverage.cards_cited = cited_ids.len() as u32;
    verified.coverage.claims_accepted = verified.claims.len() as u32;
    verified.coverage.claims_rejected =
        original_claim_count.saturating_sub(verified.claims.len()) as u32;
    verified.coverage.rejection_reasons = reasons;
    VerificationOutcome {
        answer: verified,
        all_claims_rejected,
    }
}

fn derived_sources(card: &EvidenceCard) -> Vec<String> {
    if card.source_kind != SourceKind::Derived
        || !(card.id.starts_with('D') || card.label.starts_with("Deterministic comparison · "))
    {
        return Vec::new();
    }
    card.summary
        .split_once("| from ")
        .map_or_else(Vec::new, |(_, sources)| {
            sources
                .split(',')
                .map(str::trim)
                .filter(|id| !id.is_empty())
                .map(str::to_owned)
                .collect()
        })
}

/// Phase three-b: derive conservative chart specs directly from exact card
/// coordinates. The hint can be observed, but never changes an incompatible
/// deterministic shape.
pub fn conversation_charts(
    answer: &GroundedAnswer,
    cited: &[EvidenceCard],
    query: &str,
) -> Vec<ChartSpec> {
    let explicit_visual = Regex::new(r"(?i)\b(chart|graph|plot|visuali[sz]e|trend)\b")
        .expect("static chart request regex is valid")
        .is_match(query)
        || query.contains("رسم بياني");
    // An evidence-availability reply is a set of source records, not an
    // analytical conclusion. Do not turn arbitrary retrieved metrics into a
    // comparison unless the user actually requested a chart or comparison.
    if answer.claims.is_empty() && !explicit_visual && !query_requests_comparison(query) {
        return Vec::new();
    }
    suggest_charts(answer, cited, None)
}

pub fn suggest_charts(
    _answer: &GroundedAnswer,
    cited: &[EvidenceCard],
    hint: Option<AnswerChartKind>,
) -> Vec<ChartSpec> {
    // Shapes that depend on the relationship between multiple series must be
    // recognized before the per-series time/cross-sectional fallbacks below.
    // Each builder consumes exact card coordinates only.
    if let Some(chart) = composition_chart(cited) {
        return vec![chart];
    }
    if let Some(chart) = ratio_pair_chart(cited) {
        return vec![chart];
    }
    if let Some(chart) = panel_chart(cited) {
        return vec![chart];
    }
    if let Some(chart) = multi_metric_chart(cited) {
        return vec![chart];
    }
    let mut time_groups = BTreeMap::<(String, String, Option<String>), Vec<&EvidenceCard>>::new();
    for card in cited {
        let Some(key) = card.series_key.as_ref() else {
            continue;
        };
        if primary_value(card).is_none() {
            continue;
        }
        time_groups
            .entry((key.entity_id.clone(), key.metric.clone(), key.unit.clone()))
            .or_default()
            .push(card);
    }
    let mut charts = Vec::new();
    for ((_entity_id, metric, unit), mut cards) in time_groups {
        cards.sort_by_key(|card| {
            card.series_key
                .as_ref()
                .map(|key| key.period_ordinal)
                .unwrap_or_default()
        });
        cards.dedup_by_key(|card| {
            card.series_key
                .as_ref()
                .map(|key| key.period_ordinal)
                .unwrap_or_default()
        });
        if !(2..=40).contains(&cards.len()) {
            continue;
        }
        let kind = if cards.len() >= 3 {
            AnswerChartKind::Line
        } else {
            AnswerChartKind::Bar
        };
        let Some(first_key) = cards.first().and_then(|card| card.series_key.as_ref()) else {
            continue;
        };
        let Some(points) = time_series_points(&cards) else {
            // Mixed FY/Q/H labels are totally ordered for sorting, but do not
            // describe one regular series without a fiscal-calendar mapping.
            continue;
        };
        let card_ids = cards.iter().map(|card| card.id.clone()).collect::<Vec<_>>();
        let point_signature = points
            .iter()
            .map(|point| {
                format!(
                    "{}:{}:{}",
                    point.x_ordinal,
                    point.x,
                    point.y.as_deref().unwrap_or("<gap>")
                )
            })
            .collect::<Vec<_>>()
            .join("|");
        let signature = format!(
            "{kind:?}|{}|{metric}|{point_signature}",
            first_key.entity_id
        );
        let source_note = source_note(&cards);
        charts.push(ChartSpec::new(
            Uuid::new_v5(&Uuid::NAMESPACE_OID, signature.as_bytes()).to_string(),
            kind,
            format!("{} · {metric}", first_key.entity_name),
            AxisSpec {
                id: "period".into(),
                label: "Period".into(),
                unit: None,
            },
            vec![AxisSpec {
                id: "value".into(),
                label: metric.clone(),
                unit: unit.clone(),
            }],
            vec![SeriesSpec {
                id: metric.clone(),
                label: metric.clone(),
                points,
                kind_override: None,
                axis: 0,
            }],
            NumberFormat {
                unit,
                decimals: None,
                preserve_exact: true,
            },
            source_note,
            card_ids,
        ));
    }
    if !charts.is_empty() {
        return charts;
    }

    let mut cross_groups = BTreeMap::<(String, String, Option<String>), Vec<&EvidenceCard>>::new();
    for card in cited {
        let Some(key) = card.series_key.as_ref() else {
            continue;
        };
        if primary_value(card).is_some() {
            cross_groups
                .entry((key.metric.clone(), key.period.clone(), key.unit.clone()))
                .or_default()
                .push(card);
        }
    }
    for ((metric, period, unit), mut cards) in cross_groups {
        cards.sort_by(|left, right| {
            left.series_key
                .as_ref()
                .map(|key| key.entity_name.as_str())
                .cmp(
                    &right
                        .series_key
                        .as_ref()
                        .map(|key| key.entity_name.as_str()),
                )
        });
        cards.dedup_by_key(|card| {
            card.series_key
                .as_ref()
                .map(|key| key.entity_id.clone())
                .unwrap_or_default()
        });
        if !(3..=40).contains(&cards.len()) {
            continue;
        }
        let points = cards
            .iter()
            .filter_map(|card| {
                let key = card.series_key.as_ref()?;
                Some(DataPoint {
                    x: key.entity_name.clone(),
                    x_ordinal: 0,
                    y: primary_value(card).cloned(),
                    card_id: Some(card.id.clone()),
                })
            })
            .collect::<Vec<_>>();
        let card_ids = cards.iter().map(|card| card.id.clone()).collect::<Vec<_>>();
        let kind = AnswerChartKind::Bar;
        let point_signature = cards
            .iter()
            .map(|card| {
                let key = card
                    .series_key
                    .as_ref()
                    .expect("series card has coordinates");
                format!(
                    "{}:{}",
                    key.entity_id,
                    primary_value(card).map(String::as_str).unwrap_or_default()
                )
            })
            .collect::<Vec<_>>()
            .join("|");
        let signature = format!("{kind:?}|{metric}|{period}|{point_signature}");
        charts.push(ChartSpec::new(
            Uuid::new_v5(&Uuid::NAMESPACE_OID, signature.as_bytes()).to_string(),
            kind,
            format!("{metric} · {period}"),
            AxisSpec {
                id: "entity".into(),
                label: "Entity".into(),
                unit: None,
            },
            vec![AxisSpec {
                id: "value".into(),
                label: metric.clone(),
                unit: unit.clone(),
            }],
            vec![SeriesSpec {
                id: metric.clone(),
                label: metric,
                points,
                kind_override: None,
                axis: 0,
            }],
            NumberFormat {
                unit,
                decimals: None,
                preserve_exact: true,
            },
            source_note(&cards),
            card_ids,
        ));
    }
    let _ = hint;
    charts
}

fn panel_chart(cited: &[EvidenceCard]) -> Option<ChartSpec> {
    let mut groups = BTreeMap::<(String, Option<String>), Vec<&EvidenceCard>>::new();
    for card in cited {
        let key = card.series_key.as_ref()?;
        if primary_value(card).is_some() {
            groups
                .entry((key.metric.clone(), key.unit.clone()))
                .or_default()
                .push(card);
        }
    }
    for ((metric, unit), cards) in groups {
        let entities = cards
            .iter()
            .filter_map(|card| card.series_key.as_ref())
            .map(|key| (key.entity_id.clone(), key.entity_name.clone()))
            .collect::<BTreeSet<_>>();
        let periods = cards
            .iter()
            .filter_map(|card| card.series_key.as_ref())
            .map(|key| (key.period_ordinal, key.period.clone()))
            .collect::<BTreeSet<_>>();
        if !(2..=8).contains(&entities.len()) || !(2..=40).contains(&periods.len()) {
            continue;
        }
        let coordinates = cards
            .iter()
            .filter_map(|card| {
                let key = card.series_key.as_ref()?;
                Some(((key.entity_id.clone(), key.period_ordinal), *card))
            })
            .collect::<BTreeMap<_, _>>();
        let series = entities
            .iter()
            .map(|(entity_id, entity_name)| SeriesSpec {
                id: entity_id.clone(),
                label: entity_name.clone(),
                points: periods
                    .iter()
                    .map(|(ordinal, period)| {
                        let card = coordinates.get(&(entity_id.clone(), *ordinal));
                        DataPoint {
                            x: period.clone(),
                            x_ordinal: *ordinal,
                            y: card.and_then(|card| primary_value(card).cloned()),
                            card_id: card.map(|card| card.id.clone()),
                        }
                    })
                    .collect(),
                kind_override: None,
                axis: 0,
            })
            .collect::<Vec<_>>();
        let signature = format!(
            "panel|{metric}|{}",
            cards
                .iter()
                .map(|card| format!(
                    "{}={}",
                    card.id,
                    primary_value(card).map(String::as_str).unwrap_or_default()
                ))
                .collect::<Vec<_>>()
                .join("|")
        );
        return Some(ChartSpec::new(
            Uuid::new_v5(&Uuid::NAMESPACE_OID, signature.as_bytes()).to_string(),
            AnswerChartKind::GroupedBar,
            format!("{metric} · entity comparison"),
            AxisSpec {
                id: "period".into(),
                label: "Period".into(),
                unit: None,
            },
            vec![AxisSpec {
                id: "value".into(),
                label: metric,
                unit: unit.clone(),
            }],
            series,
            NumberFormat {
                unit,
                decimals: None,
                preserve_exact: true,
            },
            source_note(&cards),
            cards.iter().map(|card| card.id.clone()).collect(),
        ));
    }
    None
}

fn multi_metric_chart(cited: &[EvidenceCard]) -> Option<ChartSpec> {
    let mut groups =
        BTreeMap::<(String, String, String, Option<String>), Vec<&EvidenceCard>>::new();
    for card in cited {
        let key = card.series_key.as_ref()?;
        if primary_value(card).is_some() {
            groups
                .entry((
                    key.entity_id.clone(),
                    key.entity_name.clone(),
                    key.period.clone(),
                    key.unit.clone(),
                ))
                .or_default()
                .push(card);
        }
    }
    for ((_entity_id, entity_name, period, unit), mut cards) in groups {
        cards.sort_by_key(|card| card.series_key.as_ref().map(|key| key.metric.clone()));
        cards.dedup_by_key(|card| card.series_key.as_ref().map(|key| key.metric.clone()));
        if !(3..=8).contains(&cards.len()) {
            continue;
        }
        let points = cards
            .iter()
            .enumerate()
            .filter_map(|(index, card)| {
                let key = card.series_key.as_ref()?;
                Some(DataPoint {
                    x: key.metric.clone(),
                    x_ordinal: index as i64,
                    y: primary_value(card).cloned(),
                    card_id: Some(card.id.clone()),
                })
            })
            .collect();
        let signature = format!(
            "multi|{entity_name}|{period}|{}",
            cards
                .iter()
                .map(|card| card.id.as_str())
                .collect::<Vec<_>>()
                .join("|")
        );
        return Some(ChartSpec::new(
            Uuid::new_v5(&Uuid::NAMESPACE_OID, signature.as_bytes()).to_string(),
            AnswerChartKind::Bar,
            format!("{entity_name} · {period}"),
            AxisSpec {
                id: "metric".into(),
                label: "Metric".into(),
                unit: None,
            },
            vec![AxisSpec {
                id: "value".into(),
                label: "Value".into(),
                unit: unit.clone(),
            }],
            vec![SeriesSpec {
                id: "value".into(),
                label: "Value".into(),
                points,
                kind_override: None,
                axis: 0,
            }],
            NumberFormat {
                unit,
                decimals: None,
                preserve_exact: true,
            },
            source_note(&cards),
            cards.iter().map(|card| card.id.clone()).collect(),
        ));
    }
    None
}

fn composition_chart(cited: &[EvidenceCard]) -> Option<ChartSpec> {
    let mut groups =
        BTreeMap::<(String, String, String, Option<String>), Vec<&EvidenceCard>>::new();
    for card in cited {
        let key = card.series_key.as_ref()?;
        if primary_value(card).is_some() {
            groups
                .entry((
                    key.entity_id.clone(),
                    key.entity_name.clone(),
                    key.period.clone(),
                    key.unit.clone(),
                ))
                .or_default()
                .push(card);
        }
    }
    for ((_entity_id, entity_name, period, unit), cards) in groups {
        let components = cards
            .iter()
            .copied()
            .filter(|card| {
                card.series_key
                    .as_ref()
                    .is_some_and(|key| key.metric.starts_with("segment:"))
            })
            .collect::<Vec<_>>();
        if !(2..=8).contains(&components.len()) {
            continue;
        }
        let points = components
            .iter()
            .enumerate()
            .filter_map(|(index, card)| {
                let key = card.series_key.as_ref()?;
                let label = key
                    .metric
                    .split(':')
                    .nth(1)
                    .unwrap_or(&key.metric)
                    .to_owned();
                Some(DataPoint {
                    x: label,
                    x_ordinal: index as i64,
                    y: primary_value(card).cloned(),
                    card_id: Some(card.id.clone()),
                })
            })
            .collect();
        let signature = format!(
            "composition|{entity_name}|{period}|{}",
            components
                .iter()
                .map(|card| card.id.as_str())
                .collect::<Vec<_>>()
                .join("|")
        );
        return Some(ChartSpec::new(
            Uuid::new_v5(&Uuid::NAMESPACE_OID, signature.as_bytes()).to_string(),
            AnswerChartKind::Donut,
            format!("{entity_name} · composition · {period}"),
            AxisSpec {
                id: "component".into(),
                label: "Component".into(),
                unit: None,
            },
            vec![AxisSpec {
                id: "value".into(),
                label: "Value".into(),
                unit: unit.clone(),
            }],
            vec![SeriesSpec {
                id: "composition".into(),
                label: "Composition".into(),
                points,
                kind_override: None,
                axis: 0,
            }],
            NumberFormat {
                unit,
                decimals: None,
                preserve_exact: true,
            },
            source_note(&components),
            components.iter().map(|card| card.id.clone()).collect(),
        ));
    }
    None
}

fn ratio_pair_chart(cited: &[EvidenceCard]) -> Option<ChartSpec> {
    let mut by_entity = BTreeMap::<(String, String), BTreeMap<String, Vec<&EvidenceCard>>>::new();
    for card in cited {
        let key = card.series_key.as_ref()?;
        if primary_value(card).is_some() {
            by_entity
                .entry((key.entity_id.clone(), key.entity_name.clone()))
                .or_default()
                .entry(key.metric.clone())
                .or_default()
                .push(card);
        }
    }
    for ((_entity_id, entity_name), metrics) in by_entity {
        let eligible = metrics
            .into_iter()
            .filter(|(_, cards)| cards.len() >= 3)
            .collect::<Vec<_>>();
        for pair in eligible.windows(2) {
            let [(left_metric, left_cards), (right_metric, right_cards)] = pair else {
                continue;
            };
            let left_unit = left_cards.first()?.series_key.as_ref()?.unit.clone();
            let right_unit = right_cards.first()?.series_key.as_ref()?.unit.clone();
            if left_unit == right_unit {
                continue;
            }
            let series = [
                (left_metric, left_cards, left_unit.clone()),
                (right_metric, right_cards, right_unit.clone()),
            ]
            .into_iter()
            .enumerate()
            .map(|(axis, (metric, cards, _))| {
                let mut points = cards
                    .iter()
                    .filter_map(|card| {
                        let key = card.series_key.as_ref()?;
                        Some(DataPoint {
                            x: key.period.clone(),
                            x_ordinal: key.period_ordinal,
                            y: primary_value(card).cloned(),
                            card_id: Some(card.id.clone()),
                        })
                    })
                    .collect::<Vec<_>>();
                points.sort_by_key(|point| point.x_ordinal);
                SeriesSpec {
                    id: metric.clone(),
                    label: metric.clone(),
                    points,
                    kind_override: Some(if axis == 0 {
                        AnswerChartKind::Bar
                    } else {
                        AnswerChartKind::Line
                    }),
                    axis,
                }
            })
            .collect::<Vec<_>>();
            let cards = left_cards
                .iter()
                .chain(right_cards)
                .copied()
                .collect::<Vec<_>>();
            let signature = format!("ratio-pair|{entity_name}|{left_metric}|{right_metric}");
            return Some(ChartSpec::new(
                Uuid::new_v5(&Uuid::NAMESPACE_OID, signature.as_bytes()).to_string(),
                AnswerChartKind::Combo,
                format!("{entity_name} · {left_metric} and {right_metric}"),
                AxisSpec {
                    id: "period".into(),
                    label: "Period".into(),
                    unit: None,
                },
                vec![
                    AxisSpec {
                        id: left_metric.clone(),
                        label: left_metric.clone(),
                        unit: left_unit,
                    },
                    AxisSpec {
                        id: right_metric.clone(),
                        label: right_metric.clone(),
                        unit: right_unit,
                    },
                ],
                series,
                NumberFormat {
                    unit: None,
                    decimals: None,
                    preserve_exact: true,
                },
                source_note(&cards),
                cards.iter().map(|card| card.id.clone()).collect(),
            ));
        }
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum PeriodFamily {
    FiscalYear,
    Half,
    Quarter,
}

fn time_series_points(cards: &[&EvidenceCard]) -> Option<Vec<DataPoint>> {
    let families = cards
        .iter()
        .filter_map(|card| card.series_key.as_ref())
        .map(|key| period_family(&key.period))
        .collect::<Option<BTreeSet<_>>>()?;
    if families.len() != 1 {
        return None;
    }
    let family = *families.first()?;
    let by_ordinal = cards
        .iter()
        .filter_map(|card| {
            card.series_key
                .as_ref()
                .map(|key| (key.period_ordinal, *card))
        })
        .collect::<BTreeMap<_, _>>();
    let first = *by_ordinal.keys().next()?;
    let last = *by_ordinal.keys().next_back()?;
    expected_period_ordinals(first, last, family)
        .into_iter()
        .map(|ordinal| {
            if let Some(card) = by_ordinal.get(&ordinal) {
                let key = card.series_key.as_ref()?;
                Some(DataPoint {
                    x: key.period.clone(),
                    x_ordinal: ordinal,
                    y: primary_value(card).cloned(),
                    card_id: Some(card.id.clone()),
                })
            } else {
                Some(DataPoint {
                    x: missing_period_label(ordinal, family),
                    x_ordinal: ordinal,
                    y: None,
                    card_id: None,
                })
            }
        })
        .collect()
}

fn period_family(period: &str) -> Option<PeriodFamily> {
    let normalized = period
        .trim()
        .to_ascii_uppercase()
        .replace(['-', '_', '/'], " ");
    let tokens = normalized.split_whitespace().collect::<Vec<_>>();
    if tokens
        .iter()
        .any(|token| matches!(*token, "Q1" | "Q2" | "Q3" | "Q4"))
    {
        Some(PeriodFamily::Quarter)
    } else if tokens.iter().any(|token| matches!(*token, "H1" | "H2")) {
        Some(PeriodFamily::Half)
    } else if canonical_period_ordinal(period).is_some() {
        Some(PeriodFamily::FiscalYear)
    } else {
        None
    }
}

fn expected_period_ordinals(first: i64, last: i64, family: PeriodFamily) -> Vec<i64> {
    let first_year = first.div_euclid(16);
    let last_year = last.div_euclid(16);
    let ranks: &[i64] = match family {
        PeriodFamily::FiscalYear => &[15],
        PeriodFamily::Half => &[6, 12],
        PeriodFamily::Quarter => &[3, 6, 9, 12],
    };
    (first_year..=last_year)
        .flat_map(|year| ranks.iter().map(move |rank| year.saturating_mul(16) + rank))
        .filter(|ordinal| *ordinal >= first && *ordinal <= last)
        .collect()
}

fn missing_period_label(ordinal: i64, family: PeriodFamily) -> String {
    let year = ordinal.div_euclid(16);
    let rank = ordinal.rem_euclid(16);
    match family {
        PeriodFamily::FiscalYear => format!("FY{year}"),
        PeriodFamily::Half => format!("H{} FY{year}", if rank == 6 { 1 } else { 2 }),
        PeriodFamily::Quarter => format!("Q{} FY{year}", rank / 3),
    }
}

/// Connect a newly resolved chart to the latest persisted chart over the same
/// entity/metric shape. Identity is intentionally derived from Rust-owned
/// titles and series IDs; model prose never participates in the chain.
pub fn link_superseded_charts(charts: &mut [ChartSpec], prior: &[ChartSpec]) {
    for chart in charts {
        let identity = chart_identity(chart);
        let supersedes = prior
            .iter()
            .rev()
            .find(|candidate| chart_identity(candidate) == identity && candidate.id() != chart.id())
            .map(|candidate| candidate.id().to_owned());
        chart.set_supersedes(supersedes);
    }
}

fn chart_identity(chart: &ChartSpec) -> String {
    let mut series = chart
        .series()
        .iter()
        .map(|series| series.id.as_str())
        .collect::<Vec<_>>();
    series.sort_unstable();
    format!("{}|{}", chart.title(), series.join("|"))
}

/// Phase four: substitute exact SQLite strings and append self-describing
/// citation markers. There is deliberately no number formatting here.
pub fn render_answer(
    answer: &GroundedAnswer,
    offered: &[EvidenceCard],
) -> Result<(String, Vec<EvidenceCard>), GroundingError> {
    if answer.claims.is_empty() {
        let detail = if answer.unsupported.is_empty() {
            "I found source records for this request. The reported data is available for inspection."
                .to_owned()
        } else {
            format!(
                "The available local evidence does not support: {}",
                answer.unsupported.join("; ")
            )
        };
        return Ok((detail, offered.to_vec()));
    }

    let cards_by_id = offered
        .iter()
        .map(|card| (card.id.as_str(), card))
        .collect::<BTreeMap<_, _>>();
    let placeholder = Regex::new(r"\{([VD]\d+)\}").expect("static placeholder regex is valid");
    let mut cited_ids = BTreeSet::new();
    let mut rendered = Vec::new();
    for claim in &answer.claims {
        let values = claim
            .card_ids
            .iter()
            .filter_map(|id| cards_by_id.get(id.as_str()).copied())
            .flat_map(|card| card.values.iter())
            .map(|(key, value)| (key.as_str(), value.as_str()))
            .collect::<BTreeMap<_, _>>();
        let text = placeholder
            .replace_all(claim.text.as_str(), |capture: &regex::Captures<'_>| {
                values
                    .get(capture.get(1).expect("capture exists").as_str())
                    .copied()
                    .unwrap_or_else(|| capture.get(0).expect("capture exists").as_str())
                    .to_owned()
            })
            .to_string();
        for id in &claim.card_ids {
            cited_ids.insert(id.clone());
            if let Some(card) = cards_by_id.get(id.as_str()) {
                cited_ids.extend(derived_sources(card));
            }
        }
        rendered.push(format!("{text} [{}]", claim.card_ids.join(", ")));
    }
    let cited = offered
        .iter()
        .filter(|card| cited_ids.contains(&card.id))
        .cloned()
        .collect();
    Ok((rendered.join("\n\n"), cited))
}

/// Compose a small evidence-bound answer without inference. The sample
/// workspace uses this path so its complete guided loop remains available on a
/// fresh, offline installation with no account and no configured model.
pub fn compose_deterministic_answer(cards: &[EvidenceCard]) -> GroundedAnswer {
    let mut claims = Vec::new();
    // Keep the company, period and unit alongside each amount. The summaries
    // for facts and edges are templates built in Rust, already masked by
    // mask_summary. Never promote a free-form document excerpt to a claim.
    let comparison = cards.iter().find(|card| {
        card.source_kind == SourceKind::Derived
            && card.label.starts_with("Deterministic comparison · ")
    });
    let inputs = comparison.map(derived_sources).unwrap_or_default();
    let rows = cards.iter().filter(|card| {
        card.source_kind != SourceKind::Derived
            && (card.kind == EvidenceKind::Edge || card.series_key.is_some())
            && (inputs.is_empty() || inputs.contains(&card.id))
    });
    for card in rows.take(4).chain(comparison) {
        let line = if card.source_kind == SourceKind::Derived {
            card.summary
                .split_once(" | from ")
                .map_or(card.summary.as_str(), |(line, _)| line)
        } else {
            &card.summary
        };
        if line.is_empty() || line.chars().count() > 320 || line.contains(['|', '\r', '\n']) {
            continue;
        }
        let Ok(text) = ComposedText::new(line) else {
            continue;
        };
        let mut card_ids = vec![card.id.clone()];
        card_ids.extend(derived_sources(card));
        claims.push(GroundedClaim {
            text,
            card_ids,
            figures: BTreeMap::new(),
        });
    }
    if claims.is_empty() && !cards.is_empty() {
        claims.push(GroundedClaim {
            text: ComposedText::unverified(
                "Open the cited records to review the available evidence.",
            ),
            card_ids: cards.iter().take(4).map(|card| card.id.clone()).collect(),
            figures: BTreeMap::new(),
        });
    }
    GroundedAnswer {
        claims,
        cards: Vec::new(),
        charts: Vec::new(),
        unsupported: Vec::new(),
        coverage: GroundingCoverage {
            cards_offered: cards.len() as u32,
            ..GroundingCoverage::default()
        },
    }
}

pub fn deterministic_no_evidence_reply() -> &'static str {
    "The available records don’t answer this question. Try a different company or period, or attach a filing."
}

fn collect_fact_cards(
    database: &Database,
    query: &str,
) -> Result<Vec<PendingCard>, GroundingError> {
    let resolved_entities = resolve_entity(database, query)?
        .into_iter()
        .map(|entity| entity.id)
        .collect::<BTreeSet<_>>();
    let resolved_entities_json = serde_json::to_string(&resolved_entities)?;
    let rows = database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT fact.company_id, entity.canonical_name, fact.metric, fact.period,
                    fact.value, fact.unit, fact.source_document_id, fact.source_page,
                    fact.source_bbox, fact.fetched_at,
                    COALESCE(fact.backend_record_id, document.backend_record_id, document.id)
             FROM workspace_facts fact
             JOIN entities entity ON entity.id = fact.company_id
             JOIN documents document ON document.id = fact.source_document_id
             WHERE entity.in_portfolio = 1
               AND (?1 = '[]' OR fact.company_id IN (
                   SELECT CAST(value AS TEXT) FROM json_each(?1)
               ))
             ORDER BY fact.fetched_at DESC, fact.id DESC
             LIMIT 1600",
        )?;
        statement
            .query_map([resolved_entities_json], |row| {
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
                    row.get::<_, Option<String>>(10)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()
    })?;
    let mut cards = Vec::new();
    for (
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
    ) in rows
    {
        let relevance = relevance_score(
            query,
            [entity_name.as_str(), metric.as_str(), period.as_str()],
        ) + i32::from(resolved_entities.contains(&entity_id)) * 8;
        if relevance == 0 {
            continue;
        }
        let exact_value = unit
            .as_deref()
            .filter(|unit| !unit.trim().is_empty())
            .map_or_else(|| value.clone(), |unit| format!("{value} {unit}"));
        let citation = Some(Citation {
            document_id: document_id.clone(),
            backend_record_id: backend_record_id
                .clone()
                .unwrap_or_else(|| document_id.clone()),
            page,
            bbox: parse_bbox(&bbox),
            record_as_of: timestamp(fetched_at),
        });
        let as_of = timestamp(fetched_at);
        cards.push(PendingCard {
            kind: EvidenceKind::Fact,
            label: format!("{entity_name} · {metric} · {period}"),
            raw_summary: format!("{entity_name} · {metric} · {period} · {{VALUE}}"),
            exact_value: Some(exact_value),
            series_key: canonical_period_ordinal(&period).map(|period_ordinal| SeriesKey {
                entity_id: entity_id.clone(),
                entity_name: entity_name.clone(),
                metric: metric.clone(),
                period: period.clone(),
                period_ordinal,
                unit: unit.clone(),
            }),
            citation,
            source_kind: SourceKind::LocalDocument,
            as_of,
            confidence: (0.72 + relevance as f32 * 0.03).min(0.99),
            relevance,
            dedup_key: format!("{document_id}|{page}|{entity_id}|{metric}|{period}"),
        });
    }
    Ok(cards)
}

fn collect_public_cards(
    database: &Database,
    query: &str,
) -> Result<Vec<PendingCard>, GroundingError> {
    let rows = database.with_connection(|connection| {
        let attached = connection
            .prepare("PRAGMA database_list")?
            .query_map([], |row| row.get::<_, String>(1))?
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .any(|name| name == "reference");
        if !attached {
            return Ok(Vec::new());
        }
        let mut statement = connection.prepare(
            "SELECT claim.entity_id, entity.canonical_name, claim.model_id, claim.period,
                    claim.value, claim.unit, claim.source_document_id, claim.source_page,
                    claim.source_bbox, claim.fetched_at, claim.source_id,
                    claim.backend_record_id, claim.record_as_of, claim.extra_json
             FROM reference.fact_claims claim
             JOIN reference.entities entity ON entity.id = claim.entity_id
             WHERE claim.active = 1
             ORDER BY claim.record_as_of DESC, claim.id DESC
             LIMIT 2400",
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
                    row.get::<_, String>(11)?,
                    row.get::<_, i64>(12)?,
                    row.get::<_, String>(13)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()
    })?;
    let mut cards = Vec::new();
    for (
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
        source_id,
        backend_record_id,
        record_as_of,
        extra_json,
    ) in rows
    {
        let extra: serde_json::Value = serde_json::from_str(&extra_json).unwrap_or_default();
        let aliases = extra
            .get("aliases")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default();
        let relevance = relevance_score(
            query,
            [
                entity_name.as_str(),
                entity_id.as_str(),
                metric.as_str(),
                period.as_str(),
                source_id.as_str(),
                aliases,
            ],
        );
        if relevance == 0 {
            continue;
        }
        let exact_value = unit
            .as_deref()
            .filter(|unit| !unit.trim().is_empty())
            .map_or_else(|| value.clone(), |unit| format!("{value} {unit}"));
        let attribution = extra
            .get("attribution")
            .and_then(serde_json::Value::as_str)
            .unwrap_or(&source_id);
        cards.push(PendingCard {
            kind: EvidenceKind::PublicObservation,
            label: format!("{entity_name} · {metric} · {period} · {attribution}"),
            raw_summary: format!("{entity_name} · {metric} · {period} · {{VALUE}}"),
            exact_value: Some(exact_value),
            series_key: canonical_period_ordinal(&period).map(|period_ordinal| SeriesKey {
                entity_id: entity_id.clone(),
                entity_name: entity_name.clone(),
                metric: metric.clone(),
                period: period.clone(),
                period_ordinal,
                unit: unit.clone(),
            }),
            citation: Some(Citation {
                document_id: document_id.clone(),
                backend_record_id,
                page,
                bbox: parse_bbox(&bbox),
                record_as_of: timestamp(record_as_of),
            }),
            source_kind: SourceKind::PublicDataset,
            as_of: timestamp(record_as_of.max(fetched_at)),
            confidence: (0.78 + relevance as f32 * 0.025).min(0.99),
            relevance,
            dedup_key: format!("{document_id}|{entity_id}|{metric}|{period}"),
        });
    }
    Ok(cards)
}

fn collect_chunk_cards(
    database: &Database,
    thread_id: Uuid,
    query: &str,
    limit: usize,
) -> Result<Vec<PendingCard>, GroundingError> {
    if query.trim().is_empty() {
        return Ok(Vec::new());
    }
    let scoped_documents = database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT document_id FROM thread_documents WHERE thread_id = ?1 ORDER BY document_id",
        )?;
        statement
            .query_map([thread_id.to_string()], |row| row.get::<_, String>(0))?
            .collect::<Result<BTreeSet<_>, _>>()
    })?;
    let query_embedding = DeterministicLocalEmbedder.embed(query).map_err(|error| {
        GroundingError::InvalidOutput(format!("query embedding failed: {error}"))
    })?;
    let mut hits = hybrid_search(database, query, &query_embedding, limit.saturating_mul(4))?;
    hits.retain(|hit| {
        if scoped_documents.is_empty() {
            hit.lexical_rank.is_some()
        } else {
            scoped_documents.contains(&hit.document_id)
        }
    });
    hits.truncate(limit);
    let mut cards = Vec::new();
    for hit in hits {
        let metadata = database.with_connection(|connection| {
            connection.query_row(
                "SELECT COALESCE(backend_record_id, id),
                        COALESCE(fetched_at, indexed_at, 0)
                 FROM documents WHERE id = ?1",
                [&hit.document_id],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)),
            )
        })?;
        let page = hit.page.unwrap_or(0);
        let bbox = hit
            .bbox
            .as_deref()
            .map(parse_bbox)
            .unwrap_or_else(zero_bbox);
        let label = format!(
            "{} · page {}",
            hit.document_id,
            hit.page
                .map_or_else(|| "unknown".into(), |page| page.to_string())
        );
        cards.push(PendingCard {
            kind: EvidenceKind::Chunk,
            label: label.clone(),
            raw_summary: hit.text.chars().take(900).collect(),
            exact_value: None,
            series_key: None,
            citation: Some(Citation {
                document_id: hit.document_id.clone(),
                backend_record_id: metadata.0,
                page,
                bbox,
                record_as_of: timestamp(metadata.1),
            }),
            source_kind: SourceKind::LocalDocument,
            as_of: timestamp(metadata.1),
            confidence: (0.68 + hit.fused_score as f32 * 4.0).min(0.95),
            relevance: hit
                .lexical_rank
                .map_or(1, |rank| 12_i32.saturating_sub(rank as i32)),
            dedup_key: format!("{}|{}|chunk", hit.document_id, page),
        });
    }
    Ok(cards)
}

fn collect_edge_cards(
    database: &Database,
    query: &str,
    pair: Option<&[String; 2]>,
) -> Result<Vec<PendingCard>, GroundingError> {
    let rows = database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT source.canonical_name, edge.kind, target.canonical_name, edge.period,
                    edge.value, edge.unit, edge.source_document_id, edge.source_page,
                    edge.source_bbox, edge.citation_record_id, edge.citation_as_of, edge.confidence
             FROM edges_cited edge
             JOIN entities source ON source.id = edge.src
             JOIN entities target ON target.id = edge.dst
             JOIN documents document ON document.id = edge.source_document_id
             WHERE (source.in_portfolio = 1 OR target.in_portfolio = 1)
               AND document.stale = 0 AND edge.extraction_method != 'model_extracted'
               AND (?1 IS NULL OR (source.canonical_name=?1 AND target.canonical_name=?2)
                               OR (source.canonical_name=?2 AND target.canonical_name=?1))
             ORDER BY edge.fetched_at DESC, edge.id DESC LIMIT 240",
        )?;
        statement
            .query_map(
                [pair.map(|p| p[0].as_str()), pair.map(|p| p[1].as_str())],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, Option<String>>(3)?,
                        row.get::<_, Option<String>>(4)?,
                        row.get::<_, Option<String>>(5)?,
                        row.get::<_, String>(6)?,
                        row.get::<_, u32>(7)?,
                        row.get::<_, String>(8)?,
                        row.get::<_, String>(9)?,
                        row.get::<_, i64>(10)?,
                        row.get::<_, f32>(11)?,
                    ))
                },
            )?
            .collect::<Result<Vec<_>, _>>()
    })?;
    let mut cards = Vec::new();
    for (
        source,
        kind,
        target,
        period,
        value,
        unit,
        document,
        page,
        bbox,
        record,
        fetched,
        confidence,
    ) in rows
    {
        let relevance = relevance_score(query, [source.as_str(), kind.as_str(), target.as_str()])
            + i32::from(pair.is_some());
        if relevance == 0 {
            continue;
        }
        let exact_value = value.map(|value| {
            unit.as_deref()
                .filter(|unit| !unit.trim().is_empty())
                .map_or_else(|| value.clone(), |unit| format!("{value} {unit}"))
        });
        cards.push(PendingCard {
            kind: EvidenceKind::Edge,
            label: format!("{source} · {kind} · {target}"),
            raw_summary: format!(
                "{source} · {kind} · {target} · {}{}",
                period.as_deref().unwrap_or("period unavailable"),
                exact_value.as_ref().map_or("", |_| " · {VALUE}")
            ),
            exact_value,
            series_key: None,
            citation: Some(Citation {
                document_id: document.clone(),
                backend_record_id: record.clone(),
                page,
                bbox: parse_bbox(&bbox),
                record_as_of: timestamp(fetched),
            }),
            source_kind: SourceKind::LocalDocument,
            as_of: timestamp(fetched),
            confidence,
            relevance,
            dedup_key: format!(
                "{document}|{page}|{record}|{source}|{kind}|{target}|{}",
                period.unwrap_or_default()
            ),
        });
    }
    Ok(cards)
}

fn collect_finding_cards(
    database: &Database,
    thread_id: Uuid,
    query: &str,
) -> Result<Vec<PendingCard>, GroundingError> {
    let payloads = database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT finding.payload
             FROM findings finding
             JOIN runs run ON run.id = finding.run_id
             WHERE run.thread_id = ?1
               AND run.id = (
                 SELECT id FROM runs WHERE thread_id = ?1
                 ORDER BY created_at DESC, id DESC LIMIT 1
               )
             ORDER BY finding.fingerprint LIMIT 80",
        )?;
        statement
            .query_map([thread_id.to_string()], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()
    })?;
    let mut cards = Vec::new();
    for payload in payloads {
        let finding: crate::contracts::Finding = serde_json::from_str(&payload)?;
        let relevance = relevance_score(
            query,
            std::iter::once(finding.headline.as_str())
                .chain(std::iter::once(finding.detector.as_str()))
                .chain(finding.entities.iter().map(String::as_str)),
        );
        if relevance == 0 {
            continue;
        }
        cards.push(PendingCard {
            kind: EvidenceKind::Finding,
            label: finding.headline.clone(),
            raw_summary: finding.headline.clone(),
            exact_value: None,
            series_key: None,
            citation: Some(finding.evidence.first.citation.clone()),
            source_kind: SourceKind::Derived,
            as_of: finding.evidence.as_of,
            confidence: finding.weakest_link_confidence,
            relevance,
            dedup_key: format!("finding|{}", finding.fingerprint),
        });
    }
    Ok(cards)
}

fn mask_summary(
    raw: &str,
    exact_value: Option<&str>,
    value_index: &mut u32,
) -> (String, BTreeMap<String, String>) {
    const VALUE_SENTINEL: &str = "\u{e000}";
    let mut summary = raw.to_owned();
    let mut values = BTreeMap::new();
    let primary_key = exact_value.map(|value| {
        let key = format!("V{}", *value_index);
        *value_index = value_index.saturating_add(1);
        values.insert(key.clone(), value.to_owned());
        summary = summary.replacen("{VALUE}", VALUE_SENTINEL, 1);
        key
    });
    let numeric = Regex::new(r"[-+]?\d[\d,.%]*").expect("static numeric regex is valid");
    let mut masked = String::with_capacity(summary.len());
    let mut cursor = 0;
    for matched in numeric.find_iter(&summary) {
        masked.push_str(&summary[cursor..matched.start()]);
        let key = format!("V{}", *value_index);
        *value_index = value_index.saturating_add(1);
        values.insert(key.clone(), matched.as_str().to_owned());
        masked.push('{');
        masked.push_str(&key);
        masked.push('}');
        cursor = matched.end();
    }
    masked.push_str(&summary[cursor..]);
    if let Some(key) = primary_key {
        masked = masked.replace(VALUE_SENTINEL, &format!("{{{key}}}"));
    }
    (masked, values)
}

fn primary_value(card: &EvidenceCard) -> Option<&String> {
    card.values
        .iter()
        .filter_map(|(key, value)| {
            key.strip_prefix('V')
                .and_then(|index| index.parse::<u32>().ok())
                .map(|index| (index, value))
        })
        .min_by_key(|(index, _)| *index)
        .map(|(_, value)| value)
}

fn source_note(cards: &[&EvidenceCard]) -> String {
    let as_of = cards
        .iter()
        .map(|card| card.as_of)
        .max()
        .unwrap_or(DateTime::<Utc>::UNIX_EPOCH);
    format!(
        "{} sources · as of {}",
        cards.len(),
        as_of.format("%d %b %Y")
    )
}

fn source_kind_label(kind: SourceKind) -> &'static str {
    match kind {
        SourceKind::LocalDocument => "local document",
        SourceKind::Derived => "deterministic finding",
        SourceKind::PublicDataset => "public dataset",
    }
}

fn relevance_score<'a>(query: &str, values: impl IntoIterator<Item = &'a str>) -> i32 {
    let query = normalize(query);
    let query_terms = query
        .split_whitespace()
        .filter(|term| term.len() > 1)
        .collect::<BTreeSet<_>>();
    values
        .into_iter()
        .map(normalize)
        .map(|value| {
            let exact = (!value.is_empty() && query.contains(&value)) as i32 * 8;
            let overlap = value
                .split_whitespace()
                .filter(|term| query_terms.contains(term))
                .count() as i32;
            exact + overlap
        })
        .sum()
}

fn normalize(value: &str) -> String {
    value
        .to_lowercase()
        .chars()
        .map(|character| {
            if character.is_alphanumeric() {
                character
            } else {
                ' '
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn query_requests_relationships(query: &str) -> bool {
    if super::resolve_turn::asks_about_relationship(query) {
        return true;
    }
    let normalized = normalize(query);
    [
        "relationship",
        "related party",
        "ownership",
        "owner",
        "subsidiary",
        "director",
        "counterparty",
        "beneficial",
    ]
    .iter()
    .any(|term| normalized.contains(term))
}

fn parse_bbox(value: &str) -> BBox {
    serde_json::from_str(value).unwrap_or_else(|_| zero_bbox())
}

fn zero_bbox() -> BBox {
    BBox {
        x1: 0.0,
        y1: 0.0,
        x2: 0.0,
        y2: 0.0,
    }
}

fn timestamp(value: i64) -> DateTime<Utc> {
    Utc.timestamp_opt(value, 0)
        .single()
        .unwrap_or(DateTime::<Utc>::UNIX_EPOCH)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(id: &str, value_key: &str, value: &str) -> EvidenceCard {
        EvidenceCard {
            id: id.into(),
            kind: EvidenceKind::Fact,
            label: "ACME · revenue · FY2024".into(),
            summary: format!("ACME · revenue · FY{{V9}} · {{{value_key}}}"),
            values: BTreeMap::from([
                (value_key.into(), value.into()),
                ("V9".into(), "2024".into()),
            ]),
            series_key: Some(SeriesKey {
                entity_id: "acme".into(),
                entity_name: "ACME".into(),
                metric: "revenue".into(),
                period: "FY2024".into(),
                period_ordinal: canonical_period_ordinal("FY2024").unwrap(),
                unit: Some("SAR".into()),
            }),
            citation: None,
            source_kind: SourceKind::LocalDocument,
            as_of: DateTime::<Utc>::UNIX_EPOCH,
            confidence: 1.0,
            used_by: Vec::new(),
        }
    }

    fn answer(text: &str, ids: &[&str]) -> GroundedAnswer {
        GroundedAnswer {
            claims: vec![GroundedClaim {
                text: ComposedText::unverified(text),
                card_ids: ids.iter().map(|id| (*id).into()).collect(),
                figures: BTreeMap::new(),
            }],
            cards: Vec::new(),
            charts: Vec::new(),
            unsupported: Vec::new(),
            coverage: GroundingCoverage::default(),
        }
    }

    #[test]
    fn resolved_multilingual_entity_is_filtered_before_the_global_fact_limit() {
        let database = Database::open_in_memory().unwrap();
        database
            .with_connection(|connection| {
                connection.execute_batch(
                    r#"
                    INSERT INTO entities (id, kind, canonical_name, aliases, in_portfolio)
                    VALUES
                        ('baan', 'company', 'BAAN Holding Group Co.',
                         '["BAAN Holding Group Co.","شركة مجموعة بان القابضة"]', 1),
                        ('noise', 'company', 'Noise Company', '[]', 1);

                    INSERT INTO documents (id, source, content_hash)
                    VALUES
                        ('baan-document', 'local', 'baan-hash'),
                        ('noise-document', 'local', 'noise-hash');

                    INSERT INTO facts (
                        backend_record_id, company_id, metric, period, value, unit,
                        source_document_id, source_page, source_bbox, fetched_at,
                        adapter_id, adapter_version
                    ) VALUES (
                        'baan-record', 'baan', 'revenue', 'FY2024', '4183000', 'SAR',
                        'baan-document', 1, '[0,0,1,1]', 1, 'test', '1'
                    );

                    WITH RECURSIVE counter(value) AS (
                        VALUES(1)
                        UNION ALL
                        SELECT value + 1 FROM counter WHERE value < 1601
                    )
                    INSERT INTO facts (
                        backend_record_id, company_id, metric, period, value, unit,
                        source_document_id, source_page, source_bbox, fetched_at,
                        adapter_id, adapter_version
                    )
                    SELECT
                        'noise-record-' || value, 'noise', 'noise-' || value, 'FY2024',
                        CAST(value AS TEXT), 'SAR', 'noise-document', 1, '[0,0,1,1]',
                        value + 1, 'test', '1'
                    FROM counter;
                    "#,
                )?;
                Ok(())
            })
            .unwrap();

        let cards = collect_fact_cards(
            &database,
            "what can you tell me about شركة مجموعة بان القابضة",
        )
        .unwrap();

        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].series_key.as_ref().unwrap().entity_id, "baan");
        assert!(cards[0].raw_summary.contains("revenue"));
    }

    #[test]
    fn collect_cards_masks_all_figures() {
        let mut index = 1;
        let (summary, values) = mask_summary(
            "ACME · revenue · FY2024 · {VALUE}",
            Some("4,183,000 SAR"),
            &mut index,
        );
        assert_eq!(summary, "ACME · revenue · FY{V2} · {V1}");
        assert!(
            !Regex::new(r"\d")
                .unwrap()
                .is_match(&summary.replace("V1", "V").replace("V2", "V"))
        );
        assert_eq!(values["V1"], "4,183,000 SAR");
        assert_eq!(values["V2"], "2024");
    }
    #[test]
    fn selected_publication_retrieval_is_exact_and_masks_numbers_with_citations() {
        let db = Database::open_reference_in_memory().unwrap();
        db.with_connection(|c|{
            for hash in ["selected-fixture","other-fixture"] {c.execute("INSERT INTO opendata_snapshots(sha256,connector_id,url,content_type,byte_len,payload,retrieved_at,origin) VALUES(?1,'saudi_documents','user-import://test','application/pdf',1,x'25',1,'user_import')",[hash])?;}
            Ok(())
        }).unwrap();
        let selected = crate::library::ingest::persist(
            &db,
            &crate::library::ingest::LibraryDocument {
                logical_id: "selected",
                doc_type: "government_report",
                issuer: "GASTAT",
                period: None,
                language: "en",
                url: "user-import://test",
                canonical_url: None,
                version_date: Some("2025-01-01"),
            },
            "selected-fixture",
            &[(34, "TEST ONLY: selected value 1.2300".into())],
        )
        .unwrap();
        crate::library::ingest::persist(
            &db,
            &crate::library::ingest::LibraryDocument {
                logical_id: "other",
                doc_type: "government_report",
                issuer: "GASTAT",
                period: None,
                language: "en",
                url: "user-import://test",
                canonical_url: None,
                version_date: Some("2025-01-01"),
            },
            "other-fixture",
            &[(8, "TEST ONLY: other value 999.0000".into())],
        )
        .unwrap();
        let cards = collect_cards(
            &db,
            Uuid::new_v4(),
            &format!("[document:{selected}] Compare values"),
            false,
            12,
        )
        .unwrap();
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].citation.as_ref().unwrap().document_id, selected);
        assert_eq!(cards[0].citation.as_ref().unwrap().page, 34);
        assert!(!cards[0].summary.contains("1.2300"));
        assert!(cards[0].values.values().any(|value| value == "1.2300"));
    }

    #[test]
    fn verify_rejects_hallucinated_card_id() {
        let outcome = verify(
            &answer("Revenue was material.", &["E2"]),
            &[card("E1", "V1", "4,183,000 SAR")],
        );
        assert!(outcome.answer.claims.is_empty());
        assert_eq!(outcome.answer.coverage.claims_rejected, 1);
    }

    #[test]
    fn verify_rejects_claim_containing_a_figure() {
        let outcome = verify(
            &answer("Revenue was 10 higher.", &["E1"]),
            &[card("E1", "V1", "4,183,000 SAR")],
        );
        assert!(outcome.answer.claims.is_empty());
        assert!(
            outcome
                .answer
                .coverage
                .rejection_reasons
                .iter()
                .any(|reason| reason == "claim text contained a figure")
        );
    }

    #[test]
    fn verify_rejects_unknown_value_placeholder_and_pipe_syntax() {
        let offered = [card("E1", "V1", "4,183,000 SAR")];
        assert!(
            verify(&answer("Revenue was {V8}.", &["E1"]), &offered)
                .answer
                .claims
                .is_empty()
        );
        assert!(
            verify(&answer("Revenue | was material.", &["E1"]), &offered)
                .answer
                .claims
                .is_empty()
        );
    }

    #[test]
    fn render_substitutes_exact_figures() {
        let offered = [card("E1", "V1", "4,183,000 SAR")];
        let verified = verify(&answer("Revenue was {V1}.", &["E1"]), &offered);
        let (text, cited) = render_answer(&verified.answer, &offered).unwrap();
        assert_eq!(text, "Revenue was 4,183,000 SAR. [E1]");
        assert_eq!(cited, offered);
    }

    #[test]
    fn derived_change_requires_and_returns_its_source_cards() {
        let mut first = card("E1", "V1", "100 SAR");
        first.series_key.as_mut().unwrap().period = "FY2023".into();
        first.series_key.as_mut().unwrap().period_ordinal =
            canonical_period_ordinal("FY2023").unwrap();
        let second = card("E2", "V2", "125 SAR");
        let offered = with_derived_cards(vec![first, second]);
        let verified = verify(&answer("Revenue rose by {D1}.", &["D1"]), &offered);
        assert_eq!(verified.answer.coverage.claims_accepted, 1);
        let (text, cited) = render_answer(&verified.answer, &offered).unwrap();
        assert!(text.contains("25%"));
        assert_eq!(
            cited
                .iter()
                .map(|card| card.id.as_str())
                .collect::<Vec<_>>(),
            vec!["E1", "E2", "D1"]
        );
    }

    #[test]
    fn derives_financial_identities_and_bounded_cross_section_shares() {
        let mut net_profit = card("E1", "V1", "100 SAR");
        net_profit.series_key.as_mut().unwrap().metric = "net_profit".into();
        net_profit.series_key.as_mut().unwrap().period = "FY2025".into();
        net_profit.series_key.as_mut().unwrap().period_ordinal =
            canonical_period_ordinal("FY2025").unwrap();
        assert_eq!(period_year("FY2025").as_deref(), Some("2025"));

        let mut eps = card("E2", "V2", "2 SAR");
        eps.series_key.as_mut().unwrap().metric = "EPS".into();
        eps.series_key.as_mut().unwrap().period = "FY2025".into();
        eps.series_key.as_mut().unwrap().period_ordinal =
            canonical_period_ordinal("FY2025").unwrap();

        let mut comprehensive = card("E3", "V3", "115 SAR");
        comprehensive.series_key.as_mut().unwrap().metric = "total_comprehensive_income".into();
        comprehensive.series_key.as_mut().unwrap().period = "FY2025".into();
        comprehensive.series_key.as_mut().unwrap().period_ordinal =
            canonical_period_ordinal("FY2025").unwrap();

        let mut oci = card("E4", "V4", "15 SAR");
        oci.series_key.as_mut().unwrap().metric = "other_comprehensive_income".into();
        oci.series_key.as_mut().unwrap().period = "FY2025".into();
        oci.series_key.as_mut().unwrap().period_ordinal =
            canonical_period_ordinal("FY2025").unwrap();

        let mut quarter = card("E5", "V5", "20 SAR");
        quarter.series_key.as_mut().unwrap().metric = "net_profit".into();
        quarter.series_key.as_mut().unwrap().period = "Q2 2025".into();
        quarter.series_key.as_mut().unwrap().period_ordinal =
            canonical_period_ordinal("Q2 2025").unwrap();
        assert_eq!(period_year("Q2 2025").as_deref(), Some("2025"));
        assert_eq!(period_family_name("Q2 2025"), "Q2");
        assert_eq!(card_decimal(&quarter), Some(Decimal::from(20)));

        let mut acme_revenue = card("E6", "V6", "75 SAR");
        acme_revenue.series_key.as_mut().unwrap().period = "FY2024".into();
        let mut beta_revenue = card("E7", "V7", "25 SAR");
        let beta_key = beta_revenue.series_key.as_mut().unwrap();
        beta_key.entity_id = "beta".into();
        beta_key.entity_name = "BETA".into();
        beta_key.period = "FY2024".into();

        let offered = with_derived_cards(vec![
            net_profit,
            eps,
            comprehensive,
            oci,
            quarter,
            acme_revenue,
            beta_revenue,
        ]);
        let derived = offered
            .iter()
            .filter(|card| card.source_kind == SourceKind::Derived)
            .collect::<Vec<_>>();

        for expected in [
            "EPS implied shares",
            "Comprehensive income identity",
            "Quarter share of annual figure",
            "Share of offered total",
        ] {
            assert!(
                derived.iter().any(|card| card.label == expected),
                "missing derived card: {expected}; generated: {:?}",
                derived.iter().map(|card| &card.label).collect::<Vec<_>>()
            );
        }
        assert!(derived.iter().all(|card| card.summary.contains("| from E")));
        assert!(
            derived
                .iter()
                .find(|card| card.label == "EPS implied shares")
                .is_some_and(|card| card.values.values().any(|value| value == "50 shares"))
        );
        assert!(
            derived
                .iter()
                .find(|card| card.label == "Comprehensive income identity")
                .is_some_and(|card| card.values.values().any(|value| value == "0"))
        );
        assert!(
            derived
                .iter()
                .find(|card| {
                    card.label == "Quarter share of annual figure"
                        && card
                            .series_key
                            .as_ref()
                            .is_some_and(|key| key.period == "Q2 2025")
                })
                .is_some_and(|card| card.values.values().any(|value| value == "20%"))
        );
    }

    #[test]
    fn amount_precedes_year_even_when_placeholder_order_crosses_ten() {
        let mut item = card("E1", "V1", "unused");
        let mut next = 9;
        (item.summary, item.values) = mask_summary(
            "North Works · Revenue · FY2024 · {VALUE}",
            Some("(1,230.50) SAR"),
            &mut next,
        );
        assert_eq!(item.values["V10"], "2024");
        assert_eq!(card_decimal(&item), Some(Decimal::new(-123050, 2)));
    }

    #[test]
    fn named_pair_uses_a_common_period_and_keeps_direction_and_sources() {
        let make = |name: &str, period: &str, value: &str, unit: &str| {
            let mut series = card("unused", "V1", value).series_key.unwrap();
            series.entity_id = name.into();
            series.entity_name = name.into();
            series.period = period.into();
            series.period_ordinal = canonical_period_ordinal(period).unwrap();
            series.unit = Some(unit.into());
            PendingCard {
                kind: EvidenceKind::Fact,
                label: name.into(),
                raw_summary: format!("{name} · revenue · {period} · {{VALUE}}"),
                exact_value: Some(format!("{value} {unit}")),
                series_key: Some(series),
                citation: None,
                source_kind: SourceKind::LocalDocument,
                as_of: DateTime::<Utc>::UNIX_EPOCH,
                confidence: 1.0,
                relevance: 1,
                dedup_key: String::new(),
            }
        };
        let names = ["North Works".into(), "South Glass".into()];
        let query = "Compare South Glass with North Works";
        let mut rows = vec![
            make("North Works", "FY2025", "600", "SAR"),
            make("North Works", "FY2024", "500", "SAR"),
            make("South Glass", "FY2025", "700", "USD"),
        ];
        assert!(!promote_pair(&mut rows, &names, query));
        rows.push(make("South Glass", "FY2024", "450", "SAR"));
        for request in [
            "Compare South Glass and North Works revenue in FY2025",
            "Compare South Glass and North Works total assets",
        ] {
            assert!(!promote_pair(&mut rows, &names, request));
        }
        assert!(promote_pair(&mut rows, &names, query));
        assert_eq!(rows[0].exact_value.as_deref(), Some("450 SAR"));
        assert_eq!(rows[1].exact_value.as_deref(), Some("500 SAR"));
        rows.push(make("South Glass", "FY2024", "470", "SAR"));
        assert!(!promote_pair(&mut rows, &names, query));
    }

    #[test]
    fn relationship_cards_are_bound_to_the_pair_in_either_direction() {
        let db = Database::open_in_memory().unwrap();
        db.with_connection(|conn| {
            conn.execute_batch(
                "INSERT INTO entities(id,kind,canonical_name,aliases,in_portfolio) VALUES
                ('a','company','North Works','[]',1),
                ('b','company','South Glass','[]',1),
                ('c','company','West Paper','[]',1);
             INSERT INTO documents(id,source,content_hash) VALUES('note','local','abc');
             INSERT INTO edges(src,dst,kind,confidence,extraction_method,backend_record_id,
                 source_document_id,source_page,source_bbox,fetched_at) VALUES
                ('b','a','supplier',1,'deterministic','wanted','note',1,'{}',1),
                ('a','c','supplier',1,'deterministic','elsewhere','note',1,'{}',2),
                ('a','b','supplier',1,'model_extracted','pending','note',1,'{}',3);",
            )
        })
        .unwrap();
        let cards = collect_cards(
            &db,
            Uuid::new_v4(),
            "Show the relationship between North Works and South Glass.",
            false,
            12,
        )
        .unwrap();
        assert_eq!(cards.len(), 1);
        assert_eq!(
            cards[0].citation.as_ref().unwrap().backend_record_id,
            "wanted"
        );
        let answer = verify(&compose_deterministic_answer(&cards), &cards).answer;
        let (text, _) = render_answer(&answer, &cards).unwrap();
        assert!(text.contains("South Glass · supplier · North Works"));
        assert!(!text.contains("West Paper"));
        assert!(
            collect_cards(
                &db,
                Uuid::new_v4(),
                "Show the relationship between West Paper and South Glass.",
                false,
                12
            )
            .unwrap()
            .is_empty()
        );
    }

    #[test]
    fn deterministic_sample_answer_is_verified_and_uses_exact_card_values() {
        let offered = [card("E1", "V1", "4,183,000 SAR")];
        let candidate = compose_deterministic_answer(&offered);
        let verified = verify(&candidate, &offered);
        assert_eq!(verified.answer.coverage.claims_accepted, 1);
        assert_eq!(verified.answer.coverage.claims_rejected, 0);
        let (text, cited) = render_answer(&verified.answer, &offered).unwrap();
        assert!(text.contains("4,183,000 SAR"));
        assert!(text.contains("[E1]"));
        assert_eq!(cited, offered);
    }

    #[test]
    fn all_claims_rejected_yields_deterministic_fallback() {
        let offered = [card("E1", "V1", "4,183,000 SAR")];
        let verified = verify(&answer("Revenue was 10 higher.", &["E1"]), &offered);
        let (first, _) = render_answer(&verified.answer, &offered).unwrap();
        let (second, _) = render_answer(&verified.answer, &offered).unwrap();
        assert_eq!(first, second);
        assert!(first.contains("reported data is available for inspection"));
        assert!(!first.contains("Evidence found:"));
        assert!(!first.contains(&offered[0].label));
    }

    #[test]
    fn evidence_availability_does_not_automatically_chart_unverified_records() {
        let mut first = card("E1", "V1", "10 SAR");
        first.series_key.as_mut().unwrap().period = "FY2023".into();
        first.series_key.as_mut().unwrap().period_ordinal =
            canonical_period_ordinal("FY2023").unwrap();
        let second = card("E2", "V3", "20 SAR");
        let mut empty = answer("", &[]);
        empty.claims.clear();
        assert!(
            conversation_charts(
                &empty,
                &[first.clone(), second.clone()],
                "What evidence is available for Alpha?"
            )
            .is_empty()
        );
        assert!(
            !conversation_charts(&empty, &[first, second], "Chart Alpha's revenue trend")
                .is_empty()
        );
    }

    #[test]
    fn two_points_are_bars_and_three_points_are_lines() {
        let mut first = card("E1", "V1", "10 SAR");
        first.series_key.as_mut().unwrap().period = "FY2022".into();
        first.series_key.as_mut().unwrap().period_ordinal =
            canonical_period_ordinal("FY2022").unwrap();
        let mut second = card("E2", "V3", "20 SAR");
        second.series_key.as_mut().unwrap().period = "FY2023".into();
        second.series_key.as_mut().unwrap().period_ordinal =
            canonical_period_ordinal("FY2023").unwrap();
        let third = card("E3", "V5", "30 SAR");
        let empty = GroundedAnswer {
            claims: Vec::new(),
            cards: Vec::new(),
            charts: Vec::new(),
            unsupported: Vec::new(),
            coverage: GroundingCoverage::default(),
        };
        assert_eq!(
            suggest_charts(&empty, &[first.clone(), second.clone()], None)[0].kind(),
            AnswerChartKind::Bar
        );
        assert_eq!(
            suggest_charts(&empty, &[first, second, third], None)[0].kind(),
            AnswerChartKind::Line
        );
    }

    #[test]
    fn missing_fiscal_period_is_an_explicit_null_gap() {
        let mut fy21 = card("E1", "V1", "10 SAR");
        fy21.series_key.as_mut().unwrap().period = "FY2021".into();
        fy21.series_key.as_mut().unwrap().period_ordinal =
            canonical_period_ordinal("FY2021").unwrap();
        let mut fy23 = card("E2", "V2", "20 SAR");
        fy23.series_key.as_mut().unwrap().period = "FY2023".into();
        fy23.series_key.as_mut().unwrap().period_ordinal =
            canonical_period_ordinal("FY2023").unwrap();
        let fy24 = card("E3", "V3", "30 SAR");
        let charts = suggest_charts(&answer("", &[]), &[fy21, fy23, fy24], None);
        assert_eq!(charts[0].kind(), AnswerChartKind::Line);
        assert_eq!(charts[0].series()[0].points.len(), 4);
        let gap = &charts[0].series()[0].points[1];
        assert_eq!(gap.x, "FY2022");
        assert_eq!(gap.y, None);
        assert_eq!(gap.card_id, None);
    }

    #[test]
    fn panel_shape_is_one_grouped_bar_chart() {
        let mut alpha23 = card("E1", "V1", "10 SAR");
        alpha23.series_key.as_mut().unwrap().period = "FY2023".into();
        alpha23.series_key.as_mut().unwrap().period_ordinal =
            canonical_period_ordinal("FY2023").unwrap();
        let alpha24 = card("E2", "V2", "20 SAR");
        let mut beta23 = alpha23.clone();
        beta23.id = "E3".into();
        beta23.series_key.as_mut().unwrap().entity_id = "beta".into();
        beta23.series_key.as_mut().unwrap().entity_name = "Beta".into();
        let mut beta24 = alpha24.clone();
        beta24.id = "E4".into();
        beta24.series_key.as_mut().unwrap().entity_id = "beta".into();
        beta24.series_key.as_mut().unwrap().entity_name = "Beta".into();
        let charts = suggest_charts(&answer("", &[]), &[alpha23, alpha24, beta23, beta24], None);
        assert_eq!(charts.len(), 1);
        assert_eq!(charts[0].kind(), AnswerChartKind::GroupedBar);
        assert_eq!(charts[0].series().len(), 2);
    }

    #[test]
    fn segment_composition_is_a_donut() {
        let mut retail = card("E1", "V1", "60 SAR");
        retail.series_key.as_mut().unwrap().metric = "segment:Retail:revenue".into();
        let mut wholesale = card("E2", "V2", "40 SAR");
        wholesale.series_key.as_mut().unwrap().metric = "segment:Wholesale:revenue".into();
        let charts = suggest_charts(&answer("", &[]), &[retail, wholesale], None);
        assert_eq!(charts[0].kind(), AnswerChartKind::Donut);
        assert_eq!(charts[0].series()[0].points.len(), 2);
    }

    #[test]
    fn mixed_unit_ratio_pair_uses_a_dual_axis_combo() {
        let mut cards = Vec::new();
        for (index, period) in ["FY2022", "FY2023", "FY2024"].into_iter().enumerate() {
            let mut amount = card(
                &format!("E{}", index + 1),
                &format!("V{}", index + 1),
                "100 SAR",
            );
            amount.series_key.as_mut().unwrap().period = period.into();
            amount.series_key.as_mut().unwrap().period_ordinal =
                canonical_period_ordinal(period).unwrap();
            cards.push(amount);
            let mut margin = card(
                &format!("E{}", index + 4),
                &format!("V{}", index + 4),
                "20%",
            );
            margin.series_key.as_mut().unwrap().metric = "margin".into();
            margin.series_key.as_mut().unwrap().unit = Some("%".into());
            margin.series_key.as_mut().unwrap().period = period.into();
            margin.series_key.as_mut().unwrap().period_ordinal =
                canonical_period_ordinal(period).unwrap();
            cards.push(margin);
        }
        let charts = suggest_charts(&answer("", &[]), &cards, None);
        assert_eq!(charts[0].kind(), AnswerChartKind::Combo);
        assert_eq!(charts[0].series().len(), 2);
    }

    #[test]
    fn comparative_questions_receive_a_rust_computed_qualitative_card() {
        let mut alpha = card("E1", "V1", "125 SAR");
        alpha.series_key.as_mut().unwrap().entity_name = "Alpha 2".into();
        let mut beta = card("E2", "V2", "100 SAR");
        beta.series_key.as_mut().unwrap().entity_id = "beta".into();
        beta.series_key.as_mut().unwrap().entity_name = "Beta".into();
        let comparison = comparison_card(&[alpha, beta], true).unwrap();
        assert_eq!(comparison.source_kind, SourceKind::Derived);
        assert!(comparison.summary.contains("is higher than"));
        assert!(comparison.summary.contains("exact difference is {V10}"));
        assert_eq!(comparison.values["V10"], "25 SAR");
        let (line, sources) = comparison.summary.split_once(" | from ").unwrap();
        ComposedText::new(line).unwrap();
        assert_eq!(sources, "E1, E2");
    }

    #[test]
    fn a_repeated_entity_metric_shape_links_to_the_prior_chart() {
        let mut first = card("E1", "V1", "10 SAR");
        first.series_key.as_mut().unwrap().period = "FY2023".into();
        first.series_key.as_mut().unwrap().period_ordinal =
            canonical_period_ordinal("FY2023").unwrap();
        let second = card("E2", "V3", "20 SAR");
        let empty = GroundedAnswer {
            claims: Vec::new(),
            cards: Vec::new(),
            charts: Vec::new(),
            unsupported: Vec::new(),
            coverage: GroundingCoverage::default(),
        };
        let prior = suggest_charts(&empty, &[first.clone(), second], None);
        let mut changed = card("E3", "V3", "21 SAR");
        changed.series_key.as_mut().unwrap().period = "FY2024".into();
        changed.series_key.as_mut().unwrap().period_ordinal =
            canonical_period_ordinal("FY2024").unwrap();
        let mut current = suggest_charts(&empty, &[first, changed], None);
        link_superseded_charts(&mut current, &prior);
        assert_eq!(current[0].supersedes(), Some(prior[0].id()));
    }
}
