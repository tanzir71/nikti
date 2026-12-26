use super::*;
use crate::runtime::pdf;
use serde_json::json;
use std::io::Cursor;

fn archive(xml: &str, extra: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (path, content) in [
        ("[Content_Types].xml", b"<Types/>".as_slice()),
        ("word/document.xml", xml.as_bytes()),
    ]
    .into_iter()
    .chain(extra.iter().copied())
    {
        zip.start_file(path, options).unwrap();
        zip.write_all(content).unwrap();
    }
    zip.finish().unwrap().into_inner()
}
fn document(body: &str) -> String {
    format!(
        r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}</w:body></w:document>"#
    )
}
fn fixture() -> Vec<u8> {
    archive(
        &document(
            "<w:p><w:r><w:t>Revenue FY2025 SAR 1,200.</w:t></w:r><w:r><w:t>001 millions</w:t></w:r></w:p>",
        ),
        &[],
    )
}
fn database() -> Database {
    let db = Database::open_in_memory().unwrap();
    db.with_connection(|c|c.execute_batch("INSERT INTO entities(id,kind,canonical_name,in_portfolio) VALUES('alpha','company','Alpha',1),('beta','company','Beta',1)")).unwrap();
    db
}

#[test]
fn ooxml_preserves_run_joins_unicode_entities_and_reports_uninterpreted_content() {
    let xml = document(
        "<w:tbl><w:tr><w:tc><w:p><w:r><w:t>Revenue 1,200.</w:t></w:r><w:r><w:t>001 &amp; &#x0661; العربية</w:t><w:tab/><w:t><![CDATA[<saved>]]></w:t></w:r><w:del><w:r><w:delText>999</w:delText></w:r></w:del><w:ins><w:r><w:t> inserted</w:t></w:r></w:ins><w:fldSimple><w:r><w:t> saved field</w:t></w:r></w:fldSimple><w:altChunk/></w:p></w:tc></w:tr></w:tbl>",
    );
    let bytes = archive(&xml, &[("word/media/image.png", b"not interpreted")]);
    let text = read::extract(&bytes).unwrap();
    assert_eq!(
        text.paragraphs,
        ["Revenue 1,200.001 & ١ العربية\t<saved> inserted saved field"]
    );
    assert!(text.gaps.iter().any(|g| g.contains("Tracked revisions")));
    assert!(text.gaps.iter().any(|g| g.contains("Table cell")));
    assert!(text.gaps.iter().any(|g| g.contains("Field results")));
    assert!(text.gaps.iter().any(|g| g.contains("Embedded images")));
}

#[test]
fn docx_rejects_expansion_macros_doctypes_and_paths_before_storage() {
    let plain = document("<w:p><w:r><w:t>source</w:t></w:r></w:p>");
    for (bytes, expected) in [
        (
            archive(&plain, &[("word/vbaProject.bin", b"macro")]),
            "Macro-enabled",
        ),
        (
            archive(&plain, &[("../escape.txt", b"escape")]),
            "unsafe archive path",
        ),
        (
            archive(
                &format!("<!DOCTYPE document [<!ENTITY evil 'source'>]>{plain}"),
                &[],
            ),
            "document types",
        ),
        (
            archive(
                &document(&format!(
                    "<w:p><w:r><w:t>{}</w:t></w:r></w:p>",
                    "0".repeat(65_537)
                )),
                &[],
            ),
            "64 KB",
        ),
        (
            archive(&document(&" ".repeat(8 * 1024 * 1024)), &[]),
            "8 MB",
        ),
        (archive(&document("<w:p>"), &[]), "XML"),
        (archive(&document("<w:p/>"), &[]), "no readable text"),
    ] {
        let error = read::extract(&bytes)
            .err()
            .expect("invalid evidence must be rejected");
        assert!(error.contains(expected), "{error}");
    }
}

