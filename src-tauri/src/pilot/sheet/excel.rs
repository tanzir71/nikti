//! UI Automation in an existing, standard Office window. The only optional
//! movement is ScrollIntoView on an approved range endpoint. Never activate
//! the window, open a file, edit cells, read passwords or simulate input.
mod capture;
use super::{
    PROTECTED, Selection,
    preview::{self, Area},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE, HWND},
        Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation},
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
                CoUninitialize,
            },
            Threading::{
                OpenProcess, OpenProcessToken, PROCESS_NAME_WIN32,
                PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
            },
            Variant::VARIANT,
        },
        UI::{
            Accessibility::*,
            Input::KeyboardAndMouse::IsWindowEnabled,
            WindowsAndMessaging::{
                FindWindowExW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
            },
        },
    },
    core::{HSTRING, PWSTR, w},
};

const CLOSED: &str = "Keep one visible Excel window open with the exact title shown in the plan. Close any dialogs in that window.";
const UNSAFE: &str =
    "This step needs you. Only a standard, non-elevated Microsoft Office installation can be read.";
const INACCESSIBLE: &str = "Excel did not expose that sheet and range as a readable grid. Keep it visible or import the workbook in the Library.";
const SCROLL_FAILED: &str =
    "Excel could not show the whole range. Scroll to the cells yourself and approve a new read.";
const CHANGED: &str = "The Excel window or its cells changed during the read. No cells were saved.";
const ELEVATED: &str = "This step needs you. The Excel window is elevated. Pilot cannot read it.";

struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: owns a successful OpenProcess or OpenProcessToken result.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: last local to drop on the thread that initialized COM.
        unsafe {
            CoUninitialize();
        }
    }
}

struct Window {
    handle: HWND,
    pid: u32,
    _process: Handle,
}

fn standard_install(path: &str) -> bool {
    ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"]
        .iter()
        .filter_map(|k| std::env::var_os(k))
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_absolute())
        .any(|root| {
            [
                r"Microsoft Office\root\Office16\EXCEL.EXE",
                r"Microsoft Office\Office16\EXCEL.EXE",
            ]
            .iter()
            .any(|name| root.join(name).to_string_lossy().eq_ignore_ascii_case(path))
        })
}

fn identify(title: &str) -> Result<(HWND, u32), String> {
    let name = HSTRING::from(title);
    // SAFETY: exact null-terminated class and name. No other window titles
    // are requested, retained or presented to the user or a provider.
    unsafe {
        let h = FindWindowExW(None, None, w!("XLMAIN"), &name).map_err(|_| CLOSED)?;
        if FindWindowExW(None, Some(h), w!("XLMAIN"), &name).is_ok()
            || !IsWindowVisible(h).as_bool()
            || IsIconic(h).as_bool()
            || !IsWindowEnabled(h).as_bool()
        {
            return Err(CLOSED.into());
        }
        let mut pid = 0;
        if GetWindowThreadProcessId(h, Some(&mut pid)) == 0 || pid == 0 {
            return Err(CLOSED.into());
        }
        Ok((h, pid))
    }
}

fn bind(title: &str) -> Result<Window, String> {
    let (handle, pid) = identify(title)?;
    // SAFETY: read-only process and token handles, owned buffers with lengths
    // in UTF-16 characters for the path and bytes for TOKEN_ELEVATION.
    unsafe {
        let process =
            Handle(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).map_err(|_| UNSAFE)?);
        let mut token = HANDLE::default();
        OpenProcessToken(process.0, TOKEN_QUERY, &mut token).map_err(|_| UNSAFE)?;
        let token = Handle(token);
        let mut elevated = TOKEN_ELEVATION::default();
        let mut bytes = 0;
        GetTokenInformation(
            token.0,
            TokenElevation,
            Some(std::ptr::from_mut(&mut elevated).cast()),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut bytes,
        )
        .map_err(|_| UNSAFE)?;
        if bytes as usize != std::mem::size_of::<TOKEN_ELEVATION>() {
            return Err(UNSAFE.into());
        }
        if elevated.TokenIsElevated != 0 {
            return Err(ELEVATED.into());
        }
        let mut buf = [0u16; 2048];
        let mut len = buf.len() as u32;
        QueryFullProcessImageNameW(
            process.0,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .map_err(|_| UNSAFE)?;
        let path =
            String::from_utf16(buf.get(..len as usize).ok_or(UNSAFE)?).map_err(|_| UNSAFE)?;
        if !standard_install(&path) {
            return Err(UNSAFE.into());
        }
        Ok(Window {
            handle,
            pid,
            _process: process,
        })
    }
}

fn uia<T>(v: windows::core::Result<T>) -> Result<T, String> {
    v.map_err(|_| INACCESSIBLE.to_owned())
}

