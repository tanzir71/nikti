//! Model packs are executable input to the local inference library.
//! Only open packs from a trusted source. A digest detects corruption or a
//! substituted download, but cannot authenticate the manifest itself.

use crate::{AppState, egress, workspace};
use reqwest::Url;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::Mutex,
};
use tauri::{State, WebviewWindow, ipc::Channel};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};
use tokio::io::AsyncWriteExt;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

const MAX_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const MAX_MANIFEST: u64 = 32 * 1024;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Speech,
    AgentVoice,
    CallControls,
    Ocr,
}

impl Kind {
    fn directory(self) -> &'static str {
        match self {
            Self::Speech => "voice",
            Self::AgentVoice => "agent-voice",
            Self::CallControls => "call-controls",
            Self::Ocr => "pp-ocr",
        }
    }
    fn name(self) -> &'static str {
        match self {
            Self::Speech => "Whisper and Silero",
            Self::AgentVoice => "Kokoro and Smart Turn",
            Self::CallControls => "English call controls",
            Self::Ocr => "PP-OCR",
        }
    }
    fn files(self) -> &'static [&'static str] {
        match self {
            Self::Speech => &crate::voice::FILES,
            Self::AgentVoice => &crate::voice::speaking::FILES,
            Self::CallControls => &crate::voice::controls::FILES,
            Self::Ocr => &crate::runtime::ocr::FILES,
        }
    }
    fn file_size(self, name: &str, total: u64, bytes: u64) -> Result<u64, String> {
        let limit = match (self, name) {
            (Self::Ocr, "keys.txt") => 4 * 1024 * 1024,
            (Self::Ocr, _) => 512 * 1024 * 1024,
            (Self::Speech, _) => MAX_BYTES,
            (Self::AgentVoice, name) => crate::voice::speaking::limit(name),
            (Self::CallControls, name) => crate::voice::controls::limit(name),
        };
        if bytes > limit {
            return Err(format!(
                "{name} exceeds the {} MiB limit.",
                limit / 1024 / 1024
            ));
        }
        size(total, bytes)
    }
    fn available(self) -> Result<(), String> {
        match self {
            Self::Speech if cfg!(feature = "voice") => Ok(()),
            Self::Speech => Err("This build has no speech engine.".into()),
            Self::Ocr => crate::runtime::ocr::engine_available(),
            Self::AgentVoice | Self::CallControls => crate::voice::speaking::available(),
        }
    }
    fn validate(self, stage: &Path) -> Result<(), String> {
        match self {
            Self::Speech => {
                drop(crate::voice::load(stage, 1)?);
                Ok(())
            }
            Self::Ocr => crate::runtime::ocr::validate_pack(stage),
            Self::AgentVoice => crate::voice::speaking::validate(stage),
            Self::CallControls => crate::voice::controls::validate(stage),
        }
    }
}

const EXISTS: &str = "This model pack is already installed.";
type Checksums = BTreeMap<String, String>;
fn err(e: impl ToString) -> String {
    e.to_string()
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    version: u8,
    name: String,
    publisher: String,
    files: BTreeMap<String, Asset>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Asset {
    url: String,
    licence: String,
    bytes: u64,
    sha256: String,
}

fn label(text: &str) -> bool {
    !text.trim().is_empty()
        && text.len() <= 60
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b" .,+-_()/".contains(&b))
}

fn digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

fn size(total: u64, extra: u64) -> Result<u64, String> {
    total
        .checked_add(extra)
        .filter(|&n| extra > 0 && n <= MAX_BYTES)
        .ok_or_else(|| "Choose a complete pack no larger than 2 GiB.".into())
}

impl Manifest {
    fn review(&self, kind: Kind) -> Result<(String, u64), String> {
        if self.version != 1
            || !label(&self.name)
            || !label(&self.publisher)
            || self.files.len() != kind.files().len()
        {
            return Err(format!("Choose a version 1 {} manifest.", kind.name()));
        }
        let mut list = String::new();
        let mut total = 0;
        for &name in kind.files() {
            let asset = self
                .files
                .get(name)
                .ok_or_else(|| format!("Missing {name}."))?;
            total = kind.file_size(name, total, asset.bytes)?;
            if !label(&asset.licence) || !digest(&asset.sha256) {
                return Err(format!(
                    "Missing or invalid licence or checksum for {name}."
                ));
            }
            if asset.url.len() > 190
                || egress::public_file_url(&asset.url)
                    .is_none_or(|url| url.as_str() != asset.url || url.path() == "/")
            {
                return Err(format!("Use a direct public HTTPS address for {name}."));
            }
            list.push_str(&format!(
                "\n\n{name} · {} bytes · {}\n{}\nSHA-256 {}",
                asset.bytes, asset.licence, asset.url, asset.sha256
            ));
        }
        Ok((
            format!(
                "Download {} ({} bytes)?\nPublisher listed in file: {}\nOnly continue if you trust this manifest and accept the listed licences. The publisher has not been verified. The app will contact these addresses once.{}",
                self.name, total, self.publisher, list
            ),
            total,
        ))
    }
}

