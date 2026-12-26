//! A comparison reads two visible local PDFs. It has no network authority.
use super::{
    AppState, Connection, State, Uuid, Value, WebviewWindow, digest, err, floating::session_panel,
    json, params, planner, ready,
};
use crate::company::changed_text;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Filing {
    id: String,
    title: String,
    hash: String,
    pages: u32,
    company: Option<String>,
    period: Option<String>,
    #[serde(skip)]
    entity: Option<String>,
}

const FILES: &str = "SELECT d.id,coalesce(nullif(l.title,''),d.id),
    replace(lower(d.content_hash),'sha256:',''),d.page_count,
    coalesce(e.canonical_name,m.issuer),m.period,d.company_id
    FROM documents d LEFT JOIN library_files l ON l.document_id=d.id
    LEFT JOIN entities e ON e.id=d.company_id
    LEFT JOIN library_meta m ON m.document_id=d.id
    WHERE d.stale=0 AND coalesce(l.hidden,0)=0
    AND lower(d.relative_path) LIKE '%.pdf' AND d.page_count BETWEEN 1 AND 10000";

fn filing(row: &rusqlite::Row<'_>) -> rusqlite::Result<Filing> {
    Ok(Filing {
        id: row.get(0)?,
        title: row.get(1)?,
        hash: row.get(2)?,
        pages: row.get(3)?,
        company: row.get(4)?,
        period: row.get(5)?,
        entity: row.get(6)?,
    })
}

fn current(db: &Connection, session: &str) -> rusqlite::Result<Filing> {
    db.query_row(
        &format!("{FILES} AND EXISTS(
         SELECT 1 FROM pilot_documents p JOIN pilot_sessions s ON s.id=p.session_id
         WHERE s.id=?1 AND p.document_id=d.id AND s.phase='done'
           AND json_extract(s.plan,'$[#-1]')=?2
           AND json_extract(s.result,'$.documentId')=p.document_id
           AND p.content_hash=replace(lower(d.content_hash),'sha256:','')
           AND EXISTS(SELECT 1 FROM pilot_approvals a WHERE a.session_id=s.id
             AND a.action='download' AND a.url=p.source_url AND a.decision='once' AND a.consumed=1))"),
        params![session, planner::COMPARE],
        filing,
    )
}

fn earlier(db: &Connection, new: &Filing, id: &str, hash: &str) -> rusqlite::Result<Filing> {
    db.query_row(
        &format!(
            "{FILES} AND d.id=?1 AND replace(lower(d.content_hash),'sha256:','')=?2
            AND d.id<>?3 AND ?2<>?4
            AND (?5 IS NULL OR d.company_id IS NULL OR d.company_id=?5)"
        ),
        params![id, hash, new.id, new.hash, new.entity],
        filing,
    )
}

const STALE: &str =
    "The filing is no longer available for this comparison. Review the saved PDFs in the Library.";

pub(super) fn recent(db: &Connection) -> rusqlite::Result<Vec<Value>> {
    let mut list = db.prepare(
        "SELECT s.id,coalesce(nullif(l.title,''),d.id),s.created_at
        FROM pilot_sessions s JOIN pilot_documents p ON p.session_id=s.id
        JOIN documents d ON d.id=p.document_id
        LEFT JOIN library_files l ON l.document_id=d.id
        WHERE s.phase='done' AND d.stale=0 AND coalesce(l.hidden,0)=0
          AND json_extract(s.plan,'$[#-1]')=?1
          AND json_extract(s.result,'$.documentId')=p.document_id
          AND p.content_hash=replace(lower(d.content_hash),'sha256:','')
        ORDER BY s.created_at DESC,s.id LIMIT 8",
    )?;
    list.query_map([planner::COMPARE], |r| {
        Ok(json!({
            "id":r.get::<_,String>(0)?,"title":r.get::<_,String>(1)?,"at":r.get::<_,i64>(2)?
        }))
    })?
    .collect()
}

#[tauri::command]
pub fn pilot_reopen_comparison(
    window: WebviewWindow,
    state: State<'_, AppState>,
    id: Uuid,
) -> Result<Value, String> {
    session_panel(&window, &state)?;
    ready(&state)?;
    let id = id.to_string();
    state
        .database
        .with_connection(|db| current(db, &id))
        .map_err(|_| STALE)?;
    super::view(&state.database, &id)
}

