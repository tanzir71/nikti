use crate::{
    checks::claim::ClaimAssertion,
    contracts::{BBox, Citation, Verdict},
    models::store::json_error,
};
use crate::{checks::compare, models::exact_value::Value as Exact};
use regex::Regex;
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::sync::LazyLock;

static NUMBER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"(?i)(?:\b(USD|SAR|EUR|GBP)\s*|([$€£]))?([-+]?[0-9]+(?:,[0-9]+)*(?:\.[0-9]+)?)\s*(thousand\b|million\b|billion\b)?\s*(%|percent\b|USD\b|SAR\b|EUR\b|GBP\b)?"
).unwrap()
});
static PERIOD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:Q[1-4][ /-]*(?:FY)?20\d{2}|(?:FY)?20\d{2}(?:[ /-]*Q[1-4])?)\b").unwrap()
});

struct Figure {
    model: String,
    label: String,
    period: String,
    value: String,
    unit: String,
    scale: Option<i32>,
    forecast: bool,
}

// Formatting variants of the same named quarter only. A calendar year,
// fiscal year, six-month window and quarter are distinct reporting periods.
fn period_key(period: &str) -> String {
    let compact = period
        .trim()
        .to_ascii_uppercase()
        .replace([' ', '-', '/'], "");
    if compact.starts_with('Q') && matches!(compact.as_bytes().get(1).copied(), Some(b'1'..=b'4')) {
        format!("{}{}", &compact[2..], &compact[..2])
    } else {
        compact
    }
}

