use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{BufReader, BufWriter, Read, Write},
    path::{Path, PathBuf},
};

pub const OLLAMA_URL: &str = "http://localhost:11434";
pub const OPENAI_URL: &str = "https://api.openai.com/v1/chat/completions";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub capture: crate::capture::Config,
    pub detection: transio_services::Detection,
    pub ocr_engine: OcrEngine,
    pub ocr_models: std::collections::BTreeMap<String, String>,
    #[serde(deserialize_with = "read_options")]
    pub options: std::collections::BTreeMap<OptionKey, bool>,
    pub replacement_models: [String; 2],
    #[serde(deserialize_with = "crate::shortcuts::read_keys")]
    pub keys: [String; crate::shortcuts::COUNT],
    pub window_services: std::collections::BTreeMap<WindowKind, Vec<String>>,
    pub mute_mdict: bool,
    pub service_order: Vec<String>,
    pub blocked_apps: Vec<String>,
    pub apple_names: Vec<String>,
    pub selection_min: usize,
    pub excluded_language: String,
    pub selection_window: WindowKind,
    pub shortcut_window: WindowKind,
    pub mini_position: Position,
    pub fixed_position: Position,
    pub max_height: u8,
    pub font_size: u8,
    pub pronunciation: String,
    pub voice: String,
    pub anki: transio_services::anki::Settings,
    pub dark_mode: Option<bool>,
    pub disabled_dictionaries: std::collections::BTreeSet<PathBuf>,
    pub google: bool,
    pub youdao: bool,
    // Older versions persisted the literal built-in model names on every save.
    #[serde(default)]
    pub model_defaults_version: u8,
    pub ollama: bool,
    pub ollama_url: String,
    pub ollama_model: String,
    pub openai: bool,
    pub openai_url: String,
    pub openai_model: String,
    pub deepl: bool,
    pub dictionaries: Vec<PathBuf>,
    pub system_dictionary: bool,
    pub apple_translation: bool,
    pub selection_icon: bool,
    pub history_enabled: bool,
    pub http_enabled: bool,
    pub http_port: String,
    pub notebook: Option<PathBuf>,
    pub profiles: std::collections::BTreeMap<String, ProfileSettings>,
    pub source: String,
    pub target: String,
    pub primary: String,
    pub secondary: String,
    pub chinese: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        let chinese = sys_locale::get_locale().is_some_and(|s| s.to_lowercase().starts_with("zh"));
        Self {
            capture: Default::default(),
            detection: Default::default(),
            ocr_engine: OcrEngine::Local,
            ocr_models: Default::default(),
            options: Default::default(),
            keys: crate::shortcuts::defaults(),
            replacement_models: Default::default(),
            window_services: Default::default(),
            mute_mdict: false,
            service_order: vec![],
            blocked_apps: if cfg!(target_os = "macos") {
                vec!["com.apple.keychainaccess".into()]
            } else {
                vec![]
            },
            apple_names: vec![],
            selection_min: 0,
            excluded_language: String::new(),
            selection_window: WindowKind::Fixed,
            shortcut_window: WindowKind::Fixed,
            mini_position: Position::Mouse,
            fixed_position: Position::Right,
            max_height: 80,
            font_size: 14,
            pronunciation: "en-US".into(),
            voice: String::new(),
            anki: Default::default(),
            dark_mode: None,
            disabled_dictionaries: Default::default(),
            google: false,
            youdao: true,
            model_defaults_version: 1,
            ollama: false,
            ollama_url: OLLAMA_URL.into(),
            ollama_model: String::new(),
            openai: false,
            openai_url: OPENAI_URL.into(),
            openai_model: String::new(),
            deepl: false,
            dictionaries: Vec::new(),
            system_dictionary: cfg!(target_os = "macos"),
            apple_translation: false,
            selection_icon: false,
            history_enabled: false,
            http_enabled: false,
            http_port: "8080".into(),
            notebook: None,
            profiles: Default::default(),
            source: "auto".into(),
            target: "auto".into(),
            primary: if chinese { "zh-CN" } else { "en" }.into(),
            secondary: if chinese { "en" } else { "zh-CN" }.into(),
            chinese,
        }
    }
}

