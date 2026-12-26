use super::{
    connector::{Connector, ConnectorError, FetchPlan, RawPayload, SourceQuery},
    http::HttpClient,
};
use crate::{
    contracts::{CheckFamily, CheckResult, CheckResultDraft, CheckSubject, FactClaim, Verdict},
    index::database::Database,
    models::store,
};
use chrono::Utc;
use rusqlite::params;
use serde::Serialize;
use tokio_util::sync::CancellationToken;
use ts_rs::TS;

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SourceSyncResult {
    pub source_id: String,
    pub claim_count: u32,
    pub cache_hit: bool,
    pub check: CheckResult,
}

fn result(source: &str, count: u32, hit: bool, reason: Option<String>) -> SourceSyncResult {
    let verdict = if reason.is_some() {
        Verdict::NotChecked
    } else {
        Verdict::Confirmed
    };
    SourceSyncResult {
        source_id: source.into(),
        claim_count: count,
        cache_hit: hit,
        check: CheckResult::new(CheckResultDraft {
            check_id: "source_sync".into(),
            check_version: "1".into(),
            family: CheckFamily::Freshness,
            subject: CheckSubject {
                label: source.into(),
                ..Default::default()
            },
            verdict,
            expected: None,
            observed: Some(count.to_string()),
            delta: None,
            tolerance: None,
            citations: vec![],
            not_checked_reason: reason,
            severity: None,
            duration_ms: 0,
            route: format!("sources/{source}/sync"),
        })
        .expect("sync result satisfies verdict invariant"),
    }
}

pub fn failure(
    database: &Database,
    source: &str,
    key: &str,
    reason: &str,
) -> Result<(), ConnectorError> {
    database.with_connection(|connection| {
        connection.execute("INSERT INTO source_failures(source_id,cache_key,reason,observed_at) VALUES(?1,?2,?3,?4) ON CONFLICT(source_id,cache_key) DO UPDATE SET reason=excluded.reason,observed_at=excluded.observed_at",params![source,key,reason,Utc::now().timestamp()])?;
        connection.execute("UPDATE sources SET last_error=?2 WHERE id=?1",params![source,reason])?;
        Ok(())
    }).map_err(|e|ConnectorError::Storage(e.to_string()))
}

/// Cache and claims commit together, only after normalization succeeds. Bad raw
/// responses cannot replace the last usable cache or deactivate good claims.
pub fn persist(
    database: &Database,
    connector: &dyn Connector,
    plan: &FetchPlan,
    raw: &RawPayload,
    claims: &[FactClaim],
) -> Result<(), ConnectorError> {
    if claims.is_empty() {
        return Err(ConnectorError::ShapeDrift(
            "source returned no canonical claims".into(),
        ));
    }
    database
        .with_connection(|connection| {
            let tx = connection.transaction()?;
            let as_of = claims
                .iter()
                .map(|c| c.record_as_of.timestamp())
                .max()
                .unwrap();
            persist_snapshot(&tx, connector, plan, raw, claims, as_of)?;
            refresh_source(&tx, connector.source_id(), raw.fetched_at.timestamp())?;
            record_refresh(&tx, connector.source_id(), plan, raw, as_of)?;
            tx.commit()
        })
        .map_err(|e| ConnectorError::Storage(e.to_string()))
}

