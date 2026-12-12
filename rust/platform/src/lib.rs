//! Local desktop services. Run blocking platform calls on a worker thread.
use std::path::Path;

mod links;
pub use links::QuickLink;
mod normalizer;
mod qr;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod tesseract;

#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod backend;
#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod backend;
#[cfg(target_os = "windows")]
#[path = "windows.rs"]
mod backend;

/// Recognize an image file on the user's machine. Language is a BCP 47 tag or "auto".
pub fn recognize_image(path: &Path, language: &str) -> Result<String, String> {
    if !path.is_file() {
        return Err(format!("Cannot read image: {}", path.display()));
    }
    let codes = qr::payloads(path);
    let recognized = match backend::recognize(path, language) {
        Ok(text) => text,
        Err(error) if codes.is_empty() => return Err(error),
        Err(_) => String::new(),
    };
    let text = qr::merge(normalizer::normalize(&recognized, language), codes);
    if text.trim().is_empty() {
        return Err("No text was recognized in this image.".into());
    }
    Ok(text)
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
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let path = dir.path().join("selection.png");
    backend::capture(&path)?;
    recognize_image(&path, language)
}

/// Read the active selection provided by the desktop or the focused accessible element.
pub fn selected_text() -> Result<String, String> {
    let text = backend::selection()?;
    if text.trim().is_empty() {
        Err("Select text in a source window first.".into())
    } else {
        Ok(text)
    }
}

/// Extract a query from Easydict's documented deep link and its legacy free-text form.
pub fn query_from_url(input: &str) -> Result<String, String> {
    let (scheme, payload) = input.split_once("://").ok_or("Invalid Easydict link.")?;
    if !scheme.eq_ignore_ascii_case("easydict") {
        return Err("Expected an easydict:// link.".into());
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
        return Err("This Easydict link has no query text.".into());
    }
    Ok(decoded.into_owned())
}

#[cfg(target_os = "macos")]
pub use backend::{apple_translate, system_definition};

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn query_links_accept_encoded_text_and_preserve_literal_plus_signs() {
        assert_eq!(
            query_from_url("easydict://query?text=C%2B%2B%20%26%20Rust").unwrap(),
            "C++ & Rust"
        );
        assert_eq!(
            query_from_url("easydict://hello%2Fworld").unwrap(),
            "hello/world"
        );
    }

    #[test]
    fn settings_links_are_never_dispatched_to_translation_services() {
        for link in [
            "easydict://writeKeyValue?example=fixture",
            "easydict://readValueOfKey?fixture",
            "easydict://resetUserDefaultsData",
            "easydict://saveUserDefaultsDataToDownloadFolder",
            "easydict://unknown?token=fixture",
            "easydict://%77riteKeyValue%3Fexample%3Dfixture",
        ] {
            assert!(query_from_url(link).is_err());
        }
    }
}

mod layout;
pub use layout::{GrowthStage, streaming_viewport};