pub fn project_dirs() -> Option<ProjectDirs> {
    ProjectDirs::from("com", "ventpx", "Transio")
}

pub fn config_path(name: &str) -> Result<PathBuf, String> {
    project_dirs()
        .map(|p| p.config_dir().join(name))
        .ok_or_else(|| "Could not locate the configuration directory.".into())
}

// Both settings and history are replaced atomically. Buffer JSON fragments
// and surface any final write failure before replacing the previous file.
pub(crate) fn save_json(path: &Path, value: &impl Serialize, pretty: bool) -> Result<(), String> {
    let dir = path.parent().ok_or("Configuration path has no parent.")?;
    let mut file = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    {
        let mut writer = BufWriter::new(&mut file);
        if pretty {
            serde_json::to_writer_pretty(&mut writer, value)
        } else {
            serde_json::to_writer(&mut writer, value)
        }
        .map_err(|e| e.to_string())?;
        writer.flush().map_err(|e| e.to_string())?;
    }
    file.persist(path).map_err(|e| e.error.to_string())?;
    Ok(())
}

impl Preferences {
    pub fn active_keys(&self) -> Vec<String> {
        let mut keys = self.keys.to_vec();
        if self.capture.enabled {
            keys.push(self.capture.shortcut.clone());
        }
        keys
    }
    pub fn active_dictionaries(&self) -> impl Iterator<Item = &PathBuf> {
        transio_mdict::catalog::active(&self.dictionaries, &self.disabled_dictionaries)
    }

    pub fn load() -> Result<Self, String> {
        let file = match fs::File::open(config_path("settings.json")?) {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e.to_string()),
        };
        let mut prefs: Self = serde_json::from_reader(BufReader::new(file.take(4 * 1024 * 1024)))
            .map_err(|e| e.to_string())?;
        prefs.migrate_model_defaults();
        Ok(prefs)
    }

    fn migrate_model_defaults(&mut self) {
        if self.model_defaults_version == 0 {
            if self.openai_url == OPENAI_URL && self.openai_model == "gpt-4o-mini" {
                self.openai_model.clear();
            }
            if self.ollama_url == OLLAMA_URL && self.ollama_model == "llama3.2" {
                self.ollama_model.clear();
            }
            self.model_defaults_version = 1;
        }
    }

    pub fn openai_model(&self) -> &str {
        match self.openai_model.trim() {
            "" => transio_services::OPENAI_MODEL,
            name => name,
        }
    }

    pub fn ollama_model(&self) -> &str {
        match self.ollama_model.trim() {
            "" => transio_services::OLLAMA_MODEL,
            name => name,
        }
    }

    pub fn save(&self) -> Result<(), String> {
        let path = config_path("settings.json")?;
        let dir = path.parent().ok_or("Configuration path has no parent.")?;
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        save_json(&path, self, true)
    }
}

// Keep secrets out of serialized preferences. The system key store owns persistence.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Credentials {
    pub openai: String,
    pub google: String,
    pub deepl: String,
    pub profiles: std::collections::BTreeMap<String, String>,
}

