//! Speech pack command names are kept stable for the Settings webview.
use crate::{
    AppState,
    model_packs::{self, Kind, Progress},
};
use tauri::{State, WebviewWindow, ipc::Channel};

#[tauri::command]
pub async fn voice_install(
    window: WebviewWindow,
    state: State<'_, AppState>,
) -> Result<bool, String> {
    model_packs::install(Kind::Speech, window, state).await
}
#[tauri::command]
pub async fn voice_download(
    window: WebviewWindow,
    state: State<'_, AppState>,
    progress: Channel<Progress>,
) -> Result<bool, String> {
    model_packs::install_remote(Kind::Speech, window, state, progress).await
}

#[tauri::command]
pub async fn agent_voice_install(
    window: WebviewWindow,
    state: State<'_, AppState>,
) -> Result<bool, String> {
    model_packs::install(Kind::AgentVoice, window, state).await
}

#[tauri::command]
pub async fn agent_voice_download(
    window: WebviewWindow,
    state: State<'_, AppState>,
    progress: Channel<Progress>,
) -> Result<bool, String> {
    model_packs::install_remote(Kind::AgentVoice, window, state, progress).await
}

#[tauri::command]
pub async fn call_controls_install(
    window: WebviewWindow,
    state: State<'_, AppState>,
) -> Result<bool, String> {
    model_packs::install(Kind::CallControls, window, state).await
}

#[tauri::command]
pub async fn call_controls_download(
    window: WebviewWindow,
    state: State<'_, AppState>,
    progress: Channel<Progress>,
) -> Result<bool, String> {
    model_packs::install_remote(Kind::CallControls, window, state, progress).await
}
