//! Local stdio discovery. Only the native file picker can stage a command.
//! Tool names, descriptions and responses never grant additional permissions.
pub(crate) mod browser;
use crate::{AppState, egress, pilot, workspace};
use rmcp::{service::ServiceExt, transport::TokioChildProcess};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Stdio,
    sync::Mutex,
    time::Duration,
};
use tauri::{AppHandle, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;
use tokio::process::Command;
use uuid::Uuid;

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Provider {
    id: Uuid,
    command: PathBuf,
    arguments: Vec<String>,
    working_directory: PathBuf,
    command_hash: String,
    playwright: bool,
}
static PENDING: Mutex<Option<Provider>> = Mutex::new(None);
fn err(e: impl ToString) -> String {
    e.to_string()
}
fn folder(id: Uuid) -> Result<PathBuf, String> {
    Ok(workspace::root()?
        .join("pilot")
        .join("servers")
        .join(id.to_string()))
}

impl Provider {
    fn fingerprint(&self) -> Result<String, String> {
        let mut digest = Sha256::new();
        digest.update(
            serde_json::to_vec(&(&self.command, &self.arguments, &self.working_directory))
                .map_err(err)?,
        );
        let mut files = vec![self.command.as_path()];
        if self.playwright {
            browser::pin(&mut digest);
            files.push(Path::new(
                self.arguments
                    .first()
                    .ok_or("Missing server entry point.")?,
            ));
        }
        for file in files {
            let input = fs::File::open(file).map_err(err)?;
            digest.update(input.metadata().map_err(err)?.len().to_le_bytes());
            crate::file_hash::update(input, &mut digest).map_err(err)?;
        }
        Ok(hex::encode(digest.finalize()))
    }
    fn process(&self) -> Command {
        let mut child = Command::new(&self.command);
        child
            .current_dir(&self.working_directory)
            .env_clear()
            .kill_on_drop(true)
            .stderr(Stdio::null());
        for name in [
            "SystemRoot",
            "WINDIR",
            "ProgramFiles",
            "ProgramFiles(x86)",
            "LANG",
        ] {
            if let Some(value) = std::env::var_os(name) {
                child.env(name, value);
            }
        }
        for name in [
            "HOME",
            "USERPROFILE",
            "TMPDIR",
            "TEMP",
            "TMP",
            "APPDATA",
            "LOCALAPPDATA",
        ] {
            child.env(name, &self.working_directory);
        }
        #[cfg(windows)]
        child.creation_flags(0x08000000);
        child
    }
}

fn pick(app: &AppHandle, title: &str) -> Result<Option<PathBuf>, String> {
    let Some(file) = app.dialog().file().set_title(title).blocking_pick_file() else {
        return Ok(None);
    };
    let file = file.into_path().map_err(err)?.canonicalize().map_err(err)?;
    if !file.is_file() {
        return Err("Choose a local file.".into());
    }
    Ok(Some(file))
}

#[tauri::command]
pub async fn mcp_pick(
    app: AppHandle,
    state: State<'_, AppState>,
    window: WebviewWindow,
    playwright: bool,
) -> Result<Option<Provider>, String> {
    pilot::panel(&window, &state)?;
    pilot::ready(&state)?;
    tauri::async_runtime::spawn_blocking(move || {
        *PENDING.lock().map_err(err)? = None;
        let title = if playwright {
            "Choose the installed Node executable (18 or later)"
        } else {
            "Choose a trusted local MCP server executable"
        };
        let Some(command) = pick(&app, title)? else {
            return Ok(None);
        };
        #[cfg(windows)]
        if !command
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("exe"))
        {
            return Err("Choose an executable, not a command script.".into());
        }
        let id = Uuid::new_v4();
        let working_directory = folder(id)?;
        let mut arguments = vec![];
        if playwright {
            if !command
                .file_stem()
                .is_some_and(|s| s.eq_ignore_ascii_case("node"))
            {
                return Err("Choose Node.js 18 or later. Nothing has been installed.".into());
            }
            let Some(cli) = pick(
                &app,
                "Choose cli.js from your local Playwright MCP installation",
            )?
            else {
                return Ok(None);
            };
            if !cli.file_name().is_some_and(|s| s == "cli.js") {
                return Err("Select the installed cli.js entry point.".into());
            }
            arguments = browser::arguments(&cli, &working_directory)?;
        }
        let mut provider = Provider {
            id,
            command,
            arguments,
            working_directory,
            command_hash: String::new(),
            playwright,
        };
        provider.command_hash = provider.fingerprint()?;
        *PENDING.lock().map_err(err)? = Some(provider.clone());
        Ok(Some(provider))
    })
    .await
    .map_err(err)?
}