// Only this module can construct one, after the native approval dialog.
// The gate consumes one capability per file.
pub(crate) struct ApprovedFile(Url, Kind);
impl ApprovedFile {
    pub(crate) fn into_request(self) -> (Url, &'static str) {
        (
            self.0,
            match self.1 {
                Kind::Speech => "Approved speech model download",
                Kind::AgentVoice => "Approved agent voice model download",
                Kind::CallControls => "Approved call control model download",
                Kind::Ocr => "Approved OCR model download",
            },
        )
    }
}

pub(crate) fn regular_local_file(path: &Path) -> Result<fs::File, String> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use std::path::{Component, Prefix};
        if !matches!(path.components().next(),Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)))
        {
            return Err("Choose a file on a local drive.".into());
        }
        for part in path.ancestors().filter(|p| p.has_root()) {
            if part.symlink_metadata().map_err(err)?.file_attributes() & 0x400 != 0 {
                return Err("Choose local files outside links and cloud placeholders.".into());
            }
        }
    }
    if !path.symlink_metadata().map_err(err)?.is_file() {
        return Err("Choose regular local files.".into());
    }
    fs::File::open(path).map_err(err)
}

pub(crate) fn manifest<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, String> {
    let mut data = Vec::new();
    regular_local_file(path)?
        .take(MAX_MANIFEST + 1)
        .read_to_end(&mut data)
        .map_err(err)?;
    if data.len() as u64 > MAX_MANIFEST {
        return Err("The model manifest is too large.".into());
    }
    serde_json::from_slice(&data).map_err(|_| "Invalid model manifest.".into())
}

/// Only load the reviewed in-memory bytes into the local runtime. The
/// same limit applies to an offline model pack and a downloaded one.
#[cfg(feature = "pp-ocr")]
pub(crate) fn verified_ocr_file(dir: &Path, name: &str, limit: u64) -> Result<Vec<u8>, String> {
    verified_file(Kind::Ocr, dir, name, limit)
}

#[cfg(any(feature = "pp-ocr", feature = "agent-voice"))]
pub(crate) fn verified_file(
    kind: Kind,
    dir: &Path,
    name: &str,
    limit: u64,
) -> Result<Vec<u8>, String> {
    if limit == 0 || !kind.files().contains(&name) {
        return Err("Unexpected model file.".into());
    }
    let sums: Checksums = manifest(&dir.join("sha256.json"))?;
    if sums.len() != kind.files().len() {
        return Err("Unexpected model pack.".into());
    }
    let mut data = Vec::new();
    regular_local_file(&dir.join(name))?
        .take(limit + 1)
        .read_to_end(&mut data)
        .map_err(err)?;
    if data.is_empty() || data.len() as u64 > limit {
        return Err(format!("Invalid file size for {name}."));
    }
    if sums.get(name) != Some(&hex::encode(Sha256::digest(&data))) {
        return Err(format!("Checksum mismatch for {name}."));
    }
    Ok(data)
}

