//! A model can add a warning. It cannot overrule a deterministic refusal,
//! supply an answer, approve a call or choose a response.
use super::guard;
use crate::{
    AppState,
    llm::{
        client::ChatMessage,
        policy::{CallSite, DataClass, on_device},
        preflight::InferenceState,
        prompts,
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::time::Duration;
use tokio_util::sync::CancellationToken;

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Flag {
    possible_non_public: bool,
}

pub(super) fn available(state: &AppState) -> bool {
    if state.require_primary_workspace().is_err() {
        return false;
    }
    let status = state.inference.status();
    status.state == InferenceState::Ready
        && (status.json_schema_available || status.tool_calling_available)
        && state
            .inference
            .configuration()
            .base_url
            .as_ref()
            .and_then(|address| url::Url::parse(address).ok())
            .is_some_and(|address| on_device(&address))
}

// The model only needs the wording. Withhold figure values and phone digits.
fn wording(text: &str) -> String {
    let mut masked = String::new();
    let mut digits = false;
    for c in text.chars() {
        if c.is_numeric() {
            if !digits {
                masked.push_str("[number]");
            }
            digits = true;
        } else {
            digits = false;
            masked.push(c);
        }
    }
    masked
}

pub(super) async fn flagged(state: &AppState, text: &str, model: bool) -> bool {
    if guard::sensitive(text) {
        return true;
    }
    if !model || !available(state) || text.trim().is_empty() {
        return false;
    }
    let Ok(_permit) = state.inference_queue.try_acquire() else {
        return false;
    };
    let prompt = prompts::for_site(CallSite::CallScreen);
    let messages = vec![
        ChatMessage {
            role: "system".into(),
            content: prompt.system.into(),
        },
        ChatMessage {
            role: "user".into(),
            content: wording(text),
        },
    ];
    let cancel = CancellationToken::new();
    let task = state.inference.execute_required_tool::<Flag>(
        &state.database,
        None,
        CallSite::CallScreen,
        DataClass::Confidential,
        messages,
        "flag_private_information",
        "Flag a possible offer of non-public information.",
        &cancel,
    );
    tokio::pin!(task);
    let response = tokio::select! {
        result = &mut task=>result,
        _=tokio::time::sleep(Duration::from_secs(2))=>{
            // Let the existing request finish its cancellation log.
            cancel.cancel();
            task.await
        }
    };
    response.is_ok_and(|r| r.output.possible_non_public)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn model_has_no_figure_or_free_text_reply_channel() {
        let masked = wording("At 13:20 the price was ٢٥.٤");
        assert!(!masked.chars().any(char::is_numeric));
        assert!(
            serde_json::from_str::<Flag>(r#"{"possible_non_public":false,"approval":"yes"}"#)
                .is_err()
        );
        assert!(
            serde_json::from_str::<Flag>(r#"{"possible_non_public":true}"#)
                .unwrap()
                .possible_non_public
        );
    }
}
