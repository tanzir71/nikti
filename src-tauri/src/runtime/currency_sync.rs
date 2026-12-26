//! Prepare historical ECB requests from explicit, private reporting dimensions.
//! Only quote currencies and dates leave the machine, never portfolio names.
use crate::{checks::snapshot::CheckSnapshot, models::currency, sources::connector::SourceQuery};
use std::collections::{BTreeMap, BTreeSet};
const MAX_REQUESTS: usize = 32;

pub(super) fn requests(snapshot: &CheckSnapshot) -> (Vec<SourceQuery>, Vec<String>) {
    let mut requests: BTreeMap<(chrono::NaiveDate, chrono::NaiveDate), BTreeSet<String>> =
        BTreeMap::new();
    let mut gaps = BTreeSet::new();
    let facts = &snapshot.facts;
    for (i, left) in facts.iter().enumerate() {
        for right in facts.iter().skip(i + 1).filter(|r| {
            r.entity_id == left.entity_id
                && r.model_id == left.model_id
                && r.basis == left.basis
                && r.currency != left.currency
        }) {
            for a in &left.claims {
                for b in &right.claims {
                    let origin = |c: &crate::contracts::FactClaim| {
                        c.extra
                            .get("origin_source_id")
                            .cloned()
                            .unwrap_or_else(|| c.source_id.clone())
                    };
                    if origin(a) == origin(b) {
                        continue;
                    }
                    let window = match (currency::rate_window(a), currency::rate_window(b)) {
                        (Ok(a), Ok(b)) if a == b => a,
                        (Err(reason), _) | (_, Err(reason)) if left.period == right.period => {
                            gaps.insert(format!(
                                "{} / {} / {}: {reason}",
                                left.entity_id, left.model_id, left.period
                            ));
                            continue;
                        }
                        _ => continue,
                    };
                    if window.observations.end > snapshot.as_of.date_naive() {
                        gaps.insert(format!(
                            "ECB reporting interval ends after this run: {}",
                            window.observations.end
                        ));
                        continue;
                    }
                    let currencies = requests
                        .entry((window.observations.start, window.observations.end))
                        .or_default();
                    for currency in [&a.currency, &b.currency] {
                        if currency != "EUR" {
                            currencies.insert(currency.clone());
                        }
                    }
                }
            }
        }
    }
    let mut output = Vec::new();
    // Newest reporting windows receive the bounded request budget first.
    for ((start, end), currencies) in requests.into_iter().rev() {
        if currencies.is_empty() {
            continue;
        }
        if output.len() >= MAX_REQUESTS {
            gaps.insert(format!("Historical ECB synchronization is limited to {MAX_REQUESTS} reporting windows per run; older missing rates remain NotChecked"));
            break;
        }
        output.push(SourceQuery {
            entity: Some(currencies.into_iter().collect::<Vec<_>>().join(",")),
            start_date: Some(start.to_string()),
            end_date: Some(end.to_string()),
            force_refresh: false,
            offline: false,
        });
    }
    (output, gaps.into_iter().collect())
}

