use std::path::Path;

use rusqlite::params;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::{
    contracts::BBox,
    index::{
        database::{Database, DatabaseError},
        embedding::DeterministicLocalEmbedder,
        ingest::{EMBEDDING_DIMENSIONS, Embedder, f32_blob},
    },
    runtime::pdf,
};

/// OCR spans below this confidence remain auditable in `chunks`, but are never
/// returned by the grounding search path.
pub const MIN_GROUNDING_CONFIDENCE: f64 = 0.75;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OcrSpan {
    pub page: u32,
    pub text: String,
    pub bbox: BBox,
    pub confidence: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OcrBackfillSummary {
    pub documents_considered: usize,
    pub documents_indexed: usize,
    pub spans_recorded: usize,
    pub spans_groundable: usize,
    pub failures: Vec<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum OcrError {
    #[error(transparent)]
    Database(#[from] DatabaseError),
    #[error("stored PDF could not be read: {0}")]
    Pdf(String),
    #[error("local OCR failed: {0}")]
    Platform(String),
    #[error("OCR embedding failed: {0}")]
    Embedding(String),
    #[error("OCR embedding had {actual} dimensions; expected {expected}")]
    EmbeddingDimensions { actual: usize, expected: usize },
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error("OCR was cancelled")]
    Cancelled,
    #[error("OCR worker failed: {0}")]
    Worker(String),
}

/// Runs OCR only for cached PDFs that currently have no usable extracted text.
/// The operating-system recognizer and PDF renderer are local-only and do not
/// require a model endpoint or network access.
pub async fn backfill(
    database: &Database,
    app_data_dir: &Path,
    thread_id: Uuid,
    cancellation: &CancellationToken,
) -> Result<OcrBackfillSummary, OcrError> {
    let document_ids = target_documents(database, thread_id)?;
    let mut summary = OcrBackfillSummary {
        documents_considered: document_ids.len(),
        ..OcrBackfillSummary::default()
    };

    for document_id in document_ids {
        if cancellation.is_cancelled() {
            return Err(OcrError::Cancelled);
        }
        let bytes = match pdf::read_bytes(database, app_data_dir, &document_id) {
            Ok(bytes) => bytes,
            Err(error) => {
                summary.failures.push(format!("{document_id}: {error}"));
                continue;
            }
        };
        let worker_cancellation = cancellation.clone();
        let spans =
            match tokio::task::spawn_blocking(move || recognize_pdf(&bytes, &worker_cancellation))
                .await
                .map_err(|error| OcrError::Worker(error.to_string()))?
            {
                Ok(spans) => spans,
                Err(error) => {
                    summary.failures.push(format!("{document_id}: {error}"));
                    continue;
                }
            };
        if spans.is_empty() {
            summary
                .failures
                .push(format!("{document_id}: OCR returned no text spans"));
            continue;
        }
        persist_spans(database, &document_id, &spans)?;
        summary.documents_indexed += 1;
        summary.spans_recorded += spans.len();
        summary.spans_groundable += spans
            .iter()
            .filter(|span| span.confidence >= MIN_GROUNDING_CONFIDENCE)
            .count();
    }
    Ok(summary)
}

fn target_documents(database: &Database, thread_id: Uuid) -> Result<Vec<String>, DatabaseError> {
    database.with_connection(|connection| {
        let mut statement = connection.prepare(
            "SELECT document.id
             FROM documents document
             LEFT JOIN chunks chunk ON chunk.document_id = document.id
             WHERE document.relative_path IS NOT NULL
               AND (document.source = 'local' OR EXISTS (
                 SELECT 1 FROM thread_documents scoped
                 WHERE scoped.thread_id = ?1 AND scoped.document_id = document.id
               ))
             GROUP BY document.id
             HAVING COUNT(chunk.id) = 0
                 OR COALESCE(SUM(LENGTH(TRIM(chunk.text))), 0) = 0
             ORDER BY document.id COLLATE BINARY",
        )?;
        statement
            .query_map([thread_id.to_string()], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()
    })
}

fn persist_spans(
    database: &Database,
    document_id: &str,
    spans: &[OcrSpan],
) -> Result<(), OcrError> {
    let embedder = DeterministicLocalEmbedder;
    let mut prepared = Vec::with_capacity(spans.len());
    for span in spans {
        let vector = embedder.embed(&span.text).map_err(OcrError::Embedding)?;
        if vector.len() != EMBEDDING_DIMENSIONS {
            return Err(OcrError::EmbeddingDimensions {
                actual: vector.len(),
                expected: EMBEDDING_DIMENSIONS,
            });
        }
        prepared.push((
            serde_json::to_string(&span.bbox)?,
            format!(
                "sha256:{}",
                hex::encode(Sha256::digest(span.text.as_bytes()))
            ),
            vector,
        ));
    }

    database.with_connection(|connection| {
        let transaction = connection.transaction()?;
        let old_chunk_ids = {
            let mut statement =
                transaction.prepare("SELECT id FROM chunks WHERE document_id = ?1")?;
            statement
                .query_map([document_id], |row| row.get::<_, i64>(0))?
                .collect::<Result<Vec<_>, _>>()?
        };
        for chunk_id in old_chunk_ids {
            transaction.execute("DELETE FROM chunks_vec WHERE chunk_id = ?1", [chunk_id])?;
        }
        transaction.execute("DELETE FROM chunks WHERE document_id = ?1", [document_id])?;

        for (ordinal, (span, (bbox, content_hash, vector))) in
            spans.iter().zip(prepared.iter()).enumerate()
        {
            transaction.execute(
                "INSERT INTO chunks(
                   document_id, ordinal, text, page, bbox, section, token_count,
                   content_hash, extraction_method, ocr_confidence
                 ) VALUES (?1, ?2, ?3, ?4, ?5, 'OCR page text', NULL, ?6, 'ocr', ?7)",
                params![
                    document_id,
                    ordinal as i64,
                    span.text,
                    span.page,
                    bbox,
                    content_hash,
                    span.confidence,
                ],
            )?;
            let chunk_id = transaction.last_insert_rowid();
            transaction.execute(
                "INSERT INTO chunks_vec(chunk_id, embedding) VALUES (?1, ?2)",
                params![chunk_id, f32_blob(vector)],
            )?;
        }
        transaction.execute(
            "UPDATE documents SET indexed_at = unixepoch(), stale = 0 WHERE id = ?1",
            [document_id],
        )?;
        transaction.execute(
            "INSERT INTO app_metadata(key, value) VALUES ('embedding_model', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [embedder.model_id()],
        )?;
        transaction.commit()?;
        Ok(())
    })?;
    Ok(())
}

fn estimated_confidence(text: &str) -> f64 {
    let characters = text.chars().count().max(1) as f64;
    let suspicious = text
        .chars()
        .filter(|character| {
            character.is_control()
                || *character == '\u{fffd}'
                || (!character.is_alphanumeric()
                    && !character.is_whitespace()
                    && !".,:;!?%()[]{}+-/\\'\"&@#=_".contains(*character))
        })
        .count() as f64;
    let lexical = text
        .chars()
        .filter(|character| character.is_alphanumeric())
        .count() as f64
        / characters;
    (0.96 - suspicious / characters * 0.9 - (0.35 - lexical).max(0.0) * 0.8).clamp(0.0, 0.99)
}

#[cfg(windows)]
fn recognize_pdf(bytes: &[u8], cancellation: &CancellationToken) -> Result<Vec<OcrSpan>, OcrError> {
    use hayro::{
        RenderCache, RenderSettings, hayro_interpret::InterpreterSettings, hayro_syntax::Pdf,
        render, vello_cpu::color::palette::css::WHITE,
    };
    use windows::{
        Graphics::Imaging::BitmapDecoder,
        Media::Ocr::OcrEngine,
        Storage::Streams::{DataWriter, InMemoryRandomAccessStream},
        Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
    };

    struct WinRtApartment;
    impl WinRtApartment {
        fn initialize() -> Result<Self, OcrError> {
            // SAFETY: The OCR worker owns this thread for the duration of the
            // call. The matching `RoUninitialize` runs after all WinRT values
            // have been dropped.
            unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.map_err(platform_error)?;
            Ok(Self)
        }
    }
    impl Drop for WinRtApartment {
        fn drop(&mut self) {
            // SAFETY: Balanced with the successful `RoInitialize` above and
            // called on the same blocking-worker thread.
            unsafe { RoUninitialize() };
        }
    }

    let _apartment = WinRtApartment::initialize()?;
    let document = Pdf::new(bytes.to_vec()).map_err(|error| OcrError::Pdf(format!("{error:?}")))?;
    let engine = OcrEngine::TryCreateFromUserProfileLanguages().map_err(platform_error)?;
    let cache = RenderCache::new();
    let interpreter_settings = InterpreterSettings::default();
    let render_settings = RenderSettings {
        x_scale: 2.0,
        y_scale: 2.0,
        bg_color: WHITE,
        ..RenderSettings::default()
    };
    let mut spans = Vec::new();
    for (page_index, page) in document.pages().iter().enumerate() {
        if cancellation.is_cancelled() {
            return Err(OcrError::Cancelled);
        }
        let (page_width, page_height) = page.render_dimensions();
        let pixmap = render(page, &cache, &interpreter_settings, &render_settings);
        let png = pixmap
            .into_png()
            .map_err(|error| OcrError::Platform(error.to_string()))?;
        let rendered = InMemoryRandomAccessStream::new().map_err(platform_error)?;
        let writer = DataWriter::CreateDataWriter(&rendered).map_err(platform_error)?;
        writer.WriteBytes(&png).map_err(platform_error)?;
        writer
            .StoreAsync()
            .map_err(platform_error)?
            .get()
            .map_err(platform_error)?;
        writer.DetachStream().map_err(platform_error)?;
        rendered.Seek(0).map_err(platform_error)?;
        let decoder = BitmapDecoder::CreateAsync(&rendered)
            .map_err(platform_error)?
            .get()
            .map_err(platform_error)?;
        let bitmap = decoder
            .GetSoftwareBitmapAsync()
            .map_err(platform_error)?
            .get()
            .map_err(platform_error)?;
        let pixel_width = bitmap.PixelWidth().map_err(platform_error)?.max(1) as f64;
        let pixel_height = bitmap.PixelHeight().map_err(platform_error)?.max(1) as f64;
        let result = engine
            .RecognizeAsync(&bitmap)
            .map_err(platform_error)?
            .get()
            .map_err(platform_error)?;
        let lines = result.Lines().map_err(platform_error)?;
        for line_index in 0..lines.Size().map_err(platform_error)? {
            let line = lines.GetAt(line_index).map_err(platform_error)?;
            let text = line.Text().map_err(platform_error)?.to_string();
            let text = text.trim();
            if text.is_empty() {
                continue;
            }
            let words = line.Words().map_err(platform_error)?;
            let mut bounds: Option<(f64, f64, f64, f64)> = None;
            for word_index in 0..words.Size().map_err(platform_error)? {
                let rect = words
                    .GetAt(word_index)
                    .map_err(platform_error)?
                    .BoundingRect()
                    .map_err(platform_error)?;
                let current = (
                    rect.X as f64,
                    rect.Y as f64,
                    (rect.X + rect.Width) as f64,
                    (rect.Y + rect.Height) as f64,
                );
                bounds = Some(bounds.map_or(current, |prior| {
                    (
                        prior.0.min(current.0),
                        prior.1.min(current.1),
                        prior.2.max(current.2),
                        prior.3.max(current.3),
                    )
                }));
            }
            let Some((x1, y1, x2, y2)) = bounds else {
                continue;
            };
            let scale_x = page_width as f64 / pixel_width;
            let scale_y = page_height as f64 / pixel_height;
            spans.push(OcrSpan {
                page: page_index as u32 + 1,
                text: text.to_owned(),
                bbox: BBox {
                    x1: x1 * scale_x,
                    y1: y1 * scale_y,
                    x2: x2 * scale_x,
                    y2: y2 * scale_y,
                },
                confidence: estimated_confidence(text),
            });
        }
    }
    Ok(spans)
}

#[cfg(windows)]
fn platform_error(error: windows::core::Error) -> OcrError {
    OcrError::Platform(error.to_string())
}

#[cfg(not(windows))]
fn recognize_pdf(
    _bytes: &[u8],
    _cancellation: &CancellationToken,
) -> Result<Vec<OcrSpan>, OcrError> {
    Err(OcrError::Platform(
        "the packaged offline OCR backend is currently available on Windows only".into(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn confidence_rejects_corrupted_spans() {
        assert!(estimated_confidence("Revenue was SAR 1,250 million") >= MIN_GROUNDING_CONFIDENCE);
        assert!(estimated_confidence("�������") < MIN_GROUNDING_CONFIDENCE);
    }

    #[test]
    fn persisted_ocr_spans_keep_confidence_and_vectors() {
        let database = Database::open_in_memory().unwrap();
        database
            .with_connection(|connection| {
                connection.execute(
                    "INSERT INTO documents (id, source, content_hash) VALUES ('scan', 'local', 'hash')",
                    [],
                )?;
                Ok(())
            })
            .unwrap();
        persist_spans(
            &database,
            "scan",
            &[OcrSpan {
                page: 2,
                text: "Recognized filing text".into(),
                bbox: BBox {
                    x1: 1.0,
                    y1: 2.0,
                    x2: 3.0,
                    y2: 4.0,
                },
                confidence: 0.91,
            }],
        )
        .unwrap();
        let stored: (String, f64, i64) = database
            .with_connection(|connection| {
                connection.query_row(
                    "SELECT chunk.extraction_method, chunk.ocr_confidence,
                            COUNT(vector.chunk_id)
                     FROM chunks chunk
                     LEFT JOIN chunks_vec vector ON vector.chunk_id = chunk.id
                     WHERE chunk.document_id = 'scan'",
                    [],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
            })
            .unwrap();
        assert_eq!(stored, ("ocr".into(), 0.91, 1));
    }

    #[test]
    fn low_confidence_ocr_spans_are_excluded_from_search() {
        let database = Database::open_in_memory().unwrap();
        database
            .with_connection(|connection| {
                connection.execute(
                    "INSERT INTO documents (id, source, content_hash) VALUES ('scan', 'local', 'hash')",
                    [],
                )?;
                Ok(())
            })
            .unwrap();
        persist_spans(
            &database,
            "scan",
            &[
                OcrSpan {
                    page: 1,
                    text: "Reliable revenue disclosure".into(),
                    bbox: BBox {
                        x1: 1.0,
                        y1: 2.0,
                        x2: 3.0,
                        y2: 4.0,
                    },
                    confidence: 0.94,
                },
                OcrSpan {
                    page: 1,
                    text: "corrupted-identifier-77891".into(),
                    bbox: BBox {
                        x1: 5.0,
                        y1: 6.0,
                        x2: 7.0,
                        y2: 8.0,
                    },
                    confidence: 0.42,
                },
            ],
        )
        .unwrap();
        let query = "corrupted-identifier-77891";
        let vector = DeterministicLocalEmbedder.embed(query).unwrap();
        let hits = crate::index::search::hybrid_search(&database, query, &vector, 10).unwrap();
        assert!(
            hits.iter().all(|hit| hit.text != query),
            "low-confidence OCR text entered the grounding search"
        );
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "requires the Windows offline OCR language pack"]
    fn windows_backend_renders_and_recognizes_a_pdf_page() {
        use printpdf::{
            BuiltinFont, Mm, Op, PdfDocument, PdfFontHandle, PdfPage, PdfSaveOptions, Point, Pt,
            TextItem,
        };

        let page = PdfPage::new(
            Mm(210.0),
            Mm(297.0),
            vec![
                Op::StartTextSection,
                Op::SetTextCursor {
                    pos: Point::new(Mm(20.0), Mm(250.0)),
                },
                Op::SetFont {
                    font: PdfFontHandle::Builtin(BuiltinFont::HelveticaBold),
                    size: Pt(32.0),
                },
                Op::ShowText {
                    items: vec![TextItem::Text("REVENUE 1250".into())],
                },
                Op::EndTextSection,
            ],
        );
        let bytes = PdfDocument::new("OCR fixture")
            .with_pages(vec![page])
            .save(&PdfSaveOptions::default(), &mut Vec::new());
        let spans = recognize_pdf(&bytes, &CancellationToken::new()).unwrap();
        let text = spans
            .iter()
            .map(|span| span.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        assert!(text.contains("REVENUE"), "recognized: {text}");
        assert!(spans.iter().all(|span| span.page == 1));
        assert!(
            spans
                .iter()
                .all(|span| span.bbox.x2 > span.bbox.x1 && span.bbox.y2 > span.bbox.y1)
        );
        // The Windows PDF renderer tears down worker objects asynchronously.
        // Let that cleanup complete before this one-test process exits.
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
}
