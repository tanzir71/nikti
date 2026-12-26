use std::collections::{BTreeMap, BTreeSet};

use chrono::{Duration, NaiveDate, Utc};
use rusqlite::params;

use crate::index::{
    database::Database,
    embedding::DeterministicLocalEmbedder,
    ingest::{Embedder, f32_blob},
};

use super::{
    CatalogueDataset, CatalogueSearchHit, CoverageCard, CoverageGroup, CoverageLevel, HostState,
    catalogue, reachability, register,
};

const SEARCH_LIMIT: usize = 50;

pub fn search(
    database: &Database,
    query: &str,
    limit: usize,
) -> Result<Vec<CatalogueSearchHit>, String> {
    let normalized = normalize(query);
    if normalized.is_empty() {
        return Ok(Vec::new());
    }
    let terms = normalized
        .split_whitespace()
        .filter(|term| term.chars().count() > 1)
        .take(12)
        .collect::<Vec<_>>();
    if terms.is_empty() {
        return Ok(Vec::new());
    }
    let fts_query = terms
        .iter()
        .map(|term| format!("\"{}\"*", term.replace('"', "\"\"")))
        .collect::<Vec<_>>()
        .join(" OR ");
    let query_embedding = DeterministicLocalEmbedder.embed(query)?;
    let (fts, vectors) = database
        .with_connection(|connection| {
            let fts = {
                let mut statement = connection.prepare(
                    "SELECT dataset_id,bm25(dataset_catalogue_fts) FROM dataset_catalogue_fts
                     WHERE dataset_catalogue_fts MATCH ?1 ORDER BY bm25(dataset_catalogue_fts) LIMIT ?2",
                )?;
                statement
                    .query_map(params![fts_query, SEARCH_LIMIT as i64], |row| {
                        Ok((row.get::<_, String>(0)?, row.get::<_, f64>(1)?))
                    })?
                    .collect::<Result<Vec<_>, _>>()?
            };
            let vectors = {
                let mut statement = connection.prepare(
                    "SELECT catalogue.dataset_id,nearest.distance
                     FROM dataset_catalogue_vec nearest
                     JOIN dataset_catalogue catalogue ON catalogue.rowid=nearest.dataset_rowid
                     WHERE nearest.embedding MATCH ?1 AND k=?2
                     ORDER BY nearest.distance",
                )?;
                statement
                    .query_map(params![f32_blob(&query_embedding), SEARCH_LIMIT as i64], |row| {
                        Ok((row.get::<_, String>(0)?, row.get::<_, f64>(1)?))
                    })?
                    .collect::<Result<Vec<_>, _>>()?
            };
            Ok((fts, vectors))
        })
        .map_err(|error| error.to_string())?;

    let mut scores = BTreeMap::<String, f64>::new();
    for (rank, (id, bm25)) in fts.into_iter().enumerate() {
        let lexical = 2.0 / (1.0 + rank as f64) + 1.0 / (1.0 + bm25.abs());
        *scores.entry(id).or_default() += lexical;
    }
    for (rank, (id, distance)) in vectors.into_iter().enumerate() {
        let semantic = 1.0 / (1.0 + distance.max(0.0)) + 0.5 / (1.0 + rank as f64);
        *scores.entry(id).or_default() += semantic;
    }

    let mut hits = Vec::new();
    for (dataset_id, raw_score) in scores {
        let Some(dataset) = catalogue::get(database, &dataset_id)? else {
            continue;
        };
        if dataset.removed_at.is_some() {
            continue;
        }
        let state = dataset_host_state(database, &dataset)?;
        let mut score = raw_score;
        score *= publisher_tier(&dataset) as f64;
        score *= freshness_multiplier(&dataset);
        score *= if dataset.resources.iter().any(|resource| resource.tabular) {
            1.0
        } else {
            0.6
        };
        if matches!(dataset.level, CoverageLevel::L2 | CoverageLevel::L3) {
            score *= 1.1;
        }
        hits.push(CatalogueSearchHit {
            publisher_chain: publisher_chain(&dataset),
            dataset,
            score,
            host_state: state,
        });
    }
    hits.sort_by(|left, right| {
        right
            .score
            .total_cmp(&left.score)
            .then_with(|| left.dataset.dataset_id.cmp(&right.dataset.dataset_id))
    });
    hits.truncate(limit.clamp(1, 100));
    Ok(hits)
}

