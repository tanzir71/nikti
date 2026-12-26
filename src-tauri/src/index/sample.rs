use std::collections::BTreeMap;
use std::path::Path;

use chrono::Utc;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::contracts::{
    ArtifactKind, BBox, CellValue, Citation, DatasetColumn, EvidenceRow, EvidenceTable,
    EvidenceValue, Finding, FindingLifecycle, ProvenanceClass, Severity, SkillDataset, Verdict,
};

const SAMPLE_BYTES: &[u8] = include_bytes!("../../sample/workspace.json");
const FIXTURE_KEY: &str = "sample_fixture_version";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Fixture {
    version: u32,
    companies: Vec<Company>,
    edges: Vec<(String, String, String)>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Company {
    id: String,
    name: String,
    name_ar: String,
    sector: String,
    symbol: String,
    cr: String,
    facts: BTreeMap<String, BTreeMap<String, String>>,
}

pub fn seed(connection: &Connection) -> rusqlite::Result<()> {
    let fixture: Fixture = serde_json::from_slice(SAMPLE_BYTES).map_err(|error| {
        rusqlite::Error::InvalidParameterName(format!("invalid sample fixture: {error}"))
    })?;
    let current = connection
        .query_row(
            "SELECT CAST(value AS INTEGER) FROM app_metadata WHERE key=?1",
            [FIXTURE_KEY],
            |row| row.get::<_, u32>(0),
        )
        .optional()?;
    if current.is_some_and(|version| version >= fixture.version) {
        return exhibits(connection);
    }

    let transaction = connection.unchecked_transaction()?;
    let now = chrono::Utc::now().timestamp();
    for company in &fixture.companies {
        let external_ids = serde_json::json!({
            "name_ar": company.name_ar,
            "sector": company.sector,
            "tadawul_symbol": company.symbol,
            "cr": company.cr,
            "sample": true,
        });
        transaction.execute(
            "INSERT INTO entities(id,kind,canonical_name,aliases,external_ids,in_portfolio)
             VALUES(?1,'company',?2,'[]',?3,1)
             ON CONFLICT(id) DO UPDATE SET
               canonical_name=excluded.canonical_name,external_ids=excluded.external_ids,in_portfolio=1",
            params![company.id, company.name, external_ids.to_string()],
        )?;
        for (period, facts) in &company.facts {
            let document_id = format!("sample-report-{}-{period}", company.id);
            transaction.execute(
                "INSERT INTO documents(
                   id,source,company_id,backend_record_id,content_hash,page_count,indexed_at,fetched_at
                 ) VALUES(?1,'local',?2,?3,?4,10,?5,?5)
                 ON CONFLICT(id) DO NOTHING",
                params![
                    document_id,
                    company.id,
                    format!("sample:{}/{period}", company.id),
                    format!("sample-sha256:{}:{period}", company.id),
                    now,
                ],
            )?;
            for (metric, value) in facts {
                transaction.execute(
                    "INSERT INTO facts(
                       backend_record_id,company_id,metric,period,value,unit,scale,
                       source_document_id,source_page,source_bbox,fetched_at,adapter_id,adapter_version
                     ) VALUES(?1,?2,?3,?4,?5,'SAR',0,?6,1,'{}',?7,'sample-fixture','1')
                     ON CONFLICT(company_id,metric,period) DO NOTHING",
                    params![
                        format!("sample:{}:{metric}:{period}", company.id),
                        company.id,
                        metric,
                        period,
                        value,
                        document_id,
                        now,
                    ],
                )?;
            }
        }
    }

    let source_document = "sample-report-sample-meridian-materials-FY2024";
    for (index, (src, dst, kind)) in fixture.edges.iter().enumerate() {
        transaction.execute(
            "INSERT OR IGNORE INTO edges(
               src,dst,kind,period,confidence,extraction_method,verbatim,backend_record_id,
               source_document_id,source_page,source_bbox,fetched_at,adapter_id,adapter_version
             ) VALUES(?1,?2,?3,'FY2024',1.0,'deterministic',?4,?5,?6,2,'{}',?7,'sample-fixture','1')",
            params![
                src,
                dst,
                kind,
                format!("Fictional sample relationship: {kind}"),
                format!("sample-edge-{index}"),
                source_document,
                now,
            ],
        )?;
    }

    if let Some(model_id) = transaction
        .query_row(
            "SELECT model_id FROM model_aliases WHERE alias='revenue' LIMIT 1",
            [],
            |row| row.get::<_, String>(0),
        )
        .optional()?
    {
        for (id, value, source_id, authority, document_id, page) in [
            (
                "sample-claim-revenue-filing",
                "521000000",
                "local_pdf",
                "primary",
                source_document,
                1,
            ),
            (
                "sample-claim-revenue-analyst",
                "519000000",
                "analyst",
                "analyst",
                "sample-report-sample-meridian-materials-FY2023",
                3,
            ),
        ] {
            transaction.execute(
                "INSERT OR IGNORE INTO fact_claims(
                   id,entity_id,model_id,period,basis,currency,restatement_index,value,unit,scale,
                   source_id,authority,provenance,backend_record_id,source_document_id,source_page,
                   source_bbox,adapter_id,adapter_version,fetched_at,record_as_of,extra_json,active
                 ) VALUES(?1,'sample-meridian-materials',?2,'FY2024','consolidated','SAR',0,?3,
                          'SAR',0,?4,?5,CASE WHEN ?5='analyst' THEN 'analyst' ELSE 'sourced' END,?1,?6,?7,'{}','sample-fixture','1',?8,?8,
                          '{\"sample\":true}',1)",
                params![
                    id,
                    model_id,
                    value,
                    source_id,
                    authority,
                    document_id,
                    page,
                    now
                ],
            )?;
        }
        let disagreement_id = "sample-disagreement-revenue-fy2024";
        let payload = serde_json::json!({
            "id": disagreement_id,
            "entityId": "sample-meridian-materials",
            "modelId": model_id,
            "period": "FY2024",
            "basis": "consolidated",
            "currency": "SAR",
            "claimIds": ["sample-claim-revenue-filing", "sample-claim-revenue-analyst"],
            "spread": "2000000",
            "reason": "value",
            "status": "open",
            "resolvedClaimId": null,
            "decisionReason": null,
            "decidedBy": null,
            "decidedAt": null,
            "firstSeenAt": Utc::now(),
        });
        transaction.execute(
            "INSERT OR IGNORE INTO disagreements(
               id,entity_id,model_id,period,basis,currency,claim_ids,spread,reason,status,
               first_seen_at,input_fingerprint,payload
             ) VALUES(?1,'sample-meridian-materials',?2,'FY2024','consolidated','SAR',?3,
                      '2000000','value','open',?4,'sample-disagreement-input',?5)",
            params![
                disagreement_id,
                model_id,
                serde_json::json!([
                    "sample-claim-revenue-filing",
                    "sample-claim-revenue-analyst"
                ])
                .to_string(),
                now,
                payload.to_string(),
            ],
        )?;
    }

    transaction.execute(
        "INSERT OR IGNORE INTO runs(
           id,thread_id,status,scope,fingerprint,coverage,created_at,completed_at,partial
         ) VALUES('00000000-0000-4000-8000-000000000101',NULL,'completed','sample',
                  'sample-run-v1','{}',?1,?1,0)",
        [now],
    )?;
    transaction.execute(
        "INSERT INTO app_metadata(key,value) VALUES(?1,?2)
         ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        params![FIXTURE_KEY, fixture.version.to_string()],
    )?;
    transaction.execute("UPDATE data_epoch SET value=value+1 WHERE id=1", [])?;
    transaction.commit()?;
    exhibits(connection)
}

