use super::*;
use crate::{
    index::database::Database,
    models::store,
    sources::{
        connector::Connector,
        connectors::ecb_fx::{EcbFx, URL},
        http::HttpClient,
        sync,
    },
};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

const CSV: &[u8] = include_bytes!("../../fixtures/public/ecb-history.csv");
fn query() -> SourceQuery {
    SourceQuery {
        entity: Some("USD,GBP".into()),
        start_date: Some("2026-04-01".into()),
        end_date: Some("2026-04-08".into()),
        force_refresh: false,
        offline: false,
    }
}
fn raw(bytes: &[u8]) -> RawPayload {
    connector::fixture(bytes, plan(&query()).unwrap().url.as_str())
}
fn edit(column: &str, value: &str) -> Vec<u8> {
    let mut reader = csv::Reader::from_reader(CSV);
    let header = reader.headers().unwrap().clone();
    let index = header.iter().position(|h| h == column).unwrap();
    let mut writer = csv::Writer::from_writer(Vec::new());
    writer.write_record(&header).unwrap();
    for (i, row) in reader.records().enumerate() {
        let mut row = row.unwrap().iter().map(str::to_owned).collect::<Vec<_>>();
        if i == 0 {
            row[index] = value.into();
        }
        writer.write_record(row).unwrap();
    }
    writer.into_inner().unwrap()
}

#[test]
fn recorded_history_is_complete_exact_and_replayable_with_original_metadata() {
    let response = raw(CSV);
    let claims = EcbFx.normalise(&response, response.fetched_at).unwrap();
    assert_eq!(claims.len(), 8);
    assert_eq!(claims, normalise(&response, response.fetched_at).unwrap());
    let first = &claims[0];
    assert_eq!(first.value, "0.87113");
    assert_eq!(first.period, "2026-04-01");
    assert_eq!(first.unit.as_deref(), Some("GBP/EUR"));
    assert_eq!(first.extra["OBS_STATUS"], "A");
    assert!(first.extra.contains_key("TITLE_COMPL"));
    assert_eq!(first.extra["requested_end"], "2026-04-08");
    assert!(
        claims
            .iter()
            .all(|c| c.citation.document_id.ends_with(&response.content_hash))
    );
    assert_eq!(
        plan(&query()).unwrap().url.as_str(),
        "https://data-api.ecb.europa.eu/service/data/EXR/D.GBP+USD.EUR.SP00.A?startPeriod=2026-04-01&endPeriod=2026-04-08&format=csvdata"
    );
}

#[test]
fn target_calendar_excludes_only_publication_holidays_and_has_explicit_bounds() {
    assert_eq!(
        Window::parse("2026-04-01", "2026-04-08")
            .unwrap()
            .publication_days()
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>(),
        ["2026-04-01", "2026-04-02", "2026-04-07", "2026-04-08"]
    );
    for date in [
        "2026-01-01",
        "2026-04-03",
        "2026-04-06",
        "2026-05-01",
        "2026-12-25",
        "2027-03-26",
        "2027-03-29",
        "2028-04-14",
        "2028-04-17",
    ] {
        assert!(
            !publication_day(NaiveDate::parse_from_str(date, "%Y-%m-%d").unwrap()),
            "{date}"
        );
    }
    for date in ["2026-12-24", "2026-12-31", "2026-05-14"] {
        assert!(
            publication_day(NaiveDate::parse_from_str(date, "%Y-%m-%d").unwrap()),
            "{date}"
        );
    }
    assert_eq!(
        closing_day(NaiveDate::from_ymd_opt(2026, 4, 6).unwrap())
            .unwrap()
            .to_string(),
        "2026-04-02"
    );
    assert!(Window::parse("2000-01-01", "2000-01-03").is_err());
    assert!(Window::parse("2026-01-01", "2028-01-01").is_err());
}

