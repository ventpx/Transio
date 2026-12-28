//! Local desktop services. Run blocking platform calls on a worker thread.
use std::path::Path;

mod browser;
pub use browser::open_in_browser;
#[cfg(any(windows, test))]
mod capture_region;
mod normalizer;
mod ocr;
mod ocr_geometry;
mod qr;
mod tesseract;
mod tsv;
mod vertical;
#[cfg(target_os = "macos")]
mod vision;

#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod backend;
#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod backend;
#[cfg(target_os = "windows")]
#[path = "windows.rs"]
mod backend;
#[cfg(target_os = "windows")]
pub use backend::selection_request;

/// Recognize an image file on the user's machine. Language is a BCP 47 tag or "auto".
pub fn recognize_image(path: &Path, language: &str) -> Result<String, String> {
    recognize_image_with(path, language, true, true)
}

/// Keep original recognition order when merge is off. Punctuation normalization
/// remains separately controllable, and never changes decoded QR payloads.
pub fn recognize_image_with(
    path: &Path,
    language: &str,
    merge: bool,
    normalize: bool,
) -> Result<String, String> {
    recognize_local(path, language, merge, normalize, false).map(|r| r.text)
}

pub use ocr_geometry::Line as OcrLine;
#[derive(Debug)]
pub struct OcrPage {
    pub engine: &'static str,
    pub text: String,
    /// Horizontal bands, columns and text boxes with normalized coordinates.
    pub bands: Vec<Vec<Vec<OcrLine>>>,
    /// Vertical reflow changes the coordinates, so the source overlay is omitted.
    pub reflowed: bool,
}

pub fn preview_image(path: &Path, language: &str) -> Result<OcrPage, String> {
    recognize_local(path, language, true, true, true)
}

type Observations = (Vec<OcrLine>, &'static str);

fn recognize_local(
    path: &Path,
    language: &str,
    merge: bool,
    normalize: bool,
    preview: bool,
) -> Result<OcrPage, String> {
    if !path.is_file() {
        return Err(format!("Cannot read image: {}", path.display()));
    }
    let codes = qr::payloads(path);
    let mut bands = vec![];
    let mut reflowed = false;
    let mut assemble = |lines: Vec<OcrLine>| {
        if preview {
            bands = ocr_geometry::bands(lines.clone());
        }
        ocr::assemble(lines, language, merge)
    };
    let (recognized, engine) = match backend::recognize(path, language) {
        Ok((lines, engine)) => {
            // Fast Latin OCR and Tesseract can return isolated noise from
            // vertically arranged CJK glyphs, even on a well-formed column.
            let retry = merge
                && codes.is_empty()
                && (lines.is_empty() || matches!(engine, "Tesseract" | "Vision Fast"));
            if retry && let Some((rows, actual)) = vertical::retry(path, language, engine)? {
                reflowed = true;
                // The blank padding between synthesized rows separates
                // columns for OCR. It does not denote a paragraph break.
                (assemble(rows).replace("\n\n", "\n"), actual)
            } else {
                (assemble(lines), engine)
            }
        }
        Err(error) if codes.is_empty() => return Err(error),
        Err(_) => (String::new(), "QR"),
    };
    let recognized = if normalize {
        normalizer::normalize(&recognized, language)
    } else {
        recognized
    };
    let text = qr::merge(recognized, codes);
    if text.trim().is_empty() {
        return Err("No text was recognized in this image.".into());
    }
    Ok(OcrPage {
        engine,
        text,
        bands,
        reflowed,
    })
}

/// Speak text locally using an installed system voice.
pub fn speak(text: &str, language: &str) -> Result<(), String> {
    if text.trim().is_empty() {
        return Err("Enter some text to read aloud.".into());
    }
    backend::speak(text, language)
}

#[cfg(unix)]
fn run_with_text(cmd: &mut std::process::Command, text: &str) -> Result<(), String> {
    use std::io::Write;
    use std::process::Stdio;
    let name = cmd.get_program().to_string_lossy().into_owned();
    let mut child = cmd
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{name}: {e}"))?;
    // Closing stdin signals end-of-text. Reap the process even when it closes the pipe early.
    let write = child.stdin.take().unwrap().write_all(text.as_bytes());
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(format!(
            "{name} ({}): {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    write.map_err(|e| e.to_string())
}

/// Let the user choose a region, recognize it locally, then discard the captured image.
pub fn capture_text(language: &str) -> Result<String, String> {
    capture_text_with(language, true, true)
}

/// Capture a region and apply the same layout options as file-based OCR.
pub fn capture_text_with(language: &str, merge: bool, normalize: bool) -> Result<String, String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let path = dir.path().join("selection.png");
    capture_image(&path).map_err(|error| match error {
        CaptureError::Cancelled => "Screen capture cancelled.".to_owned(),
        CaptureError::Failed(message) => message,
    })?;
    recognize_image_with(&path, language, merge, normalize)
}

#[derive(Debug, Clone)]
pub enum CaptureError {
    Cancelled,
    Failed(String),
}

impl From<String> for CaptureError {
    fn from(error: String) -> Self {
        Self::Failed(error)
    }
}

/// Acquire the desktop selection in a fresh application-owned file.
pub fn capture_image(path: &Path) -> Result<(), CaptureError> {
    backend::capture(path)?;
    Ok(())
}

/// Keep permission failures distinct from controls that do not expose a selection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SelectionError {
    AccessibilityRequired,
    Blocked,
    SecureField,
    NoSelection,
    ReadOnly,
    EmptyReplacement,
    SelectionChanged,
    Other(String),
}

impl From<String> for SelectionError {
    fn from(message: String) -> Self {
        Self::Other(message)
    }
}

impl std::fmt::Display for SelectionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::AccessibilityRequired => {
                "Allow Accessibility access for Transio in System Settings."
            }
            Self::Blocked => "Selection is disabled in this app.",
            Self::SecureField => "Cannot read a secure text field.",
            Self::NoSelection => "Select text in a source window first.",
            Self::ReadOnly => "Cannot edit this selection.",
            Self::EmptyReplacement => "Received an empty replacement.",
            Self::SelectionChanged => "Selection changed. No text was replaced.",
            Self::Other(message) => message,
        })
    }
}

