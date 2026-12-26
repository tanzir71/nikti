//! The detached Pilot panel loads the same local UI as the main window.
//! No sheet, URL, job or approval is passed through a window URL or event.
use super::{AppState, Database, RUN, err, escape, panel, ready, return_control};
use crate::contracts::WorkspaceId;
use std::sync::{Arc, Mutex};
use tauri::{
    Emitter, Manager, PhysicalPosition, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};

pub(crate) const LABEL: &str = "pilot";
const MAIN: &str = "main";
const EVENT: &str = "pilot-window";
struct Session {
    id: String,
    panel: String,
    db: Arc<Database>,
}
static JOB: Mutex<Option<Session>> = Mutex::new(None);

fn bound_to(expected_panel: &str, expected_id: &str, panel: &str, id: &str) -> bool {
    expected_panel == panel && expected_id == id
}

pub(super) fn session_owner(
    window: &WebviewWindow,
    state: &AppState,
    id: uuid::Uuid,
) -> Result<(), String> {
    session_panel(window, state)?;
    let job = JOB.lock().unwrap_or_else(|e| e.into_inner());
    if job
        .as_ref()
        .is_some_and(|job| bound_to(&job.panel, &job.id, window.label(), &id.to_string()))
    {
        Ok(())
    } else {
        Err("That review is no longer active in this panel. Start a new plan.".into())
    }
}

fn owner(label: &str, floating: bool) -> bool {
    label == if floating { LABEL } else { MAIN }
}

// This only applies to retrieval. Permissions and tool-provider setup still
// require the main window. A hidden or unfocused panel has no authority.
pub(super) fn session_panel(window: &WebviewWindow, state: &AppState) -> Result<(), String> {
    state.require_primary_workspace()?;
    if !owner(window.label(), window.get_webview_window(LABEL).is_some())
        || !window.is_visible().map_err(err)?
        || window.is_minimized().map_err(err)?
        || !window.is_focused().map_err(err)?
    {
        return Err("Return to the active Pilot panel.".into());
    }
    Ok(())
}

pub(super) fn track(window: WebviewWindow, db: Arc<Database>, id: String) {
    let next = Session {
        id: id.clone(),
        panel: window.label().into(),
        db: db.clone(),
    };
    let previous = JOB.lock().unwrap_or_else(|e| e.into_inner()).replace(next);
    if let Some(previous) = previous {
        if previous.id != id {
            stop_session(previous);
        }
    }
    escape::begin(window, db, id);
}

pub(super) fn finish(id: &str) {
    let mut active = JOB.lock().unwrap_or_else(|e| e.into_inner());
    if active.as_ref().is_some_and(|job| job.id == id) {
        active.take();
    }
    drop(active);
    escape::end(Some(id));
}

fn stop_session(job: Session) {
    escape::end(Some(&job.id));
    if job.db.active_workspace() == WorkspaceId::Primary {
        let _ = return_control(&job.db, &job.id, true);
    }
}

// Stop on native closure, even if the webview cannot run its cleanup handler.
// A late close event from the companion must not interrupt a new in-app plan.
pub(crate) fn stop(label: &str) {
    let mut active = JOB.lock().unwrap_or_else(|e| e.into_inner());
    if active.as_ref().is_some_and(|job| job.panel == label) {
        let job = active.take();
        drop(active);
        if let Some(job) = job {
            stop_session(job);
        }
    }
}

pub(crate) fn dismiss(app: &tauri::AppHandle) -> Result<(), String> {
    stop(MAIN);
    stop(LABEL);
    if let Some(window) = app.get_webview_window(LABEL) {
        window.destroy().map_err(err)?;
    }
    Ok(())
}

pub(crate) fn closed(app: &tauri::AppHandle) {
    stop(LABEL);
    let _ = app.emit_to(MAIN, EVENT, serde_json::json!({"target":"closed"}));
}

// Calculate the right inset in physical desktop coordinates. The monitor
// can be to the left of, or above, the primary one.
fn placement(
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    scale: f64,
) -> Result<(PhysicalPosition<i32>, f64), String> {
    if !scale.is_finite() || scale <= 0.0 || w as f64 / scale < 396.0 || h as f64 / scale < 420.0 {
        return Err("Keep Pilot in the app on this display.".into());
    }
    let width = (396.0 * scale).round() as i64;
    let gap = ((40.0 * scale).round() as i64)
        .min((i64::from(w) - width) / 2)
        .min(((i64::from(h) - (420.0 * scale).ceil() as i64) / 2).max(0));
    let height = ((f64::from(h) - 2.0 * gap as f64) / scale).min(820.0);
    let left = i64::from(x) + i64::from(w) - width - gap;
    let top = i64::from(y) + gap;
    Ok((
        PhysicalPosition::new(left.try_into().map_err(err)?, top.try_into().map_err(err)?),
        height,
    ))
}

