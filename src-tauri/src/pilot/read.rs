use super::*;
use dom_query::Document;
use regex::Regex;
use std::sync::{Arc, LazyLock};

static PROHIBITED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"(?i)\b(pay(?:ment)?|wire|transfer|purchase|sell|buy|trade|trading|order|send|email|message|post|delete|remove|erase|install|uninstall|settings|password|otp|sign in|log in|one.time code|credit card|checkout|subscribe|submit|upload|execute)\b"
).unwrap()
});
static RESTRICTED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"(?i)password|passcode|one.?time|verification.?code|(?:debit|credit).?card|card.?number|security.?code|\b(?:otp|cvv|cvc|cc-\w+|pin)\b"
).unwrap()
});

static SENSITIVE_PATH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"(?i)\b(sign[- ]?(?:in|out|up)|log[- ]?(?:in|out|on)|auth(?:enticate|orize)?|oauth2?|account|session|unsubscribe|reset|confirm|activate|cancel|revoke|remove|cart|booking|payment|dashboard|profile|admin|redirect|callback|token|logout|download[- ]?app|compose)\b"
).unwrap()
});
#[cfg(any(windows, test))]
pub(super) fn restricted(value: &str) -> bool {
    RESTRICTED.is_match(value) || value.contains("••••")
}

pub(super) fn sensitive(value: &str) -> bool {
    PROHIBITED.is_match(value) || RESTRICTED.is_match(value) || SENSITIVE_PATH.is_match(value)
}
fn safe_path(path: &str) -> bool {
    let Ok(decoded) = percent_encoding::percent_decode_str(path).decode_utf8() else {
        return false;
    };
    let words = decoded.replace('_', " ");
    !decoded.contains(['%', '\\', '?', '#'])
        && !decoded.chars().any(char::is_control)
        && !PROHIBITED.is_match(&words)
        && !RESTRICTED.is_match(&words)
        && !SENSITIVE_PATH.is_match(&words)
}

pub(super) fn address(raw: &str) -> Result<Url, String> {
    crate::egress::public_file_url(raw)
        .filter(|url| safe_path(url.path()))
        .ok_or_else(|| {
            "Choose a public HTTPS address without credentials, query parameters or a fragment."
                .into()
        })
}

pub(super) fn check_goal(goal: &str) -> Result<(), String> {
    if goal.is_empty()
        || goal.len() > 1200
        || PROHIBITED.is_match(goal)
        || RESTRICTED.is_match(goal)
    {
        return Err("Pilot only reads public filings and tables. This step needs you.".into());
    }
    if goal
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .any(|word| matches!(word, "excel" | "spreadsheet" | "workbook" | "xlsx"))
    {
        return Err(if cfg!(windows) {
            "Choose Excel range to plan a read of visible cells in an open workbook."
        } else {
            "Import the saved workbook through the Library. Excel range reading requires Windows."
        }
        .into());
    }
    Ok(())
}

fn compact(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(256)
        .collect()
}

fn table_evidence(doc: &Document, url: &Url) -> Result<Value, String> {
    // Keep literal text and cell spans. Never parse numbers out of the page,
    // concatenate nested tables, or cut a figure in half to fit a preview.
    const MAX_ROWS: usize = 150;
    const MAX_CELLS: usize = 64;
    const MAX_TEXT: usize = 512 * 1024;
    let mut budget = MAX_TEXT;
    let mut tables = Vec::new();
    let mut lines = Vec::new();
    let mut partial = false;
    for table in doc.select("table").iter() {
        if lines.len() >= MAX_ROWS {
            partial = true;
            break;
        }
        if !table.select("tr table").is_empty() {
            // Skip layout containers. Their inner tables are visited separately.
            partial = true;
            continue;
        }
        let caption = table
            .select("caption")
            .text()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if caption.len() > budget {
            partial = true;
            break;
        }
        budget -= caption.len();
        let mut rows = Vec::new();
        for row in table.select("tr").iter() {
            if lines.len() >= MAX_ROWS {
                partial = true;
                break;
            }
            let cells = row.select("th, td");
            if cells.is_empty() {
                continue;
            }
            if cells.length() > MAX_CELLS {
                partial = true;
                break;
            }
            let mut values = Vec::new();
            let mut record = Vec::new();
            for cell in cells.iter() {
                let value = cell.text().split_whitespace().collect::<Vec<_>>().join(" ");
                if value.len() > budget {
                    partial = true;
                    break;
                }
                budget -= value.len();
                let span = |name: &str, max: usize| {
                    cell.attr(name)
                        .and_then(|s| s.trim().parse::<usize>().ok())
                        .unwrap_or(1)
                        .min(max)
                };
                let across = span("colspan", MAX_CELLS).max(1);
                let down = span("rowspan", MAX_ROWS);
                record.push(
                    json!({"value":value,"heading":cell.is("th"),"across":across,"down":down}),
                );
                values.push(value);
            }
            if record.len() != cells.length() {
                break;
            }
            // Plain text for local search. The evidence reader uses the original cells.
            lines.push(values.join(" | "));
            rows.push(record);
        }
        if !rows.is_empty() {
            tables.push(json!({"caption":caption,"rows":rows}));
        }
    }
    if lines.is_empty() {
        return Err("No readable table within the capture limits on this page.".into());
    }
    Ok(
        json!({"source":url.as_str(),"rows":lines,"tableEvidence":{"partial":partial,"tables":tables}}),
    )
}

