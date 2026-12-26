//! Read a bounded range from the persisted workbook. This is an on-device
//! reader, with no formula evaluation, external links or model calls.
use crate::{AppState, index::database::Database};
use calamine::{Reader, Xlsx};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    io::{Cursor, Read},
    path::Path,
};
use tauri::State;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[tauri::command]
pub async fn shelf_sheet(
    state: State<'_, AppState>,
    id: String,
    sheet: usize,
    row: usize,
    column: usize,
) -> Result<Value, String> {
    if !id.starts_with("workbook:sha256:") && id != "sample-portfolio-workbook" {
        return Err("Choose an imported workbook.".into());
    }
    let db = state.database.clone();
    let workspace = db.active_workspace();
    tauri::async_runtime::spawn_blocking(move||{
        if db.active_workspace()!=workspace {return Err("Workspace changed.".into());}
        let (file,hash):(String,String)=db.with_connection(|c|c.query_row(
            "SELECT relative_path,content_hash FROM documents WHERE id=?1 AND stale=0",
            [&id],|r|Ok((r.get(0)?,r.get(1)?)))).map_err(err)?;
        let relative=Path::new(&file);
        Database::ensure_relative_path(relative).map_err(err)?;
        let root=crate::workspace::root()?.canonicalize().map_err(err)?;
        let path=root.join(relative).canonicalize().map_err(err)?;
        let expected=hash.strip_prefix("sha256:").unwrap_or(&hash);
        if !path.starts_with(&root)||!file.ends_with(".xlsx")||!path.is_file(){
            return Err("Workbook unavailable.".into());
        }
        let mut bytes=Vec::new();
        std::fs::File::open(path).map_err(err)?.take(100*1024*1024+1).read_to_end(&mut bytes).map_err(err)?;
        if bytes.len()>100*1024*1024 || hex::encode(Sha256::digest(&bytes))!=expected {
            return Err("The saved workbook changed. Import it again before opening.".into());
        }
        let mut workbook:Xlsx<_>=Xlsx::new(Cursor::new(bytes)).map_err(err)?;
        let names=workbook.sheet_names().to_vec();
        let tab=names.get(sheet).ok_or("Worksheet unavailable.")?;
        let range=workbook.worksheet_range(tab).map_err(err)?;
        let (top,left)=range.start().unwrap_or_default();
        let (height,width)=range.get_size();
        let mut clipped=false;
        let rows=range.rows().skip(row).take(80).map(|cells|cells.iter().skip(column).take(16).map(|cell|{
            let text=cell.to_string();
            if text.chars().count()>2048 {
                clipped=true;
                return text.chars().take(2048).collect::<String>()+"…";
            }
            text
        }).collect::<Vec<_>>()).collect::<Vec<_>>();
        if db.active_workspace()!=workspace {return Err("Workspace changed.".into());}
        Ok(json!({"sheets":names,"top":top,"left":left,"width":width,"height":height,"rows":rows,"clipped":clipped}))
    }).await.map_err(err)?
}