#[tauri::command]
pub async fn pilot_float(window: WebviewWindow, state: State<'_, AppState>) -> Result<(), String> {
    panel(&window, &state)?;
    ready(&state)?;
    if let Some(existing) = window.get_webview_window(LABEL) {
        existing.show().map_err(err)?;
        existing.unminimize().map_err(err)?;
        return existing.set_focus().map_err(err);
    }
    let _guard = RUN
        .try_lock()
        .map_err(|_| "Wait for the current job to finish.")?;
    if JOB.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
        return Err("Finish or stop this job before moving Pilot.".into());
    }
    let monitor = window
        .current_monitor()
        .map_err(err)?
        .ok_or("Cannot find the current display.")?;
    let area = monitor.work_area();
    let (position, height) = placement(
        area.position.x,
        area.position.y,
        area.size.width,
        area.size.height,
        monitor.scale_factor(),
    )?;
    let origin = window.url().map_err(err)?;
    let detached = WebviewWindowBuilder::new(
        window.app_handle(),
        LABEL,
        WebviewUrl::App("index.html".into()),
    )
    .title(format!("Pilot · {}", crate::brand::NAME))
    .always_on_top(true)
    .resizable(false)
    .minimizable(false)
    .maximizable(false)
    .decorations(false)
    .shadow(true)
    .visible(false)
    .inner_size(396.0, height)
    .on_navigation(move |url| {
        url.scheme() == origin.scheme()
            && url.host_str() == origin.host_str()
            && url.port_or_known_default() == origin.port_or_known_default()
            && url.username().is_empty()
            && url.password().is_none()
            && matches!(url.path(), "/" | "/index.html")
            && url.query().is_none()
            && url.fragment().is_none()
    })
    .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny)
    .build()
    .map_err(err)?;
    let show = || -> Result<(), String> {
        ready(&state)?;
        detached.set_position(position).map_err(err)?;
        detached
            .set_size(tauri::LogicalSize::new(396.0, height))
            .map_err(err)?;
        detached.show().map_err(err)?;
        detached.set_focus().map_err(err)
    };
    if let Err(error) = show() {
        let _ = detached.destroy();
        return Err(error);
    }
    Ok(())
}

// The companion can notify the main window about a saved result. Only local
// navigation is forwarded. It cannot invoke approvals through this channel.
#[tauri::command]
pub async fn pilot_return(
    window: WebviewWindow,
    state: State<'_, AppState>,
    target: String,
    document: Option<String>,
    page: Option<u32>,
) -> Result<(), String> {
    if window.label() != LABEL {
        return Err("Use the floating Pilot panel.".into());
    }
    if target == "close" {
        stop(LABEL);
        return window.destroy().map_err(err);
    }
    if !matches!(target.as_str(), "library" | "settings" | "refresh" | "dock") {
        return Err("Unknown Pilot destination.".into());
    }
    if target != "refresh" {
        session_panel(&window, &state)?;
    }
    if target == "library" {
        ready(&state)?;
        if document
            .as_deref()
            .is_none_or(|id| id.is_empty() || id.len() > 256 || id.chars().any(char::is_control))
        {
            return Err("Select a saved Library document.".into());
        }
    } else if document.is_some() || page.is_some() {
        return Err("Unexpected document.".into());
    }
    let main = window
        .get_webview_window(MAIN)
        .ok_or("The workspace is closed.")?;
    if target != "refresh" {
        stop(LABEL);
        window.destroy().map_err(err)?;
        main.show().map_err(err)?;
        main.unminimize().map_err(err)?;
        main.set_focus().map_err(err)?;
    }
    main.emit_to(
        MAIN,
        EVENT,
        serde_json::json!({"target":target,"document":document,"page":page}),
    )
    .map_err(err)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_panel_owns_review() {
        assert!(owner("main", false));
        assert!(!owner("pilot", false));
        assert!(owner("pilot", true));
        assert!(!owner("main", true));
        assert!(!owner("preview", true));
        assert!(bound_to("pilot", "a", "pilot", "a"));
        assert!(!bound_to("pilot", "a", "main", "a"));
        assert!(!bound_to("pilot", "a", "pilot", "b"));
    }

    #[test]
    fn positions_are_relative_to_the_selected_work_area() {
        let (point, height) = placement(0, 0, 1440, 900, 1.0).unwrap();
        assert_eq!((point.x, point.y, height), (1004, 40, 820.0));
        let (point, height) = placement(-1920, -180, 1920, 1080, 1.5).unwrap();
        assert_eq!((point.x, point.y, height), (-654, -120, 640.0));
        assert!(placement(0, 0, 380, 800, 1.0).is_err());
        assert!(placement(0, 0, 1366, 768, 2.0).is_err());
    }
}
