use crate::ocr_geometry::Line;
use std::path::Path;
use windows::{
    Globalization::Language,
    Graphics::Imaging::{BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat},
    Media::Ocr::OcrEngine,
    Storage::{FileAccessMode, StorageFile},
    Win32::{
        Foundation::RPC_E_CHANGED_MODE,
        Globalization::LocaleNameToLCID,
        Media::Speech::{ISpeechVoice, SVSFIsNotXML, SpVoice},
        System::{
            Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoIncrementMTAUsage},
            WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
        },
    },
    core::{BSTR, HSTRING},
};

#[path = "windows_capture.rs"]
mod region;
pub(crate) use region::capture;

#[path = "windows_selection.rs"]
mod selection;
pub(crate) use selection::selection;
pub use selection::selection_request;

// Balance only successful initializations; a caller-owned STA is already initialized.
fn with_runtime<T>(op: impl FnOnce() -> windows::core::Result<T>) -> Result<T, String> {
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            // SAFETY: this guard is constructed only after RoInitialize succeeded on this thread.
            unsafe { RoUninitialize() }
        }
    }
    // SAFETY: initialization and cleanup happen synchronously on the calling thread.
    let _apartment = match unsafe { RoInitialize(RO_INIT_MULTITHREADED) } {
        Ok(()) => Some(Apartment),
        Err(e) if e.code() == RPC_E_CHANGED_MODE => None,
        Err(e) => return Err(e.to_string()),
    };
    op().map_err(|e| e.to_string())
}

pub(crate) fn recognize(path: &Path, language: &str) -> Result<crate::Observations, String> {
    let first = native_recognize(path, language);
    if let Ok(Some(lines)) = first {
        return Ok((lines, "Windows OCR"));
    }
    super::tesseract::recognize(path, language).or_else(|fallback_error| {
        // Only fall back to a different language after trying both matching engines.
        if matches!(first, Ok(None))
            && !matches!(language, "" | "auto")
            && let Ok(Some(lines)) = native_recognize(path, "auto")
        {
            return Ok((lines, "Windows OCR"));
        }
        let native_error = first.err().unwrap_or_else(|| {
            format!("No Windows OCR language pack available for {language}. Install OCR in Windows language options")
        });
        Err(format!("Windows OCR: {native_error}. Tesseract OCR: {fallback_error}"))
    })
}

fn native_recognize(path: &Path, language: &str) -> Result<Option<Vec<Line>>, String> {
    // windows-rs caches agile WinRT factories for the process. Keep the MTA
    // alive between OCR workers, including early exits for missing languages.
    static OCR_MTA: std::sync::OnceLock<Result<(), String>> = std::sync::OnceLock::new();
    OCR_MTA
        .get_or_init(|| {
            // SAFETY: one process-lifetime reference, independent of each worker's apartment.
            unsafe { CoIncrementMTAUsage() }
                .map(|_| ())
                .map_err(|e| e.to_string())
        })
        .clone()?;
    let absolute = std::path::absolute(path).map_err(|e| e.to_string())?;
    with_runtime(|| {
        let engine = if language == "auto" || language.is_empty() {
            OcrEngine::TryCreateFromUserProfileLanguages()
        } else {
            OcrEngine::TryCreateFromLanguage(&Language::CreateLanguage(&HSTRING::from(language))?)
        };
        let engine = match engine {
            Ok(engine) => engine,
            // A successful HRESULT with a null engine means no matching OCR pack.
            Err(error) if error.code().is_ok() => return Ok(None),
            Err(error) => return Err(error),
        };
        let file =
            StorageFile::GetFileFromPathAsync(&HSTRING::from(absolute.as_os_str()))?.join()?;
        let stream = file.OpenAsync(FileAccessMode::Read)?.join()?;
        let decoder = BitmapDecoder::CreateAsync(&stream)?.join()?;
        let bitmap = decoder
            .GetSoftwareBitmapConvertedAsync(
                BitmapPixelFormat::Bgra8,
                BitmapAlphaMode::Premultiplied,
            )?
            .join()?;
        let lines = engine.RecognizeAsync(&bitmap)?.join()?.Lines()?;
        let width = f64::from(bitmap.PixelWidth()?);
        let height = f64::from(bitmap.PixelHeight()?);
        let mut observations = Vec::new();
        for i in 0..lines.Size()? {
            let line = lines.GetAt(i)?;
            let words = line.Words()?;
            let (mut left, mut top) = (width, height);
            let (mut right, mut bottom) = (0.0f64, 0.0f64);
            for w in 0..words.Size()? {
                let rect = words.GetAt(w)?.BoundingRect()?;
                left = left.min(f64::from(rect.X));
                top = top.min(f64::from(rect.Y));
                right = right.max(f64::from(rect.X + rect.Width));
                bottom = bottom.max(f64::from(rect.Y + rect.Height));
            }
            if right > left && bottom > top {
                observations.push(Line {
                    text: line.Text()?.to_string(),
                    x: left / width,
                    y: 1.0 - bottom / height,
                    width: (right - left) / width,
                    height: (bottom - top) / height,
                });
            }
        }
        Ok(Some(observations))
    })
}
pub(crate) fn speak(text: &str, language: &str) -> Result<(), String> {
    with_runtime(|| {
        // SAFETY: the apartment is initialized; strings and interfaces are live for each call.
        unsafe {
            let speaker: ISpeechVoice = CoCreateInstance(&SpVoice, None, CLSCTX_INPROC_SERVER)?;
            if !language.is_empty() && language != "auto" {
                let locale = LocaleNameToLCID(&HSTRING::from(language), 0);
                let attr = BSTR::from(format!("Language={:x}", locale & 0xffff));
                let voices = speaker.GetVoices(&attr, &BSTR::new())?;
                speaker.putref_Voice(&voices.Item(0)?)?;
            }
            speaker.Speak(&BSTR::from(text), SVSFIsNotXML)?;
            Ok(())
        }
    })
}