fn accessible(element: &IUIAutomationElement, pid: u32) -> Result<(), String> {
    // SAFETY: initialized UIA interface on this worker's MTA. Check protection
    // before reading names or values. A missing property fails closed.
    unsafe {
        if uia(element.CurrentProcessId())? as u32 != pid
            || !uia(element.CurrentIsEnabled())?.as_bool()
        {
            return Err(INACCESSIBLE.into());
        }
        if uia(element.CurrentIsPassword())?.as_bool() {
            return Err(PROTECTED.into());
        }
    }
    Ok(())
}

fn visible(element: &IUIAutomationElement, pid: u32) -> Result<(), String> {
    accessible(element, pid)?;
    // SAFETY: this is a live element on the UI Automation worker.
    if uia(unsafe { element.CurrentIsOffscreen() })?.as_bool() {
        return Err(INACCESSIBLE.into());
    }
    Ok(())
}

fn grid_element(
    client: &IUIAutomation2,
    window: &Window,
    selection: &Selection,
) -> Result<IUIAutomationElement, String> {
    // SAFETY: scope is limited to the previously validated Office HWND.
    // The provider must expose exactly one grid with the requested name.
    unsafe {
        let root = uia(client.ElementFromHandle(window.handle))?;
        visible(&root, window.pid)?;
        let grid = uia(client
            .CreatePropertyCondition(UIA_IsGridPatternAvailablePropertyId, &VARIANT::from(true)))?;
        let name = uia(client.CreatePropertyCondition(
            UIA_NamePropertyId,
            &VARIANT::from(selection.sheet.as_str()),
        ))?;
        let query = uia(client.CreateAndCondition(&grid, &name))?;
        let matches = uia(root.FindAll(TreeScope_Descendants, &query))?;
        if uia(matches.Length())? != 1 {
            return Err(INACCESSIBLE.into());
        }
        let element = uia(matches.GetElement(0))?;
        visible(&element, window.pid)?;
        let kind = uia(element.CurrentControlType())?;
        if kind != UIA_DataGridControlTypeId && kind != UIA_TableControlTypeId {
            return Err(INACCESSIBLE.into());
        }
        Ok(element)
    }
}