// The generated financial tables have no ownership, guarantee or call notes.
// Keep the text exhibits separately so the Library and the ledger resolve the
// same page and digest. Upgrade isolated sample stores without resetting them.
fn exhibits(connection: &Connection) -> rusqlite::Result<()> {
    super::sample_claims::seed(connection)?;
    crate::graph::lanes::seed_sample(connection)?;
    if connection
        .prepare("SELECT 1 FROM app_metadata WHERE key='sample.exhibits.v1'")?
        .exists([])?
    {
        return Ok(());
    }
    let transaction = connection.unchecked_transaction()?;
    let now = chrono::Utc::now().timestamp();
    let bounds = r#"{"x1":0,"y1":0,"x2":1,"y2":1}"#;
    let note_id = "demo-horizon-note";
    let register_id = "demo-relationship-register";
    let briefing_id = "demo-meridian-briefing";
    let note_text = "Note 17 records a fictional guarantee from Example Horizon Logistics to Example Cedar Retail. This disclosure exists only in the sample filing note.";
    let register = {
        let mut edges = transaction.prepare(
            "SELECT CASE WHEN r.adapter_id='sample-graph' THEN r.verbatim
                ELSE a.canonical_name || ' · ' || r.kind || ' · ' || b.canonical_name END
             FROM edges r JOIN entities a ON a.id=r.src JOIN entities b ON b.id=r.dst
             WHERE r.adapter_id IN ('sample-fixture','sample-graph') ORDER BY r.id",
        )?;
        edges
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?
            .join("\n")
    };
    for (id, company, title, section, text) in [
        (
            note_id,
            Some("sample-horizon-logistics"),
            "Horizon Logistics · Fictional filing note",
            "Related parties",
            note_text,
        ),
        (
            register_id,
            None,
            "Fictional ownership and relationships",
            "Relationships",
            register.as_str(),
        ),
    ] {
        let hash = hex::encode(Sha256::digest(text.as_bytes()));
        transaction.execute(
            "INSERT INTO documents(id,source,company_id,content_hash,page_count,indexed_at)
             VALUES(?1,'local',?2,?3,0,?4)",
            params![id, company, hash, now],
        )?;
        transaction.execute(
            "INSERT INTO library_files(document_id,title,origin,collection)
             VALUES(?1,?2,'Sample','filing')",
            params![id, title],
        )?;
        if id == note_id {
            // Keep the existing row id, including its vector, on older stores.
            transaction.execute(
                "UPDATE chunks SET document_id=?1,page=1,bbox=?2,token_count=?3
                WHERE document_id='sample-report-sample-horizon-logistics-FY2024'
                AND ordinal=0 AND section='Related parties' AND text=?4",
                params![id, bounds, text.split_whitespace().count(), text],
            )?;
        }
        transaction.execute("INSERT OR IGNORE INTO chunks(document_id,ordinal,text,page,bbox,section,token_count,content_hash)
            VALUES(?1,0,?2,1,?3,?4,?5,?6)",params![id,text,bounds,section,text.split_whitespace().count(),hash])?;
        let chunk_id: i64 = transaction.query_row(
            "SELECT id FROM chunks WHERE document_id=?1 AND ordinal=0",
            [id],
            |r| r.get(0),
        )?;
        if !transaction
            .prepare("SELECT 1 FROM chunks_vec WHERE chunk_id=?1")?
            .exists([chunk_id])?
        {
            use crate::index::ingest::Embedder;
            let vector = crate::index::embedding::DeterministicLocalEmbedder
                .embed(text)
                .map_err(rusqlite::Error::InvalidParameterName)?;
            transaction.execute(
                "INSERT INTO chunks_vec(chunk_id,embedding) VALUES(?1,?2)",
                params![chunk_id, crate::index::ingest::f32_blob(&vector)],
            )?;
        }
    }
    transaction.execute(
        "DELETE FROM chunks WHERE document_id=?1 AND section='Ownership'",
        [briefing_id],
    )?;
    transaction.execute("DELETE FROM file_insights WHERE document_id IN (?1,'sample-report-sample-horizon-logistics-FY2024')", [briefing_id])?;
    transaction.execute(
        "UPDATE edges SET source_document_id=?1,source_page=1,source_bbox=?2,
        verbatim=CASE WHEN adapter_id='sample-graph' THEN verbatim ELSE
            (SELECT canonical_name FROM entities WHERE id=edges.src) || ' · ' || kind || ' · ' ||
            (SELECT canonical_name FROM entities WHERE id=edges.dst) END
        WHERE adapter_id IN ('sample-fixture','sample-graph')",
        params![register_id, bounds],
    )?;
    transaction.execute(
        "UPDATE fact_claims SET source_document_id=?1,source_page=1,source_bbox=?2
        WHERE id='sample-claim-revenue-analyst' AND adapter_id='sample-fixture'",
        params![briefing_id, bounds],
    )?;
    transaction.execute(
        "UPDATE facts SET source_bbox=?1 WHERE source_bbox='{}' AND adapter_id='sample-fixture'",
        [bounds],
    )?;
    let estimate: String = transaction.query_row(
        "SELECT text FROM chunks WHERE document_id=?1 AND ordinal=0",
        [briefing_id],
        |r| r.get(0),
    )?;
    let observations = [
        (
            Severity::High,
            "sample-meridian-materials",
            briefing_id,
            "The briefing gives different preliminary and final revenue figures.",
            estimate.as_str(),
        ),
        (
            Severity::Medium,
            "sample-horizon-logistics",
            note_id,
            "A filing note discloses a guarantee to Example Cedar Retail.",
            note_text,
        ),
        (
            Severity::Low,
            "sample-meridian-materials",
            register_id,
            "Review the interest in Reef Trading against the relationship register.",
            register
                .lines()
                .find(|line| line.contains("Reef Trading"))
                .unwrap_or(&register),
        ),
    ];
    for (index, (severity, company, source_document, headline, observation)) in
        observations.into_iter().enumerate()
    {
        let id =
            uuid::Uuid::parse_str(&format!("00000000-0000-4000-8000-00000000010{}", index + 2))
                .expect("sample finding id is valid");
        let severity_name = match severity {
            Severity::High => "high",
            Severity::Medium => "medium",
            Severity::Low => "low",
        };
        let citation = Citation {
            document_id: source_document.into(),
            backend_record_id: format!("sample-finding-{severity_name}"),
            page: 1,
            bbox: BBox {
                x1: 0.0,
                y1: 0.0,
                x2: 1.0,
                y2: 1.0,
            },
            record_as_of: Utc::now(),
        };
        let finding = Finding {
            id,
            fingerprint: format!("sample-finding-{severity_name}"),
            detector: "sample_integrity".into(),
            severity,
            lifecycle: FindingLifecycle::New,
            verdict: Verdict::Confirmed,
            headline: headline.into(),
            rule: "Bundled fictional detector fixture for guided review.".into(),
            entities: vec![company.into()],
            evidence: EvidenceTable {
                columns: vec!["observation".into()],
                first: EvidenceRow {
                    id: format!("sample-evidence-{severity_name}"),
                    cells: BTreeMap::from([(
                        "observation".into(),
                        EvidenceValue {
                            value: observation.into(),
                            provenance: ProvenanceClass::Sourced,
                            citation: citation.clone(),
                        },
                    )]),
                    citation,
                },
                rest: Vec::new(),
                methodology: "Bundled deterministic sample fixture".into(),
                as_of: Utc::now(),
            },
            metrics: BTreeMap::new(),
            interpretation: None,
            why_benign: Vec::new(),
            weakest_link_confidence: 1.0,
        };
        transaction.execute(
            "INSERT INTO findings(
               id,run_id,fingerprint,detector,severity,lifecycle,payload,input_fingerprint
             ) VALUES(?1,'00000000-0000-4000-8000-000000000101',?2,'sample_integrity',?3,
                      'new',?4,?5)
            ON CONFLICT(run_id,fingerprint) DO UPDATE SET payload=excluded.payload
            WHERE findings.detector='sample_integrity' AND findings.lifecycle='new'",
            params![
                finding.id.to_string(),
                finding.fingerprint,
                severity_name,
                serde_json::to_string(&finding)
                    .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?,
                format!("sample-finding-input-{index}"),
            ],
        )?;
    }

    transaction.execute(
        "INSERT INTO app_metadata(key,value) VALUES('sample.exhibits.v1','1')",
        [],
    )?;
    transaction.commit()
}