pub(super) async fn synchronize(
    database: &crate::index::database::Database,
    reference: &crate::index::database::Database,
    http: &crate::sources::http::HttpClient,
    record: &super::run::PersistedRun,
    output: &mut super::run_integrity::SyncOutput,
    cancel: &tokio_util::sync::CancellationToken,
) -> Result<(), String> {
    let suite = super::run_integrity::configured_suite(record)?;
    let snapshot =
        crate::checks::snapshot::load(database, &suite.manifest().scope, chrono::Utc::now())?;
    let (queries, gaps) = requests(&snapshot);
    for gap in gaps {
        output.unavailable("ecb-history", gap);
    }
    for query in queries {
        match crate::sources::sync::run_source(reference, http, "ecb_fx", &query, cancel).await {
            Ok(result) => {
                if let Some(reason) = &result.check.not_checked_reason {
                    output.unavailable("ecb-history", reason.clone());
                }
                let mut receipt = serde_json::to_value(result).map_err(|e| e.to_string())?;
                receipt["rateWindow"] = serde_json::json!({
                    "currencies":query.entity,"start":query.start_date,"end":query.end_date
                });
                output.sources.push(receipt);
            }
            Err(error) => output.unavailable("ecb-history", error.to_string()),
        }
    }
    crate::models::reference_links::refresh(database, reference)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn check_workflow_fetches_required_history_from_cache_freezes_quotes_and_replays() {
        use crate::{
            contracts::{NewThreadInput, ThreadKind, Verdict},
            runtime::{preflight, run, run_integrity, surveillance, threads},
            sources::{
                connector::Connector,
                connectors::ecb_fx::{EcbFx, URL},
                http::HttpClient,
                sync,
            },
        };
        let db = std::sync::Arc::new(Database::open_in_memory().unwrap());
        let reference = std::sync::Arc::new(Database::open_reference_in_memory().unwrap());
        let mut raw = connector::fixture(
            b"synthetic private flow amounts",
            "https://example.test/flows",
        );
        raw.fetched_at = chrono::Utc::now();
        db.with_connection(|c|{
            c.execute("INSERT INTO entities(id,kind,canonical_name,in_portfolio) VALUES('entity','company','Synthetic issuer',1)",[])?;
            for (source,currency,value) in [("local_pdf","USD","4.6393"),("sec_edgar","GBP","3.4860412925")] {
                let claim=connector::claim(source,"entity".into(),"income_statement.revenue","2026-04-01/2026-04-08".into(),value.into(),currency.into(),Some(currency.into()),source.into(),raw.fetched_at,raw.fetched_at,&raw,BTreeMap::new());
                c.execute("INSERT INTO documents(id,source,content_hash,fetched_at) VALUES(?1,'local',?2,?3)",rusqlite::params![claim.citation.document_id,raw.content_hash,raw.fetched_at.timestamp()])?;
                store::persist_claim(c,&claim)?;
            }
            store::refresh_resolutions(c,raw.fetched_at.timestamp())
        }).unwrap();
        let mut daily =
            connector::fixture(include_bytes!("../../fixtures/public/ecb-daily.xml"), URL);
        daily.fetched_at = raw.fetched_at;
        let daily_query = SourceQuery {
            entity: Some("ALL".into()),
            start_date: None,
            end_date: None,
            force_refresh: false,
            offline: false,
        };
        sync::persist(
            &reference,
            &EcbFx,
            &EcbFx.plan(&daily_query).unwrap(),
            &daily,
            &EcbFx.normalise(&daily, daily.fetched_at).unwrap(),
        )
        .unwrap();
        let history_query = SourceQuery {
            entity: Some("GBP,USD".into()),
            start_date: Some("2026-04-01".into()),
            end_date: Some("2026-04-08".into()),
            force_refresh: false,
            offline: false,
        };
        let plan = EcbFx.plan(&history_query).unwrap();
        let mut history = connector::fixture(
            include_bytes!("../../fixtures/public/ecb-history.csv"),
            plan.url.as_str(),
        );
        history.fetched_at = raw.fetched_at;
        // Seed only a verified HTTP response: the actual workflow must gather,
        // normalize and adopt its claims before freezing the check snapshot.
        crate::opendata::set_offline(&reference, false).unwrap();
        crate::opendata::set_source_enabled(&reference, "ecb_fx", true).unwrap();
        let http = HttpClient::new(reference.clone()).unwrap();
        http.save_validated_cache("ecb_fx", &plan, &history)
            .unwrap();
        let thread = threads::create(
            &db,
            NewThreadInput {
                title: "Synthetic FX close".into(),
                kind: ThreadKind::Surveillance,
                scope: "entity".into(),
                period: None,
            },
        )
        .unwrap();
        let record = preflight::run_for_thread(&db, thread.id).unwrap();
        run_integrity::synchronize(
            db.clone(),
            Some(&reference),
            Some(&http),
            record.id,
            &tokio_util::sync::CancellationToken::new(),
        )
        .await
        .unwrap();
        let reviewed = surveillance::run_to_review(&db, record.id).unwrap();
        let checked = run_integrity::saved_check(&reviewed).unwrap().unwrap();
        let projection = checked
            .outcome
            .results
            .iter()
            .find(|c| c.check_id == "currency_normalization")
            .unwrap();
        assert_eq!(
            projection.verdict,
            Verdict::Contradicted,
            "{:?}",
            projection.not_checked_reason
        );
        assert_eq!(
            projection
                .delta
                .as_deref()
                .unwrap()
                .parse::<rust_decimal::Decimal>()
                .unwrap()
                .abs()
                .to_string(),
            "0.001"
        );
        assert_eq!(projection.citations.len(), 10);
        let snapshot: CheckSnapshot = db
            .with_connection(|c| {
                c.query_row(
                    "SELECT snapshot FROM check_runs WHERE id=?1",
                    [&checked.id],
                    |r| serde_json::from_str(&r.get::<_, String>(0)?).map_err(store::json_error),
                )
            })
            .unwrap();
        assert_eq!(snapshot.fx_rates.len(), 8);
        assert!(
            snapshot
                .fx_rates
                .iter()
                .all(|r| r.period.starts_with("2026-04"))
        );
        db.with_connection(|c| {
            c.execute(
                "UPDATE fact_claims SET value='999' WHERE model_id='fx.reference_rate'",
                [],
            )
        })
        .unwrap();
        let replay = run::replay_pinned(&db, record.id).unwrap();
        assert_eq!(
            run_integrity::saved_check(&replay)
                .unwrap()
                .unwrap()
                .outcome,
            checked.outcome
        );
    }
    use crate::{
        checks::{snapshot, suite::Scope},
        index::database::Database,
        models::store,
        sources::connector,
    };
    #[test]
    fn requests_use_only_matching_explicit_periods_and_public_currency_codes() {
        let db = Database::open_in_memory().unwrap();
        let raw = connector::fixture(
            b"synthetic private financial amounts",
            "https://example.test/private",
        );
        let mut snapshot = snapshot::load(
            &db,
            &Scope {
                portfolio: "private-entity".into(),
                periods: 4,
            },
            raw.fetched_at,
        )
        .unwrap();
        for (source, currency) in [("local_pdf", "USD"), ("sec_edgar", "GBP")] {
            let claim = connector::claim(
                source,
                "private-entity".into(),
                "income_statement.revenue",
                "2026-04-01/2026-04-08".into(),
                "100".into(),
                currency.into(),
                Some(currency.into()),
                source.into(),
                raw.fetched_at,
                raw.fetched_at,
                &raw,
                BTreeMap::new(),
            );
            snapshot
                .facts
                .push(store::resolve_group(vec![claim]).unwrap());
        }
        let (queries, gaps) = requests(&snapshot);
        assert!(gaps.is_empty());
        assert_eq!(queries.len(), 1);
        assert_eq!(queries[0].entity.as_deref(), Some("GBP,USD"));
        assert_eq!(queries[0].start_date.as_deref(), Some("2026-04-01"));
        assert!(
            !serde_json::to_string(&queries)
                .unwrap()
                .contains("private-entity")
        );
        for fact in &mut snapshot.facts {
            fact.period = "FY2026".into();
            fact.claims[0].period = fact.period.clone();
        }
        let (queries, gaps) = requests(&snapshot);
        assert!(queries.is_empty());
        assert!(gaps[0].contains("explicit start/end"));
    }
}
