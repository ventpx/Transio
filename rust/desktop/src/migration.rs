//! One-way import. Whitelist preferences and merge records by text. A selected
//! plist must never redirect credentials, start a local listener, or enable a CLI.
mod keys;
use crate::{
    OptionKey as O, Position, Preferences, WindowKind,
    records::{Record, Records},
};
use plist::Value as P;
use serde_json::Value;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct Import {
    pub preferences: Preferences,
    pub history: Vec<Record>,
    pub favorites: Vec<Record>,
}

pub fn merge(records: &mut Records, import: &Import) {
    for (target, source) in [
        (&mut records.history, &import.history),
        (&mut records.favorites, &import.favorites),
    ] {
        let mut seen: std::collections::HashSet<_> =
            target.iter().map(|r| r.text.clone()).collect();
        target.extend(
            source
                .iter()
                .filter(|r| seen.insert(r.text.clone()))
                .cloned(),
        );
    }
}

fn json(value: &P) -> Option<Value> {
    match value {
        P::Data(bytes) => serde_json::from_slice(bytes).ok(),
        P::String(s) => serde_json::from_str(s).ok(),
        P::Array(values) => Some(Value::Array(values.iter().filter_map(json).collect())),
        _ => serde_json::to_value(value).ok(),
    }
}

fn language(value: &str) -> Option<String> {
    let name = match value {
        "Simplified-Chinese" => "zh-CN",
        "Traditional-Chinese" => "zh-TW",
        "Brazilian-Portuguese" => "pt",
        "Portuguese" => "pt-PT",
        "auto" => return Some("auto".into()),
        n => n,
    };
    crate::LANGUAGES
        .iter()
        .find(|(code, en)| *code == name || *en == name)
        .map(|(code, _)| code.to_string())
}

fn record(row: &Value) -> Option<Record> {
    let text = row.get("queryText")?.as_str()?.to_string();
    if text.trim().is_empty() {
        return None;
    }
    let time = row.get("timestamp")?;
    let timestamp = if let Some(v) = time.as_f64() {
        // Swift JSONEncoder's Date origin is 2001-01-01, in seconds.
        chrono::DateTime::from_timestamp_millis(((v + 978307200.) * 1000.).round() as i64)?
            .to_rfc3339()
    } else {
        time.as_str()?.to_owned()
    };
    let tag = |key: &str| {
        row.get(key)
            .and_then(Value::as_str)
            .and_then(language)
            .unwrap_or_else(|| "auto".into())
    };
    Some(Record {
        text,
        source: tag("queryFromLanguage"),
        target: tag("queryToLanguage"),
        translation: row
            .get("translatedResult")
            .and_then(Value::as_str)
            .map(String::from),
        timestamp,
    })
}

