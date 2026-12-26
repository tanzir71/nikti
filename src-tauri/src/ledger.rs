//! Assess only independent, dimensionally comparable records. A review is
//! append-only and cannot select a value for the calculation engine.
pub mod thread;
use crate::{
    AppState,
    checks::{self, compare, registry, suite},
    contracts::Verdict,
    identity,
    models::store::json_error,
};
use rusqlite::{Connection, OptionalExtension, params};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::State;
use uuid::Uuid;

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Assessment {
    Supported,
    Disputed,
    Contradicted,
    Unverified,
}

fn assess(figure: Verdict, wording_conflict: bool, conflicting_filings: bool) -> Assessment {
    match figure {
        Verdict::Confirmed if wording_conflict || conflicting_filings => Assessment::Disputed,
        Verdict::Confirmed => Assessment::Supported,
        Verdict::Contradicted if !conflicting_filings => Assessment::Contradicted,
        _ => Assessment::Unverified,
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Record {
    id: String,
    document_id: String,
    page: i64,
    pub(crate) source: String,
    value: String,
    unit: Option<String>,
    scale: Option<i32>,
    basis: Option<String>,
    currency: Option<String>,
}

#[derive(Serialize)]
struct Decision {
    assessment: String,
    note: String,
    author: String,
    at: i64,
    current: bool,
}

#[derive(Serialize)]
struct ResultLine {
    title: String,
    verdict: String,
    reason: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    id: String,
    pub(crate) entity_id: String,
    pub(crate) company: String,
    ticker: Option<String>,
    pub(crate) model_id: String,
    pub(crate) period: String,
    pub(crate) title: String,
    pub(crate) measure: String,
    pub(crate) statement: Record,
    pub(crate) filing: Option<Record>,
    conflicting_filing: Option<Record>,
    pub(crate) verdict: Assessment,
    pub(crate) gap: Option<String>,
    cause: Option<String>,
    reading: Option<String>,
    tracked: bool,
    checks: Vec<ResultLine>,
    decisions: Vec<Decision>,
    disagreement: Option<String>,
    fingerprint: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ledger {
    items: Vec<Entry>,
    check_count: usize,
}

fn assessment_name(value: Assessment) -> &'static str {
    match value {
        Assessment::Supported => "supported",
        Assessment::Disputed => "disputed",
        Assessment::Contradicted => "contradicted",
        Assessment::Unverified => "unverified",
    }
}

fn record(r: &rusqlite::Row<'_>) -> rusqlite::Result<Record> {
    Ok(Record {
        id: r.get(0)?,
        document_id: r.get(1)?,
        page: r.get(2)?,
        source: r.get(3)?,
        value: r.get(4)?,
        unit: r.get(5)?,
        scale: r.get(6)?,
        basis: r.get(7)?,
        currency: r.get(8)?,
    })
}

fn comparison(a: &Record, b: &Record, tolerance: Decimal) -> compare::NumericComparison {
    if a.unit == b.unit && a.scale == b.scale {
        compare::numeric_within(&a.value, &b.value, tolerance)
    } else {
        compare::exact_numeric(
            &a.value,
            &b.value,
            a.unit.as_deref(),
            b.unit.as_deref(),
            a.scale,
            b.scale,
        )
    }
}

pub(crate) fn review_tolerance(db: &Connection, model: &str) -> rusqlite::Result<Decimal> {
    if !model.contains("eps") && !model.contains("earnings_per_share") {
        return Ok(Decimal::ZERO);
    }
    let eps: String = db.query_row(
        "SELECT value FROM review_thresholds WHERE key='eps_tolerance'",
        [],
        |r| r.get(0),
    )?;
    eps.parse::<Decimal>().map_err(json_error)
}

pub(crate) fn entries(
    db: &Connection,
    id: Option<&str>,
    entity: Option<&str>,
) -> rusqlite::Result<Vec<Entry>> {
    let mut entries = Vec::new();
    scan(db, id, entity, Some(&mut entries))?;
    Ok(entries)
}

/// Count the same pending comparisons as the Needs review filter. A decision
/// on an older evidence fingerprint must not hide new or changed evidence.
pub(crate) fn pending_reviews(db: &Connection) -> rusqlite::Result<usize> {
    scan(db, None, None, None)
}

fn scan(
    db: &Connection,
    id: Option<&str>,
    entity: Option<&str>,
    mut items: Option<&mut Vec<Entry>>,
) -> rusqlite::Result<usize> {
    let mut query=db.prepare(
        "SELECT i.id,i.document_id,i.page,i.source,i.value,i.unit,i.scale,i.basis,i.currency,
         i.entity_id,i.period,i.model_id,e.canonical_name,coalesce(json_extract(e.external_ids,'$.ticker'),
         json_extract(e.external_ids,'$.symbol'),json_extract(e.external_ids,'$.tadawul_symbol')),
         i.wording,i.cause,i.reading,i.forecast,m.label,i.created_at
         FROM ledger_inputs i JOIN entities e ON i.entity_id=e.id
         JOIN standard_models m ON i.model_id=m.id
         WHERE (?1 IS NULL OR i.id=?1) AND (?2 IS NULL OR i.entity_id=?2)
         ORDER BY i.created_at DESC,i.id")?;
    let mut filed=db.prepare(
        "SELECT f.id,f.source_document_id,f.source_page,f.source_id,f.value,f.unit,f.scale,f.basis,f.currency
         FROM fact_claims f JOIN documents d ON d.id=f.source_document_id
         WHERE f.entity_id=?1 AND f.model_id=?2 AND f.period=?3 AND f.active=1 AND d.stale=0
         AND f.authority='primary' AND f.provenance='sourced' AND f.source_document_id<>?4
         AND (?5 IS NULL OR f.basis=?5) AND (?6 IS NULL OR f.currency=?6)
         AND (?7 IS NULL OR (f.fetched_at>?7 AND
              CASE WHEN f.source_id='sec_edgar' THEN f.record_as_of>?7 ELSE 1 END))
         ORDER BY f.restatement_index DESC,f.record_as_of DESC,f.id")?;
    let mut decisions = db.prepare(
        "SELECT assessment,reason,decided_by,decided_at,input_fingerprint FROM resolution_decisions
         WHERE ledger_id=?1 ORDER BY decided_at DESC,rowid DESC",
    )?;
    let eps = review_tolerance(db, "eps")?;
    let mut rows = query.query(params![id, entity])?;
    let mut reviewed = db.prepare(
        "SELECT 1 FROM resolution_decisions WHERE ledger_id=?1 AND input_fingerprint=?2 AND action='review'",
    )?;
    let mut count = 0;
    while let Some(row) = rows.next()? {
        let statement = record(row)?;
        let entity_id: String = row.get(9)?;
        let period: String = row.get(10)?;
        let model_id: String = row.get(11)?;
        let wording: Option<String> = row.get(14)?;
        let cause: Option<String> = row.get(15)?;
        let forecast: bool = row.get(17)?;
        let label: String = row.get(18)?;
        let created: i64 = row.get(19)?;
        let title = wording.unwrap_or_else(|| {
            format!(
                "{} · {} · {} {}",
                label,
                period,
                statement.value,
                statement.unit.as_deref().unwrap_or("")
            )
        });
        let tolerance = if model_id.contains("eps") || model_id.contains("earnings_per_share") {
            eps
        } else {
            Decimal::ZERO
        };
        let mut matches = filed
            .query_map(
                params![
                    entity_id,
                    model_id,
                    period,
                    statement.document_id,
                    statement.basis,
                    statement.currency,
                    forecast.then_some(created)
                ],
                record,
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let ambiguous = matches.first().is_some_and(|f| {
            matches
                .iter()
                .any(|m| m.basis != f.basis || m.currency != f.currency)
        });
        if ambiguous {
            matches.clear();
        }
        // Preserve a witness to a conflict, even when several matching
        // records precede it. The fingerprint below still covers every input.
        let conflicting = matches.first().and_then(|f| {
            matches
                .iter()
                .skip(1)
                .position(|other| comparison(f, other, tolerance).verdict != Verdict::Confirmed)
        });
        let conflict = conflicting.is_some();
        let compared = matches
            .first()
            .map(|other| comparison(&statement, other, tolerance));
        let figure = compared.as_ref().map_or(Verdict::NotChecked, |c| c.verdict);
        let verdict = assess(figure, cause.is_some(), conflict);
        if items.is_none() && verdict == Assessment::Supported {
            continue;
        }
        let tracked = forecast && matches.is_empty();
        let gap = if ambiguous {
            Some("Multiple bases or currencies".into())
        } else if tracked {
            Some("Awaiting filing".into())
        } else if matches.is_empty() {
            Some("No independent filing".into())
        } else if conflict {
            Some("Filings differ".into())
        } else if figure == Verdict::Contradicted {
            compared.as_ref().and_then(|c| c.delta.clone())
        } else if cause.is_some() {
            Some("Wording".into())
        } else if figure != Verdict::Confirmed {
            Some("Not comparable".into())
        } else {
            None
        };
        let fingerprint = hex::encode(Sha256::digest(
            serde_json::to_vec(&(&statement, &matches, &title, &cause, verdict))
                .map_err(json_error)?,
        ));
        // The sidebar only needs the count. Skip full histories and check
        // explanations and keep at most one comparison in memory.
        let Some(items) = items.as_deref_mut() else {
            if !reviewed.exists(params![statement.id, fingerprint])? {
                count += 1;
            }
            continue;
        };
        let history = decisions
            .query_map([&statement.id], |r| {
                Ok(Decision {
                    assessment: r.get(0)?,
                    note: r.get(1)?,
                    author: r.get(2)?,
                    at: r.get(3)?,
                    current: r.get::<_, String>(4)? == fingerprint,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let disagreement=db.query_row(
            "SELECT id FROM disagreements WHERE entity_id=?1 AND model_id=?2 AND period=?3 AND status='open'
             AND (?4 IS NULL OR basis=?4) AND (?5 IS NULL OR currency=?5) ORDER BY first_seen_at DESC LIMIT 1",
            params![entity_id,model_id,period,statement.basis,statement.currency],|r| r.get(0)).optional()?;
        let mut checks = vec![ResultLine {
            title: "Claim against source".into(),
            verdict: match figure {
                Verdict::Confirmed => "Pass",
                Verdict::Contradicted => "Mismatch",
                _ => "Not checked",
            }
            .into(),
            reason: compared.and_then(|c| c.note),
        }];
        if conflict {
            checks.push(ResultLine {
                title: "Cross-source agreement".into(),
                verdict: "Mismatch".into(),
                reason: None,
            });
        }
        if cause.is_some() {
            checks.push(ResultLine {
                title: "Claim wording against cause".into(),
                verdict: "Mismatch".into(),
                reason: None,
            });
        }
        if id.is_some() {
            let mut saved=db.prepare(
                "SELECT c.check_id,c.verdict,c.not_checked_reason FROM check_results c JOIN check_runs r ON r.id=c.check_run_id
                 WHERE json_extract(c.subject,'$.entityId')=?1 AND json_extract(c.subject,'$.modelId')=?2
                 AND json_extract(c.subject,'$.period')=?3 AND r.status='completed'
                 AND coalesce(json_extract(c.subject,'$.documentId'),?4)=?4
                 AND (c.family<>'claim_vs_source' OR json_extract(c.subject,'$.label')=?5)
                 ORDER BY r.started_at DESC,c.ordinal")?;
            for item in saved.query_map(
                params![entity_id, model_id, period, statement.document_id, title],
                |r| {
                    let check: String = r.get(0)?;
                    let verdict: String = r.get(1)?;
                    Ok(ResultLine {
                        title: registry::get(&check)
                            .map(|c| c.title.to_owned())
                            .unwrap_or(check),
                        verdict: match verdict.as_str() {
                            "confirmed" => "Pass",
                            "contradicted" => "Mismatch",
                            _ => "Not checked",
                        }
                        .into(),
                        reason: r.get(2)?,
                    })
                },
            )? {
                let line = item?;
                if !checks.iter().any(|c| c.title == line.title) {
                    checks.push(line);
                }
            }
        }
        let mut filings = matches.into_iter();
        let filing = filings.next();
        let conflicting_filing = conflicting.and_then(|n| filings.nth(n));
        items.push(Entry {
            id: statement.id.clone(),
            entity_id,
            company: row.get(12)?,
            ticker: row.get(13)?,
            model_id,
            period,
            title,
            measure: label,
            statement,
            filing,
            conflicting_filing,
            verdict,
            gap,
            cause,
            reading: row.get(16)?,
            tracked,
            checks,
            decisions: history,
            disagreement,
            fingerprint,
        });
    }
    Ok(count)
}

impl Entry {
    // Keep explanations tied to the same filing selection, tolerances and
    // wording checks as the ledger, including a missing comparison.
    pub(crate) fn comparison_lines(&self) -> Vec<String> {
        let mut lines = self
            .checks
            .iter()
            .map(|check| {
                let mut line = format!("{} · {}", check.title, check.verdict);
                if let Some(reason) = &check.reason {
                    line.push_str(" · ");
                    line.push_str(reason);
                }
                line
            })
            .collect::<Vec<_>>();
        if let Some(gap) = &self.gap {
            lines.push(gap.clone());
        }
        lines
    }
}

pub(crate) fn get(db: &Connection, id: &str) -> rusqlite::Result<Entry> {
    entries(db, Some(id), None)?
        .pop()
        .ok_or(rusqlite::Error::QueryReturnedNoRows)
}

#[tauri::command]
pub fn claims_list(state: State<'_, AppState>, filter: Option<String>) -> Result<Ledger, String> {
    state
        .database
        .with_connection(|db| {
            Ok(Ledger {
                items: entries(db, None, filter.as_deref())?,
                check_count: registry::CHECKS.len(),
            })
        })
        .map_err(|err| err.to_string())
}

#[tauri::command]
pub fn claim_detail(state: State<'_, AppState>, id: String) -> Result<Entry, String> {
    state
        .database
        .with_connection(|db| get(db, &id))
        .map_err(|err| err.to_string())
}

#[tauri::command]
pub fn claim_decide(
    state: State<'_, AppState>,
    id: String,
    verdict: String,
    note: String,
    fingerprint: Option<String>,
) -> Result<Entry, String> {
    if ![
        "supported",
        "disputed",
        "contradicted",
        "unverified",
        "dismissed",
    ]
    .contains(&verdict.as_str())
        || note.trim().is_empty()
    {
        return Err("Choose a decision and enter a note.".into());
    }
    state.database.with_connection(|db| {
        let tx=db.transaction()?;
        let entry=get(&tx,&id)?;
        if fingerprint.is_some_and(|value|value!=entry.fingerprint) {
            return Err(rusqlite::Error::InvalidParameterName("Evidence changed. Open the claim again.".into()));
        }
        tx.execute("INSERT INTO resolution_decisions(id,disagreement_id,input_fingerprint,reason,decided_by,decided_at,action,ledger_id,assessment)
            VALUES(?1,?2,?3,?4,?5,unixepoch(),'review',?6,?7)",
            params![Uuid::new_v4().to_string(),entry.disagreement,entry.fingerprint,note.trim(),identity::USER_ID,id,verdict])?;
        let updated=get(&tx,&id)?;
        tx.commit()?;
        Ok(updated)
    }).map_err(|err|err.to_string())
}

#[tauri::command]
pub fn run_ledger_checks(state: State<'_, AppState>) -> Result<String, String> {
    let suite = suite::builtin(
        "quarterly_close",
        suite::Scope {
            portfolio: "Portfolio".into(),
            periods: 12,
        },
    )?;
    let run = checks::engine::execute(&state.database, &suite, chrono::Utc::now(), None)?;
    Ok(run.id)
}

/// Re-evaluate forecasts when linked records arrive and on a Desk reload.
/// A different evidence fingerprint is required to emit another notification.
pub(crate) fn refresh_tracking(db: &Connection) -> rusqlite::Result<()> {
    let mut pending = db.prepare("SELECT id FROM ledger_inputs WHERE forecast=1")?;
    let ids = pending
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<String>>>()?;
    for id in ids {
        let row = get(db, &id)?;
        let status = assessment_name(row.verdict);
        db.execute(
            "INSERT INTO claim_tracking(ledger_id,entity_id,model_id,period,last_input,status,checked_at,changed_at)
             VALUES (?1,?2,?3,?4,?5,?6,unixepoch(),CASE WHEN ?7 THEN NULL ELSE unixepoch() END)
             ON CONFLICT(ledger_id) DO UPDATE SET status=excluded.status,last_input=excluded.last_input,
             checked_at=excluded.checked_at,changed_at=excluded.changed_at
             WHERE claim_tracking.last_input IS NOT excluded.last_input",
            params![id,row.entity_id,row.model_id,row.period,row.fingerprint,status,row.tracked],
        )?;
    }
    Ok(())
}

#[tauri::command]
pub async fn export_claims(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    ids: Vec<String>,
) -> Result<bool, String> {
    use tauri_plugin_dialog::DialogExt;
    let selected: std::collections::BTreeSet<_> = ids.into_iter().collect();
    let mut rows = state
        .database
        .with_connection(|db| entries(db, None, None))
        .map_err(|e| e.to_string())?;
    rows.retain(|row| selected.contains(&row.id));
    if rows.is_empty() {
        return Err("No claims selected.".into());
    }
    let Some(file) = app
        .dialog()
        .file()
        .add_filter("JSON", &["json"])
        .set_file_name("claims.json")
        .blocking_save_file()
    else {
        return Ok(false);
    };
    let path = file.into_path().map_err(|e| e.to_string())?;
    if path.extension().and_then(|e| e.to_str()) != Some("json") {
        return Err("Choose a .json file.".into());
    }
    let data = serde_json::to_vec_pretty(&rows).map_err(|e| e.to_string())?;
    std::fs::write(path, data).map_err(|e| e.to_string())?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn verdict_depends_on_independent_evidence() {
        use Assessment::*;
        use Verdict::*;
        for (figure, wording, conflict, expected) in [
            (Confirmed, false, false, Supported),
            (Confirmed, true, false, Disputed),
            (Confirmed, false, true, Disputed),
            (Verdict::Contradicted, true, false, Assessment::Contradicted),
            (Verdict::Contradicted, false, true, Unverified),
            (NotChecked, true, false, Unverified),
            (Unsupported, false, false, Unverified),
        ] {
            assert_eq!(assess(figure, wording, conflict), expected);
        }
    }
}