pub fn seed_files(connection: &Connection, app_data_dir: &Path) -> Result<(), String> {
    let fixture: Fixture = serde_json::from_slice(SAMPLE_BYTES)
        .map_err(|error| format!("invalid sample fixture: {error}"))?;
    let filings_dir = app_data_dir.join("sample").join("filings");
    let portfolio_dir = app_data_dir.join("sample").join("portfolio");
    std::fs::create_dir_all(&filings_dir).map_err(|error| error.to_string())?;
    std::fs::create_dir_all(&portfolio_dir).map_err(|error| error.to_string())?;

    let mut workbook_rows = Vec::new();
    for company in &fixture.companies {
        for (period, facts) in &company.facts {
            let file_name = format!("{}-{period}-v{}.pdf", company.id, fixture.version);
            let path = filings_dir.join(&file_name);
            let bytes = saved_bytes(&path, || {
                let dataset = fixture_dataset(company, period, facts);
                let title = format!("{} — {period} fictional annual report", company.name);
                crate::skills::render::render_dataset(ArtifactKind::Pdf, &title, &dataset)
            })?;
            index_report(
                connection,
                &format!("sample-report-{}-{period}", company.id),
                &format!("sample/filings/{file_name}"),
                &format!("{} · {period} annual report.pdf", company.name),
                &bytes,
            )?;
            for (metric, value) in facts {
                workbook_rows.push(vec![
                    CellValue::Text {
                        value: company.name.clone(),
                    },
                    CellValue::Text {
                        value: period.clone(),
                    },
                    CellValue::Text {
                        value: metric.clone(),
                    },
                    CellValue::Exact {
                        value: value.clone(),
                        card_id: None,
                    },
                ]);
            }
        }
    }
    let workbook = SkillDataset {
        columns: vec![
            DatasetColumn {
                id: "company".into(),
                label: "Company".into(),
                unit: None,
            },
            DatasetColumn {
                id: "period".into(),
                label: "Period".into(),
                unit: None,
            },
            DatasetColumn {
                id: "metric".into(),
                label: "Metric".into(),
                unit: None,
            },
            DatasetColumn {
                id: "value".into(),
                label: "Value".into(),
                unit: Some("SAR".into()),
            },
        ],
        rows: workbook_rows,
        provenance: Vec::new(),
        gaps: Vec::new(),
        charts: Vec::new(),
        computed_at: Utc::now(),
        methodology: "Bundled fictional sample portfolio".into(),
    };
    let workbook_name = crate::brand::sample_workbook(fixture.version);
    let workbook_path = portfolio_dir.join(&workbook_name);
    let workbook_bytes = saved_bytes(&workbook_path, || {
        crate::skills::render::render_dataset(
            ArtifactKind::Xlsx,
            concat!(crate::brand::product_name!(), " fictional sample portfolio"),
            &workbook,
        )
    })?;
    connection
        .execute(
            "INSERT INTO documents(
               id,source,relative_path,backend_record_id,content_hash,page_count,indexed_at,fetched_at
             ) VALUES('sample-portfolio-workbook','local',?1,'sample:portfolio',?2,1,?3,?3)
             ON CONFLICT(id) DO UPDATE SET relative_path=excluded.relative_path,
               content_hash=excluded.content_hash",
            params![
                format!("sample/portfolio/{workbook_name}"),
                hex::encode(Sha256::digest(&workbook_bytes)),
                Utc::now().timestamp(),
            ],
        )
        .map_err(|error| error.to_string())?;
    connection.execute("INSERT INTO library_files(document_id,title,origin,collection)
            VALUES('sample-portfolio-workbook',?1,'Sample','upload'),
            ('demo-meridian-briefing','Meridian Materials · Fictional briefing','Sample','transcript')
            ON CONFLICT(document_id) DO UPDATE SET title=excluded.title,origin=excluded.origin,collection=excluded.collection",
            [&workbook_name]).map_err(|e|e.to_string())?;
    Ok(())
}

