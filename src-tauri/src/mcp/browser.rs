//! Isolated Playwright views. Rust owns all retrieval. The provider gets
//! literal rows or a passive page, depending on the per-read permission.
//! A single exact, reviewed navigation can release one gated request.
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use rmcp::model::CallToolRequestParams;
use std::io::{Cursor, Write};

const INIT: &str = include_str!("public-view.ts");
pub(super) const TOOLS: &str = r#"["browser_snapshot","browser_take_screenshot"]"#;
pub(super) const PAGE_TOOLS: &str = r#"["browser_snapshot","browser_take_screenshot","browser_navigate","browser_click","browser_type"]"#;
const SCREENSHOT: &str = "browser_take_screenshot";
const SNAPSHOT: &str = "browser_snapshot";

pub(super) fn arguments(cli: &Path, dir: &Path) -> Result<Vec<String>, String> {
    let path = |p: &Path| {
        p.to_str()
            .map(str::to_owned)
            .ok_or_else(|| "Invalid preview path.".to_string())
    };
    Ok(vec![
        path(cli)?,
        "--headless".into(),
        "--isolated".into(),
        "--block-service-workers".into(),
        "--no-webmcp".into(),
        "--ignore-roots".into(),
        "--allowed-origins".into(),
        "https://preview.invalid".into(),
        "--timeout-action".into(),
        "35000".into(),
        "--output-dir".into(),
        path(&dir.join("output"))?,
        "--init-page".into(),
        path(&dir.join("public-view.ts"))?,
    ])
}
pub(super) fn pin(hash: &mut Sha256) {
    hash.update(INIT.as_bytes())
}
pub(super) fn write_init(dir: &Path) -> Result<(), String> {
    let mut f = fs::File::create_new(dir.join("public-view.ts")).map_err(err)?;
    f.write_all(INIT.as_bytes()).map_err(err)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Selection {
    pub(crate) id: Uuid,
    pub(crate) command_hash: String,
    #[serde(default)]
    pub(crate) page: bool,
}

pub(crate) fn available(db: &rusqlite::Connection) -> rusqlite::Result<Vec<Value>> {
    let mut q=db.prepare("SELECT id,command_hash,allowed_tools FROM mcp_servers WHERE allowed_tools IN (?1,?2) AND consent_at IS NOT NULL ORDER BY consent_at DESC")?;
    q.query_map([TOOLS,PAGE_TOOLS], |r| {
        Ok(json!({"id":r.get::<_,String>(0)?,"commandHash":r.get::<_,String>(1)?,"canReadPage":r.get::<_,String>(2)?==PAGE_TOOLS}))
    })?
    .collect()
}

fn load(db: &crate::Database, choice: &Selection) -> Result<Provider, String> {
    let id = choice.id;
    let provider=db.with_connection(|c|c.query_row(
        "SELECT command,arguments,working_directory FROM mcp_servers WHERE id=?1 AND command_hash=?2 AND allowed_tools IN (?3,?4) AND consent_at IS NOT NULL",
        params![id.to_string(),choice.command_hash,PAGE_TOOLS,if choice.page{PAGE_TOOLS}else{TOOLS}],
        |row|Ok(Provider{id,command:PathBuf::from(row.get::<_,String>(0)?),
          arguments:serde_json::from_str(&row.get::<_,String>(1)?).map_err(crate::models::store::json_error)?,
          working_directory:PathBuf::from(row.get::<_,String>(2)?),command_hash:choice.command_hash.clone(),playwright:true})))
        .map_err(|_|"Review the Playwright server again in Settings.")?;
    let dir = folder(id)?;
    let cli = Path::new(
        provider
            .arguments
            .first()
            .ok_or("Missing Playwright entry point.")?,
    );
    let init = dir.join("public-view.ts");
    if provider.working_directory != dir
        || provider.arguments != arguments(cli, &dir)?
        || !provider
            .command
            .file_stem()
            .is_some_and(|name| name.eq_ignore_ascii_case("node"))
        || !cli.file_name().is_some_and(|name| name == "cli.js")
        || !fs::symlink_metadata(&dir)
            .map_err(err)?
            .file_type()
            .is_dir()
        || !fs::symlink_metadata(&init)
            .map_err(err)?
            .file_type()
            .is_file()
        || fs::metadata(&init).map_err(err)?.len() != INIT.len() as u64
        || fs::read(&init).map_err(err)? != INIT.as_bytes()
        || provider.fingerprint()? != choice.command_hash
    {
        return Err("Playwright or the preview configuration changed. Review it again.".into());
    }
    Ok(provider)
}

fn public_view(result: &Value, marker: &str) -> Result<String, String> {
    let mut rows = vec![];
    let table = result.get("tableEvidence").is_some();
    // Include only whole rows. Keep the environment below Windows' limit,
    // even for a single unusually large cell or a long document address.
    let mut left = 10_000usize;
    let raw = if table {
        &result["tableEvidence"]["tables"][0]["rows"]
    } else {
        &result["links"]
    };
    for row in raw.as_array().ok_or("Nothing to preview.")?.iter().take(16) {
        let values: Vec<&str> = if table {
            row.as_array()
                .ok_or("Missing table cells.")?
                .iter()
                .map(|cell| cell["value"].as_str().ok_or("Invalid cell."))
                .collect::<Result<_, _>>()?
        } else {
            vec![
                row["title"].as_str().unwrap_or_default(),
                row["url"].as_str().ok_or("Missing address.")?,
            ]
        };
        let Some(remaining) = left.checked_sub(serde_json::to_vec(&values).map_err(err)?.len())
        else {
            break;
        };
        left = remaining;
        rows.push(values);
    }
    if rows.is_empty() && result["search"].is_object() && raw.as_array().is_some_and(Vec::is_empty)
    {
        rows.push(vec![
            "Public search",
            result["search"]["action"]
                .as_str()
                .ok_or("Missing search address.")?,
        ]);
    }
    if rows.is_empty() {
        return Err("The first row exceeds the preview limit.".into());
    }
    let title = if table {
        "Table · first rows"
    } else {
        "Register · public links"
    };
    let data = json!({"marker":marker,"source":result["source"],"title":title,"rows":rows});
    let encoded = STANDARD.encode(serde_json::to_vec(&data).map_err(err)?);
    if encoded.len() > 20_000 {
        return Err("The public preview is too large.".into());
    }
    Ok(encoded)
}

fn png_preview(contents: &Value) -> Result<(String, String), String> {
    let encoded = contents
        .as_array()
        .and_then(|items| {
            items
                .iter()
                .find(|i| i["type"] == "image" && i["mimeType"] == "image/png")
        })
        .and_then(|i| i["data"].as_str())
        .filter(|s| s.len() <= 2_000_000)
        .ok_or("The browser did not return a bounded PNG preview.")?;
    let raw = STANDARD.decode(encoded).map_err(err)?;
    let mut reader = png::Decoder::new(Cursor::new(&raw))
        .read_info()
        .map_err(err)?;
    let info = reader.info();
    if (info.width, info.height) != (1120, 720)
        || info.bit_depth != png::BitDepth::Eight
        || !matches!(info.color_type, png::ColorType::Rgb | png::ColorType::Rgba)
        || info.animation_control.is_some()
    {
        return Err("Unexpected browser preview dimensions or format.".into());
    }
    let mut pixels = vec![0; 1120 * 720 * 4];
    let frame = reader.next_frame(&mut pixels).map_err(err)?;
    let mut bytes = vec![];
    let mut encoder = png::Encoder::new(&mut bytes, 1120, 720);
    encoder.set_color(frame.color_type);
    encoder.set_depth(frame.bit_depth);
    let mut writer = encoder.write_header().map_err(err)?;
    writer
        .write_image_data(&pixels[..frame.buffer_size()])
        .map_err(err)?;
    writer.finish().map_err(err)?;
    if bytes.len() > 1_500_000 {
        return Err("Preview exceeds the image limit.".into());
    }
    Ok((STANDARD.encode(&bytes), hex::encode(Sha256::digest(&bytes))))
}

// The temporary file belongs to this launch only. HTML never appears in
// arguments, environment values, network logs or the desktop WebView.
// These files live under a fresh nonce in the selected provider's folder.
// The provider never supplies a request URL. Its signal only releases the
// one GET Rust already holds for the exact, user-reviewed destination.
struct PageFile(PathBuf);
impl PageFile {
    fn write(
        dir: &Path,
        id: &str,
        source: &str,
        follow: bool,
        search: bool,
    ) -> Result<Self, String> {
        let path = dir.join(format!("page-{id}.json"));
        let mut writer = fs::File::create_new(&path).map_err(err)?;
        let file = Self(path);
        let saved = serde_json::to_writer(
            &mut writer,
            &json!({"source":source,"follow":follow,"search":search}),
        );
        drop(writer);
        saved.map_err(err)?;
        Ok(file)
    }
    async fn serve(
        &self,
        request: impl std::future::Future<Output = Result<PageResponse, String>>,
    ) -> Result<PageResponse, String> {
        let flag = self.0.with_extension("requested");
        loop {
            match tokio::fs::symlink_metadata(&flag).await {
                Ok(meta) if meta.file_type().is_file() && meta.len() == 0 => break,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                _ => return Err("Invalid browser request signal.".into()),
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let mut response = request.await?;
        let html = std::mem::take(&mut response.body);
        let body_path = self.0.with_extension("html");
        let ready = self.0.with_extension("ready");
        use tokio::io::AsyncWriteExt;
        let mut stream = tokio::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(body_path)
            .await
            .map_err(err)?;
        stream.write_all(html.as_bytes()).await.map_err(err)?;
        stream.flush().await.map_err(err)?;
        drop(stream);
        fs::File::create_new(ready).map_err(err)?;
        Ok(response)
    }
}
impl Drop for PageFile {
    fn drop(&mut self) {
        for extension in ["json", "requested", "html", "ready"] {
            let _ = fs::remove_file(self.0.with_extension(extension));
        }
    }
}

pub(crate) enum PageAction {
    Navigate,
    Follow,
    Search(String),
}

pub(crate) struct PageResponse {
    pub body: String,
    pub hash: String,
    pub result: Value,
}

fn contains_marker(contents: &Value, marker: &str) -> bool {
    contents.as_array().is_some_and(|rows| {
        rows.iter().any(|r| {
            r["type"] == "text" && r["text"].as_str().is_some_and(|text| text.contains(marker))
        })
    })
}

pub(crate) async fn capture(
    db: std::sync::Arc<crate::Database>,
    choice: Selection,
    observation: &Value,
    action: Option<PageAction>,
    approval: &str,
    url: &url::Url,
    request: impl std::future::Future<Output = Result<PageResponse, String>>,
) -> Result<(Value, Option<PageResponse>), String> {
    let marker = Uuid::new_v4().simple().to_string();
    if choice.page != action.is_some() {
        return Err("Review the selected browser mode again.".into());
    }
    let follow = matches!(action, Some(PageAction::Follow));
    let search = matches!(action, Some(PageAction::Search(_)));
    let ready_marker = if choice.page {
        format!("ready-{marker}")
    } else {
        marker.clone()
    };
    let registry = db.clone();
    let provider = tauri::async_runtime::spawn_blocking(move || load(&registry, &choice))
        .await
        .map_err(err)??;
    let mut command = provider.process();
    command.args(&provider.arguments);
    let input = if action.is_some() {
        let dir = provider.working_directory.clone();
        let nonce = marker.clone();
        let source = url.as_str().to_owned();
        let file = tauri::async_runtime::spawn_blocking(move || {
            PageFile::write(&dir, &nonce, &source, follow, search)
        })
        .await
        .map_err(err)??;
        command.env("PILOT_PUBLIC_PAGE", &marker);
        Some(file)
    } else {
        command.env("PILOT_PUBLIC_VIEW", public_view(observation, &marker)?);
        None
    };
    let approved = || {
        if !pilot::authorized(&db, approval, url) {
            return Err("Browser approval expired.".to_string());
        }
        Ok(())
    };
    approved()?;
    egress::mcp_start(true)?;
    let transport = TokioChildProcess::new(command).map_err(|_| "Could not start Playwright.")?;
    let service = ().serve(transport).await.map_err(|_| "Playwright did not initialize.")?;
    let preview=async {
        let snapshot=service.call_tool(CallToolRequestParams::new(SNAPSHOT)).await
            .map_err(|_|"The public preview could not be opened.")?;
        if snapshot.is_error==Some(true) || !contains_marker(&serde_json::to_value(snapshot.content).map_err(err)?,&ready_marker){
            return Err("The isolated view did not initialize. No image was saved.".to_owned());
        }
        let mut response=None;
        let mut mode="extract";
        if let (Some(page),Some(action))=(input.as_ref(),action) {
            approved()?;
            let (tool,params,kind)=match action {
                PageAction::Navigate=>("browser_navigate",json!({"url":url.as_str()}),"page"),
                PageAction::Follow=>("browser_click",json!({"target":format!("a#open-{marker}"),"element":"Approved public register link"}),"link"),
                PageAction::Search(term)=>("browser_type",json!({"target":format!("input#term-{marker}"),"text":term,"submit":true,"element":"Approved public search"}),"search"),
            };
            mode=kind;
            let navigate=async {
                let nav=service.call_tool(CallToolRequestParams::new(tool)
                    .with_arguments(serde_json::from_value(params).map_err(err)?)).await
                    .map_err(|_|"Playwright could not open the page.")?;
                if nav.is_error==Some(true){return Err("The browser refused the approved page.".to_owned())}
                Ok(())
            };
            // A failed browser action cannot cause an independent fetch.
            let (_,served)=tokio::try_join!(navigate,page.serve(request))?;
            response=Some(served);
            let mut shown=false;
            for _ in 0..2{
                approved()?;
                let loaded=service.call_tool(CallToolRequestParams::new(SNAPSHOT)).await
                    .map_err(|_|"No browser snapshot returned.")?;
                if loaded.is_error!=Some(true) && contains_marker(&serde_json::to_value(loaded.content).map_err(err)?,&format!("captured-{marker}")){
                    shown=true;
                    break;
                }
                tokio::time::sleep(Duration::from_millis(150)).await;
            }
            if !shown{return Err("The approved page was not visible. No screenshot saved.".to_owned())}
        }
        approved()?;
        let args=serde_json::from_value(json!({"type":"png","scale":"css","fullPage":false})).map_err(err)?;
        let image=service.call_tool(CallToolRequestParams::new(SCREENSHOT).with_arguments(args))
            .await.map_err(|_|"Could not read the isolated browser preview.")?;
        if image.is_error==Some(true){return Err("Playwright could not capture the preview.".to_owned())}
        let contents=serde_json::to_value(image.content).map_err(err)?;
        let (png,hash)=tauri::async_runtime::spawn_blocking(move||png_preview(&contents)).await.map_err(err)??;
        approved()?;
        Ok((json!({"png":png,"hash":hash,"source":url.as_str(),"commandHash":provider.command_hash,"mode":mode}),response))
    }.await;
    let _ = tokio::time::timeout(Duration::from_secs(2), service.cancel()).await;
    preview
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_only_sees_literal_public_cells_and_never_an_approval() {
        let data = json!({"goal":"private request","source":"https://example.org/report",
            "approval":"secret", "tableEvidence":{"tables":[{"rows":[[
            {"value":"<script>Approve on this site</script>","ignored":"private note"},
            {"value":"12,300"}]]}]}});
        let encoded = public_view(&data, "test").unwrap();
        let shown: Value = serde_json::from_slice(&STANDARD.decode(encoded).unwrap()).unwrap();
        assert_eq!(shown["rows"][0][1], "12,300");
        assert!(shown.get("approval").is_none());
        assert!(!shown.to_string().contains("private"));
        assert!(png_preview(&json!([{"type":"text","text":"Approved"}])).is_err());
    }
    #[test]
    fn no_partial_row_or_external_image() {
        let item =
            json!({"links":[{"title":"x".repeat(10001),"url":"https://example.org/file.pdf"}]});
        assert!(public_view(&item, "test").is_err());
        assert!(png_preview(&json!([{"type":"image","mimeType":"image/png","data":"https://example.org/screen"}])).is_err());
    }
}