/// The caller has validated every page before entering one transaction. Empty
/// pages are permitted only here, where the provider's collection count is known.
pub(super) fn persist_snapshot(
    tx: &rusqlite::Connection,
    connector: &dyn Connector,
    plan: &FetchPlan,
    raw: &RawPayload,
    claims: &[FactClaim],
    as_of: i64,
) -> rusqlite::Result<()> {
    super::http::verify_payload(raw)
        .map_err(|e| rusqlite::Error::InvalidParameterName(e.to_string()))?;
    tx.execute("INSERT INTO response_cache(source_id,cache_key,payload,content_hash,etag,content_type,fetched_at,record_as_of) VALUES(?1,?2,?3,?4,?5,?6,?7,?8) ON CONFLICT(source_id,cache_key) DO UPDATE SET payload=excluded.payload,content_hash=excluded.content_hash,etag=excluded.etag,content_type=excluded.content_type,fetched_at=excluded.fetched_at,record_as_of=excluded.record_as_of",params![connector.source_id(),plan.cache_key,raw.bytes,raw.content_hash,raw.etag,raw.content_type,raw.fetched_at.timestamp(),as_of])?;
    tx.execute(
        "INSERT OR IGNORE INTO opendata_snapshots(sha256,connector_id,url,status,content_type,byte_len,payload,retrieved_at) VALUES(?1,?2,?3,NULL,?4,?5,?6,?7)",
        params![raw.content_hash, connector.source_id(), raw.url, raw.content_type, raw.bytes.len() as i64, raw.bytes, raw.fetched_at.timestamp()],
    )?;
    let document_id = format!("{}:{}", connector.source_id(), raw.content_hash);
    tx.execute("INSERT INTO documents(id,source,content_hash,etag,fetched_at,indexed_at,stale,source_url) VALUES(?1,'public',?2,?3,?4,?4,?5,?6) ON CONFLICT(id) DO UPDATE SET etag=excluded.etag,fetched_at=excluded.fetched_at,stale=excluded.stale",params![document_id,raw.content_hash,raw.etag,raw.fetched_at.timestamp(),raw.warning.is_some(),raw.url])?;
    // A successful endpoint snapshot replaces that endpoint's observations.
    // Keep immutable revisions/check snapshots, and retain older daily FX
    // periods because they are needed for dated currency comparisons.
    let periods =
        serde_json::to_string(&claims.iter().map(|claim| &claim.period).collect::<Vec<_>>())
            .map_err(store::json_error)?;
    tx.execute("UPDATE fact_claims SET active=0 WHERE source_id=?1 AND json_extract(extra_json,'$.source_url')=?2 AND (?1<>'ecb_fx' OR period IN (SELECT value FROM json_each(?3)))",params![connector.source_id(),raw.url,periods])?;
    tx.execute("DELETE FROM edges WHERE source_id=?1 AND json_extract(citation,'$.document_id') IN (SELECT id FROM documents WHERE source_url=?2)",params![connector.source_id(),raw.url])?;
    for claim in claims {
        if claim.source_id != connector.source_id()
            || !connector.produces().contains(&claim.model_id.as_str())
            || claim.citation.document_id != document_id
        {
            return Err(rusqlite::Error::InvalidParameterName(
                "connector violated declared source, model, or document identity".into(),
            ));
        }
        let name = claim
            .extra
            .get("entity_name")
            .map(String::as_str)
            .unwrap_or(&claim.entity_id);
        tx.execute("INSERT INTO entities(id,kind,canonical_name,in_portfolio,origin) VALUES(?1,'company',?2,0,?3) ON CONFLICT(id) DO UPDATE SET canonical_name=CASE WHEN excluded.canonical_name=excluded.id THEN entities.canonical_name ELSE excluded.canonical_name END",params![claim.entity_id,name,claim.source_id])?;
        store::persist_claim(&tx, claim)?;
        tx.execute(
            "INSERT OR IGNORE INTO opendata_records(id,connector_id,kind,entity_id,subject,metric,period,value,unit,provenance_json,snapshot_sha256,created_at) VALUES(?1,?2,'fact',?3,?3,?4,?5,?6,?7,?8,?9,?10)",
            params![claim.id, claim.source_id, claim.entity_id, claim.model_id, claim.period, claim.value, claim.unit, serde_json::to_string(&claim.extra).map_err(store::json_error)?, raw.content_hash, raw.fetched_at.timestamp()],
        )?;
        if let Some(scheme) = match claim.model_id.as_str() {
            "entity.lei" => Some("lei"),
            "entity.wikidata" => Some("wikidata"),
            _ => None,
        } {
            tx.execute(
                "INSERT OR IGNORE INTO entity_identifiers(entity_id,scheme,value,source,confidence,reviewed,created_at) VALUES(?1,?2,?3,?4,'1.0',0,?5)",
                params![claim.entity_id, scheme, claim.value, claim.source_id, raw.fetched_at.timestamp()],
            )?;
        }
        if matches!(
            claim.model_id.as_str(),
            "entity.parent" | "entity.ultimate_parent"
        ) {
            tx.execute("INSERT INTO entities(id,kind,canonical_name,in_portfolio,origin) VALUES(?1,'company',?1,0,?2) ON CONFLICT(id) DO NOTHING",params![claim.value,claim.source_id])?;
            tx.execute("INSERT OR IGNORE INTO edges(src,dst,kind,source_id,record_as_of,citation) VALUES(?1,?2,?3,?4,?5,?6)",params![claim.entity_id,claim.value,claim.model_id,claim.source_id,claim.record_as_of.timestamp(),serde_json::to_string(&claim.citation).map_err(store::json_error)?])?;
        }
        if let Some(aliases) = claim.extra.get("aliases") {
            let aliases: Vec<String> = serde_json::from_str(aliases).map_err(store::json_error)?;
            for alias in aliases {
                tx.execute("INSERT OR IGNORE INTO entity_alias_candidates(id,entity_id,alias,source_id,citation) SELECT ?1,?2,?3,?4,?5 WHERE NOT EXISTS(SELECT 1 FROM entity_alias_candidates WHERE entity_id=?2 AND alias=?3 AND source_id=?4)",params![format!("{}:{}:{alias}",claim.source_id,claim.entity_id),claim.entity_id,alias,claim.source_id,serde_json::to_string(&claim.citation).map_err(store::json_error)?])?;
            }
        }
    }
    Ok(())
}