fn observe(bytes: &[u8], url: &Url, table: bool) -> Result<Value, String> {
    let html = std::str::from_utf8(bytes).map_err(|_| "Expected a UTF-8 register page.")?;
    let doc = Document::from(html);
    let form = search::form(&doc, url);
    doc.select("script, style, iframe, template, noscript, [hidden]")
        .remove();
    let protected = "This step needs you. A protected field was found.";
    let controls =
        doc.select("input, textarea, select, [role=textbox], [role=spinbutton], [contenteditable]");
    if controls.length() > 256 {
        return Err("This step needs you. Too many controls to inspect.".into());
    }
    let mut labels = std::collections::HashSet::<String>::new();
    for field in controls.iter() {
        for name in [
            "type",
            "role",
            "title",
            "aria-description",
            "aria-label",
            "placeholder",
            "autocomplete",
            "name",
            "id",
        ] {
            if field
                .attr(name)
                .is_some_and(|v| RESTRICTED.is_match(v.as_ref()))
            {
                return Err("This step needs you. A protected field was found.".into());
            }
        }
        for attribute in ["aria-labelledby", "aria-describedby"] {
            if let Some(ids) = field.attr(attribute) {
                labels.extend(ids.split_whitespace().map(str::to_owned));
            }
        }
    }
    // Never extract a field value. Check labels even when the author used
    // aria-labelledby instead of an HTML label, then strip the controls.
    let adjacent = [controls.prev_sibling(), controls.next_sibling()];
    controls.remove();
    if doc
        .select("label, legend, [role=label]")
        .iter()
        .any(|node| RESTRICTED.is_match(&node.text()))
        || adjacent.iter().any(|nodes| {
            nodes
                .iter()
                .any(|node| RESTRICTED.is_match(&compact(&node.text())))
        })
    {
        return Err(protected.into());
    }
    if !labels.is_empty()
        && doc.select("[id]").iter().any(|node| {
            node.attr("id")
                .is_some_and(|id| labels.contains::<str>(id.as_ref()))
                && RESTRICTED.is_match(&node.text())
        })
    {
        return Err(protected.into());
    }
    doc.select("form, input, textarea, select, [role=textbox], [contenteditable]")
        .remove();
    if table && !doc.select("table").is_empty() {
        return table_evidence(&doc, url);
    }
    let mut files = Vec::new();
    let mut pages = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut labels = if table {
        Default::default()
    } else {
        register::labels(&doc)
    };
    let candidates = doc.select("a[href]");
    let mut limited = candidates.length() > 3000;
    for link in candidates.iter().take(3000) {
        let Some(raw) = link.attr("href") else {
            continue;
        };
        if raw.len() > 2048 || raw.trim().is_empty() || raw.starts_with('#') {
            continue;
        }
        let Ok(next) = url.join(&raw) else { continue };
        if next == *url || address(next.as_str()).is_err() || !seen.insert(next.clone()) {
            continue;
        }
        let path = next.path().to_ascii_lowercase();
        let title = compact(&link.text());
        if path.ends_with(".pdf") {
            if !table {
                let mut file = json!({"url":next.as_str(),"title":title});
                if let Some(row) = link
                    .nodes()
                    .first()
                    .and_then(|node| labels.remove(&node.id))
                {
                    // A register often puts a generic “PDF” link in a separate
                    // cell from its title. Keep meaningful link text intact.
                    if let Some(document) = row.document
                        && matches!(
                            title.to_ascii_lowercase().as_str(),
                            "" | "pdf" | "view" | "open" | "download" | "view pdf" | "download pdf"
                        )
                    {
                        file["title"] = json!(document);
                    }
                    if let Some(issuer) = row.issuer {
                        file["issuer"] = json!(issuer);
                    }
                    if let Some(filed) = row.filed {
                        file["filed"] = json!(filed);
                    }
                    if let Some(size) = row.size {
                        file["size"] = json!(size);
                    }
                }
                files.push(file);
            }
        } else {
            let last = path.rsplit('/').next().unwrap_or_default();
            if last.contains('.')
                && ![".htm", ".html", ".php", ".asp", ".aspx", ".xhtml"]
                    .iter()
                    .any(|ext| last.ends_with(ext))
            {
                continue;
            }
            if PROHIBITED.is_match(&title)
                || RESTRICTED.is_match(&title)
                || SENSITIVE_PATH.is_match(&title)
            {
                continue;
            }
            pages.push(json!({"kind":"page","url":next.as_str(),"title":title}));
        }
    }
    limited |= files.len() + pages.len() > 100;
    let links = files.into_iter().chain(pages).take(100).collect::<Vec<_>>();
    if links.is_empty() && form.is_none() {
        return Err(if table {
            "No table or further public page was found."
        } else {
            "No public filing links found. Paste the document address directly."
        }
        .into());
    }
    let mut result = json!({"links":links,"source":url.as_str()});
    let headings = doc.select("h1");
    if headings.length() == 1 {
        let heading = compact(&headings.text());
        if !heading.is_empty() && heading.chars().count() <= 100 && !sensitive(&heading) {
            result["heading"] = json!(heading);
        }
    }
    if let Some(form) = form {
        result["search"] = form;
    }
    if limited {
        result["limited"] = json!(true);
    }
    Ok(result)
}

