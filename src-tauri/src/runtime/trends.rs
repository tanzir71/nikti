//! Universe-wide public trend refresh for start-screen ideas.
//!
//! Request planning reads only `universe_companies`, never local entities,
//! history, topics, watchlists, dismissals, or idea scores. That separation is
//! the privacy boundary: two workspaces with the same universe produce the
//! same ordered URLs for the same date.
use crate::{
    index::database::Database,
    sources::{
        connector::{Connector, FetchPlan, RawPayload, SourceQuery},
        connectors::{
            gdelt_doc::{self, GdeltDoc},
            wikimedia_pageviews::{self, WikimediaPageviews},
        },
        http::HttpClient,
    },
};
use chrono::{Duration as ChronoDuration, NaiveDate};
use rusqlite::{OptionalExtension, params};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use tokio_util::sync::CancellationToken;
use ts_rs::TS;

const GDELT_SOURCE: &str = "gdelt_doc";
const WIKIMEDIA_SOURCE: &str = "wikimedia_pageviews";

#[derive(Debug, Clone, PartialEq, Eq)]
struct UniverseCompany {
    id: String,
    name_en: String,
    wiki_en: Option<String>,
    wiki_ar: Option<String>,
    news_query: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct BundledUniverseCompany {
    id: String,
    symbol: Option<String>,
    name_en: String,
    name_ar: Option<String>,
    sector: Option<String>,
    wikidata_qid: String,
    wiki_en: Option<String>,
    wiki_ar: Option<String>,
    news_query: String,
}

pub(crate) fn seed_bundled_universe(connection: &rusqlite::Connection) -> rusqlite::Result<usize> {
    let companies: Vec<BundledUniverseCompany> =
        serde_json::from_str(include_str!("../../assets/universe/tadawul.json"))
            .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
    let mut inserted = 0;
    for company in companies {
        inserted += connection.execute(
            "INSERT OR IGNORE INTO universe_companies(
               id,symbol,name_en,name_ar,sector,wikidata_qid,wiki_en,wiki_ar,news_query
             ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![
                company.id,
                company.symbol,
                company.name_en,
                company.name_ar,
                company.sector,
                company.wikidata_qid,
                company.wiki_en,
                company.wiki_ar,
                company.news_query,
            ],
        )?;
    }
    Ok(inserted)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TrendKind {
    News,
    Pageviews,
}

#[derive(Debug, Clone)]
struct PlannedTrendRequest {
    source: &'static str,
    universe_id: String,
    kind: TrendKind,
    plan: FetchPlan,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TrendRequestPreview {
    pub source: String,
    pub universe_id: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TrendRefreshSummary {
    pub state: String,
    pub completed: u32,
    pub total: u32,
    pub signals_written: u32,
    pub articles_written: u32,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TrendArticle {
    pub url: String,
    pub title: String,
    pub domain: Option<String>,
    pub source_country: Option<String>,
    pub published_at: Option<i64>,
    pub source: String,
    pub snapshot_sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ComputedSignal {
    signal: &'static str,
    value: Decimal,
    baseline: Decimal,
    ratio: Decimal,
    detail: String,
}

fn load_universe(database: &Database) -> Result<Vec<UniverseCompany>, String> {
    database
        .with_connection(|connection| {
            let mut statement = connection.prepare(
                "SELECT id,name_en,wiki_en,wiki_ar,news_query
                 FROM universe_companies
                 ORDER BY id COLLATE BINARY",
            )?;
            statement
                .query_map([], |row| {
                    Ok(UniverseCompany {
                        id: row.get(0)?,
                        name_en: row.get(1)?,
                        wiki_en: row.get(2)?,
                        wiki_ar: row.get(3)?,
                        news_query: row.get(4)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|error| error.to_string())
}

fn query(
    entity: String,
    start_date: Option<String>,
    end_date: Option<String>,
    force_refresh: bool,
    offline: bool,
) -> SourceQuery {
    SourceQuery {
        entity: Some(entity),
        start_date,
        end_date,
        force_refresh,
        offline,
    }
}

fn planned_sequence(
    database: &Database,
    window_end: NaiveDate,
    force_refresh: bool,
    offline: bool,
) -> Result<Vec<PlannedTrendRequest>, String> {
    let companies = load_universe(database)?;
    let mut requests = Vec::new();

    // Keep source passes and company order stable. Pageviews runs first so a
    // GDELT throttle cannot starve the other public signal family. Nothing
    // below reads a history-derived table.
    let start = window_end - ChronoDuration::days(62);
    for company in &companies {
        let (language, article) = match company
            .wiki_en
            .as_deref()
            .filter(|value| !value.trim().is_empty())
        {
            Some(article) => ("en", article),
            None => match company
                .wiki_ar
                .as_deref()
                .filter(|value| !value.trim().is_empty())
            {
                Some(article) => ("ar", article),
                None => continue,
            },
        };
        let query = query(
            format!("{language}:{article}"),
            Some(start.format("%Y%m%d").to_string()),
            Some(window_end.format("%Y%m%d").to_string()),
            force_refresh,
            offline,
        );
        requests.push(PlannedTrendRequest {
            source: WIKIMEDIA_SOURCE,
            universe_id: company.id.clone(),
            kind: TrendKind::Pageviews,
            plan: WikimediaPageviews
                .plan(&query)
                .map_err(|error| error.to_string())?,
        });
    }
    for company in &companies {
        let news_query = company
            .news_query
            .as_deref()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or(&company.name_en);
        let query = query(news_query.into(), None, None, force_refresh, offline);
        requests.push(PlannedTrendRequest {
            source: GDELT_SOURCE,
            universe_id: company.id.clone(),
            kind: TrendKind::News,
            plan: GdeltDoc.plan(&query).map_err(|error| error.to_string())?,
        });
    }
    Ok(requests)
}

pub fn request_sequence(
    database: &Database,
    window_end: NaiveDate,
) -> Result<Vec<TrendRequestPreview>, String> {
    planned_sequence(database, window_end, false, false).map(|requests| {
        requests
            .into_iter()
            .map(|request| TrendRequestPreview {
                source: request.source.into(),
                universe_id: request.universe_id,
                url: request.plan.url.to_string(),
            })
            .collect()
    })
}

fn sequence_hash(requests: &[PlannedTrendRequest]) -> String {
    let mut digest = Sha256::new();
    for request in requests {
        digest.update(request.source.as_bytes());
        digest.update([0]);
        digest.update(request.universe_id.as_bytes());
        digest.update([0]);
        digest.update(request.plan.url.as_str().as_bytes());
        digest.update([0xff]);
    }
    hex::encode(digest.finalize())
}

fn weekly_total(values: &BTreeMap<NaiveDate, u64>, end: NaiveDate) -> u64 {
    let start = end - ChronoDuration::days(6);
    values
        .range(start..=end)
        .map(|(_, value)| *value)
        .fold(0u64, u64::saturating_add)
}

fn median(mut values: Vec<u64>) -> Decimal {
    values.sort_unstable();
    match values.len() {
        0 => Decimal::ZERO,
        length if length % 2 == 1 => Decimal::from(values[length / 2]),
        length => {
            (Decimal::from(values[length / 2 - 1]) + Decimal::from(values[length / 2]))
                / Decimal::from(2u32)
        }
    }
}

fn compute_signal(
    values: BTreeMap<NaiveDate, u64>,
    window_end: NaiveDate,
    baseline_weeks: i64,
    volume_floor: u64,
    signal: &'static str,
) -> Option<ComputedSignal> {
    let current = weekly_total(&values, window_end);
    if current < volume_floor {
        return None;
    }
    let baseline = median(
        (1..=baseline_weeks)
            .map(|week| weekly_total(&values, window_end - ChronoDuration::days(7 * week)))
            .collect(),
    );
    let denominator = baseline.max(Decimal::ONE);
    let ratio = Decimal::from(current) / denominator;
    if ratio <= Decimal::ONE {
        return None;
    }
    let label = format!("{:.1}", ratio.round_dp(1));
    let detail = match signal {
        "news_volume" => format!("News coverage {label}× its 90-day average this week."),
        "pageviews" => format!("Wikipedia views {label}× usual this week."),
        _ => format!("Public attention measured {label}× its recent baseline."),
    };
    Some(ComputedSignal {
        signal,
        value: Decimal::from(current),
        baseline,
        ratio,
        detail,
    })
}

fn signal_from_payload(
    kind: TrendKind,
    raw: &RawPayload,
    window_end: NaiveDate,
) -> Result<Option<ComputedSignal>, String> {
    match kind {
        TrendKind::News => {
            let values = gdelt_doc::daily_volumes(raw)
                .map_err(|error| error.to_string())?
                .into_iter()
                .map(|row| (row.date, row.articles))
                .collect();
            Ok(compute_signal(values, window_end, 12, 5, "news_volume"))
        }
        TrendKind::Pageviews => {
            let values = wikimedia_pageviews::daily_views(raw)
                .map_err(|error| error.to_string())?
                .into_iter()
                .map(|row| (row.date, row.views))
                .collect();
            Ok(compute_signal(values, window_end, 8, 300, "pageviews"))
        }
    }
}

fn save_signal(
    database: &Database,
    request: &PlannedTrendRequest,
    signal: &ComputedSignal,
    window_end: i64,
    snapshot_sha256: &str,
) -> Result<bool, String> {
    database
        .with_connection(|connection| {
            connection.execute(
                "INSERT OR IGNORE INTO trend_signals(
                   universe_id,signal,window_end,value,baseline,ratio,snapshot_sha256,source,detail
                 ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
                params![
                    request.universe_id,
                    signal.signal,
                    window_end,
                    signal.value.normalize().to_string(),
                    signal.baseline.normalize().to_string(),
                    signal.ratio.normalize().to_string(),
                    snapshot_sha256,
                    request.source,
                    signal.detail,
                ],
            )
        })
        .map(|changed| changed > 0)
        .map_err(|error| error.to_string())
}

fn source_enabled(reference: &Database, source: &str) -> Result<bool, String> {
    reference
        .with_connection(|connection| {
            connection
                .query_row(
                    "SELECT enabled FROM source_preferences WHERE connector_id=?1",
                    [source],
                    |row| row.get::<_, bool>(0),
                )
                .optional()
        })
        .map(|value| value.unwrap_or(true))
        .map_err(|error| error.to_string())
}

fn top_news_companies(
    database: &Database,
    window_end: i64,
) -> Result<Vec<UniverseCompany>, String> {
    database
        .with_connection(|connection| {
            let mut statement = connection.prepare(
                "WITH ranked AS (
                   SELECT universe_id,ratio,rowid,
                     row_number() OVER(PARTITION BY universe_id ORDER BY rowid DESC) AS recency
                   FROM trend_signals
                   WHERE signal='news_volume' AND source=?1 AND window_end=?2
                 )
                 SELECT universe.id,universe.name_en,universe.wiki_en,universe.wiki_ar,
                   universe.news_query
                 FROM ranked
                 JOIN universe_companies universe ON universe.id=ranked.universe_id
                 WHERE ranked.recency=1
                 ORDER BY CAST(ranked.ratio AS REAL) DESC,universe.id COLLATE BINARY
                 LIMIT 20",
            )?;
            statement
                .query_map(params![GDELT_SOURCE, window_end], |row| {
                    Ok(UniverseCompany {
                        id: row.get(0)?,
                        name_en: row.get(1)?,
                        wiki_en: row.get(2)?,
                        wiki_ar: row.get(3)?,
                        news_query: row.get(4)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|error| error.to_string())
}

fn save_articles(
    database: &Database,
    universe_id: &str,
    window_end: i64,
    raw: &RawPayload,
    articles: &[gdelt_doc::Article],
) -> Result<u32, String> {
    database
        .with_connection(|connection| {
            let transaction = connection.transaction()?;
            let mut inserted = 0u32;
            for (index, article) in articles.iter().enumerate() {
                inserted += transaction.execute(
                    "INSERT OR IGNORE INTO trend_articles(
                       universe_id,window_end,rank,url,title,domain,source_country,
                       published_at,snapshot_sha256,retrieved_at
                     ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
                    params![
                        universe_id,
                        window_end,
                        index as i64 + 1,
                        article.url,
                        article.title,
                        article.domain,
                        article.source_country,
                        article.published_at,
                        raw.content_hash,
                        raw.fetched_at.timestamp(),
                    ],
                )? as u32;
            }
            transaction.commit()?;
            Ok(inserted)
        })
        .map_err(|error| error.to_string())
}

async fn refresh_article_lists(
    database: &Database,
    http: &HttpClient,
    window_end: i64,
    force: bool,
    offline: bool,
    cancel: &CancellationToken,
) -> (u32, Option<String>) {
    let companies = match top_news_companies(database, window_end) {
        Ok(companies) => companies,
        Err(error) => return (0, Some(error)),
    };
    let mut inserted = 0u32;
    let mut last_error = None;
    for company in companies {
        if cancel.is_cancelled() {
            return (inserted, Some("cancelled".into()));
        }
        let entity = company
            .news_query
            .as_deref()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or(&company.name_en)
            .to_owned();
        let source_query = query(entity, None, None, force, offline);
        let plan = match gdelt_doc::article_list_plan(&source_query) {
            Ok(plan) => plan,
            Err(error) => {
                last_error = Some(error.to_string());
                continue;
            }
        };
        let raw = match http
            .gather(GDELT_SOURCE, &plan, GdeltDoc.minimum_interval(), cancel)
            .await
        {
            Ok(raw) => raw,
            Err(error) => {
                last_error = Some(error.to_string());
                continue;
            }
        };
        let articles = match gdelt_doc::articles(&raw) {
            Ok(articles) => articles,
            Err(error) => {
                last_error = Some(error.to_string());
                continue;
            }
        };
        if let Err(error) = http.save_validated_cache(GDELT_SOURCE, &plan, &raw) {
            last_error = Some(error.to_string());
            continue;
        }
        match save_articles(database, &company.id, window_end, &raw, &articles) {
            Ok(count) => inserted = inserted.saturating_add(count),
            Err(error) => last_error = Some(error),
        }
    }
    (inserted, last_error)
}

pub fn list_articles(database: &Database, universe_id: &str) -> Result<Vec<TrendArticle>, String> {
    database
        .with_connection(|connection| {
            let mut statement = connection.prepare(
                "WITH latest AS (
                   SELECT snapshot_sha256
                   FROM trend_articles
                   WHERE universe_id=?1
                   ORDER BY window_end DESC,retrieved_at DESC,snapshot_sha256 DESC
                   LIMIT 1
                 )
                 SELECT url,title,domain,source_country,published_at,snapshot_sha256
                 FROM trend_articles
                 WHERE universe_id=?1
                   AND snapshot_sha256=(SELECT snapshot_sha256 FROM latest)
                 ORDER BY rank
                 LIMIT 10",
            )?;
            statement
                .query_map([universe_id], |row| {
                    Ok(TrendArticle {
                        url: row.get(0)?,
                        title: row.get(1)?,
                        domain: row.get(2)?,
                        source_country: row.get(3)?,
                        published_at: row.get(4)?,
                        source: "GDELT DOC 2.0".into(),
                        snapshot_sha256: row.get(5)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|error| error.to_string())
}

fn resume_index(
    database: &Database,
    window_end: i64,
    hash: &str,
    count: usize,
    force: bool,
) -> Result<usize, String> {
    let existing = database
        .with_connection(|connection| {
            connection
                .query_row(
                    "SELECT window_end,sequence_sha256,next_index,state
                     FROM trend_refresh_state WHERE id=1",
                    [],
                    |row| {
                        Ok((
                            row.get::<_, i64>(0)?,
                            row.get::<_, String>(1)?,
                            row.get::<_, i64>(2)?,
                            row.get::<_, String>(3)?,
                        ))
                    },
                )
                .optional()
        })
        .map_err(|error| error.to_string())?;
    let start = if !force {
        existing
            .filter(|(stored_end, stored_hash, _, _)| {
                *stored_end == window_end && stored_hash == hash
            })
            .map(|(_, _, next, state)| {
                if state == "complete" {
                    count
                } else {
                    usize::try_from(next).unwrap_or_default().min(count)
                }
            })
            .unwrap_or_default()
    } else {
        0
    };
    database
        .with_connection(|connection| {
            connection.execute(
                "INSERT INTO trend_refresh_state(
                   id,window_end,sequence_sha256,next_index,request_count,state,last_error,updated_at
                 ) VALUES(1,?1,?2,?3,?4,?5,NULL,unixepoch())
                 ON CONFLICT(id) DO UPDATE SET
                   window_end=excluded.window_end,
                   sequence_sha256=excluded.sequence_sha256,
                   next_index=excluded.next_index,
                   request_count=excluded.request_count,
                   state=excluded.state,
                   last_error=NULL,
                   updated_at=excluded.updated_at",
                params![
                    window_end,
                    hash,
                    start as i64,
                    count as i64,
                    if start == count { "complete" } else { "running" },
                ],
            )?;
            Ok(())
        })
        .map_err(|error| error.to_string())?;
    Ok(start)
}

fn save_progress(
    database: &Database,
    next_index: usize,
    state: &str,
    error: Option<&str>,
) -> Result<(), String> {
    database
        .with_connection(|connection| {
            connection.execute(
                "UPDATE trend_refresh_state
                 SET next_index=?1,state=?2,last_error=?3,updated_at=unixepoch()
                 WHERE id=1",
                params![next_index as i64, state, error],
            )?;
            Ok(())
        })
        .map_err(|error| error.to_string())
}

pub async fn refresh(
    database: &Database,
    reference: &Database,
    http: &HttpClient,
    window_end: NaiveDate,
    force: bool,
    cancel: &CancellationToken,
) -> Result<TrendRefreshSummary, String> {
    let offline = crate::opendata::offline(reference)?;
    let all_requests = planned_sequence(database, window_end, force, offline)?;
    let mut requests = Vec::with_capacity(all_requests.len());
    for request in all_requests {
        if source_enabled(reference, request.source)? {
            requests.push(request);
        }
    }
    let hash = sequence_hash(&requests);
    let window_timestamp = window_end
        .and_hms_opt(0, 0, 0)
        .expect("midnight is valid")
        .and_utc()
        .timestamp();
    let start = resume_index(database, window_timestamp, &hash, requests.len(), force)?;
    let mut summary = TrendRefreshSummary {
        state: if start == requests.len() {
            "complete".into()
        } else {
            "running".into()
        },
        completed: start as u32,
        total: requests.len() as u32,
        signals_written: 0,
        articles_written: 0,
        last_error: None,
    };
    for (index, request) in requests.iter().enumerate().skip(start) {
        if cancel.is_cancelled() {
            save_progress(database, index, "paused", Some("cancelled"))?;
            summary.state = "paused".into();
            summary.last_error = Some("cancelled".into());
            return Ok(summary);
        }
        let interval = match request.kind {
            TrendKind::News => GdeltDoc.minimum_interval(),
            TrendKind::Pageviews => WikimediaPageviews.minimum_interval(),
        };
        let raw = match http
            .gather(request.source, &request.plan, interval, cancel)
            .await
        {
            Ok(raw) => raw,
            Err(error) => {
                let error = error.to_string();
                save_progress(database, index, "paused", Some(&error))?;
                summary.state = "paused".into();
                summary.last_error = Some(error);
                return Ok(summary);
            }
        };
        let signal = match signal_from_payload(request.kind, &raw, window_end) {
            Ok(signal) => signal,
            Err(error) => {
                save_progress(database, index, "paused", Some(&error))?;
                summary.state = "paused".into();
                summary.last_error = Some(error);
                return Ok(summary);
            }
        };
        http.save_validated_cache(request.source, &request.plan, &raw)
            .map_err(|error| error.to_string())?;
        if let Some(signal) = signal {
            summary.signals_written += u32::from(save_signal(
                database,
                request,
                &signal,
                window_timestamp,
                &raw.content_hash,
            )?);
        }
        summary.completed = (index + 1) as u32;
        save_progress(
            database,
            index + 1,
            if index + 1 == requests.len() {
                "complete"
            } else {
                "running"
            },
            None,
        )?;
    }
    summary.state = "complete".into();
    if source_enabled(reference, GDELT_SOURCE)? {
        let (written, error) =
            refresh_article_lists(database, http, window_timestamp, force, offline, cancel).await;
        summary.articles_written = written;
        summary.last_error = error;
    }
    if summary.signals_written > 0 || summary.articles_written > 0 {
        database
            .with_connection(|connection| {
                connection.execute("DELETE FROM start_model_cache", [])?;
                Ok(())
            })
            .map_err(|error| error.to_string())?;
        crate::runtime::follow_ups::bump_data_epoch(database)?;
    }
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seed_universe(database: &Database) {
        database
            .with_connection(|connection| {
                connection.execute("DELETE FROM universe_companies", [])?;
                for (id, name, wiki, query) in [
                    ("b", "Beta Holdings", "Beta_Holdings", "Beta Holdings KSA"),
                    ("a", "Alpha Company", "Alpha_Company", "Alpha Company"),
                ] {
                    connection.execute(
                        "INSERT INTO universe_companies(
                           id,name_en,wiki_en,news_query
                         ) VALUES(?1,?2,?3,?4)",
                        params![id, name, wiki, query],
                    )?;
                }
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn different_histories_produce_byte_identical_request_sequences() {
        let first = Database::open_in_memory().unwrap();
        let second = Database::open_in_memory().unwrap();
        seed_universe(&first);
        seed_universe(&second);
        first
            .with_connection(|connection| {
                connection.execute(
                    "INSERT INTO interest_events(id,entity_id,kind,weight,at)
                     VALUES('private-a','secret-company','report_generated','5',1)",
                    [],
                )?;
                Ok(())
            })
            .unwrap();
        second
            .with_connection(|connection| {
                connection.execute(
                    "INSERT INTO interest_events(id,entity_id,kind,weight,at)
                     VALUES('private-b','different-secret','evidence_opened','1',2)",
                    [],
                )?;
                Ok(())
            })
            .unwrap();
        let day = NaiveDate::from_ymd_opt(2026, 10, 3).unwrap();
        let left = serde_json::to_vec(&request_sequence(&first, day).unwrap()).unwrap();
        let right = serde_json::to_vec(&request_sequence(&second, day).unwrap()).unwrap();
        assert_eq!(left, right);
        let text = String::from_utf8(left).unwrap();
        assert!(!text.contains("secret-company"));
        assert!(!text.contains("different-secret"));
    }

    #[test]
    fn sequence_is_source_then_binary_universe_order() {
        let database = Database::open_in_memory().unwrap();
        seed_universe(&database);
        let requests =
            request_sequence(&database, NaiveDate::from_ymd_opt(2026, 10, 3).unwrap()).unwrap();
        assert_eq!(
            requests
                .iter()
                .map(|request| (request.source.as_str(), request.universe_id.as_str()))
                .collect::<Vec<_>>(),
            vec![
                (WIKIMEDIA_SOURCE, "a"),
                (WIKIMEDIA_SOURCE, "b"),
                (GDELT_SOURCE, "a"),
                (GDELT_SOURCE, "b"),
            ]
        );
    }

    #[test]
    fn weekly_spike_uses_the_median_and_volume_floor() {
        let end = NaiveDate::from_ymd_opt(2026, 10, 3).unwrap();
        let mut values = BTreeMap::new();
        for day in 0..91 {
            values.insert(
                end - ChronoDuration::days(day),
                if day < 7 { 10 } else { 5 },
            );
        }
        let signal = compute_signal(values, end, 12, 5, "news_volume").unwrap();
        assert_eq!(signal.value, Decimal::from(70u32));
        assert_eq!(signal.baseline, Decimal::from(35u32));
        assert_eq!(signal.ratio, Decimal::from(2u32));
        assert_eq!(
            signal.detail,
            "News coverage 2.0× its 90-day average this week."
        );

        let too_small = BTreeMap::from([(end, 4)]);
        assert!(compute_signal(too_small, end, 12, 5, "news_volume").is_none());
    }

    #[test]
    fn bundled_universe_is_nonempty_and_idempotent() {
        let database = Database::open_in_memory().unwrap();
        let (count, symbols, pageviews) = database
            .with_connection(|connection| {
                seed_bundled_universe(connection)?;
                seed_bundled_universe(connection)?;
                connection.query_row(
                    "SELECT count(*),count(symbol),count(coalesce(wiki_en,wiki_ar))
                     FROM universe_companies",
                    [],
                    |row| {
                        Ok((
                            row.get::<_, u32>(0)?,
                            row.get::<_, u32>(1)?,
                            row.get::<_, u32>(2)?,
                        ))
                    },
                )
            })
            .unwrap();
        assert!(count >= 150);
        assert!(symbols >= 150);
        assert!(pageviews >= 150);
    }

    #[test]
    fn cached_article_lists_are_cited_and_returned_in_provider_order() {
        let database = Database::open_in_memory().unwrap();
        let raw = crate::sources::connector::fixture(
            br#"{"articles":[{"url":"https://example.com/one","title":"First article","domain":"example.com","sourcecountry":"Saudi Arabia","seendate":"20261003T120000Z"},{"url":"https://example.com/two","title":"Second article","domain":"example.com"}]}"#,
            "https://api.gdeltproject.org/api/v2/doc/doc",
        );
        let articles = gdelt_doc::articles(&raw).unwrap();
        let window_end = NaiveDate::from_ymd_opt(2026, 10, 3)
            .unwrap()
            .and_hms_opt(0, 0, 0)
            .unwrap()
            .and_utc()
            .timestamp();
        assert_eq!(
            save_articles(&database, "company-a", window_end, &raw, &articles).unwrap(),
            2
        );
        let listed = list_articles(&database, "company-a").unwrap();
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].title, "First article");
        assert_eq!(listed[0].source, "GDELT DOC 2.0");
        assert_eq!(listed[0].snapshot_sha256, raw.content_hash);
        assert_eq!(listed[1].url, "https://example.com/two");
    }
}
