use crate::{apple_tags, ocr_geometry::Line};
use objc2::{AnyThread, rc::autoreleasepool};
use objc2_foundation::{NSArray, NSDictionary, NSLocale, NSURL};
use objc2_vision::{VNImageRequestHandler, VNRecognizeTextRequest, VNRequest};
use std::{path::Path, process::Command};

fn picker_tag(tag: &str) -> &str {
    if tag.starts_with("zh-Hant") || matches!(tag, "zh-TW" | "zh-HK") {
        return "zh-TW";
    }
    if tag.starts_with("zh-Hans") || matches!(tag, "zh" | "zh-CN" | "zh-SG") {
        return "zh-CN";
    }
    match tag {
        "pt-BR" => "pt",
        "pt-PT" => tag,
        "he" => "iw",
        _ => tag.split('-').next().unwrap_or(tag),
    }
}

pub(crate) fn recognize(path: &Path, language: &str) -> Result<crate::Observations, String> {
    use crate::vision::{ACCURATE, DEADLINE, FAST};
    let attempt = |slot: &'static crate::vision::Slot, fast| {
        let path = path.to_owned();
        let language = language.to_owned();
        slot.run(DEADLINE, move || recognize_once(&path, &language, fast))
    };
    // The first accurate model load may hold a process-wide Vision lock,
    // including a later fast request. On cold start only, prepare a fast
    // result first. A successful accurate pass always has priority.
    use std::sync::atomic::{AtomicBool, Ordering};
    static WARM: AtomicBool = AtomicBool::new(false);
    let standby = (!WARM.load(Ordering::Relaxed)).then(|| attempt(&FAST, true));
    if let Ok(lines) = attempt(&ACCURATE, false) {
        WARM.store(true, Ordering::Relaxed);
        return Ok((lines, "Vision"));
    }
    // Vision Fast is limited to Latin scripts. Prefer a local language
    // pack for other scripts, and never contact a remote OCR provider.
    let fast = standby.unwrap_or_else(|| attempt(&FAST, true));
    if matches!(
        picker_tag(language),
        "en" | "fr" | "de" | "it" | "es" | "pt" | "pt-PT"
    ) && let Ok(lines) = &fast
        && !lines.is_empty()
    {
        return Ok((lines.clone(), "Vision Fast"));
    }
    match crate::tesseract::recognize(path, language) {
        Ok(result) => Ok(result),
        Err(_) => fast.map(|lines| (lines, "Vision Fast")),
    }
}

fn recognize_once(path: &Path, language: &str, fast: bool) -> Result<Vec<Line>, String> {
    let language = picker_tag(language);
    let url = NSURL::from_file_path(path).ok_or("Cannot make a file URL for this image.")?;
    autoreleasepool(|_| {
        // SAFETY: The request and handler are created, performed and read synchronously on this
        // thread. The NSArray owns its single request for the lifetime of performRequests.
        unsafe {
            let request = VNRecognizeTextRequest::new();
            if fast {
                request.setRecognitionLevel(objc2_vision::VNRequestTextRecognitionLevel::Fast);
            }
            request.setUsesLanguageCorrection(true);
            // Fetching the full language list can itself block behind a
            // stalled accurate model. The fast request uses Vision defaults.
            if !fast {
                let available = request
                    .supportedRecognitionLanguagesAndReturnError()
                    .map_err(|e| e.to_string())?;
                let preferences = NSLocale::preferredLanguages()
                    .iter()
                    .map(|s| picker_tag(&s.to_string()).to_owned())
                    .collect::<Vec<_>>();
                // Preserve the original multilingual ordering. Retain only supported
                // identifiers and send duplicate Chinese variants to Vision once.
                let ordered = apple_tags::vision(language, &preferences, true);
                let mut identifiers = Vec::new();
                for tag in ordered {
                    if let Some(supported) = available
                        .iter()
                        .find(|s| s.to_string().eq_ignore_ascii_case(tag))
                        && !identifiers.contains(&supported)
                    {
                        identifiers.push(supported);
                    }
                }
                let valid = identifiers.iter().any(|s| {
                    let tag = s.to_string();
                    picker_tag(&tag) == language
                        || (language == "lzh" && tag == "zh-Hans")
                        || (language == "pt-PT" && tag == "pt-BR")
                });
                // A fixed source language needs its own model and English.
                // Loading every optional model can block the fast fallback too.
                if valid && language != "auto" {
                    identifiers.retain(|s| {
                        let tag = s.to_string();
                        picker_tag(&tag) == language
                            || tag == "en-US"
                            || (language == "lzh" && tag == "zh-Hans")
                            || (language == "pt-PT" && tag == "pt-BR")
                    });
                }
                if !identifiers.is_empty() {
                    request.setRecognitionLanguages(&NSArray::from_retained_slice(&identifiers));
                }
                request.setAutomaticallyDetectsLanguage(!valid);
            }
            // macOS 14 and later expose supported devices per compute stage.
            // Use the CPU wherever the request explicitly lists it. Stages
            // without a CPU implementation retain the system default.
            use objc2::runtime::{AnyClass, NSObjectProtocol};
            if request.respondsToSelector(objc2::sel!(supportedComputeStageDevicesAndReturnError:))
                && let Some(cpu) = AnyClass::get(c"MLCPUComputeDevice")
                && let Ok(devices) = request.supportedComputeStageDevicesAndReturnError()
            {
                for stage in devices.keys() {
                    if let Some(options) = devices.objectForKey(&stage)
                        && let Some(device) =
                            options.iter().find(|object| object.isKindOfClass(cpu))
                    {
                        request.setComputeDevice_forComputeStage(Some(&device), &stage);
                    }
                }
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
                        let rect = observation.boundingBox();
                        lines.push(Line {
                            text: candidate.string().to_string(),
                            x: rect.origin.x,
                            y: rect.origin.y,
                            width: rect.size.width,
                            height: rect.size.height,
                        });
                    }
                }
            }
            Ok(lines)
        }
    })
}