#[test]
fn docx_import_keeps_original_hash_idempotence_company_scope_and_tamper_guards() {
    let directory = tempfile::tempdir().unwrap();
    let db = database();
    let bytes = fixture();
    let imported = pdf::import(
        &db,
        directory.path(),
        "memo.DOCX",
        "alpha",
        &bytes,
        0,
        vec![],
    )
    .unwrap();
    assert_eq!(imported.page_count, 1);
    assert!(
        imported
            .relationship_extraction_message
            .contains("not the original Word layout")
    );
    let id = &imported.document_id;
    assert_eq!(read_original(&db, directory.path(), id).unwrap().1, bytes);
    let source = source(&db, id).unwrap().unwrap();
    assert_eq!(source.original_hash, hash(&bytes));
    assert_eq!(
        pdf::import(
            &db,
            directory.path(),
            "renamed.docx",
            "alpha",
            &bytes,
            0,
            vec![]
        )
        .unwrap()
        .document_id,
        *id
    );
    let other = pdf::import(
        &db,
        directory.path(),
        "memo.docx",
        "beta",
        &bytes,
        0,
        vec![],
    )
    .unwrap();
    assert_ne!(other.document_id, *id);
    let rows: Vec<(String,String)> = db.with_connection(|c|c.prepare("SELECT company_id,text FROM documents JOIN chunks ON chunks.document_id=documents.id ORDER BY company_id")?.query_map([],|r|Ok((r.get(0)?,r.get(1)?)))?.collect()).unwrap();
    assert_eq!(
        rows,
        vec![
            (
                "alpha".into(),
                "Revenue FY2025 SAR 1,200.001 millions".into()
            ),
            (
                "beta".into(),
                "Revenue FY2025 SAR 1,200.001 millions".into()
            )
        ]
    );
    let rendered = pdf::read_bytes(&db, directory.path(), id).unwrap();
    let parsed = printpdf::PdfDocument::parse(
        &rendered,
        &printpdf::PdfParseOptions::default(),
        &mut vec![],
    )
    .unwrap();
    assert_eq!(parsed.pages.len(), 1);
    assert!(
        parsed
            .extract_text()
            .concat()
            .join(" ")
            .contains("1,200.001")
    );
    std::fs::write(directory.path().join(&source.view_path), b"%PDF-altered").unwrap();
    assert!(
        pdf::read_bytes(&db, directory.path(), id)
            .unwrap_err()
            .to_string()
            .contains("hash")
    );
    std::fs::write(directory.path().join(&source.original_path), b"altered").unwrap();
    assert!(
        read_original(&db, directory.path(), id)
            .unwrap_err()
            .to_string()
            .contains("hash")
    );
}

#[test]
fn docx_page_slices_reconstruct_exact_source_and_bboxes_stay_inside_view() {
    let paragraph = format!(
        "{}\n{}",
        "Revenue FY2025 SAR 1,200.001 millions. ".repeat(150),
        "W".repeat(400)
    );
    let view = render::render(&[paragraph.clone()]).unwrap();
    assert!(view.page_count > 1);
    assert_eq!(
        view.chunks
            .iter()
            .map(|c| c.text.as_str())
            .collect::<String>(),
        paragraph
    );
    for chunk in &view.chunks {
        assert!(chunk.page >= 1 && chunk.page <= view.page_count);
        assert!(
            chunk.bbox.x1 >= 0.0
                && chunk.bbox.x2 <= 596.0
                && chunk.bbox.y1 > 40.0
                && chunk.bbox.y2 < 842.0
        );
    }
}

#[test]
fn docx_index_and_provenance_rollback_together_when_metadata_cannot_be_saved() {
    let directory = tempfile::tempdir().unwrap();
    let db = database();
    db.with_connection(|c|c.execute_batch("CREATE TRIGGER reject_docx BEFORE INSERT ON app_metadata WHEN NEW.key LIKE 'docx_source:%' BEGIN SELECT RAISE(ABORT,'fixture metadata failure'); END")).unwrap();
    let error = pdf::import(
        &db,
        directory.path(),
        "memo.docx",
        "alpha",
        &fixture(),
        0,
        vec![],
    )
    .unwrap_err();
    assert!(error.to_string().contains("fixture metadata failure"));
    let count: i64 = db
        .with_connection(|c| c.query_row("SELECT COUNT(*) FROM documents", [], |r| r.get(0)))
        .unwrap();
    assert_eq!(count, 0);
    for prefix in std::fs::read_dir(directory.path().join("blobs")).unwrap() {
        assert_eq!(
            std::fs::read_dir(prefix.unwrap().path()).unwrap().count(),
            0
        );
    }
}

