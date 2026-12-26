use std::path::{Path, PathBuf};

use chrono::Utc;
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use ts_rs::TS;
use uuid::Uuid;

use crate::{
    contracts::BBox,
    index::{
        database::{Database, DatabaseError},
        embedding::DeterministicLocalEmbedder,
        ingest::{
            ChunkInput, DocumentInput, IngestError, PublishDocument,
            ingest_document_with_publication,
        },
    },
};

const MAX_PDF_BYTES: usize = 100 * 1024 * 1024;
const MAX_TEXT_BYTES: usize = 10 * 1024 * 1024;
const MAX_PAGES: u32 = 10_000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct PdfTextChunk {
    pub page: u32,
    pub text: String,
    pub bbox: BBox,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PdfTableSpan {
    pub source_ordinal: u32,
    pub page: u32,
    pub text: String,
    pub bbox: BBox,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DetectedTableCell {
    pub source_ordinal: u32,
    pub page: u32,
    pub row: u32,
    pub column: u32,
    pub text: String,
    pub bbox: BBox,
}

/// Recover table cells from positioned PDF spans. Rows are clustered by their
/// visual baseline; line spans containing tabs or repeated spaces are split
/// into proportional sub-rectangles. Only rows with at least two cells are
/// returned, preventing ordinary paragraph lines from being mislabeled as a
/// table.
pub fn detect_table_cells(spans: &[PdfTableSpan]) -> Vec<DetectedTableCell> {
    #[derive(Clone)]
    struct Candidate {
        source_ordinal: u32,
        page: u32,
        text: String,
        bbox: BBox,
    }

    let mut candidates = Vec::new();
    for span in spans {
        if span.text.trim().is_empty()
            || !(span.bbox.x2 > span.bbox.x1 && span.bbox.y2 > span.bbox.y1)
        {
            continue;
        }
        let parts = split_table_text(&span.text);
        if parts.len() <= 1 {
            candidates.push(Candidate {
                source_ordinal: span.source_ordinal,
                page: span.page,
                text: span.text.trim().into(),
                bbox: span.bbox.clone(),
            });
            continue;
        }
        let total = span.text.chars().count().max(1) as f64;
        let width = span.bbox.x2 - span.bbox.x1;
        for (start, end, text) in parts {
            candidates.push(Candidate {
                source_ordinal: span.source_ordinal,
                page: span.page,
                text,
                bbox: BBox {
                    x1: span.bbox.x1 + width * start as f64 / total,
                    x2: span.bbox.x1 + width * end as f64 / total,
                    y1: span.bbox.y1,
                    y2: span.bbox.y2,
                },
            });
        }
    }
    candidates.sort_by(|left, right| {
        left.page
            .cmp(&right.page)
            .then_with(|| left.bbox.y1.total_cmp(&right.bbox.y1))
            .then_with(|| left.bbox.x1.total_cmp(&right.bbox.x1))
            .then(left.source_ordinal.cmp(&right.source_ordinal))
    });

    let mut rows = Vec::<(u32, f64, Vec<Candidate>)>::new();
    for candidate in candidates {
        let center = (candidate.bbox.y1 + candidate.bbox.y2) / 2.0;
        let tolerance = ((candidate.bbox.y2 - candidate.bbox.y1) * 0.55).clamp(2.0, 6.0);
        if let Some((_, baseline, cells)) = rows.iter_mut().rev().find(|(page, baseline, _)| {
            *page == candidate.page && (center - *baseline).abs() <= tolerance
        }) {
            *baseline = (*baseline * cells.len() as f64 + center) / (cells.len() as f64 + 1.0);
            cells.push(candidate);
        } else {
            rows.push((candidate.page, center, vec![candidate]));
        }
    }

    let mut page_row = std::collections::BTreeMap::<u32, u32>::new();
    let mut output = Vec::new();
    for (page, _, mut cells) in rows {
        cells.sort_by(|left, right| left.bbox.x1.total_cmp(&right.bbox.x1));
        let mut deduplicated = Vec::<Candidate>::new();
        for cell in cells {
            if deduplicated.last().is_some_and(|previous| {
                previous.text == cell.text
                    && (previous.bbox.x1 - cell.bbox.x1).abs() < 0.5
                    && (previous.bbox.x2 - cell.bbox.x2).abs() < 0.5
            }) {
                continue;
            }
            deduplicated.push(cell);
        }
        if deduplicated.len() < 2 {
            continue;
        }
        let row = page_row.entry(page).or_default();
        *row += 1;
        output.extend(deduplicated.into_iter().enumerate().map(|(column, cell)| {
            DetectedTableCell {
                source_ordinal: cell.source_ordinal,
                page,
                row: *row,
                column: (column + 1) as u32,
                text: cell.text,
                bbox: cell.bbox,
            }
        }));
    }
    output
}

fn split_table_text(value: &str) -> Vec<(usize, usize, String)> {
    let characters = value.chars().collect::<Vec<_>>();
    let mut parts = Vec::new();
    let mut start = 0;
    let mut index = 0;
    while index < characters.len() {
        if characters[index] == '\t' || characters[index] == ' ' {
            let separator_start = index;
            while index < characters.len()
                && (characters[index] == '\t' || characters[index] == ' ')
            {
                index += 1;
            }
            let separator = &characters[separator_start..index];
            if separator.contains(&'\t') || separator.len() >= 2 {
                push_text_part(&characters, start, separator_start, &mut parts);
                start = index;
            }
        } else {
            index += 1;
        }
    }
    push_text_part(&characters, start, characters.len(), &mut parts);
    parts
}

fn push_text_part(
    characters: &[char],
    start: usize,
    end: usize,
    output: &mut Vec<(usize, usize, String)>,
) {
    let mut trimmed_start = start;
    let mut trimmed_end = end;
    while trimmed_start < trimmed_end && characters[trimmed_start].is_whitespace() {
        trimmed_start += 1;
    }
    while trimmed_end > trimmed_start && characters[trimmed_end - 1].is_whitespace() {
        trimmed_end -= 1;
    }
    if trimmed_start < trimmed_end {
        output.push((
            trimmed_start,
            trimmed_end,
            characters[trimmed_start..trimmed_end].iter().collect(),
        ));
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ImportedPdf {
    pub document_id: String,
    pub company_id: String,
    pub page_count: u32,
    pub chunks_indexed: u32,
    pub model_edges_queued: u32,
    pub relationship_extraction_message: String,
}

#[derive(Debug, thiserror::Error)]
pub enum PdfError {
    #[error(transparent)]
    Database(#[from] DatabaseError),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Index(#[from] IngestError),
    #[error("PDF import is invalid: {0}")]
    Invalid(String),
    #[error("document {0} is unavailable on this device")]
    Unavailable(String),
}

pub fn import(
    database: &Database,
    app_data_dir: &Path,
    file_name: &str,
    company_id: &str,
    bytes: &[u8],
    page_count: u32,
    chunks: Vec<PdfTextChunk>,
) -> Result<ImportedPdf, PdfError> {
    import_with_progress(
        database,
        app_data_dir,
        file_name,
        company_id,
        bytes,
        page_count,
        chunks,
        |_, _| {},
    )
}

#[allow(clippy::too_many_arguments)]
pub fn import_with_progress(
    database: &Database,
    app_data_dir: &Path,
    file_name: &str,
    company_id: &str,
    bytes: &[u8],
    page_count: u32,
    chunks: Vec<PdfTextChunk>,
    progress: impl FnMut(usize, usize),
) -> Result<ImportedPdf, PdfError> {
    if file_name.to_ascii_lowercase().ends_with(".docx") {
        if page_count != 0 || !chunks.is_empty() {
            return Err(PdfError::Invalid(
                "DOCX text and page geometry must be extracted by the native importer".into(),
            ));
        }
        return super::docx::import_with_progress(
            database,
            app_data_dir,
            file_name,
            company_id,
            bytes,
            progress,
        );
    }
    import_with_optional_company(
        database,
        app_data_dir,
        file_name,
        Some(company_id),
        bytes,
        page_count,
        chunks,
        progress,
        None,
    )
}

pub fn import_thread_attachment_with_progress(
    database: &Database,
    app_data_dir: &Path,
    file_name: &str,
    bytes: &[u8],
    page_count: u32,
    chunks: Vec<PdfTextChunk>,
    progress: impl FnMut(usize, usize),
) -> Result<ImportedPdf, PdfError> {
    import_with_optional_company(
        database,
        app_data_dir,
        file_name,
        None,
        bytes,
        page_count,
        chunks,
        progress,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn import_with_optional_company(
    database: &Database,
    app_data_dir: &Path,
    file_name: &str,
    company_id: Option<&str>,
    bytes: &[u8],
    page_count: u32,
    chunks: Vec<PdfTextChunk>,
    progress: impl FnMut(usize, usize),
    publish: Option<&PublishDocument<'_>>,
) -> Result<ImportedPdf, PdfError> {
    validate_import(file_name, company_id, bytes, page_count, &chunks)?;
    if let Some(company_id) = company_id {
        let entity_exists = database.with_connection(|connection| {
            connection.query_row(
                "SELECT COUNT(*) FROM entities WHERE id = ?1 AND in_portfolio = 1",
                params![company_id],
                |row| row.get::<_, i64>(0),
            )
        })?;
        if entity_exists != 1 {
            return Err(PdfError::Invalid(
                "company must be an existing portfolio entity".into(),
            ));
        }
    }

    let digest = hex::encode(Sha256::digest(bytes));
    let legacy_document_id = format!(
        "local-pdf:{}",
        Uuid::new_v5(&Uuid::NAMESPACE_URL, digest.as_bytes())
    );
    let legacy_company: Option<Option<String>> = database.with_connection(|c| {
        c.query_row(
            "SELECT company_id FROM documents WHERE id=?1",
            [&legacy_document_id],
            |r| r.get(0),
        )
        .optional()
    })?;
    // Keep existing citation IDs for their original company. Identical files
    // imported for another company need their own searchable document identity.
    let identity =
        serde_json::to_vec(&(company_id, &digest)).map_err(|e| PdfError::Invalid(e.to_string()))?;
    let document_id = if legacy_company.flatten().as_deref() == company_id {
        legacy_document_id
    } else {
        format!(
            "local-pdf:{}",
            Uuid::new_v5(&Uuid::NAMESPACE_URL, &identity)
        )
    };
    let relative_path = PathBuf::from("blobs")
        .join(&digest[..2])
        .join(format!("{digest}.pdf"));
    Database::ensure_relative_path(&relative_path)?;
    let absolute_path = app_data_dir.join(&relative_path);
    if let Some(parent) = absolute_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let created_file = !absolute_path.exists();
    if created_file {
        std::fs::write(&absolute_path, bytes)?;
    } else if std::fs::metadata(&absolute_path)?.len() != bytes.len() as u64
        || std::fs::read(&absolute_path)? != bytes
    {
        return Err(PdfError::Invalid(
            "An existing PDF blob has changed; import was stopped".into(),
        ));
    }

    let document = DocumentInput {
        id: document_id.clone(),
        source: "local".into(),
        company_id: company_id.map(str::to_owned),
        relative_path: Some(relative_path.to_string_lossy().replace('\\', "/")),
        backend_record_id: Some(format!("local:{digest}")),
        raw_content: bytes.to_vec(),
        page_count: Some(page_count),
        fetched_at: Utc::now().timestamp(),
        chunks: chunks
            .iter()
            .map(|chunk| ChunkInput {
                text: chunk.text.clone(),
                page: Some(chunk.page),
                bbox: Some(chunk.bbox.clone()),
                section: Some("PDF page text".into()),
                token_count: None,
            })
            .collect(),
    };
    if let Err(error) = ingest_document_with_publication(
        database,
        &document,
        &DeterministicLocalEmbedder,
        &[],
        progress,
        publish,
    ) {
        if created_file {
            let _ = std::fs::remove_file(&absolute_path);
        }
        return Err(error.into());
    }
    Ok(ImportedPdf {
        document_id,
        company_id: company_id.unwrap_or_default().into(),
        page_count,
        chunks_indexed: chunks.len().try_into().unwrap_or(u32::MAX),
        model_edges_queued: 0,
        relationship_extraction_message:
            "Model-assisted relationship extraction has not run for this import.".into(),
    })
}

pub fn read_bytes(
    database: &Database,
    app_data_dir: &Path,
    document_id: &str,
) -> Result<Vec<u8>, PdfError> {
    let relative_path = database
        .with_connection(|connection| {
            connection.query_row(
                "SELECT relative_path FROM documents WHERE id = ?1",
                params![document_id],
                |row| row.get::<_, Option<String>>(0),
            )
        })?
        .ok_or_else(|| PdfError::Unavailable(document_id.into()))?;
    let relative_path = PathBuf::from(relative_path);
    Database::ensure_relative_path(&relative_path)?;
    let root = app_data_dir.canonicalize()?;
    let path = app_data_dir.join(&relative_path).canonicalize()?;
    if !path.starts_with(&root) {
        return Err(PdfError::Unavailable(document_id.into()));
    }
    let metadata = std::fs::metadata(&path)?;
    if metadata.len() > MAX_PDF_BYTES as u64 {
        return Err(PdfError::Invalid("stored PDF exceeds 100 MB".into()));
    }
    let bytes = std::fs::read(path)?;
    if !bytes.starts_with(b"%PDF-") {
        return Err(PdfError::Invalid("stored file is not a PDF".into()));
    }
    super::docx::verify_view(
        database,
        document_id,
        &relative_path.to_string_lossy(),
        &bytes,
    )?;
    if document_id.starts_with("local-pdf:") {
        let stored_hash: String = database.with_connection(|c| {
            c.query_row(
                "SELECT content_hash FROM documents WHERE id=?1",
                [document_id],
                |r| r.get(0),
            )
        })?;
        if stored_hash != format!("sha256:{}", hex::encode(Sha256::digest(&bytes))) {
            return Err(PdfError::Invalid(
                "Stored PDF hash no longer matches its indexed evidence".into(),
            ));
        }
    }
    Ok(bytes)
}

fn validate_import(
    file_name: &str,
    company_id: Option<&str>,
    bytes: &[u8],
    page_count: u32,
    chunks: &[PdfTextChunk],
) -> Result<(), PdfError> {
    if !file_name.to_ascii_lowercase().ends_with(".pdf")
        || file_name.chars().count() > 255
        || file_name.contains(['\0', '\r', '\n'])
    {
        return Err(PdfError::Invalid("file name must identify a PDF".into()));
    }
    if company_id.is_some_and(|value| value.trim().is_empty() || value.chars().count() > 200) {
        return Err(PdfError::Invalid("company ID is invalid".into()));
    }
    if bytes.is_empty() || bytes.len() > MAX_PDF_BYTES || !bytes.starts_with(b"%PDF-") {
        return Err(PdfError::Invalid(
            "file must be a PDF no larger than 100 MB".into(),
        ));
    }
    if page_count == 0 || page_count > MAX_PAGES || chunks.len() > page_count as usize {
        return Err(PdfError::Invalid("page count is invalid".into()));
    }
    let total_text = chunks.iter().map(|chunk| chunk.text.len()).sum::<usize>();
    if total_text > MAX_TEXT_BYTES
        || chunks.iter().any(|chunk| {
            chunk.page == 0
                || chunk.page > page_count
                || chunk.text.contains('\0')
                || ![chunk.bbox.x1, chunk.bbox.y1, chunk.bbox.x2, chunk.bbox.y2]
                    .iter()
                    .all(|value| value.is_finite())
                || chunk.bbox.x2 < chunk.bbox.x1
                || chunk.bbox.y2 < chunk.bbox.y1
        })
    {
        return Err(PdfError::Invalid("extracted PDF text is invalid".into()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_pdf_keeps_each_company_scope_and_preserves_legacy_citation_ids() {
        let directory = tempfile::tempdir().unwrap();
        let db = Database::open_in_memory().unwrap();
        db.with_connection(|c|c.execute_batch("INSERT INTO entities(id,kind,canonical_name,in_portfolio) VALUES('alpha','company','Alpha',1),('beta','company','Beta',1)")).unwrap();
        let bytes = b"%PDF-1.7\nshared original";
        let chunk = PdfTextChunk {
            page: 1,
            text: "Revenue FY2025 SAR 1200.001 millions".into(),
            bbox: BBox {
                x1: 0.0,
                y1: 0.0,
                x2: 595.0,
                y2: 842.0,
            },
        };
        let alpha = import(
            &db,
            directory.path(),
            "memo.pdf",
            "alpha",
            bytes,
            1,
            vec![chunk.clone()],
        )
        .unwrap();
        let beta = import(
            &db,
            directory.path(),
            "memo.pdf",
            "beta",
            bytes,
            1,
            vec![chunk.clone()],
        )
        .unwrap();
        assert_ne!(alpha.document_id, beta.document_id);
        for imported in [&alpha, &beta] {
            let company: String = db
                .with_connection(|c| {
                    c.query_row(
                        "SELECT company_id FROM documents WHERE id=?1",
                        [&imported.document_id],
                        |r| r.get(0),
                    )
                })
                .unwrap();
            assert_eq!(company, imported.company_id);
            assert_eq!(
                read_bytes(&db, directory.path(), &imported.document_id).unwrap(),
                bytes
            );
        }
        let digest = hex::encode(Sha256::digest(bytes));
        let legacy = format!(
            "local-pdf:{}",
            Uuid::new_v5(&Uuid::NAMESPACE_URL, digest.as_bytes())
        );
        let relative = format!("blobs/{}/{digest}.pdf", &digest[..2]);
        crate::index::ingest::ingest_document(
            &db,
            &DocumentInput {
                id: legacy.clone(),
                source: "local".into(),
                company_id: Some("alpha".into()),
                relative_path: Some(relative.clone()),
                backend_record_id: Some(format!("local:{digest}")),
                raw_content: bytes.to_vec(),
                page_count: Some(1),
                fetched_at: Utc::now().timestamp(),
                chunks: vec![ChunkInput {
                    text: chunk.text.clone(),
                    page: Some(1),
                    bbox: Some(chunk.bbox.clone()),
                    section: None,
                    token_count: None,
                }],
            },
            &DeterministicLocalEmbedder,
        )
        .unwrap();
        assert_eq!(
            import(
                &db,
                directory.path(),
                "memo.pdf",
                "alpha",
                bytes,
                1,
                vec![chunk.clone()]
            )
            .unwrap()
            .document_id,
            legacy
        );
        assert_eq!(
            import(
                &db,
                directory.path(),
                "memo.pdf",
                "beta",
                bytes,
                1,
                vec![chunk.clone()]
            )
            .unwrap()
            .document_id,
            beta.document_id
        );
        std::fs::write(directory.path().join(relative), b"%PDF-altered").unwrap();
        assert!(
            read_bytes(&db, directory.path(), &legacy)
                .unwrap_err()
                .to_string()
                .contains("hash")
        );
        assert!(
            import(
                &db,
                directory.path(),
                "memo.pdf",
                "beta",
                bytes,
                1,
                vec![chunk]
            )
            .unwrap_err()
            .to_string()
            .contains("blob has changed")
        );
    }

    #[test]
    fn imported_pdf_uses_a_relative_content_addressed_path_and_can_be_read() {
        let directory = tempfile::tempdir().unwrap();
        let database = Database::open_in_memory().unwrap();
        database
            .with_connection(|connection| {
                connection.execute(
                    "INSERT INTO entities (id, kind, canonical_name, in_portfolio)
                     VALUES ('alpha', 'company', 'Alpha', 1)",
                    [],
                )?;
                Ok(())
            })
            .unwrap();
        let bytes = b"%PDF-1.7\nfixture";
        let imported = import(
            &database,
            directory.path(),
            "alpha.pdf",
            "alpha",
            bytes,
            1,
            vec![PdfTextChunk {
                page: 1,
                text: "Exact source text".into(),
                bbox: BBox {
                    x1: 0.0,
                    y1: 0.0,
                    x2: 612.0,
                    y2: 792.0,
                },
            }],
        )
        .unwrap();
        assert_eq!(
            read_bytes(&database, directory.path(), &imported.document_id).unwrap(),
            bytes
        );
        let path: String = database
            .with_connection(|connection| {
                connection.query_row(
                    "SELECT relative_path FROM documents WHERE id = ?1",
                    params![imported.document_id],
                    |row| row.get(0),
                )
            })
            .unwrap();
        assert!(Database::ensure_relative_path(Path::new(&path)).is_ok());
        assert_eq!(imported.chunks_indexed, 1);
        let vector_count: i64 = database
            .with_connection(|connection| {
                connection.query_row(
                    "SELECT COUNT(*) FROM chunks_vec vector
                     JOIN chunks chunk ON chunk.id = vector.chunk_id
                     WHERE chunk.document_id = ?1",
                    params![imported.document_id],
                    |row| row.get(0),
                )
            })
            .unwrap();
        assert_eq!(vector_count, 1);
    }

    #[test]
    fn thread_pdf_attachment_can_be_indexed_without_a_portfolio_company() {
        let directory = tempfile::tempdir().unwrap();
        let database = Database::open_in_memory().unwrap();
        let imported = import_thread_attachment_with_progress(
            &database,
            directory.path(),
            "memo.pdf",
            b"%PDF-1.7\nfixture",
            1,
            vec![PdfTextChunk {
                page: 1,
                text: "Attached source text".into(),
                bbox: BBox {
                    x1: 0.0,
                    y1: 0.0,
                    x2: 612.0,
                    y2: 792.0,
                },
            }],
            |_, _| {},
        )
        .unwrap();
        let company_id: Option<String> = database
            .with_connection(|connection| {
                connection.query_row(
                    "SELECT company_id FROM documents WHERE id = ?1",
                    params![imported.document_id],
                    |row| row.get(0),
                )
            })
            .unwrap();
        assert_eq!(company_id, None);
        assert_eq!(imported.chunks_indexed, 1);
    }

    #[test]
    fn geometric_table_detection_splits_cells_and_ignores_paragraph_rows() {
        let cells = detect_table_cells(&[
            PdfTableSpan {
                source_ordinal: 1,
                page: 3,
                text: "Metric    FY2023    FY2024".into(),
                bbox: BBox {
                    x1: 10.0,
                    y1: 20.0,
                    x2: 190.0,
                    y2: 30.0,
                },
            },
            PdfTableSpan {
                source_ordinal: 2,
                page: 3,
                text: "Revenue   100       125".into(),
                bbox: BBox {
                    x1: 10.0,
                    y1: 34.0,
                    x2: 190.0,
                    y2: 44.0,
                },
            },
            PdfTableSpan {
                source_ordinal: 3,
                page: 3,
                text: "This ordinary paragraph has single spaces.".into(),
                bbox: BBox {
                    x1: 10.0,
                    y1: 60.0,
                    x2: 190.0,
                    y2: 70.0,
                },
            },
        ]);
        assert_eq!(cells.len(), 6);
        assert_eq!(cells[0].text, "Metric");
        assert_eq!(cells[2].column, 3);
        assert_eq!(cells[3].row, 2);
        assert!(cells.iter().all(|cell| cell.source_ordinal != 3));
        assert!(
            cells
                .windows(2)
                .all(|pair| { pair[0].row != pair[1].row || pair[0].bbox.x1 <= pair[1].bbox.x1 })
        );
    }
}
