//! Deterministic, local-first company ideas for the zero-file start screen.
//!
//! The network never participates in selection. Connector refreshers may populate
//! `trend_signals`, but history, scoring, dismissals, and ranking remain local.
use std::collections::{BTreeMap, BTreeSet};

use chrono::{TimeZone, Utc};
use rusqlite::{OptionalExtension, params};
use rust_decimal::{Decimal, prelude::ToPrimitive};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{
    contracts::{
        FollowUp, FollowUpAction, FollowUpCategory, FollowUpCost, FollowUpReadiness, Surface,
        WorkspaceId,
    },
    index::database::Database,
};

const DAY: i64 = 86_400;
const FRESH_DAYS: i64 = 14;
const HIDDEN_DAYS: i64 = 30;
const SAMPLE_COMPANIES: [(&str, &str, &str); 3] = [
    ("sample-al-noor", "Al Noor Materials", "Materials"),
    (
        "sample-gulf-logistics",
        "Gulf Horizon Logistics",
        "Transportation",
    ),
    ("sample-najd-retail", "Najd Retail Group", "Consumer"),
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartTone {
    Calm,
    Attention,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum ReasonPart {
    Text { text: String },
    Entity { id: String, name: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusLine {
    pub text: Vec<ReasonPart>,
    pub tone: StartTone,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartNotice {
    pub text: String,
    pub action: FollowUpAction,
    pub dismiss_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResumeItem {
    pub thread_id: Uuid,
    pub title: String,
    pub open_items: String,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IdeaMix {
    Mixed,
    TrendsOnly,
    WorkOnly,
    Sample,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IdeaBadge {
    YourWork,
    YourTopics,
    Trending,
    NewFiling,
    Disclosures,
    Flag,
    NewToYou,
    Sample,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IdeaEntity {
    pub id: String,
    pub name: String,
    pub name_ar: Option<String>,
    pub sector: Option<String>,
    pub symbol: Option<String>,
    pub sample: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignalExplanation {
    pub family: String,
    pub text: String,
    pub source: String,
    pub as_of: i64,
    pub private: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct IdeaScore {
    pub trend: String,
    pub data: String,
    pub relation: String,
    pub personal: String,
    pub topic_match: String,
    pub total: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompanyIdea {
    pub id: String,
    pub entity: IdeaEntity,
    pub reason: Vec<ReasonPart>,
    pub badge: IdeaBadge,
    pub primary: FollowUp,
    pub more: Vec<FollowUp>,
    pub why: Vec<SignalExplanation>,
    pub score: IdeaScore,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum IdeaTile {
    Idea { idea: CompanyIdea },
    AddCompanies { action: FollowUp },
    PasteFigures { action: FollowUp },
    CreateReport { action: FollowUp },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceStamp {
    pub source: String,
    pub as_of: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IdeaSet {
    pub ideas: Vec<IdeaTile>,
    pub page: u32,
    pub has_more: bool,
    pub mix: IdeaMix,
    pub computed_at: i64,
    pub sources_as_of: Vec<SourceStamp>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartAvailability {
    pub entity_count: i64,
    pub fact_count: i64,
    pub document_count: i64,
    pub offline: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SampleState {
    pub active: bool,
    pub available: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartModel {
    pub status_line: StatusLine,
    pub notice: Option<StartNotice>,
    pub resume: Option<ResumeItem>,
    pub ideas: IdeaSet,
    pub more_ways: Vec<FollowUp>,
    pub availability: StartAvailability,
    pub sample: SampleState,
    pub composer_placeholder: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HiddenIdeaCompany {
    pub entity_id: String,
    pub name: String,
    pub dismissed_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IdeaSettings {
    pub enabled: bool,
    pub use_history: bool,
    pub use_trends: bool,
    pub refresh_on_launch: bool,
    pub hidden_companies: Vec<HiddenIdeaCompany>,
}

#[derive(Debug, Clone)]
struct Candidate {
    entity: IdeaEntity,
    signal: String,
    source: String,
    as_of: i64,
    badge: IdeaBadge,
    trend: Decimal,
    data: Decimal,
    personal: Decimal,
    score: Decimal,
    has_articles: bool,
    relation: Decimal,
    relation_hint: Option<RelationHint>,
    topic_match: Decimal,
    topic_hint: Option<String>,
    signal_kind: SignalKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum RelationKind {
    Peer,
    RelatedParty,
    SameGroup,
    CoOccurrence,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SignalKind {
    LocalFact,
    Finding,
    Disclosures,
    NewsVolume,
    Pageviews,
    OtherTrend,
    Sample,
}

#[derive(Debug, Clone)]
struct RelationHint {
    anchor_id: String,
    anchor_name: String,
    kind: RelationKind,
}

pub fn start_model(database: &Database, offline: bool, page: u32) -> Result<StartModel, String> {
    start_model_scoped(database, offline, page, None)
}

pub fn start_model_scoped(
    database: &Database,
    offline: bool,
    page: u32,
    entity_id: Option<&str>,
) -> Result<StartModel, String> {
    start_model_scoped_at(database, offline, page, entity_id, Utc::now().timestamp())
}

pub fn start_model_scoped_at(
    database: &Database,
    offline: bool,
    page: u32,
    entity_id: Option<&str>,
    visit_started_at: i64,
) -> Result<StartModel, String> {
    let page = page.min(2);
    let last_visit_at = previous_start_visit(database, visit_started_at)?;
    let epoch = database
        .with_connection(|connection| {
            connection.query_row("SELECT value FROM data_epoch WHERE id=1", [], |row| {
                row.get::<_, i64>(0)
            })
        })
        .map_err(|error| error.to_string())?;
    let key = format!(
        "v5:{offline}:{page}:{}:{}:{last_visit_at}",
        entity_id.unwrap_or("all"),
        Utc::now().date_naive()
    );
    if let Some(cached) = database
        .with_connection(|connection| {
            connection
                .query_row(
                    "SELECT payload FROM start_model_cache WHERE cache_key=?1 AND data_epoch=?2",
                    params![key, epoch],
                    |row| row.get::<_, String>(0),
                )
                .optional()
        })
        .map_err(|error| error.to_string())?
    {
        return serde_json::from_str(&cached).map_err(|error| error.to_string());
    }

    let model = compute(
        database,
        offline,
        page,
        entity_id,
        last_visit_at,
        visit_started_at,
    )?;
    let payload = serde_json::to_string(&model).map_err(|error| error.to_string())?;
    database
        .with_connection(|connection| {
            connection.execute(
                "INSERT INTO start_model_cache(cache_key,data_epoch,payload,computed_at)
                 VALUES(?1,?2,?3,?4)
                 ON CONFLICT(cache_key) DO UPDATE SET
                   data_epoch=excluded.data_epoch,payload=excluded.payload,computed_at=excluded.computed_at",
                params![key, epoch, payload, Utc::now().timestamp()],
            )?;
            Ok(())
        })
        .map_err(|error| error.to_string())?;
    Ok(model)
}

fn compute(
    database: &Database,
    offline: bool,
    page: u32,
    entity_id: Option<&str>,
    last_visit_at: i64,
    visit_started_at: i64,
) -> Result<StartModel, String> {
    let now = Utc::now().timestamp();
    let sample_active = database.active_workspace() == WorkspaceId::Sample;
    let enabled = preference(database, "enabled")?.as_deref() != Some("false");
    let use_trends = preference(database, "use_trends")?.as_deref() != Some("false");
    let availability = availability(database, offline)?;
    let first_run = !sample_active && availability.entity_count == 0 && entity_id.is_none();
    let resume = resume_item(database, now)?;
    let mut candidates = candidates(database, now)?;
    if sample_active {
        for candidate in &mut candidates {
            candidate.entity.sample = true;
            candidate.badge = IdeaBadge::Sample;
            candidate.source = "Bundled sample".into();
            candidate.signal =
                "Fictional annual reports and planted integrity issues are ready offline.".into();
        }
    } else if first_run && offline {
        // The first-run offline state is deliberately useful without suggesting
        // that cached market attention is current.
        candidates.clear();
    }
    if let Some(entity_id) = entity_id {
        scope_candidates(database, entity_id, &mut candidates)?;
    }
    let linked_disclosures = candidates
        .iter()
        .filter(|candidate| {
            candidate.as_of > last_visit_at
                && is_work_linked(candidate)
                && candidate.signal_kind == SignalKind::Disclosures
        })
        .count();
    let linked_flags = candidates
        .iter()
        .filter(|candidate| {
            candidate.as_of > last_visit_at
                && is_work_linked(candidate)
                && candidate.signal_kind == SignalKind::Finding
        })
        .count();
    let portfolio_ids = portfolio_entity_ids(database)?;
    let portfolio_flags = candidates
        .iter()
        .filter(|candidate| {
            candidate.as_of > last_visit_at
                && candidate.signal_kind == SignalKind::Finding
                && portfolio_ids.contains(&candidate.entity.id)
        })
        .count();
    candidates.sort_by(|left, right| {
        right
            .score
            .cmp(&left.score)
            .then_with(|| left.entity.name.cmp(&right.entity.name))
    });
    let selection_limit = if first_run && !offline { 4 } else { 6 };
    let (selected, has_more) = select_page(candidates, page, selection_limit);
    let has_trend = selected
        .iter()
        .any(|candidate| candidate.trend > Decimal::ZERO);
    let has_work = selected.iter().any(is_work_linked);
    let mix = if sample_active {
        IdeaMix::Sample
    } else {
        match (has_trend, has_work) {
            (true, true) => IdeaMix::Mixed,
            (true, false) => IdeaMix::TrendsOnly,
            (false, true) => IdeaMix::WorkOnly,
            _ => IdeaMix::Sample,
        }
    };
    let mut stamps = BTreeMap::<String, i64>::new();
    let mut ideas = selected
        .into_iter()
        .map(|candidate| {
            stamps
                .entry(candidate.source.clone())
                .and_modify(|value| *value = (*value).max(candidate.as_of))
                .or_insert(candidate.as_of);
            IdeaTile::Idea {
                idea: company_idea(candidate, page),
            }
        })
        .collect::<Vec<_>>();
    if !sample_active {
        if first_run && !offline {
            ensure_sample_idea(&mut ideas, page);
        }
        fill_floor(&mut ideas, page);
    }
    ideas.truncate(6);

    let since = visit_label(last_visit_at, visit_started_at);
    let mut status = if sample_active {
        "Sample workspace: fictional data, kept apart from yours.".into()
    } else if first_run && offline {
        "You're offline. Try the sample, add companies you follow, or paste figures to check."
            .into()
    } else if first_run {
        "No files needed. Here are companies in the news this week. Ideas get more personal as you work."
            .into()
    } else if linked_disclosures > 0 {
        let flags = if linked_flags > 0 {
            format!(
                ", and {linked_flags} new flag{}",
                if linked_flags == 1 { "" } else { "s" }
            )
        } else {
            String::new()
        };
        format!(
            "Since {since}: {linked_disclosures} companies linked to your work have new disclosures{flags}."
        )
    } else if linked_flags > 0 {
        format!(
            "Since {since}: {linked_flags} compan{} linked to your work {} new flag{}.",
            if linked_flags == 1 { "y" } else { "ies" },
            if linked_flags == 1 { "has" } else { "have" },
            if linked_flags == 1 { "" } else { "s" }
        )
    } else {
        format!("Nothing new for your companies since {since}.")
    };
    if !sample_active && portfolio_flags > 0 {
        status.push_str(&format!(
            " Your portfolio: {portfolio_flags} new finding{}.",
            if portfolio_flags == 1 { "" } else { "s" }
        ));
    }
    let notice = if sample_active {
        None
    } else if !enabled {
        Some(StartNotice {
            text: "Ideas are off.".into(),
            action: FollowUpAction::Open {
                surface: Surface::Catalogue,
            },
            dismiss_key: "ideas-off".into(),
        })
    } else if offline {
        Some(StartNotice {
            text: "Offline: public trends will load when you're back online.".into(),
            action: FollowUpAction::Open {
                surface: Surface::Sources,
            },
            dismiss_key: "offline".into(),
        })
    } else if !use_trends {
        Some(StartNotice {
            text: "Public sources are off. Open Sources to turn them on.".into(),
            action: FollowUpAction::Open {
                surface: Surface::Sources,
            },
            dismiss_key: "public-sources-off".into(),
        })
    } else {
        None
    }
    .filter(|notice| notice_visible(database, &notice.dismiss_key, now).unwrap_or(true));

    Ok(StartModel {
        status_line: StatusLine {
            text: vec![ReasonPart::Text { text: status }],
            tone: if linked_disclosures > 0 || linked_flags > 0 {
                StartTone::Attention
            } else {
                StartTone::Calm
            },
        },
        notice,
        resume,
        ideas: IdeaSet {
            ideas: if enabled { ideas } else { Vec::new() },
            page,
            has_more,
            mix,
            computed_at: now,
            sources_as_of: stamps
                .into_iter()
                .map(|(source, as_of)| SourceStamp { source, as_of })
                .collect(),
        },
        more_ways: more_ways(),
        availability,
        sample: SampleState {
            active: sample_active,
            available: database.sample_available(),
        },
        composer_placeholder:
            "Ask about a company, paste figures to check, or type @ to pick a company…".into(),
    })
}

fn scope_candidates(
    database: &Database,
    anchor_id: &str,
    candidates: &mut Vec<Candidate>,
) -> Result<(), String> {
    let (sector, related) = database
        .with_connection(|connection| {
            let sector = connection
                .query_row(
                    "SELECT json_extract(external_ids,'$.sector') FROM entities WHERE id=?1",
                    [anchor_id],
                    |row| row.get::<_, Option<String>>(0),
                )
                .optional()?
                .flatten();
            let mut statement = connection.prepare(
                "SELECT CASE WHEN src=?1 THEN dst ELSE src END
                 FROM edges WHERE src=?1 OR dst=?1 ORDER BY id",
            )?;
            let related = statement
                .query_map([anchor_id], |row| row.get::<_, String>(0))?
                .collect::<Result<BTreeSet<_>, _>>()?;
            Ok((sector, related))
        })
        .map_err(|error| error.to_string())?;
    candidates.retain(|candidate| candidate.entity.id != anchor_id);
    for candidate in candidates.iter_mut() {
        if related.contains(&candidate.entity.id) {
            candidate.score += Decimal::new(6, 1);
            candidate.personal = candidate.personal.max(Decimal::new(8, 1));
        } else if sector.is_some() && candidate.entity.sector == sector {
            candidate.score += Decimal::new(3, 1);
        }
    }
    Ok(())
}

fn preference(database: &Database, key: &str) -> Result<Option<String>, String> {
    database
        .with_connection(|connection| {
            connection
                .query_row(
                    "SELECT value FROM idea_preferences WHERE key=?1",
                    [key],
                    |row| row.get(0),
                )
                .optional()
        })
        .map_err(|error| error.to_string())
}

fn previous_start_visit(database: &Database, visit_started_at: i64) -> Result<i64, String> {
    database
        .with_connection(|connection| {
            connection.query_row(
                "SELECT max(at) FROM idea_events WHERE event='shown' AND at<?1",
                [visit_started_at],
                |row| row.get::<_, Option<i64>>(0),
            )
        })
        .map_err(|error| error.to_string())
        .map(|value| value.unwrap_or(visit_started_at.saturating_sub(DAY)))
}

fn visit_label(last_visit_at: i64, visit_started_at: i64) -> String {
    let current = Utc
        .timestamp_opt(visit_started_at, 0)
        .single()
        .unwrap_or_else(Utc::now)
        .date_naive();
    let previous = Utc
        .timestamp_opt(last_visit_at.min(visit_started_at), 0)
        .single()
        .unwrap_or_else(Utc::now)
        .date_naive();
    match (current - previous).num_days() {
        days if days <= 0 => "today".into(),
        1 => "yesterday".into(),
        2..=6 => previous.format("%A").to_string(),
        _ => previous.format("%d %b").to_string(),
    }
}

fn portfolio_entity_ids(database: &Database) -> Result<BTreeSet<String>, String> {
    database
        .with_connection(|connection| {
            let mut statement =
                connection.prepare("SELECT id FROM entities WHERE in_portfolio=1 ORDER BY id")?;
            statement
                .query_map([], |row| row.get::<_, String>(0))?
                .collect::<Result<BTreeSet<_>, _>>()
        })
        .map_err(|error| error.to_string())
}

fn availability(database: &Database, offline: bool) -> Result<StartAvailability, String> {
    database
        .with_connection(|connection| {
            connection.query_row(
                "SELECT
                   (SELECT count(*) FROM entities WHERE kind='company'),
                   (SELECT count(*) FROM facts),
                   (SELECT count(*) FROM documents)",
                [],
                |row| {
                    Ok(StartAvailability {
                        entity_count: row.get(0)?,
                        fact_count: row.get(1)?,
                        document_count: row.get(2)?,
                        offline,
                    })
                },
            )
        })
        .map_err(|error| error.to_string())
}

fn resume_item(database: &Database, now: i64) -> Result<Option<ResumeItem>, String> {
    database
        .with_connection(|connection| {
            connection
                .query_row(
                    "SELECT thread.id,thread.title,
                       CASE WHEN EXISTS(
                         SELECT 1 FROM document_jobs job
                         WHERE job.thread_id=thread.id AND job.state IN ('planned','running','enriching','delivered')
                       ) THEN 'Report work is still open' ELSE 'Continue recent analysis' END,
                       thread.updated_at
                     FROM threads thread
                     WHERE thread.updated_at>=?1
                     ORDER BY thread.updated_at DESC,thread.id LIMIT 1",
                    [now - 7 * DAY],
                    |row| {
                        let id: String = row.get(0)?;
                        Ok(ResumeItem {
                            thread_id: Uuid::parse_str(&id).map_err(|error| {
                                rusqlite::Error::FromSqlConversionFailure(
                                    0,
                                    rusqlite::types::Type::Text,
                                    Box::new(error),
                                )
                            })?,
                            title: row.get(1)?,
                            open_items: row.get(2)?,
                            updated_at: row.get(3)?,
                        })
                    },
                )
                .optional()
        })
        .map_err(|error| error.to_string())
}

fn candidates(database: &Database, now: i64) -> Result<Vec<Candidate>, String> {
    let use_history = preference(database, "use_history")?.as_deref() != Some("false");
    let use_trends = preference(database, "use_trends")?.as_deref() != Some("false");
    database
        .with_connection(|connection| {
            let history_since = connection
                .query_row(
                    "SELECT CAST(value AS INTEGER) FROM idea_preferences WHERE key='history_since'",
                    [],
                    |row| row.get::<_, i64>(0),
                )
                .unwrap_or_default();
            let history_rows = {
                let mut history_statement = connection.prepare(
                    "SELECT entity_id,weight,at FROM interest_events WHERE at>=?1 ORDER BY at,id",
                )?;
                history_statement
                    .query_map([history_since], |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, String>(1)?,
                            row.get::<_, i64>(2)?,
                        ))
                    })?
                    .collect::<Result<Vec<_>, _>>()?
            };
            let mut history = BTreeMap::<String, Decimal>::new();
            if use_history {
                for (entity_id, weight, at) in history_rows {
                    let weight = weight.parse::<Decimal>().unwrap_or_default();
                    let age_days = (now.saturating_sub(at)) as f64 / DAY as f64;
                    let decay = Decimal::from_f64_retain(2f64.powf(-age_days / 14.0))
                        .unwrap_or_default();
                    *history.entry(entity_id).or_default() += weight * decay;
                }
                let mut followed_statement = connection.prepare(
                    "SELECT DISTINCT entity_id FROM idea_events
                     WHERE event='followed' AND entity_id IS NOT NULL ORDER BY entity_id",
                )?;
                for entity_id in followed_statement
                    .query_map([], |row| row.get::<_, String>(0))?
                    .collect::<Result<Vec<_>, _>>()?
                {
                    history
                        .entry(entity_id)
                        .and_modify(|affinity| *affinity = (*affinity).max(Decimal::ONE))
                        .or_insert(Decimal::ONE);
                }
                let mut portfolio_statement = connection.prepare(
                    "SELECT id FROM entities
                     WHERE kind='company' AND in_portfolio=1 ORDER BY id",
                )?;
                for entity_id in portfolio_statement
                    .query_map([], |row| row.get::<_, String>(0))?
                    .collect::<Result<Vec<_>, _>>()?
                {
                    history
                        .entry(entity_id)
                        .and_modify(|affinity| *affinity = (*affinity).max(Decimal::ONE))
                        .or_insert(Decimal::ONE);
                }
            }
            let topics = if use_history {
                load_topic_affinity(connection, history_since, now)?
            } else {
                Vec::new()
            };
            let mut statement = connection.prepare(
                "WITH latest_window AS (
                   SELECT universe_id,max(window_end) window_end
                   FROM trend_signals GROUP BY universe_id
                 ), ranked_snapshot AS (
                   SELECT signal.*,
                     row_number() OVER (
                       PARTITION BY signal.universe_id,signal.signal,signal.source,signal.window_end
                       ORDER BY signal.rowid DESC
                     ) snapshot_rank
                   FROM trend_signals signal
                   JOIN latest_window latest
                     ON latest.universe_id=signal.universe_id AND latest.window_end=signal.window_end
                 ), ranked_trend AS (
                   SELECT signal.universe_id,signal.signal,signal.window_end,signal.ratio,signal.source,signal.detail,
                     row_number() OVER (
                       PARTITION BY signal.universe_id
                       ORDER BY CAST(signal.ratio AS REAL) DESC,signal.signal COLLATE BINARY
                     ) rank
                   FROM ranked_snapshot signal
                   WHERE signal.snapshot_rank=1
                 ), latest_trend AS (
                   SELECT universe_id,signal,window_end,ratio,source,detail
                   FROM ranked_trend WHERE rank=1 AND CAST(ratio AS REAL)>1
                 ), local AS (
                   SELECT entity.id,entity.canonical_name,
                     json_extract(entity.external_ids,'$.name_ar') name_ar,
                     json_extract(entity.external_ids,'$.sector') sector,
                     json_extract(entity.external_ids,'$.tadawul_symbol') symbol,
                     count(fact.id) fact_count,max(fact.fetched_at) fact_at
                   FROM entities entity
                   LEFT JOIN facts fact ON fact.company_id=entity.id
                   WHERE entity.kind='company'
                   GROUP BY entity.id
                 ), local_link AS (
                   SELECT alias.universe_id,min(alias.value) local_id
                   FROM universe_company_aliases alias
                   JOIN local ON local.id=alias.value
                   WHERE alias.namespace='local_company_id'
                   GROUP BY alias.universe_id
                 ), candidate AS (
                   SELECT coalesce(direct.id,linked.id,universe.id) id,
                     coalesce(direct.canonical_name,linked.canonical_name,universe.name_en) canonical_name,
                     coalesce(direct.name_ar,linked.name_ar,universe.name_ar) name_ar,
                     coalesce(direct.sector,linked.sector,universe.sector) sector,
                     coalesce(direct.symbol,linked.symbol,universe.symbol) symbol,
                     coalesce(direct.fact_count,linked.fact_count,0) fact_count,
                     coalesce(direct.fact_at,linked.fact_at) fact_at,
                     universe.id universe_id
                   FROM universe_companies universe
                   LEFT JOIN local direct ON direct.id=universe.id
                   LEFT JOIN local_link ON local_link.universe_id=universe.id
                   LEFT JOIN local linked ON linked.id=local_link.local_id
                   UNION ALL
                   SELECT local.id,local.canonical_name,local.name_ar,local.sector,local.symbol,
                     local.fact_count,local.fact_at,local.id
                   FROM local
                   WHERE NOT EXISTS(
                     SELECT 1 FROM universe_companies universe WHERE universe.id=local.id
                   )
                     AND NOT EXISTS(
                       SELECT 1 FROM universe_company_aliases alias
                       WHERE alias.namespace='local_company_id' AND alias.value=local.id
                     )
                   ), ranked_screen AS (
                     SELECT observation.*,
                       row_number() OVER (
                         PARTITION BY observation.entity_id,observation.detector
                         ORDER BY observation.observed_at DESC,observation.rowid DESC
                       ) rank
                     FROM idea_screen_observations observation
                   ), latest_screen AS (
                     SELECT id,entity_id,detector,severity,headline,observed_at
                     FROM ranked_screen WHERE rank=1 AND state='flagged' AND observed_at>=?1
                   ), finding_entity AS (
                    SELECT finding.fingerprint,finding.detector,finding.severity,
                      json_extract(finding.payload,'$.headline') headline,
                      coalesce(run.completed_at,run.created_at) finding_at,
                      CAST(member.value AS TEXT) entity_ref
                    FROM findings finding
                    JOIN runs run ON run.id=finding.run_id
                    JOIN json_each(finding.payload,'$.entities') member ON true
                    WHERE finding.lifecycle NOT IN ('dismissed','resolved')
                      AND coalesce(json_extract(finding.payload,'$.verdict'),'confirmed')='confirmed'
                      AND coalesce(run.completed_at,run.created_at)>=?1
                     UNION ALL
                     SELECT screen.id,screen.detector,screen.severity,screen.headline,
                       screen.observed_at,screen.entity_id
                     FROM latest_screen screen
                  ), ranked_finding AS (
                    SELECT candidate.id universe_id,finding.detector,finding.severity,
                      finding.headline,finding.finding_at,
                      row_number() OVER (
                        PARTITION BY candidate.id
                        ORDER BY CASE finding.severity
                          WHEN 'high' THEN 0 WHEN 'medium' THEN 1 ELSE 2 END,
                          finding.finding_at DESC,finding.fingerprint COLLATE BINARY
                      ) rank
                    FROM candidate
                    JOIN finding_entity finding
                      ON finding.entity_ref=candidate.id
                      OR finding.entity_ref=candidate.canonical_name
                  ), latest_finding AS (
                    SELECT universe_id,detector,severity,headline,finding_at
                    FROM ranked_finding WHERE rank=1
                  )
                 SELECT candidate.id,candidate.canonical_name,candidate.name_ar,candidate.sector,candidate.symbol,
                   candidate.fact_count,candidate.fact_at,
                   trend.signal,trend.window_end,trend.ratio,trend.source,trend.detail,
                   (SELECT count(*) FROM idea_events shown
                    WHERE shown.entity_id=candidate.id AND shown.event='shown' AND shown.at>=?5),
                   EXISTS(SELECT 1 FROM idea_events clicked
                    WHERE clicked.entity_id=candidate.id AND clicked.event='opened' AND clicked.at>=?5),
                    EXISTS(SELECT 1 FROM trend_articles article
                     WHERE article.universe_id=candidate.universe_id),
                    finding.detector,finding.severity,finding.headline,finding.finding_at,
                    (SELECT fact.metric FROM workspace_facts fact
                     WHERE fact.company_id=candidate.id
                     ORDER BY fact.fetched_at DESC,fact.id DESC LIMIT 1)
                 FROM candidate
                 LEFT JOIN latest_trend trend ON trend.universe_id=candidate.universe_id AND ?4=1
                  LEFT JOIN latest_finding finding ON finding.universe_id=candidate.id
                  WHERE (candidate.fact_at>=?1 OR trend.window_end>=?1 OR finding.finding_at>=?1)
                   AND NOT EXISTS(
                     SELECT 1 FROM idea_events hidden
                     WHERE hidden.entity_id=candidate.id AND hidden.event='dismissed' AND hidden.at>=?2
                       AND NOT EXISTS(
                         SELECT 1 FROM idea_events restored
                         WHERE restored.entity_id=hidden.entity_id AND restored.event='restored'
                           AND restored.at>=hidden.at
                       )
                   )
                   AND NOT EXISTS(
                     SELECT 1 FROM idea_events opened
                     WHERE opened.entity_id=candidate.id AND opened.event='opened' AND opened.at>=?3
                       AND max(coalesce(candidate.fact_at,0),coalesce(trend.window_end,0))<=opened.at
                   )
                 ORDER BY candidate.canonical_name,candidate.id",
            )?;
            let fresh_after = now - FRESH_DAYS * DAY;
            let hidden_after = now - HIDDEN_DAYS * DAY;
            let opened_after = now - DAY;
            let penalty_after = now - 7 * DAY;
            let mut rows = statement.query_map(params![fresh_after, hidden_after, opened_after, use_trends, penalty_after], |row| {
                let entity_id: String = row.get(0)?;
                let fact_count: i64 = row.get(5)?;
                let fact_at: Option<i64> = row.get(6)?;
                let affinity = history.get(&entity_id).copied().unwrap_or_default().min(Decimal::ONE);
                let trend_signal: Option<String> = row.get(7)?;
                let trend_at: Option<i64> = row.get(8)?;
                let ratio_text: Option<String> = row.get(9)?;
                let source: Option<String> = row.get(10)?;
                let detail: Option<String> = row.get(11)?;
                 let ratio = ratio_text.as_deref().and_then(|value| value.parse::<Decimal>().ok()).unwrap_or_default();
                let trend = if let Some(signal) = trend_signal.as_deref().filter(|_| ratio > Decimal::ONE) {
                    let weight = match signal {
                        "disclosures" => 1.0,
                        "news_volume" => 0.7,
                        "pageviews" => 0.5,
                        _ => 0.5,
                    };
                    Decimal::from_f64_retain(
                        (ratio.to_f64().unwrap_or(1.0).log2().min(3.0) / 3.0) * weight,
                    )
                    .unwrap_or_default()
                    .clamp(Decimal::ZERO, Decimal::ONE)
                } else { Decimal::ZERO };
                 let finding_detector: Option<String> = row.get(15)?;
                 let finding_severity: Option<String> = row.get(16)?;
                 let finding_headline: Option<String> = row.get(17)?;
                 let finding_at: Option<i64> = row.get(18)?;
                 let fact_metric: Option<String> = row.get(19)?;
                 let data = finding_severity.as_deref().map(|severity| match severity {
                     "high" => Decimal::ONE,
                     "medium" => Decimal::new(7, 1),
                     _ => Decimal::new(4, 1),
                 }).unwrap_or_else(|| if fact_at.is_some_and(|at| at >= fresh_after) {
                     Decimal::new(5, 1)
                 } else {
                     Decimal::ZERO
                 });
                let shown: u32 = row.get(12)?;
                let clicked: bool = row.get(13)?;
                let has_articles: bool = row.get(14)?;
                let penalty = if shown >= 3 && !clicked { Decimal::new(2, 1) } else { Decimal::ZERO };
                 let (signal, mut badge, as_of, source, signal_kind, signal_topic) = if let Some(headline) = finding_headline {
                     let topic = topic_category(finding_detector.as_deref().unwrap_or(&headline));
                     (
                         bounded_reason(headline),
                         IdeaBadge::Flag,
                         finding_at.unwrap_or(now),
                         "Local integrity screen".into(),
                         SignalKind::Finding,
                         topic,
                     )
                 } else if let Some(signal) = trend_signal {
                    let detail = detail.unwrap_or_else(|| format!("Market attention measured {ratio}× its recent baseline."));
                     let kind = match signal.as_str() {
                         "disclosures" => SignalKind::Disclosures,
                         "news_volume" => SignalKind::NewsVolume,
                         "pageviews" => SignalKind::Pageviews,
                         _ => SignalKind::OtherTrend,
                     };
                     let topic = topic_category(&detail);
                     (bounded_reason(detail), if affinity > Decimal::ZERO { IdeaBadge::YourWork } else { IdeaBadge::Trending }, trend_at.unwrap_or(now), source.unwrap_or_else(|| signal), kind, topic)
                } else {
                     (format!("{fact_count} locally indexed facts available · {}.", date_label(fact_at.unwrap_or(now))), if affinity > Decimal::ZERO { IdeaBadge::YourWork } else { IdeaBadge::NewFiling }, fact_at.unwrap_or(now), "Local workspace".into(), SignalKind::LocalFact, fact_metric.as_deref().and_then(topic_category))
                };
                 let topic_hint = signal_topic.filter(|topic| topics.iter().any(|(candidate, _)| candidate == topic));
                 let topic_match = if topic_hint.is_some() { Decimal::ONE } else { Decimal::ZERO };
                 if topic_match > Decimal::ZERO && signal_kind != SignalKind::Finding {
                     badge = IdeaBadge::YourTopics;
                 }
                 let score = (Decimal::new(30, 2) * trend
                     + Decimal::new(30, 2) * data
                     + Decimal::new(10, 2) * affinity
                     + Decimal::new(5, 2) * topic_match
                     - penalty).max(Decimal::ZERO);
                Ok(Candidate {
                    entity: IdeaEntity { id: entity_id, name: row.get(1)?, name_ar: row.get(2)?, sector: row.get(3)?, symbol: row.get(4)?, sample: false },
                    signal,
                    source,
                    as_of,
                    badge,
                    trend,
                    data,
                    personal: affinity,
                    score,
                    has_articles,
                    relation: Decimal::ZERO,
                    relation_hint: None,
                     topic_match,
                     topic_hint,
                     signal_kind,
                })
            })?.collect::<Result<Vec<_>,_>>()?;
            apply_relation_signals(connection, &history, &mut rows)?;
            Ok(rows)
        })
        .map_err(|error| error.to_string())
}

fn load_topic_affinity(
    connection: &rusqlite::Connection,
    history_since: i64,
    now: i64,
) -> rusqlite::Result<Vec<(String, Decimal)>> {
    let mut statement = connection.prepare(
        "SELECT topic,weight,at FROM interest_topic_events
         WHERE at>=?1 ORDER BY at,id",
    )?;
    let rows = statement
        .query_map([history_since], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let mut affinity = BTreeMap::<String, Decimal>::new();
    for (raw_topic, weight, at) in rows {
        let Some(topic) = topic_category(&raw_topic) else {
            continue;
        };
        let weight = weight.parse::<Decimal>().unwrap_or_default();
        let age_days = (now.saturating_sub(at)) as f64 / DAY as f64;
        let decay = Decimal::from_f64_retain(2f64.powf(-age_days / 14.0)).unwrap_or_default();
        *affinity.entry(topic).or_default() += weight * decay;
    }
    let mut ranked = affinity.into_iter().collect::<Vec<_>>();
    ranked.sort_by(|left, right| right.1.cmp(&left.1).then_with(|| left.0.cmp(&right.0)));
    ranked.truncate(3);
    Ok(ranked)
}

fn topic_category(value: &str) -> Option<String> {
    let normalized = value.to_ascii_lowercase().replace(['-', ' '], "_");
    let topic = if normalized.contains("receiv") {
        "receivables"
    } else if normalized.contains("related_part") || normalized.contains("counterpart") {
        "related parties"
    } else if normalized.contains("covenant") {
        "covenants"
    } else if normalized.contains("maturit") || normalized.contains("refinanc") {
        "refinancing"
    } else if normalized.contains("leverage")
        || normalized.contains("net_debt")
        || normalized.contains("debt_to")
    {
        "leverage"
    } else if normalized.contains("restat") {
        "restatements"
    } else if normalized.contains("working_capital") {
        "working capital"
    } else if normalized.contains("cash_conversion")
        || normalized.contains("cash_flow")
        || normalized.contains("free_cash")
    {
        "cash flow"
    } else if normalized.contains("liquidity") {
        "liquidity"
    } else if normalized.contains("margin") {
        "margins"
    } else if normalized.contains("revenue") || normalized.contains("sales") {
        "revenue"
    } else if normalized.contains("beneish") {
        "Beneish"
    } else if normalized.contains("altman") {
        "Altman Z-score"
    } else if normalized.contains("dividend") {
        "dividends"
    } else if normalized.contains("board") || normalized.contains("director") {
        "board changes"
    } else {
        return None;
    };
    Some(topic.into())
}

fn apply_relation_signals(
    connection: &rusqlite::Connection,
    history: &BTreeMap<String, Decimal>,
    candidates: &mut [Candidate],
) -> rusqlite::Result<()> {
    let mut anchors = history
        .iter()
        .filter(|(_, affinity)| **affinity > Decimal::ZERO)
        .map(|(id, affinity)| (id.clone(), (*affinity).min(Decimal::ONE)))
        .collect::<Vec<_>>();
    anchors.sort_by(|left, right| right.1.cmp(&left.1).then_with(|| left.0.cmp(&right.0)));
    anchors.truncate(10);
    if anchors.is_empty() {
        return Ok(());
    }

    let mut metadata = candidates
        .iter()
        .map(|candidate| {
            (
                candidate.entity.id.clone(),
                (
                    candidate.entity.name.clone(),
                    candidate.entity.sector.clone(),
                ),
            )
        })
        .collect::<BTreeMap<_, _>>();
    let mut entity_statement = connection.prepare(
        "SELECT entity.id,entity.canonical_name,
           coalesce(json_extract(entity.external_ids,'$.sector'),universe.sector)
         FROM entities entity
         LEFT JOIN universe_company_aliases alias
           ON alias.namespace='local_company_id' AND alias.value=entity.id
         LEFT JOIN universe_companies universe
           ON universe.id=coalesce(alias.universe_id,entity.id)
         WHERE entity.kind='company'
         ORDER BY entity.id",
    )?;
    for (id, name, sector) in entity_statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?
    {
        metadata.insert(id, (name, sector));
    }

    let mut edges = BTreeMap::<(String, String), (Decimal, RelationKind)>::new();
    let mut edge_statement = connection.prepare(
        "SELECT src,dst,kind FROM edges ORDER BY src COLLATE BINARY,dst COLLATE BINARY,kind COLLATE BINARY",
    )?;
    for (src, dst, kind) in edge_statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?
    {
        let kind_lower = kind.to_ascii_lowercase();
        let relation = if ["parent", "child", "subsidiary", "group", "ultimate"]
            .iter()
            .any(|value| kind_lower.contains(value))
        {
            Some((Decimal::new(9, 1), RelationKind::SameGroup))
        } else if [
            "related",
            "supplier",
            "customer",
            "counterparty",
            "tender",
            "party",
        ]
        .iter()
        .any(|value| kind_lower.contains(value))
        {
            Some((Decimal::ONE, RelationKind::RelatedParty))
        } else {
            None
        };
        let Some(relation) = relation else { continue };
        let key = if src <= dst { (src, dst) } else { (dst, src) };
        if edges
            .get(&key)
            .is_none_or(|(strength, _)| relation.0 > *strength)
        {
            edges.insert(key, relation);
        }
    }
    let mut cooccurrence_statement = connection.prepare(
        "SELECT left_event.entity_id,right_event.entity_id
         FROM interest_events left_event
         JOIN interest_events right_event
           ON right_event.thread_id=left_event.thread_id
          AND right_event.entity_id>left_event.entity_id
         WHERE left_event.thread_id IS NOT NULL
         GROUP BY left_event.entity_id,right_event.entity_id
         ORDER BY left_event.entity_id,right_event.entity_id",
    )?;
    for (left, right) in cooccurrence_statement
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<Result<Vec<_>, _>>()?
    {
        edges
            .entry((left, right))
            .or_insert((Decimal::new(6, 1), RelationKind::CoOccurrence));
    }

    for candidate in candidates {
        let mut best: Option<(Decimal, RelationHint)> = None;
        for (anchor_id, affinity) in &anchors {
            if anchor_id == &candidate.entity.id {
                continue;
            }
            let Some((anchor_name, anchor_sector)) = metadata.get(anchor_id) else {
                continue;
            };
            let key = if anchor_id <= &candidate.entity.id {
                (anchor_id.clone(), candidate.entity.id.clone())
            } else {
                (candidate.entity.id.clone(), anchor_id.clone())
            };
            let relation = edges.get(&key).cloned().or_else(|| {
                (anchor_sector.is_some() && anchor_sector == &candidate.entity.sector)
                    .then_some((Decimal::new(7, 1), RelationKind::Peer))
            });
            let Some((strength, kind)) = relation else {
                continue;
            };
            let score = (*affinity * strength).min(Decimal::ONE);
            let hint = RelationHint {
                anchor_id: anchor_id.clone(),
                anchor_name: anchor_name.clone(),
                kind,
            };
            if best.as_ref().is_none_or(|(best_score, best_hint)| {
                score > *best_score
                    || (score == *best_score && hint.anchor_id < best_hint.anchor_id)
            }) {
                best = Some((score, hint));
            }
        }
        if let Some((relation, hint)) = best {
            candidate.relation = relation;
            candidate.relation_hint = Some(hint);
            candidate.score += Decimal::new(25, 2) * relation;
            candidate.badge = IdeaBadge::YourWork;
        }
    }
    Ok(())
}

fn candidate_rank(candidate: &Candidate, selected: &[Candidate]) -> Decimal {
    let similarity = selected
        .iter()
        .map(|other| {
            let sector = (candidate.entity.sector.is_some()
                && candidate.entity.sector == other.entity.sector) as u8;
            let anchor = (candidate
                .relation_hint
                .as_ref()
                .zip(other.relation_hint.as_ref())
                .is_some_and(|(left, right)| left.anchor_id == right.anchor_id))
                as u8;
            let badge = (candidate.badge == other.badge) as u8;
            Decimal::new(
                i64::from(sector) * 6 + i64::from(anchor) * 3 + i64::from(badge),
                1,
            )
        })
        .max()
        .unwrap_or_default();
    Decimal::new(7, 1) * candidate.score - Decimal::new(3, 1) * similarity
}

fn sector_available(
    candidate: &Candidate,
    selected: &[Candidate],
    reserved_sector: Option<&str>,
) -> bool {
    let count = selected
        .iter()
        .filter(|item| {
            item.entity.sector.is_some() && item.entity.sector == candidate.entity.sector
        })
        .count();
    let limit = if candidate.entity.sector.as_deref() == reserved_sector {
        1
    } else {
        2
    };
    count < limit
}

fn take_best_matching(
    candidates: &mut Vec<Candidate>,
    selected: &mut Vec<Candidate>,
    reserved_sector: Option<&str>,
    matches: impl Fn(&Candidate) -> bool,
) -> bool {
    let index = candidates
        .iter()
        .enumerate()
        .filter(|(_, candidate)| {
            matches(candidate) && sector_available(candidate, selected, reserved_sector)
        })
        .map(|(index, candidate)| (index, candidate_rank(candidate, selected)))
        .max_by(|left, right| left.1.cmp(&right.1).then_with(|| right.0.cmp(&left.0)))
        .map(|(index, _)| index);
    if let Some(index) = index {
        selected.push(candidates.remove(index));
        true
    } else {
        false
    }
}

fn select_primary(mut candidates: Vec<Candidate>, limit: usize) -> Vec<Candidate> {
    let has_history = candidates.iter().any(|candidate| {
        candidate.personal > Decimal::ZERO
            || candidate.relation > Decimal::ZERO
            || candidate.topic_match > Decimal::ZERO
    });
    if !has_history {
        return select_diverse(candidates, limit);
    }

    let history_sectors = candidates
        .iter()
        .filter(|candidate| {
            candidate.personal > Decimal::ZERO
                || candidate.relation > Decimal::ZERO
                || candidate.topic_match > Decimal::ZERO
        })
        .filter_map(|candidate| candidate.entity.sector.clone())
        .collect::<BTreeSet<_>>();
    let creative_index = candidates
        .iter()
        .enumerate()
        .filter(|(_, candidate)| {
            candidate.trend > Decimal::ZERO
                && candidate.personal == Decimal::ZERO
                && candidate.relation == Decimal::ZERO
                && candidate.topic_match == Decimal::ZERO
                && candidate
                    .entity
                    .sector
                    .as_ref()
                    .is_some_and(|sector| !history_sectors.contains(sector))
        })
        .max_by(|left, right| {
            left.1
                .score
                .cmp(&right.1.score)
                .then_with(|| right.1.entity.name.cmp(&left.1.entity.name))
        })
        .map(|(index, _)| index);
    let creative = creative_index.map(|index| {
        let mut candidate = candidates.remove(index);
        candidate.badge = IdeaBadge::NewToYou;
        candidate.signal = bounded_reason(format!(
            "{} A sector you haven't looked at.",
            candidate.signal.trim_end()
        ));
        candidate
    });

    let reserved = usize::from(creative.is_some() && limit > 0);
    let reserved_sector = creative
        .as_ref()
        .and_then(|candidate| candidate.entity.sector.as_deref());
    let target = limit.saturating_sub(reserved);
    let mut selected = Vec::new();
    while selected.len() < target.min(2)
        && take_best_matching(
            &mut candidates,
            &mut selected,
            reserved_sector,
            |candidate| {
                candidate.personal > Decimal::ZERO
                    || candidate.relation > Decimal::ZERO
                    || candidate.topic_match > Decimal::ZERO
            },
        )
    {}
    let trend_target = (selected.len() + 2).min(target);
    while selected.len() < trend_target
        && take_best_matching(
            &mut candidates,
            &mut selected,
            reserved_sector,
            |candidate| {
                candidate.trend > Decimal::ZERO
                    && candidate.personal == Decimal::ZERO
                    && candidate.relation == Decimal::ZERO
                    && candidate.topic_match == Decimal::ZERO
            },
        )
    {}
    while selected.len() < target
        && take_best_matching(&mut candidates, &mut selected, reserved_sector, |_| true)
    {}
    if let Some(creative) = creative {
        selected.push(creative);
    }
    selected
}

fn is_work_linked(candidate: &Candidate) -> bool {
    candidate.personal > Decimal::ZERO
        || candidate.relation > Decimal::ZERO
        || candidate.topic_match > Decimal::ZERO
        || candidate.data > Decimal::ZERO
}

fn select_diverse(mut candidates: Vec<Candidate>, limit: usize) -> Vec<Candidate> {
    let mut selected = Vec::new();
    while selected.len() < limit && !candidates.is_empty() {
        if !take_best_matching(&mut candidates, &mut selected, None, |_| true) {
            break;
        }
    }
    selected
}

fn select_page(mut candidates: Vec<Candidate>, page: u32, limit: usize) -> (Vec<Candidate>, bool) {
    for current in 0..=page {
        let selected = if current == 0 {
            select_primary(candidates.clone(), limit)
        } else {
            select_diverse(candidates.clone(), limit)
        };
        let ids = selected
            .iter()
            .map(|candidate| candidate.entity.id.clone())
            .collect::<BTreeSet<_>>();
        candidates.retain(|candidate| !ids.contains(&candidate.entity.id));
        if current == page {
            return (selected, page < 2 && !candidates.is_empty());
        }
    }
    (Vec::new(), false)
}

fn company_idea(candidate: Candidate, page: u32) -> CompanyIdea {
    let id = stable_id(&format!(
        "{}:{}:{}",
        candidate.entity.id, candidate.signal, page
    ));
    let action = if let Some(relation) = &candidate.relation_hint {
        let (label, detail, text, template) = match relation.kind {
            RelationKind::Peer => (
                "Compare",
                "Compare the peer with the company from your work.",
                format!(
                    "Compare {} with {} using available evidence.",
                    candidate.entity.name, relation.anchor_name
                ),
                "idea.compare",
            ),
            RelationKind::RelatedParty => (
                "What changed",
                "Review fresh evidence for the related company.",
                format!(
                    "What changed for {} and how does it relate to {}?",
                    candidate.entity.name, relation.anchor_name
                ),
                "idea.related-change",
            ),
            RelationKind::SameGroup => (
                "See the group",
                "Review fresh evidence and the cached group relationship.",
                format!(
                    "Show the group relationship between {} and {}, then summarize fresh evidence.",
                    candidate.entity.name, relation.anchor_name
                ),
                "idea.group",
            ),
            RelationKind::CoOccurrence => (
                "What changed",
                "Review fresh evidence for a company that appears in the same threads.",
                format!(
                    "What changed for {} and how does it compare with {}?",
                    candidate.entity.name, relation.anchor_name
                ),
                "idea.co-occurrence",
            ),
        };
        follow_up(
            &id,
            label,
            detail,
            FollowUpAction::Ask { text, frame: None },
            template,
        )
    } else if candidate.signal_kind == SignalKind::Finding {
        follow_up(
            &id,
            "Review flag",
            "Review the deterministic finding and its local evidence.",
            FollowUpAction::Ask {
                text: format!(
                    "Review this flag for {}: {}",
                    candidate.entity.name, candidate.signal
                ),
                frame: None,
            },
            "idea.review-flag",
        )
    } else if candidate.source == "gdelt_doc" && candidate.has_articles {
        follow_up(
            &id,
            "See the news",
            "Open the cached, cited article list.",
            FollowUpAction::Open {
                surface: Surface::NewsList {
                    entity_id: candidate.entity.id.clone(),
                },
            },
            "idea.news",
        )
    } else {
        follow_up(
            &id,
            "See what exists",
            "Show the local signals behind this company idea; no fetch or model call.",
            FollowUpAction::Open {
                surface: Surface::Coverage {
                    entity_id: Some(candidate.entity.id.clone()),
                },
            },
            "idea.coverage",
        )
    };
    let mut why = vec![SignalExplanation {
        family: if candidate.trend > Decimal::ZERO {
            "Trend".into()
        } else if candidate.personal > Decimal::ZERO {
            "Your work".into()
        } else {
            "Local data".into()
        },
        text: candidate.signal.clone(),
        source: candidate.source,
        as_of: candidate.as_of,
        private: candidate.personal > Decimal::ZERO,
    }];
    if let Some(relation) = &candidate.relation_hint {
        why.insert(
            0,
            SignalExplanation {
                family: "Relation".into(),
                text: relation_text(relation),
                source: "Local relationship graph".into(),
                as_of: candidate.as_of,
                private: true,
            },
        );
    }
    if let Some(topic) = &candidate.topic_hint {
        why.push(SignalExplanation {
            family: "Your topics".into(),
            text: format!("You often check {topic}."),
            source: "Local topic history".into(),
            as_of: candidate.as_of,
            private: true,
        });
    }
    let mut reason = candidate
        .relation_hint
        .as_ref()
        .map(|relation| relation_reason(relation, &candidate.signal))
        .unwrap_or_else(|| {
            vec![ReasonPart::Text {
                text: candidate.signal.clone(),
            }]
        });
    if let Some(topic) = &candidate.topic_hint {
        let suffix = format!(" You often check {topic}.");
        if let Some(ReasonPart::Text { text }) = reason.last_mut() {
            *text = bounded_reason(format!("{text}{suffix}"));
        }
    }
    CompanyIdea {
        id,
        entity: candidate.entity,
        reason,
        badge: candidate.badge,
        primary: action,
        more: Vec::new(),
        why,
        score: IdeaScore {
            trend: candidate.trend.to_string(),
            data: candidate.data.to_string(),
            relation: candidate.relation.to_string(),
            personal: candidate.personal.to_string(),
            topic_match: candidate.topic_match.to_string(),
            total: candidate.score.to_string(),
        },
    }
}

fn relation_text(relation: &RelationHint) -> String {
    match relation.kind {
        RelationKind::Peer => format!("Peer of {}.", relation.anchor_name),
        RelationKind::RelatedParty => format!("Related party of {}.", relation.anchor_name),
        RelationKind::SameGroup => format!("Same group as {}.", relation.anchor_name),
        RelationKind::CoOccurrence => {
            format!("Often in your threads with {}.", relation.anchor_name)
        }
    }
}

fn relation_reason(relation: &RelationHint, fresh_fact: &str) -> Vec<ReasonPart> {
    let prefix = match relation.kind {
        RelationKind::Peer => "Peer of ",
        RelationKind::RelatedParty => "Related party of ",
        RelationKind::SameGroup => "Same group as ",
        RelationKind::CoOccurrence => "Often in your threads with ",
    };
    let combined = bounded_reason(format!(
        "{prefix}{}. {}",
        relation.anchor_name,
        fresh_fact.trim()
    ));
    let Some((before, after)) = combined.split_once(&relation.anchor_name) else {
        return vec![ReasonPart::Text { text: combined }];
    };
    vec![
        ReasonPart::Text {
            text: before.into(),
        },
        ReasonPart::Entity {
            id: relation.anchor_id.clone(),
            name: relation.anchor_name.clone(),
        },
        ReasonPart::Text { text: after.into() },
    ]
}

fn ensure_sample_idea(ideas: &mut Vec<IdeaTile>, page: u32) {
    if ideas
        .iter()
        .any(|tile| matches!(tile, IdeaTile::Idea { idea } if idea.entity.sample))
    {
        return;
    }
    let (id, name, sector) = SAMPLE_COMPANIES[0];
    ideas.push(sample_idea(id, name, sector, page));
}

fn sample_idea(id: &str, name: &str, sector: &str, page: u32) -> IdeaTile {
    let candidate = Candidate {
        entity: IdeaEntity {
            id: id.into(),
            name: name.into(),
            name_ar: None,
            sector: Some(sector.into()),
            symbol: Some("SAMPLE".into()),
            sample: true,
        },
        signal: "Three annual periods and planted integrity issues are ready offline.".into(),
        source: "Bundled sample".into(),
        as_of: Utc::now().timestamp(),
        badge: IdeaBadge::Sample,
        trend: Decimal::ZERO,
        data: Decimal::ONE,
        personal: Decimal::ZERO,
        score: Decimal::ONE,
        has_articles: false,
        relation: Decimal::ZERO,
        relation_hint: None,
        topic_match: Decimal::ZERO,
        topic_hint: None,
        signal_kind: SignalKind::Sample,
    };
    IdeaTile::Idea {
        idea: company_idea(candidate, page),
    }
}

fn fill_floor(ideas: &mut Vec<IdeaTile>, page: u32) {
    for (id, name, sector) in SAMPLE_COMPANIES {
        if ideas.len() >= 3 {
            break;
        }
        if ideas
            .iter()
            .any(|tile| matches!(tile, IdeaTile::Idea { idea } if idea.entity.id == id))
        {
            continue;
        }
        ideas.push(sample_idea(id, name, sector, page));
    }
    if ideas.len() < 6 {
        ideas.push(IdeaTile::AddCompanies {
            action: follow_up(
                "start",
                "Add companies you follow",
                "Create a local watchlist by typing names.",
                FollowUpAction::Open {
                    surface: Surface::WatchlistEditor,
                },
                "start.watchlist",
            ),
        });
    }
    if ideas.len() < 6 {
        ideas.push(IdeaTile::PasteFigures {
            action: follow_up(
                "start",
                "Paste figures to check",
                "Paste a table; source strings stay exact.",
                FollowUpAction::Open {
                    surface: Surface::PasteTable,
                },
                "start.paste",
            ),
        });
    }
    if ideas.len() < 6 {
        ideas.push(IdeaTile::CreateReport {
            action: follow_up(
                "start",
                "Create a detailed report",
                "Plan a deterministic report with an outline preview.",
                FollowUpAction::Open {
                    surface: Surface::CreateReport { entity_id: None },
                },
                "start.report",
            ),
        });
    }
}

fn more_ways() -> Vec<FollowUp> {
    vec![
        follow_up(
            "start",
            "Paste figures",
            "Check a pasted table against available sources.",
            FollowUpAction::Open {
                surface: Surface::PasteTable,
            },
            "start.paste",
        ),
        follow_up(
            "start",
            "Add companies",
            "Build a watchlist without a file.",
            FollowUpAction::Open {
                surface: Surface::WatchlistEditor,
            },
            "start.watchlist",
        ),
        follow_up(
            "start",
            "Create a report",
            "Open the report builder.",
            FollowUpAction::Open {
                surface: Surface::CreateReport { entity_id: None },
            },
            "start.report",
        ),
        follow_up(
            "start",
            "Explore the sample",
            "Use fictional data kept apart from your work.",
            FollowUpAction::Open {
                surface: Surface::SampleWorkspace,
            },
            "start.sample",
        ),
    ]
}

fn follow_up(
    anchor: &str,
    label: &str,
    detail: &str,
    action: FollowUpAction,
    template: &str,
) -> FollowUp {
    crate::runtime::follow_ups::build(
        anchor,
        label,
        detail,
        FollowUpCategory::Explore,
        action,
        FollowUpReadiness::Ready {
            expected: Some("Available now".into()),
        },
        FollowUpCost::Instant,
        template,
    )
}

fn stable_id(value: &str) -> String {
    let digest = Sha256::digest(value.as_bytes());
    digest[..8]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn bounded_reason(value: String) -> String {
    let mut value = value.replace(['\n', '\r'], " ");
    for banned in [
        "hot",
        "surging",
        "soaring",
        "plunging",
        "alarming",
        "must-see",
        "don't miss",
    ] {
        value = value.replace(banned, "changed");
        value = value.replace(&banned.to_ascii_uppercase(), "changed");
    }
    if value.chars().count() <= 110 {
        return value;
    }
    value.chars().take(107).collect::<String>() + "…"
}

fn date_label(timestamp: i64) -> String {
    Utc.timestamp_opt(timestamp, 0)
        .single()
        .unwrap_or_else(Utc::now)
        .format("%d %b")
        .to_string()
}

pub fn record_event(
    database: &Database,
    idea_id: &str,
    entity_id: Option<&str>,
    event: &str,
) -> Result<(), String> {
    if !matches!(
        event,
        "shown" | "opened" | "dismissed" | "why_opened" | "followed" | "restored"
    ) {
        return Err("unsupported idea event".into());
    }
    database
        .with_connection(|connection| {
            let now = Utc::now().timestamp();
            if matches!(event, "opened" | "followed") {
                connection.execute(
                    "INSERT OR IGNORE INTO entities(
                       id,kind,canonical_name,aliases,external_ids,origin
                     )
                     SELECT id,'company',name_en,json_array(name_en),json_object(
                       'name_ar',name_ar,
                       'sector',sector,
                       'tadawul_symbol',symbol,
                       'wikidata_qid',wikidata_qid
                     ),'portfolio'
                     FROM universe_companies WHERE id=?1",
                    [entity_id],
                )?;
            }
            if event == "opened"
                && let Some(entity_id) = entity_id
            {
                connection.execute(
                    "INSERT INTO interest_events(id,entity_id,kind,weight,thread_id,at)
                     VALUES(?1,?2,'idea_opened','1',NULL,?3)",
                    params![Uuid::new_v4().to_string(), entity_id, now],
                )?;
            }
            connection.execute(
                "INSERT INTO idea_events(id,idea_id,entity_id,event,at) VALUES(?1,?2,?3,?4,?5)",
                params![Uuid::new_v4().to_string(), idea_id, entity_id, event, now],
            )?;
            connection.execute("DELETE FROM start_model_cache", [])?;
            Ok(())
        })
        .map_err(|error| error.to_string())
}

pub fn set_enabled(database: &Database, enabled: bool) -> Result<(), String> {
    set_preference(database, "enabled", enabled)
}

pub fn settings(database: &Database) -> Result<IdeaSettings, String> {
    let enabled = preference(database, "enabled")?.as_deref() != Some("false");
    let use_history = preference(database, "use_history")?.as_deref() != Some("false");
    let use_trends = preference(database, "use_trends")?.as_deref() != Some("false");
    let refresh_on_launch = preference(database, "refresh_on_launch")?.as_deref() != Some("false");
    let hidden_companies = database
        .with_connection(|connection| {
            let mut statement = connection.prepare(
                "SELECT hidden.entity_id,
                   coalesce(universe.name_en,entity.canonical_name,hidden.entity_id),hidden.at
                 FROM idea_events hidden
                 LEFT JOIN universe_companies universe ON universe.id=hidden.entity_id
                 LEFT JOIN entities entity ON entity.id=hidden.entity_id
                 WHERE hidden.event='dismissed' AND hidden.entity_id IS NOT NULL
                   AND hidden.at>=unixepoch()-?1
                   AND NOT EXISTS(
                     SELECT 1 FROM idea_events later
                     WHERE later.entity_id=hidden.entity_id AND later.event='dismissed'
                       AND later.rowid>hidden.rowid
                   )
                   AND NOT EXISTS(
                     SELECT 1 FROM idea_events restored
                     WHERE restored.entity_id=hidden.entity_id AND restored.event='restored'
                       AND restored.at>=hidden.at
                   )
                 ORDER BY hidden.at DESC,hidden.entity_id",
            )?;
            statement
                .query_map([HIDDEN_DAYS * DAY], |row| {
                    Ok(HiddenIdeaCompany {
                        entity_id: row.get(0)?,
                        name: row.get(1)?,
                        dismissed_at: row.get(2)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|error| error.to_string())?;
    Ok(IdeaSettings {
        enabled,
        use_history,
        use_trends,
        refresh_on_launch,
        hidden_companies,
    })
}

pub fn set_preference(database: &Database, key: &str, enabled: bool) -> Result<(), String> {
    if !matches!(
        key,
        "enabled" | "use_history" | "use_trends" | "refresh_on_launch"
    ) {
        return Err("unsupported idea preference".into());
    }
    database
        .with_connection(|connection| {
            connection.execute(
                "INSERT INTO idea_preferences(key,value,updated_at) VALUES(?1,?2,?3)
             ON CONFLICT(key) DO UPDATE SET value=excluded.value,updated_at=excluded.updated_at",
                params![
                    key,
                    if enabled { "true" } else { "false" },
                    Utc::now().timestamp()
                ],
            )?;
            connection.execute("DELETE FROM start_model_cache", [])?;
            Ok(())
        })
        .map_err(|error| error.to_string())
}

pub fn reset_history_influence(database: &Database) -> Result<(), String> {
    database
        .with_connection(|connection| {
            connection.execute(
                "INSERT INTO idea_preferences(key,value,updated_at)
                 VALUES('history_since',?1,?1)
                 ON CONFLICT(key) DO UPDATE SET value=excluded.value,updated_at=excluded.updated_at",
                [Utc::now().timestamp()],
            )?;
            connection.execute("DELETE FROM start_model_cache", [])?;
            Ok(())
        })
        .map_err(|error| error.to_string())
}

pub fn restore_company(database: &Database, entity_id: &str) -> Result<(), String> {
    record_event(database, "settings-restore", Some(entity_id), "restored")
}

pub fn dismiss_notice(database: &Database, dismiss_key: &str) -> Result<(), String> {
    if !matches!(dismiss_key, "offline" | "public-sources-off") {
        return Err("unsupported start notice".into());
    }
    let key = format!("notice_dismissed:{dismiss_key}");
    database
        .with_connection(|connection| {
            let now = Utc::now().timestamp();
            connection.execute(
                "INSERT INTO idea_preferences(key,value,updated_at) VALUES(?1,?2,?3)
                 ON CONFLICT(key) DO UPDATE SET value=excluded.value,updated_at=excluded.updated_at",
                params![key, now + 7 * DAY, now],
            )?;
            connection.execute("DELETE FROM start_model_cache", [])?;
            Ok(())
        })
        .map_err(|error| error.to_string())
}

fn notice_visible(database: &Database, dismiss_key: &str, now: i64) -> Result<bool, String> {
    let key = format!("notice_dismissed:{dismiss_key}");
    Ok(preference(database, &key)?
        .and_then(|value| value.parse::<i64>().ok())
        .is_none_or(|expires_at| expires_at <= now))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seed_local_candidate(
        database: &Database,
        entity_id: &str,
        fetched_at: i64,
        in_portfolio: bool,
    ) {
        database
            .with_connection(|connection| {
                let document_id = format!("document-{entity_id}");
                connection.execute(
                    "INSERT INTO entities(
                       id,kind,canonical_name,aliases,external_ids,in_portfolio
                     ) VALUES(?1,'company',?2,'[]','{}',?3)",
                    params![
                        entity_id,
                        format!("{entity_id} Company"),
                        i64::from(in_portfolio)
                    ],
                )?;
                connection.execute(
                    "INSERT INTO documents(id,source,content_hash) VALUES(?1,'local',?2)",
                    params![document_id, format!("hash-{entity_id}")],
                )?;
                connection.execute(
                    "INSERT INTO facts(
                       backend_record_id,company_id,metric,period,value,
                       source_document_id,source_page,source_bbox,fetched_at,
                       adapter_id,adapter_version
                     ) VALUES(?1,?2,'revenue','FY2024','10',?3,1,'{}',?4,'test','1')",
                    params![
                        format!("fact-{entity_id}"),
                        entity_id,
                        document_id,
                        fetched_at
                    ],
                )?;
                Ok(())
            })
            .unwrap();
    }

    fn status_text(model: &StartModel) -> String {
        model
            .status_line
            .text
            .iter()
            .map(|part| match part {
                ReasonPart::Text { text } => text.as_str(),
                ReasonPart::Entity { name, .. } => name.as_str(),
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn selection_candidate(
        id: &str,
        sector: &str,
        score: i64,
        trend: bool,
        personal: bool,
    ) -> Candidate {
        Candidate {
            entity: IdeaEntity {
                id: id.into(),
                name: id.into(),
                name_ar: None,
                sector: Some(sector.into()),
                symbol: None,
                sample: false,
            },
            signal: format!("Fresh fact for {id}."),
            source: if trend {
                "gdelt_doc"
            } else {
                "Local workspace"
            }
            .into(),
            as_of: Utc::now().timestamp(),
            badge: if personal {
                IdeaBadge::YourWork
            } else if trend {
                IdeaBadge::Trending
            } else {
                IdeaBadge::NewFiling
            },
            trend: if trend { Decimal::ONE } else { Decimal::ZERO },
            data: if trend {
                Decimal::ZERO
            } else {
                Decimal::new(5, 1)
            },
            personal: if personal {
                Decimal::ONE
            } else {
                Decimal::ZERO
            },
            score: Decimal::new(score, 2),
            has_articles: false,
            relation: Decimal::ZERO,
            relation_hint: None,
            topic_match: Decimal::ZERO,
            topic_hint: None,
            signal_kind: if trend {
                SignalKind::NewsVolume
            } else {
                SignalKind::LocalFact
            },
        }
    }

    #[test]
    fn empty_workspace_has_six_ready_tiles_without_network_or_model() {
        let database = Database::open_in_memory().unwrap();
        let model = start_model(&database, true, 0).unwrap();
        assert_eq!(model.ideas.ideas.len(), 6);
        assert!(model.ideas.ideas.iter().all(|tile| match tile {
            IdeaTile::Idea { idea } =>
                matches!(idea.primary.readiness, FollowUpReadiness::Ready { .. }),
            IdeaTile::AddCompanies { action }
            | IdeaTile::PasteFigures { action }
            | IdeaTile::CreateReport { action } =>
                matches!(action.readiness, FollowUpReadiness::Ready { .. }),
        }));
    }

    #[test]
    fn first_run_states_use_the_guided_copy_and_limit_the_trend_mix() {
        let database = Database::open_in_memory().unwrap();
        let now = Utc::now().timestamp();
        database
            .with_connection(|connection| {
                for index in 0..6 {
                    connection.execute(
                        "INSERT INTO universe_companies(id,name_en,sector,news_query)
                         VALUES(?1,?2,?3,?2)",
                        params![
                            format!("first-run-{index}"),
                            format!("First Run {index}"),
                            format!("Sector {index}")
                        ],
                    )?;
                    connection.execute(
                        "INSERT INTO trend_signals(
                           universe_id,signal,window_end,value,baseline,ratio,
                           snapshot_sha256,source,detail
                         ) VALUES(?1,'news_volume',?2,'15','5','3',?3,'gdelt_doc',?4)",
                        params![
                            format!("first-run-{index}"),
                            now,
                            format!("snapshot-{index}"),
                            format!("15 articles in the week ending {}.", date_label(now))
                        ],
                    )?;
                }
                Ok(())
            })
            .unwrap();

        let online = start_model(&database, false, 0).unwrap();
        assert_eq!(
            status_text(&online),
            "No files needed. Here are companies in the news this week. Ideas get more personal as you work."
        );
        assert!(online.notice.is_none());
        assert_eq!(online.ideas.ideas.len(), 6);
        assert_eq!(
            online
                .ideas
                .ideas
                .iter()
                .filter(|tile| matches!(tile, IdeaTile::Idea { idea } if !idea.entity.sample))
                .count(),
            4
        );
        assert!(
            online
                .ideas
                .ideas
                .iter()
                .any(|tile| matches!(tile, IdeaTile::Idea { idea } if idea.entity.sample))
        );
        assert!(
            online
                .ideas
                .ideas
                .iter()
                .any(|tile| matches!(tile, IdeaTile::AddCompanies { .. }))
        );

        let offline = start_model(&database, true, 0).unwrap();
        assert_eq!(
            status_text(&offline),
            "You're offline. Try the sample, add companies you follow, or paste figures to check."
        );
        assert_eq!(
            offline
                .ideas
                .ideas
                .iter()
                .filter(|tile| matches!(tile, IdeaTile::Idea { idea } if idea.entity.sample))
                .count(),
            3
        );
    }

    #[test]
    fn returning_empty_and_disabled_states_do_not_fall_back_to_first_run_tiles() {
        let database = Database::open_in_memory().unwrap();
        database
            .with_connection(|connection| {
                connection.execute(
                    "INSERT INTO entities(id,kind,canonical_name,aliases,external_ids)
                     VALUES('followed','company','Followed Company','[]','{}')",
                    [],
                )?;
                Ok(())
            })
            .unwrap();
        let returning = start_model(&database, false, 0).unwrap();
        assert_eq!(
            status_text(&returning),
            "Nothing new for your companies since yesterday."
        );

        set_enabled(&database, false).unwrap();
        let disabled = start_model(&database, false, 0).unwrap();
        assert!(disabled.ideas.ideas.is_empty());
        assert_eq!(
            disabled
                .notice
                .as_ref()
                .map(|notice| notice.dismiss_key.as_str()),
            Some("ideas-off")
        );
    }

    #[test]
    fn returning_status_uses_the_prior_visit_and_counts_beyond_the_visible_page() {
        let database = Database::open_in_memory().unwrap();
        let visit_started_at = Utc::now().timestamp();
        let previous_visit = visit_started_at - 3 * DAY;
        database
            .with_connection(|connection| {
                connection.execute(
                    "INSERT INTO idea_events(id,idea_id,entity_id,event,at)
                     VALUES('previous-visit','prior-card',NULL,'shown',?1)",
                    [previous_visit],
                )?;
                // This belongs to the current open Start session and must not move
                // the comparison boundary when the model refreshes.
                connection.execute(
                    "INSERT INTO idea_events(id,idea_id,entity_id,event,at)
                     VALUES('current-visit','current-card',NULL,'shown',?1)",
                    [visit_started_at],
                )?;
                for index in 0..8 {
                    let entity_id = format!("flagged-{index}");
                    connection.execute(
                        "INSERT INTO entities(id,kind,canonical_name,aliases,external_ids)
                         VALUES(?1,'company',?2,'[]',json_object('sector',?3))",
                        params![
                            entity_id,
                            format!("Flagged Company {index}"),
                            format!("Sector {}", index % 4)
                        ],
                    )?;
                    let observed_at = if index == 7 {
                        previous_visit - DAY
                    } else {
                        visit_started_at - DAY
                    };
                    connection.execute(
                        "INSERT INTO idea_screen_observations(
                           id,entity_id,detector,state,severity,headline,topic,source_at,
                           input_fingerprint,detail,observed_at
                         ) VALUES(?1,?2,'receivables_divergence','flagged','medium',?3,
                           'receivables',?4,?5,'{}',?4)",
                        params![
                            format!("screen-{index}"),
                            entity_id,
                            format!("Receivables flag {index}."),
                            observed_at,
                            format!("input-{index}")
                        ],
                    )?;
                }
                Ok(())
            })
            .unwrap();

        let model = start_model_scoped_at(&database, false, 0, None, visit_started_at).unwrap();
        let since = visit_label(previous_visit, visit_started_at);
        assert_eq!(
            status_text(&model),
            format!("Since {since}: 7 companies linked to your work have new flags.")
        );
        assert_eq!(
            model
                .ideas
                .ideas
                .iter()
                .filter(|tile| matches!(tile, IdeaTile::Idea { .. }))
                .count(),
            6
        );
    }

    #[test]
    fn primary_selection_enforces_work_trend_creative_and_sector_rules() {
        let candidates = vec![
            selection_candidate("work-a", "Materials", 90, false, true),
            selection_candidate("work-b", "Banks", 85, false, true),
            selection_candidate("work-c", "Materials", 80, false, true),
            selection_candidate("trend-a", "Energy", 82, true, false),
            selection_candidate("trend-b", "Consumer", 78, true, false),
            selection_candidate("creative", "Health", 95, true, false),
            selection_candidate("filler", "Industrials", 65, false, false),
        ];
        let selected = select_primary(candidates, 6);
        assert_eq!(selected.len(), 6);
        assert!(
            selected
                .iter()
                .filter(|candidate| candidate.personal > Decimal::ZERO)
                .count()
                >= 2
        );
        assert!(
            selected
                .iter()
                .filter(|candidate| candidate.trend > Decimal::ZERO)
                .count()
                >= 2
        );
        assert_eq!(
            selected
                .iter()
                .filter(|candidate| candidate.badge == IdeaBadge::NewToYou)
                .count(),
            1
        );
        assert_eq!(selected.last().unwrap().badge, IdeaBadge::NewToYou);
        let mut sectors = BTreeMap::<String, usize>::new();
        for candidate in &selected {
            *sectors
                .entry(candidate.entity.sector.clone().unwrap())
                .or_default() += 1;
        }
        assert!(sectors.values().all(|count| *count <= 2));
    }

    #[test]
    fn idea_pages_do_not_repeat_companies() {
        let candidates = (0..15)
            .map(|index| {
                selection_candidate(
                    &format!("company-{index:02}"),
                    &format!("sector-{}", index % 5),
                    100 - index,
                    true,
                    false,
                )
            })
            .collect::<Vec<_>>();
        let (first, _) = select_page(candidates.clone(), 0, 6);
        let (second, _) = select_page(candidates, 1, 6);
        let first = first
            .into_iter()
            .map(|candidate| candidate.entity.id)
            .collect::<BTreeSet<_>>();
        assert!(
            second
                .iter()
                .all(|candidate| !first.contains(&candidate.entity.id))
        );
    }

    #[test]
    fn dismissed_company_is_hidden_and_reason_is_bounded() {
        let database = Database::open_in_memory().unwrap();
        let now = Utc::now().timestamp();
        database.with_connection(|connection| {
            connection.execute("INSERT INTO entities(id,kind,canonical_name,aliases,external_ids) VALUES('a','company','A Company','[]','{}')", [])?;
            connection.execute("INSERT INTO documents(id,source,content_hash) VALUES('d','local','h')", [])?;
            connection.execute("INSERT INTO facts(backend_record_id,company_id,metric,period,value,source_document_id,source_page,source_bbox,fetched_at,adapter_id,adapter_version) VALUES('f','a','revenue','FY2024','10','d',1,'{}',?1,'test','1')", [now])?;
            Ok(())
        }).unwrap();
        let first = start_model(&database, false, 0).unwrap();
        let idea = first
            .ideas
            .ideas
            .iter()
            .find_map(|tile| match tile {
                IdeaTile::Idea { idea } if !idea.entity.sample => Some(idea),
                _ => None,
            })
            .unwrap();
        assert!(idea.reason.iter().all(|part| match part {
            ReasonPart::Text { text } => text.chars().count() <= 110,
            _ => true,
        }));
        record_event(&database, &idea.id, Some(&idea.entity.id), "dismissed").unwrap();
        let second = start_model(&database, false, 0).unwrap();
        assert!(
            !second
                .ideas
                .ideas
                .iter()
                .any(|tile| matches!(tile, IdeaTile::Idea { idea } if idea.entity.id == "a"))
        );
        assert_eq!(settings(&database).unwrap().hidden_companies.len(), 1);
        restore_company(&database, "a").unwrap();
        let restored = start_model(&database, false, 0).unwrap();
        assert!(
            restored
                .ideas
                .ideas
                .iter()
                .any(|tile| matches!(tile, IdeaTile::Idea { idea } if idea.entity.id == "a"))
        );
        assert!(settings(&database).unwrap().hidden_companies.is_empty());
    }

    #[test]
    fn suppression_windows_and_impression_penalty_use_the_simulated_clock() {
        let now = 1_900_000_000;

        let penalty_database = Database::open_in_memory().unwrap();
        seed_local_candidate(&penalty_database, "penalized", now, true);
        let score_before = candidates(&penalty_database, now)
            .unwrap()
            .into_iter()
            .find(|candidate| candidate.entity.id == "penalized")
            .unwrap()
            .score;
        penalty_database
            .with_connection(|connection| {
                for index in 0..3 {
                    connection.execute(
                        "INSERT INTO idea_events(id,idea_id,entity_id,event,at)
                         VALUES(?1,?2,'penalized','shown',?3)",
                        params![
                            format!("shown-{index}"),
                            format!("idea-{index}"),
                            now - index * 60
                        ],
                    )?;
                }
                Ok(())
            })
            .unwrap();
        let score_after = candidates(&penalty_database, now)
            .unwrap()
            .into_iter()
            .find(|candidate| candidate.entity.id == "penalized")
            .unwrap()
            .score;
        assert_eq!(score_before - score_after, Decimal::new(2, 1));

        let dismissed_database = Database::open_in_memory().unwrap();
        seed_local_candidate(&dismissed_database, "dismissed", now, false);
        dismissed_database
            .with_connection(|connection| {
                connection.execute(
                    "INSERT INTO idea_events(id,idea_id,entity_id,event,at)
                     VALUES('dismissed-event','dismissed-idea','dismissed','dismissed',?1)",
                    [now],
                )?;
                connection.execute(
                    "UPDATE facts SET fetched_at=?1 WHERE company_id='dismissed'",
                    [now + 30 * DAY],
                )?;
                Ok(())
            })
            .unwrap();
        assert!(
            candidates(&dismissed_database, now + 30 * DAY)
                .unwrap()
                .iter()
                .all(|candidate| candidate.entity.id != "dismissed")
        );
        assert!(
            candidates(&dismissed_database, now + 30 * DAY + 1)
                .unwrap()
                .iter()
                .any(|candidate| candidate.entity.id == "dismissed")
        );

        let opened_database = Database::open_in_memory().unwrap();
        seed_local_candidate(&opened_database, "opened", now - 60, false);
        opened_database
            .with_connection(|connection| {
                connection.execute(
                    "INSERT INTO idea_events(id,idea_id,entity_id,event,at)
                     VALUES('opened-event','opened-idea','opened','opened',?1)",
                    [now],
                )?;
                Ok(())
            })
            .unwrap();
        assert!(
            candidates(&opened_database, now + DAY)
                .unwrap()
                .iter()
                .all(|candidate| candidate.entity.id != "opened")
        );
        assert!(
            candidates(&opened_database, now + DAY + 1)
                .unwrap()
                .iter()
                .any(|candidate| candidate.entity.id == "opened")
        );
        opened_database
            .with_connection(|connection| {
                connection.execute(
                    "UPDATE facts SET fetched_at=?1 WHERE company_id='opened'",
                    [now + DAY + 2],
                )?;
                connection.execute(
                    "INSERT INTO idea_events(id,idea_id,entity_id,event,at)
                     VALUES('opened-again','opened-idea-2','opened','opened',?1)",
                    [now + DAY + 1],
                )?;
                Ok(())
            })
            .unwrap();
        assert!(
            candidates(&opened_database, now + DAY + 3)
                .unwrap()
                .iter()
                .any(|candidate| candidate.entity.id == "opened")
        );
    }

    #[test]
    fn settings_and_notice_dismissal_are_append_only_controls() {
        let database = Database::open_in_memory().unwrap();
        database
            .with_connection(|connection| {
                connection.execute(
                    "INSERT INTO interest_events(id,entity_id,kind,weight,at)
                     VALUES('history','company-a','opened','1',unixepoch())",
                    [],
                )?;
                Ok(())
            })
            .unwrap();
        set_preference(&database, "use_history", false).unwrap();
        set_preference(&database, "refresh_on_launch", false).unwrap();
        let configured = settings(&database).unwrap();
        assert!(!configured.use_history);
        assert!(!configured.refresh_on_launch);
        reset_history_influence(&database).unwrap();
        let history_rows = database
            .with_connection(|connection| {
                connection.query_row("SELECT count(*) FROM interest_events", [], |row| {
                    row.get::<_, u32>(0)
                })
            })
            .unwrap();
        assert_eq!(history_rows, 1);

        let before = start_model(&database, true, 0).unwrap();
        assert_eq!(
            before
                .notice
                .as_ref()
                .map(|notice| notice.dismiss_key.as_str()),
            Some("offline")
        );
        dismiss_notice(&database, "offline").unwrap();
        assert!(start_model(&database, true, 0).unwrap().notice.is_none());
    }

    #[test]
    fn interest_trigger_records_new_attachments() {
        let database = Database::open_in_memory().unwrap();
        database
            .with_connection(|connection| {
                connection.execute(
                    "INSERT INTO threads(id,title,kind,scope,created_by,created_at,updated_at)
                     VALUES('thread-a','Thread A','view','Company A','test',10,10)",
                    [],
                )?;
                connection.execute(
                    "INSERT INTO documents(id,source,company_id,content_hash)
                     VALUES('document-a','local','company-a','hash-a')",
                    [],
                )?;
                connection.execute(
                    "INSERT INTO thread_documents(thread_id,document_id,attached_at)
                     VALUES('thread-a','document-a',11)",
                    [],
                )?;
                let event = connection.query_row(
                    "SELECT entity_id,kind,weight,thread_id,at FROM interest_events
                     WHERE id='attachment:thread-a:document-a'",
                    [],
                    |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, String>(1)?,
                            row.get::<_, String>(2)?,
                            row.get::<_, String>(3)?,
                            row.get::<_, i64>(4)?,
                        ))
                    },
                )?;
                assert_eq!(
                    event,
                    (
                        "company-a".into(),
                        "document_attached".into(),
                        "4".into(),
                        "thread-a".into(),
                        11,
                    )
                );
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn finding_signal_matches_private_topic_history_and_uses_review_action() {
        let database = Database::open_in_memory().unwrap();
        let now = Utc::now().timestamp();
        database
            .with_connection(|connection| {
                connection.execute(
                    "INSERT INTO entities(id,kind,canonical_name,aliases,external_ids,in_portfolio)
                     VALUES('flagged','company','Flagged Company','[]','{}',1)",
                    [],
                )?;
                connection.execute(
                    "INSERT INTO interest_topic_events(id,topic,kind,weight,thread_id,at)
                     VALUES('topic','accounts_receivable','question_resolved','2','thread-a',?1)",
                    [now],
                )?;
                connection.execute(
                    "INSERT INTO runs(id,thread_id,status,scope,fingerprint,coverage,created_at,completed_at)
                     VALUES('run-a',NULL,'completed','all','fingerprint','{}',?1,?1)",
                    [now],
                )?;
                connection.execute(
                    "INSERT INTO findings(
                       id,run_id,fingerprint,detector,severity,lifecycle,payload,input_fingerprint
                     ) VALUES(
                       'finding-a','run-a','finding-a','receivables_divergence','high','new',
                       '{\"headline\":\"Receivables grew faster than revenue in FY2024.\",\"entities\":[\"flagged\"],\"verdict\":\"confirmed\"}',
                       'input-a'
                     )",
                    [],
                )?;
                Ok(())
            })
            .unwrap();

        let model = start_model(&database, false, 0).unwrap();
        let idea = model
            .ideas
            .ideas
            .iter()
            .find_map(|tile| match tile {
                IdeaTile::Idea { idea } if idea.entity.id == "flagged" => Some(idea),
                _ => None,
            })
            .unwrap();
        assert_eq!(idea.badge, IdeaBadge::Flag);
        assert_eq!(idea.primary.label, "Review flag");
        assert_eq!(idea.score.data, "1");
        assert_eq!(idea.score.topic_match, "1");
        assert!(idea.why.iter().any(|signal| {
            signal.family == "Your topics" && signal.private && signal.text.contains("receivables")
        }));
        assert!(status_text(&model).contains("1 company linked to your work has new flag"));
        assert!(status_text(&model).contains("Your portfolio: 1 new finding."));
    }

    #[test]
    fn newest_background_screen_state_controls_the_flag_idea() {
        let database = Database::open_in_memory().unwrap();
        let now = Utc::now().timestamp();
        database
            .with_connection(|connection| {
                connection.execute(
                    "INSERT INTO entities(id,kind,canonical_name,aliases,external_ids)
                     VALUES('screened','company','Screened Company','[]','{}')",
                    [],
                )?;
                connection.execute(
                    "INSERT INTO idea_screen_observations(
                       id,entity_id,detector,state,severity,headline,topic,source_at,
                       input_fingerprint,detail,observed_at
                     ) VALUES(
                       'screen-flag','screened','maturity_refinancing','flagged','high',
                       'Debt due within one year was 80% of debt in FY2024; cash covered 0.3×.',
                       'refinancing',?1,'flag-input','{}',?1
                     )",
                    [now],
                )?;
                Ok(())
            })
            .unwrap();
        let flagged = candidates(&database, now).unwrap();
        let candidate = flagged
            .iter()
            .find(|candidate| candidate.entity.id == "screened")
            .unwrap();
        assert_eq!(candidate.signal_kind, SignalKind::Finding);
        assert_eq!(candidate.badge, IdeaBadge::Flag);
        assert_eq!(
            company_idea(candidate.clone(), 0).primary.label,
            "Review flag"
        );

        database
            .with_connection(|connection| {
                connection.execute(
                    "INSERT INTO idea_screen_observations(
                       id,entity_id,detector,state,severity,headline,topic,source_at,
                       input_fingerprint,detail,observed_at
                     ) VALUES(
                       'screen-clear','screened','maturity_refinancing','clear','medium',
                       'Debt maturities stayed within the review thresholds in FY2024.',
                       'refinancing',?1,'clear-input','{}',?1
                     )",
                    [now + 1],
                )?;
                Ok(())
            })
            .unwrap();
        assert!(
            candidates(&database, now + 2)
                .unwrap()
                .iter()
                .all(|candidate| candidate.entity.id != "screened")
        );
    }

    #[test]
    fn companies_cited_in_one_thread_receive_the_cooccurrence_relation() {
        let database = Database::open_in_memory().unwrap();
        let now = Utc::now().timestamp();
        database
            .with_connection(|connection| {
                for (id, name, sector) in [
                    ("anchor", "Anchor Company", "Banks"),
                    ("candidate", "Candidate Company", "Materials"),
                ] {
                    connection.execute(
                        "INSERT INTO entities(id,kind,canonical_name,aliases,external_ids)
                         VALUES(?1,'company',?2,'[]',json_object('sector',?3))",
                        params![id, name, sector],
                    )?;
                }
                connection.execute(
                    "INSERT INTO documents(id,source,company_id,content_hash,fetched_at)
                     VALUES('document-a','local','candidate','hash-a',?1)",
                    [now],
                )?;
                connection.execute(
                    "INSERT INTO facts(
                       backend_record_id,company_id,metric,period,value,source_document_id,
                       source_page,source_bbox,fetched_at,adapter_id,adapter_version
                     ) VALUES('fact-a','candidate','revenue','FY2024','10','document-a',1,'{}',?1,'test','1')",
                    [now],
                )?;
                connection.execute(
                    "INSERT INTO interest_events(id,entity_id,kind,weight,thread_id,at)
                     VALUES('anchor-event','anchor','question_resolved','1','thread-a',?1)",
                    [now],
                )?;
                connection.execute(
                    "INSERT INTO interest_events(id,entity_id,kind,weight,thread_id,at)
                     VALUES('candidate-event','candidate','question_resolved','1','thread-a',?1)",
                    [now],
                )?;
                Ok(())
            })
            .unwrap();

        let rows = candidates(&database, now).unwrap();
        let candidate = rows
            .iter()
            .find(|candidate| candidate.entity.id == "candidate")
            .unwrap();
        assert_eq!(candidate.relation, Decimal::new(6, 1));
        assert_eq!(
            candidate.relation_hint.as_ref().map(|hint| &hint.kind),
            Some(&RelationKind::CoOccurrence)
        );
        let idea = company_idea(candidate.clone(), 0);
        assert_eq!(idea.primary.label, "What changed");
        assert!(idea.reason.iter().any(|part| {
            matches!(part, ReasonPart::Text { text } if text.contains("Often in your threads"))
        }));
    }

    #[test]
    fn retained_grounding_appends_entity_and_topic_interest() {
        let database = Database::open_in_memory().unwrap();
        database
            .with_connection(|connection| {
                connection.execute(
                    "INSERT INTO threads(id,title,kind,scope,created_by,created_at,updated_at)
                     VALUES('thread-a','Thread A','view','all','test',10,10)",
                    [],
                )?;
                connection.execute(
                    "INSERT INTO thread_messages(id,thread_id,ordinal,role,content,created_at)
                     VALUES('message-a','thread-a',1,'assistant','Answer',11)",
                    [],
                )?;
                connection.execute(
                    "INSERT INTO thread_message_grounding(message_id,grounding,created_at)
                     VALUES(
                       'message-a',
                       '{\"cards\":[{\"seriesKey\":{\"entityId\":\"company-a\",\"metric\":\"net_debt_to_ebitda\"}}]}',
                       11
                     )",
                    [],
                )?;
                let entity_events: u32 = connection.query_row(
                    "SELECT count(*) FROM interest_events
                     WHERE entity_id='company-a' AND kind='question_resolved'",
                    [],
                    |row| row.get(0),
                )?;
                let topic_events: u32 = connection.query_row(
                    "SELECT count(*) FROM interest_topic_events
                     WHERE topic='net_debt_to_ebitda' AND kind='question_resolved'",
                    [],
                    |row| row.get(0),
                )?;
                assert_eq!((entity_events, topic_events), (1, 1));
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn cached_start_model_stays_under_fifty_milliseconds_at_p95() {
        let database = Database::open_in_memory().unwrap();
        let now = Utc::now().timestamp();
        database
            .with_connection(|connection| {
                let transaction = connection.transaction()?;
                for index in 0..50 {
                    transaction.execute(
                        "INSERT INTO entities(id,kind,canonical_name,aliases,external_ids)
                         VALUES(?1,'company',?2,'[]',json_object('sector',?3))",
                        params![
                            format!("company-{index}"),
                            format!("Company {index}"),
                            format!("Sector {}", index % 10)
                        ],
                    )?;
                }
                for index in 0..200 {
                    transaction.execute(
                        "INSERT INTO documents(id,source,content_hash,fetched_at)
                         VALUES(?1,'local',?2,?3)",
                        params![format!("document-{index}"), format!("hash-{index}"), now],
                    )?;
                }
                {
                    let mut statement = transaction.prepare(
                        "INSERT INTO facts(
                           backend_record_id,company_id,metric,period,value,source_document_id,
                           source_page,source_bbox,fetched_at,adapter_id,adapter_version
                         ) VALUES(?1,?2,?3,'FY2024',?4,?5,1,'{}',?6,'test','1')",
                    )?;
                    for index in 0..10_000 {
                        statement.execute(params![
                            format!("fact-{index}"),
                            format!("company-{}", index % 50),
                            format!("metric-{}", index / 50),
                            index.to_string(),
                            format!("document-{}", index % 200),
                            now,
                        ])?;
                    }
                }
                transaction.commit()
            })
            .unwrap();

        start_model(&database, false, 0).unwrap();
        let mut durations = (0..100)
            .map(|_| {
                let started = std::time::Instant::now();
                start_model(&database, false, 0).unwrap();
                started.elapsed()
            })
            .collect::<Vec<_>>();
        durations.sort_unstable();
        let p95 = durations[94];
        assert!(
            p95 < std::time::Duration::from_millis(50),
            "cached start_model p95 was {p95:?}"
        );
    }

    #[test]
    fn report_entry_uses_the_typed_create_report_surface() {
        let report = more_ways()
            .into_iter()
            .find(|item| item.template_id == "start.report")
            .unwrap();
        assert!(matches!(
            report.action,
            FollowUpAction::Open {
                surface: Surface::CreateReport { entity_id: None }
            }
        ));
    }

    #[test]
    fn scoped_idea_sheet_prioritises_relationships_and_excludes_the_anchor() {
        let database = Database::open_in_memory().unwrap();
        let now = Utc::now().timestamp();
        database
            .with_connection(|connection| {
                for (id, name, sector) in [
                    ("anchor", "Anchor Co", "Industrials"),
                    ("related", "Related Co", "Industrials"),
                    ("other", "Other Co", "Consumer"),
                ] {
                    connection.execute(
                        "INSERT INTO entities(id,kind,canonical_name,aliases,external_ids)
                         VALUES(?1,'company',?2,'[]',json_object('sector',?3))",
                        params![id, name, sector],
                    )?;
                }
                connection.execute(
                    "INSERT INTO documents(id,source,content_hash) VALUES('d','local','h')",
                    [],
                )?;
                connection.execute(
                    "INSERT INTO edges(
                       src,dst,kind,confidence,extraction_method,backend_record_id,
                       source_document_id,source_page,source_bbox,fetched_at
                     ) VALUES(
                       'anchor','related','supplier',1.0,'deterministic','edge-1',
                       'd',1,'{}',?1
                     )",
                    [now],
                )?;
                for (index, entity) in ["anchor", "related", "other"].into_iter().enumerate() {
                    connection.execute(
                        "INSERT INTO facts(backend_record_id,company_id,metric,period,value,
                         source_document_id,source_page,source_bbox,fetched_at,adapter_id,adapter_version)
                         VALUES(?1,?2,'revenue','FY2024','10','d',1,'{}',?3,'test','1')",
                        params![format!("f-{index}"), entity, now],
                    )?;
                }
                Ok(())
            })
            .unwrap();
        let model = start_model_scoped(&database, false, 0, Some("anchor")).unwrap();
        let real = model
            .ideas
            .ideas
            .iter()
            .filter_map(|tile| match tile {
                IdeaTile::Idea { idea } if !idea.entity.sample => Some(&idea.entity.id),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(real.first().map(|id| id.as_str()), Some("related"));
        assert!(!real.iter().any(|id| id.as_str() == "anchor"));
    }

    #[test]
    fn fresh_sector_peer_uses_history_as_a_private_relation_signal() {
        let database = Database::open_in_memory().unwrap();
        let now = Utc::now().timestamp();
        database
            .with_connection(|connection| {
                for (id, name) in [("anchor", "Anchor Co"), ("peer", "Peer Co")] {
                    connection.execute(
                        "INSERT INTO entities(id,kind,canonical_name,aliases,external_ids)
                         VALUES(?1,'company',?2,'[]',json_object('sector','Materials'))",
                        params![id, name],
                    )?;
                }
                connection.execute(
                    "INSERT INTO documents(id,source,content_hash) VALUES('d','local','h')",
                    [],
                )?;
                connection.execute(
                    "INSERT INTO facts(backend_record_id,company_id,metric,period,value,
                       source_document_id,source_page,source_bbox,fetched_at,adapter_id,adapter_version)
                     VALUES('peer-fact','peer','revenue','FY2024','10','d',1,'{}',?1,'test','1')",
                    [now],
                )?;
                connection.execute(
                    "INSERT INTO interest_events(id,entity_id,kind,weight,at)
                     VALUES('anchor-history','anchor','report_generated','1',?1)",
                    [now],
                )?;
                Ok(())
            })
            .unwrap();
        let model = start_model(&database, false, 0).unwrap();
        let peer = model
            .ideas
            .ideas
            .iter()
            .find_map(|tile| match tile {
                IdeaTile::Idea { idea } if idea.entity.id == "peer" => Some(idea),
                _ => None,
            })
            .unwrap();
        assert_eq!(peer.badge, IdeaBadge::YourWork);
        assert_eq!(peer.primary.label, "Compare");
        assert!(peer.score.relation.parse::<Decimal>().unwrap() > Decimal::ZERO);
        assert!(peer.reason.iter().any(
            |part| matches!(part, ReasonPart::Entity { id, name } if id == "anchor" && name == "Anchor Co")
        ));
        assert!(
            peer.why
                .iter()
                .any(|reason| reason.family == "Relation" && reason.private)
        );
    }

    #[test]
    fn fresh_universe_trend_is_an_idea_before_an_entity_exists() {
        let database = Database::open_in_memory().unwrap();
        let now = Utc::now().timestamp();
        database
            .with_connection(|connection| {
                connection.execute(
                    "INSERT INTO universe_companies(id,symbol,name_en,sector,wiki_en,news_query)
                     VALUES('universe-a','1001','Universe Alpha','Materials','Universe_Alpha','Universe Alpha')",
                    [],
                )?;
                connection.execute(
                    "INSERT INTO trend_signals(
                       universe_id,signal,window_end,value,baseline,ratio,snapshot_sha256,source,detail
                     ) VALUES(
                       'universe-a','news_volume',?1,'14','5','2.8','snapshot','gdelt_doc',
                       'News coverage 2.8× its 90-day average this week.'
                     )",
                    [now],
                )?;
                connection.execute(
                    "INSERT INTO trend_articles(
                       universe_id,window_end,rank,url,title,domain,source_country,
                       published_at,snapshot_sha256,retrieved_at
                     ) VALUES(
                       'universe-a',?1,1,'https://example.com/news','Universe Alpha results',
                       'example.com','Saudi Arabia',?1,'article-snapshot',?1
                     )",
                    [now],
                )?;
                Ok(())
            })
            .unwrap();
        let model = start_model(&database, false, 0).unwrap();
        let idea = model
            .ideas
            .ideas
            .iter()
            .find_map(|tile| match tile {
                IdeaTile::Idea { idea } if idea.entity.id == "universe-a" => Some(idea),
                _ => None,
            })
            .unwrap();
        assert_eq!(idea.primary.label, "See the news");
        assert!(matches!(
            idea.primary.action,
            FollowUpAction::Open {
                surface: Surface::NewsList { .. }
            }
        ));
        let entities_before = database
            .with_connection(|connection| {
                connection.query_row(
                    "SELECT count(*) FROM entities WHERE id='universe-a'",
                    [],
                    |row| row.get::<_, u32>(0),
                )
            })
            .unwrap();
        assert_eq!(entities_before, 0);
        record_event(&database, "idea-a", Some("universe-a"), "opened").unwrap();
        let entities_after = database
            .with_connection(|connection| {
                connection.query_row(
                    "SELECT count(*) FROM entities WHERE id='universe-a'",
                    [],
                    |row| row.get::<_, u32>(0),
                )
            })
            .unwrap();
        assert_eq!(entities_after, 1);
    }

    #[test]
    fn local_alias_merges_local_history_with_the_canonical_universe_trend() {
        let database = Database::open_in_memory().unwrap();
        let now = Utc::now().timestamp();
        database
            .with_connection(|connection| {
                connection.execute(
                    "INSERT INTO universe_companies(id,symbol,name_en,sector,news_query)
                     VALUES('WIKIDATA:Q1','1001','Canonical Alpha','Banks','Canonical Alpha')",
                    [],
                )?;
                connection.execute(
                    "INSERT INTO universe_company_aliases(namespace,value,universe_id,observed_at)
                     VALUES('local_company_id','local-17','WIKIDATA:Q1',?1)",
                    [now],
                )?;
                connection.execute(
                    "INSERT INTO entities(id,kind,canonical_name,aliases,external_ids,in_portfolio)
                     VALUES('local-17','company','Local Alpha','[]',
                       json_object('sector','Banks','tadawul_symbol','1001'),1)",
                    [],
                )?;
                connection.execute(
                    "INSERT INTO interest_events(id,entity_id,kind,weight,at)
                     VALUES('local-history','local-17','report_generated','1',?1)",
                    [now],
                )?;
                connection.execute(
                    "INSERT INTO trend_signals(
                       universe_id,signal,window_end,value,baseline,ratio,snapshot_sha256,source,detail
                     ) VALUES(
                       'WIKIDATA:Q1','news_volume',?1,'14','5','2.8','alias-snapshot','gdelt_doc',
                       'News coverage 2.8× its 90-day average this week.'
                     )",
                    [now],
                )?;
                Ok(())
            })
            .unwrap();

        let rows = candidates(&database, now).unwrap();
        let matches = rows
            .iter()
            .filter(|candidate| candidate.entity.symbol.as_deref() == Some("1001"))
            .collect::<Vec<_>>();
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].entity.id, "local-17");
        assert_eq!(matches[0].entity.name, "Local Alpha");
        assert!(matches[0].trend > Decimal::ZERO);
        assert!(matches[0].personal > Decimal::ZERO);
    }
}
