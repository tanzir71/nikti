//! Optional local OCR. Native Windows recognition remains the default on
//! Windows. No engine discovery or model loading initiates a connection.
use super::{OcrError, OcrSpan};
use crate::{
    AppState, Database,
    model_packs::{self, Kind, Progress},
    workspace,
};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use tauri::{State, WebviewWindow, ipc::Channel};
use tokio_util::sync::CancellationToken;

pub(crate) const FILES: [&str; 3] = ["det.onnx", "rec.onnx", "keys.txt"];
#[cfg(not(feature = "pp-ocr"))]
const UNAVAILABLE: &str = "This build does not include PP-OCR.";

fn models() -> Result<PathBuf, String> {
    Ok(workspace::root()?.join("models/pp-ocr"))
}
fn installed() -> bool {
    models().is_ok_and(|root| FILES.iter().all(|name| root.join(name).is_file()))
}

pub(crate) fn engine_available() -> Result<(), String> {
    #[cfg(feature = "pp-ocr")]
    {
        crate::onnx::runtime_path().map(|_| ())
    }
    #[cfg(not(feature = "pp-ocr"))]
    {
        Err(UNAVAILABLE.into())
    }
}

pub(crate) fn validate_pack(dir: &Path) -> Result<(), String> {
    #[cfg(feature = "pp-ocr")]
    {
        super::paddle::validate(dir).map_err(|e| e.to_string())
    }
    #[cfg(not(feature = "pp-ocr"))]
    {
        let _ = dir;
        Err(UNAVAILABLE.into())
    }
}

pub(crate) fn prefers_pack(database: &Database) -> Result<bool, OcrError> {
    if !cfg!(windows) {
        return Ok(true);
    }
    Ok(database.with_connection(|db| {
        db.prepare("SELECT 1 FROM app_metadata WHERE key='ocr.engine' AND value='pp-ocr'")?
            .exists([])
    })?)
}

pub(crate) fn recognize_pdf(
    use_pack: bool,
    bytes: &[u8],
    cancellation: &CancellationToken,
) -> Result<Vec<OcrSpan>, OcrError> {
    if !use_pack {
        return super::native_pdf(bytes, cancellation);
    }
    engine_available().map_err(OcrError::Platform)?;
    if !installed() {
        return Err(OcrError::Platform(
            "Install PP-OCR under Settings → Models to read scans.".into(),
        ));
    }
    #[cfg(feature = "pp-ocr")]
    {
        super::paddle::recognize(&models().map_err(OcrError::Platform)?, bytes, cancellation)
    }
    #[cfg(not(feature = "pp-ocr"))]
    {
        Err(OcrError::Platform(UNAVAILABLE.into()))
    }
}

#[tauri::command]
pub fn ocr_status(state: State<'_, AppState>) -> Result<Value, String> {
    let detail = engine_available().err();
    let present = installed();
    let selected = prefers_pack(&state.database).map_err(|e| e.to_string())?;
    Ok(
        json!({"native":cfg!(windows),"built":cfg!(feature="pp-ocr"),"detail":detail,
        "installed":present,"selected":selected}),
    )
}

#[tauri::command]
pub fn ocr_select(state: State<'_, AppState>, use_pack: bool) -> Result<(), String> {
    state.require_primary_workspace()?;
    if use_pack {
        engine_available()?;
        if !installed() {
            return Err("Install the recognition pack first.".into());
        }
    } else if !cfg!(windows) {
        return Err("Windows OCR is unavailable on this system.".into());
    }
    state
        .database
        .with_connection(|db| {
            db.execute(
                "INSERT INTO app_metadata(key,value) VALUES('ocr.engine',?1)
         ON CONFLICT(key) DO UPDATE SET value=excluded.value",
                [if use_pack { "pp-ocr" } else { "native" }],
            )
        })
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn ocr_install(
    window: WebviewWindow,
    state: State<'_, AppState>,
) -> Result<bool, String> {
    model_packs::install(Kind::Ocr, window, state).await
}

#[tauri::command]
pub async fn ocr_download(
    window: WebviewWindow,
    state: State<'_, AppState>,
    progress: Channel<Progress>,
) -> Result<bool, String> {
    model_packs::install_remote(Kind::Ocr, window, state, progress).await
}
