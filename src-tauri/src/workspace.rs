//! Folder changes happen on a cold start, before any stores, jobs or watches
//! open. The previous workspace is retained as a recovery copy.
use crate::{AppState, brand};
use rusqlite::{Connection, OpenFlags, types::ValueRef};
use serde_json::{Value, json};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;

static ROOT: OnceLock<PathBuf> = OnceLock::new();
static DEFAULT: OnceLock<PathBuf> = OnceLock::new();
static PICKED: Mutex<Option<PathBuf>> = Mutex::new(None);
const DIRECTORIES: &[&str] = &[
    "artifacts",
    "blobs",
    "imports",
    "sample",
    "recordings",
    "calls",
    "models",
    "reports",
    "transcripts",
];
const DATABASES: &[&str] = &[brand::DATABASE, "reference.sqlite"];

fn err(e: impl ToString) -> String {
    e.to_string()
}

pub fn root() -> Result<PathBuf, String> {
    ROOT.get()
        .cloned()
        .ok_or_else(|| "Workspace unavailable.".into())
}

pub fn configured(default: &Path) -> Result<PathBuf, String> {
    let pointer = default.join("workspace.json");
    if !pointer.exists() {
        return Ok(default.to_owned());
    }
    let path: PathBuf = serde_json::from_slice(&fs::read(&pointer).map_err(err)?).map_err(err)?;
    if !path.is_absolute() || !path.join(brand::DATABASE).is_file() {
        return Err("Reconnect the workspace folder before opening the app.".into());
    }
    Ok(path)
}

// A non-interactive tick may use only the current workspace. Moving a
// workspace and committing a pending path remain desktop startup operations.
pub(crate) fn open_scheduled(root: PathBuf) -> Result<(), String> {
    ROOT.set(root)
        .map_err(|_| "Workspace already opened.".to_owned())
}

pub fn initialize(default: PathBuf) -> Result<PathBuf, String> {
    let mut current = configured(&default)?;
    let pending = default.join("workspace-pending.json");
    if pending.is_file() {
        let dest: PathBuf =
            serde_json::from_slice(&fs::read(&pending).map_err(err)?).map_err(err)?;
        if current != dest {
            empty_destination(&current, &dest)?;
            copy_workspace(&current, &dest, false)?;
            let pointer = default.join("workspace.json");
            let next = default.join("workspace-next.json");
            fs::write(&next, serde_json::to_vec(&dest).map_err(err)?).map_err(err)?;
            fs::rename(next, pointer).map_err(err)?;
            current = dest;
        }
        fs::remove_file(pending).map_err(err)?;
    }
    DEFAULT
        .set(default)
        .map_err(|_| "Unexpected second workspace initialization.")?;
    ROOT.set(current.clone())
        .map_err(|_| "Workspace already opened.")?;
    Ok(current)
}

fn empty_destination(root: &Path, dest: &Path) -> Result<(), String> {
    let path = dest.canonicalize().map_err(err)?;
    if path.starts_with(root.canonicalize().map_err(err)?)
        || fs::read_dir(path).map_err(err)?.next().is_some()
    {
        return Err("Choose an empty folder outside the current workspace.".into());
    }
    Ok(())
}

