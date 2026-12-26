use std::{
    collections::BTreeMap,
    sync::{
        Arc, RwLock,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use chrono::Utc;
use reqwest::header::{ACCEPT, AUTHORIZATION};
use rusqlite::OptionalExtension;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::json;
use tokio_util::sync::CancellationToken;
use ts_rs::TS;
use url::Url;
use uuid::Uuid;

use crate::{
    index::database::{Database, DatabaseError},
    runtime::run,
};

use super::{
    client::{
        ChatCompletion, ChatMessage, ClientError, LlmClient, OpenRouterPin, PreparedRequest,
        ProviderConfig, StructuredCompletion, TokenUsage, begin_egress, complete_egress,
        complete_egress_metadata, fail_egress, fail_egress_code, prepare_chat_request,
        prepare_structured_request,
    },
    policy::{CallSite, CloudPolicy, DataClass, ProviderTier, derive_provider_tier},
};

const MINIMUM_CONTEXT_LENGTH: u64 = 8_192;
pub const DEFAULT_LOCAL_MODEL: &str = "qwen/qwen3.5-9b";
const MAX_RESPONSE_BYTES: u64 = 2 * 1024 * 1024;
const TOOL_NAME: &str = "preflight_ack";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum InferenceState {
    Disabled,
    Checking,
    Ready,
    Unreachable,
    Incompatible,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ToolCallShape {
    Openai,
    Xml,
    Broken,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct InferenceStatus {
    pub state: InferenceState,
    pub message: String,
    pub provider_label: Option<String>,
    pub provider_tier: Option<String>,
    pub model: Option<String>,
    pub egress_active: bool,
    pub deterministic_features_available: bool,
    pub unavailable_features: Vec<String>,
    pub context_length: Option<u64>,
    pub plain_chat_available: bool,
    pub json_schema_available: bool,
    pub tool_calling_available: bool,
    pub tool_call_shape: ToolCallShape,
    pub checked_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct InferenceConfiguration {
    pub managed: bool,
    pub mode: String,
    pub base_url: Option<String>,
    pub model: Option<String>,
    pub provider_label: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct LocalInferenceInput {
    pub base_url: String,
    pub model: String,
    pub provider_label: String,
}

impl InferenceStatus {
    fn disabled() -> Self {
        Self {
            state: InferenceState::Disabled,
            message: "No language model is configured. Deterministic analysis and public data remain available.".into(),
            provider_label: None,
            provider_tier: None,
            model: None,
            egress_active: false,
            deterministic_features_available: true,
            unavailable_features: model_features(),
            context_length: None,
            plain_chat_available: false,
            json_schema_available: false,
            tool_calling_available: false,
            tool_call_shape: ToolCallShape::Broken,
            checked_at: None,
        }
    }

    fn checking(deployment: &Deployment) -> Self {
        Self {
            state: InferenceState::Checking,
            message: "Checking the configured model, JSON-schema output, and tool calling.".into(),
            provider_label: Some(deployment.provider.label.clone()),
            provider_tier: Some(tier_name(deployment.tier).into()),
            model: Some(deployment.provider.model.clone()),
            egress_active: deployment.tier == ProviderTier::Cloud,
            deterministic_features_available: true,
            unavailable_features: model_features(),
            context_length: None,
            plain_chat_available: false,
            json_schema_available: false,
            tool_calling_available: false,
            tool_call_shape: ToolCallShape::Broken,
            checked_at: None,
        }
    }

    fn ready(deployment: &Deployment, probe: ProbeResult) -> Self {
        let message = if deployment.tier == ProviderTier::Cloud {
            "Cloud inference is configured and verified. Pseudonymized narration may leave this device and every inference call is logged; detection and portfolio analysis remain local and deterministic."
        } else {
            "Local inference is ready. Detection, facts, evidence tables, and search remain deterministic and do not depend on the model."
        };
        Self {
            state: InferenceState::Ready,
            message: message.into(),
            provider_label: Some(deployment.provider.label.clone()),
            provider_tier: Some(tier_name(deployment.tier).into()),
            model: Some(deployment.provider.model.clone()),
            egress_active: deployment.tier == ProviderTier::Cloud,
            deterministic_features_available: true,
            unavailable_features: vec![],
            context_length: probe.context_length,
            plain_chat_available: true,
            json_schema_available: probe.json_schema_available,
            tool_calling_available: probe.tool_calling_available,
            tool_call_shape: probe.tool_call_shape,
            checked_at: Some(Utc::now().timestamp()),
        }
    }

    fn failed(deployment: Option<&Deployment>, state: InferenceState, detail: String) -> Self {
        let prefix = match state {
            InferenceState::Unreachable => "The configured model is not reachable",
            _ => "The configured model is incompatible",
        };
        Self {
            state,
            message: format!("{prefix}: {detail}. Deterministic analysis remains available."),
            provider_label: deployment.map(|value| value.provider.label.clone()),
            provider_tier: deployment.map(|value| tier_name(value.tier).into()),
            model: deployment.map(|value| value.provider.model.clone()),
            egress_active: deployment.is_some_and(|value| value.tier == ProviderTier::Cloud),
            deterministic_features_available: true,
            unavailable_features: model_features(),
            context_length: None,
            plain_chat_available: false,
            json_schema_available: false,
            tool_calling_available: false,
            tool_call_shape: ToolCallShape::Broken,
            checked_at: Some(Utc::now().timestamp()),
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct ProbeResult {
    context_length: Option<u64>,
    json_schema_available: bool,
    tool_calling_available: bool,
    tool_call_shape: ToolCallShape,
}

fn model_features() -> Vec<String> {
    vec![
        "narration".into(),
        "model-assisted relationship extraction".into(),
        "model-assisted claim extraction".into(),
    ]
}

#[derive(Clone)]
struct Deployment {
    provider: ProviderConfig,
    policy: CloudPolicy,
    tier: ProviderTier,
}

#[derive(Clone)]
#[allow(clippy::large_enum_variant)]
enum DeploymentConfiguration {
    Disabled,
    Ready(Deployment),
    Invalid(String),
}

pub struct InferenceManager {
    deployment: RwLock<DeploymentConfiguration>,
    managed: bool,
    status: Arc<RwLock<InferenceStatus>>,
    running: AtomicBool,
    llm: LlmClient,
    http: reqwest::Client,
}

impl InferenceManager {
    pub fn from_environment() -> Self {
        Self::from_values(|key| std::env::var(key).ok())
    }

    pub fn input_budget(&self, site: CallSite) -> usize {
        let Ok(caps) = super::harness::budget(site) else {
            return 0;
        };
        self.status().context_length.map_or(caps.input, |window| {
            caps.input.min(
                usize::try_from(window)
                    .unwrap_or(usize::MAX)
                    .saturating_sub(caps.output as usize)
                    .saturating_sub(super::harness::RETRY_RESERVE),
            )
        })
    }

    pub fn from_environment_and_database(database: &Database) -> Self {
        Self::from_values_and_database(database, |key| std::env::var(key).ok())
    }

    fn from_values_and_database(database: &Database, get: impl Fn(&str) -> Option<String>) -> Self {
        let environment = parse_deployment(get);
        if !matches!(environment, DeploymentConfiguration::Disabled) {
            return Self::from_deployment(environment, true);
        }
        let persisted = load_local_deployment(database).unwrap_or_else(|| {
            local_deployment(&LocalInferenceInput {
                base_url: "http://127.0.0.1:1234/v1".into(),
                model: DEFAULT_LOCAL_MODEL.into(),
                provider_label: "LM Studio".into(),
            })
            .expect("default local configuration is valid")
        });
        Self::from_deployment(persisted, false)
    }

    pub(crate) fn from_values(get: impl Fn(&str) -> Option<String>) -> Self {
        let deployment = parse_deployment(get);
        let managed = !matches!(deployment, DeploymentConfiguration::Disabled);
        Self::from_deployment(deployment, managed)
    }

    fn from_deployment(deployment: DeploymentConfiguration, managed: bool) -> Self {
        let initial = match &deployment {
            DeploymentConfiguration::Disabled => InferenceStatus::disabled(),
            DeploymentConfiguration::Ready(value) => InferenceStatus::checking(value),
            DeploymentConfiguration::Invalid(error) => {
                InferenceStatus::failed(None, InferenceState::Incompatible, error.clone())
            }
        };
        Self {
            deployment: RwLock::new(deployment),
            managed,
            status: Arc::new(RwLock::new(initial)),
            running: AtomicBool::new(false),
            llm: LlmClient::default(),
            http: crate::egress::builder()
                .connect_timeout(Duration::from_secs(3))
                .timeout(Duration::from_secs(30))
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .expect("static inference preflight HTTP configuration is valid"),
        }
    }

    pub fn queue(&self) -> Arc<tokio::sync::Semaphore> {
        self.llm.queue.clone()
    }

    #[cfg(test)]
    pub(crate) fn ready_for_test(base_url: &str) -> Self {
        let deployment = local_deployment(&LocalInferenceInput {
            base_url: base_url.into(),
            model: "mock-model".into(),
            provider_label: "Mock local provider".into(),
        })
        .expect("test provider URL is valid");
        let manager = Self::from_deployment(deployment.clone(), false);
        let DeploymentConfiguration::Ready(deployment) = deployment else {
            panic!("test provider must be ready");
        };
        manager.set_status(InferenceStatus::ready(
            &deployment,
            ProbeResult {
                context_length: Some(32_768),
                json_schema_available: true,
                tool_calling_available: true,
                tool_call_shape: ToolCallShape::Openai,
            },
        ));
        manager
    }

    pub fn status(&self) -> InferenceStatus {
        self.status
            .read()
            .expect("inference status lock poisoned")
            .clone()
    }

    pub(crate) fn defer_probe(&self) {
        let mut status = self.status.write().expect("inference status lock poisoned");
        if status.state == InferenceState::Checking {
            status.state = InferenceState::Disabled;
            status.egress_active = false;
            status.message = "Offline. Check your configured model when ready.".into();
        }
    }

    pub fn should_probe(&self) -> bool {
        matches!(
            &*self
                .deployment
                .read()
                .expect("inference deployment lock poisoned"),
            DeploymentConfiguration::Ready(_)
        )
    }

    pub fn configuration(&self) -> InferenceConfiguration {
        let deployment = self
            .deployment
            .read()
            .expect("inference deployment lock poisoned");
        match &*deployment {
            DeploymentConfiguration::Ready(value) => InferenceConfiguration {
                managed: self.managed,
                mode: if self.managed { "managed" } else { "local" }.into(),
                base_url: Some(value.provider.base_url.to_string()),
                model: Some(value.provider.model.clone()),
                provider_label: Some(value.provider.label.clone()),
            },
            DeploymentConfiguration::Disabled => InferenceConfiguration {
                managed: self.managed,
                mode: "unconfigured".into(),
                base_url: None,
                model: None,
                provider_label: None,
            },
            DeploymentConfiguration::Invalid(_) => InferenceConfiguration {
                managed: self.managed,
                mode: if self.managed { "managed" } else { "local" }.into(),
                base_url: None,
                model: None,
                provider_label: None,
            },
        }
    }

    pub(crate) fn disable(&self,database:&Database)->Result<(),String>{
        if self.managed{return Err("This model is managed by the environment.".into());}
        database.with_connection(|db|db.execute("INSERT INTO app_metadata(key,value) VALUES('local_inference_config','null')
            ON CONFLICT(key) DO UPDATE SET value='null'",[])).map_err(|e|e.to_string())?;
        self.set_deployment(DeploymentConfiguration::Disabled);
        self.set_status(InferenceStatus::disabled());
        Ok(())
    }

    pub(crate) async fn try_configuration(
        db: &Database, input: &LocalInferenceInput,
    ) -> Result<InferenceStatus, String> {
        let temporary = Self::from_deployment(local_deployment(input)?, false);
        Ok(temporary.refresh(db).await)
    }

    pub(crate) fn use_configuration(
        &self, db: &Database, input: LocalInferenceInput, status: &InferenceStatus,
    ) -> Result<(), String> {
        self.configure_local(db, input)?;
        self.set_status(status.clone());
        Ok(())
    }

    pub fn configure_local(
        &self,
        database: &Database,
        input: LocalInferenceInput,
    ) -> Result<(), String> {
        if self.managed {
            return Err("inference is managed by the deployment and cannot be changed here".into());
        }
        if self.running.load(Ordering::Acquire) {
            return Err("wait for the current inference check to finish".into());
        }
        let deployment = local_deployment(&input)?;
        let persisted_input = match &deployment {
            DeploymentConfiguration::Ready(value) => LocalInferenceInput {
                base_url: value.provider.base_url.to_string(),
                model: value.provider.model.clone(),
                provider_label: value.provider.label.clone(),
            },
            DeploymentConfiguration::Disabled | DeploymentConfiguration::Invalid(_) => {
                return Err("local inference configuration is incomplete".into());
            }
        };
        let encoded = serde_json::to_string(&persisted_input).map_err(|error| error.to_string())?;
        database
            .with_connection(|connection| {
                connection.execute(
                    "INSERT INTO app_metadata (key, value) VALUES ('local_inference_config', ?1)
                     ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                    [&encoded],
                )?;
                Ok(())
            })
            .map_err(|error| error.to_string())?;
        self.set_deployment(deployment);
        Ok(())
    }

    pub async fn refresh(&self, database: &Database) -> InferenceStatus {
        let deployment = self
            .deployment
            .read()
            .expect("inference deployment lock poisoned")
            .clone();
        let DeploymentConfiguration::Ready(deployment) = deployment else {
            return self.status();
        };
        if self.running.swap(true, Ordering::AcqRel) {
            return self.status();
        }
        self.set_status(InferenceStatus::checking(&deployment));
        let cancellation = CancellationToken::new();
        let next = match self.probe(database, &deployment, &cancellation).await {
            Ok(probe) => InferenceStatus::ready(&deployment, probe),
            Err(PreflightError::Unreachable(error)) => {
                InferenceStatus::failed(Some(&deployment), InferenceState::Unreachable, error)
            }
            Err(error) => InferenceStatus::failed(
                Some(&deployment),
                InferenceState::Incompatible,
                error.to_string(),
            ),
        };
        self.set_status(next.clone());
        self.running.store(false, Ordering::Release);
        next
    }

    /// Performs the smallest useful liveness check for a configured local provider.
    /// Healthy providers only serve `/models`; a recovered provider receives the
    /// full capability probe before it is marked ready again.
    pub async fn quick_check(&self, database: &Database) -> InferenceStatus {
        let deployment = self
            .deployment
            .read()
            .expect("inference deployment lock poisoned")
            .clone();
        let DeploymentConfiguration::Ready(deployment) = deployment else {
            return self.status();
        };
        if deployment.tier != ProviderTier::Local || self.running.swap(true, Ordering::AcqRel) {
            return self.status();
        }

        let previous = self.status();
        let cancellation = CancellationToken::new();
        let result = self
            .probe_models(database, &deployment, &cancellation)
            .await;
        self.running.store(false, Ordering::Release);

        match result {
            Ok(context_length) if previous.state == InferenceState::Ready => {
                let mut next = previous;
                next.checked_at = Some(Utc::now().timestamp());
                next.context_length = context_length.or(next.context_length);
                self.set_status(next.clone());
                next
            }
            Ok(_) => self.refresh(database).await,
            Err(PreflightError::Unreachable(error)) => {
                let next =
                    InferenceStatus::failed(Some(&deployment), InferenceState::Unreachable, error);
                self.set_status(next.clone());
                next
            }
            Err(error) => {
                let next = InferenceStatus::failed(
                    Some(&deployment),
                    InferenceState::Incompatible,
                    error.to_string(),
                );
                self.set_status(next.clone());
                next
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn execute_required_tool<T>(
        &self,
        database: &Database,
        run_id: Option<Uuid>,
        call_site: CallSite,
        data_class: DataClass,
        messages: Vec<ChatMessage>,
        tool_name: &str,
        tool_description: &str,
        cancellation: &CancellationToken,
    ) -> Result<StructuredCompletion<T>, InferenceCallError>
    where
        T: DeserializeOwned + Serialize + JsonSchema,
    {
        self.execute_required_tool_with_progress(
            database,
            run_id,
            call_site,
            data_class,
            messages,
            tool_name,
            tool_description,
            cancellation,
            |_| {},
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn execute_required_tool_with_progress<T, F>(
        &self,
        database: &Database,
        run_id: Option<Uuid>,
        call_site: CallSite,
        data_class: DataClass,
        messages: Vec<ChatMessage>,
        tool_name: &str,
        tool_description: &str,
        cancellation: &CancellationToken,
        on_progress: F,
    ) -> Result<StructuredCompletion<T>, InferenceCallError>
    where
        T: DeserializeOwned + Serialize + JsonSchema,
        F: FnMut(usize),
    {
        self.execute_required_tool_schema_with_progress(
            database,
            run_id,
            call_site,
            data_class,
            messages,
            tool_name,
            tool_description,
            serde_json::to_value(schemars::schema_for!(T))?,
            cancellation,
            on_progress,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn execute_required_tool_with_schema<T>(
        &self,
        database: &Database,
        run_id: Option<Uuid>,
        call_site: CallSite,
        data_class: DataClass,
        messages: Vec<ChatMessage>,
        tool_name: &str,
        tool_description: &str,
        schema: serde_json::Value,
        cancellation: &CancellationToken,
    ) -> Result<StructuredCompletion<T>, InferenceCallError>
    where
        T: DeserializeOwned + Serialize + JsonSchema,
    {
        self.execute_required_tool_schema_with_progress(
            database,
            run_id,
            call_site,
            data_class,
            messages,
            tool_name,
            tool_description,
            schema,
            cancellation,
            |_| {},
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn execute_required_tool_schema_with_progress<T, F>(
        &self,
        database: &Database,
        run_id: Option<Uuid>,
        call_site: CallSite,
        data_class: DataClass,
        messages: Vec<ChatMessage>,
        tool_name: &str,
        tool_description: &str,
        schema: serde_json::Value,
        cancellation: &CancellationToken,
        mut on_progress: F,
    ) -> Result<StructuredCompletion<T>, InferenceCallError>
    where
        T: DeserializeOwned + Serialize + JsonSchema,
        F: FnMut(usize),
    {
        let status = self.status();
        if status.state != InferenceState::Ready {
            return Err(InferenceCallError::Unavailable(status.message));
        }
        if !status.tool_calling_available && !status.json_schema_available {
            return Err(InferenceCallError::Unavailable(
                "the configured model supports neither required tool calls nor strict JSON-schema output"
                    .into(),
            ));
        }
        let use_tool_call = status.tool_calling_available;
        let deployment = self
            .deployment
            .read()
            .expect("inference deployment lock poisoned")
            .clone();
        let DeploymentConfiguration::Ready(deployment) = deployment else {
            return Err(InferenceCallError::Unavailable(self.status().message));
        };
        if tool_name.is_empty()
            || tool_name.len() > 64
            || !tool_name
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte == b'_')
        {
            return Err(InferenceCallError::InvalidToolName);
        }
        let tool = json!({
            "type": "function",
            "function": {
                "name": tool_name,
                "description": tool_description,
                "strict": true,
                "parameters": schema.clone(),
            }
        });
        let prepared = prepare_structured_request::<T>(
            &deployment.provider,
            &deployment.policy,
            data_class,
            call_site,
            messages,
            use_tool_call.then_some(tool).into_iter().collect(),
            tool_name,
        );
        let mut request = match prepared {
            Ok(request) => request,
            Err(error) => {
                let attempt =
                    begin_egress(database, run_id, call_site, data_class, deployment.tier)?;
                super::client::fail_egress(database, &attempt, &error)?;
                return Err(error.into());
            }
        };
        request.context_length = status
            .context_length
            .and_then(|value| value.try_into().ok());
        if let Some(format) = request.body.response_format.as_mut() {
            format.json_schema.schema = schema;
            super::harness::validate(&request)?;
        }
        if use_tool_call {
            request.body.tool_choice = Some(tool_choice(tool_name));
        }
        let completion = match self
            .llm
            .execute_cached::<T>(
                database,
                &deployment.provider,
                &request,
                use_tool_call.then_some(tool_name),
                run_id,
                cancellation,
            )
            .await
        {
            Ok(completion) => completion,
            Err(error) => {
                self.mark_execution_failure(&deployment, &error);
                return Err(error.into());
            }
        };
        on_progress(0);
        Ok(completion)
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn execute_chat(
        &self,
        database: &Database,
        run_id: Option<Uuid>,
        call_site: CallSite,
        data_class: DataClass,
        messages: Vec<ChatMessage>,
        max_tokens: u64,
        cancellation: &CancellationToken,
    ) -> Result<ChatCompletion, InferenceCallError> {
        self.execute_chat_stream(
            database,
            run_id,
            call_site,
            data_class,
            messages,
            max_tokens,
            cancellation,
            |_| {},
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn execute_chat_stream<F>(
        &self,
        database: &Database,
        run_id: Option<Uuid>,
        call_site: CallSite,
        data_class: DataClass,
        messages: Vec<ChatMessage>,
        max_tokens: u64,
        cancellation: &CancellationToken,
        on_delta: F,
    ) -> Result<ChatCompletion, InferenceCallError>
    where
        F: FnMut(&str),
    {
        let status = self.status();
        if status.state != InferenceState::Ready {
            return Err(InferenceCallError::Unavailable(status.message));
        }
        let deployment = self
            .deployment
            .read()
            .expect("inference deployment lock poisoned")
            .clone();
        let DeploymentConfiguration::Ready(deployment) = deployment else {
            return Err(InferenceCallError::Unavailable(self.status().message));
        };
        let mut request = prepare_chat_request(
            &deployment.provider,
            &deployment.policy,
            data_class,
            call_site,
            messages,
            max_tokens,
        )?;
        request.context_length = status
            .context_length
            .and_then(|value| value.try_into().ok());
        let attempt = (deployment.tier == ProviderTier::Cloud)
            .then(|| begin_egress(database, run_id, call_site, data_class, deployment.tier))
            .transpose()?;
        if let Some(attempt) = attempt.as_ref() {
            super::client::record_egress_prompt(database, attempt, &request)?;
        }
        let completion = match self
            .llm
            .execute_chat_stream(&deployment.provider, &request, cancellation, on_delta)
            .await
        {
            Ok(completion) => completion,
            Err(error) => {
                if let Some(attempt) = attempt.as_ref() {
                    let _ = fail_egress(database, attempt, &error);
                }
                return Err(error.into());
            }
        };
        if let Some(attempt) = attempt.as_ref() {
            super::client::record_egress_prompt(database, attempt, &request)?;
            complete_egress_metadata(
                database,
                attempt,
                completion
                    .served_provider
                    .as_deref()
                    .unwrap_or(tier_name(deployment.tier)),
                Some(&completion.served_model),
                &completion.usage,
            )?;
        }
        if let Some(run_id) = run_id {
            run::record_served_inference(
                database,
                run_id,
                tier_name(deployment.tier),
                completion.served_provider.as_deref().unwrap_or("local"),
                &completion.served_model,
            )?;
        }
        Ok(completion)
    }

    fn set_status(&self, status: InferenceStatus) {
        *self.status.write().expect("inference status lock poisoned") = status;
    }

    fn mark_execution_failure(&self, deployment: &Deployment, error: &ClientError) {
        let state = match error {
            ClientError::Request(_) | ClientError::Cancelled => InferenceState::Unreachable,
            _ => InferenceState::Incompatible,
        };
        self.set_status(InferenceStatus::failed(
            Some(deployment),
            state,
            format!("Inference call failed: {error}"),
        ));
    }

    fn set_deployment(&self, deployment: DeploymentConfiguration) {
        *self
            .deployment
            .write()
            .expect("inference deployment lock poisoned") = deployment;
    }

    async fn probe(
        &self,
        database: &Database,
        deployment: &Deployment,
        cancellation: &CancellationToken,
    ) -> Result<ProbeResult, PreflightError> {
        let advertised_context_length = self
            .probe_models(database, deployment, cancellation)
            .await?;

        let plain = prepare_chat_request(
            &deployment.provider,
            &deployment.policy,
            DataClass::Pseudonymized,
            CallSite::ProviderPreflight,
            vec![ChatMessage {
                role: "user".into(),
                content: "Reply with exactly: ready".into(),
            }],
            256,
        )?;
        let plain_attempt = preflight_attempt(
            database,
            deployment,
            CallSite::ProviderPreflight,
            DataClass::Pseudonymized,
        )?;
        let plain_completion = match self
            .llm
            .execute_chat(&deployment.provider, &plain, cancellation)
            .await
        {
            Ok(completion) => completion,
            Err(error) => {
                if let Some(attempt) = plain_attempt.as_ref() {
                    let _ = fail_egress(database, attempt, &error);
                }
                return Err(classify_client_error(error));
            }
        };
        if let Some(attempt) = plain_attempt.as_ref() {
            complete_egress_metadata(
                database,
                attempt,
                plain_completion
                    .served_provider
                    .as_deref()
                    .unwrap_or(tier_name(deployment.tier)),
                Some(&plain_completion.served_model),
                &plain_completion.usage,
            )?;
        }

        let structured = prepare_structured_request::<StructuredProbe>(
            &deployment.provider,
            &deployment.policy,
            DataClass::Pseudonymized,
            CallSite::ProviderPreflight,
            vec![ChatMessage {
                role: "user".into(),
                content: "Return JSON with supported set to true. Do not add other fields.".into(),
            }],
            vec![],
            "provider_preflight",
        )?;
        let structured_attempt = preflight_attempt(
            database,
            deployment,
            CallSite::ProviderPreflight,
            DataClass::Pseudonymized,
        )?;
        let structured_completion: Result<StructuredCompletion<StructuredProbe>, ClientError> =
            self.llm
                .execute(&deployment.provider, &structured, cancellation)
                .await;
        let json_schema_available = match structured_completion {
            Ok(completion) if completion.output.supported => {
                if let Some(attempt) = structured_attempt.as_ref() {
                    complete_egress(database, attempt, &completion, &structured)?;
                }
                true
            }
            Ok(_) => {
                if let Some(attempt) = structured_attempt.as_ref() {
                    let _ = fail_egress_code(database, attempt, "invalid_response");
                }
                false
            }
            Err(error) => {
                if let Some(attempt) = structured_attempt.as_ref() {
                    let _ = fail_egress(database, attempt, &error);
                }
                false
            }
        };

        let tool_request = tool_probe_request(deployment)?;
        let tool_attempt = preflight_attempt(
            database,
            deployment,
            CallSite::ProviderPreflight,
            DataClass::Pseudonymized,
        )?;
        let tool_completion = self
            .llm
            .execute_tool_probe(&deployment.provider, &tool_request, TOOL_NAME, cancellation)
            .await;
        let (tool_calling_available, tool_call_shape) = match tool_completion {
            Ok(completion) => {
                let shape = if completion.openai_shape {
                    ToolCallShape::Openai
                } else {
                    ToolCallShape::Xml
                };
                if let Some(attempt) = tool_attempt.as_ref() {
                    let log_completion = StructuredCompletion {
                        output: (),
                        served_model: completion.served_model,
                        served_provider: completion.served_provider,
                        usage: completion.usage,
                    };
                    complete_egress(database, attempt, &log_completion, &tool_request)?;
                }
                (completion.openai_shape, shape)
            }
            Err(error) => {
                if let Some(attempt) = tool_attempt.as_ref() {
                    let _ = fail_egress(database, attempt, &error);
                }
                (false, ToolCallShape::Broken)
            }
        };
        let loaded_context_length = if deployment.tier == ProviderTier::Local {
            self.probe_loaded_context(database, deployment, cancellation)
                .await
        } else {
            None
        };
        Ok(ProbeResult {
            context_length: loaded_context_length
                .or(advertised_context_length)
                .or((deployment.tier == ProviderTier::Local).then_some(MINIMUM_CONTEXT_LENGTH)),
            json_schema_available,
            tool_calling_available,
            tool_call_shape,
        })
    }

    async fn probe_loaded_context(
        &self,
        database: &Database,
        deployment: &Deployment,
        cancellation: &CancellationToken,
    ) -> Option<u64> {
        let mut endpoint = deployment.provider.base_url.clone();
        endpoint.set_path("/api/v1/models");
        endpoint.set_query(None);
        endpoint.set_fragment(None);
        self.fetch_model_listing(
            database,
            deployment,
            cancellation,
            endpoint,
            |bytes, model| Ok(parse_native_models(bytes, model)),
        )
        .await
        .ok()
        .flatten()
    }

    async fn probe_models(
        &self,
        database: &Database,
        deployment: &Deployment,
        cancellation: &CancellationToken,
    ) -> Result<Option<u64>, PreflightError> {
        let endpoint = api_endpoint(&deployment.provider.base_url, "models")?;
        self.fetch_model_listing(database, deployment, cancellation, endpoint, parse_models)
            .await
    }

    async fn fetch_model_listing(
        &self,
        database: &Database,
        deployment: &Deployment,
        cancellation: &CancellationToken,
        endpoint: Url,
        parse: fn(&[u8], &str) -> Result<Option<u64>, PreflightError>,
    ) -> Result<Option<u64>, PreflightError> {
        let attempt = preflight_attempt(
            database,
            deployment,
            CallSite::ProviderPreflight,
            DataClass::Pseudonymized,
        )?;
        let mut request = self.http.get(endpoint).header(ACCEPT, "application/json");
        if let Some(key) = deployment.provider.api_key.as_deref() {
            request = request.header(AUTHORIZATION, format!("Bearer {key}"));
        }
        let response = tokio::select! {
            value = crate::egress::send(request,"model","Check model") => match value {
                Ok(response) => response,
                Err(error) => {
                    if let Some(attempt) = attempt.as_ref() {
                        let _ = fail_egress_code(database, attempt, "network_error");
                    }
                    return Err(PreflightError::Unreachable(error.to_string()));
                }
            },
            () = cancellation.cancelled() => {
                if let Some(attempt) = attempt.as_ref() {
                    let _ = fail_egress_code(database, attempt, "cancelled");
                }
                return Err(PreflightError::Unreachable("capability check was cancelled".into()));
            },
        };
        if !response.status().is_success() {
            if let Some(attempt) = attempt.as_ref() {
                let code = format!("http_{}", response.status().as_u16());
                let _ = fail_egress_code(database, attempt, &code);
            }
            return Err(PreflightError::Incompatible(format!(
                "model listing returned HTTP {}",
                response.status().as_u16()
            )));
        }
        if response
            .content_length()
            .is_some_and(|length| length > MAX_RESPONSE_BYTES)
        {
            if let Some(attempt) = attempt.as_ref() {
                let _ = fail_egress_code(database, attempt, "response_too_large");
            }
            return Err(PreflightError::Incompatible(
                "model listing exceeded 2 MB".into(),
            ));
        }
        let bytes = match response.bytes().await {
            Ok(bytes) => bytes,
            Err(error) => {
                if let Some(attempt) = attempt.as_ref() {
                    let _ = fail_egress_code(database, attempt, "network_error");
                }
                return Err(PreflightError::Unreachable(error.to_string()));
            }
        };
        if bytes.len() as u64 > MAX_RESPONSE_BYTES {
            if let Some(attempt) = attempt.as_ref() {
                let _ = fail_egress_code(database, attempt, "response_too_large");
            }
            return Err(PreflightError::Incompatible(
                "model listing exceeded 2 MB".into(),
            ));
        }
        let context_length = match parse(&bytes, &deployment.provider.model) {
            Ok(length) => length,
            Err(error) => {
                if let Some(attempt) = attempt.as_ref() {
                    let _ = fail_egress_code(database, attempt, "invalid_response");
                }
                return Err(error);
            }
        };
        if let Some(attempt) = attempt.as_ref() {
            complete_egress_metadata(
                database,
                attempt,
                tier_name(deployment.tier),
                Some(&deployment.provider.model),
                &TokenUsage {
                    input_tokens: None,
                    output_tokens: None,
                    estimated_cost_usd: None,
                },
            )?;
        }
        Ok(context_length)
    }
}

fn load_local_deployment(database: &Database) -> Option<DeploymentConfiguration> {
    let encoded = database
        .with_connection(|connection| {
            connection
                .query_row(
                    "SELECT value FROM app_metadata WHERE key = 'local_inference_config'",
                    [],
                    |row| row.get::<_, String>(0),
                )
                .optional()
        })
        .ok()
        .flatten()?;
    if encoded=="null"{return Some(DeploymentConfiguration::Disabled);}
    let input = match serde_json::from_str::<LocalInferenceInput>(&encoded) {
        Ok(input) => input,
        Err(error) => {
            return Some(DeploymentConfiguration::Invalid(format!(
                "saved local inference configuration is invalid: {error}"
            )));
        }
    };
    Some(local_deployment(&input).unwrap_or_else(DeploymentConfiguration::Invalid))
}

fn local_deployment(input: &LocalInferenceInput) -> Result<DeploymentConfiguration, String> {
    let url=url::Url::parse(&input.base_url).map_err(|err|err.to_string())?;
    if derive_provider_tier(&url)==ProviderTier::Cloud && url.scheme()=="https" &&
        url.host_str().is_some_and(crate::egress::approved_model) && url.username().is_empty()
        && url.password().is_none() && url.query().is_none() && url.fragment().is_none() {
        let policy=CloudPolicy{allowed_host:url.host_str().map(str::to_owned),confidential_cloud_enabled:false};
        return Ok(DeploymentConfiguration::Ready(Deployment{provider:ProviderConfig{
            label:validate_text(&input.provider_label,"provider label",80).map_err(str::to_owned)?.to_owned(),
            model:validate_text(&input.model,"model",240).map_err(str::to_owned)?.to_owned(),
            base_url:url,api_key:None,openrouter_pin:None},policy,tier:ProviderTier::Cloud}));
    }
    let values = BTreeMap::from([
        (crate::setting_name!("LLM_BASE_URL"), input.base_url.clone()),
        (crate::setting_name!("LLM_MODEL"), input.model.clone()),
        (
            crate::setting_name!("LLM_PROVIDER_LABEL"),
            input.provider_label.clone(),
        ),
    ]);
    match parse_deployment(|key| values.get(key).cloned()) {
        DeploymentConfiguration::Ready(mut deployment)
            if deployment.tier == ProviderTier::Local =>
        {
            if deployment.provider.base_url.path() == "/" {
                deployment.provider.base_url.set_path("/v1");
            }
            Ok(DeploymentConfiguration::Ready(deployment))
        }
        DeploymentConfiguration::Ready(_) => {
            Err("the desktop UI only accepts local or private-network model endpoints".into())
        }
        DeploymentConfiguration::Invalid(error) => Err(error),
        DeploymentConfiguration::Disabled => {
            Err("local inference configuration is incomplete".into())
        }
    }
}

fn parse_deployment(get: impl Fn(&str) -> Option<String>) -> DeploymentConfiguration {
    let values: BTreeMap<&str, Option<String>> = [
        crate::setting_name!("LLM_BASE_URL"),
        crate::setting_name!("LLM_MODEL"),
        crate::setting_name!("LLM_PROVIDER_LABEL"),
        crate::setting_name!("LLM_API_KEY"),
        crate::setting_name!("CLOUD_ALLOWED_HOST"),
        crate::setting_name!("CLOUD_CONFIDENTIAL_ENABLED"),
        crate::setting_name!("OPENROUTER_PROVIDER"),
        crate::setting_name!("OPENROUTER_QUANTIZATION"),
    ]
    .into_iter()
    .map(|key| (key, get(key).filter(|value| !value.trim().is_empty())))
    .collect();
    let any = values.values().any(Option::is_some);
    if !any {
        return DeploymentConfiguration::Disabled;
    }
    let result = (|| {
        let base = required(&values, crate::setting_name!("LLM_BASE_URL"))?;
        let model = validate_text(
            required(&values, crate::setting_name!("LLM_MODEL"))?,
            "model",
            200,
        )?;
        let base_url = Url::parse(base)
            .map_err(|_| concat!(crate::setting_name!("LLM_BASE_URL"), " is not a valid URL"))?;
        if base_url.username() != ""
            || base_url.password().is_some()
            || base_url.query().is_some()
            || base_url.fragment().is_some()
        {
            return Err(concat!(
                crate::setting_name!("LLM_BASE_URL"),
                " cannot contain credentials, a query, or a fragment"
            ));
        }
        if !matches!(base_url.scheme(), "http" | "https") {
            return Err(concat!(
                crate::setting_name!("LLM_BASE_URL"),
                " must use HTTP or HTTPS"
            ));
        }
        let tier = derive_provider_tier(&base_url);
        if tier == ProviderTier::Cloud && base_url.scheme() != "https" {
            return Err("cloud inference requires HTTPS");
        }
        let label = values
            .get(crate::setting_name!("LLM_PROVIDER_LABEL"))
            .and_then(Option::as_deref)
            .unwrap_or(if tier == ProviderTier::Local {
                "Local inference"
            } else {
                "OpenRouter"
            });
        let label = validate_text(label, "provider label", 80)?.to_owned();
        let api_key = values
            .get(crate::setting_name!("LLM_API_KEY"))
            .and_then(Option::as_ref)
            .cloned();
        let (policy, openrouter_pin) = if tier == ProviderTier::Cloud {
            let allowed_host = required(&values, crate::setting_name!("CLOUD_ALLOWED_HOST"))?;
            if api_key.is_none() {
                return Err(concat!(
                    "cloud inference requires ",
                    crate::setting_name!("LLM_API_KEY")
                ));
            }
            let policy = CloudPolicy {
                allowed_host: Some(allowed_host.to_owned()),
                confidential_cloud_enabled: strict_bool(
                    &values,
                    crate::setting_name!("CLOUD_CONFIDENTIAL_ENABLED"),
                    false,
                )?,
            };
            if !policy.allows(&base_url) {
                return Err(concat!(
                    "the model host must match ",
                    crate::setting_name!("CLOUD_ALLOWED_HOST")
                ));
            }
            (
                policy,
                Some(OpenRouterPin {
                    provider: validate_text(
                        required(&values, crate::setting_name!("OPENROUTER_PROVIDER"))?,
                        "OpenRouter provider",
                        160,
                    )?
                    .to_owned(),
                    quantization: validate_text(
                        required(&values, crate::setting_name!("OPENROUTER_QUANTIZATION"))?,
                        "OpenRouter quantization",
                        80,
                    )?
                    .to_owned(),
                }),
            )
        } else {
            (CloudPolicy::default(), None)
        };
        Ok::<_, &'static str>(Deployment {
            provider: ProviderConfig {
                label,
                base_url,
                model: model.to_owned(),
                api_key,
                openrouter_pin,
            },
            policy,
            tier,
        })
    })();
    match result {
        Ok(value) => DeploymentConfiguration::Ready(value),
        Err(error) => DeploymentConfiguration::Invalid(error.into()),
    }
}

fn required<'a>(
    values: &'a BTreeMap<&str, Option<String>>,
    key: &str,
) -> Result<&'a str, &'static str> {
    values
        .get(key)
        .and_then(Option::as_deref)
        .ok_or("inference deployment configuration is incomplete")
}

fn strict_bool(
    values: &BTreeMap<&str, Option<String>>,
    key: &str,
    default: bool,
) -> Result<bool, &'static str> {
    match values.get(key).and_then(Option::as_deref) {
        None => Ok(default),
        Some("true" | "1") => Ok(true),
        Some("false" | "0") => Ok(false),
        Some(_) => Err("inference policy booleans must be true, false, 1, or 0"),
    }
}

fn validate_text<'a>(value: &'a str, label: &str, max: usize) -> Result<&'a str, &'static str> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.chars().count() > max || trimmed.chars().any(char::is_control)
    {
        let _ = label;
        return Err("inference deployment configuration contains invalid text");
    }
    Ok(trimmed)
}

fn api_endpoint(base_url: &Url, leaf: &str) -> Result<Url, url::ParseError> {
    let mut base = base_url.clone();
    if !base.path().ends_with('/') {
        base.set_path(&format!("{}/", base.path()));
    }
    base.join(leaf)
}

fn tool_choice(tool_name: &str) -> serde_json::Value {
    json!({
        "type": "function",
        "function": { "name": tool_name }
    })
}

fn tool_probe_request(deployment: &Deployment) -> Result<PreparedRequest, PreflightError> {
    let mut request = prepare_structured_request::<StructuredProbe>(
        &deployment.provider,
        &deployment.policy,
        DataClass::Pseudonymized,
        CallSite::ProviderPreflight,
        vec![ChatMessage {
            role: "user".into(),
            content: format!(
                "Call {TOOL_NAME} exactly once with supported set to true. Do not answer in prose."
            ),
        }],
        vec![json!({
            "type": "function",
            "function": {
                "name": TOOL_NAME,
                "description": "Acknowledges that required tool calling is available.",
                "strict": true,
                "parameters": {
                    "type": "object",
                    "additionalProperties": false,
                    "properties": { "supported": { "type": "boolean", "const": true } },
                    "required": ["supported"]
                }
            }
        })],
        "tool_preflight",
    )?;
    request.body.tool_choice = Some(tool_choice(TOOL_NAME));
    Ok(request)
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct StructuredProbe {
    supported: bool,
}

#[derive(Debug, Deserialize)]
struct ModelsResponse {
    data: Vec<ModelRecord>,
}

#[derive(Debug, Deserialize)]
struct ModelRecord {
    id: String,
    #[serde(default, alias = "max_model_len")]
    context_length: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct NativeModelsResponse {
    models: Vec<NativeModelRecord>,
}

#[derive(Debug, Deserialize)]
struct NativeModelRecord {
    key: String,
    #[serde(default)]
    loaded_instances: Vec<NativeLoadedInstance>,
}

#[derive(Debug, Deserialize)]
struct NativeLoadedInstance {
    id: String,
    config: NativeLoadedConfig,
}

#[derive(Debug, Deserialize)]
struct NativeLoadedConfig {
    context_length: u64,
}

fn parse_native_models(bytes: &[u8], configured_model: &str) -> Option<u64> {
    let response: NativeModelsResponse = serde_json::from_slice(bytes).ok()?;
    let model = response
        .models
        .into_iter()
        .find(|model| model.key == configured_model)?;
    model
        .loaded_instances
        .iter()
        .find(|instance| instance.id == configured_model)
        .or_else(|| model.loaded_instances.first())
        .map(|instance| instance.config.context_length)
        .filter(|length| *length >= MINIMUM_CONTEXT_LENGTH)
}

fn parse_models(bytes: &[u8], configured_model: &str) -> Result<Option<u64>, PreflightError> {
    let response: ModelsResponse = serde_json::from_slice(bytes).map_err(|error| {
        PreflightError::Incompatible(format!("model listing was invalid: {error}"))
    })?;
    let model = response
        .data
        .into_iter()
        .find(|model| model.id == configured_model)
        .ok_or_else(|| {
            PreflightError::Incompatible(format!(
                "configured model {configured_model:?} was not returned by /models"
            ))
        })?;
    if model
        .context_length
        .is_some_and(|length| length < MINIMUM_CONTEXT_LENGTH)
    {
        return Err(PreflightError::Incompatible(format!(
            "model context length is below the required {MINIMUM_CONTEXT_LENGTH} tokens"
        )));
    }
    Ok(model.context_length)
}

fn preflight_attempt(
    database: &Database,
    deployment: &Deployment,
    call_site: CallSite,
    data_class: DataClass,
) -> Result<Option<crate::llm::client::EgressAttempt>, PreflightError> {
    begin_egress(database, None, call_site, data_class, deployment.tier)
        .map(Some)
        .map_err(Into::into)
}

fn classify_client_error(error: ClientError) -> PreflightError {
    match error {
        ClientError::Request(error) => PreflightError::Unreachable(error),
        ClientError::Cancelled => {
            PreflightError::Unreachable("capability check was cancelled".into())
        }
        other => PreflightError::Incompatible(other.to_string()),
    }
}

fn tier_name(tier: ProviderTier) -> &'static str {
    match tier {
        ProviderTier::Local => "local",
        ProviderTier::Cloud => "cloud",
    }
}

#[derive(Debug, thiserror::Error)]
enum PreflightError {
    #[error("{0}")]
    Unreachable(String),
    #[error("{0}")]
    Incompatible(String),
    #[error(transparent)]
    Client(#[from] ClientError),
    #[error(transparent)]
    Database(#[from] DatabaseError),
    #[error(transparent)]
    Url(#[from] url::ParseError),
}

#[derive(Debug, thiserror::Error)]
pub enum InferenceCallError {
    #[error("{0}")]
    Unavailable(String),
    #[error("internal inference tool name was invalid")]
    InvalidToolName,
    #[error(transparent)]
    Client(#[from] ClientError),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Run(#[from] crate::runtime::run::RunError),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manager(values: &[(&str, &str)]) -> InferenceManager {
        let values = values
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect::<BTreeMap<_, _>>();
        InferenceManager::from_values(|key| values.get(key).cloned())
    }

    #[tokio::test]
    #[ignore = "requires the explicitly running local LM Studio 9B model"]
    async fn live_lm_studio_9b_returns_a_bounded_streamed_general_answer() {
        let db = Database::open_in_memory().unwrap();
        let manager = InferenceManager::from_values_and_database(&db, |_| None);
        let status = manager.refresh(&db).await;
        assert_eq!(status.state, InferenceState::Ready, "{}", status.message);
        println!(
            "Live configuration: {:?}; status: {:?}",
            manager.configuration(),
            status
        );
        let mut streamed = String::new();
        let completion = manager
            .execute_chat_stream(
                &db,
                None,
                CallSite::ThreadConversation,
                DataClass::Confidential,
                vec![
                    ChatMessage {
                        role: "system".into(),
                        content: crate::runtime::grounding::GENERAL_QUESTION_PROMPT.into(),
                    },
                    ChatMessage {
                        role: "user".into(),
                        content: "Walk me through assessing cash flow. Keep it brief.".into(),
                    },
                ],
                1024,
                &CancellationToken::new(),
                |delta| streamed.push_str(delta),
            )
            .await;
        println!("Received {} streamed answer characters", streamed.len());
        let completion = completion.unwrap();
        assert!(completion.content.len() > 40);
        assert_eq!(streamed.trim(), completion.content.trim());
        assert!(
            completion
                .usage
                .output_tokens
                .is_some_and(|tokens| tokens <= 1024)
        );
        println!(
            "Live 9B: {} output tokens, structured={}, tools={}, answer={}",
            completion.usage.output_tokens.unwrap(),
            status.json_schema_available,
            status.tool_calling_available,
            completion.content
        );
    }

    #[test]
    fn local_default_is_9b_but_saved_and_managed_models_win() {
        let db = Database::open_in_memory().unwrap();
        let manager = InferenceManager::from_values_and_database(&db, |_| None);
        assert_eq!(
            manager.configuration().model.as_deref(),
            Some(DEFAULT_LOCAL_MODEL)
        );
        assert_eq!(
            manager.configuration().base_url.as_deref(),
            Some("http://127.0.0.1:1234/v1")
        );
        manager
            .configure_local(
                &db,
                LocalInferenceInput {
                    base_url: "http://127.0.0.1:1234/v1".into(),
                    model: "custom-model".into(),
                    provider_label: "LM Studio".into(),
                },
            )
            .unwrap();
        assert_eq!(
            InferenceManager::from_values_and_database(&db, |_| None)
                .configuration()
                .model
                .as_deref(),
            Some("custom-model")
        );
        let managed = InferenceManager::from_values_and_database(&db, |key| match key {
            crate::setting_name!("LLM_BASE_URL") => Some("http://127.0.0.1:1234/v1".into()),
            crate::setting_name!("LLM_MODEL") => Some("managed-model".into()),
            _ => None,
        });
        assert!(managed.configuration().managed);
        assert_eq!(
            managed.configuration().model.as_deref(),
            Some("managed-model")
        );
    }

    #[test]
    fn no_configuration_keeps_deterministic_features_available() {
        let manager = manager(&[]);
        let status = manager.status();
        assert_eq!(status.state, InferenceState::Disabled);
        assert!(status.deterministic_features_available);
        assert!(!status.egress_active);
        assert!(status.message.contains("remain available"));
    }

    #[test]
    fn a_remote_provider_is_cloud_even_when_labelled_local() {
        let manager = manager(&[
            (
                crate::setting_name!("LLM_BASE_URL"),
                "https://models.example/v1",
            ),
            (crate::setting_name!("LLM_MODEL"), "qwen/test"),
            (crate::setting_name!("LLM_PROVIDER_LABEL"), "LM Studio"),
            (crate::setting_name!("LLM_API_KEY"), "secret"),
            (crate::setting_name!("CLOUD_ALLOWED_HOST"), "models.example"),
            (crate::setting_name!("OPENROUTER_PROVIDER"), "provider-a"),
            (crate::setting_name!("OPENROUTER_QUANTIZATION"), "q5_k_m"),
        ]);
        let status = manager.status();
        assert_eq!(status.provider_tier.as_deref(), Some("cloud"));
        assert!(status.egress_active);
    }

    #[test]
    fn cloud_cannot_be_enabled_without_an_explicit_host() {
        let manager = manager(&[
            (
                crate::setting_name!("LLM_BASE_URL"),
                "https://openrouter.ai/api/v1",
            ),
            (crate::setting_name!("LLM_MODEL"), "qwen/test"),
            (crate::setting_name!("LLM_API_KEY"), "secret"),
            (crate::setting_name!("OPENROUTER_PROVIDER"), "provider-a"),
            (crate::setting_name!("OPENROUTER_QUANTIZATION"), "q5_k_m"),
        ]);
        assert_eq!(manager.status().state, InferenceState::Incompatible);
        assert!(!manager.should_probe());
    }

    #[test]
    fn a_host_change_requires_new_permission_before_probing() {
        let manager = manager(&[
            (
                crate::setting_name!("LLM_BASE_URL"),
                "https://different.example/api/v1",
            ),
            (crate::setting_name!("LLM_MODEL"), "qwen/test"),
            (crate::setting_name!("LLM_API_KEY"), "secret"),
            (crate::setting_name!("CLOUD_ALLOWED_HOST"), "models.example"),
            (crate::setting_name!("OPENROUTER_PROVIDER"), "provider-a"),
            (crate::setting_name!("OPENROUTER_QUANTIZATION"), "q5_k_m"),
        ]);
        assert_eq!(manager.status().state, InferenceState::Incompatible);
        assert!(!manager.should_probe());
    }

    #[test]
    fn model_listing_requires_the_exact_model_and_checks_context() {
        assert_eq!(
            parse_models(
                br#"{"data":[{"id":"qwen-local","context_length":32768}]}"#,
                "qwen-local"
            )
            .unwrap(),
            Some(32_768)
        );
        assert!(parse_models(br#"{"data":[{"id":"other"}]}"#, "qwen-local").is_err());
        assert!(
            parse_models(
                br#"{"data":[{"id":"qwen-local","context_length":4096}]}"#,
                "qwen-local"
            )
            .is_err()
        );
    }

    #[test]
    fn native_model_listing_uses_the_loaded_instance_context() {
        let bytes = br#"{
            "models":[{
                "key":"qwen/qwen3.5-9b",
                "loaded_instances":[{
                    "id":"qwen/qwen3.5-9b",
                    "config":{"context_length":8192}
                }]
            }]
        }"#;
        assert_eq!(parse_native_models(bytes, "qwen/qwen3.5-9b"), Some(8_192));
        assert_eq!(parse_native_models(bytes, "other"), None);
    }

    #[test]
    fn tool_probe_request_is_forced_and_schema_constrained() {
        let manager = manager(&[
            (
                crate::setting_name!("LLM_BASE_URL"),
                "http://127.0.0.1:1234/v1",
            ),
            (crate::setting_name!("LLM_MODEL"), "qwen-local"),
        ]);
        let configuration = manager
            .deployment
            .read()
            .expect("inference deployment lock poisoned");
        let DeploymentConfiguration::Ready(deployment) = &*configuration else {
            panic!("fixture deployment should be valid");
        };
        let request = tool_probe_request(deployment).unwrap();
        assert_eq!(
            request.endpoint,
            crate::llm::client::completion_endpoint(&deployment.provider.base_url).unwrap()
        );
        assert_eq!(request.body.tools.len(), 1);
        assert!(request.body.response_format.is_none());
        assert_eq!(request.body.tool_choice, Some(tool_choice(TOOL_NAME)));
        assert!(
            serde_json::to_string(&request.body)
                .unwrap()
                .contains(TOOL_NAME)
        );
    }

    #[test]
    fn desktop_local_configuration_persists_and_cloud_endpoints_are_refused() {
        let database = Database::open_in_memory().unwrap();
        let manager = manager(&[]);
        manager
            .configure_local(
                &database,
                LocalInferenceInput {
                    base_url: "http://127.0.0.1:1234/v1".into(),
                    model: "qwen-local".into(),
                    provider_label: "LM Studio".into(),
                },
            )
            .unwrap();
        let configuration = manager.configuration();
        assert_eq!(configuration.mode, "local");
        assert_eq!(configuration.model.as_deref(), Some("qwen-local"));
        assert!(load_local_deployment(&database).is_some());

        assert!(
            manager
                .configure_local(
                    &database,
                    LocalInferenceInput {
                        base_url: "https://models.example/v1".into(),
                        model: "remote".into(),
                        provider_label: "Remote".into(),
                    },
                )
                .is_err()
        );
    }

    #[test]
    fn desktop_local_configuration_normalizes_a_bare_openai_compatible_server_url() {
        let database = Database::open_in_memory().unwrap();
        let manager = manager(&[]);
        manager
            .configure_local(
                &database,
                LocalInferenceInput {
                    base_url: "http://127.0.0.1:1234".into(),
                    model: "qwen/qwen3.5-9b".into(),
                    provider_label: "LM Studio".into(),
                },
            )
            .unwrap();

        assert_eq!(
            manager.configuration().base_url.as_deref(),
            Some("http://127.0.0.1:1234/v1")
        );
        let reloaded = load_local_deployment(&database).unwrap();
        let DeploymentConfiguration::Ready(deployment) = reloaded else {
            panic!("persisted local deployment should be ready");
        };
        assert_eq!(
            deployment.provider.base_url.as_str(),
            "http://127.0.0.1:1234/v1"
        );
        assert_eq!(
            api_endpoint(&deployment.provider.base_url, "models")
                .unwrap()
                .as_str(),
            "http://127.0.0.1:1234/v1/models"
        );
        assert_eq!(
            crate::llm::client::completion_endpoint(&deployment.provider.base_url)
                .unwrap()
                .as_str(),
            "http://127.0.0.1:1234/v1/chat/completions"
        );
    }

    #[tokio::test]
    async fn quick_check_leaves_an_unconfigured_optional_model_disabled() {
        let database = Database::open_in_memory().unwrap();
        let manager = manager(&[]);

        let status = manager.quick_check(&database).await;

        assert_eq!(status.state, InferenceState::Disabled);
        assert!(status.deterministic_features_available);
        assert!(status.message.contains("remain available"));
    }
}
