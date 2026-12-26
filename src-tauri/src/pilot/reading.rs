//! Review an existing Library reading without starting Pilot or contacting
//! the page, provider or spreadsheet again.
use super::{AppState, Connection, State, Uuid, Value, digest, json, params};
use crate::{
    contracts::{
        BBox, Citation, ComposedText, EvidenceCard, EvidenceKind, GroundedAnswer, GroundedClaim,
        SourceKind, ThreadKind, ThreadSummary,
    },
    models::store::json_error,
    runtime::{grounding, threads},
};
use chrono::{DateTime, Utc};
use std::collections::BTreeMap;

const STALE: &str = "This row no longer matches the saved reading. Reopen it in the Library.";

struct Reading {
    source: String,
    at: DateTime<Utc>,
    evidence: Value,
    preview: Value,
}

fn reading(db: &Connection, document: &str, expected_hash: &str) -> rusqlite::Result<Reading> {
    let (source, at, raw, extracted): (String, i64, String, String) = db.query_row(
        "SELECT p.source_url,d.indexed_at,s.result,c.text FROM pilot_documents p
         JOIN pilot_sessions s ON p.session_id=s.id
         JOIN documents d ON d.id=p.document_id
         JOIN library_files l ON l.document_id=d.id
         JOIN chunks c ON c.document_id=d.id AND c.ordinal=0
         WHERE d.id=?1 AND d.id='pilot/'||s.id AND d.content_hash=?2
           AND c.content_hash=d.content_hash AND d.stale=0 AND l.hidden=0
           AND s.phase='done' AND json_extract(s.result,'$.documentId')=d.id
           AND json_extract(s.result,'$.source')=p.source_url",
        params![document, expected_hash],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;
    let mut saved: Value = serde_json::from_str(&raw).map_err(json_error)?;
    let evidence = saved["tableEvidence"].take();
    let mut lines = vec![];
    for table in evidence["tables"]
        .as_array()
        .ok_or(rusqlite::Error::InvalidQuery)?
    {
        for row in table["rows"]
            .as_array()
            .ok_or(rusqlite::Error::InvalidQuery)?
        {
            lines.push(row_text(row)?);
        }
    }
    if lines.join("\n") != extracted || digest(extracted.as_bytes()) != expected_hash {
        return Err(rusqlite::Error::InvalidQuery);
    }
    Ok(Reading {
        source,
        at: DateTime::from_timestamp(at, 0).ok_or(rusqlite::Error::InvalidQuery)?,
        evidence,
        preview: saved["browserPreview"].take(),
    })
}

fn row_text(row: &Value) -> rusqlite::Result<String> {
    Ok(row
        .as_array()
        .ok_or(rusqlite::Error::InvalidQuery)?
        .iter()
        .map(|cell| cell["value"].as_str().ok_or(rusqlite::Error::InvalidQuery))
        .collect::<rusqlite::Result<Vec<_>>>()?
        .join(" | "))
}

fn save(
    db: &mut Connection,
    document: &str,
    expected_hash: &str,
    table: usize,
    row: usize,
) -> rusqlite::Result<ThreadSummary> {
    let tx = db.transaction()?;
    let saved = reading(&tx, document, expected_hash)?;
    let source = &saved.evidence["tables"][table];
    let line = row_text(&source["rows"][row])?;
    if line.trim_matches([' ', '|']).is_empty() || line.len() > 16_384 {
        return Err(rusqlite::Error::InvalidQuery);
    }
    let origin = saved.evidence["excel"]["top"].as_u64();
    let label = if let Some(top) = origin {
        format!("Excel · Row {}", top + row as u64 + 1)
    } else {
        format!("Table {} · Row {}", table + 1, row + 1)
    };
    let record = format!("pilot-row/{table}/{row}");
    let card = EvidenceCard {
        id: format!("pilot:reading:{expected_hash}:{table}:{row}"),
        kind: EvidenceKind::Chunk,
        label: label.clone(),
        summary: "{V1}".into(),
        values: BTreeMap::from([("V1".into(), line)]),
        series_key: None,
        source_kind: SourceKind::LocalDocument,
        as_of: saved.at,
        citation: Some(Citation {
            document_id: document.into(),
            backend_record_id: record,
            page: 1,
            bbox: BBox {
                x1: 0.,
                y1: 0.,
                x2: 1.,
                y2: 1.,
            },
            record_as_of: saved.at,
        }),
        confidence: 1.,
        used_by: vec![],
    };
    let draft = GroundedAnswer {
        claims: vec![GroundedClaim {
            text: ComposedText::new("The saved row reads “{V1}”.").map_err(json_error)?,
            card_ids: vec![card.id.clone()],
            figures: BTreeMap::new(),
        }],
        cards: vec![card],
        charts: vec![],
        unsupported: if saved.evidence["partial"] == true {
            vec![
                "Does the original table include additional rows outside the saved extract?".into(),
            ]
        } else {
            vec![]
        },
        coverage: Default::default(),
    };
    let checked = grounding::verify(&draft, &draft.cards);
    if checked.answer.claims.len() != 1 {
        return Err(rusqlite::Error::InvalidQuery);
    }
    let thread = ThreadSummary {
        id: Uuid::new_v4(),
        kind: ThreadKind::Review,
        title: format!("{label} · {}", saved.source)
            .chars()
            .take(120)
            .collect(),
        scope: "Saved table".into(),
        period: None,
        pinned: false,
        updated_at: Utc::now(),
    };
    threads::insert_review(
        &tx,
        &thread,
        &checked.answer,
        &format!("Show the saved reading for {label}."),
        "",
    )?;
    tx.commit()?;
    Ok(thread)
}

#[tauri::command]
pub fn review_table_row(
    state: State<'_, AppState>,
    document: String,
    expected_hash: String,
    table: usize,
    row: usize,
) -> Result<ThreadSummary, String> {
    state.require_primary_workspace()?;
    state
        .database
        .with_connection(|db| save(db, &document, &expected_hash, table, row))
        .map_err(|_| STALE.into())
}

#[tauri::command]
pub fn saved_reading_preview(
    state: State<'_, AppState>,
    document: String,
    expected_hash: String,
) -> Result<Value, String> {
    state.require_primary_workspace()?;
    let saved = state
        .database
        .with_connection(|db| reading(db, &document, &expected_hash))
        .map_err(|_| STALE)?;
    Ok(json!({
        "source":saved.source,
        "browser":saved.preview,
        "image":saved.evidence["excel"]["preview"],
        "partial":saved.evidence["partial"]
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::database::Database;

    #[test]
    fn review_reopens_on_the_exact_saved_row_and_rejects_stale_input() {
        let db = Database::open_in_memory().unwrap();
        let source = "https://example.org/table";
        let text = "Issuer | Revenue\nExample Glass | 123.4000";
        let hash = digest(text.as_bytes());
        let document = "pilot/session";
        let result = json!({
            "source":source, "documentId":document,
            "tableEvidence":{"partial":true,"tables":[{"rows":[
                [{"value":"Issuer"},{"value":"Revenue"}],
                [{"value":"Example Glass"},{"value":"123.4000"}]
            ]}]}
        });
        let thread = db
            .with_connection(|c| {
                c.execute(
                    "INSERT INTO documents(id,source,content_hash,indexed_at,page_count)
                VALUES(?1,'local',?2,100,0)",
                    params![document, hash],
                )?;
                c.execute(
                    "INSERT INTO library_files(document_id,title,origin,collection)
                VALUES(?1,'Saved table','Pilot','upload')",
                    [document],
                )?;
                c.execute(
                    "INSERT INTO chunks(document_id,ordinal,text,page,content_hash)
                VALUES(?1,0,?2,1,?3)",
                    params![document, text, hash],
                )?;
                c.execute(
                    "INSERT INTO pilot_sessions(id,goal,url,phase,plan,result)
                VALUES('session','Read a table',?1,'done','[]',?2)",
                    params![source, result.to_string()],
                )?;
                c.execute(
                    "INSERT INTO pilot_documents VALUES(?1,'session',?2,'source-hash')",
                    params![document, source],
                )?;
                assert!(save(c, document, "mismatch", 0, 1).is_err());
                assert!(save(c, document, &hash, 0, 3).is_err());
                let thread = save(c, document, &hash, 0, 1)?;
                assert!(
                    c.prepare(
                        "SELECT 1 FROM thread_documents WHERE thread_id=?1 AND document_id=?2"
                    )?
                    .exists(params![thread.id.to_string(), document])?
                );
                Ok(thread)
            })
            .unwrap();
        let messages = threads::messages(&db, thread.id).unwrap();
        let answer = messages[1].grounding.as_ref().unwrap();
        assert_eq!(answer.claims[0].figures["V1"], "Example Glass | 123.4000");
        assert_eq!(
            answer.cards[0].citation.as_ref().unwrap().backend_record_id,
            "pilot-row/0/1"
        );
        assert_eq!(answer.unsupported.len(), 1);
        db.with_connection(|c| {
            c.execute(
                "UPDATE chunks SET text='changed' WHERE document_id=?1",
                [document],
            )?;
            assert!(save(c, document, &hash, 0, 1).is_err());
            Ok(())
        })
        .unwrap();
    }
}
