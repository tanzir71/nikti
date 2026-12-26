//! Local PP-OCR. One input and one probability output per graph.
//! Load the runtime only from the application distribution. All model
//! files are read into memory after checksum verification. A graph never
//! receives the location of the user's documents or model directory.
use super::{
    OcrError, OcrSpan,
    regions::{self, Rect},
};
use crate::contracts::BBox;
use ort::{session::Session, value::Tensor};
use std::{path::Path, sync::Mutex};
use tokio_util::sync::CancellationToken;

fn failure(error: impl ToString) -> OcrError {
    OcrError::Platform(error.to_string())
}

fn session(dir: &Path, name: &str) -> Result<Session, OcrError> {
    let model =
        crate::model_packs::verified_ocr_file(dir, name, 512 * 1024 * 1024).map_err(failure)?;
    let session = Session::builder()
        .map_err(failure)?
        .with_intra_threads(1)
        .map_err(failure)?
        .with_inter_threads(1)
        .map_err(failure)?
        .commit_from_memory(&model)
        .map_err(failure)?;
    if session.inputs.len() != 1 || session.outputs.len() != 1 {
        return Err(failure(
            "Expected a single PP-OCR input and probability output.",
        ));
    }
    Ok(session)
}

struct Engine {
    detector: Session,
    lines: Session,
    keys: Vec<String>,
}

impl Engine {
    fn open(dir: &Path) -> Result<Self, OcrError> {
        crate::onnx::initialize().map_err(failure)?;
        let dictionary = crate::model_packs::verified_ocr_file(dir, "keys.txt", 4 * 1024 * 1024)
            .map_err(failure)?;
        let keys = std::str::from_utf8(&dictionary)
            .map_err(failure)?
            .trim_start_matches('\u{feff}')
            .lines()
            .map(str::to_owned)
            .collect::<Vec<_>>();
        if keys.is_empty()
            || keys.len() > 65_535
            || keys
                .iter()
                .any(|s| s.is_empty() || s.len() > 128 || s.chars().any(char::is_control))
        {
            return Err(failure("Invalid PP-OCR character dictionary."));
        }
        Ok(Self {
            detector: session(dir, "det.onnx")?,
            lines: session(dir, "rec.onnx")?,
            keys,
        })
    }

    fn detect(&mut self, page: &Page) -> Result<Vec<Rect>, OcrError> {
        let scale = (1536. / page.w.max(page.h) as f64).min(1.);
        let dimension = |n: usize| ((n as f64 * scale / 32.).round() as usize).max(1) * 32;
        let (w, h) = (dimension(page.w), dimension(page.h));
        let rect = Rect {
            x: 0,
            y: 0,
            right: page.w,
            bottom: page.h,
        };
        let input = page.tensor(rect, w, h, w, true)?;
        let outputs = self.detector.run(ort::inputs![input]).map_err(failure)?;
        let (shape, map) = outputs[0].try_extract_tensor::<f32>().map_err(failure)?;
        if &shape[..] != [1, 1, h as i64, w as i64] {
            return Err(failure(
                "Expected a PP-OCR detector with a full resolution DB map.",
            ));
        }
        Ok(regions::boxes(map, w, h)?
            .into_iter()
            .map(|r| {
                r.scale(
                    page.w as f64 / w as f64,
                    page.h as f64 / h as f64,
                    page.w,
                    page.h,
                )
            })
            .collect())
    }

    fn read(&mut self, page: &Page, area: Rect) -> Result<(String, f64), OcrError> {
        let width = (48 * area.width()).div_ceil(area.height());
        if width > 3072 {
            return Err(failure("This line is too wide for the local OCR model."));
        }
        let padded = width.max(320).next_multiple_of(32);
        let input = page.tensor(area, width, 48, padded, false)?;
        let outputs = self.lines.run(ort::inputs![input]).map_err(failure)?;
        let (shape, scores) = outputs[0].try_extract_tensor::<f32>().map_err(failure)?;
        let [1, steps, classes] = shape[..] else {
            return Err(failure("Expected a PP-OCR CTC character sequence."));
        };
        if steps <= 0 || classes <= 1 || steps > 4096 {
            return Err(failure("Unexpected recognition output dimensions."));
        }
        regions::decode(scores, classes as usize, &self.keys)
    }
}

struct Page<'a> {
    w: usize,
    h: usize,
    rgba: &'a [u8],
}

