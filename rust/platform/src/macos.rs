use objc2::{AnyThread, rc::autoreleasepool};
use objc2_foundation::{NSArray, NSDictionary, NSURL};
use objc2_vision::{VNImageRequestHandler, VNRecognizeTextRequest, VNRequest};
use std::{path::Path, process::Command};

pub(crate) fn recognize(path: &Path, language: &str) -> Result<String, String> {
    let language = match language {
        "zh-CN" | "zh-SG" => "zh-Hans",
        "zh-TW" | "zh-HK" => "zh-Hant",
        "iw" => "he",
        other => other,
    };
    let url = NSURL::from_file_path(path).ok_or("Cannot make a file URL for this image.")?;
    autoreleasepool(|_| {
        // SAFETY: The request and handler are created, performed and read synchronously on this
        // thread. The NSArray owns its single request for the lifetime of performRequests.
        unsafe {
            let request = VNRecognizeTextRequest::new();
            if language.is_empty() || language == "auto" {
                request.setAutomaticallyDetectsLanguage(true);
            } else {
                let available = request
                    .supportedRecognitionLanguagesAndReturnError()
                    .map_err(|e| e.to_string())?;
                let preferred = available
                    .iter()
                    .find(|s| s.to_string().eq_ignore_ascii_case(language))
                    .or_else(|| {
                        available.iter().find(|s| {
                            !language.starts_with("zh-")
                                && s.to_string().split('-').next() == language.split('-').next()
                        })
                    })
                    .ok_or_else(|| {
                        format!("Vision does not support the requested language: {language}")
                    })?;
                request.setRecognitionLanguages(&NSArray::from_slice(&[&*preferred]));
            }
            let handler = VNImageRequestHandler::initWithURL_options(
                VNImageRequestHandler::alloc(),
                &url,
                &NSDictionary::new(),
            );
            let requests: objc2::rc::Retained<NSArray<VNRequest>> =
                NSArray::from_slice(&[&*request]);
            handler
                .performRequests_error(&requests)
                .map_err(|e| e.to_string())?;
            let mut lines = Vec::new();
            if let Some(observations) = request.results() {
                for observation in observations.iter() {
                    if let Some(candidate) = observation.topCandidates(1).firstObject() {
                        lines.push(candidate.string().to_string());
                    }
                }
            }
            Ok(lines.join("\n"))
        }
    })
}

pub(crate) fn speak(text: &str, language: &str) -> Result<(), String> {
    let mut cmd = Command::new("/usr/bin/say");
    if !language.is_empty() && language != "auto" {
        let list = Command::new("/usr/bin/say")
            .args(["-v", "?"])
            .output()
            .map_err(|e| e.to_string())?;
        let list = String::from_utf8_lossy(&list.stdout);
        let voices: Vec<_> = list
            .lines()
            .filter_map(|line| {
                let entry = line.split('#').next()?.trim();
                let (name, locale) = entry.rsplit_once(char::is_whitespace)?;
                Some((name.trim(), locale.replace('_', "-")))
            })
            .collect();
        let lang = language.split('-').next().unwrap_or(language);
        let voice = voices
            .iter()
            .find(|(_, tag)| tag.eq_ignore_ascii_case(language))
            .or_else(|| {
                voices
                    .iter()
                    .find(|(_, tag)| tag.split('-').next() == Some(lang))
            })
            .ok_or_else(|| format!("No speech voice is installed for {language}."))?;
        cmd.args(["-v", voice.0]);
    }
    // With no text arguments, say reads UTF-8 input from stdin.
    super::run_with_text(&mut cmd, text)
}