// Render only missing fixtures. A render may include a new creation time,
// so its hash is not a substitute for the bytes already in the workspace.
fn saved_bytes(
    path: &Path,
    render: impl FnOnce() -> Result<Vec<u8>, String>,
) -> Result<Vec<u8>, String> {
    use std::io::Write;
    match path.symlink_metadata() {
        Ok(meta) if meta.is_file() && meta.len() <= 100 * 1024 * 1024 => {
            std::fs::read(path).map_err(|e| e.to_string())
        }
        Ok(_) => Err("Expected a regular sample file under 100 MB.".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let bytes = render()?;
            std::fs::File::create_new(path)
                .and_then(|mut f| f.write_all(&bytes))
                .map_err(|e| e.to_string())?;
            Ok(bytes)
        }
        Err(e) => Err(e.to_string()),
    }
}

fn index_report(
    db: &Connection,
    id: &str,
    relative: &str,
    title: &str,
    bytes: &[u8],
) -> Result<(), String> {
    let digest = hex::encode(Sha256::digest(bytes));
    let key = format!("sample.pdf.index.{id}");
    let unchanged = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM app_metadata WHERE key=?1 AND value=?2)",
            params![key, digest],
            |r| r.get::<_, bool>(0),
        )
        .map_err(|e| e.to_string())?;
    if unchanged {
        return Ok(());
    }
    let pdf = lopdf::Document::load_mem(bytes).map_err(|e| e.to_string())?;
    let pages = pdf.get_pages();
    let mut extracted = Vec::new();
    for &number in pages.keys() {
        if let Ok(text) = pdf.extract_text(&[number])
            && !text.trim().is_empty()
        {
            extracted.push((number, text));
        }
    }
    let persist = || -> rusqlite::Result<()> {
        let tx = db.unchecked_transaction()?;
        tx.execute(
            "UPDATE documents SET relative_path=?2,content_hash=?3,page_count=?4 WHERE id=?1",
            params![id, relative, digest, pages.len()],
        )?;
        tx.execute(
            "INSERT INTO library_files(document_id,title,origin,collection)
            VALUES(?1,?2,'Sample','filing') ON CONFLICT(document_id) DO UPDATE
            SET title=excluded.title,origin=excluded.origin,collection=excluded.collection",
            params![id, title],
        )?;
        tx.execute(
            "DELETE FROM chunks WHERE document_id=?1 AND section='Sample report page'",
            [id],
        )?;
        let first: i64 = tx.query_row(
            "SELECT coalesce(max(ordinal),-1)+1 FROM chunks WHERE document_id=?1",
            [id],
            |r| r.get(0),
        )?;
        for (number, text) in &extracted {
            tx.execute("INSERT INTO chunks(document_id,ordinal,text,page,bbox,section,token_count,content_hash)
                VALUES(?1,?2,?3,?4,'{\"x1\":0,\"y1\":0,\"x2\":1,\"y2\":1}','Sample report page',?5,?6)",
                params![id,first+i64::from(*number)-1,text,number,text.split_whitespace().count(),hex::encode(Sha256::digest(text.as_bytes()))])?;
        }
        tx.execute("DELETE FROM file_insights WHERE document_id=?1", [id])?;
        crate::insights::capture(&tx, id)?;
        tx.execute("INSERT INTO app_metadata(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",params![key,digest])?;
        tx.commit()
    };
    persist().map_err(|e| e.to_string())
}