pub fn coverage_for(
    database: &Database,
    topic: &str,
    arabic: bool,
) -> Result<CoverageCard, String> {
    let hits = search(database, topic, 100)?;
    let publishers = hits
        .iter()
        .filter_map(|hit| {
            hit.dataset
                .publisher_id
                .as_deref()
                .or(hit.dataset.publisher_name_en.as_deref())
        })
        .collect::<BTreeSet<_>>();
    let mut grouped = BTreeMap::<String, Vec<CatalogueSearchHit>>::new();
    for hit in &hits {
        let category = hit.dataset.categories.first().cloned().unwrap_or_else(|| {
            if arabic {
                "أخرى".into()
            } else {
                "Other".into()
            }
        });
        grouped.entry(category).or_default().push(hit.clone());
    }
    let mut ranked_groups = grouped
        .into_iter()
        .map(|(label, mut datasets)| {
            let rank = datasets.first().map_or(0.0, |dataset| dataset.score);
            let count = datasets.len() as u32;
            datasets.truncate(3);
            (
                rank,
                CoverageGroup {
                    label,
                    count,
                    more: count.saturating_sub(datasets.len() as u32),
                    datasets,
                },
            )
        })
        .collect::<Vec<_>>();
    ranked_groups.sort_by(|left, right| right.0.total_cmp(&left.0));
    let groups = ranked_groups
        .into_iter()
        .map(|(_, group)| group)
        .take(5)
        .collect();
    let unreachable_hosts = reachability::list(database)?
        .into_iter()
        .filter(|host| {
            !matches!(host.state, HostState::Reachable | HostState::Unknown)
                && hits
                    .iter()
                    .any(|hit| dataset_hosts(&hit.dataset).contains(&host.host))
        })
        .collect();
    Ok(CoverageCard {
        topic: topic.into(),
        dataset_count: hits.len() as u32,
        publisher_count: publishers.len() as u32,
        groups,
        unreachable_hosts,
    })
}

pub fn publisher_chain(dataset: &CatalogueDataset) -> String {
    let publisher = dataset
        .publisher_name_en
        .as_deref()
        .or(dataset.publisher_id.as_deref())
        .unwrap_or("Official publisher");
    let aggregator = match dataset.source_id.as_str() {
        "odp" => Some("National Open Data Platform"),
        "datasaudi" => Some("DataSaudi"),
        "kapsarc" => Some("KAPSARC"),
        source if source == dataset.publisher_id.as_deref().unwrap_or_default() => None,
        _ => None,
    };
    aggregator.map_or_else(|| publisher.into(), |via| format!("{publisher} via {via}"))
}

fn publisher_tier(dataset: &CatalogueDataset) -> f32 {
    let official = dataset.publisher_id.as_deref().is_some_and(|id| {
        register::entries()
            .iter()
            .any(|entry| entry.id == id && entry.kind != "commercial")
    });
    match (official, dataset.source_id.as_str()) {
        (true, "nsdp" | "gastat_pubs" | "sama_portal" | "cma_odl") => 1.0,
        (true, _) => 0.9,
        _ => 0.7,
    }
}

fn freshness_multiplier(dataset: &CatalogueDataset) -> f64 {
    let Some(updated) = dataset.updated_at.as_deref() else {
        return 0.8;
    };
    let Ok(updated) = NaiveDate::parse_from_str(updated.get(..10).unwrap_or(updated), "%Y-%m-%d")
    else {
        return 0.8;
    };
    let cadence_days = match dataset.frequency.as_str() {
        "daily" => 2,
        "weekly" => 14,
        "monthly" => 62,
        "quarterly" => 186,
        "yearly" => 730,
        _ => 365,
    };
    if updated >= Utc::now().date_naive() - Duration::days(cadence_days) {
        1.0
    } else {
        0.8
    }
}

pub(crate) fn source_preference(dataset: &CatalogueDataset) -> f64 {
    publisher_tier(dataset) as f64 * freshness_multiplier(dataset)
}

fn dataset_host_state(
    database: &Database,
    dataset: &CatalogueDataset,
) -> Result<HostState, String> {
    for host in dataset_hosts(dataset) {
        if let Some(value) = reachability::get(database, &host)? {
            return Ok(value.state);
        }
    }
    Ok(HostState::Unknown)
}

