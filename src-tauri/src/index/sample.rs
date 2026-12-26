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
        return Ok(());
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

    let note_document = "sample-report-sample-horizon-logistics-FY2024";
    let note_text = "Note 17 records a fictional guarantee from Example Horizon Logistics to Example Cedar Retail. This disclosure exists only in the sample filing note.";
    transaction.execute(
        "INSERT OR IGNORE INTO chunks(
           document_id,ordinal,text,page,bbox,section,token_count,content_hash,
           extraction_method,ocr_confidence
         ) VALUES(?1,0,?2,7,'{}','Related parties',24,?3,'text',NULL)",
        params![
            note_document,
            note_text,
            hex::encode(Sha256::digest(note_text.as_bytes())),
        ],
    )?;
    let chunk_id: i64 = transaction.query_row(
        "SELECT id FROM chunks WHERE document_id=?1 AND ordinal=0",
        [note_document],
        |row| row.get(0),
    )?;
    use crate::index::ingest::Embedder;
    let embedding = crate::index::embedding::DeterministicLocalEmbedder
        .embed(note_text)
        .map_err(rusqlite::Error::InvalidParameterName)?;
    let vector_exists: bool = transaction.query_row(
        "SELECT EXISTS(SELECT 1 FROM chunks_vec WHERE chunk_id=?1)",
        [chunk_id],
        |row| row.get(0),
    )?;
    if !vector_exists {
        transaction.execute(
            "INSERT INTO chunks_vec(chunk_id,embedding) VALUES(?1,?2)",
            params![chunk_id, crate::index::ingest::f32_blob(&embedding)],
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
    for (index, severity) in [Severity::High, Severity::Medium, Severity::Low]
        .into_iter()
        .enumerate()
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
            page: (index + 2) as u32,
            bbox: BBox {
                x1: 0.1,
                y1: 0.1,
                x2: 0.9,
                y2: 0.2,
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
            headline: format!("Fictional {severity_name}-severity review item"),
            rule: "Bundled fictional detector fixture for guided review.".into(),
            entities: vec!["sample-meridian-materials".into()],
            evidence: EvidenceTable {
                columns: vec!["observation".into()],
                first: EvidenceRow {
                    id: format!("sample-evidence-{severity_name}"),
                    cells: BTreeMap::from([(
                        "observation".into(),
                        EvidenceValue {
                            value: format!("Fictional {severity_name} observation"),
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
            "INSERT OR IGNORE INTO findings(
               id,run_id,fingerprint,detector,severity,lifecycle,payload,input_fingerprint
             ) VALUES(?1,'00000000-0000-4000-8000-000000000101',?2,'sample_integrity',?3,
                      'new',?4,?5)",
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
        "INSERT INTO app_metadata(key,value) VALUES(?1,?2)
         ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        params![FIXTURE_KEY, fixture.version.to_string()],
    )?;
    transaction.execute("UPDATE data_epoch SET value=value+1 WHERE id=1", [])?;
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
            let dataset = fixture_dataset(company, period, facts);
            let title = format!("{} — {period} fictional annual report", company.name);
            let bytes = crate::skills::render::render_dataset(ArtifactKind::Pdf, &title, &dataset)?;
            let file_name = format!("{}-{period}-v{}.pdf", company.id, fixture.version);
            let path = filings_dir.join(&file_name);
            if !path.exists() {
                std::fs::write(&path, &bytes).map_err(|error| error.to_string())?;
            }
            let relative = format!("sample/filings/{file_name}");
            connection
                .execute(
                    "UPDATE documents SET relative_path=?2,content_hash=?3
                     WHERE id=?1",
                    params![
                        format!("sample-report-{}-{period}", company.id),
                        relative,
                        hex::encode(Sha256::digest(&bytes)),
                    ],
                )
                .map_err(|error| error.to_string())?;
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
    let workbook_bytes = crate::skills::render::render_dataset(
        ArtifactKind::Xlsx,
        concat!(crate::brand::product_name!(), " fictional sample portfolio"),
        &workbook,
    )?;
    let workbook_name = crate::brand::sample_workbook(fixture.version);
    let workbook_path = portfolio_dir.join(&workbook_name);
    if !workbook_path.exists() {
        std::fs::write(&workbook_path, &workbook_bytes).map_err(|error| error.to_string())?;
    }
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
    Ok(())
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
            .with_connection(|connection| seed(connection))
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
                    "SELECT count(*) FROM chunks WHERE document_id='sample-report-sample-horizon-logistics-FY2024'",
                    [],
                    |row| row.get(0),
                )?;
                let disagreements: i64 = connection.query_row(
                    "SELECT count(*) FROM disagreements WHERE id='sample-disagreement-revenue-fy2024'",
                    [],
                    |row| row.get(0),
                )?;
                assert_eq!(note_chunks, 1);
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
