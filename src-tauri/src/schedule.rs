//! User-scoped timer. No entry is installed on startup or during setup.
//! A headless tick uses the same local jobs and permission boundaries as Desk.
use crate::{AppState, Database, brand, workspace};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Arc,
};
use tauri::State;

fn err(e: impl ToString) -> String {
    e.to_string()
}
fn default_path() -> Result<PathBuf, String> {
    Ok(dirs::data_dir()
        .ok_or("Application data folder unavailable.")?
        .join(brand::BUNDLE_ID))
}
fn marker(default: &Path) -> PathBuf {
    default.join("scheduled-work.json")
}
pub fn enabled() -> bool {
    default_path().is_ok_and(|dir| marker(&dir).is_file())
}

fn lockfile(default: &Path) -> Result<fs::File, String> {
    fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(default.join("scheduled-work.lock"))
        .map_err(err)
}

pub fn desktop_guard(default: &Path) -> Result<fs::File, String> {
    let handle = lockfile(default)?;
    handle.lock().map_err(err)?;
    Ok(handle)
}

pub fn run_due() -> Result<(), String> {
    let default = default_path()?;
    if !marker(&default).is_file() || default.join("workspace-pending.json").exists() {
        return Ok(());
    }
    let lock = lockfile(&default)?;
    match lock.try_lock() {
        Ok(()) => (),
        Err(std::fs::TryLockError::WouldBlock) => return Ok(()),
        Err(e) => return Err(err(e)),
    }
    let expected: PathBuf =
        serde_json::from_slice(&fs::read(marker(&default)).map_err(err)?).map_err(err)?;
    if expected != std::env::current_exe().map_err(err)? {
        return Err("Re-enable the schedule from the installed app.".into());
    }
    let root = workspace::configured(&default)?;
    if !root.join(brand::DATABASE).is_file() || !root.join("reference.sqlite").is_file() {
        return Err("Reconnect the workspace before running scheduled work.".into());
    }
    let db = Arc::new(Database::open(&root.join(brand::DATABASE)).map_err(err)?);
    let reference =
        Arc::new(Database::open_reference(&root.join("reference.sqlite")).map_err(err)?);
    db.attach_reference(&root.join("reference.sqlite"))
        .map_err(err)?;
    crate::egress::install(reference.clone(), db.clone())?;
    if !crate::egress::started() {
        return Ok(());
    }
    workspace::open_scheduled(root)?;
    let http = crate::sources::http::HttpClient::for_workspace(reference.clone(), db.clone())
        .map_err(err)?;
    let sources = crate::runtime::run_integrity::Sources {
        portfolio: &db,
        reference: Some(&reference),
        http: Some(&http),
    };
    let now = chrono::Utc::now().timestamp();
    // An opted-in folder workflow must see new files even with no desktop
    // monitor running. The importer deduplicates against saved receipts.
    crate::insights::refresh_watched_files(&db)?;
    let work = crate::workflows::run_due(sources, now);
    let sweeps = crate::runtime::automation::run_scheduled(sources, now);
    work?;
    sweeps.map_err(err)?;
    Ok(())
}

fn run(program: &str, arguments: &[&str]) -> Result<(), String> {
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let status = cmd
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(err)?;
    if status.success() {
        Ok(())
    } else {
        Err(format!(
            "The operating system could not change the schedule ({status})."
        ))
    }
}

#[cfg(windows)]
fn register(path: &str, on: bool) -> Result<(), String> {
    let task = format!("{} Scheduled Work", brand::NAME);
    let scheduler = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .ok_or("Windows folder unavailable.")?
        .join("System32")
        .join("schtasks.exe");
    let program = scheduler.to_str().ok_or("Invalid scheduler path.")?;
    if on {
        let command = format!("\"{path}\" --run-due");
        run(
            program,
            &[
                "/Create", "/SC", "MINUTE", "/MO", "1", "/TN", &task, "/TR", &command, "/IT",
                "/RL", "LIMITED",
            ],
        )
    } else {
        run(program, &["/Delete", "/TN", &task, "/F"])
    }
}

#[cfg(not(windows))]
fn install(path: &Path, text: &str) -> Result<(), String> {
    let mut file = fs::File::create_new(path).map_err(err)?;
    file.write_all(text.as_bytes()).map_err(err)
}

