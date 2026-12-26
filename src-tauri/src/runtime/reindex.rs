use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ReindexState {
    Idle,
    Running,
    Complete,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ReindexStatus {
    pub state: ReindexState,
    pub message: String,
}

impl ReindexStatus {
    pub fn idle() -> Self {
        Self {
            state: ReindexState::Idle,
            message: "Search index is ready".into(),
        }
    }

    pub fn running() -> Self {
        Self {
            state: ReindexState::Running,
            message: "Rebuilding local search; the last complete index remains available".into(),
        }
    }

    pub fn complete() -> Self {
        Self {
            state: ReindexState::Complete,
            message: "Local search rebuild complete".into(),
        }
    }

    pub fn failed(error: impl std::fmt::Display) -> Self {
        Self {
            state: ReindexState::Failed,
            message: format!("Search rebuild failed; the prior index was retained: {error}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failure_state_never_claims_the_live_index_was_removed() {
        let status = ReindexStatus::failed("fixture failure");
        assert_eq!(status.state, ReindexState::Failed);
        assert!(status.message.contains("prior index was retained"));
    }
}