#[derive(Default, Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ProfileSettings {
    pub enabled: bool,
    pub account: String,
    pub model: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum WindowKind {
    Main,
    Mini,
    #[default]
    Fixed,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Position {
    Right,
    Mouse,
    Former,
    Center,
}

// Ignore retired option names without discarding the rest of an older preferences file.
fn read_options<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<std::collections::BTreeMap<OptionKey, bool>, D::Error> {
    let options = std::collections::BTreeMap::<String, bool>::deserialize(deserializer)?;
    Ok(options
        .into_iter()
        .filter_map(|(name, enabled)| {
            let key = OptionKey::deserialize(serde_json::Value::String(name)).ok()?;
            Some((key, enabled))
        })
        .collect())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum OptionKey {
    ClearInput,
    SelectInput,
    KeepPrevious,
    QuerySelection,
    QueryOcr,
    QueryPaste,
    QueryTyping,
    PlayAudio,
    CopySelection,
    CopyOcr,
    CopyResult,
    #[serde(rename = "GoogleLink")]
    BrowserSearch,
    ActionLink,
    Pinned,
    HideMain,
    OcrMerge,
    OcrNormalize,
    ReplaceNewline,
    StripComments,
    AutoUpdate,
    Login,
    ShowMiniInput,
    ShowMiniLanguages,
    ShowFixedInput,
    ShowFixedLanguages,
    Markdown,
}

impl OptionKey {
    pub fn enabled(self, p: &Preferences) -> bool {
        use OptionKey::*;
        let default = (self == HideMain && cfg!(target_os = "macos"))
            || matches!(
                self,
                AutoUpdate
                    | OcrMerge
                    | OcrNormalize
                    | KeepPrevious
                    | QuerySelection
                    | QueryOcr
                    | BrowserSearch
                    | ActionLink
                    | ShowFixedInput
                    | ShowFixedLanguages
                    | Markdown
            );
        p.options.get(&self).copied().unwrap_or(default)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum OcrEngine {
    #[default]
    Local,
    Youdao,
    Ollama,
    OpenAi,
    Profile(String),
}

#[cfg(test)]
mod tests {
    use super::{OptionKey, Preferences};

    #[test]
    fn legacy_defaults_follow_the_catalog_but_explicit_models_stay_pinned() {
        let mut p: Preferences = serde_json::from_str(
            r#"{
            "openai_model":"gpt-4o-mini","ollama_model":"llama3.2",
            "ocr_models":{"OpenAI":"separate-vision"}
        }"#,
        )
        .unwrap();
        p.migrate_model_defaults();
        assert_eq!(p.openai_model(), transio_services::OPENAI_MODEL);
        assert_eq!(p.ollama_model(), transio_services::OLLAMA_MODEL);
        assert_eq!(p.ocr_models["OpenAI"], "separate-vision");

        // Selecting an older model after migration must still work.
        p.openai_model = "gpt-4o-mini".to_owned();
        p.ollama_model = "llama3.2".to_owned();
        let mut saved: Preferences =
            serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
        saved.migrate_model_defaults();
        assert_eq!(saved.openai_model(), "gpt-4o-mini");
        assert_eq!(saved.ollama_model(), "llama3.2");
    }

    #[test]
    fn model_migration_skips_custom_endpoints_and_overrides() {
        for (url, name) in [
            ("https://custom.example/v1/chat/completions", "gpt-4o-mini"),
            (super::OPENAI_URL, "custom-vision"),
        ] {
            let mut p: Preferences = serde_json::from_value(serde_json::json!({
                "openai_url":url,"openai_model":name,
                "ollama_url":"http://other.example:11434","ollama_model":"llama3.2"
            }))
            .unwrap();
            p.migrate_model_defaults();
            assert_eq!(p.openai_model(), name);
            assert_eq!(p.ollama_model(), "llama3.2");
        }
    }

    #[test]
    fn hidden_startup_respects_explicit_preferences_on_every_platform() {
        let mut prefs = Preferences::default();
        assert_eq!(
            OptionKey::HideMain.enabled(&prefs),
            cfg!(target_os = "macos")
        );
        for enabled in [false, true] {
            prefs.options.insert(OptionKey::HideMain, enabled);
            assert_eq!(OptionKey::HideMain.enabled(&prefs), enabled);
        }
    }

    #[test]
    fn retired_links_do_not_reset_browser_or_other_preferences() {
        let prefs: Preferences = serde_json::from_str(
            r#"{"options":{"AppleLink":true,"EudicLink":false,"GoogleLink":false,"Pinned":true}}"#,
        )
        .unwrap();
        assert!(!OptionKey::BrowserSearch.enabled(&prefs));
        assert!(OptionKey::Pinned.enabled(&prefs));
        assert_eq!(prefs.options.len(), 2);
    }
}