impl Page<'_> {
    // Bilinear resampling of Hayro's opaque, white-backed RGBA raster into
    // planar BGR. DB and CTC exports use different normalization conventions.
    fn tensor(
        &self,
        area: Rect,
        w: usize,
        h: usize,
        stride: usize,
        detector: bool,
    ) -> Result<Tensor<f32>, OcrError> {
        let plane = stride * h;
        let mut data = vec![0f32; 3 * plane];
        let axis = |i: usize, n: usize, first: usize, len: usize| {
            let at = ((i as f32 + 0.5) * len as f32 / n as f32 - 0.5).clamp(0., (len - 1) as f32);
            (
                first + at as usize,
                first + (at as usize + 1).min(len - 1),
                at.fract(),
            )
        };
        for y in 0..h {
            let (y0, y1, v) = axis(y, h, area.y, area.height());
            for x in 0..w {
                let (x0, x1, u) = axis(x, w, area.x, area.width());
                for c in 0..3 {
                    let sample =
                        |ix: usize, iy: usize| self.rgba[(iy * self.w + ix) * 4 + 2 - c] as f32;
                    let row = |iy| sample(x0, iy) * (1. - u) + sample(x1, iy) * u;
                    let value = (row(y0) * (1. - v) + row(y1) * v) / 255.;
                    data[c * plane + y * stride + x] = if detector {
                        (value - [0.485, 0.456, 0.406][c]) / [0.229, 0.224, 0.225][c]
                    } else {
                        value * 2. - 1.
                    };
                }
            }
        }
        Tensor::from_array(([1usize, 3, h, stride], data)).map_err(failure)
    }
}

pub(super) fn validate(dir: &Path) -> Result<(), OcrError> {
    let mut engine = Engine::open(dir)?;
    let white = vec![255u8; 384 * 64 * 4];
    let page = Page {
        w: 384,
        h: 64,
        rgba: &white,
    };
    engine.detect(&page)?;
    // Exercise both narrow and wide line shapes. Reject fixed-width graphs
    // at install time instead of truncating amounts in long table cells.
    for right in [256, 384] {
        engine.read(
            &page,
            Rect {
                x: 0,
                y: 0,
                right,
                bottom: 48,
            },
        )?;
    }
    Ok(())
}

pub(super) fn recognize(
    dir: &Path,
    bytes: &[u8],
    cancel: &CancellationToken,
) -> Result<Vec<OcrSpan>, OcrError> {
    use hayro::{
        RenderCache, RenderSettings, hayro_interpret::InterpreterSettings, hayro_syntax::Pdf,
        render, vello_cpu::color::palette::css::WHITE,
    };
    static LOCAL: Mutex<Option<Engine>> = Mutex::new(None);
    let cancelled = || {
        if cancel.is_cancelled() {
            Err(OcrError::Cancelled)
        } else {
            Ok(())
        }
    };
    cancelled()?;
    let document = Pdf::new(bytes.to_vec()).map_err(|e| OcrError::Pdf(format!("{e:?}")))?;
    let cache = RenderCache::new();
    let interpreter = InterpreterSettings::default();
    let mut spans = Vec::new();
    let mut chars = 0;
    let mut slot = LOCAL
        .lock()
        .map_err(|_| failure("Restart the application to reset OCR."))?;
    cancelled()?;
    if slot.is_none() {
        *slot = Some(Engine::open(dir)?);
    }
    let engine = slot
        .as_mut()
        .ok_or_else(|| failure("Cannot initialize OCR."))?;
    for (index, page) in document.pages().iter().enumerate() {
        cancelled()?;
        let (pw, ph) = page.render_dimensions();
        let (pw, ph) = (pw as f64, ph as f64);
        if !(pw.is_finite() && ph.is_finite())
            || pw < 1.
            || ph < 1.
            || pw.max(ph) / pw.min(ph) > 100.
        {
            return Err(failure("Invalid page size for OCR."));
        }
        let scale = (2560. / pw.max(ph)).min(2.5) as f32;
        let settings = RenderSettings {
            x_scale: scale,
            y_scale: scale,
            bg_color: WHITE,
            ..RenderSettings::default()
        };
        let raster = render(page, &cache, &interpreter, &settings);
        let image = Page {
            w: usize::from(raster.width()),
            h: usize::from(raster.height()),
            rgba: raster.data_as_u8_slice(),
        };
        if image.w == 0 || image.h == 0 {
            return Err(failure("Could not render a PDF page."));
        }
        let (sx, sy) = (pw / image.w as f64, ph / image.h as f64);
        for area in engine.detect(&image)? {
            cancelled()?;
            let (text, score) = engine.read(&image, area)?;
            if text.is_empty() {
                continue;
            }
            chars += text.len();
            if spans.len() >= 50_000 || chars > 10 * 1024 * 1024 {
                return Err(failure("Recognized text exceeds the per-document limit."));
            }
            spans.push(OcrSpan {
                page: index as u32 + 1,
                confidence: score.min(super::estimated_confidence(&text)),
                text,
                bbox: BBox {
                    x1: area.x as f64 * sx,
                    y1: area.y as f64 * sy,
                    x2: area.right as f64 * sx,
                    y2: area.bottom as f64 * sy,
                },
            });
        }
    }
    cancelled()?;
    Ok(spans)
}
