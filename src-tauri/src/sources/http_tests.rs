use super::*;
use crate::test_http::{self, FixtureResponse, FixtureServer};

fn client() -> HttpClient {
    let database = Arc::new(Database::open_reference_in_memory().unwrap());
    crate::opendata::set_offline(&database, false).unwrap();
    HttpClient {
        client: reqwest::Client::builder()
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap(),
        database,
        workspace: None,
        global: Arc::new(Semaphore::new(4)),
        hosts: Arc::new(Mutex::new(BTreeMap::new())),
    }
}

#[tokio::test]
async fn catalogue_alias_uses_registered_connector_cache_and_request_log() {
    let client = client();
    let mut plan = plan("https://cma.gov.sa/official.xlsx");
    plan.offline = true;
    let raw = RawPayload {
        bytes: b"exact workbook bytes".to_vec(),
        url: plan.url.to_string(),
        content_hash: hex::encode(Sha256::digest(b"exact workbook bytes")),
        etag: None,
        content_type: "application/octet-stream".into(),
        fetched_at: Utc::now(),
        cache_hit: false,
        warning: None,
    };
    client.save_validated_cache("cma_odl", &plan, &raw).unwrap();
    let cached = client
        .gather("cma_odl", &plan, Duration::ZERO, &CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(cached.bytes, raw.bytes);
    assert!(cached.cache_hit);
    let source = client
        .database
        .with_connection(|connection| {
            connection.query_row("SELECT source_id FROM fetch_log", [], |row| {
                row.get::<_, String>(0)
            })
        })
        .unwrap();
    assert_eq!(source, "cma_open_data");
}
fn plan(url: &str) -> FetchPlan {
    FetchPlan {
        url: url.parse().unwrap(),
        headers: vec![],
        cache_key: "fixture".into(),
        max_age: Duration::ZERO,
        force_refresh: true,
        offline: false,
    }
}
async fn server(responses: Vec<(u16, &'static str, &'static str)>) -> (String, FixtureServer) {
    let expected = responses.len();
    let (url, task) = test_http::server(expected, move |index, _| {
        let (status, headers, body) = responses[index];
        let mut response = FixtureResponse::new(status, body.as_bytes().to_vec());
        for header in headers.lines().filter(|line| !line.is_empty()) {
            let (name, value) = header.split_once(':').unwrap();
            response = response.header(name.trim(), value.trim());
        }
        response
    })
    .await;
    (format!("{url}/fixture"), task)
}

#[tokio::test]
async fn conditional_requests_keep_the_exact_cached_payload_and_log_not_modified() {
    let (url, server) = server(vec![
        (200, "ETag: exact-version\r\n", "0.85740"),
        (304, "", ""),
    ])
    .await;
    let client = client();
    let plan = plan(&url);
    let cancel = CancellationToken::new();
    let first = client
        .gather("ecb_fx", &plan, Duration::ZERO, &cancel)
        .await
        .unwrap();
    client
        .save_validated_cache("ecb_fx", &plan, &first)
        .unwrap();
    let second = client
        .gather("ecb_fx", &plan, Duration::ZERO, &cancel)
        .await
        .unwrap();
    assert_eq!(second.bytes, b"0.85740");
    assert!(second.cache_hit);
    assert!(second.warning.is_none());
    let requests = server.finish().await;
    assert_eq!(requests[1].header("if-none-match"), Some("exact-version"));
    let count: i64 = client
        .database
        .with_connection(|c| {
            c.query_row(
                "SELECT COUNT(*) FROM fetch_log WHERE status=304 AND cache_hit=1",
                [],
                |r| r.get(0),
            )
        })
        .unwrap();
    assert_eq!(count, 1);
}

#[tokio::test]
async fn corrupted_cache_is_never_replayed_or_used_as_a_conditional_request() {
    use crate::sources::{
        connector,
        connector::Connector,
        connectors::ecb_fx::{EcbFx, URL},
        sync,
    };
    let client = client();
    let query = connector::SourceQuery {
        start_date: None,
        end_date: None,
        entity: None,
        offline: true,
        force_refresh: false,
    };
    let raw = connector::fixture(include_bytes!("../../fixtures/public/ecb-daily.xml"), URL);
    let claims = EcbFx.normalise(&raw, raw.fetched_at).unwrap();
    sync::persist(
        &client.database,
        &EcbFx,
        &EcbFx.plan(&query).unwrap(),
        &raw,
        &claims,
    )
    .unwrap();
    client
        .database
        .with_connection(|c| {
            c.execute(
                "UPDATE response_cache SET payload=?1,etag='untrusted-etag'",
                [
                    b"<Cube time='2026-09-08'><Cube currency='GBP' rate='9.99999'/></Cube>"
                        .as_slice(),
                ],
            )
        })
        .unwrap();
    let before = client
        .database
        .with_connection(|c| crate::models::store::claims(c))
        .unwrap();
    let result = sync::run(
        &client.database,
        &client,
        &EcbFx,
        &query,
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    assert_eq!(result.check.verdict, crate::contracts::Verdict::NotChecked);
    assert!(
        result
            .check
            .not_checked_reason
            .as_ref()
            .unwrap()
            .contains("SHA-256"),
        "{:?}",
        result.check.not_checked_reason
    );
    assert_eq!(result.claim_count, 0);
    assert_eq!(
        client
            .database
            .with_connection(|c| crate::models::store::claims(c))
            .unwrap(),
        before
    );
    let (url, server) = server(vec![(200, "ETag: recovered\r\n", "0.85740")]).await;
    let mut plan = plan(&url);
    plan.cache_key = URL.into();
    let recovered = client
        .gather("ecb_fx", &plan, Duration::ZERO, &CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(recovered.bytes, b"0.85740");
    assert!(!recovered.cache_hit);
    assert!(server.finish().await[0].header("if-none-match").is_none());
    // Receiving bytes alone does not replace the old cache before normalization.
    assert!(matches!(
        client.cached("ecb_fx", &plan).unwrap(),
        CachedResponse::Rejected(_)
    ));
    client
        .save_validated_cache("ecb_fx", &plan, &recovered)
        .unwrap();
    plan.offline = true;
    assert_eq!(
        client
            .gather("ecb_fx", &plan, Duration::ZERO, &CancellationToken::new())
            .await
            .unwrap()
            .bytes,
        recovered.bytes
    );
    client.database.with_connection(|c| { assert_eq!(c.query_row("SELECT COUNT(*) FROM fetch_log WHERE error_code='cache_integrity' AND outcome='error'",[],|r|r.get::<_,u32>(0))?,2);Ok(()) }).unwrap();
}

#[tokio::test]
async fn corrupt_cache_cannot_mask_failed_recovery_and_oversized_blobs_are_rejected() {
    let client = client();
    let (url, server) = server(vec![(404, "", "")]).await;
    let mut plan = plan(&url);
    let mut raw = crate::sources::connector::fixture(b"verified original", &url);
    client.save_validated_cache("ecb_fx", &plan, &raw).unwrap();
    raw.bytes = b"altered bytes".to_vec();
    assert!(
        client
            .save_validated_cache("ecb_fx", &plan, &raw)
            .unwrap_err()
            .to_string()
            .contains("SHA-256")
    );
    client
        .database
        .with_connection(|c| c.execute("UPDATE response_cache SET content_hash='altered-hash'", []))
        .unwrap();
    let reason = client
        .gather("ecb_fx", &plan, Duration::ZERO, &CancellationToken::new())
        .await
        .unwrap_err()
        .to_string();
    assert!(reason.contains("SHA-256") && reason.contains("HTTP 404"));
    assert_eq!(server.finish().await.len(), 1);
    client
        .database
        .with_connection(|c| {
            c.execute(
                "UPDATE response_cache SET payload=zeroblob(?1)",
                [MAX_RESPONSE_BYTES as i64 + 1],
            )
        })
        .unwrap();
    plan.offline = true;
    let reason = client
        .gather("ecb_fx", &plan, Duration::ZERO, &CancellationToken::new())
        .await
        .unwrap_err()
        .to_string();
    assert!(reason.contains("bounded size"));
}

#[tokio::test]
async fn rate_limit_retries_are_bounded_and_fall_back_with_a_named_gap() {
    let (url, server) = server(vec![(429, "Retry-After: 0\r\n", ""); 3]).await;
    let client = client();
    let plan = plan(&url);
    let raw = super::super::connector::fixture(b"exact cached payload", &url);
    client.save_validated_cache("ecb_fx", &plan, &raw).unwrap();
    let result = client
        .gather("ecb_fx", &plan, Duration::ZERO, &CancellationToken::new())
        .await
        .unwrap();
    assert!(result.warning.unwrap().contains("HTTP 429"));
    assert_eq!(result.bytes, b"exact cached payload");
    assert_eq!(server.finish().await.len(), 3);
    let count: i64 = client
        .database
        .with_connection(|c| {
            c.query_row(
                "SELECT COUNT(*) FROM fetch_log WHERE outcome='rate_limited'",
                [],
                |r| r.get(0),
            )
        })
        .unwrap();
    assert_eq!(count, 3);
}

#[tokio::test]
async fn same_host_requests_are_serial_and_cancelled_waits_are_audited() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let active = Arc::new(AtomicUsize::new(0));
    let maximum = Arc::new(AtomicUsize::new(0));
    let measure = maximum.clone();
    let (url, server) = test_http::server(6, move |_, _| {
        let current = active.fetch_add(1, Ordering::SeqCst) + 1;
        maximum.fetch_max(current, Ordering::SeqCst);
        let active = active.clone();
        FixtureResponse::new(200, b"ok".to_vec())
            .delay(Duration::from_millis(25))
            .after_delay(move || {
                active.fetch_sub(1, Ordering::SeqCst);
            })
    })
    .await;
    let plan = plan(&format!("{url}/fixture"));
    let client = client();
    let cancel = CancellationToken::new();
    let calls = (0..6).map(|_| client.gather("ecb_fx", &plan, Duration::ZERO, &cancel));
    for result in futures_util::future::join_all(calls).await {
        assert!(result.is_ok());
    }
    server.finish().await;
    assert_eq!(measure.load(Ordering::SeqCst), 1);
    cancel.cancel();
    assert!(matches!(
        client
            .gather("ecb_fx", &plan, Duration::ZERO, &cancel)
            .await,
        Err(ConnectorError::Cancelled)
    ));
    let count: i64 = client
        .database
        .with_connection(|c| {
            c.query_row(
                "SELECT COUNT(*) FROM fetch_log WHERE error_code='cancelled'",
                [],
                |r| r.get(0),
            )
        })
        .unwrap();
    assert_eq!(count, 1);
}

#[tokio::test]
async fn global_offline_blocks_even_forced_requests_and_logs_the_refusal() {
    let client = client();
    crate::opendata::set_offline(&client.database, true).unwrap();
    let plan = plan("http://127.0.0.1:9/fixture");
    let error = client
        .gather("ecb_fx", &plan, Duration::ZERO, &CancellationToken::new())
        .await
        .unwrap_err();
    assert!(error.to_string().contains("offline"));
    let entries = crate::opendata::list_egress(&client.database).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].bytes, 0);
    assert_eq!(entries[0].outcome, "offline");
    assert_eq!(entries[0].error.as_deref(), Some("offline"));
}