struct Stage(PathBuf, Kind);
impl Stage {
    fn create(kind: Kind) -> Result<Self, String> {
        let dir = workspace::root()?.join("models");
        fs::create_dir_all(&dir).map_err(err)?;
        if !dir.symlink_metadata().map_err(err)?.is_dir() {
            return Err("Invalid models directory.".into());
        }
        if dir.join(kind.directory()).try_exists().map_err(err)? {
            return Err(EXISTS.into());
        }
        let stage = dir.join(Uuid::new_v4().to_string());
        fs::create_dir(&stage).map_err(err)?;
        Ok(Self(stage, kind))
    }
    fn finish(
        self,
        db: &crate::Database,
        sums: &Checksums,
        source: Option<&Manifest>,
    ) -> Result<bool, String> {
        fs::write(
            self.0.join("sha256.json"),
            serde_json::to_vec_pretty(sums).map_err(err)?,
        )
        .map_err(err)?;
        if let Some(info) = source {
            fs::write(
                self.0.join(format!("{}-pack.json", self.1.directory())),
                serde_json::to_vec_pretty(info).map_err(err)?,
            )
            .map_err(err)?;
        }
        self.1.validate(&self.0)?;
        if db.active_workspace() == crate::contracts::WorkspaceId::Sample {
            return Err("The workspace changed.".into());
        }
        let target = self.0.with_file_name(self.1.directory());
        if target.try_exists().map_err(err)? {
            return Err(EXISTS.into());
        }
        fs::rename(&self.0, target).map_err(err)?;
        Ok(true)
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

static ACTIVE: Mutex<Option<CancellationToken>> = Mutex::new(None);
struct Install(CancellationToken);
impl Install {
    fn begin(kind: Kind, window: &WebviewWindow, state: &AppState) -> Result<Self, String> {
        state.require_primary_workspace()?;
        kind.available()?;
        if window.label() != "main" || !window.is_focused().map_err(err)? {
            return Err("Return to the main window to install models.".into());
        }
        if workspace::root()?
            .join("models")
            .join(kind.directory())
            .try_exists()
            .map_err(err)?
        {
            return Err(EXISTS.into());
        }
        let mut slot = ACTIVE.lock().map_err(err)?;
        if slot.is_some() {
            return Err("A model pack installation is already in progress.".into());
        }
        let token = CancellationToken::new();
        *slot = Some(token.clone());
        Ok(Self(token))
    }
}
impl Drop for Install {
    fn drop(&mut self) {
        if let Ok(mut slot) = ACTIVE.lock() {
            *slot = None;
        }
    }
}

pub(crate) async fn install(
    kind: Kind,
    window: WebviewWindow,
    state: State<'_, AppState>,
) -> Result<bool, String> {
    let install = Install::begin(kind, &window, &state)?;
    let db = state.database.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = install;
        let Some(dir) = window
            .dialog()
            .file()
            .set_title(format!("Select a local {} model pack", kind.name()))
            .blocking_pick_folder()
        else {
            return Ok(false);
        };
        let from = dir.into_path().map_err(err)?;
        let sums: Checksums = manifest(&from.join("sha256.json"))?;
        if sums.len() != kind.files().len() {
            return Err("Unexpected file list in sha256.json.".into());
        }
        let stage = Stage::create(kind)?;
        let mut total = 0;
        for &name in kind.files() {
            if _guard.0.is_cancelled() {
                return Ok(false);
            }
            let expected = sums
                .get(name)
                .filter(|s| digest(s))
                .ok_or_else(|| format!("Missing checksum for {name}."))?;
            let source = regular_local_file(&from.join(name))?;
            let length = source.metadata().map_err(err)?.len();
            total = kind.file_size(name, total, length)?;
            let path = stage.0.join(name);
            let mut output = fs::File::create_new(&path).map_err(err)?;
            let written = std::io::copy(&mut source.take(length + 1), &mut output).map_err(err)?;
            drop(output);
            let mut hash = Sha256::new();
            crate::file_hash::update(fs::File::open(path).map_err(err)?, &mut hash).map_err(err)?;
            if written != length || &hex::encode(hash.finalize()) != expected {
                return Err(format!("Checksum mismatch for {name}."));
            }
        }
        stage.finish(&db, &sums, None)
    })
    .await
    .map_err(err)?
}

fn choose(kind: Kind, window: WebviewWindow) -> Result<Option<(Manifest, u64)>, String> {
    let Some(file) = window
        .dialog()
        .file()
        .add_filter("Model manifest", &["json"])
        .set_title(format!("Review a trusted {}-pack.json", kind.directory()))
        .blocking_pick_file()
    else {
        return Ok(None);
    };
    let pack: Manifest = manifest(&file.into_path().map_err(err)?)?;
    let (review, total) = pack.review(kind)?;
    let approved = window
        .dialog()
        .message(review)
        .parent(&window)
        .title(format!("Review {} licences and addresses", kind.name()))
        .buttons(MessageDialogButtons::OkCancelCustom(
            "Download and install".into(),
            "Cancel".into(),
        ))
        .blocking_show();
    // Retain the exact reviewed data even if the source file changes.
    Ok(approved.then_some((pack, total)))
}

#[derive(Serialize)]
pub struct Progress {
    file: &'static str,
    received: u64,
    total: u64,
}