/// Read the active selection provided by the desktop or the focused accessible element.
pub fn selected_text() -> Result<String, String> {
    selected_text_excluding(&[]).map_err(|e| e.to_string())
}

/// Skip macOS applications on the automatic selection exclusion list. The actual
/// owner of the focused control is checked before accessing any selected text.
pub fn selected_text_excluding(blocked_bundle_ids: &[String]) -> Result<String, SelectionError> {
    #[cfg(target_os = "macos")]
    let text = backend::selection(blocked_bundle_ids)?;
    #[cfg(not(target_os = "macos"))]
    let text = {
        let _ = blocked_bundle_ids;
        backend::selection()?
    };
    if text.trim().is_empty() {
        Err(SelectionError::NoSelection)
    } else {
        Ok(text)
    }
}

/// Only Transio query links are accepted.
pub fn query_from_url(input: &str) -> Result<String, String> {
    let (scheme, payload) = input.split_once("://").ok_or("Invalid Transio link.")?;
    if !scheme.eq_ignore_ascii_case("transio") {
        return Err("Expected a transio:// link.".into());
    }
    let text = if let Some(text) = payload.strip_prefix("query?text=") {
        text
    } else {
        // The original also has settings actions. Their parameters can contain credentials
        // and must never be interpreted as words to send to a translation provider.
        let action = percent_encoding::percent_decode_str(payload)
            .decode_utf8()
            .map_err(|e| e.to_string())?;
        let name = action.split(['?', '/', '#']).next().unwrap_or_default();
        if action.contains('?')
            || matches!(
                name.to_ascii_lowercase().as_str(),
                "query"
                    | "writekeyvalue"
                    | "readvalueofkey"
                    | "resetuserdefaultsdata"
                    | "saveuserdefaultsdatatodownloadfolder"
            )
        {
            return Err("This action is not a translation query.".into());
        }
        payload
    };
    let decoded = percent_encoding::percent_decode_str(text)
        .decode_utf8()
        .map_err(|e| e.to_string())?;
    if decoded.trim().is_empty() {
        return Err("This link has no query text.".into());
    }
    Ok(decoded.into_owned())
}

#[cfg(target_os = "macos")]
pub use backend::{
    accessibility_allowed, apple_translate, frontmost_bundle_id, request_accessibility,
    screen_recording_allowed, speak_with_voice, system_voices,
};
#[cfg(target_os = "macos")]
mod apple_dictionary;
#[cfg(target_os = "macos")]
mod apple_language;
#[cfg(target_os = "macos")]
mod apple_script;
#[cfg(target_os = "macos")]
mod apple_selection;
#[cfg(target_os = "macos")]
pub use apple_selection::replace_selection;
#[cfg(target_os = "macos")]
mod apple_tags;
#[cfg(target_os = "macos")]
pub use apple_dictionary::{
    AppleDictionaryEntry, apple_dictionary_entries, apple_dictionary_names, system_definition,
};
#[cfg(target_os = "macos")]
pub use apple_language::apple_language;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn query_links_accept_encoded_text_and_preserve_literal_plus_signs() {
        assert_eq!(
            query_from_url("transio://query?text=C%2B%2B%20%26%20Rust").unwrap(),
            "C++ & Rust"
        );
        assert_eq!(
            query_from_url("Transio://query?text=Hello%20%E4%B8%96%E7%95%8C").unwrap(),
            "Hello 世界"
        );
        assert_eq!(
            query_from_url("transio://hello%2Fworld").unwrap(),
            "hello/world"
        );
    }

    #[test]
    fn settings_links_are_never_dispatched_to_translation_services() {
        assert!(query_from_url("other://query?text=hello").is_err());
        for link in [
            "transio://writeKeyValue?example=fixture",
            "transio://readValueOfKey?fixture",
            "transio://resetUserDefaultsData",
            "transio://saveUserDefaultsDataToDownloadFolder",
            "transio://unknown?token=fixture",
            "transio://%77riteKeyValue%3Fexample%3Dfixture",
        ] {
            assert!(query_from_url(link).is_err());
        }
    }
}

mod layout;
pub use layout::{GrowthStage, streaming_viewport};
