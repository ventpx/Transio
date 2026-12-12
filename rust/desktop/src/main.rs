#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod dictionaries;
mod instance;
mod keychain;
mod languages;
mod listener;
mod records;
mod selection;
mod settings;
mod shortcuts;
mod tray;
mod view;

use std::{fmt, path::PathBuf};

use easydict_services::{LANGUAGES, PROFILES, Provider, Translation};
use iced::{
    Subscription, Task, keyboard, task,
    widget::{operation, text_editor},
    window,
};
use settings::{Credentials, Preferences};

fn main() -> iced::Result {
    let _instance = match instance::start(std::env::args().nth(1)) {
        Ok(Some(primary)) => primary,
        Ok(None) => return Ok(()),
        Err(e) => {
            eprintln!("Easydict: {e}");
            std::process::exit(1);
        }
    };
    iced::daemon(App::new, App::update, view::view)
        .title(|app: &App, id| {
            if id != app.main_window {
                return "Easydict Selection".to_owned();
            }
            if app.editing.is_some() {
                app.label("Easydict Preferences", "Easydict 设置")
            } else {
                "Easydict"
            }
            .to_owned()
        })
        .theme(|app: &App, _| {
            if app.is_dark() {
                iced::Theme::Dark
            } else {
                iced::Theme::Light
            }
        })
        .style(|_: &App, theme: &iced::Theme| iced::theme::Style {
            background_color: view::original_color(theme, 0xffffff, 0x232325),
            text_color: view::original_color(theme, 0x262626, 0xe0e0e0),
        })
        .subscription(App::subscription)
        .run()
}