#[tokio::test]
async fn docx_verify_uses_bounded_native_extraction_exact_comparison_and_both_citations() {
    use crate::{
        llm::preflight::{InferenceManager, InferenceState},
        models::store,
        runtime::{claim_extraction, integrity_terminal, terminal::TerminalCommand},
        sources::connector,
        test_http::{self, FixtureResponse},
    };
    let directory = tempfile::tempdir().unwrap();
    let db = database();
    let imported = pdf::import(
        &db,
        directory.path(),
        "memo.docx",
        "alpha",
        &fixture(),
        0,
        vec![],
    )
    .unwrap();
    let cancel = tokio_util::sync::CancellationToken::new();
    let disabled = InferenceManager::from_values(|_| None);
    let message =
        claim_extraction::extract_document(&db, &disabled, &imported.document_id, &cancel)
            .await
            .unwrap();
    assert!(message.contains("not checked"));

    let (url, endpoint) = test_http::server(6, move |_, recorded| {
            let request: serde_json::Value = if recorded.body.is_empty() {
                json!({})
            } else {
                serde_json::from_slice(&recorded.body).unwrap()
            };
            let payload = if recorded.body.is_empty() {
                json!({"data":[{"id":"fixture","context_length":8192}]})
            } else if let Some(name) = request
                .pointer("/tools/0/function/name")
                .and_then(|n| n.as_str())
            {
                let arguments = if name == "locate_claim" {
                    json!({"label":"Revenue","period":"FY2025","value":"1,200.001","unit":"SAR","scale":"millions","quote":"Revenue FY2025 SAR 1,200.001 millions"})
                } else {
                    json!({"supported":true})
                };
                json!({"model":"fixture","choices":[{"message":{"content":null,"tool_calls":[{"function":{"name":name,"arguments":arguments.to_string()}}]}}]})
            } else {
                json!({"model":"fixture","choices":[{"message":{"content":"{\"supported\":true}"}}]})
            };
            FixtureResponse::new(200, payload.to_string())
                .header("content-type", "application/json")
        })
        .await;
    let base = format!("{url}/v1");
    let inference = InferenceManager::from_values(|key| match key {
        crate::setting_name!("LLM_BASE_URL") => Some(base.clone()),
        crate::setting_name!("LLM_MODEL") => Some("fixture".into()),
        _ => None,
    });
    let status = inference.refresh(&db).await;
    assert_eq!(status.state, InferenceState::Ready, "{}", status.message);
    let probes = db
        .with_connection(|connection| {
            connection.query_row(
                "SELECT COUNT(*) FROM egress_log
             WHERE call_site='provider_preflight' AND provider='local' AND outcome='completed'",
                [],
                |row| row.get::<_, i64>(0),
            )
        })
        .unwrap();
    assert_eq!(
        probes, 5,
        "each local preflight request must have its own receipt"
    );
    let message =
        claim_extraction::extract_document(&db, &inference, &imported.document_id, &cancel)
            .await
            .unwrap();
    assert!(message.contains("1 validated claim spans"), "{message}");
    let requests = endpoint.finish().await;
    let request: serde_json::Value = serde_json::from_slice(&requests[5].body).unwrap();
    assert_eq!(request["tools"].as_array().unwrap().len(), 1);
    assert_eq!(request["max_tokens"], 512);
    assert_eq!(request["temperature"], 0.0);
    assert_eq!(request["seed"], 42);
    assert!(
        request["messages"][1]["content"]
            .as_str()
            .unwrap()
            .contains("1,200.001")
    );
    // A second extraction must use the validated cache after the endpoint closes.
    assert!(
        claim_extraction::extract_document(&db, &inference, &imported.document_id, &cancel)
            .await
            .unwrap()
            .contains("1 validated claim spans")
    );

    let raw = connector::fixture(
        b"independent financial source",
        "https://example.test/statement",
    );
    let mut fact = connector::claim(
        "local_pdf",
        "alpha".into(),
        "income_statement.revenue",
        "FY2025".into(),
        "1200.003".into(),
        "SAR".into(),
        Some("SAR".into()),
        "independent-record".into(),
        raw.fetched_at,
        raw.fetched_at,
        &raw,
        Default::default(),
    );
    fact.scale = Some(6);
    db.with_connection(|c| {
        c.execute("INSERT INTO documents(id,source,company_id,content_hash,fetched_at) VALUES(?1,'local','alpha',?2,?3)",rusqlite::params![fact.citation.document_id,hash(&raw.bytes),raw.fetched_at.timestamp()])?;
        store::persist_claim(c, &fact)
    })
        .unwrap();
    let result = integrity_terminal::query(
        &db,
        "alpha",
        &TerminalCommand::Verify {
            document: imported.document_id.clone(),
        },
    )
    .unwrap();
    let (index, row) = result
        .rows
        .iter()
        .enumerate()
        .find(|(_, r)| r["verdict"] == "contradicted")
        .expect("exact difference must be contradicted");
    assert_eq!(row["observed"], "1,200.001");
    assert_eq!(row["expected"], "1200.003");
    assert_eq!(row["delta"], "-0.002");
    assert_eq!(result.row_citations[index].len(), 2);
    assert_eq!(
        result.row_citations[index][0].document_id,
        imported.document_id
    );
    assert_eq!(result.row_citations[index][1], fact.citation);
    let details =
        crate::commands::inspect_citation(&db, &result.row_citations[index][0], false).unwrap();
    assert!(details.pdf_available);
    assert!(details.preview_note.unwrap().contains("reflowed text"));
    assert!(result.rows.iter().any(|r| r["verdict"] == "not_checked"
        && r["not_checked_reason"].contains("original Word layout")));
}
