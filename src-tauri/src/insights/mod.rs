//! Each document gets one persisted, literal, page-bound observation or
//! an explicit reason why a number could not be shown.
mod filters;
pub use filters::*;
mod folders;
pub(crate) mod freshness;
mod records;
mod wording;
pub use records::*;
mod sheet;
mod shelf;
pub use folders::*;
pub use sheet::*;
pub use shelf::*;

use regex::Regex;
use rusqlite::{Connection, OptionalExtension, params};
use rust_decimal::Decimal;
use std::sync::LazyLock;

static NUMBER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"(?i)(?:[$€£]|(?:USD|EUR|SAR)\s*)?[-+−]?[0-9]+(?:[,\.][0-9]+)*(?:%|\s?(?:bps|million|billion|thousand)|[MBK]\b)?"
).unwrap()
});

fn headline(text: &str) -> Option<(String, String)> {
    for hit in NUMBER.find_iter(text) {
        let value = hit.as_str();
        if value
            .parse::<u32>()
            .is_ok_and(|v| v < 10 || (1900..=2100).contains(&v))
        {
            continue;
        }
        let left = &text[..hit.start()];
        let right = &text[hit.end()..];
        if left.ends_with(|c: char| c.is_alphabetic())
            && !value.starts_with(|c: char| c.is_alphabetic())
        {
            continue;
        }
        let prefix = left
            .rsplit(['\n', '!', '?'])
            .next()
            .unwrap_or("")
            .rsplit(". ")
            .next()
            .unwrap_or("");
        let start = prefix.char_indices().rev().nth(65).map_or(0, |(i, _)| i);
        let suffix = right
            .split(['\n', '!', '?'])
            .next()
            .unwrap_or("")
            .split(". ")
            .next()
            .unwrap_or("");
        let end = suffix
            .char_indices()
            .nth(85)
            .map_or(suffix.len(), |(i, _)| i);
        let excerpt = format!("{}{}{}", &prefix[start..], value, &suffix[..end]);
        if excerpt.chars().filter(|c| c.is_alphabetic()).count() < 4 {
            continue;
        }
        return Some((value.into(), excerpt.trim().to_string()));
    }
    None
}

fn yearly_change(
    db: &Connection,
    doc: &str,
) -> rusqlite::Result<Option<(i64, Option<String>, String, String, Decimal)>> {
    let mut query=db.prepare(
        "SELECT a.page,c.bbox,a.value,b.value,coalesce(m.label,a.model),a.period,c.text
         FROM company_observations a JOIN company_observations b
         ON a.company=b.company AND a.model=b.model AND a.basis=b.basis AND a.unit IS b.unit
         AND a.scale IS b.scale AND a.currency=b.currency
         AND a.period GLOB 'FY[0-9][0-9][0-9][0-9]' AND b.period='FY'||(cast(substr(a.period,3) AS INTEGER)-1)
         JOIN chunks c ON c.document_id=a.document AND c.page=a.page
         JOIN standard_models m ON a.model=m.id
         WHERE a.document=?1 AND instr(c.text,a.value)>0
           AND (c.extraction_method<>'ocr' OR c.ocr_confidence>=0.8) ORDER BY a.page,a.model")?;
    let mut rows = query.query([doc])?;
    let mut best = None;
    let mut largest = Decimal::ZERO;
    while let Some(row) = rows.next()? {
        let raw: String = row.get(2)?;
        let text: String = row.get(6)?;
        let previous: String = row.get(3)?;
        // A partial digit match (e.g. 12 in 312) is not evidence.
        if !text.match_indices(&raw).any(|(i, _)| {
            !text[..i].ends_with(|c: char| c.is_ascii_digit())
                && !text[i + raw.len()..].starts_with(|c: char| c.is_ascii_digit())
        }) {
            continue;
        }
        let (Ok(value), Ok(old)) = (raw.parse::<Decimal>(), previous.parse::<Decimal>()) else {
            continue;
        };
        let Some(delta) = value
            .checked_sub(old)
            .and_then(|d| d.checked_div(old.abs()))
        else {
            continue;
        };
        if delta.abs() <= largest {
            continue;
        }
        largest = delta.abs();
        let label: String = row.get(4)?;
        let period: String = row.get(5)?;
        let direction = if value > old {
            "increased"
        } else {
            "decreased"
        };
        best = Some((
            row.get(0)?,
            row.get(1)?,
            raw,
            format!("{label} {direction} year over year in {period}."),
            largest,
        ));
    }
    Ok(best)
}

pub(crate) fn capture(db: &Connection, id: &str) -> rusqlite::Result<()> {
    let Some(hash): Option<String> = db
        .query_row(
            "SELECT d.content_hash FROM documents d LEFT JOIN file_insights f ON f.document_id=d.id
         WHERE d.id=?1 AND (f.content_hash IS NULL OR f.content_hash<>d.content_hash)",
            [id],
            |r| r.get(0),
        )
        .optional()?
    else {
        return Ok(());
    };
    if id.starts_with("reference-document:") {
        // Public records have a backend record identifier instead of a PDF page.
        // Never make up page 1 or promote an ungrounded number to the shelf.
        let summary = db.query_row(
            "SELECT m.label,f.period FROM fact_claims f JOIN standard_models m ON m.id=f.model_id
             WHERE f.source_document_id=?1 AND f.active=1
             ORDER BY f.record_as_of DESC,f.period DESC,f.id LIMIT 1",
            [id],|r|Ok(format!("{} · {} · Open the saved records.",r.get::<_,String>(0)?,r.get::<_,String>(1)?))
        ).optional()?.unwrap_or_else(||"This snapshot has been superseded.".into());
        db.execute(
            "INSERT OR REPLACE INTO file_insights(document_id,content_hash,sentence,created_at)
                    VALUES(?1,?2,?3,unixepoch())",
            params![id, hash, summary],
        )?;
        return Ok(());
    }
    let mut lead = yearly_change(db, id)?;
    let mut pages = db.prepare(
        "SELECT page,bbox,text FROM chunks WHERE document_id=?1 AND page BETWEEN 1 AND 5 AND
        (extraction_method<>'ocr' OR ocr_confidence>=0.8) ORDER BY page,ordinal",
    )?;
    let mut rows = pages.query([id])?;
    let mut has_text = false;
    while lead.is_none() {
        let Some(row) = rows.next()? else { break };
        has_text = true;
        let text: String = row.get(2)?;
        if let Some((figure, sentence)) = headline(&text) {
            lead = Some((row.get(0)?, row.get(1)?, figure, sentence, Decimal::ZERO));
        }
    }
    let (page, bbox, figure, sentence, magnitude) = match lead {
        Some((page, bbox, figure, text, change)) => (
            Some(page),
            bbox,
            Some(figure),
            text,
            Some(change.to_string()),
        ),
        None => (
            None,
            None,
            None,
            if has_text {
                "No headline figure could be tied to a page."
            } else {
                "No indexed page text is available."
            }
            .to_owned(),
            None,
        ),
    };
    db.execute("INSERT OR REPLACE INTO file_insights(document_id,content_hash,page,bbox,figure,sentence,magnitude,created_at)
        VALUES(?1,?2,?3,?4,?5,?6,?7,unixepoch())",params![id,hash,page,bbox,figure,sentence,magnitude])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lead_is_verbatim() {
        let page = "Annual report 2025. Revenue rose by 13.2% in the quarter.";
        let (number, sentence) = headline(page).unwrap();
        assert_eq!(number, "13.2%");
        assert!(page.contains(&sentence));
        assert!(headline("Contents 2025").is_none());
    }
}