pub(crate) fn capture(path: &Path) -> Result<(), String> {
    let status = Command::new("/usr/sbin/screencapture")
        .args(["-i", "-s", "-x", "-t", "png"])
        .arg(path)
        .status()
        .map_err(|e| e.to_string())?;
    if !status.success() || !path.exists() {
        return Err("Screen capture cancelled or screen recording access unavailable.".into());
    }
    Ok(())
}
pub(crate) fn selection() -> Result<String, String> {
    use accessibility::{AXAttribute, AXUIElement};
    use core_foundation::string::CFString;
    let system = AXUIElement::system_wide();
    let focused = system.attribute(&AXAttribute::new(&CFString::from_static_string("AXFocusedUIElement")))
        .map_err(|e| format!("Cannot access the focused control. Allow Accessibility access for Easydict in System Settings. {e}"))?
        .downcast_into::<AXUIElement>().ok_or("The system returned no focused control.")?;
    let text = focused
        .attribute(&AXAttribute::new(&CFString::from_static_string(
            "AXSelectedText",
        )))
        .map_err(|e| format!("The focused control does not provide selected text: {e}"))?
        .downcast_into::<CFString>()
        .ok_or("The focused control did not return a text selection.")?;
    Ok(text.to_string())
}

/// Query the user's active macOS dictionaries using the public Dictionary Services API.
pub fn system_definition(word: &str) -> Result<Option<String>, String> {
    use core_foundation::{
        base::{CFRange, TCFType},
        string::{CFString, CFStringRef},
    };
    #[link(name = "CoreServices", kind = "framework")]
    unsafe extern "C" {
        fn DCSCopyTextDefinition(
            dictionary: *const std::ffi::c_void,
            text: CFStringRef,
            range: CFRange,
        ) -> CFStringRef;
    }
    let value = CFString::new(word.trim());
    if value.char_len() == 0 {
        return Ok(None);
    }
    // SAFETY: range is expressed in the NSString's UTF-16 units. Passing null selects the
    // user's system dictionary set. A non-null Copy result is owned by this call.
    let result = unsafe {
        let raw = DCSCopyTextDefinition(
            std::ptr::null(),
            value.as_concrete_TypeRef(),
            CFRange::init(0, value.char_len()),
        );
        if raw.is_null() {
            return Ok(None);
        }
        CFString::wrap_under_create_rule(raw)
    };
    Ok(Some(result.to_string()))
}

fn shortcut_locale(tag: &str) -> Result<&'static str, String> {
    Ok(match tag {
        "auto" => "auto",
        "zh-Hans" | "zh-CN" | "zh" => "zh_CN",
        "zh-Hant" | "zh-TW" => "zh_TW",
        "en" => "en_US",
        "ja" => "ja_JP",
        "ko" => "ko_KR",
        "fr" => "fr_FR",
        "es" => "es_ES",
        "pt" | "pt-PT" | "pt-BR" => "pt_BR",
        "it" => "it_IT",
        "de" => "de_DE",
        "ru" => "ru_RU",
        "ar" => "ar_AE",
        "th" => "th_TH",
        "pl" => "pl_PL",
        "tr" => "tr_TR",
        "id" => "id_ID",
        "vi" => "vi_VN",
        "nl" => "nl_NL",
        "uk" => "uk_UA",
        "hi" => "hi_IN",
        _ => {
            return Err(format!(
                "The Easydict Apple Translation shortcut does not support {tag}."
            ));
        }
    })
}

/// Run the original Easydict shortcut, passing encoded text as data to the Shortcuts CLI.
pub fn apple_translate(text: &str, source: &str, target: &str) -> Result<String, String> {
    use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
    let query = format!(
        "from={}&text={}&to={}",
        shortcut_locale(source)?,
        utf8_percent_encode(text, NON_ALPHANUMERIC),
        shortcut_locale(target)?
    );
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let input = dir.path().join("query.txt");
    let output = dir.path().join("translation.txt");
    std::fs::write(&input, query).map_err(|e| e.to_string())?;
    let result = Command::new("/usr/bin/shortcuts")
        .args(["run", "Easydict-Translate-V1.2.0", "--input-path"])
        .arg(input)
        .arg("--output-path")
        .arg(&output)
        .args(["--output-type", "public.plain-text"])
        .output()
        .map_err(|e| e.to_string())?;
    if !result.status.success() {
        return Err(format!(
            "Easydict-Translate-V1.2.0: {}",
            String::from_utf8_lossy(&result.stderr).trim()
        ));
    }
    let translation = std::fs::read_to_string(output).map_err(|e| e.to_string())?;
    if translation.trim().is_empty() {
        return Err("Apple Translation returned no text.".into());
    }
    Ok(translation)
}
