use super::draft::Draft;
use crate::checks::{consistency::period_end, covenant::compare};
use rusqlite::{Connection, params};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Series {
    model: String,
    unit: Option<String>,
    scale: Option<i32>,
    currency: String,
    basis: String,
}

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Rule {
    series: Option<Series>,
    operator: String,
    threshold: String,
}

impl Rule {
    pub(super) fn terms(&self) -> Result<(&Series, Decimal), String> {
        let series = self
            .series
            .as_ref()
            .ok_or("Choose a reported figure for this test.")?;
        if !matches!(self.operator.as_str(), "<" | "<=" | "=" | ">=" | ">") {
            return Err("Choose how the reported figure should compare to your limit.".into());
        }
        let threshold = Decimal::from_str_exact(self.threshold.trim())
            .map_err(|_| "Enter a decimal limit in the selected units.")?;
        Ok((series, threshold))
    }
}

pub(super) fn options(db: &Connection) -> rusqlite::Result<Vec<Value>> {
    let mut q = db.prepare(
        "SELECT DISTINCT o.model,o.unit,o.scale,o.currency,o.basis,coalesce(m.label,o.model)
         FROM company_observations o
         JOIN documents d ON d.id=o.document AND d.stale=0
         LEFT JOIN standard_models m ON m.id=o.model
         ORDER BY 6,1,2,3,4,5",
    )?;
    let rows = q.query_map([], |row| {
        let series = Series {
            model: row.get(0)?,
            unit: row.get(1)?,
            scale: row.get(2)?,
            currency: row.get(3)?,
            basis: row.get(4)?,
        };
        Ok(json!({"series":series,"label":row.get::<_,String>(5)?}))
    })?;
    rows.collect()
}

struct Observation {
    period: String,
    value: String,
    same_units: bool,
    document: String,
    source: String,
    page: i64,
    record: String,
    stale: bool,
}

fn as_of(period: &str) -> Option<chrono::NaiveDate> {
    period_end(period).or_else(|| {
        if period.len() != 4 {
            return None;
        }
        chrono::NaiveDate::from_ymd_opt(period.parse().ok()?, 12, 31)
    })
}

fn select<'a>(
    rows: &'a [Observation],
    period: Option<&str>,
) -> Result<&'a Observation, &'static str> {
    if rows.is_empty() {
        return Err("No resolved figure in this period.");
    }
    let mut candidates = rows.iter().collect::<Vec<_>>();
    if period.is_none() {
        let latest = rows
            .iter()
            .map(|r| as_of(&r.period))
            .collect::<Option<Vec<_>>>()
            .and_then(|dates| dates.into_iter().max())
            .ok_or("The latest period is ambiguous. Choose a period to rehearse.")?;
        candidates.retain(|r| as_of(&r.period) == Some(latest));
    }
    candidates.retain(|r| r.same_units);
    match candidates.as_slice() {
        [] => Err("No figure with the selected unit, scale, currency and basis in this period."),
        [row] if row.stale => Err("The source has changed. Refresh the indexed figure."),
        [row] => Ok(*row),
        _ => Err("Several figures share this period end. Review the source records."),
    }
}

pub(super) fn output(
    db: &Connection,
    draft: &Draft,
    rule: &Rule,
    period: Option<&str>,
) -> rusqlite::Result<Value> {
    let (series, threshold) = rule.terms().map_err(super::sql_error)?;
    let mut entities = db.prepare(
        "SELECT id,canonical_name FROM entities
         WHERE (?1 IS NULL AND in_portfolio=1) OR id=?1 ORDER BY canonical_name,id",
    )?;
    let companies = entities
        .query_map([draft.entity_id.as_deref()], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut observations = db.prepare(
        "SELECT o.period,o.value,
            (o.unit IS ?4 AND o.scale IS ?5 AND o.currency=?6 AND o.basis=?7),
            o.document,coalesce(d.relative_path,o.document),o.page,o.record,d.stale
         FROM company_observations o JOIN documents d ON d.id=o.document
         WHERE o.company=?1 AND o.model=?2 AND (?3 IS NULL OR o.period=?3)
         ORDER BY o.period,o.id",
    )?;
    // Disputes are intentionally absent from company_observations. Account
    // for them separately before choosing a prior resolved value as "latest".
    let mut disputes = db.prepare(
        "SELECT period FROM resolved_facts
         WHERE entity_id=?1 AND model_id=?2 AND currency=?3 AND basis=?4 AND method='unresolved'
         UNION SELECT period FROM disagreements
         WHERE entity_id=?1 AND model_id=?2 AND currency=?3 AND basis=?4 AND status='open'",
    )?;
    let mut gaps = vec![];
    let mut checks = vec![];
    if companies.is_empty() {
        gaps.push(json!({"company":"Scope","question":"Select a company or add one to the watchlist.","nearest":[]}));
    }
    for (id, name) in companies {
        let rows = observations
            .query_map(
                params![
                    id,
                    series.model,
                    period,
                    series.unit,
                    series.scale,
                    series.currency,
                    series.basis
                ],
                |r| {
                    Ok(Observation {
                        period: r.get(0)?,
                        value: r.get(1)?,
                        same_units: r.get(2)?,
                        document: r.get(3)?,
                        source: r.get(4)?,
                        page: r.get(5)?,
                        record: r.get(6)?,
                        stale: r.get(7)?,
                    })
                },
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let row = match select(&rows, period) {
            Ok(row) => row,
            Err(reason) => {
                gaps.push(json!({"company":name,"question":reason,"nearest":[]}));
                continue;
            }
        };
        let mut conflicts = disputes.query_map(
            params![id, series.model, series.currency, series.basis],
            |r| r.get::<_, String>(0),
        )?;
        let mut unresolved = false;
        for conflict in &mut conflicts {
            let disputed = conflict?;
            if period.map_or_else(
                || {
                    as_of(&disputed)
                        .zip(as_of(&row.period))
                        .is_none_or(|(open, selected)| open >= selected)
                },
                |p| p == disputed,
            ) {
                unresolved = true;
                break;
            }
        }
        if unresolved {
            gaps.push(json!({"company":name,"question":"Resolve the disputed figure before testing this limit.","nearest":[]}));
            continue;
        }
        let Some((within, headroom, _)) = Decimal::from_str_exact(&row.value)
            .ok()
            .and_then(|v| compare(v, &rule.operator, threshold))
        else {
            gaps.push(json!({"company":name,"question":"Cannot compare these values as exact decimals.","nearest":[]}));
            continue;
        };
        checks.push(json!({"company":name,"period":row.period,"value":row.value,"within":within,
            "headroom":headroom.normalize().to_string(),"document":row.document,"page":row.page,
            "source":row.source.rsplit(['/', '\\']).next().unwrap_or(&row.document),"record":row.record}));
    }
    let uncertain = !gaps.is_empty() || checks.iter().any(|row| row["within"] == false);
    Ok(
        json!({"title":draft.title,"period":period,"questions":draft.questions,"answers":[],
        "differences":[],"gaps":gaps,"notify":false,"uncertain":uncertain,"steps":[],
        "covenant":rule,"checks":checks}),
    )
}
