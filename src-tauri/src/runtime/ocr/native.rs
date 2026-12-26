//! Windows OCR shared by document scans and approved Excel previews.
use super::{OcrError, platform_error};
use windows::{
    Graphics::Imaging::BitmapDecoder,
    Media::Ocr::{OcrEngine, OcrResult},
    Storage::Streams::{DataWriter, InMemoryRandomAccessStream},
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
};

pub(super) struct WinRtApartment;
impl WinRtApartment {
    pub(super) fn initialize() -> Result<Self, OcrError> {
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

pub(super) fn recognize(engine: &OcrEngine, png: &[u8]) -> Result<(OcrResult, f64, f64), OcrError> {
    let rendered = InMemoryRandomAccessStream::new().map_err(platform_error)?;
    let writer = DataWriter::CreateDataWriter(&rendered).map_err(platform_error)?;
    writer.WriteBytes(png).map_err(platform_error)?;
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
    Ok((result, pixel_width, pixel_height))
}

pub(crate) fn preview_text(png: &[u8]) -> Result<String, OcrError> {
    let _apartment = WinRtApartment::initialize()?;
    let engine = OcrEngine::TryCreateFromUserProfileLanguages().map_err(platform_error)?;
    let (result, _, _) = recognize(&engine, png)?;
    Ok(result.Text().map_err(platform_error)?.to_string())
}