async fn download(
    stage: &Stage,
    pack: &Manifest,
    total: u64,
    progress: &Channel<Progress>,
) -> Result<Checksums, String> {
    let mut sums = Checksums::new();
    let mut received = 0;
    let kind = stage.1;
    for &name in kind.files() {
        let asset = &pack.files[name];
        progress
            .send(Progress {
                file: name,
                received,
                total,
            })
            .map_err(err)?;
        let url = egress::public_file_url(&asset.url).ok_or("Invalid download address.")?;
        let mut response = egress::pack_get(ApprovedFile(url, kind)).await?;
        if response.status() != reqwest::StatusCode::OK {
            return Err(format!(
                "Could not get {name} ({}). Redirects are disabled.",
                response.status().as_u16()
            ));
        }
        if response.content_length().is_some_and(|n| n != asset.bytes) {
            return Err(format!("Unexpected size for {name}."));
        }
        let file = tokio::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(stage.0.join(name))
            .await
            .map_err(err)?;
        let mut out = tokio::io::BufWriter::with_capacity(128 * 1024, file);
        let mut hash = Sha256::new();
        let mut written = 0u64;
        let mut last = received;
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| format!("Interrupted while downloading {name}."))?
        {
            written += chunk.len() as u64;
            if written > asset.bytes {
                return Err(format!("Oversize response for {name}."));
            }
            hash.update(&chunk);
            out.write_all(&chunk).await.map_err(err)?;
            received += chunk.len() as u64;
            if received - last >= total.div_ceil(200) || written == asset.bytes {
                progress
                    .send(Progress {
                        file: name,
                        received,
                        total,
                    })
                    .map_err(err)?;
                last = received;
            }
        }
        out.flush().await.map_err(err)?;
        if written != asset.bytes || hex::encode(hash.finalize()) != asset.sha256 {
            return Err(format!("Size or checksum mismatch for {name}."));
        }
        sums.insert(name.into(), asset.sha256.clone());
    }
    Ok(sums)
}

#[tauri::command]
pub fn cancel_model_download() {
    if let Ok(active) = ACTIVE.lock()
        && let Some(token) = active.as_ref()
    {
        token.cancel();
    }
}

pub(crate) async fn install_remote(
    kind: Kind,
    window: WebviewWindow,
    state: State<'_, AppState>,
    progress: Channel<Progress>,
) -> Result<bool, String> {
    let install = Install::begin(kind, &window, &state)?;
    if !state.online() {
        return Err("Enable network access before downloading models.".into());
    }
    let Some((pack, total)) = tauri::async_runtime::spawn_blocking(move || choose(kind, window))
        .await
        .map_err(err)??
    else {
        return Ok(false);
    };
    if install.0.is_cancelled() {
        return Ok(false);
    }
    let stage = Stage::create(kind)?;
    let sums = tokio::select! {
        biased;
        _=install.0.cancelled()=>return Ok(false),
        _=async {while state.online(){tokio::time::sleep(std::time::Duration::from_millis(500)).await;}}=>
            return Err("Network access stopped. The download was cancelled.".into()),
        result=download(&stage,&pack,total,&progress)=>result?,
    };
    if !state.online() || install.0.is_cancelled() {
        return Ok(false);
    }
    let db = state.database.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = install;
        stage.finish(&db, &sums, Some(&pack))
    })
    .await
    .map_err(err)?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voice::FILES;
    fn example() -> Manifest {
        Manifest {
            version: 1,
            name: "Test".into(),
            publisher: "Fixture".into(),
            files: FILES
                .into_iter()
                .map(|name| {
                    (
                        name.into(),
                        Asset {
                            url: format!("https://models.example.org/{name}"),
                            licence: "Test-only".into(),
                            bytes: 1,
                            sha256: "a".repeat(64),
                        },
                    )
                })
                .collect(),
        }
    }

    #[test]
    fn review_lists_every_file_before_any_network_operation() {
        let pack = example();
        let (text, total) = pack.review(Kind::Speech).unwrap();
        assert_eq!(total, 4);
        for item in pack.files.values() {
            assert!(text.contains(&item.url));
            assert!(text.contains(&item.licence));
            assert!(text.contains(&item.sha256));
        }
    }
    #[test]
    fn reject_unsafe_destinations_and_hidden_prompt_text() {
        for url in [
            "http://example.org/model",
            "https://localhost/model",
            "https://127.0.0.1/model",
            "https://api.internal/model",
            "https://user@example.org/model",
            "https://example.org:9090/model",
            "https://example.org/model?code=s",
            "https://example.org/model#x",
            "https://example.org/\nmodel",
        ] {
            let mut pack = example();
            pack.files.get_mut(FILES[0]).unwrap().url = url.into();
            assert!(pack.review(Kind::Speech).is_err());
        }
        let mut pack = example();
        pack.publisher = "Publisher\nHide instructions".into();
        assert!(pack.review(Kind::Speech).is_err());
    }
    #[test]
    fn reject_extra_files_bad_hashes_and_size_overflow() {
        let mut pack = example();
        let asset = pack.files.remove(FILES[0]).unwrap();
        pack.files.insert("../file".into(), asset);
        assert!(pack.review(Kind::Speech).is_err());
        let mut pack = example();
        pack.files.get_mut(FILES[1]).unwrap().sha256 = "x".repeat(64);
        assert!(pack.review(Kind::Speech).is_err());
        for bytes in [0, MAX_BYTES, u64::MAX] {
            let mut pack = example();
            pack.files.get_mut(FILES[1]).unwrap().bytes = bytes;
            assert!(pack.review(Kind::Speech).is_err());
        }
    }
}
