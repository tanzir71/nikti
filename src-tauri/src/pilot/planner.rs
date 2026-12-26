//! Select a fixed public retrieval plan. A model can only classify a user's
//! request. It cannot provide steps, addresses, numbers or permissions.
use super::{AppState, Url, Value, json, read};
use crate::llm::{
    client::ChatMessage,
    policy::{CallSite, DataClass, on_device},
    preflight::InferenceState,
    prompts,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    #[default]
    Auto,
    Filing,
    Table,
    Suggest,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Filing,
    Table,
    Unsupported,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Suggestion {
    kind: Kind,
}

const CLARIFY: &str =
    "Choose Find a filing or Read a table, or describe the public document more precisely.";
const BUSY: &str = "The on-device model is unavailable. Choose a plan manually.";

pub(super) fn available(state: &AppState) -> bool {
    let status = state.inference.status();
    status.state == InferenceState::Ready
        && (status.json_schema_available || status.tool_calling_available)
        && state
            .inference
            .configuration()
            .base_url
            .and_then(|value| Url::parse(&value).ok())
            .is_some_and(|url| on_device(&url))
}

async fn classify(state: &AppState, goal: &str) -> Result<Kind, String> {
    if !available(state) {
        return Err(BUSY.into());
    }
    let _permit = state.inference_queue.try_acquire().map_err(|_| BUSY)?;
    let site = CallSite::PilotPlanning;
    let messages = vec![
        ChatMessage {
            role: "system".into(),
            content: prompts::for_site(site).system.into(),
        },
        ChatMessage {
            role: "user".into(),
            content: goal.to_owned(),
        },
    ];
    let cancel = CancellationToken::new();
    let request = state.inference.execute_required_tool::<Suggestion>(
        &state.database,
        None,
        site,
        DataClass::Confidential,
        messages,
        "classify_retrieval",
        "Choose the public retrieval category.",
        &cancel,
    );
    tokio::pin!(request);
    tokio::select! {
        result = &mut request => result.map(|r| r.output.kind).map_err(|_| BUSY.to_owned()),
        _ = tokio::time::sleep(std::time::Duration::from_secs(15)) => {
            cancel.cancel();
            // Allow the existing inference pipeline to finish its egress entry.
            let _ = request.await;
            Err("Planning timed out. Choose a plan manually.".into())
        }
    }
}

fn category(goal: &str, mode: Mode) -> Result<Option<Kind>, String> {
    let mut table = false;
    let mut filing = false;
    for word in goal.to_lowercase().split(|c: char| !c.is_alphanumeric()) {
        match word {
            "table" | "tables" | "rows" | "columns" | "جدول" | "الجداول" => table = true,
            "filing" | "filings" | "report" | "reports" | "register" | "pdf" | "document"
            | "documents" | "prospectus" | "disclosure" | "تقرير" | "إفصاح" => {
                filing = true
            }
            _ => {}
        }
    }
    match mode {
        Mode::Filing => Ok(Some(Kind::Filing)),
        Mode::Table => Ok(Some(Kind::Table)),
        Mode::Suggest => Ok(None),
        Mode::Auto if table => Ok(Some(Kind::Table)),
        Mode::Auto if filing => Ok(Some(Kind::Filing)),
        Mode::Auto => Err(CLARIFY.into()),
    }
}

fn steps(kind: Kind) -> Result<Value, String> {
    match kind {
        Kind::Filing => Ok(json!([
            "Open the public register",
            "Find the document",
            "Download the selected PDF",
            "Add it to the Library and read it"
        ])),
        Kind::Table => Ok(json!([
            "Open the public page",
            "Read its tables",
            "Save the reading in the Library"
        ])),
        Kind::Unsupported => Err(CLARIFY.into()),
    }
}

pub(super) const COMPARE: &str = "Compare with the earlier filing in the Library";

fn filing_steps(goal: &str, direct: bool) -> Result<Value, String> {
    let mut plan = steps(Kind::Filing)?;
    let steps = plan.as_array_mut().ok_or(CLARIFY)?;
    if direct {
        steps.drain(..2);
    }
    // Only the user's own request can add a local comparison. Register
    // headings, document text and model suggestions cannot trigger it.
    if goal
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .any(|word| {
            matches!(
                word,
                "compare"
                    | "comparison"
                    | "diff"
                    | "قارن"
                    | "وقارن"
                    | "مقارنة"
                    | "قارنه"
                    | "وقارنه"
            )
        })
    {
        steps.push(json!(COMPARE));
    }
    Ok(plan)
}

pub(super) async fn plan(
    state: &AppState,
    goal: &str,
    url: &Url,
    mode: Mode,
) -> Result<(&'static str, Value, bool), String> {
    read::check_goal(goal)?;
    if url.path().to_lowercase().ends_with(".pdf") {
        if mode == Mode::Table {
            return Err(
                "Enter the public web page containing the table. This address links to a PDF."
                    .into(),
            );
        }
        return Ok(("download", filing_steps(goal, true)?, false));
    }
    let choice = category(goal, mode)?;
    let kind = match choice {
        Some(kind) => kind,
        None => classify(state, goal).await?,
    };
    let plan = if kind == Kind::Filing {
        filing_steps(goal, false)?
    } else {
        steps(kind)?
    };
    Ok(("read", plan, choice.is_none()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comparison_is_local_and_follows_the_only_download() {
        let request = "Get Meridia’s latest annual report and compare it with last year’s.";
        let plan = filing_steps(request, false).unwrap();
        assert_eq!(plan[2], "Download the selected PDF");
        assert_eq!(plan[4], COMPARE);
        let direct = filing_steps(request, true).unwrap();
        assert_eq!(direct[0], plan[2]);
        assert_eq!(direct[2], COMPARE);
        assert_eq!(
            filing_steps("Save this filing", false).unwrap(),
            steps(Kind::Filing).unwrap()
        );
    }

    #[test]
    fn manual_and_recognized_requests_need_no_model() {
        assert_eq!(
            category("Read the TABLE on the register", Mode::Auto).unwrap(),
            Some(Kind::Table)
        );
        assert_eq!(
            category("Fetch a filing for Meridia", Mode::Auto).unwrap(),
            Some(Kind::Filing)
        );
        assert!(category("Get suitable results", Mode::Auto).is_err());
        assert_eq!(category("Results", Mode::Table).unwrap(), Some(Kind::Table));
        assert!(category("Results", Mode::Suggest).unwrap().is_none());
    }

    #[test]
    fn a_suggestion_is_never_an_action_or_an_approval() {
        for invalid in [
            json!({"kind":"table","decision":"once"}),
            json!({"kind":"filing","url":"https://example.org"}),
            json!({"kind":"download"}),
            json!({"kind":1}),
            json!({"kind":"filing","steps":["approve"]}),
        ] {
            assert!(serde_json::from_value::<Suggestion>(invalid).is_err());
        }
        assert!(steps(Kind::Unsupported).is_err());
        for text in [
            "Email the report",
            "Transfer funds",
            "Read the password table",
            "Read Excel",
        ] {
            assert!(read::check_goal(text).is_err());
        }
    }
}
