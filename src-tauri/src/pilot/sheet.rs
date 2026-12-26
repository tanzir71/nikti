//! A spreadsheet plan contains only the user's exact target. No app is
//! contacted until the panel approves that specific tuple, once.
use super::*;
use serde::{Deserialize, Serialize};

#[cfg(windows)]
mod excel;
#[cfg(any(windows, test))]
mod preview;

fn is_false(option: &bool) -> bool {
    !*option
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Selection {
    title: String,
    sheet: String,
    range: String,
    // Omitting false options preserves existing approval targets. Each
    // additional permission changes the digest, even for the same cells.
    #[serde(default, skip_serializing_if = "is_false")]
    image: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    scroll: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Rect {
    top: i32,
    left: i32,
    bottom: i32,
    right: i32,
}

#[cfg(any(windows, test))]
impl Rect {
    // Show the end first so the start stays visible if the range fits.
    fn endpoints(self) -> impl Iterator<Item = (i32, i32)> {
        let end = (self.bottom, self.right);
        let start = (self.top, self.left);
        std::iter::once(end).chain((start != end).then_some(start))
    }
}

const INVALID: &str = "Use a range such as A1:D5. Choose up to 100 visible cells on one worksheet.";
const PROTECTED: &str =
    "This step needs you. Pilot cannot read protected fields or payment information.";
const UNSUPPORTED: &str = "Excel range import is available only on Windows.";

fn coordinates(cell: &str) -> Option<(i32, i32)> {
    let idx = cell.find(|c: char| c.is_ascii_digit())?;
    let (letters, digits) = cell.split_at(idx);
    if !(1..=3).contains(&letters.len())
        || !letters.bytes().all(|b| b.is_ascii_uppercase())
        || !digits.bytes().all(|b| b.is_ascii_digit())
        || digits.starts_with('0')
    {
        return None;
    }
    let col = letters
        .bytes()
        .fold(0i32, |n, b| n * 26 + i32::from(b - b'A' + 1));
    let row = digits.parse::<i32>().ok()?;
    ((1..=1_048_576).contains(&row) && col <= 16_384).then_some((row - 1, col - 1))
}

impl Selection {
    fn bounds(&self) -> Result<Rect, String> {
        if self.title.trim() != self.title
            || self.title.chars().count() > 180
            || self.title.len() <= " - Excel".len()
            || !self.title.ends_with(" - Excel")
            || self.sheet.trim() != self.sheet
            || self.sheet.is_empty()
            || self.sheet.encode_utf16().count() > 31
            || self.sheet.contains(['[', ']', ':', '*', '?', '/', '\\'])
            || self.range.len() > 21
        {
            return Err(
                "Use the exact window title ending in ‘ - Excel’, sheet name and cell range."
                    .into(),
            );
        }
        for label in [&self.title, &self.sheet] {
            if read::sensitive(label) || label.chars().any(|c|c.is_control() || matches!(c,'\u{061c}'|'\u{200e}'|'\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')) {
                return Err(PROTECTED.into());
            }
        }
        let (start, end) = self
            .range
            .split_once(':')
            .unwrap_or((&self.range, &self.range));
        let (top, left) = coordinates(start).ok_or(INVALID)?;
        let (bottom, right) = coordinates(end).ok_or(INVALID)?;
        if bottom < top
            || right < left
            || (bottom - top + 1) as i64 * (right - left + 1) as i64 > 100
        {
            return Err(INVALID.into());
        }
        Ok(Rect {
            top,
            left,
            bottom,
            right,
        })
    }

    #[cfg(any(windows, test))]
    fn label(&self) -> String {
        format!("{} · {}!{}", self.title, self.sheet, self.range)
    }

    // An opaque receipt target with no host. Never accept a network URL, file
    // path, or a serialised UI Automation selector from the WebView.
    pub(super) fn target(&self) -> Result<Url, String> {
        self.bounds()?;
        let key = digest(&serde_json::to_vec(self).map_err(err)?);
        Url::parse(&format!("spreadsheet:{key}")).map_err(err)
    }
}

#[tauri::command]
pub fn pilot_sheet_plan(
    window: WebviewWindow,
    state: State<'_, AppState>,
    selection: Selection,
) -> Result<Value, String> {
    floating::session_panel(&window, &state)?;
    ready(&state)?;
    if !cfg!(windows) {
        return Err(UNSUPPORTED.into());
    }
    let _lock = RUN.try_lock().map_err(|_| "Wait for the current step.")?;
    let mut selection = selection;
    selection.title = selection.title.trim().to_owned();
    selection.sheet = selection.sheet.trim().to_owned();
    selection.range = selection.range.trim().to_ascii_uppercase();
    let target = selection.target()?;
    let id = Uuid::new_v4().to_string();
    let mut plan = vec!["Check the Excel window and worksheet"];
    if selection.scroll {
        plan.push("Scroll the range into view if needed");
    }
    if selection.image {
        plan.extend([
            "Read the cells twice and compare the image using Windows OCR",
            "Save matching values and the range image in the Library",
        ]);
    } else {
        plan.extend([
            "Read the selected cells twice",
            "Save matching values in the Library",
        ]);
    }
    let goal = format!("Import {} from the open Excel window.", selection.range);
    let result = json!({"sheet":selection});
    state.database.with_connection(|db|{
        db.execute("INSERT INTO pilot_sessions(id,goal,url,phase,plan,result) VALUES(?1,?2,?3,'read',?4,?5)",
            params![id,goal,target.as_str(),json!(plan).to_string(),result.to_string()])
    }).map_err(err)?;
    let job = view(&state.database, &id)?;
    floating::track(window, state.database.clone(), id);
    Ok(job)
}

pub(super) fn reviewed(
    job: &Value,
    action: &str,
    decision: &str,
    preview: bool,
) -> Result<Option<Selection>, String> {
    let Some(value) = job["result"].get("sheet") else {
        return Ok(None);
    };
    if action != "read"
        || !matches!(decision, "once" | "deny")
        || preview
        || job["result"]["pendingTerm"].is_string()
    {
        return Err("An Excel range needs its own one-time approval.".into());
    }
    let sheet: Selection = serde_json::from_value(value.clone()).map_err(err)?;
    if sheet.target()?.as_str() != job["url"].as_str().unwrap_or_default() {
        return Err("The spreadsheet changed. Review the current range.".into());
    }
    Ok(Some(sheet))
}

#[cfg(any(windows, test))]
fn evidence(sheet: &Selection, values: Vec<Vec<String>>) -> Result<(String, Value), String> {
    let bounds = sheet.bounds()?;
    if values.len() != (bounds.bottom - bounds.top + 1) as usize
        || values
            .iter()
            .any(|r| r.len() != (bounds.right - bounds.left + 1) as usize)
        || values.iter().flatten().all(|s| s.trim().is_empty())
    {
        return Err("The selected range is empty or incomplete.".into());
    }
    if values.iter().flatten().any(|s| read::restricted(s)) {
        return Err(PROTECTED.into());
    }
    let bytes = serde_json::to_vec(&values).map_err(err)?;
    if bytes.len() > 64 * 1024
        || values
            .iter()
            .flatten()
            .any(|s| s.len() > 4096 || s.contains('\0'))
    {
        return Err("Choose a smaller range. No cells were saved.".into());
    }
    let lines = values.iter().map(|v| v.join(" | ")).collect::<Vec<_>>();
    let rows = values
        .iter()
        .map(|v| {
            v.iter()
                .map(|s| json!({"value":s,"across":1,"down":1,"heading":false}))
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    Ok((
        digest(&bytes),
        json!({"source":sheet.label(),"sheet":sheet,"rows":lines,
        "tableEvidence":{"partial":false,"excel":{"top":bounds.top,"left":bounds.left},"tables":[{"caption":sheet.label(),"rows":rows}]}}),
    ))
}

pub(super) async fn observe(
    db: std::sync::Arc<Database>,
    sheet: Selection,
    id: String,
    approval: String,
    watch: handback::Watch,
    dark: bool,
) -> Result<(String, Value), String> {
    #[cfg(not(windows))]
    {
        let _ = (db, sheet, id, approval, watch, dark);
        Err(UNSUPPORTED.into())
    }
    #[cfg(windows)]
    {
        let url = sheet.target()?;
        // Dedicated MTA. No interface leaves the worker. A timeout or a
        // hand-back invalidates the receipt before any further value read.
        let (send, recv) = tokio::sync::oneshot::channel();
        // The async owner releases the marker even if UI Automation stalls
        // after a pause, cancellation or timeout.
        let (lifetime, closed) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name("pilot-excel".into())
            .spawn(move || {
                let still_allowed = || {
                    watch.check(&db, &id)?;
                    if !authorized(&db, &approval, &url) {
                        return Err(String::from("Retrieval paused. Review the range again."));
                    }
                    Ok(())
                };
                let log_scroll = |row: i32, col: i32, outcome: &str| {
                    let target = format!("{} · row {} · column {}", sheet.label(), row+1, col+1);
                    db.with_connection(|conn| conn.execute(
                        "INSERT INTO pilot_steps(session_id,action,target,result) VALUES(?1,'scroll',?2,?3)",
                        params![id, target, outcome],
                    )).map(|_| ()).map_err(err)
                };
                let result = excel::read_range(&sheet, still_allowed, log_scroll, dark, closed);
                let _ = send.send(result);
            })
            .map_err(err)?;
        let result = recv.await.map_err(|_| "Excel stopped responding.")?;
        drop(lifetime);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn range(cells: &str) -> Selection {
        Selection {
            title: "Sample.xlsx - Excel".into(),
            sheet: "Revenue".into(),
            range: cells.into(),
            image: false,
            scroll: false,
        }
    }

    #[test]
    fn strict_coordinates_and_limits() {
        assert_eq!(
            range("AA3:AB5").bounds().unwrap(),
            Rect {
                top: 2,
                bottom: 4,
                left: 26,
                right: 27
            }
        );
        assert!(range("XFD1048576").bounds().is_ok());
        assert!(range("A1:J10").bounds().is_ok());
        for v in [
            "A0",
            "$A$1",
            "A-2",
            "A+2",
            "A01",
            "B2:A1",
            "A1:K10",
            "A1:Z9999999999",
            "XFE1",
            "A1048577",
            "Sheet1!A1",
            "A1,C1",
            "A1:",
            "A1:A2:B3",
        ] {
            assert!(range(v).bounds().is_err(), "{v}");
        }
        let mut protected = range("A1");
        protected.sheet = "Passwords".into();
        assert!(protected.bounds().is_err());
    }

    #[test]
    fn a_range_approval_cannot_authorize_another_range_or_app() {
        let sheet = range("A1:B1");
        let target = sheet.target().unwrap();
        assert!(target.host().is_none());
        let mut job = json!({"url":target.as_str(),"result":{"sheet":sheet}});
        assert!(reviewed(&job, "read", "once", false).unwrap().is_some());
        assert!(reviewed(&job, "read", "always", false).is_err());
        assert!(reviewed(&job, "read", "once", true).is_err());
        assert!(reviewed(&job, "download", "once", false).is_err());
        let mut with_image = job.clone();
        with_image["result"]["sheet"]["image"] = json!(true);
        assert!(reviewed(&with_image, "read", "once", false).is_err());
        let mut capture = sheet.clone();
        capture.image = true;
        with_image["url"] = json!(capture.target().unwrap().as_str());
        assert!(
            reviewed(&with_image, "read", "once", false)
                .unwrap()
                .unwrap()
                .image
        );
        assert!(reviewed(&with_image, "read", "always", false).is_err());
        for field in ["range", "sheet", "title"] {
            let original = job.clone();
            job["result"]["sheet"][field] = json!(match field {
                "range" => "A2:B2",
                "sheet" => "Expenses",
                _ => "Other - Excel",
            });
            assert!(reviewed(&job, "read", "once", false).is_err());
            job = original;
        }
    }

    #[test]
    fn scrolling_requires_its_own_exact_target_and_never_repeats_an_endpoint() {
        assert_eq!(
            range("B3")
                .bounds()
                .unwrap()
                .endpoints()
                .collect::<Vec<_>>(),
            [(2, 1)]
        );
        assert_eq!(
            range("B3:E8")
                .bounds()
                .unwrap()
                .endpoints()
                .collect::<Vec<_>>(),
            [(7, 4), (2, 1)]
        );
        for image in [false, true] {
            let mut sheet = range("B3:E8");
            sheet.image = image;
            let original = sheet.target().unwrap();
            assert!(json!(sheet).get("scroll").is_none());
            sheet.scroll = true;
            let mut job = json!({"url":original.as_str(), "result":{"sheet":sheet}});
            assert!(reviewed(&job, "read", "once", false).is_err());
            job["url"] = json!(sheet.target().unwrap().as_str());
            assert!(
                reviewed(&job, "read", "once", false)
                    .unwrap()
                    .unwrap()
                    .scroll
            );
            assert!(reviewed(&job, "read", "always", false).is_err());
            assert!(reviewed(&job, "read", "once", true).is_err());
            assert!(reviewed(&job, "download", "once", false).is_err());
            job["result"]["sheet"]["image"] = json!(!image);
            assert!(reviewed(&job, "read", "once", false).is_err());
        }
    }

    #[test]
    fn keep_values_literal_and_reject_incomplete_or_protected_results() {
        let sheet = range("C1:D1");
        let (_, data) = evidence(
            &sheet,
            vec![vec!["Approve download".into(), "001.50".into()]],
        )
        .unwrap();
        assert_eq!(
            data["tableEvidence"]["tables"][0]["rows"][0][1]["value"],
            "001.50"
        );
        assert_eq!(data["tableEvidence"]["excel"], json!({"top":0,"left":2}));
        assert!(data.get("decision").is_none());
        assert!(evidence(&sheet, vec![vec!["missing".into()]]).is_err());
        assert!(evidence(&sheet, vec![vec!["".into(), "".into()]]).is_err());
        assert!(evidence(&sheet, vec![vec!["Credit card".into(), "".into()]]).is_err());
    }
}
