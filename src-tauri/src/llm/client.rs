use std::{fmt, future::Future, time::Duration};

use chrono::Utc;
use futures_util::StreamExt;
use reqwest::header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use tokio_util::sync::CancellationToken;
use url::Url;
use uuid::Uuid;

use crate::index::database::{Database, DatabaseError};
use crate::runtime::run::{self, RunError};

use super::policy::{
    CallSite, CloudPolicy, DataClass, PolicyDecision, PolicyError, ProviderTier, authorize,
};

#[derive(Clone)]
pub struct ProviderConfig {
    pub label: String,
    pub base_url: Url,
    pub model: String,
    pub api_key: Option<String>,
    pub openrouter_pin: Option<OpenRouterPin>,
}

impl fmt::Debug for ProviderConfig {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ProviderConfig")
            .field("label", &self.label)
            .field("base_url", &self.base_url)
            .field("model", &self.model)
            .field("api_key", &self.api_key.as_ref().map(|_| "[REDACTED]"))
            .field("openrouter_pin", &self.openrouter_pin)
            .finish()
    }
}

#[derive(Debug, Clone)]
pub struct OpenRouterPin {
    pub provider: String,
    pub quantization: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct OpenAiRequest {
    pub model: String,
    pub temperature: f32,
    pub seed: u32,
    pub max_tokens: u32,
    pub messages: Vec<ChatMessage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub response_format: Option<JsonSchemaResponseFormat>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tools: Vec<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_choice: Option<Value>,
    pub top_p: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub top_k: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub presence_penalty: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chat_template_kwargs: Option<ChatTemplateKwargs>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider: Option<OpenRouterPreferences>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stream: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stream_options: Option<StreamOptions>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct StreamOptions {
    pub include_usage: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ChatTemplateKwargs {
    pub enable_thinking: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct JsonSchemaResponseFormat {
    #[serde(rename = "type")]
    pub format_type: &'static str,
    pub json_schema: JsonSchemaBody,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct JsonSchemaBody {
    pub name: String,
    pub strict: bool,
    pub schema: Value,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct OpenRouterPreferences {
    pub zdr: bool,
    pub data_collection: &'static str,
    pub require_parameters: bool,
    pub only: Vec<String>,
    pub allow_fallbacks: bool,
    pub quantizations: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct PreparedRequest {
    pub endpoint: Url,
    pub body: OpenAiRequest,
    pub policy: PolicyDecision,
    pub call_site: CallSite,
    pub data_class: DataClass,
    pub context_length: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenUsage {
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub estimated_cost_usd: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EgressAttempt {
    pub id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StructuredCompletion<T> {
    pub output: T,
    pub served_model: String,
    pub served_provider: Option<String>,
    pub usage: TokenUsage,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ToolProbeCompletion {
    pub served_model: String,
    pub served_provider: Option<String>,
    pub usage: TokenUsage,
    pub openai_shape: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChatCompletion {
    pub content: String,
    pub served_model: String,
    pub served_provider: Option<String>,
    pub usage: TokenUsage,
}

pub struct LlmClient {
    client: reqwest::Client,
    pub queue: std::sync::Arc<tokio::sync::Semaphore>,
}

impl Default for LlmClient {
    fn default() -> Self {
        Self {
            queue: std::sync::Arc::new(tokio::sync::Semaphore::new(1)),
            client: crate::egress::builder()
                .connect_timeout(Duration::from_secs(5))
                .timeout(Duration::from_secs(90))
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .expect("static LLM HTTP client configuration is valid"),
        }
    }
}

impl LlmClient {
    pub async fn execute_chat(
        &self,
        provider: &ProviderConfig,
        request: &PreparedRequest,
        cancellation: &CancellationToken,
    ) -> Result<ChatCompletion, ClientError> {
        let bytes = self.send_bytes(provider, request, cancellation).await?;
        parse_chat_completion(&bytes)
    }

    pub async fn execute_chat_stream<F>(
        &self,
        provider: &ProviderConfig,
        request: &PreparedRequest,
        cancellation: &CancellationToken,
        mut on_delta: F,
    ) -> Result<ChatCompletion, ClientError>
    where
        F: FnMut(&str),
    {
        super::harness::validate(request)?;
        let _permit = tokio::select! {
            permit = self.queue.acquire() => permit.map_err(|_| ClientError::Cancelled)?,
            () = cancellation.cancelled() => return Err(ClientError::Cancelled),
        };
        let mut streamed = request.clone();
        streamed.body.stream = Some(true);
        streamed.body.stream_options = Some(StreamOptions {
            include_usage: true,
        });
        let mut builder = self
            .client
            .post(streamed.endpoint.clone())
            .header(ACCEPT, "text/event-stream, application/json")
            .header(CONTENT_TYPE, "application/json")
            .json(&streamed.body);
        if let Some(api_key) = provider.api_key.as_deref() {
            if api_key.trim().is_empty() {
                return Err(ClientError::InvalidApiKey);
            }
            builder = builder.header(AUTHORIZATION, format!("Bearer {api_key}"));
        }
        let response = await_or_cancel(crate::egress::send(builder,"model","Model call"), cancellation)
            .await?
            .map_err(|error| ClientError::Request(error.to_string()))?;
        if !response.status().is_success() {
            let status = response.status().as_u16();
            let bytes = await_or_cancel(response.bytes(), cancellation)
                .await?
                .map_err(|error| ClientError::Request(error.to_string()))?;
            return Err(ClientError::HttpStatus {
                status,
                message: provider_error_message(&bytes)
                    .unwrap_or_else(|| "provider did not return an error message".into()),
            });
        }
        let is_stream = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| value.contains("text/event-stream"));
        if !is_stream {
            let bytes = await_or_cancel(response.bytes(), cancellation)
                .await?
                .map_err(|error| ClientError::Request(error.to_string()))?;
            let completion = parse_chat_completion(&bytes)?;
            on_delta(&completion.content);
            return Ok(completion);
        }
        let mut stream = response.bytes_stream();
        let mut buffer = Vec::new();
        let mut accumulator = ChatStreamAccumulator::default();
        let mut received = 0_usize;
        loop {
            let next = tokio::select! {
                () = cancellation.cancelled() => return Err(ClientError::Cancelled),
                next = stream.next() => next,
            };
            let Some(chunk) = next else { break };
            let chunk = chunk.map_err(|error| ClientError::Request(error.to_string()))?;
            received = received.saturating_add(chunk.len());
            if received > 2 * 1024 * 1024 {
                return Err(ClientError::ResponseTooLarge);
            }
            buffer.extend(chunk.iter().copied().filter(|byte| *byte != b'\r'));
            while let Some(frame) = take_sse_frame(&mut buffer) {
                if let Some(delta) = accumulator.apply_frame(&frame)? {
                    on_delta(&delta);
                }
            }
        }
        if !buffer.is_empty()
            && let Some(delta) = accumulator.apply_frame(&buffer)?
        {
            on_delta(&delta);
        }
        accumulator.finish()
    }

    pub async fn execute<T: DeserializeOwned>(
        &self,
        provider: &ProviderConfig,
        request: &PreparedRequest,
        cancellation: &CancellationToken,
    ) -> Result<StructuredCompletion<T>, ClientError> {
        let bytes = self.send_bytes(provider, request, cancellation).await?;
        parse_completion(&bytes)
    }

    pub async fn execute_tool_probe(
        &self,
        provider: &ProviderConfig,
        request: &PreparedRequest,
        expected_tool: &str,
        cancellation: &CancellationToken,
    ) -> Result<ToolProbeCompletion, ClientError> {
        let bytes = self.send_bytes(provider, request, cancellation).await?;
        parse_tool_probe(&bytes, expected_tool)
    }

    pub async fn execute_tool<T: DeserializeOwned>(
        &self,
        provider: &ProviderConfig,
        request: &PreparedRequest,
        expected_tool: &str,
        cancellation: &CancellationToken,
    ) -> Result<StructuredCompletion<T>, ClientError> {
        let bytes = self.send_bytes(provider, request, cancellation).await?;
        parse_tool_completion(&bytes, expected_tool)
    }

    pub async fn execute_tool_stream<T, F>(
        &self,
        provider: &ProviderConfig,
        request: &PreparedRequest,
        expected_tool: &str,
        cancellation: &CancellationToken,
        mut on_progress: F,
    ) -> Result<StructuredCompletion<T>, ClientError>
    where
        T: DeserializeOwned,
        F: FnMut(usize),
    {
        let mut streamed = request.clone();
        streamed.body.stream = Some(true);
        streamed.body.stream_options = Some(StreamOptions {
            include_usage: true,
        });
        let mut builder = self
            .client
            .post(streamed.endpoint.clone())
            .header(ACCEPT, "text/event-stream, application/json")
            .header(CONTENT_TYPE, "application/json")
            .json(&streamed.body);
        if let Some(api_key) = provider.api_key.as_deref() {
            if api_key.trim().is_empty() {
                return Err(ClientError::InvalidApiKey);
            }
            builder = builder.header(AUTHORIZATION, format!("Bearer {api_key}"));
        }
        let response = await_or_cancel(crate::egress::send(builder,"model","Model call"), cancellation)
            .await?
            .map_err(|error| ClientError::Request(error.to_string()))?;
        if !response.status().is_success() {
            let status = response.status().as_u16();
            let bytes = await_or_cancel(response.bytes(), cancellation)
                .await?
                .map_err(|error| ClientError::Request(error.to_string()))?;
            return Err(ClientError::HttpStatus {
                status,
                message: provider_error_message(&bytes)
                    .unwrap_or_else(|| "provider did not return an error message".into()),
            });
        }
        let is_stream = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| value.contains("text/event-stream"));
        if !is_stream {
            let bytes = await_or_cancel(response.bytes(), cancellation)
                .await?
                .map_err(|error| ClientError::Request(error.to_string()))?;
            let completion = parse_tool_completion(&bytes, expected_tool)?;
            on_progress(bytes.len());
            return Ok(completion);
        }
        let mut stream = response.bytes_stream();
        let mut buffer = Vec::new();
        let mut accumulator = ToolStreamAccumulator::default();
        let mut received = 0_usize;
        loop {
            let next = tokio::select! {
                () = cancellation.cancelled() => return Err(ClientError::Cancelled),
                next = stream.next() => next,
            };
            let Some(chunk) = next else { break };
            let chunk = chunk.map_err(|error| ClientError::Request(error.to_string()))?;
            received = received.saturating_add(chunk.len());
            if received > 2 * 1024 * 1024 {
                return Err(ClientError::ResponseTooLarge);
            }
            buffer.extend(chunk.iter().copied().filter(|byte| *byte != b'\r'));
            while let Some(frame) = take_sse_frame(&mut buffer) {
                if let Some(delta) = accumulator.apply_frame(&frame)? {
                    on_progress(delta);
                }
            }
        }
        if !buffer.is_empty()
            && let Some(delta) = accumulator.apply_frame(&buffer)?
        {
            on_progress(delta);
        }
        accumulator.finish(expected_tool)
    }

    pub(super) async fn send_bytes(
        &self,
        provider: &ProviderConfig,
        request: &PreparedRequest,
        cancellation: &CancellationToken,
    ) -> Result<Vec<u8>, ClientError> {
        super::harness::validate(request)?;
        let mut payload = serde_json::to_value(&request.body)?;
        if !request.body.tools.is_empty() {
            // Required tool arguments already carry their JSON schema. Do not
            // duplicate it as a response-body schema in the model context.
            payload
                .as_object_mut()
                .expect("request object")
                .remove("response_format");
        }
        let mut builder = self
            .client
            .post(request.endpoint.clone())
            .header(ACCEPT, "application/json")
            .header(CONTENT_TYPE, "application/json")
            .json(&payload);
        if let Some(api_key) = provider.api_key.as_deref() {
            if api_key.trim().is_empty() {
                return Err(ClientError::InvalidApiKey);
            }
            builder = builder.header(AUTHORIZATION, format!("Bearer {api_key}"));
        }
        let mut response = await_or_cancel(crate::egress::send(builder,"model","Model call"), cancellation)
            .await?
            .map_err(|error| ClientError::Request(error.to_string()))?;
        if !response.status().is_success() {
            let status = response.status().as_u16();
            let bytes = await_or_cancel(response.bytes(), cancellation)
                .await?
                .map_err(|error| ClientError::Request(error.to_string()))?;
            let message = provider_error_message(&bytes);
            if let Some(message) = message.as_deref()
                && message.to_ascii_lowercase().contains("context length")
            {
                return Err(ClientError::ContextOverflow {
                    n_keep: tagged_number(message, "n_keep:"),
                    n_ctx: tagged_number(message, "n_ctx:"),
                    message: message.to_owned(),
                });
            }
            return Err(ClientError::HttpStatus {
                status,
                message: message
                    .unwrap_or_else(|| "provider did not return an error message".into()),
            });
        }
        if response
            .content_length()
            .is_some_and(|length| length > 2 * 1024 * 1024)
        {
            return Err(ClientError::ResponseTooLarge);
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = await_or_cancel(response.chunk(), cancellation)
            .await?
            .map_err(|error| ClientError::Request(error.to_string()))?
        {
            if bytes.len().saturating_add(chunk.len()) > 2 * 1024 * 1024 {
                return Err(ClientError::ResponseTooLarge);
            }
            bytes.extend_from_slice(&chunk);
        }
        Ok(bytes)
    }
}

pub fn prepare_structured_request<T: JsonSchema>(
    provider: &ProviderConfig,
    cloud_policy: &CloudPolicy,
    data_class: DataClass,
    call_site: CallSite,
    messages: Vec<ChatMessage>,
    tools: Vec<Value>,
    schema_name: &str,
) -> Result<PreparedRequest, ClientError> {
    let policy = authorize(&provider.base_url, data_class, call_site, cloud_policy)?;
    let endpoint = completion_endpoint(&provider.base_url)?;
    let openrouter = if policy.tier == ProviderTier::Cloud {
        let pin = provider
            .openrouter_pin
            .as_ref()
            .ok_or(ClientError::MissingCloudPin)?;
        Some(OpenRouterPreferences {
            zdr: true,
            data_collection: "deny",
            require_parameters: true,
            only: vec![pin.provider.clone()],
            allow_fallbacks: false,
            quantizations: vec![pin.quantization.clone()],
        })
    } else {
        None
    };
    let caps = super::harness::budget(call_site)?;
    let response_format = if tools.is_empty() {
        Some(JsonSchemaResponseFormat {
            format_type: "json_schema",
            json_schema: JsonSchemaBody {
                name: schema_name.into(),
                strict: true,
                schema: serde_json::to_value(schemars::schema_for!(T))?,
            },
        })
    } else {
        None
    };
    let (temperature, top_p, requested_tokens) = call_site_sampling(call_site);
    let request = PreparedRequest {
        endpoint,
        body: OpenAiRequest {
            model: provider.model.clone(),
            temperature,
            seed: 42,
            max_tokens: caps.output.min(requested_tokens),
            messages,
            response_format,
            tools,
            tool_choice: None,
            top_p,
            top_k: (call_site == CallSite::ThreadConversation).then_some(20),
            presence_penalty: (call_site == CallSite::ThreadConversation).then_some(1.5),
            reasoning_effort: bounded_reasoning(provider),
            chat_template_kwargs: bounded_reasoning(provider).is_none().then_some(
                ChatTemplateKwargs {
                    enable_thinking: false,
                },
            ),
            provider: openrouter,
            stream: None,
            stream_options: None,
        },
        policy,
        call_site,
        data_class,
        context_length: None,
    };
    super::harness::validate(&request)?;
    Ok(request)
}

pub fn prepare_chat_request(
    provider: &ProviderConfig,
    cloud_policy: &CloudPolicy,
    data_class: DataClass,
    call_site: CallSite,
    messages: Vec<ChatMessage>,
    max_tokens: u64,
) -> Result<PreparedRequest, ClientError> {
    let policy = authorize(&provider.base_url, data_class, call_site, cloud_policy)?;
    let endpoint = completion_endpoint(&provider.base_url)?;
    let openrouter = if policy.tier == ProviderTier::Cloud {
        let pin = provider
            .openrouter_pin
            .as_ref()
            .ok_or(ClientError::MissingCloudPin)?;
        Some(OpenRouterPreferences {
            zdr: true,
            data_collection: "deny",
            require_parameters: true,
            only: vec![pin.provider.clone()],
            allow_fallbacks: false,
            quantizations: vec![pin.quantization.clone()],
        })
    } else {
        None
    };
    Ok(PreparedRequest {
        endpoint,
        body: OpenAiRequest {
            model: provider.model.clone(),
            temperature: call_site_sampling(call_site).0,
            seed: 42,
            max_tokens: u32::try_from(if call_site == CallSite::ThreadConversation {
                max_tokens.min(1_024)
            } else {
                max_tokens
            })
            .unwrap_or(u32::MAX),
            messages,
            response_format: None,
            tools: Vec::new(),
            tool_choice: None,
            top_p: call_site_sampling(call_site).1,
            top_k: (call_site == CallSite::ThreadConversation).then_some(20),
            presence_penalty: (call_site == CallSite::ThreadConversation).then_some(1.5),
            reasoning_effort: bounded_reasoning(provider),
            chat_template_kwargs: bounded_reasoning(provider).is_none().then_some(
                ChatTemplateKwargs {
                    enable_thinking: false,
                },
            ),
            provider: openrouter,
            stream: None,
            stream_options: None,
        },
        policy,
        call_site,
        data_class,
        context_length: None,
    })
}

// LM Studio ignores the chat-template kwarg for some Qwen builds. Its supported
// OpenAI reasoning control prevents reasoning from consuming the bounded answer
// budget. Leave other local models and cloud providers unchanged.
fn bounded_reasoning(provider: &ProviderConfig) -> Option<&'static str> {
    (super::policy::derive_provider_tier(&provider.base_url) == ProviderTier::Local
        && provider.label.to_ascii_lowercase().contains("lm studio")
        && provider.model.to_ascii_lowercase().contains("qwen3"))
    .then_some("none")
}

fn call_site_sampling(call_site: CallSite) -> (f32, f32, u32) {
    match call_site {
        CallSite::CallScreen | CallSite::PilotPlanning => (0.0, 1.0, 64),
        CallSite::Resolve => (0.0, 1.0, 96),
        CallSite::SkillSelection => (0.0, 1.0, 128),
        CallSite::Choose => (0.0, 1.0, 8),
        CallSite::Phrase => (0.2, 0.9, 320),
        CallSite::SkillPlanning => (0.0, 1.0, 512),
        CallSite::Grounding => (0.1, 0.9, 768),
        CallSite::SkillNarration => (0.2, 0.9, 512),
        CallSite::DocumentSlot => (0.2, 0.9, 400),
        CallSite::FindingNarration => (0.2, 0.9, 256),
        CallSite::ThreadConversation => (0.7, 0.8, 1_024),
        CallSite::ProviderPreflight
        | CallSite::FileInsight
        | CallSite::ClaimExtraction
        | CallSite::RelationshipExtraction
        | CallSite::EntailmentJudgement
        | CallSite::PortfolioMembership => (0.0, 1.0, 512),
    }
}

pub fn begin_egress(
    database: &Database,
    run_id: Option<Uuid>,
    call_site: CallSite,
    data_class: DataClass,
    tier: ProviderTier,
) -> Result<EgressAttempt, ClientError> {
    let attempt = EgressAttempt {
        id: Uuid::new_v4().to_string(),
    };
    database.with_connection(|connection| {
        connection.execute(
            "INSERT INTO egress_log (
                id, timestamp, call_site, data_class, provider, served_model,
                input_tokens, output_tokens, run_id, estimated_cost_usd,
                outcome, error_code
             ) VALUES (?1, ?2, ?3, ?4, ?5, NULL, NULL, NULL, ?6, NULL,
                       'started', NULL)",
            rusqlite::params![
                attempt.id,
                Utc::now().timestamp(),
                call_site_name(call_site),
                data_class_name(data_class),
                provider_tier_name(tier),
                run_id.map(|value| value.to_string()),
            ],
        )?;
        Ok(())
    })?;
    Ok(attempt)
}

pub fn complete_egress<T>(
    database: &Database,
    attempt: &EgressAttempt,
    completion: &StructuredCompletion<T>,
    request: &PreparedRequest,
) -> Result<(), ClientError> {
    let provider = completion
        .served_provider
        .as_deref()
        .unwrap_or_else(|| provider_tier_name(request.policy.tier));
    complete_egress_metadata(
        database,
        attempt,
        provider,
        Some(&completion.served_model),
        &completion.usage,
    )?;
    record_egress_prompt(database, attempt, request)
}

pub fn record_egress_prompt(
    database: &Database,
    attempt: &EgressAttempt,
    request: &PreparedRequest,
) -> Result<(), ClientError> {
    let prompt = super::prompts::for_site(request.call_site);
    let estimated = super::harness::input_upper_bound(request);
    database.with_connection(|connection| {
        connection.execute(
            "UPDATE egress_log SET prompt_id=?2,prompt_version=?3,input_tokens_estimated=?4 WHERE id=?1",
            rusqlite::params![
                attempt.id,
                prompt.id,
                i64::from(prompt.version),
                estimated as i64
            ],
        )?;
        Ok(())
    })?;
    Ok(())
}

pub fn complete_egress_metadata(
    database: &Database,
    attempt: &EgressAttempt,
    provider: &str,
    served_model: Option<&str>,
    usage: &TokenUsage,
) -> Result<(), ClientError> {
    database.with_connection(|connection| {
        connection.execute(
            "UPDATE egress_log
             SET provider = ?2, served_model = ?3, input_tokens = ?4,
                 output_tokens = ?5, estimated_cost_usd = ?6,
                 outcome = 'completed', error_code = NULL
             WHERE id = ?1 AND outcome = 'started'",
            rusqlite::params![
                attempt.id,
                provider,
                served_model,
                usage.input_tokens.map(|value| value as i64),
                usage.output_tokens.map(|value| value as i64),
                usage.estimated_cost_usd,
            ],
        )?;
        Ok(())
    })?;
    Ok(())
}

pub fn complete_run_egress<T>(
    database: &Database,
    run_id: Uuid,
    attempt: &EgressAttempt,
    completion: &StructuredCompletion<T>,
    request: &PreparedRequest,
) -> Result<(), ClientError> {
    complete_egress(database, attempt, completion, request)?;
    let provider = completion
        .served_provider
        .as_deref()
        .unwrap_or_else(|| provider_tier_name(request.policy.tier));
    run::record_served_inference(
        database,
        run_id,
        provider_tier_name(request.policy.tier),
        provider,
        &completion.served_model,
    )?;
    Ok(())
}

pub fn fail_egress(
    database: &Database,
    attempt: &EgressAttempt,
    error: &ClientError,
) -> Result<(), ClientError> {
    fail_egress_code(database, attempt, &error_code(error))
}

pub fn fail_egress_code(
    database: &Database,
    attempt: &EgressAttempt,
    error_code: &str,
) -> Result<(), ClientError> {
    database.with_connection(|connection| {
        connection.execute(
            "UPDATE egress_log SET outcome = 'failed', error_code = ?2
             WHERE id = ?1 AND outcome = 'started'",
            rusqlite::params![attempt.id, error_code],
        )?;
        Ok(())
    })?;
    Ok(())
}

pub(crate) fn completion_endpoint(base_url: &Url) -> Result<Url, url::ParseError> {
    let mut base = base_url.clone();
    if !base.path().ends_with('/') {
        base.set_path(&format!("{}/", base.path()));
    }
    base.join("chat/completions")
}

fn parse_chat_completion(bytes: &[u8]) -> Result<ChatCompletion, ClientError> {
    let response: OpenAiResponse = serde_json::from_slice(bytes).map_err(|error| {
        ClientError::InvalidResponse(format!("provider response was invalid JSON: {error}"))
    })?;
    if response.choices.len() != 1 {
        return Err(ClientError::InvalidResponse(
            "chat completion must contain exactly one choice".into(),
        ));
    }
    let choice = response
        .choices
        .into_iter()
        .next()
        .expect("exactly one completion choice was checked");
    let content = choice
        .message
        .content
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| {
            let suffix = choice
                .finish_reason
                .as_deref()
                .map_or(String::new(), |reason| format!(" ({reason})"));
            ClientError::InvalidResponse(format!("assistant response was empty{suffix}"))
        })?;
    Ok(ChatCompletion {
        content: content.trim().to_owned(),
        served_model: response.model,
        served_provider: response.provider,
        usage: TokenUsage {
            input_tokens: response
                .usage
                .as_ref()
                .and_then(|usage| usage.prompt_tokens),
            output_tokens: response
                .usage
                .as_ref()
                .and_then(|usage| usage.completion_tokens),
            estimated_cost_usd: response.usage.as_ref().and_then(OpenAiUsage::exact_cost),
        },
    })
}

fn provider_error_message(bytes: &[u8]) -> Option<String> {
    let bounded = &bytes[..bytes.len().min(8 * 1024)];
    let parsed = serde_json::from_slice::<Value>(bounded).ok();
    let message = parsed
        .as_ref()
        .and_then(|value| {
            value
                .get("error")
                .and_then(|error| {
                    error
                        .as_str()
                        .or_else(|| error.get("message").and_then(Value::as_str))
                })
                .or_else(|| value.get("message").and_then(Value::as_str))
        })
        .map(str::to_owned)
        .or_else(|| String::from_utf8(bounded.to_vec()).ok());
    message.and_then(|message| {
        let sanitized = message
            .chars()
            .filter(|character| !character.is_control() || *character == ' ')
            .take(1_000)
            .collect::<String>()
            .trim()
            .to_owned();
        (!sanitized.is_empty()).then_some(sanitized)
    })
}

fn tagged_number(message: &str, marker: &str) -> Option<u64> {
    let tail = message.split_once(marker)?.1.trim_start();
    let digits = tail
        .chars()
        .take_while(|character| character.is_ascii_digit())
        .collect::<String>();
    (!digits.is_empty()).then(|| digits.parse().ok()).flatten()
}

pub(super) fn parse_completion<T: DeserializeOwned>(
    bytes: &[u8],
) -> Result<StructuredCompletion<T>, ClientError> {
    let response: OpenAiResponse = serde_json::from_slice(bytes).map_err(|error| {
        ClientError::InvalidResponse(format!("provider response was invalid JSON: {error}"))
    })?;
    if response.choices.len() != 1 {
        return Err(ClientError::InvalidResponse(
            "structured completion must contain exactly one choice".into(),
        ));
    }
    let message = response
        .choices
        .into_iter()
        .next()
        .expect("exactly one completion choice was checked")
        .message;
    let content = message
        .content
        .filter(|value| !value.trim().is_empty())
        .or_else(|| {
            message
                .reasoning_content
                .filter(|value| !value.trim().is_empty())
        })
        .ok_or_else(|| ClientError::InvalidResponse("completion content was missing".into()))?;
    let output = serde_json::from_str(&content).map_err(|error| {
        ClientError::InvalidResponse(format!(
            "provider returned invalid structured output: {error}"
        ))
    })?;
    Ok(StructuredCompletion {
        output,
        served_model: response.model,
        served_provider: response.provider,
        usage: TokenUsage {
            input_tokens: response
                .usage
                .as_ref()
                .and_then(|usage| usage.prompt_tokens),
            output_tokens: response
                .usage
                .as_ref()
                .and_then(|usage| usage.completion_tokens),
            estimated_cost_usd: response.usage.as_ref().and_then(OpenAiUsage::exact_cost),
        },
    })
}

fn parse_tool_probe(bytes: &[u8], expected_tool: &str) -> Result<ToolProbeCompletion, ClientError> {
    match parse_tool_completion::<ToolProbeArguments>(bytes, expected_tool) {
        Ok(completion) if completion.output.supported => Ok(ToolProbeCompletion {
            served_model: completion.served_model,
            served_provider: completion.served_provider,
            usage: completion.usage,
            openai_shape: true,
        }),
        Ok(_) => Err(ClientError::InvalidResponse(
            "provider tool probe did not acknowledge support".into(),
        )),
        Err(openai_error) => {
            let value: Value = match serde_json::from_slice(bytes) {
                Ok(value) => value,
                Err(_) => return Err(openai_error),
            };
            let message = value
                .pointer("/choices/0/message/content")
                .and_then(Value::as_str)
                .or_else(|| {
                    value
                        .pointer("/choices/0/message/reasoning_content")
                        .and_then(Value::as_str)
                })
                .unwrap_or_default();
            if !message.contains("<tool_call") && !message.contains("<function=") {
                return Err(openai_error);
            }
            Ok(ToolProbeCompletion {
                served_model: value
                    .get("model")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown")
                    .to_owned(),
                served_provider: value
                    .get("provider")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                usage: TokenUsage {
                    input_tokens: value
                        .pointer("/usage/prompt_tokens")
                        .and_then(Value::as_u64),
                    output_tokens: value
                        .pointer("/usage/completion_tokens")
                        .and_then(Value::as_u64),
                    estimated_cost_usd: None,
                },
                openai_shape: false,
            })
        }
    }
}

pub(super) fn parse_tool_completion<T: DeserializeOwned>(
    bytes: &[u8],
    expected_tool: &str,
) -> Result<StructuredCompletion<T>, ClientError> {
    let response: OpenAiResponse = serde_json::from_slice(bytes).map_err(|error| {
        ClientError::InvalidResponse(format!("provider response was invalid JSON: {error}"))
    })?;
    if response.choices.len() != 1 {
        return Err(ClientError::InvalidResponse(
            "tool completion must contain exactly one choice".into(),
        ));
    }
    let message = &response.choices[0].message;
    if message
        .content
        .as_deref()
        .is_some_and(contains_thinking_markup)
        || message
            .reasoning_content
            .as_deref()
            .is_some_and(contains_thinking_markup)
    {
        return Err(ClientError::InvalidResponse(
            "provider mixed thinking markup into a structured response".into(),
        ));
    }
    let calls = &message.tool_calls;
    if calls.len() != 1 || calls[0].function.name != expected_tool {
        return Err(ClientError::InvalidResponse(format!(
            "provider did not call the required {expected_tool} tool"
        )));
    }
    if calls[0].function.arguments.trim().is_empty() {
        return Err(ClientError::InvalidResponse(
            "provider returned empty tool arguments".into(),
        ));
    }
    if contains_thinking_markup(&calls[0].function.arguments) {
        return Err(ClientError::InvalidResponse(
            "provider mixed thinking markup into tool arguments".into(),
        ));
    }
    let output = serde_json::from_str(&calls[0].function.arguments).map_err(|error| {
        ClientError::InvalidResponse(format!("provider returned invalid tool arguments: {error}"))
    })?;
    Ok(StructuredCompletion {
        output,
        served_model: response.model,
        served_provider: response.provider,
        usage: TokenUsage {
            input_tokens: response
                .usage
                .as_ref()
                .and_then(|usage| usage.prompt_tokens),
            output_tokens: response
                .usage
                .as_ref()
                .and_then(|usage| usage.completion_tokens),
            estimated_cost_usd: response.usage.as_ref().and_then(OpenAiUsage::exact_cost),
        },
    })
}

fn contains_thinking_markup(value: &str) -> bool {
    let value = value.to_ascii_lowercase();
    value.contains("<think>") || value.contains("</think>")
}

#[derive(Default)]
struct ToolStreamAccumulator {
    model: Option<String>,
    provider: Option<String>,
    calls: std::collections::BTreeMap<usize, (String, String)>,
    usage: TokenUsageAccumulator,
}

#[derive(Default)]
struct ChatStreamAccumulator {
    model: Option<String>,
    provider: Option<String>,
    content: String,
    usage: TokenUsageAccumulator,
}

#[derive(Default)]
struct TokenUsageAccumulator {
    input_tokens: Option<u64>,
    output_tokens: Option<u64>,
    estimated_cost_usd: Option<String>,
}

impl ToolStreamAccumulator {
    fn apply_frame(&mut self, frame: &[u8]) -> Result<Option<usize>, ClientError> {
        let text = std::str::from_utf8(frame).map_err(|error| {
            ClientError::InvalidResponse(format!("provider stream was not UTF-8: {error}"))
        })?;
        let data = text
            .lines()
            .filter_map(|line| line.strip_prefix("data:"))
            .map(str::trim_start)
            .collect::<Vec<_>>()
            .join("\n");
        if data.is_empty() {
            return Ok(None);
        }
        if data.trim() == "[DONE]" {
            return Ok(None);
        }
        let chunk: OpenAiStreamChunk = serde_json::from_str(&data).map_err(|error| {
            ClientError::InvalidResponse(format!("provider returned an invalid SSE frame: {error}"))
        })?;
        if !chunk.model.trim().is_empty() {
            self.model = Some(chunk.model);
        }
        if chunk.provider.is_some() {
            self.provider = chunk.provider;
        }
        if let Some(usage) = chunk.usage {
            self.usage.input_tokens = usage.prompt_tokens;
            self.usage.output_tokens = usage.completion_tokens;
            self.usage.estimated_cost_usd = usage.exact_cost();
        }
        let mut emitted = 0_usize;
        for choice in chunk.choices {
            if choice
                .delta
                .content
                .as_deref()
                .is_some_and(|content| !content.trim().is_empty())
                || choice
                    .delta
                    .reasoning_content
                    .as_deref()
                    .is_some_and(|content| !content.trim().is_empty())
            {
                return Err(ClientError::InvalidResponse(
                    "provider mixed prose into a streamed tool response".into(),
                ));
            }
            for call in choice.delta.tool_calls {
                let entry = self.calls.entry(call.index).or_default();
                if let Some(name) = call.function.name {
                    entry.0.push_str(&name);
                }
                if let Some(arguments) = call.function.arguments {
                    emitted = emitted.saturating_add(arguments.chars().count());
                    entry.1.push_str(&arguments);
                }
            }
        }
        Ok((emitted > 0).then_some(emitted))
    }

    fn finish<T: DeserializeOwned>(
        self,
        expected_tool: &str,
    ) -> Result<StructuredCompletion<T>, ClientError> {
        if self.calls.len() != 1 {
            return Err(ClientError::InvalidResponse(
                "streamed tool completion must contain exactly one tool call".into(),
            ));
        }
        let (_, (name, arguments)) = self.calls.into_iter().next().expect("one call checked");
        if name != expected_tool {
            return Err(ClientError::InvalidResponse(format!(
                "provider did not call the required {expected_tool} tool"
            )));
        }
        if arguments.trim().is_empty() || contains_thinking_markup(&arguments) {
            return Err(ClientError::InvalidResponse(
                "provider returned invalid streamed tool arguments".into(),
            ));
        }
        let output = serde_json::from_str(&arguments).map_err(|error| {
            ClientError::InvalidResponse(format!(
                "provider returned invalid streamed tool arguments: {error}"
            ))
        })?;
        Ok(StructuredCompletion {
            output,
            served_model: self.model.ok_or_else(|| {
                ClientError::InvalidResponse("provider stream omitted the served model".into())
            })?,
            served_provider: self.provider,
            usage: TokenUsage {
                input_tokens: self.usage.input_tokens,
                output_tokens: self.usage.output_tokens,
                estimated_cost_usd: self.usage.estimated_cost_usd,
            },
        })
    }
}

impl ChatStreamAccumulator {
    fn apply_frame(&mut self, frame: &[u8]) -> Result<Option<String>, ClientError> {
        let text = std::str::from_utf8(frame).map_err(|error| {
            ClientError::InvalidResponse(format!("provider stream was not UTF-8: {error}"))
        })?;
        let data = text
            .lines()
            .filter_map(|line| line.strip_prefix("data:"))
            .map(str::trim_start)
            .collect::<Vec<_>>()
            .join("\n");
        if data.is_empty() || data.trim() == "[DONE]" {
            return Ok(None);
        }
        let chunk: OpenAiStreamChunk = serde_json::from_str(&data).map_err(|error| {
            ClientError::InvalidResponse(format!("provider returned an invalid SSE frame: {error}"))
        })?;
        if !chunk.model.trim().is_empty() {
            self.model = Some(chunk.model);
        }
        if chunk.provider.is_some() {
            self.provider = chunk.provider;
        }
        if let Some(usage) = chunk.usage {
            self.usage.input_tokens = usage.prompt_tokens;
            self.usage.output_tokens = usage.completion_tokens;
            self.usage.estimated_cost_usd = usage.exact_cost();
        }
        let mut emitted = String::new();
        for choice in chunk.choices {
            if !choice.delta.tool_calls.is_empty() {
                return Err(ClientError::InvalidResponse(
                    "provider mixed tool calls into a prose stream".into(),
                ));
            }
            if let Some(delta) = choice.delta.content {
                if contains_thinking_markup(&delta) {
                    return Err(ClientError::InvalidResponse(
                        "provider mixed thinking markup into a prose stream".into(),
                    ));
                }
                emitted.push_str(&delta);
                self.content.push_str(&delta);
            }
        }
        Ok((!emitted.is_empty()).then_some(emitted))
    }

    fn finish(self) -> Result<ChatCompletion, ClientError> {
        let content = self.content.trim().to_owned();
        if content.is_empty() || contains_thinking_markup(&content) {
            return Err(ClientError::InvalidResponse(
                "streamed assistant response was empty or contained thinking markup".into(),
            ));
        }
        Ok(ChatCompletion {
            content,
            served_model: self.model.ok_or_else(|| {
                ClientError::InvalidResponse("provider stream omitted the served model".into())
            })?,
            served_provider: self.provider,
            usage: TokenUsage {
                input_tokens: self.usage.input_tokens,
                output_tokens: self.usage.output_tokens,
                estimated_cost_usd: self.usage.estimated_cost_usd,
            },
        })
    }
}

fn take_sse_frame(buffer: &mut Vec<u8>) -> Option<Vec<u8>> {
    let end = buffer.windows(2).position(|window| window == b"\n\n")?;
    let frame = buffer.drain(..end).collect::<Vec<_>>();
    buffer.drain(..2);
    Some(frame)
}

#[derive(Debug, Deserialize)]
struct OpenAiStreamChunk {
    #[serde(default)]
    model: String,
    #[serde(default)]
    provider: Option<String>,
    #[serde(default)]
    choices: Vec<OpenAiStreamChoice>,
    #[serde(default)]
    usage: Option<OpenAiUsage>,
}

#[derive(Debug, Deserialize)]
struct OpenAiStreamChoice {
    #[serde(default)]
    delta: OpenAiStreamDelta,
}

#[derive(Debug, Default, Deserialize)]
struct OpenAiStreamDelta {
    #[serde(default)]
    content: Option<String>,
    #[serde(default)]
    reasoning_content: Option<String>,
    #[serde(default)]
    tool_calls: Vec<OpenAiStreamToolCall>,
}

#[derive(Debug, Deserialize)]
struct OpenAiStreamToolCall {
    #[serde(default)]
    index: usize,
    #[serde(default)]
    function: OpenAiStreamFunction,
}

#[derive(Debug, Default, Deserialize)]
struct OpenAiStreamFunction {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    arguments: Option<String>,
}

#[derive(Debug, Deserialize)]
struct OpenAiResponse {
    model: String,
    #[serde(default)]
    provider: Option<String>,
    choices: Vec<OpenAiChoice>,
    #[serde(default)]
    usage: Option<OpenAiUsage>,
}

#[derive(Debug, Deserialize)]
struct OpenAiChoice {
    message: OpenAiMessage,
    #[serde(default)]
    finish_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
struct OpenAiMessage {
    #[serde(default)]
    content: Option<String>,
    #[serde(default)]
    reasoning_content: Option<String>,
    #[serde(default)]
    tool_calls: Vec<OpenAiToolCall>,
}

#[derive(Debug, Deserialize)]
struct OpenAiToolCall {
    function: OpenAiToolFunction,
}

#[derive(Debug, Deserialize)]
struct OpenAiToolFunction {
    name: String,
    arguments: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ToolProbeArguments {
    supported: bool,
}

#[derive(Debug, Deserialize)]
struct OpenAiUsage {
    prompt_tokens: Option<u64>,
    completion_tokens: Option<u64>,
    #[serde(default)]
    cost: Option<Value>,
}

impl OpenAiUsage {
    fn exact_cost(&self) -> Option<String> {
        match self.cost.as_ref()? {
            Value::Number(value) => Some(value.to_string()),
            Value::String(value) if !value.trim().is_empty() => Some(value.clone()),
            _ => None,
        }
    }
}

async fn await_or_cancel<F, T>(
    future: F,
    cancellation: &CancellationToken,
) -> Result<T, ClientError>
where
    F: Future<Output = T>,
{
    tokio::select! {
        output = future => Ok(output),
        () = cancellation.cancelled() => Err(ClientError::Cancelled),
    }
}

fn call_site_name(value: CallSite) -> &'static str {
    match value {
        CallSite::Resolve => "resolve",
        CallSite::ProviderPreflight => "provider_preflight",
        CallSite::ThreadConversation => "thread_conversation",
        CallSite::FindingNarration => "finding_narration",
        CallSite::Grounding => "grounding",
        CallSite::SkillSelection => "skill_selection",
        CallSite::SkillPlanning => "skill_planning",
        CallSite::SkillNarration => "skill_narration",
        CallSite::DocumentSlot => "document_slot",
        CallSite::FileInsight => "file_insight",
        CallSite::CallScreen => "call_screen",
        CallSite::PilotPlanning => "pilot_planning",
        CallSite::ClaimExtraction => "claim_extraction",
        CallSite::RelationshipExtraction => "relationship_extraction",
        CallSite::EntailmentJudgement => "entailment_judgement",
        CallSite::PortfolioMembership => "portfolio_membership",
        CallSite::Choose => "choose",
        CallSite::Phrase => "phrase",
    }
}

fn data_class_name(value: DataClass) -> &'static str {
    match value {
        DataClass::Pseudonymized => "pseudonymized",
        DataClass::Confidential => "confidential",
    }
}

fn provider_tier_name(value: ProviderTier) -> &'static str {
    match value {
        ProviderTier::Local => "local",
        ProviderTier::Cloud => "cloud",
    }
}

pub fn error_code(error: &ClientError) -> String {
    match error {
        ClientError::Policy(_) => "policy_refused".into(),
        ClientError::Url(_) => "invalid_url".into(),
        ClientError::Json(_) => "invalid_json".into(),
        ClientError::Database(_) => "audit_database_error".into(),
        ClientError::Run(_) => "run_persistence_error".into(),
        ClientError::MissingCloudPin => "missing_cloud_pin".into(),
        ClientError::InvalidApiKey => "invalid_api_key".into(),
        ClientError::Request(_) => "network_error".into(),
        ClientError::HttpStatus { status, .. } => format!("http_{status}"),
        ClientError::ContextOverflow { .. } => "context_overflow".into(),
        ClientError::ResponseTooLarge => "response_too_large".into(),
        ClientError::Cancelled => "cancelled".into(),
        ClientError::InvalidResponse(_) => "invalid_response".into(),
        ClientError::Limits(_) => "role_limits".into(),
        ClientError::SchemaExhausted(_) => "schema_retries_exhausted".into(),
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    #[error("Inference not checked: {0}")]
    Limits(String),
    #[error("Inference not checked after schema retries: {0}")]
    SchemaExhausted(String),
    #[error(transparent)]
    Policy(#[from] PolicyError),
    #[error(transparent)]
    Url(#[from] url::ParseError),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Database(#[from] DatabaseError),
    #[error(transparent)]
    Run(#[from] RunError),
    #[error("cloud provider must pin provider and quantization")]
    MissingCloudPin,
    #[error("provider API key was empty")]
    InvalidApiKey,
    #[error("LLM request failed: {0}")]
    Request(String),
    #[error("LLM provider returned HTTP {status}: {message}")]
    HttpStatus { status: u16, message: String },
    #[error("LLM request exceeded the model context: {message}")]
    ContextOverflow {
        n_keep: Option<u64>,
        n_ctx: Option<u64>,
        message: String,
    },
    #[error("LLM response exceeded 2 MB")]
    ResponseTooLarge,
    #[error("LLM request was cancelled")]
    Cancelled,
    #[error("LLM response was invalid: {0}")]
    InvalidResponse(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Deserialize, JsonSchema, PartialEq)]
    #[allow(dead_code)]
    struct FixtureOutput {
        value: String,
    }

    #[test]
    fn openrouter_request_carries_required_provider_preferences() {
        let provider = ProviderConfig {
            label: "OpenRouter".into(),
            base_url: Url::parse("https://openrouter.ai/api/v1/").unwrap(),
            model: "qwen/test".into(),
            api_key: Some("not-serialized-here".into()),
            openrouter_pin: Some(OpenRouterPin {
                provider: "provider-a".into(),
                quantization: "q5_k_m".into(),
            }),
        };
        let request = prepare_structured_request::<FixtureOutput>(
            &provider,
            &CloudPolicy {
                allowed_host: Some("openrouter.ai".into()),
                confidential_cloud_enabled: false,
            },
            DataClass::Pseudonymized,
            CallSite::FindingNarration,
            vec![],
            vec![],
            "fixture",
        )
        .unwrap();
        assert_eq!(
            request.body.provider,
            Some(OpenRouterPreferences {
                zdr: true,
                data_collection: "deny",
                require_parameters: true,
                only: vec!["provider-a".into()],
                allow_fallbacks: false,
                quantizations: vec!["q5_k_m".into()],
            })
        );
        let serialized = serde_json::to_string(&request.body).unwrap();
        assert!(!serialized.contains("not-serialized-here"));
    }

    #[tokio::test]
    async fn general_streams_obey_input_budget_and_queued_cancellation() {
        let provider = ProviderConfig {
            label: "Local".into(),
            base_url: Url::parse("http://127.0.0.1:9/v1").unwrap(),
            model: "fixture".into(),
            api_key: None,
            openrouter_pin: None,
        };
        let policy = CloudPolicy::default();
        let client = LlmClient::default();
        let request = prepare_chat_request(
            &provider,
            &policy,
            DataClass::Confidential,
            CallSite::ThreadConversation,
            vec![ChatMessage {
                role: "user".into(),
                content: "x".repeat(12_000),
            }],
            1024,
        )
        .unwrap();
        assert!(matches!(
            client
                .execute_chat_stream(&provider, &request, &CancellationToken::new(), |_| {})
                .await,
            Err(ClientError::Limits(_))
        ));
        let request = prepare_chat_request(
            &provider,
            &policy,
            DataClass::Confidential,
            CallSite::ThreadConversation,
            vec![],
            1024,
        )
        .unwrap();
        let _busy = client.queue.acquire().await.unwrap();
        let cancellation = CancellationToken::new();
        cancellation.cancel();
        assert!(matches!(
            client
                .execute_chat_stream(&provider, &request, &cancellation, |_| {})
                .await,
            Err(ClientError::Cancelled)
        ));
    }

    #[test]
    fn lm_studio_qwen_requests_disable_reasoning_without_widening_budgets() {
        let mut provider = ProviderConfig {
            label: "LM Studio".into(),
            base_url: Url::parse("http://127.0.0.1:1234/v1").unwrap(),
            model: "qwen/qwen3.5-9b".into(),
            api_key: None,
            openrouter_pin: None,
        };
        let plain = prepare_chat_request(
            &provider,
            &CloudPolicy::default(),
            DataClass::Confidential,
            CallSite::ThreadConversation,
            vec![],
            1024,
        )
        .unwrap();
        assert_eq!(plain.body.reasoning_effort, Some("none"));
        assert_eq!(plain.body.chat_template_kwargs, None);
        assert_eq!(plain.body.max_tokens, 1024);
        let structured = prepare_structured_request::<FixtureOutput>(
            &provider,
            &CloudPolicy::default(),
            DataClass::Confidential,
            CallSite::SkillPlanning,
            vec![],
            vec![],
            "fixture",
        )
        .unwrap();
        assert_eq!(structured.body.reasoning_effort, Some("none"));
        assert_eq!(structured.body.chat_template_kwargs, None);
        assert_eq!(structured.body.max_tokens, 512);
        provider.model = "custom-model".into();
        assert_eq!(bounded_reasoning(&provider), None);
        provider.model = "qwen/qwen3.5-9b".into();
        provider.label = "Other provider".into();
        assert_eq!(bounded_reasoning(&provider), None);
        provider.label = "LM Studio".into();
        provider.base_url = Url::parse("https://managed.example/v1").unwrap();
        assert_eq!(bounded_reasoning(&provider), None);
    }

    #[test]
    fn completion_endpoint_preserves_a_versioned_base_path() {
        assert_eq!(
            completion_endpoint(&Url::parse("http://127.0.0.1:1234/v1").unwrap())
                .unwrap()
                .as_str(),
            "http://127.0.0.1:1234/v1/chat/completions"
        );
    }

    #[test]
    fn plain_chat_completion_uses_content_not_reasoning() {
        let completion = parse_chat_completion(
            br#"{
                "model":"qwen/qwen3.5-9b",
                "choices":[{
                    "finish_reason":"stop",
                    "message":{"content":"\nready\n","reasoning_content":"private reasoning"}
                }],
                "usage":{"prompt_tokens":27,"completion_tokens":213}
            }"#,
        )
        .unwrap();
        assert_eq!(completion.content, "ready");
        assert_eq!(completion.usage.input_tokens, Some(27));
    }

    #[test]
    fn provider_error_body_exposes_context_numbers_without_request_data() {
        let message = provider_error_message(
            br#"{"error":"The number of tokens to keep is greater than the context length (n_keep: 15852>= n_ctx: 8192)."}"#,
        )
        .unwrap();
        assert_eq!(tagged_number(&message, "n_keep:"), Some(15_852));
        assert_eq!(tagged_number(&message, "n_ctx:"), Some(8_192));
    }

    #[test]
    fn response_records_the_actually_served_model_and_provider() {
        let completion: StructuredCompletion<FixtureOutput> = parse_completion(
            br#"{
                "model":"served-model-v2",
                "provider":"inference-provider-b",
                "choices":[{"message":{"content":"{\"value\":\"exact\"}"}}],
                "usage":{"prompt_tokens":12,"completion_tokens":4,"cost":0.000042}
            }"#,
        )
        .unwrap();
        assert_eq!(completion.output.value, "exact");
        assert_eq!(completion.served_model, "served-model-v2");
        assert_eq!(
            completion.served_provider.as_deref(),
            Some("inference-provider-b")
        );
        assert_eq!(completion.usage.input_tokens, Some(12));
        assert_eq!(
            completion.usage.estimated_cost_usd.as_deref(),
            Some("0.000042")
        );
    }

    #[test]
    fn structured_response_accepts_qwen_reasoning_content_when_content_is_empty() {
        let completion: StructuredCompletion<FixtureOutput> = parse_completion(
            br#"{
                "model":"qwen/qwen3.5-9b",
                "choices":[{"message":{
                    "content":"",
                    "reasoning_content":"{\"value\":\"from reasoning\"}"
                }}]
            }"#,
        )
        .unwrap();
        assert_eq!(completion.output.value, "from reasoning");
    }

    #[test]
    fn provider_debug_output_never_exposes_the_api_key() {
        let provider = ProviderConfig {
            label: "OpenRouter".into(),
            base_url: Url::parse("https://openrouter.ai/api/v1/").unwrap(),
            model: "qwen/test".into(),
            api_key: Some("sk-secret-value".into()),
            openrouter_pin: None,
        };
        let rendered = format!("{provider:?}");
        assert!(rendered.contains("[REDACTED]"));
        assert!(!rendered.contains("sk-secret-value"));
    }

    #[test]
    fn tool_preflight_requires_the_exact_typed_call() {
        let completion = parse_tool_probe(
            br#"{
                "model":"served-tool-model",
                "provider":"local-runtime",
                "choices":[{"message":{"content":null,"tool_calls":[{
                    "function":{"name":"preflight_ack","arguments":"{\"supported\":true}"}
                }]}}],
                "usage":{"prompt_tokens":9,"completion_tokens":2}
            }"#,
            "preflight_ack",
        )
        .unwrap();
        assert_eq!(completion.served_model, "served-tool-model");
        assert_eq!(completion.usage.output_tokens, Some(2));

        assert!(
            parse_tool_probe(
                br#"{"model":"m","choices":[{"message":{"content":"ok","tool_calls":[]}}]}"#,
                "preflight_ack"
            )
            .is_err()
        );
    }

    #[test]
    fn generic_tool_completion_discards_prose_and_requires_one_exact_call() {
        let completion: StructuredCompletion<FixtureOutput> = parse_tool_completion(
            br#"{
                "model":"served-tool-model",
                "provider":"local-runtime",
                "choices":[{"message":{"content":"ignore this prose","tool_calls":[{
                    "function":{"name":"emit_interpretation","arguments":"{\"value\":\"qualitative only\"}"}
                }]}}]
            }"#,
            "emit_interpretation",
        )
        .unwrap();
        assert_eq!(completion.output.value, "qualitative only");
        assert!(
            parse_tool_completion::<FixtureOutput>(
                br#"{"model":"m","choices":[{"message":{"content":"prose","tool_calls":[]}}]}"#,
                "emit_interpretation"
            )
            .is_err()
        );
    }

    #[test]
    fn streamed_tool_arguments_reassemble_before_deserialization() {
        let mut stream = ToolStreamAccumulator::default();
        let first = br#"data: {"model":"served","provider":"local","choices":[{"delta":{"tool_calls":[{"index":0,"function":{"name":"emit_interpretation","arguments":"{\"value\":\"qual"}}]}}]}"#;
        let second = br#"data: {"model":"served","choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"itative only\"}"}}]}}],"usage":{"prompt_tokens":8,"completion_tokens":3}}"#;
        assert!(stream.apply_frame(first).unwrap().is_some());
        assert!(stream.apply_frame(second).unwrap().is_some());
        let completion: StructuredCompletion<FixtureOutput> =
            stream.finish("emit_interpretation").unwrap();
        assert_eq!(completion.output.value, "qualitative only");
        assert_eq!(completion.served_model, "served");
        assert_eq!(completion.usage.output_tokens, Some(3));
    }

    #[test]
    fn streamed_chat_deltas_reassemble_without_reasoning_content() {
        let mut stream = ChatStreamAccumulator::default();
        let first = br#"data: {"model":"served","provider":"local","choices":[{"delta":{"content":"Working "}}]}"#;
        let second = br#"data: {"model":"served","choices":[{"delta":{"content":"capital","reasoning_content":"private chain"}}],"usage":{"prompt_tokens":8,"completion_tokens":2}}"#;
        assert_eq!(
            stream.apply_frame(first).unwrap().as_deref(),
            Some("Working ")
        );
        assert_eq!(
            stream.apply_frame(second).unwrap().as_deref(),
            Some("capital")
        );
        let completion = stream.finish().unwrap();
        assert_eq!(completion.content, "Working capital");
        assert_eq!(completion.served_model, "served");
        assert_eq!(completion.usage.output_tokens, Some(2));
    }

    #[test]
    fn sse_frames_survive_chunk_boundaries() {
        let mut buffer = b"data: {\"one\":1}\n\ndata: {\"two\"".to_vec();
        assert_eq!(
            take_sse_frame(&mut buffer).unwrap(),
            b"data: {\"one\":1}".to_vec()
        );
        buffer.extend_from_slice(b":2}\n\n");
        assert_eq!(
            take_sse_frame(&mut buffer).unwrap(),
            b"data: {\"two\":2}".to_vec()
        );
    }

    #[test]
    fn failed_cloud_attempt_is_exportable_without_sensitive_error_text() {
        let database = Database::open_in_memory().unwrap();
        let attempt = begin_egress(
            &database,
            None,
            CallSite::FindingNarration,
            DataClass::Pseudonymized,
            ProviderTier::Cloud,
        )
        .unwrap();
        fail_egress(
            &database,
            &attempt,
            &ClientError::Request("document text must never be persisted".into()),
        )
        .unwrap();
        let entries = crate::llm::audit::list(&database).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].outcome, "failed");
        assert_eq!(entries[0].error_code.as_deref(), Some("network_error"));
        let encoded = serde_json::to_string(&entries).unwrap();
        assert!(!encoded.contains("document text"));
    }
}