fn options(db: &Connection, session: &str, search: &str, offset: u32) -> rusqlite::Result<Value> {
    let new = current(db, session)?;
    let remembered: (Option<String>, Option<String>) = db.query_row(
        "SELECT json_extract(result,'$.earlierId'),json_extract(result,'$.earlierHash')
         FROM pilot_sessions WHERE id=?1",
        [session],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let mut stmt = db.prepare(&format!(
        "{FILES}
        AND d.id<>?1 AND replace(lower(d.content_hash),'sha256:','')<>?2
        AND (?3 IS NULL OR d.company_id IS NULL OR d.company_id=?3)
        AND (?4='' OR instr(lower(coalesce(l.title,d.id)),lower(?4))>0
            OR instr(lower(coalesce(e.canonical_name,m.issuer,'')),lower(?4))>0
            OR instr(coalesce(m.period,''),?4)>0)
        ORDER BY CASE WHEN d.id=?6 AND replace(lower(d.content_hash),'sha256:','')=?7 THEN 0
                      WHEN d.company_id=?3 THEN 1 ELSE 2 END,
                 d.indexed_at DESC,d.id LIMIT 13 OFFSET ?5"
    ))?;
    let mut choices = stmt
        .query_map(
            params![
                new.id,
                new.hash,
                new.entity,
                search,
                offset,
                remembered.0,
                remembered.1
            ],
            filing,
        )?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let more = choices.len() > 12;
    choices.truncate(12);
    let selected = choices
        .first()
        .filter(|file| {
            search.is_empty()
                && offset == 0
                && Some(&file.id) == remembered.0.as_ref()
                && Some(&file.hash) == remembered.1.as_ref()
        })
        .map(|file| &file.id);
    Ok(json!({"current":new, "choices":choices, "more":more, "selected":selected}))
}

#[tauri::command]
pub fn pilot_prior_filings(
    window: WebviewWindow,
    state: State<'_, AppState>,
    id: Uuid,
    search: String,
    offset: u32,
) -> Result<Value, String> {
    session_panel(&window, &state)?;
    ready(&state)?;
    if search.len() > 480 {
        return Err("Shorten the filing search.".into());
    }
    state
        .database
        .with_connection(|db| options(db, &id.to_string(), search.trim(), offset))
        .map_err(|_| STALE.into())
}

type Pages = BTreeMap<u32, String>;

fn pages(db: &Connection, file: &Filing) -> rusqlite::Result<Pages> {
    let mut stmt = db.prepare(
        "SELECT page,text FROM chunks WHERE document_id=?1
        AND page BETWEEN 1 AND ?2 AND (extraction_method<>'ocr' OR ocr_confidence>=0.8)
        ORDER BY page,ordinal",
    )?;
    let mut rows = stmt.query(params![file.id, file.pages])?;
    let mut result = Pages::new();
    let mut budget = 12_usize * 1024 * 1024;
    while let Some(row) = rows.next()? {
        let text = row
            .get_ref(1)?
            .as_str()
            .map_err(|_| rusqlite::Error::InvalidQuery)?;
        if text.trim().is_empty() {
            continue;
        }
        budget = budget
            .checked_sub(text.len() + 1)
            .ok_or(rusqlite::Error::InvalidQuery)?;
        let page = result.entry(row.get(0)?).or_default();
        if !page.is_empty() {
            page.push('\n');
        }
        page.push_str(text);
    }
    Ok(result)
}

fn compare(old: &Filing, left: &Pages, new: &Filing, right: &Pages) -> Value {
    let mut changes = Vec::new();
    let mut unread = Vec::new();
    for page in 1..=old.pages.max(new.pages) {
        let before = left.get(&page);
        let after = right.get(&page);
        // A missing extraction on an existing page is not a deletion.
        if (page <= old.pages && before.is_none()) || (page <= new.pages && after.is_none()) {
            unread.push(page);
            continue;
        }
        if before == after {
            continue;
        }
        let a = before.map_or("", String::as_str);
        let b = after.map_or("", String::as_str);
        let removed = changed_text(a, b);
        let added = changed_text(b, a);
        if !removed.is_empty() || !added.is_empty() {
            changes.push(json!({"page":page, "before":removed, "after":added}));
        }
    }
    json!({"earlier":old,"current":new,"changes":changes,"unread":unread})
}

#[tauri::command]
pub async fn pilot_compare_filings(
    window: WebviewWindow,
    state: State<'_, AppState>,
    id: Uuid,
    earlier_id: String,
    earlier_hash: String,
    current_hash: String,
) -> Result<Value, String> {
    session_panel(&window, &state)?;
    ready(&state)?;
    let session = id.to_string();
    let db = state.database.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (old,left,new,right) = db.with_connection(|db|{
            let new = current(db,&session)?;
            if new.hash != current_hash {return Err(rusqlite::Error::QueryReturnedNoRows);}
            let old = earlier(db,&new,&earlier_id,&earlier_hash)?;
            let left = pages(db,&old)?;
            let right = pages(db,&new)?;
            Ok((old,left,new,right))
        }).map_err(|_| STALE.to_string())?;
        let mut result = compare(&old,&left,&new,&right);
        let changed = result["changes"].as_array().map_or(0,Vec::len);
        let unread = result["unread"].as_array().map_or(0,Vec::len);
        let summary = format!("Compared indexed text by page. Changed pages {changed} · Unreadable pairs {unread}");
        let fingerprint = digest(result.to_string().as_bytes());
        db.with_connection(|db| {
            let tx = db.transaction()?;
            let saved = current(&tx,&session)?;
            if !super::enabled(&tx)? || saved.hash!=new.hash || saved.id!=new.id {
                return Err(rusqlite::Error::QueryReturnedNoRows);
            }
            earlier(&tx,&saved,&earlier_id,&earlier_hash)?;
            tx.execute("UPDATE pilot_sessions SET result=json_set(result,'$.earlierId',?2,'$.earlierHash',?3)
                        WHERE id=?1 AND phase='done'", params![session,earlier_id,earlier_hash])?;
            tx.execute("INSERT INTO pilot_steps(session_id,action,target,observation_hash,result)
                VALUES (?1,'compare filings',?2,?3,?4)",
                params![session,format!("{} · SHA-256 {}",old.title,old.hash),fingerprint,summary])?;
            tx.commit()
        }).map_err(|_| STALE.to_string())?;
        result["summary"] = json!(summary);
        Ok::<_,String>(result)
    }).await.map_err(err)?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::database::Database;

    fn fixture(db: &Connection) -> rusqlite::Result<()> {
        db.execute_batch(
            "INSERT INTO documents(id,source,relative_path,content_hash,page_count) VALUES
             ('old','local','old.pdf','sha256:abc',2),
             ('new','local','new.pdf','def',2),
             ('other','local','other.pdf','ghi',3),
             ('sheet','local','sheet.xlsx','jkl',1);
             INSERT INTO library_files(document_id,title,origin,collection,hidden) VALUES
             ('old','Example 2025.pdf','Upload','upload',0),
             ('new','Example 2026.pdf','Pilot','upload',0),
             ('other','Hidden.pdf','Upload','upload',1);
             INSERT INTO chunks(document_id,ordinal,page,text,content_hash,extraction_method,ocr_confidence) VALUES
             ('old',0,1,'Results. Margin was 31.4%.','a','text',NULL),
             ('new',0,1,'Results. Margin was 31.9%.','b','text',NULL),
             ('old',1,2,'Estimated amount','c','ocr',0.2),
             ('new',1,2,'New amount','d','text',NULL);"
        )?;
        db.execute(
            "INSERT INTO pilot_sessions(id,goal,url,phase,plan,result)
             VALUES('job','Compare reports','https://example.org/new.pdf','done',?1,?2)",
            params![
                json!([planner::COMPARE]).to_string(),
                json!({"documentId":"new"}).to_string()
            ],
        )?;
        db.execute_batch(
            "INSERT INTO pilot_documents VALUES('new','job','https://example.org/new.pdf','def');
             INSERT INTO pilot_approvals(id,session_id,action,url,decision,consumed)
             VALUES('yes','job','download','https://example.org/new.pdf','once',1);",
        )
    }

    #[test]
    fn only_reviewed_visible_and_distinct_files_can_be_compared() {
        Database::open_in_memory()
            .unwrap()
            .with_connection(|db| {
                fixture(db)?;
                let page = options(db, "job", "2025", 0)?;
                assert_eq!(page["choices"][0]["id"], "old");
                assert_eq!(
                    options(db, "job", "", 0)?["choices"]
                        .as_array()
                        .unwrap()
                        .len(),
                    1
                );
                let new = current(db, "job")?;
                assert!(earlier(db, &new, "old", "wrong").is_err());
                assert!(earlier(db, &new, "new", "def").is_err());
                assert!(earlier(db, &new, "other", "ghi").is_err());
                assert!(earlier(db, &new, "sheet", "jkl").is_err());
                db.execute("UPDATE pilot_approvals SET consumed=0", [])?;
                assert!(current(db, "job").is_err());
                db.execute("UPDATE pilot_approvals SET consumed=1", [])?;
                db.execute("UPDATE documents SET stale=1 WHERE id='new'", [])?;
                assert!(current(db, "job").is_err());
                assert!(recent(db)?.is_empty());
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn changed_page_retains_exact_figures_and_low_confidence_text_is_a_gap() {
        Database::open_in_memory()
            .unwrap()
            .with_connection(|db| {
                fixture(db)?;
                let new = current(db, "job")?;
                let old = earlier(db, &new, "old", "abc")?;
                let result = compare(&old, &pages(db, &old)?, &new, &pages(db, &new)?);
                assert_eq!(result["unread"], json!([2]));
                assert_eq!(
                    result["changes"],
                    json!([{
                        "page":1,"before":"Margin was 31.4%.","after":"Margin was 31.9%."
                    }])
                );
                Ok(())
            })
            .unwrap();
    }
}
