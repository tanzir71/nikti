use chrono::{TimeZone, Utc};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::{
    contracts::{BBox, Citation, EvidenceCard, EvidenceKind, SourceKind},
    index::database::Database,
};

#[derive(
    Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, TS,
)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LibraryFilter {
    pub doc_type: Option<String>,
    pub issuer: Option<String>,
    pub year: Option<String>,
    pub language: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LibraryPassage {
    pub id: i64,
    pub document_id: String,
    pub title: String,
    pub text: String,
    pub page: u32,
    pub bbox: Option<BBox>,
    pub anchor: Option<String>,
    pub doc_type: String,
    pub issuer: String,
    pub language: String,
    pub version_date: Option<String>,
    pub snapshot_sha256: String,
}

pub fn search(
    database: &Database,
    query: &str,
    filter: &LibraryFilter,
    limit: u8,
) -> Result<Vec<LibraryPassage>, String> {
    let tokens = query
        .split_whitespace()
        .filter(|token| !token.is_empty())
        .take(12)
        .map(|token| format!("\"{}\"", token.replace('"', "\"\"")))
        .collect::<Vec<_>>();
    if tokens.is_empty() {
        return Ok(Vec::new());
    }
    let fts = tokens.join(" OR ");
    database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT passage.id,passage.document_id,meta.doc_type,meta.issuer,meta.language,meta.version_date,
                    passage.text,passage.page,passage.bbox,passage.anchor_label,passage.snapshot_sha256
             FROM library_passages_fts search
             JOIN library_passages passage ON passage.id=search.rowid
             JOIN library_meta meta ON meta.document_id=passage.document_id
             WHERE library_passages_fts MATCH ?1
               AND (?2 IS NULL OR meta.doc_type=?2)
               AND (?3 IS NULL OR meta.issuer=?3)
               AND (?4 IS NULL OR meta.period LIKE ?4 || '%')
               AND (?5 IS NULL OR meta.language=?5)
             ORDER BY bm25(library_passages_fts),passage.document_id,passage.ordinal
             LIMIT ?6"
        )?;
        statement.query_map(params![fts,filter.doc_type,filter.issuer,filter.year,filter.language,i64::from(limit.clamp(1,20))], |row| {
            let bbox = row.get::<_,Option<String>>(8)?.and_then(|value| serde_json::from_str(&value).ok());
            let document_id: String = row.get(1)?;
            Ok(LibraryPassage { id: row.get(0)?, title: document_id.clone(), document_id, doc_type: row.get(2)?, issuer: row.get(3)?, language: row.get(4)?, version_date: row.get(5)?, text: row.get(6)?, page: row.get::<_,i64>(7)? as u32, bbox, anchor: row.get(9)?, snapshot_sha256: row.get(10)? })
        })?.collect()
    }).map_err(|error| error.to_string())
}

pub fn evidence_card(passage: &LibraryPassage) -> EvidenceCard {
    let as_of = passage
        .version_date
        .as_deref()
        .and_then(|value| chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d").ok())
        .and_then(|date| {
            Utc.from_local_datetime(&date.and_hms_opt(0, 0, 0)?)
                .single()
        })
        .unwrap_or_else(Utc::now);
    EvidenceCard {
        id: format!("library:{}:{}", passage.document_id, passage.id),
        kind: EvidenceKind::LibraryPassage,
        label: passage
            .anchor
            .clone()
            .unwrap_or_else(|| passage.title.clone()),
        summary: passage.text.clone(),
        values: Default::default(),
        series_key: None,
        citation: Some(Citation {
            document_id: passage.document_id.clone(),
            backend_record_id: passage.snapshot_sha256.clone(),
            page: passage.page,
            bbox: passage.bbox.clone().unwrap_or(BBox {
                x1: 0.0,
                y1: 0.0,
                x2: 0.0,
                y2: 0.0,
            }),
            record_as_of: as_of,
        }),
        source_kind: SourceKind::PublicDataset,
        as_of,
        confidence: 1.0,
        used_by: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn library_search_is_restricted_and_returns_article_anchor() {
        let database = Database::open_reference_in_memory().unwrap();
        database.with_connection(|connection| {
            connection.execute("INSERT INTO opendata_snapshots(sha256,connector_id,url,status,content_type,byte_len,payload,retrieved_at,origin) VALUES('h','saudi_documents','user-import://law',NULL,'application/pdf',1,x'25',1,'user_import')", [])?;
            connection.execute("INSERT INTO library_meta(document_id,pack_id,doc_type,issuer,period,language,url,sha256,version_date) VALUES('companies-law-v1','saudi_documents','law','Bureau of Experts','2022','en','https://example.invalid','h','2022-06-30')", [])?;
            connection.execute("INSERT INTO library_passages(document_id,ordinal,text,page,anchor_kind,anchor_label,snapshot_sha256) VALUES('companies-law-v1',1,'A director shall disclose any direct or indirect interest in related party transactions.',34,'article','Article 71','h')", [])?;
            Ok(())
        }).unwrap();
        let hits = search(
            &database,
            "related party",
            &LibraryFilter {
                doc_type: Some("law".into()),
                ..Default::default()
            },
            5,
        )
        .unwrap();
        assert_eq!(hits[0].anchor.as_deref(), Some("Article 71"));
        assert_eq!(evidence_card(&hits[0]).kind, EvidenceKind::LibraryPassage);
    }
}
