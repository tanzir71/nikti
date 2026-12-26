//! Company statements, the source of each displayed value, and document changes.
use crate::AppState;
use rusqlite::{Connection, params};
use rust_decimal::Decimal;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use tauri::State;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Figure {
    id: String,
    company: String,
    name: String,
    model: String,
    label: String,
    period: String,
    value: String,
    unit: Option<String>,
    scale: Option<i32>,
    source: String,
    document: String,
    page: i64,
    restated: bool,
    basis: String,
    currency: String,
    record: String,
    inputs: Vec<String>,
}

#[derive(Serialize)]
struct Document {
    id: String,
    name: String,
    at: Option<i64>,
    period: Option<String>,
    pages: Option<i64>,
    filing: bool,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Change {
    section: String,
    kind: &'static str,
    before: Option<String>,
    after: Option<String>,
    before_pages: Vec<u32>,
    after_pages: Vec<u32>,
}

#[derive(Serialize)]
struct LinkedCall {
    id: String,
    title: String,
    kind: String,
    status: String,
    at: i64,
    transcript: bool,
}

#[derive(Serialize)]
pub struct Profile {
    id: String,
    name: String,
    ticker: Option<String>,
    exchange: Option<String>,
    figures: Vec<Figure>,
    documents: Vec<Document>,
    calls: Vec<LinkedCall>,
    annual: BTreeMap<String, String>,
    changes: Vec<Change>,
    #[serde(rename = "skippedPages")]
    skipped_pages: Vec<u32>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Explanation {
    figure: Figure,
    inputs: Vec<Figure>,
    formula: &'static str,
    comparisons: Vec<String>,
    claims: usize,
    reports: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    statement: Option<String>,
}

fn figures(db: &Connection, company: Option<&str>) -> rusqlite::Result<Vec<Figure>> {
    let mut statement = db.prepare(
        "SELECT o.id,o.company,e.canonical_name,o.model,coalesce(m.label,o.model),o.period,o.value,
        o.unit,o.scale,o.document,o.page,o.restated,o.basis,o.currency,o.record,d.relative_path
        FROM company_observations o JOIN entities e ON o.company=e.id
        JOIN documents d ON o.document=d.id LEFT JOIN standard_models m ON m.id=o.model
        WHERE d.stale=0 AND ((?1 IS NULL AND e.in_portfolio=1) OR e.id=?1)
        ORDER BY o.company,o.period DESC,o.model,o.restated DESC,o.id",
    )?;
    let mut items = statement
        .query_map([company], |r| {
            let document: String = r.get(9)?;
            let path: Option<String> = r.get(15)?;
            Ok(Figure {
                id: r.get(0)?,
                company: r.get(1)?,
                name: r.get(2)?,
                model: r.get(3)?,
                label: r.get(4)?,
                period: r.get(5)?,
                value: r.get(6)?,
                unit: r.get(7)?,
                scale: r.get(8)?,
                page: r.get(10)?,
                restated: r.get(11)?,
                basis: r.get(12)?,
                currency: r.get(13)?,
                record: r.get(14)?,
                source: path
                    .as_deref()
                    .and_then(|p| p.rsplit(['/', '\\']).next())
                    .unwrap_or(&document)
                    .to_owned(),
                document,
                inputs: vec![],
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut derived = Vec::new();
    for gross in items
        .iter()
        .filter(|i| i.model == "income_statement.gross_profit")
    {
        let mut candidates = items.iter().filter(|i| {
            i.model == "income_statement.revenue"
                && i.company == gross.company
                && i.period == gross.period
                && i.unit == gross.unit
                && i.scale == gross.scale
                && i.basis == gross.basis
                && i.currency == gross.currency
                && i.document == gross.document
        });
        let Some(revenue) = candidates.next() else {
            continue;
        };
        if candidates.next().is_some() {
            continue;
        }
        let (Ok(g), Ok(r)) = (
            gross.value.parse::<Decimal>(),
            revenue.value.parse::<Decimal>(),
        ) else {
            continue;
        };
        let Some(margin) = g
            .checked_div(r)
            .and_then(|v| v.checked_mul(Decimal::from(100)))
        else {
            continue;
        };
        derived.push(Figure {
            id: format!("margin/{}", gross.id),
            model: "computed.gross_margin".into(),
            label: "Gross margin".into(),
            unit: Some("%".into()),
            scale: Some(0),
            value: margin.round_dp(2).normalize().to_string(),
            inputs: vec![gross.id.clone(), revenue.id.clone()],
            ..gross.clone()
        });
    }
    items.extend(derived);
    Ok(items)
}

// Show a year-over-year change only for the exact prior fiscal period
// and the same reporting basis. Do not compare adjacent rows as years.
fn annual_changes(figures: &[Figure], company: &str) -> BTreeMap<String, String> {
    static YEAR: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"(?:19|20)[0-9]{2}").expect("year pattern"));
    let mut by_period = BTreeMap::new();
    for f in figures.iter().filter(|f| f.company == company) {
        let key = (
            &f.model,
            &f.basis,
            &f.unit,
            f.scale,
            &f.currency,
            f.period.as_str(),
        );
        by_period
            .entry(key)
            .and_modify(|previous| *previous = None)
            .or_insert(Some(f));
    }
    let mut changes = BTreeMap::new();
    for f in by_period.values().flatten() {
        let Some(year) = YEAR.find(&f.period) else {
            continue;
        };
        if YEAR.find_iter(&f.period).count() != 1 {
            continue;
        }
        let Ok(n) = year.as_str().parse::<u16>() else {
            continue;
        };
        let mut period = f.period.clone();
        period.replace_range(year.range(), &(n - 1).to_string());
        let Some(Some(previous)) = by_period.get(&(
            &f.model,
            &f.basis,
            &f.unit,
            f.scale,
            &f.currency,
            period.as_str(),
        )) else {
            continue;
        };
        let (Ok(value), Ok(prior)) = (
            Decimal::from_str_exact(&f.value),
            Decimal::from_str_exact(&previous.value),
        ) else {
            continue;
        };
        let Some(delta) = value.checked_sub(prior) else {
            continue;
        };
        let (amount, suffix) = match f.unit.as_deref() {
            Some("%") if f.scale.unwrap_or(0) == 0 => {
                (delta.checked_mul(Decimal::from(100)), " bp")
            }
            Some("x" | "×") => (Some(delta), "x"),
            _ if prior > Decimal::ZERO => (
                delta
                    .checked_div(prior)
                    .and_then(|x| x.checked_mul(Decimal::from(100))),
                "%",
            ),
            _ => continue,
        };
        if let Some(amount) = amount {
            let rounded = amount.round_dp(2).normalize();
            let sign = if rounded > Decimal::ZERO { "+" } else { "" };
            changes.insert(f.id.clone(), format!("{sign}{rounded}{suffix} on a year"));
        }
    }
    changes
}

struct FilingText {
    chunks: Vec<(String, u32, String)>,
    unread: BTreeSet<u32>,
}

fn filing_text(db: &Connection, file: &Document) -> rusqlite::Result<FilingText> {
    let mut q = db.prepare(
        "SELECT coalesce(section,''),page,text FROM chunks
         WHERE document_id=?1 AND page BETWEEN 1 AND ?2
           AND (extraction_method<>'ocr' OR ocr_confidence>=0.8)
         ORDER BY page,ordinal",
    )?;
    let pages = file.pages.unwrap_or_default().clamp(0, 10_000) as u32;
    let mut unread = (1..=pages).collect::<BTreeSet<_>>();
    let mut chunks = Vec::new();
    let mut rows = q.query(params![file.id, pages])?;
    while let Some(row) = rows.next()? {
        let section: String = row.get(0)?;
        let page = row.get(1)?;
        let text: String = row.get(2)?;
        if text.trim().is_empty() {
            continue;
        }
        unread.remove(&page);
        let key = match section.trim() {
            "" | "PDF page text" | "OCR page text" | "Sample report page" => format!("Page {page}"),
            name => name.to_owned(),
        };
        chunks.push((key, page, text));
    }
    Ok(FilingText { chunks, unread })
}

#[derive(Default)]
struct Sections {
    text: BTreeMap<String, String>,
    pages: BTreeMap<String, Vec<u32>>,
}

fn sections(file: FilingText, skip: &BTreeSet<u32>) -> Sections {
    let mut result = Sections::default();
    for (name, page, text) in file.chunks {
        if skip.contains(&page) {
            continue;
        }
        let pages = result.pages.entry(name.clone()).or_default();
        if pages.last() != Some(&page) {
            pages.push(page);
        }
        let target = result.text.entry(name).or_default();
        if !target.is_empty() {
            target.push('\n');
        }
        target.push_str(text.trim());
    }
    result
}

fn filing_changes(
    db: &Connection,
    documents: &[Document],
) -> rusqlite::Result<(Vec<Change>, Vec<u32>)> {
    let mut filings = documents.iter().filter(|d| d.filing);
    let (Some(new), Some(old)) = (filings.next(), filings.next()) else {
        return Ok((vec![], vec![]));
    };
    let left = filing_text(db, old)?;
    let right = filing_text(db, new)?;
    // A scan without reliable text on one side is a gap, not a removal.
    let skip: BTreeSet<_> = left.unread.union(&right.unread).copied().collect();
    if left.chunks.is_empty() || right.chunks.is_empty() {
        return Ok((vec![], skip.into_iter().collect()));
    }
    let mut left = sections(left, &skip);
    let mut right = sections(right, &skip);
    let mut changes = differences(&left.text, &right.text);
    for change in &mut changes {
        change.before_pages = left.pages.remove(&change.section).unwrap_or_default();
        change.after_pages = right.pages.remove(&change.section).unwrap_or_default();
    }
    changes.sort_by_key(|change| {
        change
            .after_pages
            .first()
            .or_else(|| change.before_pages.first())
            .copied()
    });
    Ok((changes, skip.into_iter().collect()))
}

// A decimal point inside a figure must not turn the unchanged prefix into
// a separate sentence. Keep each changed amount with its original wording.
fn sentences(text: &str) -> impl Iterator<Item = &str> {
    let mut start = 0;
    text.char_indices().filter_map(move |(at, c)| {
        let end = at + c.len_utf8();
        let boundary = matches!(c, '!' | '?' | '؟' | '\n')
            || (c == '.' && text[end..].starts_with(char::is_whitespace));
        if boundary || end == text.len() {
            let line = text[start..end].trim();
            start = end;
            return (!line.is_empty()).then_some(line);
        }
        None
    })
}

pub(crate) fn changed_text(block: &str, other: &str) -> String {
    let mut existing = BTreeMap::<&str, usize>::new();
    for line in sentences(other) {
        *existing.entry(line).or_default() += 1;
    }
    sentences(block)
        .filter(|line| {
            if let Some(count) = existing.get_mut(*line)
                && *count > 0
            {
                *count -= 1;
                return false;
            }
            true
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn differences(left: &BTreeMap<String, String>, right: &BTreeMap<String, String>) -> Vec<Change> {
    let mut changes = vec![];
    for key in left.keys().chain(right.keys()).collect::<BTreeSet<_>>() {
        let (before, after) = (left.get(key), right.get(key));
        if before == after {
            continue;
        }
        let kind = match (before, after) {
            (None, _) => "Added",
            (_, None) => "Removed",
            _ => "Reworded",
        };
        let old = before.map(|v| changed_text(v, after.map_or("", String::as_str)));
        let new = after.map(|v| changed_text(v, before.map_or("", String::as_str)));
        if old.as_deref().unwrap_or("").is_empty() && new.as_deref().unwrap_or("").is_empty() {
            continue;
        }
        changes.push(Change {
            section: key.clone(),
            kind,
            before: old,
            after: new,
            before_pages: Vec::new(),
            after_pages: Vec::new(),
        });
    }
    changes
}

#[tauri::command]
pub fn company_profile(state: State<'_, AppState>, id: String) -> Result<Profile, String> {
    state.database.with_connection(|db| {
        let (name,ticker,exchange)=db.query_row("SELECT canonical_name,coalesce(json_extract(external_ids,'$.ticker'),
            json_extract(external_ids,'$.symbol'),json_extract(external_ids,'$.tadawul_symbol')),
            CASE WHEN json_type(external_ids,'$.exchange')='text' THEN json_extract(external_ids,'$.exchange') END
            FROM entities WHERE id=?1",
            [&id],|r| Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
        let mut q=db.prepare(
            "SELECT d.id,coalesce(l.title,d.relative_path),coalesce(d.indexed_at,d.fetched_at),coalesce(m.period,
             (SELECT max(period) FROM facts f WHERE f.source_document_id=d.id)),d.page_count,
             coalesce(d.page_count BETWEEN 1 AND 10000 AND d.id NOT LIKE 'call/%'
                AND coalesce(l.collection,'')<>'transcript'
                AND (l.collection='filing' OR lower(d.relative_path) LIKE '%.pdf'),0)
             FROM documents d LEFT JOIN library_meta m ON d.id=m.document_id
             LEFT JOIN library_files l ON l.document_id=d.id WHERE d.stale=0 AND coalesce(l.hidden,0)=0 AND
             (d.company_id=?1 OR m.issuer=?1 OR m.issuer=?2 OR EXISTS(SELECT 1 FROM fact_claims f
              WHERE f.entity_id=?1 AND f.source_document_id=d.id AND f.active=1))
             ORDER BY 4 DESC,3 DESC,d.id DESC")?;
        let mut documents=q.query_map(params![id,name],|r|{
            let id:String=r.get(0)?;
            let path:Option<String>=r.get(1)?;
            Ok(Document{name:path.as_deref().and_then(|p|p.rsplit(['/', '\\']).next()).unwrap_or(&id).into(),
                id,at:r.get(2)?,period:r.get(3)?,pages:r.get(4)?,filing:r.get(5)?})
        })?.collect::<rusqlite::Result<Vec<_>>>()?;
        documents.sort_by_key(|doc| std::cmp::Reverse((
            doc.period.as_deref().and_then(crate::contracts::canonical_period_ordinal), doc.at
        )));
        let (changes, skipped_pages) = filing_changes(db, &documents)?;
        let mut all=figures(db,None)?;
        if !all.iter().any(|f|f.company==id){all.extend(figures(db,Some(&id))?);}
        let mut q=db.prepare(
            "SELECT c.id,c.title,c.kind,c.status,coalesce(c.ended_at,c.started_at,c.scheduled_at,c.created_at),
               EXISTS(SELECT 1 FROM documents d LEFT JOIN library_files l ON l.document_id=d.id
                      WHERE d.id='call/'||c.id AND d.stale=0 AND coalesce(l.hidden,0)=0)
             FROM calls c WHERE c.company=?1 ORDER BY 5 DESC,c.id"
        )?;
        let calls = q.query_map([&id], |r| Ok(LinkedCall{
            id:r.get(0)?,title:r.get(1)?,kind:r.get(2)?,status:r.get(3)?,at:r.get(4)?,transcript:r.get(5)?
        }))?.collect::<rusqlite::Result<Vec<_>>>()?;
        let annual = annual_changes(&all,&id);
        Ok(Profile{id:id.clone(),name,ticker,exchange,figures:all,documents,changes,skipped_pages,calls,annual})
    }).map_err(|e|e.to_string())
}

// Record names can recur in a restatement or a different document. Resolve
// a frozen thread citation against its own source and observation time only.
fn cited_record(db: &Connection, cite: &crate::contracts::Citation) -> rusqlite::Result<String> {
    let mut q = db.prepare(
        "SELECT f.id FROM fact_claims f JOIN documents d ON d.id=f.source_document_id
            WHERE f.backend_record_id=?1 AND d.id=?2 AND f.source_page=?3
              AND f.record_as_of=?4 AND f.active=1 AND d.stale=0
         UNION ALL
         SELECT 'source/' || f.id FROM facts f JOIN documents d ON d.id=f.source_document_id
            WHERE f.backend_record_id=?1 AND d.id=?2 AND f.source_page=?3
              AND f.fetched_at=?4 AND d.stale=0 LIMIT 2",
    )?;
    let mut rows = q.query(params![
        cite.backend_record_id,
        cite.document_id,
        cite.page,
        cite.record_as_of.timestamp()
    ])?;
    let id = rows
        .next()?
        .ok_or(rusqlite::Error::QueryReturnedNoRows)?
        .get(0)?;
    if rows.next()?.is_some() {
        return Err(rusqlite::Error::QueryReturnedNoRows);
    }
    Ok(id)
}

fn usage(db: &Connection, figure: &Figure) -> rusqlite::Result<(usize, Vec<String>)> {
    let claims=db.query_row("SELECT count(*) FROM ledger_inputs WHERE entity_id=?1 AND model_id=?2 AND period=?3 AND document_id<>?4",
            params![figure.company,figure.model,figure.period,figure.document],|r|r.get(0))?;
    let mut q=db.prepare("SELECT DISTINCT title FROM artifacts a WHERE archived_at IS NULL AND EXISTS(
            SELECT 1 FROM json_tree(CASE WHEN json_valid(a.dataset) THEN a.dataset ELSE '{}' END) item
            WHERE item.type='object'
              AND coalesce(json_extract(CASE WHEN item.type='object' THEN item.value END,'$.backendRecordId'),json_extract(CASE WHEN item.type='object' THEN item.value END,'$.backend_record_id'))=?1
              AND coalesce(json_extract(CASE WHEN item.type='object' THEN item.value END,'$.documentId'),json_extract(CASE WHEN item.type='object' THEN item.value END,'$.document_id'))=?2)")?;
    let reports = q
        .query_map(params![figure.record, figure.document], |r| r.get(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok((claims, reports))
}

fn explain_statement(
    db: &Connection,
    id: String,
    expected: Option<&crate::contracts::Citation>,
) -> rusqlite::Result<Explanation> {
    // The ledger view requires a literal match in the indexed page. A saved
    // review must still point to that same passage after a re-index.
    let entry = crate::ledger::get(db, &id)?;
    let claim = crate::ledger::thread::assertion(db, &entry.statement)?;
    if expected.is_some_and(|cite| cite != &claim.citation) {
        return Err(rusqlite::Error::QueryReturnedNoRows);
    }
    let comparisons = entry.comparison_lines();
    let figure = Figure {
        id,
        company: claim.entity_id,
        name: entry.company,
        model: claim.model_id,
        label: entry.measure,
        period: claim.period,
        value: claim.value,
        unit: claim.unit,
        scale: claim.scale,
        source: entry
            .statement
            .source
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or("Statement")
            .into(),
        document: claim.citation.document_id,
        page: i64::from(claim.citation.page),
        restated: false,
        basis: String::new(),
        currency: String::new(),
        record: claim.citation.backend_record_id,
        inputs: vec![],
    };
    let (claims, reports) = usage(db, &figure)?;
    Ok(Explanation {
        figure,
        inputs: vec![],
        formula: "Quoted directly from the statement. No calculation.",
        comparisons,
        claims,
        reports,
        statement: Some(claim.source_span),
    })
}

fn explain(
    db: &Connection,
    fact_id: String,
    citation: Option<&crate::contracts::Citation>,
) -> rusqlite::Result<Explanation> {
    if fact_id.starts_with("assertion/") {
        return explain_statement(db, fact_id, citation);
    }
    let fact_id = if let Some(cite) = citation {
        if fact_id.strip_prefix("record/") != Some(cite.backend_record_id.as_str()) {
            return Err(rusqlite::Error::QueryReturnedNoRows);
        }
        cited_record(db, cite)?
    } else if fact_id.starts_with("record/") {
        return Err(rusqlite::Error::QueryReturnedNoRows);
    } else {
        fact_id
    };
    let mut all = figures(db, None)?;
    let mut index = all.iter().position(|f| f.id == fact_id);
    if index.is_none() {
        // A claim may be under review and excluded from the statement.
        let mut q=db.prepare(
                "SELECT f.entity_id,e.canonical_name,f.model_id,m.label,f.period,f.value,f.unit,f.scale,
                f.source_document_id,f.source_page,f.restatement_index,f.basis,f.currency,f.backend_record_id
                FROM fact_claims f JOIN entities e ON f.entity_id=e.id JOIN standard_models m ON m.id=f.model_id
                WHERE f.id=?1
                UNION ALL
                SELECT f.company_id,e.canonical_name,coalesce(a.model_id,f.metric),coalesce(m.label,f.metric),
                f.period,f.value,f.unit,f.scale,f.source_document_id,f.source_page,0,'consolidated',
                coalesce(f.unit,'UNSPECIFIED'),f.backend_record_id
                FROM facts f JOIN entities e ON e.id=f.company_id LEFT JOIN model_aliases a ON a.alias=f.metric
                LEFT JOIN standard_models m ON m.id=a.model_id WHERE 'source/'||f.id=?1")?;
        let raw = q.query_row([&fact_id], |r| {
            Ok(Figure {
                id: fact_id.clone(),
                company: r.get(0)?,
                name: r.get(1)?,
                model: r.get(2)?,
                label: r.get(3)?,
                period: r.get(4)?,
                value: r.get(5)?,
                unit: r.get(6)?,
                scale: r.get(7)?,
                document: r.get(8)?,
                source: r.get(8)?,
                page: r.get(9)?,
                restated: r.get::<_, u32>(10)? > 0,
                basis: r.get(11)?,
                currency: r.get(12)?,
                record: r.get(13)?,
                inputs: vec![],
            })
        })?;
        index = Some(all.len());
        all.push(raw);
    }
    let figure = all.swap_remove(index.ok_or(rusqlite::Error::QueryReturnedNoRows)?);
    if let Some(cite) = citation
        && (figure.record != cite.backend_record_id
            || figure.document != cite.document_id
            || figure.page != i64::from(cite.page))
    {
        return Err(rusqlite::Error::QueryReturnedNoRows);
    }
    let inputs = figure
        .inputs
        .iter()
        .filter_map(|key| all.iter().find(|f| f.id == *key).cloned())
        .collect();
    let formula = if figure.inputs.is_empty() {
        "As reported, no calculation"
    } else {
        "Gross profit ÷ revenue × 100, rounded to two decimal places"
    };
    let mut q = db.prepare(
        "SELECT source_id,value,unit,scale FROM fact_claims f
            WHERE entity_id=?1 AND model_id=?2 AND period=?3
            AND basis=?4 AND currency=?5 AND active=1 AND source_document_id<>?6
            AND EXISTS(SELECT 1 FROM documents d WHERE d.id=f.source_document_id AND d.stale=0)",
    )?;
    let comparisons = q
        .query_map(
            params![
                figure.company,
                figure.model,
                figure.period,
                figure.basis,
                figure.currency,
                figure.document
            ],
            |r| {
                let source: String = r.get(0)?;
                let value: String = r.get(1)?;
                let unit: Option<String> = r.get(2)?;
                let comparison = crate::checks::compare::exact_numeric(
                    &figure.value,
                    &value,
                    figure.unit.as_deref(),
                    unit.as_deref(),
                    figure.scale,
                    r.get(3)?,
                );
                Ok(format!("{} · {} · {:?}", source, value, comparison.verdict))
            },
        )?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let (claims, reports) = usage(db, &figure)?;
    Ok(Explanation {
        figure,
        inputs,
        formula,
        comparisons,
        claims,
        reports,
        statement: None,
    })
}

#[tauri::command]
pub fn explain_value(
    state: State<'_, AppState>,
    fact_id: String,
    citation: Option<crate::contracts::Citation>,
) -> Result<Explanation, String> {
    let scoped = citation.is_some();
    state.database.with_connection(|db| explain(db, fact_id, citation.as_ref()))
        .map_err(|err| {
        if scoped && matches!(&err, crate::index::database::DatabaseError::Sqlite(rusqlite::Error::QueryReturnedNoRows)) {
            "This citation no longer identifies one saved figure. Open the cited source to inspect the original.".to_owned()
        } else {
            err.to_string()
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn frozen_citations_resolve_only_one_current_observation() -> rusqlite::Result<()> {
        let db = Connection::open_in_memory()?;
        db.execute_batch(
            "CREATE TABLE documents (id TEXT, stale INTEGER);
             CREATE TABLE fact_claims (id TEXT, source_document_id TEXT, source_page INTEGER,
                 backend_record_id TEXT, record_as_of INTEGER, active INTEGER);
             CREATE TABLE facts (id TEXT, source_document_id TEXT, source_page INTEGER,
                 backend_record_id TEXT, fetched_at INTEGER);
             INSERT INTO documents VALUES ('a',0),('b',0);
             INSERT INTO fact_claims VALUES ('other','b',3,'revenue',25,1),
                 ('previous','a',3,'revenue',24,1),('other-page','a',2,'revenue',25,1),
                 ('retired','a',3,'revenue',25,0),('selected','a',3,'revenue',25,1);",
        )?;
        let citation = crate::contracts::Citation {
            document_id: "a".into(),
            backend_record_id: "revenue".into(),
            page: 3,
            record_as_of: chrono::DateTime::from_timestamp(25, 0).unwrap(),
            bbox: crate::contracts::BBox {
                x1: 0.,
                y1: 0.,
                x2: 1.,
                y2: 1.,
            },
        };
        assert_eq!(cited_record(&db, &citation)?, "selected");
        db.execute("INSERT INTO facts VALUES ('raw','a',3,'revenue',25)", [])?;
        assert!(matches!(
            cited_record(&db, &citation),
            Err(rusqlite::Error::QueryReturnedNoRows)
        ));
        db.execute("UPDATE fact_claims SET active=0 WHERE id='selected'", [])?;
        assert_eq!(cited_record(&db, &citation)?, "source/raw");
        db.execute("UPDATE documents SET stale=1 WHERE id='a'", [])?;
        assert!(matches!(
            cited_record(&db, &citation),
            Err(rusqlite::Error::QueryReturnedNoRows)
        ));
        Ok(())
    }

    #[test]
    fn statement_explanation_keeps_the_quote_and_distinguishes_wording() {
        let database = crate::index::database::Database::open_in_memory().unwrap();
        database
            .with_connection(|db| {
                crate::index::sample::seed(db)?;
                let id = "assertion/briefing-pricing";
                let entry = crate::ledger::get(db, id)?;
                let mut pointer = crate::ledger::thread::assertion(db, &entry.statement)?.citation;
                let detail = explain(db, id.into(), Some(&pointer))?;
                assert_eq!(detail.figure.value, "521000000");
                assert!(
                    detail
                        .statement
                        .unwrap()
                        .contains("entirely through pricing")
                );
                assert!(
                    detail
                        .comparisons
                        .iter()
                        .any(|line| line == "Claim against source · Pass")
                );
                assert!(
                    detail
                        .comparisons
                        .iter()
                        .any(|line| line == "Claim wording against cause · Mismatch")
                );
                pointer.page += 1;
                assert!(matches!(
                    explain(db, id.into(), Some(&pointer)),
                    Err(rusqlite::Error::QueryReturnedNoRows)
                ));
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn filing_changes_link_generic_page_labels_and_skip_missing_text() -> rusqlite::Result<()> {
        let db = Connection::open_in_memory()?;
        db.execute_batch(
            "CREATE TABLE chunks(document_id TEXT, ordinal INTEGER, section TEXT, page INTEGER,
                                 text TEXT, extraction_method TEXT, ocr_confidence REAL);
             INSERT INTO chunks VALUES
             ('a',1,'PDF page text',1,'Opening.','text',NULL),
             ('a',2,'PDF page text',2,'Margin was 31.4%.','text',NULL),
             ('a',3,'Note A',3,'Term is five years.','text',NULL),
             ('a',4,'OCR page text',4,'Illegible.','ocr',0.2),
             ('b',1,'Sample report page',1,'Opening.','text',NULL),
             ('b',2,'Sample report page',2,'Margin was 31.9%.','text',NULL),
             ('b',3,'Note A',3,'Term is six years.','text',NULL),
             ('b',4,'PDF page text',4,'A very different sentence.','text',NULL);",
        )?;
        let file = |id: &str, filing| Document {
            id: id.into(),
            name: id.into(),
            at: None,
            period: None,
            pages: Some(4),
            filing,
        };
        let (changes, skipped) = filing_changes(
            &db,
            &[file("call/abc", false), file("b", true), file("a", true)],
        )?;
        assert_eq!(skipped, vec![4]);
        assert_eq!(changes.len(), 2);
        assert_eq!(changes[0].section, "Page 2");
        assert_eq!(changes[0].before_pages, vec![2]);
        assert_eq!(changes[0].after.as_deref(), Some("Margin was 31.9%."));
        assert_eq!(changes[1].section, "Note A");
        assert_eq!(changes[1].after_pages, vec![3]);
        Ok(())
    }

    #[test]
    fn diff_keeps_decimal_figures_with_their_context() {
        let changes = differences(
            &BTreeMap::from([("Note".into(), "Same. Margin rose to 31.4%.".into())]),
            &BTreeMap::from([("Note".into(), "Same. Margin rose to 31.9%.".into())]),
        );
        assert_eq!(changes[0].before.as_deref(), Some("Margin rose to 31.4%."));
        assert_eq!(changes[0].after.as_deref(), Some("Margin rose to 31.9%."));
    }

    #[test]
    fn diff_omits_unchanged_sentences() {
        let changes = differences(
            &BTreeMap::from([
                ("Note".into(), "Same. Before.".into()),
                ("Old".into(), "A".into()),
            ]),
            &BTreeMap::from([
                ("Note".into(), "Same. After.".into()),
                ("New".into(), "B".into()),
            ]),
        );
        assert_eq!(changes.len(), 3);
        assert_eq!(changes[1].before.as_deref(), Some("Before."));
        assert_eq!(changes[1].after.as_deref(), Some("After."));
    }
}