/// List the voices installed for `say` as (display name, BCP 47 language tag).
pub fn system_voices() -> Result<Vec<(String, String)>, String> {
    let list = Command::new("/usr/bin/say")
        .args(["-v", "?"])
        .output()
        .map_err(|e| e.to_string())?;
    if !list.status.success() {
        return Err(String::from_utf8_lossy(&list.stderr).trim().to_owned());
    }
    Ok(String::from_utf8_lossy(&list.stdout)
        .lines()
        .filter_map(|line| {
            let entry = line.split('#').next()?.trim();
            let (name, locale) = entry.rsplit_once(char::is_whitespace)?;
            Some((name.trim().to_owned(), locale.replace('_', "-")))
        })
        .collect())
}

/// Use a named installed voice. Always pipe text to avoid interpreting it as an option.
pub fn speak_with_voice(text: &str, name: &str) -> Result<(), String> {
    if text.trim().is_empty() {
        return Err("Enter some text to read aloud.".into());
    }
    let (_, tag) = system_voices()?
        .into_iter()
        .find(|(voice, _)| voice == name)
        .ok_or_else(|| format!("No system voice named {name} is installed."))?;
    say(text, name, &tag)
}

fn say(text: &str, voice: &str, tag: &str) -> Result<(), String> {
    let mut cmd = Command::new("/usr/bin/say");
    cmd.args(["-v", voice]);
    if tag.starts_with("en-") {
        cmd.args(["-r", "150"]);
    }
    super::run_with_text(&mut cmd, text)
}