pub fn read(path: &Path, mut p: Preferences) -> Result<Import, String> {
    if std::fs::metadata(path).map_err(|e| e.to_string())?.len() > 64 * 1024 * 1024 {
        return Err("Preferences file exceeds 64 MB".into());
    }
    let data = P::from_file(path).map_err(|e| e.to_string())?;
    let d = data
        .as_dictionary()
        .ok_or("Expected an Easydict property list")?;
    if !d.keys().any(|k| {
        k.starts_with("EZConfiguration_")
            || k.starts_with("kServiceInfoStorageKey-")
            || k.starts_with("kAllServiceTypesKey-")
    }) {
        return Err("Unrecognized Easydict preferences / 未找到 Easydict 配置".into());
    }
    let flag = |key: &str| d.get(key).and_then(P::as_boolean);
    let int = |key: &str| d.get(key).and_then(P::as_unsigned_integer);
    let string = |key: &str| d.get(key).and_then(P::as_string);
    for (field, key) in [
        (&mut p.primary, "FirstLanguageKey"),
        (&mut p.secondary, "SecondLanguageKey"),
        (&mut p.source, "FromKey"),
        (&mut p.target, "ToKey"),
        (
            &mut p.excluded_language,
            "AutoShowQueryIconExcludedLanguageKey",
        ),
    ] {
        if let Some(code) = string(&format!("EZConfiguration_k{key}")).and_then(language) {
            *field = code;
        }
    }
    for (option, key) in [
        (O::QueryOcr, "AutoQueryOCTTextKey"),
        (O::QuerySelection, "AutoQuerySelectedTextKey"),
        (O::QueryPaste, "AutoQueryPastedTextKey"),
        (O::QueryTyping, "AutoQueryWhenTextChangedKey"),
        (O::PlayAudio, "AutoPlayAudioKey"),
        (O::CopySelection, "AutoCopySelectedTextKey"),
        (O::CopyOcr, "AutoCopyOCRTextKey"),
        (O::CopyResult, "AutoCopyFirstTranslatedTextKey"),
        (O::SelectInput, "SelectQueryTextWhenWindowActivate"),
        (O::ClearInput, "ClearInputKey"),
        (O::KeepPrevious, "KeepPrevResultKey"),
        (O::GoogleLink, "ShowGoogleLinkKey"),
        (O::EudicLink, "ShowEudicLinkKey"),
        (O::AppleLink, "ShowAppleDictionaryLinkKey"),
        (O::ActionLink, "ShowSettingQuickLink"),
        (O::Pinned, "PinWindowWhenDisplayed"),
        (O::ReplaceNewline, "ReplaceNewlineWithSpace"),
        (O::Markdown, "EnableMarkdownRendering"),
        (O::StripComments, "AutomaticallyRemoveCodeCommentSymbols"),
    ] {
        if let Some(value) = flag(&format!("EZConfiguration_k{key}")) {
            p.options.insert(option, value);
        }
    }
    for (option, index, input) in [
        (O::ShowMiniInput, 1, true),
        (O::ShowMiniLanguages, 1, false),
        (O::ShowFixedInput, 2, true),
        (O::ShowFixedLanguages, 2, false),
    ] {
        if let Some(v) = flag(&keys::window(input, index)) {
            p.options.insert(option, v);
        }
    }
    if let Some(n) = int("EZConfiguration_kApperanceKey") {
        p.dark_mode = match n {
            1 => Some(false),
            2 => Some(true),
            _ => None,
        }
    }
    if let Some(v) = flag("EZConfiguration_kLocalAutoSave") {
        p.history_enabled = v;
    }
    if let Some(v) = flag("EZConfiguration_kAutoSelectTextKey") {
        p.selection_icon = v;
    }
    if let Some(n) = int("EZConfiguration_kAutoShowQueryIconMinTextLengthKey") {
        p.selection_min = n.min(100) as usize;
    }
    if let Some(n) = int("maxWindowHeightPercentage") {
        p.max_height = n.clamp(30, 100) as u8;
    }
    for (field, key) in [
        (&mut p.shortcut_window, "Shortcut"),
        (&mut p.selection_window, "Mouse"),
    ] {
        if let Some(n) = int(&format!(
            "EZConfiguration_k{key}SelectTranslateWindowTypeKey"
        )) {
            *field = match n {
                0 => WindowKind::Main,
                1 => WindowKind::Mini,
                _ => WindowKind::Fixed,
            }
        }
    }
    for (field, key) in [
        (&mut p.fixed_position, "Fixed"),
        (&mut p.mini_position, "Mini"),
    ] {
        if let Some(n) = int(&format!("EZConfiguration_kShow{key}WindowPositionKey")) {
            *field = match n {
                1 => Position::Mouse,
                2 => Position::Former,
                3 => Position::Center,
                _ => Position::Right,
            }
        }
    }
    for (field, key) in [
        (&mut p.anki.deck, "ankiConnectDeck"),
        (&mut p.anki.model, "ankiConnectModel"),
        (&mut p.ollama_model, &keys::service("Ollama", "model", "")),
        (&mut p.openai_model, &keys::service("OpenAI", "model", "")),
    ] {
        if let Some(name) = string(key) {
            *field = name.into()
        }
    }
    let list = |key: &str| {
        d.get(key)
            .and_then(json)
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default()
    };
    let mappings: Vec<_> = list("ankiConnectFieldMappings")
        .iter()
        .filter_map(|v| {
            Some((
                v["ankiField"].as_str()?.to_owned(),
                v["template"]
                    .as_str()
                    .unwrap_or_else(|| match v["fieldRawValue"].as_str() {
                        Some("word") => "{Word}",
                        Some("phonetic") => "{Phonetic}",
                        Some("definition") => "{Definition}",
                        Some("translation") => "{Translation}",
                        Some("dictionary_text") => "{DictionaryText}",
                        Some("dictionary_html") => "{DictionaryHTML}",
                        Some("exchange") => "{Exchange}",
                        Some("related") => "{Related}",
                        Some("etymology") => "{Etymology}",
                        _ => "{FullResult}",
                    })
                    .to_owned(),
            ))
        })
        .collect();
    if !mappings.is_empty() {
        p.anki.fields = mappings;
    }
    for row in list("kAppModelTriggerListKey") {
        if let Some(id) = row["appBundleID"].as_str()
            && !p.blocked_apps.iter().any(|v| v == id)
        {
            p.blocked_apps.push(id.into())
        }
    }
    for (kind, index) in [
        (WindowKind::Main, 0),
        (WindowKind::Mini, 1),
        (WindowKind::Fixed, 2),
    ] {
        let Some(order) = d
            .get(&format!("kAllServiceTypesKey-{index}"))
            .and_then(P::as_array)
        else {
            continue;
        };
        let mut enabled = Vec::new();
        for id in order.iter().filter_map(P::as_string) {
            let (provider, instance) = id.split_once('#').unwrap_or((id, ""));
            // An imported plist cannot select a different command-line tool, host, or executable.
            if matches!(
                provider,
                "ClaudeCode" | "CodexCLI" | "GitHubCopilot" | "AntigravityCLI" | "CustomOpenAI"
            ) {
                continue;
            }
            let name = match provider {
                "AppleDictionary" => "Apple Dictionary",
                "Apple" => "Apple Translation",
                s => s,
            };
            if !crate::App::catalog().iter().any(|s| s.key() == name) {
                continue;
            }
            let key = if instance.is_empty() {
                format!("kServiceInfoStorageKey-{provider}-{index}")
            } else {
                format!("kServiceInfoStorageKey-{provider}-{instance}-{index}")
            };
            let Some(info) = d.get(&key).and_then(json) else {
                continue;
            };
            if info["enabled"].as_bool() != Some(true)
                || info["enabledQuery"].as_bool() == Some(false)
            {
                continue;
            }
            if !enabled.iter().any(|s| s == name) {
                enabled.push(name.to_string())
            }
            if let Some(model) = string(&keys::service(provider, "model", instance))
                && crate::PROFILES.iter().any(|p| p.id == provider)
            {
                p.profiles.entry(provider.into()).or_default().model = model.to_owned();
            }
        }
        if !enabled.is_empty() {
            if kind == WindowKind::Main {
                p.service_order = enabled;
                for profile in crate::PROFILES {
                    if p.service_order.iter().any(|key| key == profile.id) {
                        p.profiles.entry(profile.id.into()).or_default().enabled = true
                    }
                }
            } else {
                p.window_services.insert(kind, enabled);
            }
        }
    }
    // Magnet serializes the key's symbolic name and Carbon modifier bits.
    for (index, action) in [
        (0, "Input"),
        (1, "Selection"),
        (2, "Snip"),
        (3, "PasteboardTranslate"),
        (4, "ShowMini"),
        (7, "ScreenshotOCR"),
        (8, "ToggleAutoSelectText"),
        (crate::shortcuts::PREVIEW, "ShowOCRWindow"),
        (crate::shortcuts::PREVIEW + 1, "ScreenshotOCR"),
        (crate::shortcuts::PREVIEW + 2, "PasteboardOCR"),
    ] {
        let suffix = if index == crate::shortcuts::PREVIEW + 1 {
            "2"
        } else {
            ""
        };
        if let Some(combo) = d
            .get(&format!("EZ{action}ShortcutKey{suffix}_keyHolder"))
            .and_then(json)
            && let Some(key) = shortcut(&combo)
        {
            p.keys[index] = key
        }
    }
    for (field, name) in [
        (&mut p.google, "Google"),
        (&mut p.youdao, "Youdao"),
        (&mut p.system_dictionary, "AppleDictionary"),
        (&mut p.apple_translation, "Apple"),
        (&mut p.ollama, "Ollama"),
        (&mut p.deepl, "DeepL"),
        (&mut p.openai, "OpenAI"),
    ] {
        if let Some(info) = d
            .get(&format!("kServiceInfoStorageKey-{name}-0"))
            .and_then(json)
            && let Some(on) = info["enabled"].as_bool()
        {
            *field = on && info["enabledQuery"].as_bool() != Some(false)
        }
    }
    for profile in crate::PROFILES {
        if let Some(model) = string(&keys::service(profile.id, "model", "")) {
            p.profiles.entry(profile.id.into()).or_default().model = model.into();
        }
    }
    let records = |key: &str| list(key).iter().filter_map(record).collect();
    Ok(Import {
        preferences: p,
        history: records("EZConfiguration_kQueryHistory"),
        favorites: records("EZConfiguration_kFavorites"),
    })
}