fn main_settings() -> window::Settings {
    let icon = image::load_from_memory(include_bytes!(
        "../../../Easydict/App/Assets.xcassets/white-black-icon.appiconset/icon_128x128.png"
    ))
    .ok()
    .and_then(|image| {
        let pixels = image.into_rgba8();
        let (width, height) = pixels.dimensions();
        window::icon::from_rgba(pixels.into_raw(), width, height).ok()
    });
    window::Settings {
        size: iced::Size::new(360.0, 302.0),
        min_size: Some(iced::Size::new(340.0, 240.0)),
        position: window::Position::Centered,
        #[cfg(target_os = "macos")]
        platform_specific: window::settings::PlatformSpecific {
            title_hidden: true,
            titlebar_transparent: true,
            fullsize_content_view: true,
        },
        exit_on_close_request: false,
        icon,
        ..Default::default()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Language {
    code: &'static str,
    name: &'static str,
    flag: &'static str,
}

impl fmt::Display for Language {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if cfg!(target_os = "macos") {
            write!(f, "{} {}", self.name, self.flag)
        } else {
            f.write_str(self.name)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Service {
    Google,
    Youdao,
    Ollama,
    OpenAi,
    DeepL,
    Named(usize),
    #[cfg(target_os = "macos")]
    AppleDictionary,
    #[cfg(target_os = "macos")]
    AppleTranslation,
    Dictionary(PathBuf),
}

impl Service {
    fn name(&self) -> &str {
        match self {
            Self::Google => "Google",
            Self::Youdao => "Youdao",
            Self::Ollama => "Ollama",
            Self::OpenAi => "OpenAI",
            Self::DeepL => "DeepL",
            Self::Named(index) => PROFILES[*index].name,
            #[cfg(target_os = "macos")]
            Self::AppleDictionary => "Apple Dictionary",
            #[cfg(target_os = "macos")]
            Self::AppleTranslation => "Apple Translation",
            Self::Dictionary(path) => path.file_stem().and_then(|s| s.to_str()).unwrap_or("MDict"),
        }
    }
}

enum Outcome {
    Pending,
    Text(String),
    NotFound,
    Error(String),
    Stopped,
}
struct Card {
    service: Service,
    model: Option<String>,
    token: u64,
    partial: String,
    media: dictionaries::Media,
    dictionary: Option<easydict_services::DictionaryEntry>,
    outcome: Outcome,
    expanded: bool,
    handle: Option<task::Handle>,
}
#[derive(Clone)]
struct Query {
    text: String,
    source: String,
    target: String,
}

struct App {
    main_window: window::Id,
    focused: bool,
    icon: Option<(window::Id, String)>,
    growth: easydict_platform::GrowthStage,
    layout_version: u64,
    query_size: iced::Size,
    preferences: Preferences,
    tray: tray::Tray,
    tray_active: bool,
    pinned: bool,
    actions_open: bool,
    dark: bool,
    adding_note: bool,
    dictionaries: dictionaries::Cache,
    listener: listener::Listener,
    listener_status: String,
    records: records::Records,
    section: Section,
    history_tab: bool,
    shortcuts: shortcuts::Shortcuts,
    pending_keys: std::collections::HashSet<String>,
    credentials: Credentials,
    editing: Option<(Preferences, Credentials)>,
    editor: text_editor::Content,
    languages: Vec<Language>,
    source_languages: Vec<Language>,
    target_languages: Vec<Language>,
    request: Option<Query>,
    generation: u64,
    cards: Vec<Card>,
    notice: Option<String>,
    ocr_running: bool,
    editor_version: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Section {
    General,
    Services,
    Records,
    Anki,
}
#[derive(Debug, Clone)]
enum Message {
    Focus(window::Id, bool),
    Actions,
    Link(easydict_platform::QuickLink),
    SelectionIcon(bool),
    Dropped(PathBuf),
    ImportCsv,
    Imported(bool, Result<Vec<records::Record>, String>),
    ExportCsv,
    ClearRecords,
    ConfirmClear(bool),
    SelectionChanged(Option<selection::Candidate>),
    DismissIcon(window::Id),
    QuerySelection(window::Id),
    Layout(u64, iced::Size, f32, f32),
    Edit(text_editor::Action),
    Submit,
    Clear,
    Swap,
    Stop(usize),
    Toggle(usize),
    Retry(usize),
    #[cfg(target_os = "linux")]
    ShortcutError(String),
    ListenerStatus(String),
    HttpEnabled(bool),
    HttpPort(String),
    EntryLink(String),
    Local(u64, usize, Result<Option<dictionaries::Definition>, String>),
    Delta(u64, usize, String),
    Complete(u64, usize, Result<Option<Translation>, String>),
    Source(Language),
    Target(Language),
    OpenPreferences,
    ClosePreferences,
    SavePreferences,
    Enable(Service, bool),
    Chinese(bool),
    Section(Section),
    HistoryTab(bool),
    HistoryEnabled(bool),
    Appearance(Option<bool>),
    AnkiEnabled(bool),
    AnkiUrl(String),
    AnkiDeck(String),
    AnkiModel(String),
    AnkiField(usize, bool, String),
    AddField,
    DeleteField(usize),
    AddNote(usize),
    NoteResult(Result<(), String>),
    EnableDictionary(PathBuf, bool),
    MoveDictionary(usize, usize),
    Primary(Language),
    Secondary(Language),
    NotebookDir(Option<PathBuf>),
    ChooseNotebook,
    DisableNotebook,
    Favorite(usize),
    DeleteRecord(bool, String),
    OpenRecord(records::Record),
    ProfileModel(usize, String),
    ProfileAccount(usize, String),
    ProfileKey(usize, keychain::Secret),
    Url(String),
    OllamaUrl(String),
    OllamaModel(String),
    OpenAiUrl(String),
    OpenAiModel(String),
    KeyAction(keychain::Slot, keychain::Action),
    KeyResult(
        keychain::Slot,
        String,
        keychain::Action,
        Result<Option<keychain::Secret>, String>,
    ),
    OpenAiKey(keychain::Secret),
    DeepLKey(keychain::Secret),
    PickDictionary,
    DictionaryPicked(Option<PathBuf>),
    RemoveDictionary(PathBuf),
    Copy(String),
    Speak(String, String),
    ActionFinished(Result<(), String>),
    PickImage,
    ImagePicked(Option<PathBuf>),
    Recognized(u64, Result<String, String>),
    ContentHeight(iced::Size),
    Theme(iced::theme::Mode),
    Drag,
    TraySettings,
    Quit,
    CloseWindow(window::Id),
    Pin,
    #[cfg(target_os = "linux")]
    TrayActive(bool),
    Capture,
    Selection,
    Show,
    ExternalDone(window::Id, window::Mode, u64, Result<String, String>),
    Escape,
}

impl App {
    fn new() -> (Self, Task<Message>) {
        let (preferences, notice) = match Preferences::load() {
            Ok(p) => (p, None),
            Err(e) => (Preferences::default(), Some(e)),
        };
        let (records, notice) = match records::Records::load() {
            Ok(records) => (records, notice),
            Err(e) => (records::Records::default(), Some(e)),
        };
        let (listener, run_listener) = listener::Listener::new();
        let tray = tray::Tray::install(preferences.chinese);
        let settings = main_settings();
        let query_size = settings.size;
        let (main_window, open) = window::open(settings);
        let mut app = Self {
            main_window,
            focused: true,
            icon: None,
            query_size,
            growth: Default::default(),
            layout_version: 0,
            tray_active: tray.active(),
            tray,
            pinned: false,
            actions_open: false,
            dark: false,
            adding_note: false,
            dictionaries: dictionaries::Cache::default(),
            listener,
            listener_status: String::new(),
            records,
            section: Section::General,
            history_tab: false,
            preferences,
            shortcuts: shortcuts::Shortcuts::install(),
            pending_keys: Default::default(),
            credentials: Credentials::default(),
            editing: None,
            editor: text_editor::Content::new(),
            languages: Vec::new(),
            source_languages: vec![],
            target_languages: vec![],
            request: None,
            generation: 0,
            cards: vec![],
            notice,
            ocr_running: false,
            editor_version: 0,
        };
        app.set_source_languages();
        app.configure_listener();
        let initial = std::env::args()
            .skip(1)
            .find(|s| s.starts_with("easydict://"))
            .map_or_else(Task::none, |s| Task::done(Message::Url(s)));
        (
            app,
            open.discard().chain(Task::batch([
                operation::focus("query"),
                initial,
                run_listener,
                iced::system::theme().map(Message::Theme),
            ])),
        )
    }

    fn set_source_languages(&mut self) {
        self.languages = LANGUAGES
            .iter()
            .map(|&(code, english)| {
                let (name, flag) = languages::label(code, english, self.preferences.chinese);
                Language { code, name, flag }
            })
            .collect();
        self.source_languages = vec![Language {
            flag: "🌐",
            code: "auto",
            name: self.label("Auto detect", "自动检测"),
        }];
        self.source_languages.extend_from_slice(&self.languages);
        self.target_languages = vec![Language {
            code: "auto",
            name: self.label("Auto select", "自动选择"),
            flag: self
                .languages
                .iter()
                .find(|l| l.code == self.preferences.primary)
                .map_or("🌐", |l| l.flag),
        }];
        self.target_languages.extend_from_slice(&self.languages);
    }

    fn target_for(&self, source: &str) -> String {
        let p = &self.preferences;
        if p.target != "auto" {
            return p.target.clone();
        }
        if source.split('-').next() == p.primary.split('-').next() {
            p.secondary.clone()
        } else {
            p.primary.clone()
        }
    }

    fn label(&self, en: &'static str, zh: &'static str) -> &'static str {
        if self.preferences.chinese { zh } else { en }
    }

    fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            iced::system::theme_changes().map(Message::Theme),
            window::events().filter_map(|(id, event)| match event {
                window::Event::FileDropped(path) => Some(Message::Dropped(path)),
                window::Event::Focused => Some(Message::Focus(id, true)),
                window::Event::Unfocused => Some(Message::Focus(id, false)),
                _ => None,
            }),
            if self.preferences.selection_icon
                && !self.focused
                && self.editing.is_none()
                && !self.ocr_running
                && std::env::var_os("WAYLAND_DISPLAY").is_none()
            {
                selection::events()
            } else {
                Subscription::none()
            },
            self.shortcuts.events(),
            instance::events(),
            self.tray.events(),
            window::close_requests().map(Message::CloseWindow),
            keyboard::listen().filter_map(|event| {
                let keyboard::Event::KeyPressed { key, modifiers, .. } = event else {
                    return None;
                };
                match key.as_ref() {
                    keyboard::Key::Character(",") if modifiers.command() => {
                        Some(Message::OpenPreferences)
                    }
                    keyboard::Key::Character("t") if modifiers.command() => Some(Message::Swap),
                    keyboard::Key::Named(keyboard::key::Named::Escape) => Some(Message::Escape),
                    _ => None,
                }
            }),
        ])
    }

    fn is_dark(&self) -> bool {
        self.editing
            .as_ref()
            .map(|(p, _)| p)
            .unwrap_or(&self.preferences)
            .dark_mode
            .unwrap_or(self.dark)
    }

    fn active_services(&self) -> Vec<Service> {
        let p = &self.preferences;
        let mut result: Vec<_> = p
            .active_dictionaries()
            .cloned()
            .map(Service::Dictionary)
            .collect();
        result.extend(
            [
                (Service::Youdao, p.youdao),
                (Service::Google, p.google),
                (Service::DeepL, p.deepl),
                (Service::Ollama, p.ollama),
                (Service::OpenAi, p.openai),
            ]
            .into_iter()
            .filter_map(|(s, on)| on.then_some(s)),
        );
        #[cfg(target_os = "macos")]
        result.extend(
            [
                (Service::AppleDictionary, p.system_dictionary),
                (Service::AppleTranslation, p.apple_translation),
            ]
            .into_iter()
            .filter_map(|(s, on)| on.then_some(s)),
        );
        for (i, profile) in PROFILES.iter().enumerate() {
            if p.profiles
                .get(profile.id)
                .is_some_and(|config| config.enabled)
            {
                result.push(Service::Named(i));
            }
        }
        result
    }

    fn model(&self, service: &Service) -> Option<String> {
        match service {
            Service::Ollama => Some(self.preferences.ollama_model.clone()),
            Service::OpenAi => Some(self.preferences.openai_model.clone()),
            Service::Named(i) => {
                let profile = &PROFILES[*i];
                self.preferences
                    .profiles
                    .get(profile.id)
                    .map(|c| c.model.as_str())
                    .filter(|s| !s.is_empty())
                    .or(profile.default_model)
                    .map(str::to_owned)
            }
            _ => None,
        }
    }

    fn provider(&self, service: &Service) -> Option<Provider> {
        match service {
            Service::Google => Some(Provider::Google),
            Service::Youdao => Some(Provider::Youdao),
            Service::Ollama => Some(Provider::Ollama {
                base_url: self.preferences.ollama_url.clone(),
                model: self.preferences.ollama_model.clone(),
            }),
            Service::OpenAi => Some(Provider::OpenAi {
                endpoint: self.preferences.openai_url.clone(),
                model: self.preferences.openai_model.clone(),
                api_key: self.credentials.openai.clone(),
            }),
            Service::DeepL => Some(Provider::DeepL {
                api_key: self.credentials.deepl.clone(),
            }),
            Service::Named(i) => {
                let profile = &PROFILES[*i];
                let config = self
                    .preferences
                    .profiles
                    .get(profile.id)
                    .cloned()
                    .unwrap_or_default();
                let key = self
                    .credentials
                    .profiles
                    .get(profile.id)
                    .map_or("", String::as_str);
                Some(profile.provider(&config.model, &config.account, key))
            }
            _ => None,
        }
    }

    fn configure_listener(&self) {
        let p = &self.preferences;
        if !p.http_enabled {
            self.listener.configure(None);
            return;
        }
        let Ok(port) = p.http_port.parse::<u16>() else {
            return;
        };
        let mut config = easydict_server::ServerConfig {
            dictionaries: p.active_dictionaries().cloned().collect(),
            ..Default::default()
        };
        #[cfg(target_os = "macos")]
        {
            config.apple_dictionary = p.system_dictionary;
            config.apple_translation = p.apple_translation;
        }
        if let Some(dir) = &p.notebook {
            let dir = dir.clone();
            config.on_translation = Some(std::sync::Arc::new(move |entry| {
                let query = Query {
                    text: entry.text,
                    source: entry.source,
                    target: entry.target,
                };
                if let Err(e) = records::append_vocabulary(&dir, &query, &entry.translation, None) {
                    eprintln!("Easydict notebook: {e}");
                }
            }));
        }
        for s in self.active_services() {
            let id = match &s {
                Service::Named(i) => PROFILES[*i].id,
                Service::OpenAi => "CustomOpenAI",
                _ => s.name(),
            };
            if let Some(provider) = self.provider(&s) {
                if matches!(s, Service::OpenAi) {
                    config.providers.insert("OpenAI".into(), provider.clone());
                }
                config.providers.insert(id.into(), provider);
            }
        }
        self.listener.configure(Some((port, config)));
    }

    fn cancel_queries(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        for card in &mut self.cards {
            if let Some(handle) = card.handle.take() {
                handle.abort();
                card.outcome = Outcome::Stopped;
            }
        }
    }

    fn query(&mut self) -> Task<Message> {
        let input = self.editor.text().trim().to_owned();
        if input.is_empty() || self.editing.is_some() {
            return Task::none();
        }
        self.cancel_queries();
        self.notice = None;
        let source = if self.preferences.source == "auto" {
            easydict_services::detect_language(&input)
                .unwrap_or("auto")
                .to_owned()
        } else {
            self.preferences.source.clone()
        };
        let target = self.target_for(&source);
        self.growth = Default::default();
        self.request = Some(Query {
            text: input,
            source,
            target,
        });
        if self.preferences.history_enabled
            && let Some(query) = &self.request
        {
            let record = records::Record::from_query(query, None);
            if let Err(e) = self.records.update(|r| r.remember(record)) {
                self.notice = Some(e);
            }
        }
        self.cards = self
            .active_services()
            .into_iter()
            .map(|service| Card {
                model: self.model(&service),
                token: 0,
                partial: String::new(),
                media: Default::default(),
                dictionary: None,
                service,
                expanded: true,
                outcome: Outcome::Pending,
                handle: None,
            })
            .collect();
        if self.cards.is_empty() {
            self.notice = Some(
                self.label(
                    "Enable a service or add a dictionary in Preferences.",
                    "请在设置中启用服务或添加词典。",
                )
                .to_owned(),
            );
        }
        Task::batch((0..self.cards.len()).map(|i| self.lookup(i)))
    }

    fn lookup(&mut self, index: usize) -> Task<Message> {
        let Some(query) = self.request.clone() else {
            return Task::none();
        };
        let Some(card) = self.cards.get(index) else {
            return Task::none();
        };
        if card.handle.is_some() {
            return Task::none();
        }
        let service = card.service.clone();
        let provider = self.provider(&service);
        let card = &mut self.cards[index];
        card.outcome = Outcome::Pending;
        card.expanded = true;
        card.partial.clear();
        card.media = Default::default();
        card.dictionary = None;
        self.generation = self.generation.wrapping_add(1);
        let generation = self.generation;
        card.token = generation;
        let dictionaries = self.dictionaries.clone();
        if let Service::Dictionary(path) = service {
            let work = Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || dictionaries.lookup(&path, &query.text))
                        .await
                        .map_err(|e| e.to_string())?
                },
                move |result| Message::Local(generation, index, result),
            );
            let (task, handle) = work.abortable();
            card.handle = Some(handle);
            return task;
        }
        let (tx, rx) = async_channel::unbounded();
        let pending = Task::perform(
            async move {
                if let Some(provider) = provider {
                    return easydict_services::translate_progressively(
                        &provider,
                        &query.text,
                        &query.source,
                        &query.target,
                        |chunk| {
                            let _ =
                                tx.try_send(Message::Delta(generation, index, chunk.to_owned()));
                        },
                    )
                    .await
                    .map(Some)
                    .map_err(|e| e.to_string());
                }
                tokio::task::spawn_blocking(move || match service {
                    #[cfg(target_os = "macos")]
                    Service::AppleDictionary => easydict_platform::system_definition(&query.text),
                    #[cfg(target_os = "macos")]
                    Service::AppleTranslation => easydict_platform::apple_translate(
                        &query.text,
                        &query.source,
                        &query.target,
                    )
                    .map(Some),
                    _ => Err::<Option<String>, String>("No translation backend selected.".into()),
                })
                .await
                .map_err(|e| e.to_string())?
                .map(|value| {
                    value.map(|text| Translation {
                        text,
                        dictionary_entry: None,
                    })
                })
            },
            move |result| Message::Complete(generation, index, result),
        );
        let (task, handle) =
            Task::batch([pending, Task::run(rx, std::convert::identity)]).abortable();
        card.handle = Some(handle);
        task
    }

    fn dismiss_icon(&mut self) -> Task<Message> {
        self.icon
            .take()
            .map_or_else(Task::none, |(id, _)| window::close(id))
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        if self.actions_open
            && !matches!(
                message,
                Message::Actions
                    | Message::Layout(..)
                    | Message::ContentHeight(..)
                    | Message::Theme(_)
                    | Message::Delta(..)
                    | Message::Complete(..)
            )
        {
            self.actions_open = false;
            if matches!(message, Message::Escape) {
                return Task::none();
            }
        }
        match message {
            Message::Actions => self.actions_open = !self.actions_open,
            Message::Link(link) => {
                let query = self.editor.text();
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || link.open(&query))
                            .await
                            .map_err(|e| e.to_string())?
                    },
                    Message::ActionFinished,
                );
            }
            Message::Focus(id, focused) if id == self.main_window => {
                self.focused = focused;
                if focused {
                    return self.dismiss_icon();
                }
            }
            Message::SelectionChanged(candidate) => {
                let close = self.dismiss_icon();
                if let Some(selection::Candidate {
                    position: Some(position),
                    text,
                }) = candidate
                    && !self.focused
                    && self.preferences.selection_icon
                    && self.editing.is_none()
                    && !self.ocr_running
                {
                    let (id, open) = selection::popup(position);
                    self.icon = Some((id, text));
                    return close.chain(open);
                }
                return close;
            }
            Message::DismissIcon(id) | Message::CloseWindow(id)
                if self.icon.as_ref().is_some_and(|i| i.0 == id) =>
            {
                return self.dismiss_icon();
            }
            Message::QuerySelection(id) if self.icon.as_ref().is_some_and(|i| i.0 == id) => {
                let Some((_, text)) = self.icon.take() else {
                    return Task::none();
                };
                self.editor = text_editor::Content::with_text(&text);
                self.editor_version = self.editor_version.wrapping_add(1);
                return window::close(id)
                    .chain(Task::batch([self.update(Message::Show), self.query()]));
            }
            Message::Edit(action) => {
                if action.is_edit() {
                    self.editor_version = self.editor_version.wrapping_add(1);
                }
                self.editor.perform(action);
            }
            Message::Submit => return self.query(),
            Message::Clear => {
                self.cancel_queries();
                self.editor = text_editor::Content::new();
                self.editor_version = self.editor_version.wrapping_add(1);
                self.cards.clear();
                self.notice = None;
                self.request = None;
                return window::resize(self.main_window, self.query_size)
                    .chain(operation::focus("query"));
            }
            Message::Source(lang) => self.preferences.source = lang.code.into(),
            Message::Target(lang) => self.preferences.target = lang.code.into(),
            Message::Swap if self.editing.is_none() => {
                let previous = if self.preferences.source == "auto" {
                    easydict_services::detect_language(&self.editor.text()).map(str::to_owned)
                } else {
                    Some(self.preferences.source.clone())
                };
                if let Some(previous) = previous {
                    let next = self.target_for(&previous);
                    self.preferences.target = previous;
                    self.preferences.source = next;
                }
            }
            Message::Swap => {}
            Message::Delta(token, index, chunk) => {
                if let Some(card) = self.cards.get_mut(index)
                    && card.token == token
                    && card.handle.is_some()
                {
                    card.partial.push_str(&chunk);
                }
            }
            Message::EntryLink(word) => {
                self.editor = text_editor::Content::with_text(&word);
                self.editor_version = self.editor_version.wrapping_add(1);
                return self.query();
            }
            Message::Local(token, i, result) => {
                if let Some(card) = self.cards.get_mut(i)
                    && card.token == token
                    && card.handle.is_some()
                {
                    let translation = result.map(|entry| {
                        entry.map(|definition| {
                            card.media = definition.media;
                            Translation {
                                text: definition.text,
                                dictionary_entry: None,
                            }
                        })
                    });
                    return self.update(Message::Complete(token, i, translation));
                }
            }
            Message::Complete(generation, i, result) => {
                if let Some(card) = self.cards.get_mut(i)
                    && card.token == generation
                    && card.handle.take().is_some()
                {
                    if let (Ok(Some(translation)), Some(dir), Some(query)) =
                        (&result, &self.preferences.notebook, &self.request)
                        && let Err(e) = records::append_vocabulary(
                            dir,
                            query,
                            &translation.text,
                            translation.dictionary_entry.as_ref(),
                        )
                    {
                        self.notice = Some(e);
                    }
                    card.outcome = match result {
                        Ok(Some(s)) => {
                            card.dictionary = s.dictionary_entry;
                            Outcome::Text(s.text)
                        }
                        Ok(None) => Outcome::NotFound,
                        Err(e) => Outcome::Error(e),
                    };
                }
            }

            Message::Stop(i) => {
                if let Some(card) = self.cards.get_mut(i)
                    && let Some(handle) = card.handle.take()
                {
                    handle.abort();
                    card.outcome = Outcome::Stopped;
                }
            }
            Message::Toggle(i) => {
                if let Some(card) = self.cards.get_mut(i) {
                    card.expanded = !card.expanded;
                }
            }
            Message::Retry(i) => return self.lookup(i),
            #[cfg(target_os = "linux")]
            Message::ShortcutError(e) => self.shortcuts.unavailable.push(e),
            Message::KeyAction(slot, action) => {
                if let Some((p, keys)) = &self.editing {
                    match slot.id(p) {
                        Ok(id) if self.pending_keys.insert(id.clone()) => {
                            return keychain::run(slot, id, action, slot.current(keys).into());
                        }
                        Ok(_) => {}
                        Err(e) => self.notice = Some(e),
                    }
                }
            }
            Message::KeyResult(slot, id, action, result) => {
                self.pending_keys.remove(&id);
                if matches!(action, keychain::Action::Forget)
                    && result.is_ok()
                    && slot.id(&self.preferences).as_ref() == Ok(&id)
                {
                    slot.set(&mut self.credentials, String::new());
                    self.configure_listener();
                }
                if let Some((p, keys)) = &mut self.editing
                    && slot.id(p).as_ref() == Ok(&id)
                {
                    match result {
                        Ok(Some(value)) => {
                            slot.set(keys, value.0);
                            self.notice = Some(
                                self.label(
                                    "Loaded from the system key store.",
                                    "已从系统密钥库读取。",
                                )
                                .into(),
                            );
                        }
                        Ok(None) if matches!(action, keychain::Action::Forget) => {
                            slot.set(keys, String::new());

                            self.notice = Some(
                                self.label(
                                    "Removed from the system key store.",
                                    "已从系统密钥库移除。",
                                )
                                .into(),
                            );
                        }
                        Ok(None) if matches!(action, keychain::Action::Save) => {
                            self.notice = Some(
                                self.label("Saved in the system key store.", "已存入系统密钥库。")
                                    .into(),
                            )
                        }
                        Ok(None) => {
                            self.notice = Some(
                                self.label("No saved key.", "系统密钥库中没有此密钥。")
                                    .into(),
                            )
                        }
                        Err(e) => self.notice = Some(e),
                    }
                }
            }
            Message::ListenerStatus(s) => self.listener_status = s,
            Message::Url(url) => match easydict_platform::query_from_url(&url) {
                Ok(value) => {
                    self.editor = text_editor::Content::with_text(&value);
                    self.editor_version = self.editor_version.wrapping_add(1);
                    self.editing = None;
                    let show = self.update(Message::Show);
                    return Task::batch([show, self.query()]);
                }
                Err(e) => self.notice = Some(e),
            },
            Message::AddNote(i) if self.preferences.anki.enabled && !self.adding_note => {
                let (Some(query), Some(card)) = (&self.request, self.cards.get(i)) else {
                    return Task::none();
                };
                let Outcome::Text(value) = &card.outcome else {
                    return Task::none();
                };
                let config = &self.preferences.anki;
                let dictionary = self.provider(&card.service).is_none();
                match config.note(&query.text, value, dictionary, card.dictionary.as_ref()) {
                    Ok(note) => {
                        let endpoint = config.endpoint.clone();
                        self.adding_note = true;
                        return Task::perform(
                            async move { easydict_services::anki::add_note(&endpoint, note).await },
                            Message::NoteResult,
                        );
                    }
                    Err(error) => self.notice = Some(error),
                }
            }
            Message::NoteResult(result) => {
                self.adding_note = false;
                self.notice = Some(match result {
                    Ok(()) => self.label("Added to Anki.", "已添加到 Anki。").to_owned(),
                    Err(error) => format!("Anki: {error}"),
                });
            }
            Message::Favorite(i) => {
                if let (Some(query), Some(card)) = (&self.request, self.cards.get(i))
                    && let Outcome::Text(value) = &card.outcome
                {
                    let record = records::Record::from_query(query, Some(value.clone()));
                    if let Err(e) = self.records.update(|r| {
                        if !r.favorites.iter().any(|f| f.text == record.text) {
                            r.favorites.insert(0, record);
                        }
                    }) {
                        self.notice = Some(e);
                    }
                }
            }
            Message::DeleteRecord(history, term) => {
                if let Err(e) = self.records.update(|r| {
                    (if history {
                        &mut r.history
                    } else {
                        &mut r.favorites
                    })
                    .retain(|q| q.text != term)
                }) {
                    self.notice = Some(e);
                }
            }
            Message::OpenRecord(record) => {
                self.editing = None;
                self.editor = text_editor::Content::with_text(&record.text);
                self.editor_version = self.editor_version.wrapping_add(1);
                self.preferences.source = record.source;
                self.preferences.target = record.target;
                return self.query();
            }
            Message::ExportCsv => {
                let history = self.history_tab;
                let data = if history {
                    &self.records.history
                } else {
                    &self.records.favorites
                }
                .clone();
                let label = if history { "History" } else { "Favorites" };
                let name = format!(
                    "Easydict {label} {}.csv",
                    chrono::Local::now().format("%Y-%m-%d %H-%M-%S")
                );
                let chinese = self.preferences.chinese;
                return Task::perform(
                    async move {
                        if let Some(file) = rfd::AsyncFileDialog::new()
                            .set_file_name(name)
                            .add_filter("CSV", &["csv"])
                            .save_file()
                            .await
                        {
                            tokio::task::spawn_blocking(move || {
                                records::export(file.path(), &data, chinese)
                            })
                            .await
                            .map_err(|e| e.to_string())??;
                        }
                        Ok(())
                    },
                    Message::ActionFinished,
                );
            }
            Message::ImportCsv => {
                let history = self.history_tab;
                return Task::perform(
                    async {
                        if let Some(file) = rfd::AsyncFileDialog::new()
                            .add_filter("CSV", &["csv"])
                            .pick_file()
                            .await
                        {
                            tokio::task::spawn_blocking(move || records::import(file.path()))
                                .await
                                .map_err(|e| e.to_string())?
                        } else {
                            Ok(vec![])
                        }
                    },
                    move |result| Message::Imported(history, result),
                );
            }
            Message::Imported(history, result) => match result {
                Ok(rows) if !rows.is_empty() => {
                    self.notice = self
                        .records
                        .update(|records| {
                            let list = if history {
                                &mut records.history
                            } else {
                                &mut records.favorites
                            };
                            let mut seen: std::collections::HashSet<_> =
                                list.iter().map(|r| r.text.clone()).collect();
                            list.extend(rows.into_iter().filter(|r| seen.insert(r.text.clone())));
                        })
                        .err();
                }
                Err(error) => self.notice = Some(error),
                _ => {}
            },
            Message::ClearRecords => {
                let history = self.history_tab;
                let description = if history {
                    self.label("Clear all history?", "清空全部查询历史？")
                } else {
                    self.label("Delete all favorites?", "删除全部收藏？")
                };
                return Task::future(async move {
                    let choice = rfd::AsyncMessageDialog::new()
                        .set_title("Easydict")
                        .set_description(description)
                        .set_buttons(rfd::MessageButtons::OkCancel)
                        .show()
                        .await;
                    if choice == rfd::MessageDialogResult::Ok {
                        Some(Message::ConfirmClear(history))
                    } else {
                        None
                    }
                })
                .and_then(Task::done);
            }
            Message::ConfirmClear(history) => {
                self.notice = self
                    .records
                    .update(|records| {
                        if history {
                            records.history.clear()
                        } else {
                            records.favorites.clear()
                        }
                    })
                    .err()
            }
            Message::HistoryTab(history) => self.history_tab = history,
            Message::Section(s) => self.section = s,
            Message::ChooseNotebook => {
                return Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .pick_folder()
                            .await
                            .map(|f| f.path().to_owned())
                    },
                    Message::NotebookDir,
                );
            }
            Message::OpenPreferences => {
                if self.editing.is_none() {
                    self.editing = Some((self.preferences.clone(), self.credentials.clone()));
                    self.notice = None;
                    return Task::batch([
                        self.dismiss_icon(),
                        window::resize(self.main_window, iced::Size::new(580., 550.)),
                    ]);
                }
            }
            Message::ClosePreferences => {
                self.editing = None;
                self.notice = None;
                return window::resize(self.main_window, self.query_size)
                    .chain(operation::focus("query"));
            }
            Message::SavePreferences => {
                if let Some((p, keys)) = &self.editing {
                    if p.http_enabled && !matches!(p.http_port.parse::<u16>(), Ok(1..=65535)) {
                        self.notice = Some(
                            self.label("Choose a port from 1 to 65535.", "端口应为 1 至 65535。")
                                .into(),
                        );
                        return Task::none();
                    }
                    if let Err(e) = p.save() {
                        self.notice = Some(e);
                        return Task::none();
                    }
                    let changed = p.dictionaries != self.preferences.dictionaries
                        || p.disabled_dictionaries != self.preferences.disabled_dictionaries;
                    self.preferences = p.clone();
                    self.credentials = keys.clone();
                    self.editing = None;
                    if changed {
                        self.cancel_queries();
                        self.cards.clear();
                        self.request = None;
                        self.dictionaries = Default::default();
                    }
                    self.set_source_languages();
                    self.configure_listener();
                    self.notice = None;
                    return window::resize(self.main_window, self.query_size)
                        .chain(operation::focus("query"));
                }
            }
            Message::Dropped(path) => {
                let ext = path
                    .extension()
                    .and_then(|v| v.to_str())
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                if matches!(ext.as_str(), "mdx" | "mdd") {
                    let resize = self.update(Message::OpenPreferences);
                    self.section = Section::Services;
                    return Task::batch([
                        resize,
                        self.update(Message::DictionaryPicked(Some(path))),
                    ]);
                }
                if self.editing.is_none()
                    && matches!(
                        ext.as_str(),
                        "png" | "jpg" | "jpeg" | "bmp" | "tiff" | "webp"
                    )
                {
                    return self.update(Message::ImagePicked(Some(path)));
                }
            }
            Message::PickDictionary => {
                return Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .add_filter("MDict", &["mdx", "mdd"])
                            .pick_file()
                            .await
                            .map(|f| f.path().to_owned())
                    },
                    Message::DictionaryPicked,
                );
            }
            Message::Copy(value) => return iced::clipboard::write(value),
            Message::Speak(value, lang) => {
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || easydict_platform::speak(&value, &lang))
                            .await
                            .map_err(|e| e.to_string())?
                    },
                    Message::ActionFinished,
                );
            }
            Message::ActionFinished(result) => self.notice = result.err(),
            Message::ContentHeight(size) if self.editing.is_none() => {
                self.layout_version = self.layout_version.wrapping_add(1);
                let version = self.layout_version;
                let id = self.main_window;
                return window::size(id).then(move |current| {
                    window::monitor_size(id).map(move |monitor| {
                        Message::Layout(
                            version,
                            current,
                            (size.height + 30.).ceil(),
                            monitor.map_or(900., |s| s.height),
                        )
                    })
                });
            }
            Message::Layout(version, current, content, screen)
                if version == self.layout_version && self.editing.is_none() =>
            {
                let cap = (screen * 0.8).max(240.);
                let height = if self.cards.is_empty() && self.notice.is_none() {
                    302.0_f32.min(cap)
                } else if !self.pinned
                    && self
                        .cards
                        .iter()
                        .any(|c| c.handle.is_some() && !c.partial.is_empty())
                {
                    let (height, next) = easydict_platform::streaming_viewport(
                        content.into(),
                        current.height.into(),
                        screen.into(),
                        cap.into(),
                        self.growth,
                    );
                    self.growth = next;
                    height as f32
                } else {
                    content.clamp(302.0_f32.min(cap), cap)
                };
                self.query_size = iced::Size::new(current.width, height);
                if (current.height - height).abs() > 1.0 {
                    return window::resize(self.main_window, self.query_size);
                }
            }
            Message::ContentHeight(_) => {}
            Message::Theme(mode) => self.dark = matches!(mode, iced::theme::Mode::Dark),
            Message::Drag => return window::oldest().and_then(window::drag),
            Message::Pin => {
                self.pinned = !self.pinned;
                let level = if self.pinned {
                    window::Level::AlwaysOnTop
                } else {
                    window::Level::Normal
                };
                return window::oldest().and_then(move |id| window::set_level(id, level));
            }
            Message::TraySettings => {
                let s = self.update(Message::OpenPreferences);
                return self.update(Message::Show).chain(s);
            }
            Message::Quit => return iced::exit(),
            Message::CloseWindow(id) if id == self.main_window => {
                return if self.tray_active {
                    window::set_mode(id, window::Mode::Hidden)
                } else {
                    iced::exit()
                };
            }
            #[cfg(target_os = "linux")]
            Message::TrayActive(active) => {
                self.tray_active = active;
                if !active {
                    return self.update(Message::Show);
                }
            }
            Message::Show => {
                return window::oldest().and_then(|id| {
                    Task::batch([
                        window::set_mode(id, window::Mode::Windowed),
                        window::gain_focus(id),
                        operation::focus("query"),
                    ])
                });
            }
            Message::Capture | Message::Selection
                if !self.ocr_running && self.editing.is_none() =>
            {
                let language = self.preferences.source.clone();
                let version = self.editor_version;
                let capture = matches!(message, Message::Capture);
                self.ocr_running = true;
                self.notice = None;
                return window::oldest().and_then(move |id| {
                    let language = language.clone();
                    window::mode(id).then(move |original_mode| {
                        let language = language.clone();
                        window::set_mode(id, window::Mode::Hidden).chain(Task::perform(
                            async move {
                                tokio::time::sleep(std::time::Duration::from_millis(180)).await;
                                tokio::task::spawn_blocking(move || {
                                    if capture {
                                        easydict_platform::capture_text(&language)
                                    } else {
                                        easydict_platform::selected_text()
                                    }
                                })
                                .await
                                .map_err(|e| e.to_string())?
                            },
                            move |result| Message::ExternalDone(id, original_mode, version, result),
                        ))
                    })
                });
            }
            Message::ExternalDone(id, mode, version, result) => {
                return window::set_mode(
                    id,
                    if result.is_ok() {
                        window::Mode::Windowed
                    } else {
                        mode
                    },
                )
                .chain(window::gain_focus(id))
                .chain(self.update(Message::Recognized(version, result)));
            }
            Message::Capture | Message::Selection => {}
            Message::PickImage if !self.ocr_running => {
                return Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .add_filter("Image", &["png", "jpg", "jpeg", "bmp", "tiff", "webp"])
                            .pick_file()
                            .await
                            .map(|f| f.path().to_owned())
                    },
                    Message::ImagePicked,
                );
            }
            Message::ImagePicked(Some(path)) if !self.ocr_running => {
                let language = self.preferences.source.clone();
                let version = self.editor_version;
                self.ocr_running = true;
                self.notice = None;
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            easydict_platform::recognize_image(&path, &language)
                        })
                        .await
                        .map_err(|e| e.to_string())?
                    },
                    move |r| Message::Recognized(version, r),
                );
            }
            Message::ImagePicked(_) | Message::PickImage => {}
            Message::Recognized(version, result) => {
                self.ocr_running = false;
                match result {
                    Ok(value) if self.editor_version == version && !value.trim().is_empty() => {
                        self.editor = text_editor::Content::with_text(&value);
                        self.editor_version = self.editor_version.wrapping_add(1);
                        return self.query();
                    }
                    Ok(_) if self.editor_version != version => {
                        self.notice = Some(
                            self.label(
                                "OCR finished after the input was edited.",
                                "识别期间输入已更改。",
                            )
                            .into(),
                        )
                    }
                    Ok(_) => {
                        self.notice =
                            Some(self.label("No text recognized.", "未识别到文字。").into())
                    }
                    Err(e) => self.notice = Some(e),
                }
            }
            Message::Escape if self.editing.is_some() => {
                return self.update(Message::ClosePreferences);
            }
            Message::Escape if self.cards.iter().any(|c| c.handle.is_some()) => {
                self.cancel_queries()
            }
            Message::Escape => return self.update(Message::CloseWindow(self.main_window)),
            msg => {
                if let Some((p, keys)) = &mut self.editing {
                    match msg {
                        Message::Enable(Service::Google, value) => p.google = value,
                        Message::Enable(Service::Youdao, value) => p.youdao = value,
                        Message::Enable(Service::Ollama, value) => p.ollama = value,
                        Message::Enable(Service::OpenAi, value) => p.openai = value,
                        Message::Enable(Service::DeepL, value) => p.deepl = value,
                        Message::OllamaUrl(s) => p.ollama_url = s,
                        Message::OllamaModel(s) => p.ollama_model = s,
                        Message::OpenAiUrl(s) => {
                            if p.openai_url != s {
                                keys.openai.clear();
                            }
                            p.openai_url = s;
                        }
                        Message::OpenAiModel(s) => p.openai_model = s,
                        Message::OpenAiKey(s) => keys.openai = s.0,
                        Message::DeepLKey(s) => keys.deepl = s.0,
                        Message::Chinese(v) => p.chinese = v,
                        Message::HistoryEnabled(v) => p.history_enabled = v,
                        Message::SelectionIcon(v) => p.selection_icon = v,
                        Message::Primary(v) => p.primary = v.code.into(),
                        Message::Secondary(v) => p.secondary = v.code.into(),
                        Message::HttpEnabled(v) => p.http_enabled = v,
                        Message::HttpPort(v) => p.http_port = v,
                        Message::NotebookDir(Some(dir)) => p.notebook = Some(dir),
                        Message::DisableNotebook => p.notebook = None,
                        #[cfg(target_os = "macos")]
                        Message::Enable(Service::AppleDictionary, v) => p.system_dictionary = v,
                        #[cfg(target_os = "macos")]
                        Message::Enable(Service::AppleTranslation, v) => p.apple_translation = v,
                        Message::Enable(Service::Named(i), v) => {
                            p.profiles.entry(PROFILES[i].id.into()).or_default().enabled = v
                        }
                        Message::ProfileModel(i, v) => {
                            p.profiles.entry(PROFILES[i].id.into()).or_default().model = v
                        }
                        Message::ProfileAccount(i, v) => {
                            p.profiles.entry(PROFILES[i].id.into()).or_default().account = v
                        }
                        Message::ProfileKey(i, v) => {
                            keys.profiles.insert(PROFILES[i].id.into(), v.0);
                        }
                        Message::DictionaryPicked(Some(path)) => {
                            match dictionaries::headword_path(path) {
                                Ok(path) if !p.dictionaries.contains(&path) => {
                                    p.dictionaries.push(path)
                                }
                                Ok(_) => self.dictionaries = Default::default(),
                                Err(error) => self.notice = Some(error),
                            }
                        }
                        Message::Appearance(mode) => p.dark_mode = mode,
                        Message::AnkiEnabled(v) => p.anki.enabled = v,
                        Message::AnkiUrl(v) => p.anki.endpoint = v,
                        Message::AnkiDeck(v) => p.anki.deck = v,
                        Message::AnkiModel(v) => p.anki.model = v,
                        Message::AnkiField(i, is_name, value) => {
                            if let Some(field) = p.anki.fields.get_mut(i) {
                                if is_name {
                                    field.0 = value
                                } else {
                                    field.1 = value
                                }
                            }
                        }
                        Message::AddField => p.anki.fields.push(Default::default()),
                        Message::DeleteField(i) if i < p.anki.fields.len() => {
                            p.anki.fields.remove(i);
                        }
                        Message::EnableDictionary(path, enabled) => {
                            if enabled {
                                p.disabled_dictionaries.remove(&path);
                            } else {
                                p.disabled_dictionaries.insert(path);
                            }
                        }
                        Message::MoveDictionary(i, j)
                            if i < p.dictionaries.len() && j < p.dictionaries.len() =>
                        {
                            p.dictionaries.swap(i, j)
                        }
                        Message::RemoveDictionary(path) => {
                            p.dictionaries.retain(|p| p != &path);
                            p.disabled_dictionaries.remove(&path);
                        }
                        _ => {}
                    }
                }
            }
        }
        Task::none()
    }
}