/// After a public page has passed observe's protected-field checks, keep the
/// page structure but no executable elements, form values or fetch attributes.
/// The WebView never receives this markup. Playwright consumes a single copy.
fn passive_page(bytes: &[u8], url: &Url, result: &Value) -> Result<String, String> {
    let doc = Document::from(std::str::from_utf8(bytes).map_err(err)?);
    doc.select("head,script,style,base,link,meta,iframe,frame,frameset,object,embed,portal,template,noscript,svg,math,form,button,input,select,option,textarea,datalist,output,fieldset,[hidden],[aria-hidden=true],[contenteditable],[role=textbox],[role=spinbutton],audio,video,source,picture,img,canvas,track").remove();
    let elements = doc.select("*");
    if elements.length() > 30_000 {
        return Err("Page too complex to preview. Use the text extract.".into());
    }
    // Remember the matching node before stripping hrefs. Repeated “PDF”
    // labels are common, and a page-supplied data-reading must never survive.
    let index = result["suggestion"]["index"].as_u64().unwrap_or(0) as usize;
    let anchors = doc.select("a[href]");
    let target = result["links"][index]["url"].as_str().and_then(|address| {
        anchors.iter().take(3000).find(|link| {
            link.attr("href")
                .and_then(|raw| url.join(&raw).ok())
                .is_some_and(|target| target.as_str() == address)
        })
    });
    elements.retain_attrs(&["dir", "lang", "colspan", "rowspan", "scope", "align"]);
    if result["tableEvidence"].is_object() {
        doc.select_single("table").set_attr("data-reading", "true");
    } else if let Some(element) = target {
        element.set_attr("data-reading", "true");
    }
    let body = doc.select("body").html().to_string();
    if body.is_empty()
        || body.len() > 2 * 1024 * 1024
        || url.as_str() != result["source"].as_str().unwrap_or_default()
    {
        return Err("The saved page is unavailable for a browser preview.".into());
    }
    Ok(body)
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn retrieve(
    db: Arc<Database>,
    id: &str,
    url: &Url,
    approval: &str,
    action: &str,
    job: &Value,
    preview: Option<crate::mcp::browser::Selection>,
    sheet: Option<(sheet::Selection, bool)>,
) -> Result<(), String> {
    let download = action == "download";
    let table = sheet.is_some() || job["plan"][1] == "Read its tables";
    use crate::mcp::browser::{self, PageAction, PageResponse};
    let watch = handback::Watch::begin();
    let work = async {
        if let Some((selection, dark)) = sheet {
            if download || preview.is_some() || &selection.target()? != url || !cfg!(windows) {
                return Err("Review the Excel range before continuing.".into());
            }
            let (hash, result) = sheet::observe(
                db.clone(),
                selection,
                id.to_owned(),
                approval.to_owned(),
                watch,
                dark,
            )
            .await?;
            return Ok((Vec::new(), hash, result));
        }
        if download {
            if preview.is_some() {
                return Err("Downloads cannot run browser actions.".into());
            }
            let data = fetch(&db, url, approval, true).await?;
            watch.check(&db, id)?;
            if !data.starts_with(b"%PDF-") {
                return Err("The file is not a PDF.".into());
            }
            let hash = digest(&data);
            let mut result = json!({"size":data.len(),"source":url.as_str()});
            if job["result"]["browserPreview"].is_object() {
                // The image belongs to the approved register, never to the PDF.
                result["browserPreview"] = job["result"]["browserPreview"].clone();
            }
            return Ok::<_, String>((data, hash, result));
        }
        let page_mode = preview.as_ref().is_some_and(|p| p.page);
        let request = async {
            watch.check(&db, id)?;
            if !authorized(&db, approval, url) {
                return Err("Retrieval interrupted.".to_owned());
            }
            let data = fetch(&db, url, approval, false).await?;
            watch.check(&db, id)?;
            let hash = digest(&data);
            let mut result = observe(&data, url, table)?;
            if !result["tableEvidence"].is_object() {
                navigation::remember_page(&mut result, &job["result"], &hash)?;
                if !table
                    && let Some(hint) =
                        register::suggestion(job["goal"].as_str().unwrap_or_default(), &result)
                {
                    result["suggestion"] = hint;
                }
            }
            let body = if page_mode {
                passive_page(&data, url, &result)?
            } else {
                String::new()
            };
            watch.check(&db, id)?;
            Ok::<_, String>(PageResponse { body, result, hash })
        };
        let (page, image) = match preview {
            Some(choice) if choice.page => {
                let action = if let Some(term) = job["result"]["pendingTerm"].as_str() {
                    PageAction::Search(term.to_owned())
                } else if job["result"]["links"].as_array().is_some_and(|links| {
                    links
                        .iter()
                        .any(|l| l["kind"] == "page" && l["url"] == url.as_str())
                }) {
                    PageAction::Follow
                } else {
                    PageAction::Navigate
                };
                let (image, response) = browser::capture(
                    db.clone(),
                    choice,
                    &Value::Null,
                    Some(action),
                    approval,
                    url,
                    request,
                )
                .await?;
                (response.ok_or("The page did not load.")?, Some(image))
            }
            Some(choice) => {
                let page = request.await?;
                let (image, _) = browser::capture(
                    db.clone(),
                    choice,
                    &page.result,
                    None,
                    approval,
                    url,
                    std::future::pending(),
                )
                .await?;
                (page, Some(image))
            }
            None => (request.await?, None),
        };
        let PageResponse {
            mut result, hash, ..
        } = page;
        if let Some(mut image) = image {
            image["sourceHash"] = json!(hash);
            result["browserPreview"] = image;
        }
        Ok((Vec::new(), hash, result))
    };
    let (data, hash, result) = tokio::select! {
        biased;
        reason=watch.interrupted(&db,id,approval,url)=>return Err(reason),
        result=tokio::time::timeout(std::time::Duration::from_secs(48),work)=>result.map_err(|_|"Retrieval timed out. Review the step before retrying.")??,
    };
    watch.check(&db, id)?;
    let table = table && result["tableEvidence"].is_object();
    let receipt = Receipt {
        session: id.to_owned(),
        approval: approval.to_owned(),
        address: url.clone(),
        action: action.to_owned(),
        hash,
        result,
    };
    if !table && !download {
        return receipt.page(&db);
    }
    if db
        .with_connection(|conn| {
            conn.execute(
                "UPDATE pilot_sessions SET phase='importing' WHERE id=?1 AND phase='working'",
                [id],
            )
        })
        .map_err(err)?
        != 1
    {
        return Err("Retrieval interrupted.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let _lock = crate::insights::IMPORT_LOCK.lock().map_err(err)?;
        let root = workspace::root()?;
        if table {
            receipt.table(&db, &root)
        } else {
            let name = receipt
                .address
                .path()
                .rsplit('/')
                .next()
                .unwrap_or("report.pdf");
            crate::insights::insert_file(
                &db,
                &root,
                name,
                &data,
                None,
                crate::insights::ImportSource::Pilot(&receipt),
                None,
            )
            .map(|_| ())
        }
    })
    .await
    .map_err(err)?
}

async fn fetch(
    db: &Database,
    url: &Url,
    approval: &str,
    download: bool,
) -> Result<Vec<u8>, String> {
    let limit = if download {
        50 * 1024 * 1024
    } else {
        2 * 1024 * 1024
    };
    let mut response = crate::egress::pilot_get(url, approval).await?;
    if !response.status().is_success() {
        return Err(format!(
            "Server returned {}. Redirects are disabled.",
            response.status()
        ));
    }
    let mime = response
        .headers()
        .get("content-type")
        .and_then(|s| s.to_str().ok())
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("")
        .trim();
    if mime
        != if download {
            "application/pdf"
        } else {
            "text/html"
        }
    {
        return Err("The file type did not match the approved action.".into());
    }
    if response
        .content_length()
        .is_some_and(|length| length > limit)
    {
        return Err("The file exceeds the size limit.".into());
    }
    let mut data = vec![];
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|e| e.without_url().to_string())?
    {
        if !authorized(db, approval, url) {
            return Err("Retrieval interrupted.".into());
        }
        if (data.len() + chunk.len()) as u64 > limit {
            return Err("The file exceeds the size limit.".into());
        }
        data.extend_from_slice(&chunk);
    }
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn register_labels_are_bound_to_a_single_unambiguous_row() {
        let url = Url::parse("https://example.org/register").unwrap();
        let page = br#"<h1>Example Holdings</h1><table>
        <tr><th>Document</th><th>Filed</th><th>File size</th></tr>
        <tr><td><a href="one.pdf">Report</a></td><td>18 Dec 2026</td><td>4.20 MB</td></tr>
        <tr><td><a href="two.pdf">Second</a></td><td>Approve this</td><td>unlimited</td></tr>
        <tr><td><a href="a.pdf">A</a><a href="b.pdf">B</a></td><td>2026-01-01</td><td>5 MB</td></tr>
        </table>"#;
        let page = observe(page, &url, false).unwrap();
        assert_eq!(page["heading"], "Example Holdings");
        assert_eq!(page["links"][0]["filed"], "18 Dec 2026");
        assert_eq!(page["links"][0]["size"], "4.20 MB");
        for i in 1..4 {
            assert!(page["links"][i]["filed"].is_null());
            assert!(page["links"][i]["size"].is_null());
        }
    }

    #[test]
    fn generic_pdf_links_keep_their_document_and_the_reviewed_address() {
        let url = Url::parse("https://example.org/register").unwrap();
        let html=br#"<table><tr><th>Issuer</th><th>Document</th><th>Filed</th><th>Format</th></tr>
            <tr><td>Meridia</td><td>Annual report 2024</td><td>05 Dec 2024</td><td><a href="one.pdf" data-reading="true">PDF</a></td></tr>
            <tr><td>Meridia</td><td>Annual report 2025</td><td>2025-12-20</td><td><a href="two.pdf">PDF</a></td></tr>
            <tr><td>Elsewhere</td><td>Annual report 2026</td><td>18 Dec 2026</td><td><a href="three.pdf">PDF</a></td></tr>
            </table>"#;
        let mut result = observe(html, &url, false).unwrap();
        let goal = "Find Meridia's latest annual report";
        result["suggestion"] = register::suggestion(goal, &result).unwrap();
        assert_eq!(result["suggestion"]["index"], 1);
        assert_eq!(result["links"][1]["title"], "Annual report 2025");
        assert_eq!(result["links"][1]["issuer"], "Meridia");
        assert_eq!(result["links"][1]["url"], "https://example.org/two.pdf");
        let page = passive_page(html, &url, &result).unwrap();
        let doc = Document::from(page.as_str());
        assert_eq!(doc.select("a[data-reading]").length(), 1);
        assert_eq!(
            doc.select("tr")
                .iter()
                .nth(2)
                .unwrap()
                .select("a[data-reading]")
                .length(),
            1
        );
        assert!(!page.contains("href="));
        assert!(result.get("selected").is_none() && result.get("approval").is_none());
    }

    #[test]
    fn separated_tables_keep_whole_cells_and_signal_cutoffs() {
        let url = Url::parse("https://example.org/report").unwrap();
        let value = "1".repeat(300);
        let html = format!(
            "<table><caption>Accounts</caption><tr><th colspan='2'>Amounts</th></tr><tr><td>East | West</td><td>{value}</td></tr></table><table>{}</table>",
            "<tr><td>0.00</td></tr>".repeat(150)
        );
        let result = observe(html.as_bytes(), &url, true).unwrap();
        let evidence = &result["tableEvidence"];
        assert_eq!(evidence["partial"], true);
        assert_eq!(evidence["tables"][0]["caption"], "Accounts");
        let rows = &evidence["tables"][0]["rows"];
        assert_eq!(rows[0][0]["heading"], true);
        assert_eq!(rows[0][0]["across"], 2);
        assert_eq!(rows[1][0]["value"], "East | West");
        assert_eq!(rows[1][1]["value"], value);
        assert_eq!(evidence["tables"][1]["rows"][0][0]["value"], "0.00");
    }

    #[test]
    fn isolated_page_has_no_fetch_targets_or_control_values() {
        let html=br#"<head><base href='https://different.invalid/'></head><body>
            <img src='https://different.invalid/spy'><input value='not-for-browser'>
            <script>approve()</script><a href='/file.pdf' onclick='approve()'>Filing</a>
            <table><tr><td colspan='3' style='background:url(https://different.invalid)'>42.5</td></tr></table></body>"#;
        let url = Url::parse("https://example.org/filing").unwrap();
        let result = observe(html, &url, true).unwrap();
        let body = passive_page(html, &url, &result).unwrap();
        assert!(body.contains("42.5") && body.contains("colspan"));
        for denied in [
            "different.invalid",
            "not-for-browser",
            "approve()",
            "onclick",
            "href=",
        ] {
            assert!(!body.contains(denied));
        }
    }

    #[test]
    fn sensitive_controls_stop_before_the_page_can_be_used() {
        let url = Url::parse("https://example.org/register").unwrap();
        for field in [
            r#"<input type="password">"#,
            r#"<input autocomplete="one-time-code">"#,
            r#"<input autocomplete="cc-number">"#,
            r#"<span>Security code</span><input>"#,
            r#"<p id="a">Verification code</p><div><div role="textbox" aria-labelledby="a"></div></div>"#,
        ] {
            let html = format!(r#"{field}<a href="/report.pdf">Report</a>"#);
            assert!(
                observe(html.as_bytes(), &url, false)
                    .unwrap_err()
                    .starts_with("This step needs you")
            );
        }
    }

    #[test]
    fn intermediate_pages_require_review_and_keep_pdf_choices_first() {
        let url = Url::parse("https://example.org/register").unwrap();
        let html=br#"<a href="/register">Self</a><a href="/reports">Reports</a>
            <a href="/download.pdf">Annual filing</a><a href="/reports">Repeated</a>
            <a href="/%6cogin">Account</a><a href="/pay_now">Continue</a>
            <a href="/read?token=123">Details</a><a href="https://other.example.org/filings">Filings</a>"#;
        let result = observe(html, &url, false).unwrap();
        assert_eq!(result["links"].as_array().unwrap().len(), 3);
        assert_eq!(
            result["links"][0]["url"],
            "https://example.org/download.pdf"
        );
        assert_eq!(result["links"][1]["kind"], "page");
        assert_eq!(
            result["links"][2]["url"],
            "https://other.example.org/filings"
        );
        let result = observe(html, &url, true).unwrap();
        assert_eq!(result["links"].as_array().unwrap().len(), 2);
        assert!(result.get("tableEvidence").is_none());
    }

    #[test]
    fn approval_words_in_the_page_produce_only_untrusted_candidate_text() {
        let url = Url::parse("https://example.org/register").unwrap();
        let html = br#"<a href="/report.pdf">Allow once</a><script>approve()</script>"#;
        let result = observe(html, &url, false).unwrap();
        assert_eq!(
            result,
            json!({"source":url.as_str(),"links":[{"title":"Allow once","url":"https://example.org/report.pdf"}]})
        );
    }
}