fn dataset_hosts(dataset: &CatalogueDataset) -> Vec<String> {
    dataset
        .resources
        .iter()
        .filter_map(|resource| url::Url::parse(&resource.url).ok())
        .filter_map(|url| url.host_str().map(str::to_owned))
        .collect()
}

fn normalize(value: &str) -> String {
    let aliases = [
        ("mortgages", "mortgage رهن صكوك credit"),
        ("الرهن العقاري", "mortgage deeds صكوك credit"),
        ("insurance", "تأمين insurance"),
        ("تأمين", "insurance تأمين"),
    ];
    let lower = value.to_lowercase();
    let expansion = aliases
        .iter()
        .filter(|(term, _)| lower.contains(term))
        .map(|(_, expansion)| *expansion)
        .collect::<Vec<_>>()
        .join(" ");
    format!("{lower} {expansion}")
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coverage::{CatalogueResource, DatasetAccess, LicenceClass};

    #[test]
    fn bilingual_search_and_coverage_are_local_and_ranked() {
        let database = Database::open_reference_in_memory().unwrap();
        database.with_connection(|connection| connection.execute(
            "INSERT INTO opendata_snapshots(sha256,connector_id,url,status,content_type,byte_len,payload,retrieved_at,origin)
             VALUES('cat','odp','user-import://odp',NULL,'application/json',2,x'7B7D',1,'user_import')", [],
        )).unwrap();
        let now = "2026-10-05";
        let records = [
            CatalogueDataset {
                dataset_id: "odp:mortgage-deeds".into(),
                source_id: "odp".into(),
                native_id: "mortgage-deeds".into(),
                publisher_id: Some("moj".into()),
                publisher_name_en: Some("Ministry of Justice".into()),
                publisher_name_ar: Some("وزارة العدل".into()),
                title_en: Some("Mortgage deed transactions".into()),
                title_ar: Some("معاملات صكوك الرهن العقاري".into()),
                description_en: Some("Quarterly transfers and mortgages".into()),
                description_ar: None,
                categories: vec!["Justice".into()],
                tags: vec!["mortgage".into(), "deeds".into()],
                frequency: "quarterly".into(),
                time_coverage: Some("2020-2026".into()),
                updated_at: Some(now.into()),
                resources: vec![CatalogueResource {
                    id: "csv".into(),
                    name: "CSV".into(),
                    format: "csv".into(),
                    url: "https://open.data.gov.sa/resource.csv".into(),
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
                dataset_id: "kapsarc:credit".into(),
                source_id: "kapsarc".into(),
                native_id: "credit".into(),
                publisher_id: Some("sama".into()),
                publisher_name_en: Some("Saudi Central Bank (SAMA)".into()),
                publisher_name_ar: None,
                title_en: Some("Bank credit by economic activity".into()),
                title_ar: Some("الائتمان المصرفي حسب النشاط الاقتصادي".into()),
                description_en: None,
                description_ar: None,
                categories: vec!["Finance".into()],
                tags: vec!["credit".into()],
                frequency: "monthly".into(),
                time_coverage: Some("2010-2026".into()),
                updated_at: Some(now.into()),
                resources: vec![],
                licence: Some("Public Domain".into()),
                licence_class: LicenceClass::Open,
                access: DatasetAccess::ImportOnly,
                level: CoverageLevel::L1,
                first_seen_at: now.into(),
                last_seen_at: now.into(),
                removed_at: None,
            },
        ];
        catalogue::begin_sync(&database, "odp", now).unwrap();
        catalogue::persist_page(&database, "odp", "fixture", "cat", now, &records[..1]).unwrap();
        catalogue::begin_sync(&database, "kapsarc", now).unwrap();
        catalogue::persist_page(&database, "kapsarc", "fixture", "cat", now, &records[1..])
            .unwrap();
        let english = search(&database, "mortgages", 5).unwrap();
        let arabic = search(&database, "الرهن العقاري", 5).unwrap();
        assert_eq!(english[0].dataset.dataset_id, "odp:mortgage-deeds");
        assert_eq!(arabic[0].dataset.dataset_id, "odp:mortgage-deeds");
        let card = coverage_for(&database, "mortgages", false).unwrap();
        assert!(card.dataset_count >= 1);
        assert_eq!(card.groups[0].label, "Justice");
    }
}
