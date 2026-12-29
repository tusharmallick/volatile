//! Native `Windows.Media.Ocr` integration for Clipboard OCR.

use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OcrError {
    Unavailable,
    InvalidDimensions,
    Failed(String),
}

/// Returns `true` if a `Windows.Media.Ocr` engine can be created for the user's
/// installed Windows language packs.
pub fn is_ocr_available() -> bool {
    OcrEngine::TryCreateFromUserProfileLanguages().is_ok()
}

/// Runs OCR over a premultiplied/straight BGRA8 pixel buffer using
/// `Windows.Media.Ocr.OcrEngine`.
pub fn recognize_bgra8(bgra: &[u8], width: u32, height: u32) -> Result<String, OcrError> {
    if width == 0 || height == 0 || bgra.len() != (width as usize) * (height as usize) * 4 {
        return Err(OcrError::InvalidDimensions);
    }
    let engine =
        OcrEngine::TryCreateFromUserProfileLanguages().map_err(|_| OcrError::Unavailable)?;

    let writer = DataWriter::new().map_err(|e| OcrError::Failed(e.to_string()))?;
    writer
        .WriteBytes(bgra)
        .map_err(|e| OcrError::Failed(e.to_string()))?;
    let buffer = writer
        .DetachBuffer()
        .map_err(|e| OcrError::Failed(e.to_string()))?;

    let bmp = SoftwareBitmap::CreateCopyFromBuffer(
        &buffer,
        BitmapPixelFormat::Bgra8,
        width as i32,
        height as i32,
    )
    .map_err(|e| OcrError::Failed(e.to_string()))?;

    let result = engine
        .RecognizeAsync(&bmp)
        .map_err(|e| OcrError::Failed(e.to_string()))?
        .join()
        .map_err(|e| OcrError::Failed(e.to_string()))?;

    result
        .Text()
        .map(|s| s.to_string_lossy())
        .map_err(|e| OcrError::Failed(e.to_string()))
}