fn fixture_dataset(
    company: &Company,
    period: &str,
    facts: &BTreeMap<String, String>,
) -> SkillDataset {
    SkillDataset {
        columns: vec![
            DatasetColumn {
                id: "metric".into(),
                label: "Metric".into(),
                unit: None,
            },
            DatasetColumn {
                id: "value".into(),
                label: "Value".into(),
                unit: Some("SAR".into()),
            },
        ],
        rows: facts
            .iter()
            .map(|(metric, value)| {
                vec![
                    CellValue::Text {
                        value: metric.clone(),
                    },
                    CellValue::Exact {
                        value: value.clone(),
                        card_id: None,
                    },
                ]
            })
            .collect(),
        provenance: Vec::new(),
        gaps: Vec::new(),
        charts: Vec::new(),
        computed_at: Utc::now(),
        methodology: format!(
            "Bundled fictional sample filing for {} ({period}); no real company data.",
            company.name
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::database::Database;

    #[test]
    fn bundled_fixture_has_required_sample_shape() {
        let database = Database::open_in_memory().unwrap();
        database
            .with_connection(|connection| {
                seed(connection)?;
                seed(connection)
            })
            .unwrap();
        database
            .with_connection(|connection| {
                let companies: i64 = connection.query_row(
                    "SELECT count(*) FROM entities WHERE json_extract(external_ids,'$.sample')=1",
                    [],
                    |row| row.get(0),
                )?;
                let documents: i64 = connection.query_row(
                    "SELECT count(*) FROM documents WHERE backend_record_id LIKE 'sample:%'",
                    [],
                    |row| row.get(0),
                )?;
                let edges: i64 = connection.query_row(
                    "SELECT count(*) FROM edges WHERE adapter_id='sample-fixture'",
                    [],
                    |row| row.get(0),
                )?;
                let findings: i64 = connection.query_row(
                    "SELECT count(*) FROM findings WHERE detector='sample_integrity'",
                    [],
                    |row| row.get(0),
                )?;
                assert_eq!(companies, 3);
                assert_eq!(documents, 9);
                assert!((12..=20).contains(&edges));
                assert_eq!(findings, 3);
                let note_chunks: i64 = connection.query_row(
                    "SELECT count(*) FROM chunks WHERE document_id='demo-horizon-note' AND page=1",
                    [],
                    |row| row.get(0),
                )?;
                let disagreements: i64 = connection.query_row(
                    "SELECT count(*) FROM disagreements WHERE id='sample-disagreement-revenue-fy2024'",
                    [],
                    |row| row.get(0),
                )?;
                assert_eq!(note_chunks, 1);
                let dangling:usize=connection.query_row(
                    "SELECT count(*) FROM edges e WHERE e.adapter_id IN ('sample-fixture','sample-graph')
                     AND NOT EXISTS(SELECT 1 FROM chunks c WHERE c.document_id=e.source_document_id
                     AND c.page=e.source_page AND instr(c.text,e.verbatim)>0)", [], |r|r.get(0))?;
                assert_eq!(dangling,0);
                assert_eq!(disagreements, 1);
                Ok(())
            })
            .unwrap();
        let findings = crate::runtime::findings::list_for_run(
            &database,
            uuid::Uuid::parse_str("00000000-0000-4000-8000-000000000101").unwrap(),
        )
        .unwrap();
        assert_eq!(findings.len(), 3);
        assert!(
            findings
                .iter()
                .any(|finding| finding.severity == Severity::High)
        );
    }
}