pub(crate) fn speak(text: &str, language: &str) -> Result<(), String> {
    if language.is_empty() || language == "auto" {
        return super::run_with_text(&mut Command::new("/usr/bin/say"), text);
    }
    let (language, preferred) = match language {
        "en" | "en-US" => ("en-US", "Samantha"),
        "en-GB" => ("en-GB", "Daniel"),
        "zh-CN" | "zh-Hans" => ("zh-CN", "Tingting"),
        "zh-TW" | "zh-Hant" => ("zh-TW", "Meijia"),
        "ja" => ("ja-JP", "Kyoko"),
        "pt" => ("pt-BR", ""),
        "iw" => ("he-IL", ""),
        tag => (tag, ""),
    };
    let lang = language.split('-').next();
    let (name, tag) = system_voices()?
        .into_iter()
        .filter(|(_, tag)| tag.split('-').next() == lang)
        .min_by_key(|(name, tag)| (!tag.eq_ignore_ascii_case(language), name != preferred))
        .ok_or_else(|| format!("No speech voice is installed for {language}."))?;
    say(text, &name, &tag)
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
pub(crate) use super::apple_selection::selection;

/// Check macOS permissions without showing a prompt or changing the user's settings.
pub fn accessibility_allowed() -> bool {
    // SAFETY: This query takes no arguments and has no retained return value.
    unsafe { accessibility_sys::AXIsProcessTrusted() }
}

/// Ask macOS to register this running copy after an explicit user request.
/// The prompt is asynchronous. Never use this from the selection monitor.
pub fn request_accessibility() {
    use accessibility_sys::{AXIsProcessTrustedWithOptions, kAXTrustedCheckOptionPrompt};
    use core_foundation::{
        base::TCFType, boolean::CFBoolean, dictionary::CFDictionary, string::CFString,
    };
    // SAFETY: The key is a framework-owned constant. The dictionary and its
    // contents remain live until the synchronous check returns.
    unsafe {
        let key = CFString::wrap_under_get_rule(kAXTrustedCheckOptionPrompt);
        let options = CFDictionary::from_CFType_pairs(&[(key, CFBoolean::true_value())]);
        AXIsProcessTrustedWithOptions(options.as_concrete_TypeRef());
    }
}

/// Check Screen Recording access without requesting it.
pub fn screen_recording_allowed() -> bool {
    core_graphics::access::ScreenCaptureAccess.preflight()
}

/// Source application identifier for the automatic selection exclusion list.
pub fn frontmost_bundle_id() -> Option<String> {
    autoreleasepool(|_| {
        objc2_app_kit::NSWorkspace::sharedWorkspace()
            .frontmostApplication()?
            .bundleIdentifier()
            .map(|id| id.to_string())
    })
}

fn shortcut_locale(tag: &str) -> Result<&'static str, String> {
    apple_tags::shortcut(picker_tag(tag))
        .ok_or_else(|| format!("The Transio Apple Translation shortcut does not support {tag}."))
}

/// Run the Transio Translate shortcut, passing encoded text as data to the Shortcuts CLI.
pub fn apple_translate(text: &str, source: &str, target: &str) -> Result<String, String> {
    use crate::apple_script::{self, NAME};
    let query = apple_script::query(shortcut_locale(source)?, text, shortcut_locale(target)?);
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let input = dir.path().join("query.txt");
    let output = dir.path().join("translation.txt");
    std::fs::write(&input, &query).map_err(|e| e.to_string())?;
    let errors = dir.path().join("shortcut-errors.txt");
    let stderr = std::fs::File::create(&errors).map_err(|e| e.to_string())?;
    // Fall back only if the Shortcuts CLI is missing. Never retry a failed
    // invocation because the shortcut may already have been executed.
    let mut command = if std::path::Path::new("/usr/bin/shortcuts").is_file() {
        let mut cmd = Command::new("/usr/bin/shortcuts");
        cmd.args(["run", NAME, "--input-path"])
            .arg(input)
            .arg("--output-path")
            .arg(&output)
            .args(["--output-type", "public.plain-text"])
            .stdout(std::process::Stdio::null());
        cmd
    } else {
        let script = dir.path().join("shortcut.applescript");
        std::fs::write(&script, apple_script::apple_script(NAME, &query))
            .map_err(|e| e.to_string())?;
        let mut cmd = Command::new("/usr/bin/osascript");
        cmd.arg(script)
            .stdout(std::fs::File::create(&output).map_err(|e| e.to_string())?);
        cmd
    };
    let mut child = command.stderr(stderr).spawn().map_err(|e| e.to_string())?;
    // Match AppleScriptTask's ten-second deadline. The command may otherwise
    // wait indefinitely for an uninstalled shortcut or an interactive prompt.
    let start = std::time::Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if start.elapsed().as_secs() < 10 => {
                std::thread::sleep(std::time::Duration::from_millis(40));
            }
            result => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(result.err().map_or_else(
                    || "Apple Translation shortcut timed out.".to_owned(),
                    |e| e.to_string(),
                ));
            }
        }
    };
    if !status.success() {
        let detail = std::fs::read_to_string(errors).map_err(|e| e.to_string())?;
        return Err(format!("{NAME} ({status}): {}", detail.trim()));
    }
    let translation = std::fs::read_to_string(output).map_err(|e| e.to_string())?;
    if translation.trim().is_empty() {
        return Err("Apple Translation returned no text.".into());
    }
    Ok(translation)
}
