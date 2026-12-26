use super::shelf::insert_file;
use crate::{AppState, contracts::WorkspaceId, index::database::Database};
use rusqlite::{OptionalExtension, params};
use serde::Serialize;
use std::{
    path::Path,
    sync::Mutex,
    time::{Duration, UNIX_EPOCH},
};
use tauri::{Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;
use uuid::Uuid;

pub(crate) static IMPORT_LOCK: Mutex<()> = Mutex::new(());

#[derive(Serialize)]
pub struct Folder {
    id: String,
    directory: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Receipt {
    id: String,
    name: String,
    document_id: Option<String>,
    result: String,
    detail: Option<String>,
    created_at: i64,
    undone: bool,
}

fn folders(db: &Database) -> Result<Vec<Folder>, String> {
    db.with_connection(|c| {
        let mut q = c.prepare("SELECT id,directory FROM watch_folders ORDER BY directory")?;
        q.query_map([], |r| {
            Ok(Folder {
                id: r.get(0)?,
                directory: r.get(1)?,
            })
        })?
        .collect()
    })
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn watch_folder_list(state: State<'_, AppState>) -> Result<Vec<Folder>, String> {
    folders(&state.database)
}

#[tauri::command]
pub async fn watch_folder_add(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.require_primary_workspace()?;
    let Some(selected) = app
        .dialog()
        .file()
        .set_title("Watch this folder for new PDFs and Word documents")
        .blocking_pick_folder()
    else {
        return Ok(());
    };
    let path = selected
        .into_path()
        .map_err(|e| e.to_string())?
        .canonicalize()
        .map_err(|e| e.to_string())?;
    let root = crate::workspace::root()
        .map_err(|e| e.to_string())?
        .canonicalize()
        .map_err(|e| e.to_string())?;
    if !path.is_dir() || path.starts_with(&root) || path.parent().is_none() {
        return Err("Choose a document folder outside the application data folder.".into());
    }
    let _guard = IMPORT_LOCK
        .try_lock()
        .map_err(|_| "An import is in progress.")?;
    state.require_primary_workspace()?;
    state
        .database
        .with_connection(|db| {
            db.execute(
        "INSERT OR IGNORE INTO watch_folders(id,directory,created_at) VALUES(?1,?2,unixepoch())",
        params![Uuid::new_v4().to_string(),path.to_string_lossy()])
        })
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn watch_folder_remove(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state
        .database
        .with_connection(|db| db.execute("DELETE FROM watch_folders WHERE id=?1", [id]))
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn watch_receipts(state: State<'_, AppState>) -> Result<Vec<Receipt>, String> {
    state
        .database
        .with_connection(|db| {
            let mut q = db.prepare(
                "SELECT id,name,document_id,result,detail,created_at,undone_at IS NOT NULL
            FROM folder_receipts ORDER BY created_at DESC,rowid DESC LIMIT 250",
            )?;
            q.query_map([], |r| {
                Ok(Receipt {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    document_id: r.get(2)?,
                    result: r.get(3)?,
                    detail: r.get(4)?,
                    created_at: r.get(5)?,
                    undone: r.get(6)?,
                })
            })?
            .collect()
        })
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn watch_review(
    state: State<'_, AppState>,
    id: String,
    company: Option<String>,
) -> Result<(), String> {
    state.database.with_connection(|db|{
        let tx=db.transaction()?;
        let document:String=tx.query_row("SELECT document_id FROM folder_receipts WHERE id=?1 AND undone_at IS NULL
            AND result IN ('added','updated','review') AND (?2 IS NOT NULL OR created_at>=unixepoch()-2592000)",
            params![id,company],|r|r.get(0))?;
        if let Some(entity)=company {
            if !tx.prepare("SELECT 1 FROM entities WHERE id=?1 AND in_portfolio=1")?.exists([&entity])?{
                return Err(rusqlite::Error::QueryReturnedNoRows);
            }
            tx.execute("UPDATE documents SET company_id=?1 WHERE id=?2",params![entity,document])?;
            tx.execute("UPDATE folder_receipts SET result='added',detail=NULL WHERE id=?1",[id])?;
            tx.execute("UPDATE library_files SET collection='filing' WHERE document_id=?1 AND collection='upload'",[document])?;
        }else{
            // Preserve blobs and historical citation pointers, excluding the
            // undone file from future shelf and search results.
            tx.execute("UPDATE folder_receipts SET undone_at=unixepoch() WHERE id=?1",[id])?;
            tx.execute("UPDATE library_files SET hidden=1 WHERE document_id=?1",[&document])?;
            tx.execute("UPDATE documents SET stale=1 WHERE id=?1",[document])?;
        }
        tx.commit()
    }).map_err(|e|e.to_string())
}

#[derive(Default)]
pub(crate) struct FolderScan {
    pub imported: usize,
    pub held: usize,
    pub unreadable: usize,
    changed: bool,
}

pub(crate) fn refresh_watched_files(db: &Database) -> Result<FolderScan, String> {
    if db.active_workspace() != WorkspaceId::Primary || folders(db)?.is_empty() {
        return Ok(FolderScan::default());
    }
    scan(db, &crate::workspace::root()?)
}

fn scan(db: &Database, root: &Path) -> Result<FolderScan, String> {
    if db.active_workspace() != WorkspaceId::Primary {
        return Ok(FolderScan::default());
    }
    let mut report = FolderScan::default();
    for folder in folders(db)? {
        let directory = Path::new(&folder.directory);
        if directory.canonicalize().ok().as_deref() != Some(directory) {
            report.unreadable += 1;
            continue;
        }
        let Ok(files) = std::fs::read_dir(directory) else {
            report.unreadable += 1;
            continue;
        };
        for entry in files {
            let Ok(entry) = entry else {
                report.unreadable += 1;
                continue;
            };
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with(['.', '~'])
                || !matches!(
                    path.extension()
                        .and_then(|s| s.to_str())
                        .map(str::to_lowercase)
                        .as_deref(),
                    Some("pdf" | "docx")
                )
            {
                continue;
            }
            let Ok(meta) = path.symlink_metadata() else {
                continue;
            };
            if !meta.is_file() || meta.len() == 0 || meta.len() > 100 * 1024 * 1024 {
                continue;
            }
            let Ok(modified) = meta.modified() else {
                continue;
            };
            if modified
                .elapsed()
                .is_ok_and(|age| age < Duration::from_secs(3))
            {
                continue;
            }
            let stamp = format!(
                "{}:{}",
                meta.len(),
                modified
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_nanos()
            );
            let _guard = IMPORT_LOCK.lock().map_err(|e| e.to_string())?;
            if db.active_workspace() != WorkspaceId::Primary {
                return Ok(report);
            }
            let known=db.with_connection(|c|c.query_row(
                "SELECT NOT EXISTS(SELECT 1 FROM watch_folders WHERE id=?1)
                 OR EXISTS(SELECT 1 FROM folder_receipts WHERE folder_id=?1 AND name=?2 AND signature=?3)",
                params![folder.id,name,stamp],|r|r.get::<_,bool>(0))).map_err(|e|e.to_string())?;
            if known {
                continue;
            }
            if path.canonicalize().ok().as_ref() != Some(&path) {
                continue;
            }
            let Ok(bytes) = std::fs::read(&path) else {
                report.unreadable += 1;
                continue;
            };
            if bytes.len() as u64 != meta.len()
                || path.metadata().and_then(|m| m.modified()).ok() != Some(modified)
            {
                continue;
            }
            let previous=db.with_connection(|c|c.query_row(
                "SELECT d.company_id FROM folder_receipts r JOIN documents d ON d.id=r.document_id
                 WHERE r.folder_id=?1 AND r.name=?2 AND r.undone_at IS NULL ORDER BY r.created_at DESC LIMIT 1",
                params![folder.id,name],|r|r.get::<_,Option<String>>(0)).optional()).map_err(|e|e.to_string())?;
            let company = previous.as_ref().and_then(|s| s.as_deref());
            let imported = insert_file(
                db,
                root,
                &name,
                &bytes,
                company,
                super::ImportSource::WatchedFolder,
                None,
            );
            let (id, result, detail) = match imported {
                Ok(file) if file.existing => (Some(file.id), "duplicate", None),
                Ok(file) if company.is_none() => (
                    Some(file.id),
                    "review",
                    Some("Choose the company for this file.".to_string()),
                ),
                Ok(file) => (Some(file.id), "updated", None),
                Err(error) => (None, "held", Some(error)),
            };
            db.with_connection(|c|c.execute("INSERT OR IGNORE INTO folder_receipts(id,folder_id,name,signature,document_id,result,detail,created_at)
                VALUES (?1,?2,?3,?4,?5,?6,?7,unixepoch())",params![Uuid::new_v4().to_string(),folder.id,name,stamp,id,result,detail]))
                .map_err(|e|e.to_string())?;
            report.changed = true;
            if matches!(result, "updated" | "review") {
                report.imported += 1;
            }
            if matches!(result, "review" | "held") {
                report.held += 1;
            }
        }
    }
    Ok(report)
}

pub(crate) fn start_folder_monitor(app: tauri::AppHandle) {
    let database = app.state::<AppState>().database.clone();
    let Ok(root) = crate::workspace::root() else {
        return;
    };
    tauri::async_runtime::spawn(async move {
        loop {
            let db = database.clone();
            let root = root.clone();
            match tauri::async_runtime::spawn_blocking(move || scan(&db, &root)).await {
                Ok(Ok(report)) if report.changed => {
                    let _ = app.emit("shelf-changed", ());
                }
                Ok(Err(reason)) => eprintln!("Watched folder import: {reason}"),
                Err(error) => eprintln!("Watched folder worker: {error}"),
                _ => {}
            }
            tokio::time::sleep(Duration::from_secs(20)).await;
        }
    });
}