pub(super) fn record_refresh(
    tx: &rusqlite::Connection,
    source: &str,
    plan: &FetchPlan,
    raw: &RawPayload,
    as_of: i64,
) -> rusqlite::Result<()> {
    if let Some(reason) = &raw.warning {
        tx.execute("INSERT INTO source_failures(source_id,cache_key,reason,observed_at) VALUES(?1,?2,?3,?4) ON CONFLICT(source_id,cache_key) DO UPDATE SET reason=excluded.reason,observed_at=excluded.observed_at",params![source,plan.cache_key,reason,Utc::now().timestamp()])?;
    } else {
        tx.execute(
            "DELETE FROM source_failures WHERE source_id=?1 AND cache_key=?2",
            params![source, plan.cache_key],
        )?;
    }
    tx.execute("UPDATE sources SET last_as_of=CASE WHEN ?1='ecb_fx' THEN MAX(COALESCE(last_as_of,?2),?2) ELSE ?2 END,last_success_at=CASE WHEN ?4 IS NULL THEN ?3 ELSE last_success_at END,last_error=(SELECT reason FROM source_failures WHERE source_id=?1 ORDER BY observed_at DESC LIMIT 1) WHERE id=?1",params![source,as_of,raw.fetched_at.timestamp(),raw.warning])?;
    Ok(())
}

pub(super) fn refresh_source(
    tx: &rusqlite::Connection,
    source: &str,
    fetched_at: i64,
) -> rusqlite::Result<()> {
    tx.execute(
        "DELETE FROM source_coverage WHERE source_id=?1 AND entity_id IS NOT NULL",
        [source],
    )?;
    tx.execute("INSERT INTO source_coverage(source_id,model_id,entity_id,observed_at,claim_count) SELECT source_id,model_id,entity_id,MAX(record_as_of),COUNT(*) FROM fact_claims WHERE source_id=?1 AND active=1 GROUP BY source_id,model_id,entity_id", [source])?;
    store::refresh_resolutions(tx, fetched_at)
}