fn shortcut(value: &Value) -> Option<String> {
    let key = value["key"].as_str()?;
    let mods = value["modifiers"].as_u64()?;
    if mods == 0
        || mods & !(256 | 512 | 2048 | 4096) != 0
        || value["doubledModifiers"].as_bool() == Some(true)
    {
        return None;
    }
    let mut names = Vec::new();
    for (bit, label) in [
        (256, "Super"),
        (4096, "Ctrl"),
        (2048, "Alt"),
        (512, "Shift"),
    ] {
        if mods & bit != 0 {
            names.push(label)
        }
    }
    names.push(key);
    let shortcut = names.join("+");
    shortcut
        .parse::<global_hotkey::hotkey::HotKey>()
        .ok()
        .map(|_| shortcut)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restore_binary_defaults_keeps_existing_record_and_skips_sensitive_fields() {
        let path = tempfile::NamedTempFile::new().unwrap();
        let mut d = plist::Dictionary::new();
        d.insert(
            "EZConfiguration_kFirstLanguageKey".into(),
            "Traditional-Chinese".into(),
        );
        d.insert("enableHTTPServer".into(), true.into());
        d.insert("EZOpenAIEndPointKey".into(), "https://invalid.test".into());
        d.insert("EZConfiguration_kFavorites".into(),P::Array(vec![P::String(r#"{"queryText":"本","timestamp":0,"queryFromLanguage":"Japanese","queryToLanguage":"English"}"#.into())]));
        d.insert(
            "kServiceInfoStorageKey-Google-0".into(),
            P::Data(br#"{"enabled":false}"#.to_vec()),
        );
        d.insert("ankiConnectFieldMappings".into(),P::String(r#"[{"ankiField":"Front","fieldRawValue":"word"},{"ankiField":"Back","fieldRawValue":"dictionary_html"}]"#.into()));
        d.insert(
            "kAllServiceTypesKey-1".into(),
            P::Array(vec!["Ollama#second".into(), "CodexCLI".into()]),
        );
        for key in ["Ollama-second", "CodexCLI"] {
            d.insert(
                format!("kServiceInfoStorageKey-{key}-1"),
                P::Data(br#"{"enabled":true}"#.to_vec()),
            );
        }
        d.insert(
            "EZInputShortcutKey_keyHolder".into(),
            r#"{"key":"g","modifiers":2560}"#.into(),
        );
        P::Dictionary(d).to_file_binary(path.path()).unwrap();
        let import = read(path.path(), Preferences::default()).unwrap();
        assert_eq!(import.preferences.anki.fields[1].1, "{DictionaryHTML}");
        assert!(!import.preferences.google && !import.preferences.http_enabled);
        assert_eq!(
            import.preferences.window_services[&WindowKind::Mini],
            ["Ollama"]
        );
        assert_eq!(import.preferences.keys[0], "Alt+Shift+g");
        assert_eq!(import.preferences.primary, "zh-TW");
        assert_eq!(
            import.preferences.openai_url,
            Preferences::default().openai_url
        );
        let mut data = Records::default();
        merge(&mut data, &import);
        data.favorites[0].translation = Some("local".into());
        merge(&mut data, &import);
        assert_eq!(data.favorites.len(), 1);
        assert_eq!(data.favorites[0].source, "ja");
        assert_eq!(data.favorites[0].translation.as_deref(), Some("local"));
        assert!(data.favorites[0].timestamp.starts_with("2001-01-01"));
    }
}