fn extract(db: &Connection, company: &str, text: &str) -> rusqlite::Result<Option<Figure>> {
    let lower = text.to_lowercase();
    let forecast = [
        "we expect",
        "forecast",
        "guidance",
        "outlook",
        "projected",
        "next quarter",
        "we anticipate",
    ]
    .iter()
    .any(|s| lower.contains(s));
    let mut periods = PERIOD.find_iter(text);
    let Some(period) = periods.next() else {
        return Ok(None);
    };
    if periods.next().is_some() {
        return Ok(None);
    }
    // A year must not consume a currency prefix belonging to the next
    // number. Compare the original amount, including grouping separators.
    let mut figures = vec![];
    for cap in NUMBER
        .captures_iter(&text[..period.start()])
        .chain(NUMBER.captures_iter(&text[period.end()..]))
    {
        let raw = cap.get(3).unwrap();
        let prefix = cap.get(1).or_else(|| cap.get(2));
        if prefix.is_some() && cap.get(5).is_some() {
            return Ok(None);
        }
        let unit = prefix
            .or_else(|| cap.get(5))
            .map(|v| v.as_str().to_uppercase());
        let unit = match unit.as_deref() {
            Some("PERCENT" | "%") => "%",
            Some("$") => "USD",
            Some("€") => "EUR",
            Some("£") => "GBP",
            Some(unit) => unit,
            None => return Ok(None),
        };
        let scale = match cap.get(4).map(|v| v.as_str().to_lowercase()).as_deref() {
            Some("thousand") => Some(3),
            Some("million") => Some(6),
            Some("billion") => Some(9),
            _ => None,
        };
        if Exact::parse(raw.as_str()).is_err() || (scale.is_some() && unit == "%") {
            return Ok(None);
        }
        figures.push((raw.as_str().to_owned(), unit.to_owned(), scale));
    }
    if figures.len() != 1 {
        return Ok(None);
    }
    let (value, unit, scale) = figures.pop().unwrap();
    let mut q=db.prepare("SELECT DISTINCT m.id,m.label FROM company_observations o
        JOIN standard_models m ON o.model=m.id WHERE o.company=?1 AND upper(o.unit)=?2 AND length(m.label)>1")?;
    let mut rows = q.query(params![company, unit])?;
    let mut found: Option<(String, String)> = None;
    while let Some(row) = rows.next()? {
        let label: String = row.get(1)?;
        let name = label.to_lowercase();
        if !lower.match_indices(&name).any(|(at, _)| {
            !lower[..at].ends_with(char::is_alphanumeric)
                && !lower[at + name.len()..].starts_with(char::is_alphanumeric)
        }) {
            continue;
        }
        if found.is_some() {
            return Ok(None);
        }
        found = Some((row.get(0)?, label));
    }
    let Some((model, label)) = found else {
        return Ok(None);
    };
    let spoken = period.as_str().to_ascii_uppercase();
    let mut q = db.prepare(
        "SELECT DISTINCT period,scale FROM company_observations
        WHERE company=?1 AND model=?2 AND upper(unit)=?3",
    )?;
    let mut rows = q.query(params![company, model, unit])?;
    let spoken_key = period_key(&spoken);
    let mut labels = std::collections::BTreeSet::new();
    let mut scales = std::collections::BTreeSet::new();
    while let Some(row) = rows.next()? {
        let saved: String = row.get(0)?;
        if period_key(&saved) == spoken_key {
            labels.insert(saved);
            let stored: Option<i32> = row.get(1)?;
            if stored.unwrap_or_default() == scale.unwrap_or_default() {
                scales.insert(stored);
            }
        }
    }
    if labels.len() > 1 || scales.len() > 1 {
        return Ok(None);
    }
    let period = labels.pop_first().unwrap_or(spoken);
    Ok(Some(Figure {
        model,
        label,
        period,
        value,
        unit,
        scale: scales.pop_first().unwrap_or(scale),
        forecast,
    }))
}

fn sentences(text: &str) -> impl Iterator<Item = &str> {
    use unicode_segmentation::UnicodeSegmentation;
    text.split_sentence_bounds()
        .map(str::trim)
        .filter(|line| !line.is_empty())
}

// A pause-delimited utterance can contain several independent statements.
// Retain the original utterance for playback and quote only literal spans.
pub fn catch_turn(
    db: &Connection,
    company: Option<&str>,
    text: &str,
) -> rusqlite::Result<Option<Value>> {
    let mut statements = Vec::new();
    for sentence in sentences(text) {
        if let Some(mut checked) = catch(db, company, sentence)? {
            checked["statement"] = json!(sentence);
            statements.push(checked);
        }
    }
    let mut statements = statements.into_iter();
    let Some(mut first) = statements.next() else {
        return Ok(None);
    };
    if !statements.as_slice().is_empty() {
        first["extraClaims"] = Value::Array(statements.collect());
    }
    Ok(Some(first))
}

pub fn catch(
    db: &Connection,
    company: Option<&str>,
    text: &str,
) -> rusqlite::Result<Option<Value>> {
    if !NUMBER.is_match(text) {
        return Ok(None);
    }
    let gap = Some(
        json!({"status":"unverified","detail":"No unique matching metric, period and unit in the indexed filings."}),
    );
    let Some(company) = company else {
        return Ok(gap);
    };
    let Some(f) = extract(db, company, text)? else {
        return Ok(gap);
    };
    if f.forecast {
        return Ok(Some(
            json!({"status":"tracked","detail":"Forecast. Check again when a filing arrives."}),
        ));
    }
    let mut query=db.prepare("SELECT o.value,o.document,o.page,o.id,o.unit FROM company_observations o
        JOIN documents d ON d.id=o.document JOIN fact_claims c ON c.id=o.id
        WHERE o.company=?1 AND upper(o.unit)=?2 AND o.model=?3 AND o.period=?4
        AND o.scale IS ?5 AND d.stale=0 AND c.active=1 AND c.authority='primary' AND c.provenance='sourced'")?;
    let mut rows = query.query(params![company, f.unit, f.model, f.period, f.scale])?;
    let tolerance = crate::ledger::review_tolerance(db, &f.model)?;
    let mut matched = None;
    while let Some(row) = rows.next()? {
        if matched.is_some() || row.get::<_, String>(4)? != f.unit {
            return Ok(gap);
        }
        let exact: String = row.get(0)?;
        let status = match compare::numeric_within(&f.value, &exact, tolerance).verdict {
            Verdict::Confirmed => "supported",
            Verdict::Contradicted => "contradicted",
            _ => return Ok(gap),
        };
        let scale = match f.scale {
            Some(3) => " thousand",
            Some(6) => " million",
            Some(9) => " billion",
            _ => "",
        };
        let page: i64 = row.get(2)?;
        let document: String = row.get(1)?;
        let location = if document.starts_with("reference-document:") || page <= 0 {
            "saved record".to_owned()
        } else {
            format!("page {page}")
        };
        matched = Some(json!({"status":status,
            "detail":format!("{} · {} · {exact}{scale} {} · {location}",f.label,f.period,f.unit),
            "document":document,"page":page,"figureId":row.get::<_,String>(3)?}));
    }
    Ok(matched.or(gap))
}

// Only literal, uniquely bound values enter the same ledger as document
// assertions. The exact utterance is present in the transcript's first chunk.
pub fn index(
    db: &Connection,
    id: &str,
    company: &str,
    doc: &str,
    hash: &str,
) -> rusqlite::Result<()> {
    let mut q=db.prepare("SELECT t.id,t.text,t.start_ms,c.started_at,p.turn_id IS NOT NULL
        FROM call_turns t JOIN calls c ON c.id=t.call_id LEFT JOIN claim_sources_person p ON p.turn_id=t.id
        WHERE t.call_id=?1 AND t.speaker<>'You' AND (t.marker IS NULL OR p.turn_id IS NOT NULL)")?;
    let mut rows = q.query([id])?;
    while let Some(row) = rows.next()? {
        let text: String = row.get(1)?;
        // Keep each claim on the actual voice turn, including its timestamp.
        // Speech recognition provides no sub-second boundary per sentence.
        for (ordinal, sentence) in sentences(&text).enumerate() {
            let Some(f) = extract(db, company, sentence)? else {
                continue;
            };
            let person: bool = row.get(4)?;
            let turn = row.get::<_, String>(0)?;
            let key = if ordinal == 0 {
                format!("turn/{turn}")
            } else {
                format!("turn/{turn}/{ordinal}")
            };
            let offset = row.get::<_, i64>(2)? / 1000;
            let at = row.get::<_, i64>(3)? + offset;
            let Some(stamp) = chrono::DateTime::from_timestamp(at, 0) else {
                continue;
            };
            let claim = ClaimAssertion {
                entity_id: company.into(),
                model_id: f.model,
                period: f.period,
                value: f.value,
                unit: Some(f.unit),
                scale: f.scale,
                source_span: sentence.to_owned(),
                citation: Citation {
                    document_id: doc.into(),
                    backend_record_id: key.clone(),
                    page: 1,
                    bbox: BBox {
                        x1: 0.,
                        y1: 0.,
                        x2: 1.,
                        y2: 1.,
                    },
                    record_as_of: stamp,
                },
            };
            let payload = serde_json::to_string(&claim).map_err(json_error)?;
            let origin = if person {
                "From a person"
            } else {
                "Transcript"
            };
            db.execute("INSERT INTO document_claims(id,document_id,payload,input_fingerprint,extractor_model,extracted_at)
            VALUES(?1,?2,?3,?4,'literal-speech-v1',?5)",params![key,doc,payload,hash,at])?;
            db.execute(
            "INSERT INTO claim_annotations(assertion_id,source_label,forecast) VALUES(?1,?2,?3)",
            params![
                key,
                format!("{origin} · {:02}:{:02}", offset / 60, offset % 60),
                person || f.forecast
            ],
        )?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn records() -> Connection {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("
            CREATE TABLE standard_models(id TEXT, label TEXT);
            INSERT INTO standard_models VALUES ('sales', 'Revenue');
            CREATE TABLE company_observations(company TEXT, model TEXT, period TEXT, value TEXT, unit TEXT, scale INTEGER, document TEXT, page INTEGER, id TEXT);
            INSERT INTO company_observations VALUES ('example','sales','FY2025-Q3','1200.00','USD',NULL,'filing',7,'revenue');
            CREATE TABLE documents(id TEXT, stale INTEGER);
            INSERT INTO documents VALUES ('filing',0);
            CREATE TABLE fact_claims(id TEXT, authority TEXT, active INTEGER, provenance TEXT);
            INSERT INTO fact_claims VALUES ('revenue','primary',1,'sourced');
        ").unwrap();
        db
    }

    #[test]
    fn several_sentences_keep_separate_values_and_the_literal_text() {
        let db = records();
        let text = "Welcome. Revenue in Q3 FY2025 was USD 1,200.00. Revenue in Q3 FY2025 was USD 2,400.00.";
        let caught = catch_turn(&db, Some("example"), text).unwrap().unwrap();
        assert_eq!(
            caught["statement"],
            "Revenue in Q3 FY2025 was USD 1,200.00."
        );
        assert_eq!(caught["status"], "supported");
        assert_eq!(caught["extraClaims"][0]["status"], "contradicted");
        assert_eq!(
            caught["extraClaims"][0]["statement"],
            "Revenue in Q3 FY2025 was USD 2,400.00."
        );
    }

    #[test]
    fn live_comparison_keeps_the_literal_and_binds_the_saved_quarter() {
        let db = records();
        let line = "Revenue in Q3 FY2025 was USD 1,200.";
        let claim = extract(&db, "example", line).unwrap().unwrap();
        assert_eq!(claim.value, "1,200");
        assert_eq!(claim.period, "FY2025-Q3");
        assert_eq!(claim.scale, None);
        let result = catch(&db, Some("example"), line).unwrap().unwrap();
        assert_eq!(result["status"], "supported");
        assert_eq!(result["figureId"], "revenue");
    }

    #[test]
    fn ambiguous_values_or_scales_do_not_produce_a_comparison() {
        let db = records();
        for text in [
            "Revenue in Q3 FY2025 was USD 1,20.",
            "Revenue in Q3 FY2025 was USD 1,200 million.",
            "Revenue in Q3 FY2025 was 800 or 1200 USD.",
            "Revenue in FY2025 was USD 1,200.",
        ] {
            assert_eq!(
                catch(&db, Some("example"), text).unwrap().unwrap()["status"],
                "unverified"
            );
        }
    }
}