pub async fn run(
    database: &Database,
    http: &HttpClient,
    connector: &dyn Connector,
    query: &SourceQuery,
    cancel: &CancellationToken,
) -> Result<SourceSyncResult, ConnectorError> {
    let plan = match connector.plan(query) {
        Ok(plan) => plan,
        Err(error) => {
            failure(
                database,
                connector.source_id(),
                query.entity.as_deref().unwrap_or("default"),
                &error.to_string(),
            )?;
            return Ok(result(
                connector.source_id(),
                0,
                false,
                Some(error.to_string()),
            ));
        }
    };
    let raw = match http
        .gather(
            connector.source_id(),
            &plan,
            connector.minimum_interval(),
            cancel,
        )
        .await
    {
        Ok(raw) => raw,
        Err(ConnectorError::Cancelled) => return Err(ConnectorError::Cancelled),
        Err(error) => {
            failure(
                database,
                connector.source_id(),
                &plan.cache_key,
                &error.to_string(),
            )?;
            return Ok(result(
                connector.source_id(),
                0,
                false,
                Some(error.to_string()),
            ));
        }
    };
    if connector.source_id() == "gleif" {
        return match super::gleif_collection::gather(http, query, plan.clone(), raw, cancel).await {
            Ok(collection) => {
                collection.persist(database)?;
                Ok(result(
                    "gleif",
                    collection.count,
                    collection.cache_hit,
                    collection.warning,
                ))
            }
            Err(_) if cancel.is_cancelled() => Err(ConnectorError::Cancelled),
            Err(error) => {
                failure(database, "gleif", &plan.cache_key, &error.to_string())?;
                if matches!(error, ConnectorError::ShapeDrift(_)) {
                    database.with_connection(|c|c.execute("INSERT INTO fetch_log(id,source_id,url_host,requested_at,bytes,cache_hit,outcome,error_code) VALUES(?1,'gleif','api.gleif.org',?2,0,0,'drift','collection')",params![uuid::Uuid::new_v4().to_string(),Utc::now().timestamp()])).map_err(|e|ConnectorError::Storage(e.to_string()))?;
                }
                Ok(result("gleif", 0, false, Some(error.to_string())))
            }
        };
    }
    if cancel.is_cancelled() { return Err(ConnectorError::Cancelled); }
    match connector.normalise(&raw, raw.fetched_at) {
        _ if cancel.is_cancelled() => Err(ConnectorError::Cancelled),
        Ok(claims) => {
            persist(database, connector, &plan, &raw, &claims)?;
            Ok(result(
                connector.source_id(),
                claims.len() as u32,
                raw.cache_hit,
                raw.warning,
            ))
        }
        Err(error) => {
            failure(
                database,
                connector.source_id(),
                &plan.cache_key,
                &error.to_string(),
            )?;
            database.with_connection(|connection|connection.execute("INSERT INTO fetch_log(id,source_id,url_host,requested_at,bytes,cache_hit,outcome,error_code) VALUES(?1,?2,?3,?4,?5,?6,'drift','normalization')",params![uuid::Uuid::new_v4().to_string(),connector.source_id(),plan.url.host_str(),Utc::now().timestamp(),raw.bytes.len() as i64,raw.cache_hit]).map(|_|())).map_err(|e|ConnectorError::Storage(e.to_string()))?;
            Ok(result(
                connector.source_id(),
                0,
                raw.cache_hit,
                Some(error.to_string()),
            ))
        }
    }
}