fn database_copy(from: &Path, to: &Path) -> Result<(), String> {
    if !from.symlink_metadata().map_err(err)?.is_file() || to.exists() {
        return Err("Invalid database copy path.".into());
    }
    let db = Connection::open_with_flags(from, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(err)?;
    db.backup("main", to, None).map_err(err)
}

fn copy_tree(source: &Path, dest: &Path) -> Result<(), String> {
    if !source.symlink_metadata().map_err(err)?.is_dir() {
        return Err("Workspace links cannot be copied.".into());
    }
    fs::create_dir(dest).map_err(err)?;
    for entry in fs::read_dir(source).map_err(err)? {
        let item = entry.map_err(err)?;
        let kind = item.file_type().map_err(err)?;
        let path = item.path();
        let out = dest.join(item.file_name());
        if kind.is_dir() {
            copy_tree(&path, &out)?;
        } else if kind.is_file() {
            let file = item.file_name();
            let name = file.to_string_lossy();
            if name.ends_with(".sqlite-wal")
                || name.ends_with(".sqlite-shm")
                || name.ends_with(".sqlite-journal")
            {
                continue;
            }
            if name.ends_with(".sqlite") {
                database_copy(&path, &out)?;
            } else {
                io::copy(
                    &mut fs::File::open(path).map_err(err)?,
                    &mut fs::File::create_new(out).map_err(err)?,
                )
                .map_err(err)?;
            }
        } else {
            return Err("A workspace entry is a shortcut or link.".into());
        }
    }
    Ok(())
}

fn export_tables(path: &Path) -> Result<(), String> {
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(err)?;
    let mut tables=db.prepare("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' ORDER BY name").map_err(err)?;
    let names = tables
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(err)?;
    let mut file =
        io::BufWriter::new(fs::File::create_new(path.with_extension("json")).map_err(err)?);
    file.write_all(b"{").map_err(err)?;
    let mut first = true;
    for name in names {
        let name = name.map_err(err)?;
        if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') || name == "source_keys" {
            continue;
        }
        let mut query = db
            .prepare(&format!("SELECT * FROM \"{name}\""))
            .map_err(err)?;
        if !first {
            file.write_all(b",").map_err(err)?;
        }
        first = false;
        write!(&mut file, "\"{name}\":[").map_err(err)?;
        let columns: Vec<_> = query.column_names().iter().map(|s| s.to_string()).collect();
        let mut rows = query.query([]).map_err(err)?;
        let mut row_first = true;
        while let Some(row) = rows.next().map_err(err)? {
            let mut values = serde_json::Map::new();
            for (i, key) in columns.iter().enumerate() {
                let value = match row.get_ref(i).map_err(err)? {
                    ValueRef::Null => Value::Null,
                    ValueRef::Integer(n) => json!(n),
                    ValueRef::Real(v) => json!(v),
                    ValueRef::Text(v) => json!(String::from_utf8_lossy(v)),
                    ValueRef::Blob(v) => json!({"hex":hex::encode(v)}),
                };
                values.insert(key.clone(), value);
            }
            if !row_first {
                file.write_all(b",").map_err(err)?;
            }
            row_first = false;
            serde_json::to_writer(&mut file, &values).map_err(err)?;
        }
        file.write_all(b"]").map_err(err)?;
    }
    file.write_all(b"}").map_err(err)?;
    file.flush().map_err(err)
}

fn copy_workspace(source: &Path, dest: &Path, export: bool) -> Result<(), String> {
    for name in DATABASES {
        let path = source.join(name);
        if !path.exists() {
            continue;
        }
        let out = dest.join(name);
        database_copy(&path, &out)?;
        if export {
            export_tables(&out)?;
        }
    }
    for name in DIRECTORIES {
        let path = source.join(name);
        if path.exists() {
            copy_tree(&path, &dest.join(name))?;
        }
    }
    Ok(())
}

// The overview measures logical file sizes once, away from the UI thread.
// Never open a document or follow a link while collecting these totals.
fn usage(path: &Path) -> io::Result<u64> {
    let mut total = 0u64;
    let mut pending = vec![path.to_path_buf()];
    while let Some(path) = pending.pop() {
        let meta = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if meta.file_attributes() & 0x400 != 0 {
                continue;
            }
        }
        if meta.is_file() {
            total = total.saturating_add(meta.len());
        } else if meta.is_dir() {
            for entry in fs::read_dir(path)? {
                pending.push(entry?.path());
            }
        }
    }
    Ok(total)
}