#[test]
fn incomplete_drifting_duplicate_and_overprecision_history_never_normalises() {
    for (column, value) in [
        ("OBS_STATUS", "M"),
        ("CURRENCY_DENOM", "USD"),
        ("FREQ", "M"),
        ("UNIT_MULT", "6"),
        ("CURRENCY", "SAR"),
        ("TIME_PERIOD", "2026-04-03"),
        ("OBS_VALUE", "0"),
        ("OBS_VALUE", "1.00000000000000000000000000001"),
    ] {
        let response = raw(&edit(column, value));
        assert!(
            normalise(&response, response.fetched_at).is_err(),
            "{column}={value}"
        );
    }
    let text = std::str::from_utf8(CSV).unwrap();
    let lines = text.lines().collect::<Vec<_>>();
    let incomplete = [&lines[..1], &lines[2..]].concat().join("\n");
    assert!(
        normalise(&raw(incomplete.as_bytes()), raw(CSV).fetched_at)
            .unwrap_err()
            .to_string()
            .contains("missing 1 publication days")
    );
    let duplicate = format!("{}\n{}\n", text.trim_end(), lines[1]);
    assert!(
        normalise(&raw(duplicate.as_bytes()), raw(CSV).fetched_at)
            .unwrap_err()
            .to_string()
            .contains("Duplicate")
    );
    let header = raw(lines[0].as_bytes());
    assert!(normalise(&header, header.fetched_at).is_err());
}

#[test]
fn request_dates_currency_series_and_response_origin_are_closed() {
    for entity in ["ALL", "EUR", "USD,USD", "USD/GBP", "USD+GBP?format=json"] {
        let mut q = query();
        q.entity = Some(entity.into());
        assert!(plan(&q).is_err());
    }
    let mut q = query();
    q.end_date = None;
    assert!(plan(&q).is_err());
    let mut q = query();
    q.start_date = Some("2026-04-09".into());
    assert!(plan(&q).is_err());
    for url in [
        "https://example.test/service/data/EXR/D.GBP+USD.EUR.SP00.A?startPeriod=2026-04-01&endPeriod=2026-04-08&format=csvdata",
        "https://data-api.ecb.europa.eu/service/data/EXR/D.GBP+USD.EUR.SP00.A?startPeriod=2026-04-01&endPeriod=2026-04-08&format=csvdata&startPeriod=2000-01-01",
    ] {
        let mut response = raw(CSV);
        response.url = url.into();
        assert!(normalise(&response, response.fetched_at).is_err());
    }
}

#[tokio::test]
async fn historical_sync_preserves_latest_health_private_copy_and_offline_citations() {
    let db = Arc::new(Database::open_reference_in_memory().unwrap());
    let q = SourceQuery {
        entity: None,
        start_date: None,
        end_date: None,
        force_refresh: false,
        offline: false,
    };
    let daily = connector::fixture(include_bytes!("../../fixtures/public/ecb-daily.xml"), URL);
    let daily_claims = EcbFx.normalise(&daily, daily.fetched_at).unwrap();
    sync::persist(&db, &EcbFx, &EcbFx.plan(&q).unwrap(), &daily, &daily_claims).unwrap();
    let response = raw(CSV);
    let history = normalise(&response, response.fetched_at).unwrap();
    sync::persist(&db, &EcbFx, &plan(&query()).unwrap(), &response, &history).unwrap();
    db.with_connection(|c| {
        assert_eq!(
            c.query_row(
                "SELECT last_as_of FROM sources WHERE id='ecb_fx'",
                [],
                |r| r.get::<_, i64>(0)
            )?,
            connector::date("2026-09-08").unwrap().timestamp()
        );
        assert_eq!(store::claims(c)?.len(), daily_claims.len() + 8);
        Ok(())
    })
    .unwrap();
    let private = Database::open_in_memory().unwrap();
    crate::models::reference_links::refresh(&private, &db).unwrap();
    private
        .with_connection(|c| {
            let copied = store::claims(c)?;
            let value = copied
                .iter()
                .find(|f| f.period == "2026-04-01" && f.currency == "GBP")
                .unwrap();
            assert_eq!(value.value, "0.87113");
            assert_eq!(value.extra["reference_claim_id"], history[0].id);
            Ok(())
        })
        .unwrap();
    let http = HttpClient::new(db.clone()).unwrap();
    let mut offline = query();
    offline.offline = true;
    let replay = sync::run_source(&db, &http, "ecb_fx", &offline, &CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(replay.claim_count, 8);
    assert!(replay.cache_hit);
    assert_eq!(replay.check.verdict, crate::contracts::Verdict::NotChecked);
    assert!(
        replay
            .check
            .not_checked_reason
            .as_deref()
            .unwrap()
            .contains("offline")
    );
    db.with_connection(|c| {
        assert_eq!(store::claims(c)?.len(), daily_claims.len() + 8);
        Ok(())
    })
    .unwrap();
}