#[cfg(target_os = "linux")]
fn register(path: &str, on: bool) -> Result<(), String> {
    let dir = dirs::config_dir()
        .ok_or("Configuration folder unavailable.")?
        .join("systemd/user");
    let unit = format!("{}-due", brand::ID);
    let service = dir.join(format!("{unit}.service"));
    let timer = format!("{unit}.timer");
    let file = dir.join(&timer);
    if on {
        fs::create_dir_all(&dir).map_err(err)?;
        let quoted = path
            .replace('\\', "\\\\")
            .replace('%', "%%")
            .replace('$', "$$");
        install(
            &service,
            &format!(
                "[Unit]\nDescription={} scheduled work\n[Service]\nType=oneshot\nExecStart=\"{quoted}\" --run-due\n",
                brand::NAME
            ),
        )?;
        if let Err(e) = install(
            &file,
            "[Timer]\nOnCalendar=minutely\nAccuracySec=5s\n[Install]\nWantedBy=timers.target\n",
        ) {
            let _ = fs::remove_file(service);
            return Err(e);
        }
        let result = run("systemctl", &["--user", "daemon-reload"])
            .and_then(|_| run("systemctl", &["--user", "enable", "--now", &timer]));
        if result.is_err() {
            let _ = fs::remove_file(&service);
            let _ = fs::remove_file(&file);
        }
        result
    } else {
        run("systemctl", &["--user", "disable", "--now", &timer])?;
        fs::remove_file(file).map_err(err)?;
        fs::remove_file(service).map_err(err)?;
        run("systemctl", &["--user", "daemon-reload"])
    }
}

#[cfg(target_os = "macos")]
fn register(path: &str, on: bool) -> Result<(), String> {
    let dir = dirs::home_dir()
        .ok_or("Home folder unavailable.")?
        .join("Library/LaunchAgents");
    let label = format!("{}.due", brand::BUNDLE_ID);
    let file = dir.join(format!("{label}.plist"));
    let name = file.to_str().ok_or("Invalid scheduler path.")?;
    let uid = Command::new("/usr/bin/id")
        .arg("-u")
        .output()
        .map_err(err)?;
    let uid = String::from_utf8(uid.stdout)
        .map_err(err)?
        .trim()
        .parse::<u32>()
        .map_err(err)?;
    let domain = format!("gui/{uid}");
    if on {
        fs::create_dir_all(&dir).map_err(err)?;
        let safe = path
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        install(
            &file,
            &format!(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>Label</key><string>{label}</string>
<key>ProgramArguments</key><array><string>{safe}</string><string>--run-due</string></array>
<key>StartInterval</key><integer>60</integer>
</dict></plist>"#
            ),
        )?;
        let result = run("/bin/launchctl", &["bootstrap", &domain, name]);
        if result.is_err() {
            let _ = fs::remove_file(&file);
        }
        result
    } else {
        run("/bin/launchctl", &["bootout", &domain, name])?;
        fs::remove_file(file).map_err(err)
    }
}

#[tauri::command]
pub async fn schedule_work(
    state: State<'_, AppState>,
    window: tauri::WebviewWindow,
    on: bool,
) -> Result<(), String> {
    state.require_primary_workspace()?;
    if !crate::egress::started() || window.label() != "main" || !window.is_focused().map_err(err)? {
        return Err("Change the schedule from Settings.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let marker = marker(&default_path()?);
        let exe = std::env::current_exe().map_err(err)?;
        let path = exe
            .to_str()
            .filter(|s| !s.contains(['"', '\n', '\r']))
            .ok_or("Unsupported application path.")?;
        if on {
            let mut receipt = fs::File::create_new(&marker).map_err(err)?;
            let result = receipt
                .write_all(&serde_json::to_vec(&exe).map_err(err)?)
                .map_err(err)
                .and_then(|_| register(path, true));
            drop(receipt);
            if result.is_err() {
                let _ = fs::remove_file(marker);
            }
            result
        } else if marker.is_file() {
            register(path, false)?;
            fs::remove_file(marker).map_err(err)
        } else {
            Ok(())
        }
    })
    .await
    .map_err(err)?
}