#[tauri::command]
pub fn mcp_servers(state: State<'_, AppState>) -> Result<Vec<Value>, String> {
    pilot::ready(&state)?;
    state.database.with_connection(|db|{
        let mut q=db.prepare("SELECT id,command,arguments,working_directory,command_hash,consent_at,allowed_tools FROM mcp_servers ORDER BY consent_at DESC")?;
        let rows=q.query_map([],|r|Ok(json!({
            "id":r.get::<_,String>(0)?,"command":r.get::<_,String>(1)?,
            "arguments":serde_json::from_str::<Vec<String>>(&r.get::<_,String>(2)?).unwrap_or_default(),
            "workingDirectory":r.get::<_,String>(3)?,"commandHash":r.get::<_,String>(4)?,"consent":r.get::<_,i64>(5)?,"previews":r.get::<_,String>(6)?!="[]","pages":r.get::<_,String>(6)?==browser::PAGE_TOOLS
        })))?;
        rows.collect()
    }).map_err(err)
}

#[tauri::command]
pub fn mcp_forget(
    window: WebviewWindow,
    state: State<'_, AppState>,
    id: Uuid,
) -> Result<(), String> {
    pilot::panel(&window, &state)?;
    let _job = pilot::RUN.try_lock().map_err(|_| "Stop Pilot first.")?;
    let mut picked = PENDING.lock().map_err(err)?;
    if picked.as_ref().is_some_and(|provider| provider.id == id) {
        *picked = None;
    }
    state
        .database
        .with_connection(|db| db.execute("DELETE FROM mcp_servers WHERE id=?1", [id.to_string()]))
        .map_err(err)?;
    Ok(())
}

async fn discover(server: Provider) -> Result<Vec<String>, String> {
    fs::create_dir_all(&server.working_directory).map_err(err)?;
    if server.playwright {
        browser::write_init(&server.working_directory)?;
        let version = server
            .process()
            .arg("--version")
            .output()
            .await
            .map_err(err)?;
        let version = String::from_utf8_lossy(&version.stdout);
        if !version
            .trim()
            .trim_start_matches('v')
            .split('.')
            .next()
            .and_then(|s| s.parse::<u32>().ok())
            .is_some_and(|major| major >= 18)
        {
            return Err("Playwright needs Node.js 18 or later.".into());
        }
    }
    let mut command = server.process();
    command.args(&server.arguments);
    let transport = TokioChildProcess::new(command)
        .map_err(|_| "Could not start the selected local server.")?;
    let service = ()
        .serve(transport)
        .await
        .map_err(|_| "The server did not complete MCP initialisation.")?;
    let result = service.list_tools(Default::default()).await;
    let _ = service.cancel().await;
    let tools = result.map_err(|_| "The server did not provide a tool list.")?;
    Ok(tools
        .tools
        .into_iter()
        .take(128)
        .map(|t| t.name.to_string())
        .filter(|name| {
            name.len() <= 128
                && name
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"_.-".contains(&c))
        })
        .collect())
}

#[tauri::command]
pub async fn mcp_connect(
    window: WebviewWindow,
    state: State<'_, AppState>,
    id: Uuid,
    hash: String,
    previews: Option<bool>,
    pages: Option<bool>,
) -> Result<Vec<String>, String> {
    pilot::panel(&window, &state)?;
    pilot::ready(&state)?;
    let _running = pilot::RUN.try_lock().map_err(|_| "Stop Pilot first.")?;
    let server = PENDING
        .lock()
        .map_err(err)?
        .take()
        .filter(|p| p.id == id && p.command_hash == hash)
        .ok_or("Choose the server again to review its command.")?;
    let pending = server.clone();
    let current = tauri::async_runtime::spawn_blocking(move || pending.fingerprint())
        .await
        .map_err(err)??;
    if current != hash || server.working_directory != folder(id)? {
        return Err("The executable changed. Review the new command.".into());
    }
    pilot::panel(&window, &state)?;
    let preview = server.playwright && previews.unwrap_or(false);
    egress::mcp_start(false)?;
    let tools = tokio::time::timeout(Duration::from_secs(15), discover(server.clone()))
        .await
        .map_err(|_| "The server took too long to respond.")??;
    let allowed = match (preview, pages.unwrap_or(false)) {
        (true, true) => browser::PAGE_TOOLS,
        (true, false) => browser::TOOLS,
        (false, false) => "[]",
        _ => return Err("Choose Playwright and enable preview access first.".into()),
    };
    let required: Vec<String> = serde_json::from_str(allowed).map_err(err)?;
    if !required.iter().all(|name| tools.contains(name)) {
        return Err("The selected Playwright server lacks required browser tools.".into());
    }
    pilot::panel(&window, &state)?;
    pilot::ready(&state)?;
    state.database.with_connection(|db|db.execute(
        "INSERT INTO mcp_servers(id,command,arguments,working_directory,command_hash,consent_at,allowed_tools)
        VALUES(?1,?2,?3,?4,?5,unixepoch(),?6)",params![id.to_string(),server.command.to_str(),json!(server.arguments).to_string(),
        server.working_directory.to_str(),hash,allowed])).map_err(err)?;
    Ok(tools)
}