pub async fn run_source(
    database: &Database,
    http: &HttpClient,
    source: &str,
    query: &SourceQuery,
    cancel: &CancellationToken,
) -> Result<SourceSyncResult, ConnectorError> {
    if !matches!(source, "ecb_fx" | "worldbank" | "imf" | "wikimedia_pageviews")
        && (query.start_date.is_some() || query.end_date.is_some())
    {
        return Err(ConnectorError::Query(
            "This source does not accept a date range.".into(),
        ));
    }
    let connector = super::connectors::get(source)
        .ok_or_else(|| ConnectorError::Query(format!("unknown public connector {source}")))?;
    let requested_entity = query.entity.clone();
    let mut query = query.clone();
    if source == "gleif" {
        let entity = query.entity.as_deref().unwrap_or("").trim();
        let lei = entity.trim_start_matches("LEI:").to_uppercase();
        if !entity.is_empty() && !super::connectors::gleif::valid_lei(&lei) {
            let resolved = async {
                let plan = super::connectors::gleif::name_plan(&query, entity)?;
                let raw = http
                    .gather(source, &plan, connector.minimum_interval(), cancel)
                    .await?;
                let (lei, name) = super::connectors::gleif::name_lei(&raw, entity)?;
                http.save_validated_cache(source, &plan, &raw)?;
                database.with_connection(|connection| {
                    let aliases = serde_json::to_string(&vec![entity.to_owned()])
                        .map_err(store::json_error)?;
                    connection.execute(
                        "INSERT INTO entities(id,kind,canonical_name,aliases,in_portfolio,origin) VALUES(?1,'company',?2,?3,0,'gleif') ON CONFLICT(id) DO UPDATE SET aliases=(SELECT json_group_array(value) FROM (SELECT value FROM json_each(entities.aliases) UNION SELECT value FROM json_each(excluded.aliases)))",
                        params![format!("LEI:{lei}"), name, aliases],
                    ).map(|_| ())
                }).map_err(|error| ConnectorError::Storage(error.to_string()))?;
                Ok::<_, ConnectorError>(lei)
            }.await;
            match resolved {
                Err(ConnectorError::Cancelled) => return Err(ConnectorError::Cancelled),
                Ok(lei) => query.entity = Some(format!("LEI:{lei}")),
                Err(error) => {
                    failure(database, source, entity, &error.to_string())?;
                    return Ok(result(source, 0, false, Some(error.to_string())));
                }
            }
        }
    }
    if source == "sec_edgar" {
        let entity = query
            .entity
            .as_deref()
            .unwrap_or("")
            .trim_start_matches("SEC:")
            .to_uppercase();
        if !entity.is_empty()
            && !entity
                .trim_start_matches("CIK")
                .bytes()
                .all(|b| b.is_ascii_digit())
        {
            if entity.len() > 12
                || !entity
                    .bytes()
                    .all(|b| b.is_ascii_uppercase() || b == b'.' || b == b'-')
            {
                return Err(ConnectorError::Query("invalid SEC ticker".into()));
            }
            let resolved=async {
                let plan=super::connectors::sec_edgar::ticker_plan(&query)?;
                let raw=http.gather(source,&plan,connector.minimum_interval(),cancel).await?;
                let (cik,name)=super::connectors::sec_edgar::ticker_cik(&raw,&entity)?;
                http.save_validated_cache(source,&plan,&raw)?;
                database.with_connection(|connection| {
                    let aliases=serde_json::to_string(&vec![format!("SEC:{entity}")]).map_err(store::json_error)?;
                    connection.execute("INSERT INTO entities(id,kind,canonical_name,aliases,in_portfolio,origin) VALUES(?1,'company',?2,?3,0,'sec_edgar') ON CONFLICT(id) DO UPDATE SET aliases=(SELECT json_group_array(value) FROM (SELECT value FROM json_each(entities.aliases) UNION SELECT value FROM json_each(excluded.aliases)))",params![format!("SEC:{cik}"),name,aliases]).map(|_| ())
                }).map_err(|e|ConnectorError::Storage(e.to_string()))?;
                Ok::<_,ConnectorError>(cik)
            }.await;
            match resolved {
                Err(ConnectorError::Cancelled) => return Err(ConnectorError::Cancelled),
                Ok(cik) => query.entity = Some(cik),
                Err(error) => {
                    failure(database, source, &entity, &error.to_string())?;
                    return Ok(result(source, 0, false, Some(error.to_string())));
                }
            }
        }
    }
    let checked = run(database, http, connector.as_ref(), &query, cancel).await?;
    if checked.check.verdict == Verdict::Confirmed {
        database.with_connection(|connection| {
            // Clear recovered planning/identity failures as well as the request key.
            connection.execute("DELETE FROM source_failures WHERE source_id=?1 AND (cache_key='http-client' OR cache_key='default' OR cache_key=?2 OR cache_key=?3)",params![source,requested_entity.as_deref(),requested_entity.as_ref().map(|e|e.trim_start_matches("SEC:").to_string())])?;
            connection.execute("UPDATE sources SET last_error=(SELECT reason FROM source_failures WHERE source_id=?1 ORDER BY observed_at DESC LIMIT 1) WHERE id=?1",[source])?;
            Ok(())
        }).map_err(|e|ConnectorError::Storage(e.to_string()))?;
    }
    Ok(checked)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sources::{
        connector,
        connectors::ecb_fx::{EcbFx, URL},
    };
    use std::sync::Arc;
    #[test]
    fn refreshed_endpoint_retires_removed_claims_but_keeps_versions() {
        use crate::sources::connectors::sec_edgar::SecEdgar;
        let database = Database::open_reference_in_memory().unwrap();
        let query = SourceQuery {
            start_date: None,
            end_date: None,
            entity: Some("0000320193".into()),
            force_refresh: true,
            offline: true,
        };
        let plan = SecEdgar.plan(&query).unwrap();
        for value in [100, 200] {
            let payload = serde_json::json!({"cik":320193,"entityName":"Synthetic issuer","facts":{"us-gaap":{"Revenues":{"units":{"USD":[{"val":value,"start":"2025-01-01","end":"2025-12-31","accn":"synthetic-filing","filed":"2026-02-01","form":"10-K"}]}}}}});
            let raw = connector::fixture(&serde_json::to_vec(&payload).unwrap(), plan.url.as_str());
            let claims = SecEdgar.normalise(&raw, raw.fetched_at).unwrap();
            persist(&database, &SecEdgar, &plan, &raw, &claims).unwrap();
        }
        database
            .with_connection(|c| {
                let claims = store::claims(c)?;
                assert_eq!(claims.len(), 1);
                assert_eq!(claims[0].value, "200");
                assert_eq!(
                    c.query_row("SELECT COUNT(*) FROM fact_claim_versions", [], |r| r
                        .get::<_, u32>(0))?,
                    2
                );
                assert_eq!(
                    c.query_row("SELECT COUNT(*) FROM fact_claims WHERE active=0", [], |r| r
                        .get::<_, u32>(0))?,
                    1
                );
                assert_eq!(
                    c.query_row(
                        "SELECT COUNT(*) FROM resolved_facts WHERE method='unresolved'",
                        [],
                        |r| r.get::<_, u32>(0)
                    )?,
                    0
                );
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn daily_fx_refresh_preserves_prior_dates_and_retires_same_date_removals() {
        let database = Database::open_reference_in_memory().unwrap();
        let query = SourceQuery {
            start_date: None,
            end_date: None,
            entity: None,
            force_refresh: true,
            offline: true,
        };
        let original = include_str!("../../fixtures/public/ecb-daily.xml");
        for payload in [
            original.to_string(),
            original.replace("2026-09-08", "2026-09-09"),
            original
                .replace("2026-09-08", "2026-09-09")
                .replace("<Cube currency='GBP' rate='0.85740'/>", ""),
        ] {
            let raw = connector::fixture(payload.as_bytes(), URL);
            let claims = EcbFx.normalise(&raw, raw.fetched_at).unwrap();
            persist(
                &database,
                &EcbFx,
                &EcbFx.plan(&query).unwrap(),
                &raw,
                &claims,
            )
            .unwrap();
        }
        let claims = database.with_connection(|c| store::claims(c)).unwrap();
        assert!(
            claims
                .iter()
                .any(|c| c.entity_id == "FX:EUR/GBP" && c.period == "2026-09-08")
        );
        assert!(
            !claims
                .iter()
                .any(|c| c.entity_id == "FX:EUR/GBP" && c.period == "2026-09-09")
        );
    }
    #[tokio::test]
    async fn offline_replay_is_cited_and_visibly_not_checked() {
        let database = Arc::new(Database::open_reference_in_memory().unwrap());
        let raw = connector::fixture(include_bytes!("../../fixtures/public/ecb-daily.xml"), URL);
        let query = SourceQuery {
            start_date: None,
            end_date: None,
            entity: None,
            force_refresh: false,
            offline: true,
        };
        let claims = EcbFx.normalise(&raw, raw.fetched_at).unwrap();
        persist(
            &database,
            &EcbFx,
            &EcbFx.plan(&query).unwrap(),
            &raw,
            &claims,
        )
        .unwrap();
        let http = HttpClient::new(database.clone()).unwrap();
        let result = run(&database, &http, &EcbFx, &query, &CancellationToken::new())
            .await
            .unwrap();
        assert!(result.cache_hit, "{:?}", result.check.not_checked_reason);
        assert_eq!(result.claim_count, claims.len() as u32);
        assert_eq!(result.check.verdict, Verdict::NotChecked);
        assert!(
            result
                .check
                .not_checked_reason
                .as_ref()
                .unwrap()
                .contains("offline")
        );
        database
            .with_connection(|connection| {
                let mut expected = claims.clone();
                expected.sort_by(|a, b| a.id.cmp(&b.id));
                assert_eq!(store::claims(connection)?, expected);
                let count: u32 = connection.query_row(
                    "SELECT COUNT(*) FROM fetch_log WHERE cache_hit=1 AND outcome='offline'",
                    [],
                    |r| r.get(0),
                )?;
                assert_eq!(count, 1);
                Ok(())
            })
            .unwrap();
    }
}
