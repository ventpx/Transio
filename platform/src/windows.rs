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
            Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
            WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
        },
        UI::Accessibility::{
            CUIAutomation, IUIAutomation, IUIAutomationTextPattern, UIA_TextPatternId,
        },
    },
    core::{BSTR, HSTRING},
};

#[path = "windows_capture.rs"]
mod region;
pub(crate) use region::capture;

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
    native_recognize(path, language)
        .map(|lines| (lines, "Windows OCR"))
        .or_else(|native_error| {
            super::tesseract::recognize(path, language).map_err(|fallback_error| {
                format!("Windows OCR: {native_error}. Tesseract OCR: {fallback_error}")
            })
        })
}

fn native_recognize(path: &Path, language: &str) -> Result<Vec<Line>, String> {
    let absolute = std::path::absolute(path).map_err(|e| e.to_string())?;
    with_runtime(|| {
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
        let engine = if language == "auto" || language.is_empty() {
            OcrEngine::TryCreateFromUserProfileLanguages()
        } else {
            OcrEngine::TryCreateFromLanguage(&Language::CreateLanguage(&HSTRING::from(language))?)
        }
        .map_err(|error| {
            // A successful HRESULT with a null engine means no matching OCR pack.
            if error.code().is_ok() {
                windows::core::Error::new(
                    windows::Win32::Foundation::E_FAIL,
                    format!("No Windows OCR language pack available for {language}. Install OCR in Windows language options"),
                )
            } else {
                error
            }
        })?;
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
        Ok(observations)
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

pub(crate) fn selection() -> Result<String, String> {
    with_runtime(|| {
        // SAFETY: UI Automation objects stay in their calling apartment.
        unsafe {
            let automation: IUIAutomation =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
            let focused = automation.GetFocusedElement()?;
            let pattern: IUIAutomationTextPattern =
                focused.GetCurrentPatternAs(UIA_TextPatternId)?;
            let ranges = pattern.GetSelection()?;
            let strings: windows::core::Result<Vec<_>> = (0..ranges.Length()?)
                .map(|i| Ok(ranges.GetElement(i)?.GetText(-1)?.to_string()))
                .collect();
            Ok(strings?.join("\n"))
        }
    })
}