pub(super) fn read_range(
    selection: &Selection,
    permit: impl Fn() -> Result<(), String>,
    log_scroll: impl Fn(i32, i32, &str) -> Result<(), String>,
    dark: bool,
    closed: std::sync::mpsc::Receiver<()>,
) -> Result<(String, Value), String> {
    let bounds = selection.bounds()?;
    permit()?;
    let window = bind(&selection.title)?;
    let physical = match capture::Physical::enter() {
        Ok(context) => Some(context),
        Err(error) if selection.image => return Err(error),
        Err(_) => None,
    };
    // SAFETY: this dedicated worker has no message pump, creates all interfaces
    // in its own MTA and drops them here before balancing CoInitializeEx.
    unsafe {
        uia(CoInitializeEx(None, COINIT_MULTITHREADED).ok())?;
        let _apartment = Apartment;
        let client: IUIAutomation2 = uia(CoCreateInstance(
            &CUIAutomation8,
            None,
            CLSCTX_INPROC_SERVER,
        ))?;
        uia(client.SetConnectionTimeout(2000))?;
        uia(client.SetTransactionTimeout(2000))?;
        permit()?;
        let element = grid_element(&client, &window, selection)?;
        let grid: IUIAutomationGridPattern = uia(element.GetCurrentPatternAs(UIA_GridPatternId))?;
        let check = || {
            permit()?;
            visible(&element, window.pid)?;
            if identify(&selection.title)? != (window.handle, window.pid)
                || uia(element.CurrentName())?.to_string() != selection.sheet
            {
                return Err(String::from(CHANGED));
            }
            Ok(())
        };
        let cell_at = |row, col| -> Result<IUIAutomationElement, String> {
            check()?;
            let cell = uia(grid.GetItem(row, col))?;
            accessible(&cell, window.pid)?;
            if uia(cell.CurrentControlType())? != UIA_DataItemControlTypeId {
                return Err(String::from(INACCESSIBLE));
            }
            let item: IUIAutomationGridItemPattern =
                uia(cell.GetCurrentPatternAs(UIA_GridItemPatternId))?;
            let parent = uia(item.CurrentContainingGrid())?;
            if !uia(client.CompareElements(&parent, &element))?.as_bool()
                || uia(item.CurrentRow())? != row
                || uia(item.CurrentColumn())? != col
                || uia(item.CurrentColumnSpan())? != 1
                || uia(item.CurrentRowSpan())? != 1
            {
                return Err(String::from(INACCESSIBLE));
            }
            Ok(cell)
        };
        if selection.scroll {
            // The worksheet itself must remain visible. Only an exact,
            // unmerged DataItem in that grid can receive a scroll action.
            let mut moved = false;
            for (row, col) in bounds.endpoints() {
                let cell = cell_at(row, col)?;
                if !uia(cell.CurrentIsOffscreen())?.as_bool() {
                    continue;
                }
                if super::super::read::restricted(&uia(cell.CurrentName())?.to_string()) {
                    return Err(PROTECTED.into());
                }
                let Ok(pattern) = cell
                    .GetCurrentPatternAs::<IUIAutomationScrollItemPattern>(UIA_ScrollItemPatternId)
                else {
                    log_scroll(row, col, "Excel does not support scrolling to this cell.")?;
                    return Err(SCROLL_FAILED.into());
                };
                log_scroll(row, col, "Requested the range endpoint in view.")?;
                check()?;
                let current = cell_at(row, col)?;
                if !uia(client.CompareElements(&current, &cell))?.as_bool() {
                    return Err(CHANGED.into());
                }
                if !uia(current.CurrentIsOffscreen())?.as_bool() {
                    log_scroll(row, col, "Skipped an endpoint already in view.")?;
                    continue;
                }
                permit()?;
                if pattern.ScrollIntoView().is_err() {
                    log_scroll(row, col, "Excel could not scroll to the range endpoint.")?;
                    return Err(SCROLL_FAILED.into());
                }
                log_scroll(row, col, "Excel accepted the scroll request.")?;
                moved = true;
                let updated = cell_at(row, col)?;
                visible(&updated, window.pid).map_err(|_| SCROLL_FAILED)?;
            }
            if !moved {
                log_scroll(
                    bounds.top,
                    bounds.left,
                    "Range endpoints already in view. No scrolling needed.",
                )?;
            }
        }
        let pass = || {
            let mut values = Vec::new();
            let mut positions = Vec::<Vec<Area>>::new();
            for row in bounds.top..=bounds.bottom {
                let mut cells = Vec::new();
                let mut row_bounds = Vec::new();
                for col in bounds.left..=bounds.right {
                    let cell = cell_at(row, col)?;
                    visible(&cell, window.pid)?;
                    let label = uia(cell.CurrentName())?.to_string();
                    if super::super::read::restricted(&label) {
                        return Err(String::from(PROTECTED));
                    }
                    let field: IUIAutomationValuePattern =
                        uia(cell.GetCurrentPatternAs(UIA_ValuePatternId))?;
                    check()?;
                    visible(&cell, window.pid)?;
                    let value = uia(field.CurrentValue())?.to_string();
                    if super::super::read::restricted(&value) {
                        return Err(String::from(PROTECTED));
                    }
                    if value.len() > 4096 {
                        return Err(String::from(INACCESSIBLE));
                    }
                    // Geometry allows a marker without requesting image access.
                    // An unavailable rectangle can never authorize a capture.
                    if physical.is_some() {
                        row_bounds.push(Area::from(
                            cell.CurrentBoundingRectangle().unwrap_or_default(),
                        ));
                    }
                    cells.push(value);
                }
                positions.push(row_bounds);
                values.push(cells);
            }
            Ok::<_, String>((values, positions))
        };
        let first = pass()?;
        check()?;
        let area = if physical.is_some() {
            uia(element.CurrentBoundingRectangle())
                .and_then(|grid| Area::tiled(&first.1, Area::from(grid)))
        } else {
            Err(preview::UNAVAILABLE.into())
        };
        permit()?;
        if let Ok(area) = area.as_ref() {
            capture::outline(window.handle, *area, dark, closed);
        }
        let image = if selection.image {
            let area = area?;
            permit()?;
            let png = capture::capture(window.handle, area)?;
            check()?;
            Some((area, png))
        } else {
            None
        };
        if pass()? != first {
            return Err(CHANGED.into());
        }
        check()?;
        let final_grid = grid_element(&client, &window, selection)?;
        if !uia(client.CompareElements(&final_grid, &element))?.as_bool() {
            return Err(CHANGED.into());
        }
        permit()?;
        if let Some((area, png)) = image {
            let text = crate::runtime::ocr::preview_text(&png).map_err(
                |_| "Windows OCR is unavailable. Check the language pack or request values only.",
            )?;
            permit()?;
            preview::match_text(&text, &first.0)?;
            let (hash, mut result) = super::evidence(selection, first.0)?;
            result["tableEvidence"]["excel"]["preview"] = json!({
                "width":area.right-area.left,"height":area.bottom-area.top,
                "hash":super::digest(&png), "png":STANDARD.encode(png)
            });
            permit()?;
            Ok((hash, result))
        } else {
            super::evidence(selection, first.0)
        }
    }
}
