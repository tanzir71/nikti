use super::{client::*, harness};
use crate::{index::database::Database, runtime::run};
use rusqlite::{OptionalExtension, params};
use serde::{Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

impl LlmClient {
    /// One worker, with cache lookup inside the permit. Concurrent identical
    /// callers therefore share one validated completion, not two HTTP calls.
    pub async fn execute_cached<T: DeserializeOwned + Serialize>(
        &self,
        database: &Database,
        provider: &ProviderConfig,
        request: &PreparedRequest,
        expected_tool: Option<&str>,
        run_id: Option<Uuid>,
        cancel: &CancellationToken,
    ) -> Result<StructuredCompletion<T>, ClientError> {
        let _permit = tokio::select! {
            permit = self.queue.acquire() => permit.map_err(|_| ClientError::Cancelled)?,
            () = cancel.cancelled() => return Err(ClientError::Cancelled),
        };
        if let Err(error) = harness::validate(request) {
            let attempt = begin_egress(
                database,
                run_id,
                request.call_site,
                request.data_class,
                request.policy.tier,
            )?;
            record_egress_prompt(database, &attempt, request)?;
            fail_egress(database, &attempt, &error)?;
            return Err(error);
        }
        let key = format!(
            "inference:{}",
            hex::encode(Sha256::digest(serde_json::to_vec(&(
                &request.body,
                request.endpoint.as_str(),
                request.call_site,
                request.data_class,
                expected_tool,
            ))?))
        );
        let version: i64 =
            database.with_connection(|c| c.query_row("PRAGMA user_version", [], |r| r.get(0)))?;
        let cached: Option<String> = database.with_connection(|c| c.query_row(
            "SELECT payload FROM derived_cache WHERE cache_key=?1 AND kind='inference' AND input_fingerprint=?1 AND app_schema_version=?2",
            params![key, version], |r| r.get(0)).optional())?;
        let private_turn = matches!(
            request.call_site,
            super::policy::CallSite::CallScreen | super::policy::CallSite::PilotPlanning
        );
        if let Some(cached) = cached.filter(|_| !private_turn) {
            let completion: StructuredCompletion<T> = serde_json::from_str(&cached)?;
            record_identity(database, run_id, request, &completion)?;
            database.with_connection(|c| {
                c.execute(
                    "UPDATE derived_cache SET last_accessed_at=?2 WHERE cache_key=?1",
                    params![key, chrono::Utc::now().timestamp()],
                )
                .map(|_| ())
            })?;
            return Ok(completion);
        }
        let mut next = request.clone();
        for attempt_index in 0..3 {
            let attempt = begin_egress(
                database,
                run_id,
                request.call_site,
                request.data_class,
                request.policy.tier,
            )?;
            record_egress_prompt(database, &attempt, &next)?;
            let completion = match self.send_bytes(provider, &next, cancel).await {
                Ok(bytes) => match expected_tool {
                    Some(tool) => parse_tool_completion::<T>(&bytes, tool),
                    None => parse_completion::<T>(&bytes),
                },
                Err(error) => Err(error),
            };
            match completion {
                Ok(completion) => {
                    let caps = harness::budget(request.call_site)?;
                    if completion
                        .usage
                        .input_tokens
                        .is_some_and(|v| v > caps.input as u64)
                        || completion
                            .usage
                            .output_tokens
                            .is_some_and(|v| v > caps.output as u64)
                    {
                        let error = ClientError::Limits(
                            "Provider exceeded the role token cap; output was discarded".into(),
                        );
                        fail_egress(database, &attempt, &error)?;
                        return Err(error);
                    }
                    complete_egress(database, &attempt, &completion, &next)?;
                    record_identity(database, run_id, &next, &completion)?;
                    if private_turn {return Ok(completion);}
                    let payload = serde_json::to_string(&completion)?;
                    database.with_connection(|c| c.execute(
                        "INSERT INTO derived_cache(cache_key,kind,input_fingerprint,payload,created_at,last_accessed_at,app_schema_version) VALUES(?1,'inference',?1,?2,?3,?3,?4) ON CONFLICT(cache_key) DO UPDATE SET payload=excluded.payload,last_accessed_at=excluded.last_accessed_at,app_schema_version=excluded.app_schema_version",
                        params![key, payload, chrono::Utc::now().timestamp(), version]).map(|_| ()))?;
                    return Ok(completion);
                }
                Err(error) => {
                    fail_egress(database, &attempt, &error)?;
                    if !matches!(
                        error,
                        ClientError::Json(_) | ClientError::InvalidResponse(_)
                    ) {
                        return Err(error);
                    }
                    let reason = error.to_string();
                    if attempt_index == 2 {
                        return Err(ClientError::SchemaExhausted(reason));
                    }
                    // Each retry contains the original instructions and the
                    // latest exact validator error, never hand-repaired JSON.
                    next = request.clone();
                    if harness::feedback(&mut next, &reason).is_err() {
                        return Err(ClientError::SchemaExhausted(format!(
                            "{reason}; validator feedback cannot fit the role input cap"
                        )));
                    }
                }
            }
        }
        unreachable!("bounded retry loop returns on its final attempt")
    }
}

fn record_identity<T>(
    database: &Database,
    run_id: Option<Uuid>,
    request: &PreparedRequest,
    completion: &StructuredCompletion<T>,
) -> Result<(), ClientError> {
    if let Some(run_id) = run_id {
        let tier = match request.policy.tier {
            super::policy::ProviderTier::Local => "local",
            super::policy::ProviderTier::Cloud => "cloud",
        };
        run::record_served_inference(
            database,
            run_id,
            tier,
            completion.served_provider.as_deref().unwrap_or(tier),
            &completion.served_model,
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::llm::policy::{CallSite, DataClass, CloudPolicy};
    use crate::test_http::{self, FixtureResponse, FixtureServer};
    use schemars::JsonSchema;
    use serde::Deserialize;

    #[derive(Debug, Serialize, Deserialize, JsonSchema)]
    #[serde(deny_unknown_fields)]
    struct Output {
        text: crate::contracts::ComposedText,
    }

    async fn server(arguments: Vec<&'static str>) -> (String, FixtureServer) {
        let expected = arguments.len();
        let (url, task) = test_http::server(expected, move |index, _| {
            let payload = serde_json::json!({
                "model": "fixture",
                "choices": [{"message": {"content": arguments[index]}}],
                "usage": {"prompt_tokens": 50, "completion_tokens": 20}
            })
            .to_string();
            FixtureResponse::new(200, payload).header("content-type", "application/json")
        })
        .await;
        (format!("{url}/v1"), task)
    }
    fn request(url: &str) -> (ProviderConfig, PreparedRequest) {
        let provider = ProviderConfig {
            label: "fixture".into(),
            base_url: url.parse().unwrap(),
            model: "fixture".into(),
            api_key: None,
            openrouter_pin: None,
        };
        let request = prepare_structured_request::<Output>(
            &provider,
            &CloudPolicy::default(),
            DataClass::Pseudonymized,
            CallSite::FindingNarration,
            vec![ChatMessage {
                role: "user".into(),
                content: "Write a qualitative phrase.".into(),
            }],
            vec![],
            "phrase",
        )
        .unwrap();
        (provider, request)
    }

    #[tokio::test]
    async fn malformed_schema_retries_twice_with_exact_error_and_records_every_attempt() {
        let (url, server) = server(vec!["{", "{", "{"]).await;
        let (provider, request) = request(&url);
        let database = Database::open_in_memory().unwrap();
        let error = LlmClient::default()
            .execute_cached::<Output>(
                &database,
                &provider,
                &request,
                None,
                None,
                &CancellationToken::new(),
            )
            .await
            .unwrap_err();
        let ClientError::SchemaExhausted(reason) = error else {
            panic!("{error:?}")
        };
        let requests = server.finish().await;
        assert_eq!(requests.len(), 3);
        for retried in &requests[1..] {
            let retried: serde_json::Value = serde_json::from_slice(&retried.body).unwrap();
            assert!(
                retried["messages"].as_array().unwrap().last().unwrap()["content"]
                    .as_str()
                    .unwrap()
                    .contains(&reason)
            );
        }
        let count: i64 = database
            .with_connection(|c| {
                c.query_row(
                    "SELECT COUNT(*) FROM egress_log WHERE outcome='failed' AND provider='local'",
                    [],
                    |r| r.get(0),
                )
            })
            .unwrap();
        assert_eq!(count, 3);
    }

    #[tokio::test]
    async fn oversized_chunked_response_is_bounded_audited_and_never_cached() {
        let (url, server) = test_http::server(1, |_, _| {
            FixtureResponse::new(200, vec![b'x'; 17 * 128 * 1024])
                .header("content-type", "application/json")
                .header("transfer-encoding", "chunked")
        })
        .await;
        let url = format!("{url}/v1");
        let (provider, request) = request(&url);
        let db = Database::open_in_memory().unwrap();
        let result = LlmClient::default()
            .execute_cached::<Output>(
                &db,
                &provider,
                &request,
                None,
                None,
                &CancellationToken::new(),
            )
            .await;
        assert!(matches!(result, Err(ClientError::ResponseTooLarge)));
        server.finish().await;
        db.with_connection(|c| {
            assert_eq!(c.query_row("SELECT COUNT(*) FROM derived_cache WHERE kind='inference'",[],|r|r.get::<_,u32>(0))?,0);
            assert_eq!(c.query_row("SELECT COUNT(*) FROM egress_log WHERE outcome='failed' AND error_code='response_too_large'",[],|r|r.get::<_,u32>(0))?,1);
            Ok(())
        }).unwrap();
    }

    #[tokio::test]
    async fn identical_concurrent_prompts_have_one_call_and_numeric_prose_is_never_cached() {
        let (url, server) = server(vec![
            r#"{"text":"5 percent"}"#,
            r#"{"text":"Evidence remains incomplete."}"#,
        ])
        .await;
        let (provider, request) = request(&url);
        let database = Database::open_in_memory().unwrap();
        let client = LlmClient::default();
        let cancel = CancellationToken::new();
        let (a, b) = tokio::join!(
            client.execute_cached::<Output>(&database, &provider, &request, None, None, &cancel),
            client.execute_cached::<Output>(&database, &provider, &request, None, None, &cancel)
        );
        assert_eq!(a.unwrap().output.text, b.unwrap().output.text);
        assert_eq!(
            server.finish().await.len(),
            2,
            "one schema retry and one cache hit"
        );
        let rows: (i64, String) = database
            .with_connection(|c| {
                c.query_row(
                    "SELECT COUNT(*),payload FROM derived_cache WHERE kind='inference'",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
            })
            .unwrap();
        assert_eq!(rows.0, 1);
        assert!(!rows.1.contains("5 percent"));
        assert_eq!(request.body.max_tokens, 256);
        assert_eq!(request.body.temperature, 0.2);
        assert_eq!(request.body.seed, 42);
    }
}
