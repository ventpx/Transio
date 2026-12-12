use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{Read, Write},
    path::PathBuf,
};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub anki: easydict_services::anki::Settings,
    pub dark_mode: Option<bool>,
    pub disabled_dictionaries: std::collections::BTreeSet<PathBuf>,
    pub google: bool,
    pub youdao: bool,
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
            anki: Default::default(),
            dark_mode: None,
            disabled_dictionaries: Default::default(),
            google: true,
            youdao: true,
            ollama: false,
            ollama_url: "http://localhost:11434".into(),
            ollama_model: "llama3.2".into(),
            openai: false,
            openai_url: "https://api.openai.com/v1/chat/completions".into(),
            openai_model: "gpt-4o-mini".into(),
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

pub fn config_path(name: &str) -> Result<PathBuf, String> {
    ProjectDirs::from("org", "Easydict", "Easydict Rust")
        .map(|p| p.config_dir().join(name))
        .ok_or_else(|| "Could not locate the configuration directory.".into())
}

impl Preferences {
    pub fn active_dictionaries(&self) -> impl Iterator<Item = &PathBuf> {
        self.dictionaries
            .iter()
            .filter(|p| !self.disabled_dictionaries.contains(*p))
    }

    pub fn load() -> Result<Self, String> {
        let file = match fs::File::open(config_path("settings.json")?) {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e.to_string()),
        };
        serde_json::from_reader(file.take(4 * 1024 * 1024)).map_err(|e| e.to_string())
    }

    pub fn save(&self) -> Result<(), String> {
        let path = config_path("settings.json")?;
        let dir = path.parent().ok_or("Configuration path has no parent.")?;
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let mut file = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
        serde_json::to_writer_pretty(&mut file, self).map_err(|e| e.to_string())?;
        file.flush().map_err(|e| e.to_string())?;
        file.persist(path).map_err(|e| e.error.to_string())?;
        Ok(())
    }
}

// Credentials apply to the current session only, independently of saved settings.
#[derive(Clone, Default)]
pub struct Credentials {
    pub openai: String,
    pub deepl: String,
    pub profiles: std::collections::BTreeMap<String, String>,
}

#[derive(Default, Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ProfileSettings {
    pub enabled: bool,
    pub account: String,
    pub model: String,
}