#[tauri::command]
pub async fn workspace_usage(state: State<'_, AppState>) -> Result<Value, String> {
    state.require_primary_workspace()?;
    tauri::async_runtime::spawn_blocking(move||{
        let root=root()?;
        let mut database=0;
        for file in DATABASES {
            for suffix in ["","-wal","-shm","-journal"]{
                database+=usage(&root.join(format!("{file}{suffix}"))).map_err(err)?;
            }
        }
        let (mut documents, mut calls,mut models,mut sample)=(0,0,0,0);
        for &name in DIRECTORIES{
            let bytes=usage(&root.join(name)).map_err(err)?;
            match name{
                "calls"|"recordings"|"transcripts"=>calls+=bytes,
                "models"=>models+=bytes,
                "sample"=>sample+=bytes,
                _=>documents+=bytes,
            }
        }
        Ok(json!({"database":database,"documents":documents,"calls":calls,"models":models,"sample":sample,
                  "total":database+documents+calls+models+sample}))
    }).await.map_err(err)?
}

#[tauri::command]
pub fn workspace_info() -> Result<Value, String> {
    let root = root()?;
    let size: u64 = DATABASES
        .iter()
        .filter_map(|p| root.join(p).metadata().ok())
        .map(|m| m.len())
        .sum();
    Ok(
        json!({"path":root,"databaseBytes":size,"backup":crate::egress::setting("backup_at"),
        "version":env!("CARGO_PKG_VERSION"),"scheduled":crate::schedule::enabled()}),
    )
}

#[tauri::command]
pub async fn workspace_choose(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<String>, String> {
    state.require_primary_workspace()?;
    tauri::async_runtime::spawn_blocking(move || {
        let Some(path) = app
            .dialog()
            .file()
            .set_title("Choose an empty workspace folder")
            .blocking_pick_folder()
        else {
            return Ok(None);
        };
        let path = path.into_path().map_err(err)?;
        empty_destination(&root()?, &path)?;
        *PICKED.lock().map_err(err)? = Some(path.clone());
        Ok(Some(path.display().to_string()))
    })
    .await
    .map_err(err)?
}

#[tauri::command]
pub fn workspace_switch_on_restart(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> Result<(), String> {
    state.require_primary_workspace()?;
    state.require_portfolio()?;
    let chosen = PICKED
        .lock()
        .map_err(err)?
        .take()
        .ok_or("Choose a folder first.")?;
    if chosen != PathBuf::from(path) {
        return Err("The selected folder changed.".into());
    }
    empty_destination(&root()?, &chosen)?;
    let pending = DEFAULT
        .get()
        .ok_or("No workspace")?
        .join("workspace-pending.json");
    fs::write(pending, serde_json::to_vec(&chosen).map_err(err)?).map_err(err)?;
    app.restart()
}

#[tauri::command]
pub async fn workspace_backup(
    app: AppHandle,
    state: State<'_, AppState>,
    export: bool,
) -> Result<Option<String>, String> {
    state.require_portfolio()?;
    state.require_primary_workspace()?;
    let reference = state.reference.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let Some(folder) = app
            .dialog()
            .file()
            .set_title("Choose where to save a new copy")
            .blocking_pick_folder()
        else {
            return Ok(None);
        };
        let parent = folder
            .into_path()
            .map_err(err)?
            .canonicalize()
            .map_err(err)?;
        let current = root()?;
        if parent.starts_with(current.canonicalize().map_err(err)?) {
            return Err("Save the backup outside your workspace.".into());
        }
        let target = parent.join(format!(
            "{}-{}-{}",
            brand::ID,
            if export { "export" } else { "backup" },
            uuid::Uuid::new_v4()
        ));
        fs::create_dir(&target).map_err(err)?;
        copy_workspace(&current, &target, export)?;
        if let Some(db) = reference {
            db.with_connection(|conn| {
                conn.execute(
                    "INSERT INTO open_data_settings VALUES('backup_at',unixepoch(),unixepoch())
                ON CONFLICT(key) DO UPDATE SET value=excluded.value,updated_at=excluded.updated_at",
                    [],
                )
            })
            .map_err(err)?;
        }
        Ok(Some(target.display().to_string()))
    })
    .await
    .map_err(err)?
}
