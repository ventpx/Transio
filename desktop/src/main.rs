#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[cfg(target_os = "macos")]
mod accessibility;
mod capture;
mod diagnostics;
mod dictionaries;
#[cfg(windows)]
mod installer;
mod instance;
mod integration;
mod keychain;
mod languages;
mod listener;
mod migration;
mod preview;
mod recognition;
mod records;
#[cfg(target_os = "macos")]
mod replacement;
mod selection;
mod settings;
mod shortcuts;
mod theme;
mod tray;
mod update;
mod view;
mod windows;
use diagnostics::{Kind as LogKind, emit};
use settings::{OptionKey, Position, WindowKind};
use windows::Pane;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Mode {
    #[default]
    Standard,
    Dictionary,
    Sentence,
    Polishing,
    Summary,
    Explain,
}

use std::{fmt, path::PathBuf, sync::Arc};

use iced::{
    Subscription, Task, keyboard, task,
    widget::{operation, text_editor},
    window,
};
use settings::{Credentials, Preferences};
use transio_platform::SelectionError;
use transio_services::{LANGUAGES, PROFILES, Provider, ServiceError, Translation};

fn main() -> iced::Result {
    #[cfg(windows)]
    if let Some(setup) = installer::start() {
        return setup;
    }
    let _instance = match instance::start(std::env::args().nth(1)) {
        Ok(Some(primary)) => primary,
        Ok(None) => return Ok(()),
        Err(e) => {
            eprintln!("Transio: {e}");
            std::process::exit(1);
        }
    };
    iced::daemon(App::new, App::route, view::view)
        .title(|app: &App, id| {
            if app.studio.owns(id) {
                app.studio.title(id, app.preferences.chinese).into()
            } else if app.preview.id == Some(id) {
                app.label("Transio · OCR Preview", "Transio · OCR 预览")
                    .into()
            } else if app.settings_id == Some(id) {
                format!("Transio · {}", app.section.name(app))
            } else if let Some(pane) = app.pane(id) {
                match pane.kind {
                    WindowKind::Main => "Transio",
                    WindowKind::Mini => "Transio Mini",
                    WindowKind::Fixed => "Transio Fixed",
                }
                .to_owned()
            } else {
                "Transio Selection".to_owned()
            }
        })
        .theme(|app: &App, _| {
            if app.is_dark() {
                theme::Theme::new(iced::Theme::Dark)
            } else {
                theme::Theme::new(iced::Theme::Light)
            }
        })
        .style(|_: &App, theme: &theme::Theme| iced::theme::Style {
            background_color: theme::canvas(theme),
            text_color: theme::ink(theme),
        })
        .subscription(App::subscription)
        .run()
}

const APP_ICON_BYTES: &[u8] = include_bytes!("../assets/Transio-128.png");

fn window_icon() -> Option<window::Icon> {
    static ICON: std::sync::LazyLock<Option<window::Icon>> = std::sync::LazyLock::new(|| {
        image::load_from_memory(APP_ICON_BYTES)
            .ok()
            .and_then(|image| {
                let pixels = image.into_rgba8();
                let (width, height) = pixels.dimensions();
                window::icon::from_rgba(pixels.into_raw(), width, height).ok()
            })
    });
    ICON.clone()
}

fn main_settings() -> window::Settings {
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
        #[cfg(target_os = "linux")]
        platform_specific: window::settings::PlatformSpecific {
            application_id: "transio".into(),
            ..Default::default()
        },
        exit_on_close_request: false,
        icon: window_icon(),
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
    fn key(&self) -> String {
        match self {
            Self::Named(i) => PROFILES[*i].id.into(),
            Self::Dictionary(_) => "MDict".into(),
            _ => self.name().to_owned(),
        }
    }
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

fn provider_result(
    result: Result<Translation, ServiceError>,
    chinese: bool,
) -> Result<Option<Translation>, String> {
    match result {
        Ok(translation) => Ok(Some(translation)),
        Err(ServiceError::NoDictionaryEntry) => Ok(None),
        Err(ServiceError::RateLimited(until)) => {
            let time = until.format("%H:%M:%S");
            Err(if chinese {
                format!("服务暂时限流，请在 {time} 后重试。")
            } else {
                format!("Service temporarily rate limited. Try again after {time}.")
            })
        }
        Err(ServiceError::Status(reqwest::StatusCode::TOO_MANY_REQUESTS)) => Err(if chinese {
            "服务暂时限流，请稍后重试。".into()
        } else {
            "Service temporarily rate limited. Please try again later.".into()
        }),
        Err(error) => Err(error.to_string()),
    }
}

// A burst of tokens needs only one pending wake-up. The first chunk is
// immediate, subsequent frames drain accumulated UTF-8 in order.
fn streaming_text() -> (
    impl Fn(&str) + Send + 'static,
    impl iced::futures::Stream<Item = String> + Send + 'static,
) {
    let (tx, rx) = async_channel::bounded(1);
    let buffer = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
    let writer = buffer.clone();
    let push = move |chunk: &str| {
        let mut text = writer.lock().unwrap();
        if text.is_empty() && !chunk.is_empty() {
            let _ = tx.try_send(());
        }
        text.push_str(chunk);
    };
    let stream =
        iced::futures::stream::unfold((rx, tokio::time::Instant::now()), move |(rx, next)| {
            let buffer = buffer.clone();
            async move {
                rx.recv().await.ok()?;
                if next > tokio::time::Instant::now() {
                    tokio::time::sleep_until(next).await;
                }
                let text = std::mem::take(&mut *buffer.lock().unwrap());
                let next = tokio::time::Instant::now() + std::time::Duration::from_millis(32);
                Some((text, (rx, next)))
            }
        });
    (push, stream)
}

struct Card {
    service: Service,
    model: Option<String>,
    token: u64,
    partial: String,
    media: dictionaries::Media,
    dictionary: Option<transio_services::DictionaryEntry>,
    outcome: Outcome,
    expanded: bool,
    handle: Option<task::Handle>,
}
struct Query {
    text: String,
    source: String,
    target: String,
}

struct App {
    title_bar: windows::TitleBar,
    main_window: window::Id,
    focused: Option<window::Id>,
    current: Pane,
    others: Vec<Pane>,
    settings_id: Option<window::Id>,
    record_search: String,
    service_search: String,
    service_kind: WindowKind,
    service_detail: Option<Service>,
    blocked_input: String,
    pending_import: Option<Box<migration::Import>>,
    metadata: Option<transio_services::anki::Metadata>,
    studio: capture::Studio,
    preview: preview::Preview,
    #[cfg(target_os = "macos")]
    replacing: bool,
    #[cfg(target_os = "macos")]
    apple_names: Vec<String>,
    #[cfg(target_os = "macos")]
    voices: Vec<(String, String)>,
    updater: update::State,

    icon: Option<(window::Id, String)>,

    preferences: Preferences,
    tray: tray::Tray,
    tray_active: bool,

    dark: bool,
    adding_note: bool,
    dictionaries: dictionaries::Cache,
    dictionary_titles: std::collections::HashMap<PathBuf, String>,
    listener: listener::Listener,
    listener_status: String,
    records: records::Store,
    section: Section,
    history_tab: bool,
    shortcuts: shortcuts::Shortcuts,
    pending_keys: std::collections::HashSet<String>,
    credentials: Credentials,
    editing: Option<(Preferences, Credentials)>,

    languages: Vec<Language>,
    source_languages: Vec<Language>,
    target_languages: Vec<Language>,

    generation: u64,

    ocr_running: bool,
    ocr_test: Option<recognition::OcrTest>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Section {
    General,
    Services,
    Records,
    Anki,
    Disabled,
    Shortcut,
    Studio,
    Advanced,
    Privacy,
    About,
}
#[cfg(target_os = "macos")]
#[derive(Debug, Clone, Copy)]
enum PrivacyPanel {
    Accessibility,
    ScreenRecording,
}

#[derive(Debug, Clone)]
enum Message {
    In(window::Id, Box<Message>),
    HideIfInactive(window::Id),
    Window(WindowKind, Option<String>),
    Present(Option<String>),
    SelectionReady(WindowKind, Option<u64>, Result<String, SelectionError>),
    SelectionError(u64, SelectionError),
    #[cfg(target_os = "macos")]
    DismissSelectionError,
    Clipboard,
    Favorites,
    CaptureOnly,
    Studio(capture::Action),
    CaptureConfig(capture::Config),
    Preview(preview::Action),
    #[cfg(target_os = "macos")]
    Replace(bool),
    #[cfg(target_os = "macos")]
    Replaced(Result<(), SelectionError>),
    #[cfg(target_os = "macos")]
    ReplacementModel(usize, String),
    ClipboardOcr,
    ToggleSelection,
    ToggleInput,
    ToggleLanguages,
    SetMode(Mode),
    Debounced(u64),
    CopyFirst,
    Number(usize),
    HidePane,
    FocusInput,
    CopyInput,
    SpeakInput,
    SpeakResult(usize),
    ClearInput,
    FontStep(i8),
    AnkiFirst,
    DictionaryAnchor(iced::widget::Id),
    DictionaryAudio(dictionaries::Audio),
    OcrEngine(settings::OcrEngine),
    OcrModel(String),
    ConfigureOcr(Service),
    TestOcr,
    OcrTested(std::time::Instant, Result<bool, String>),
    SetOption(OptionKey, bool),
    Shortcut(usize, String),
    ResetShortcuts,
    SelectionWindow(bool, WindowKind),
    Position(bool, Position),
    MaxHeight(u8),
    FontSize(u8),
    RecordSearch(String),
    ServiceSearch(String),
    ServiceKind(WindowKind),
    ServiceDetail(Option<Service>),
    Inherit,
    BlockedInput(String),
    AddBlocked,
    RemoveBlocked(String),
    Minimum(usize),
    Excluded(String),
    Detection(transio_services::Detection),
    Detected(u64, u64, String, String),
    Pronunciation(String),
    ServiceMove(String, bool),
    #[cfg(target_os = "macos")]
    AppleName(String, bool),
    #[cfg(target_os = "macos")]
    Voice(String),
    #[cfg(target_os = "macos")]
    AppleNames(Result<Vec<String>, String>),
    #[cfg(target_os = "macos")]
    Voices(Result<Vec<(String, String)>, String>),
    RefreshAnki,
    Metadata(
        String,
        String,
        Result<transio_services::anki::Metadata, String>,
    ),
    Migrate(bool),
    Migrated(
        Option<window::Id>,
        Option<Vec<u8>>,
        Result<Option<Box<migration::Import>>, String>,
    ),
    Update(update::Action),
    Project,
    #[cfg(target_os = "macos")]
    PrivacyPanel(PrivacyPanel),
    #[cfg(target_os = "macos")]
    RepairAccessibility,
    #[cfg(target_os = "macos")]
    RefreshAccessibility,

    Focus(window::Id, bool),
    #[cfg(target_os = "macos")]
    TitleBar(windows::TitleBar),
    Composing(window::Id, bool),
    Actions,
    MenuKey(keyboard::key::Named),
    BrowserSearch,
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
    OpenRecord(String, String, String),
    RecordsLoaded(window::Id, Result<Arc<records::Records>, String>),
    ProfileModel(usize, String),
    ProfileAccount(usize, String),
    ProfileKey(usize, keychain::Secret),
    Url(String),
    OllamaUrl(String),
    OllamaModel(String),
    OpenAiUrl(String),
    OpenAiModel(String),
    KeyAction(keychain::Slot, keychain::Action),
    #[cfg(windows)]
    KeysStored(
        window::Id,
        bool,
        Vec<(String, keychain::Secret)>,
        Result<(), String>,
    ),
    KeyResult(
        keychain::Slot,
        String,
        keychain::Action,
        Result<Option<keychain::Secret>, String>,
    ),
    OpenAiKey(keychain::Secret),
    GoogleKey(keychain::Secret),
    DeepLKey(keychain::Secret),
    DictionaryTitles(window::Id, Vec<(PathBuf, String)>),
    PickDictionary,
    DictionaryPicked(Option<window::Id>, Option<PathBuf>),
    DictionaryChecked(Option<window::Id>, WindowKind, Result<PathBuf, String>),
    RemoveDictionary(PathBuf),
    CopyResult(usize),
    DismissCopy(std::time::Instant),
    Paste,
    PasteReady(u64, Option<String>),
    ManageServices,
    Find,
    Traverse(bool),
    Speak(String, String),
    ActionFinished(Result<(), String>),
    PickImage,
    ImagePicked(Option<PathBuf>),
    Recognized(u64, Result<String, String>),
    ContentHeight(iced::Size),
    Theme(iced::theme::Mode),
    Drag,
    DragPreferences,
    TraySettings,
    Quit,
    CloseWindow(window::Id),
    Pin,
    #[cfg(target_os = "linux")]
    TrayActive(bool),
    Capture,
    Selection,
    Show,
    CaptureStopped(window::Mode, Option<String>),
    ScreenshotReady(u64, PathBuf),
    ScreenshotPreview(u64, Option<iced::widget::image::Handle>),
    SilentOcrDone(window::Mode, Result<String, String>),
    Escape,
}

impl App {
    fn new() -> (Self, Task<Message>) {
        emit(LogKind::Info, "App::new", "Starting Transio");
        let (preferences, notice) = match Preferences::load() {
            Ok(p) => (p, None),
            Err(e) => (Preferences::default(), Some(e)),
        };
        // Restore before opening the first window, handling a URL or starting the listener.
        #[cfg(windows)]
        let (credentials, notice) = {
            let (keys, warning) =
                keychain::restore(&preferences, transio_services::credentials::load);
            (keys, notice.or(warning))
        };
        #[cfg(not(windows))]
        let credentials = Credentials::default();
        let (records, notice) = match records::Store::load() {
            Ok(records) => (records, notice),
            Err(e) => (records::Store::default(), Some(e)),
        };
        if notice.is_some() {
            emit(
                LogKind::Warn,
                "App::new",
                "Could not load all preferences or records",
            );
        }
        let (listener, run_listener) = listener::Listener::new();
        let shortcuts = shortcuts::Shortcuts::install(&preferences.active_keys());
        let tray =
            tray::Tray::install(preferences.chinese, &shortcuts, preferences.capture.enabled);
        let tray_active = tray.active();
        let mut settings = main_settings();
        let show_main = !tray_active || !OptionKey::HideMain.enabled(&preferences);
        settings.visible = show_main;
        if OptionKey::Pinned.enabled(&preferences) {
            settings.level = window::Level::AlwaysOnTop;
        }
        let updater = update::State::startup();
        let check = updater.automatic(&preferences);
        if !shortcuts.unavailable.is_empty() {
            emit(
                LogKind::Warn,
                "Shortcuts::install",
                "Some keyboard shortcuts are unavailable",
            );
        }
        let query_size = settings.size;
        let (main_window, open) = window::open(settings);
        let mut app = Self {
            title_bar: windows::TitleBar::default(),
            main_window,
            focused: show_main.then_some(main_window),
            current: Pane {
                notice,
                ..Pane::new(main_window, WindowKind::Main, &preferences, query_size)
            },
            others: vec![],
            settings_id: None,
            record_search: String::new(),
            service_search: String::new(),
            service_kind: WindowKind::Main,
            service_detail: None,
            blocked_input: String::new(),
            pending_import: None,
            metadata: None,
            studio: Default::default(),
            preview: Default::default(),
            #[cfg(target_os = "macos")]
            replacing: false,
            updater,
            #[cfg(target_os = "macos")]
            apple_names: vec![],
            #[cfg(target_os = "macos")]
            voices: vec![],
            icon: None,

            tray_active,
            tray,

            dark: false,
            adding_note: false,
            dictionaries: dictionaries::Cache::default(),
            dictionary_titles: Default::default(),
            listener,
            listener_status: String::new(),
            records,
            section: Self::TABS[0],
            history_tab: false,
            preferences,
            shortcuts,
            pending_keys: Default::default(),
            credentials,
            editing: None,

            languages: Vec::new(),
            source_languages: vec![],
            target_languages: vec![],

            generation: 0,

            ocr_running: false,
            ocr_test: None,
        };
        app.set_source_languages();
        app.configure_listener();
        let initial = if std::env::args().nth(1).as_deref() == Some("--ocr-preview") {
            Task::done(Message::Preview(
                std::env::args_os()
                    .nth(2)
                    .map_or(preview::Action::Open, |path| {
                        preview::Action::File(path.into())
                    }),
            ))
        } else {
            std::env::args()
                .skip(1)
                .find(|s| transio_platform::query_from_url(s).is_ok())
                .map_or_else(Task::none, |s| Task::done(Message::Url(s)))
        };
        (
            app,
            open.discard().chain(Task::batch([
                if show_main {
                    operation::focus("query")
                } else {
                    Task::none()
                },
                #[cfg(target_os = "macos")]
                tray::configure_dock(main_window, tray_active),
                #[cfg(target_os = "macos")]
                windows::TitleBar::measure(main_window),
                initial,
                if check {
                    Task::done(Message::Update(update::Action::Check))
                } else {
                    Task::none()
                },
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
        emit(
            LogKind::Assertion(!self.languages.is_empty()),
            "App::set_source_languages",
            "Empty language list",
        );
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
        if self.current.target != "auto" {
            return self.current.target.clone();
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

    fn watch_selection(&self) -> bool {
        self.preferences.selection_icon
            && self.focused.is_none()
            && (cfg!(windows) || self.editing.is_none())
            && !self.ocr_running
            && !self.studio.capturing()
            && (!cfg!(target_os = "linux") || std::env::var_os("WAYLAND_DISPLAY").is_none())
    }

    fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            iced::system::theme_changes().map(Message::Theme),
            window::events().filter_map(|(id, event)| match event {
                window::Event::FileDropped(path) => {
                    Some(Message::In(id, Box::new(Message::Dropped(path))))
                }
                window::Event::Focused => Some(Message::Focus(id, true)),
                window::Event::Unfocused => Some(Message::Focus(id, false)),
                _ => None,
            }),
            if self.watch_selection() {
                selection::events(self.preferences.blocked_apps.clone())
            } else {
                Subscription::none()
            },
            self.studio
                .events(&self.preferences.capture)
                .map(Message::Studio),
            self.shortcuts.events(
                self.preferences
                    .capture
                    .enabled
                    .then_some(self.preferences.capture.shortcut.as_str()),
            ),
            if self.updater.automatic(&self.preferences) {
                iced::time::every(std::time::Duration::from_secs(24 * 60 * 60))
                    .map(|_| Message::Update(update::Action::Check))
            } else {
                Subscription::none()
            },
            instance::events(),
            self.tray.events(),
            window::close_requests().map(Message::CloseWindow),
            iced::event::listen_with(|event, status, id| {
                // The editor stays empty until the IME commits the marked text.
                if let iced::Event::InputMethod(input) = event {
                    use iced::advanced::input_method::Event::Preedit;
                    return Some(Message::Composing(
                        id,
                        matches!(input, Preedit(s, _) if !s.is_empty()),
                    ));
                }
                let iced::Event::Keyboard(event) = event else {
                    return None;
                };
                if status == iced::event::Status::Captured {
                    return None;
                }
                let keyboard::Event::KeyPressed { key, modifiers, .. } = event else {
                    return None;
                };
                let msg = if let keyboard::Key::Named(
                    k @ (keyboard::key::Named::ArrowUp
                    | keyboard::key::Named::ArrowDown
                    | keyboard::key::Named::Enter),
                ) = key
                {
                    Message::MenuKey(k)
                } else if key == keyboard::Key::Named(keyboard::key::Named::Tab) {
                    Message::Traverse(modifiers.shift())
                } else if key == keyboard::Key::Named(keyboard::key::Named::Escape) {
                    Message::Escape
                } else {
                    shortcuts::local(key.as_ref(), modifiers)?
                };
                Some(Message::In(id, Box::new(msg)))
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
        Self::services_for(&self.preferences, self.current.kind)
    }
    fn services_for(p: &Preferences, kind: WindowKind) -> Vec<Service> {
        let Some(order) = p.window_services.get(&kind) else {
            return Self::enabled(p);
        };
        let catalog = Self::catalog();
        let mut result = Vec::new();
        for key in order {
            if key == "MDict" {
                result.extend(p.active_dictionaries().cloned().map(Service::Dictionary));
            } else if let Some(service) = catalog.iter().find(|s| s.key() == *key).cloned() {
                result.push(service)
            }
        }
        result
    }
    fn service_keys(p: &Preferences, kind: WindowKind) -> Vec<String> {
        if let Some(order) = p.window_services.get(&kind) {
            return order.clone();
        }
        let mut list = Self::enabled(p)
            .into_iter()
            .map(|s| s.key())
            .collect::<Vec<_>>();
        list.dedup();
        list
    }
    fn catalog() -> Vec<Service> {
        let mut list = vec![
            Service::Youdao,
            Service::Google,
            Service::DeepL,
            Service::Ollama,
            Service::OpenAi,
            #[cfg(target_os = "macos")]
            Service::AppleDictionary,
            #[cfg(target_os = "macos")]
            Service::AppleTranslation,
            Service::Dictionary(PathBuf::new()),
        ];
        list.extend((0..PROFILES.len()).map(Service::Named));
        list
    }
    fn enabled(p: &Preferences) -> Vec<Service> {
        let mut result: Vec<_> = p
            .active_dictionaries()
            .filter(|_| !p.mute_mdict)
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
        sort_services(p, &mut result);
        result
    }

    fn model(&self, service: &Service) -> Option<String> {
        Self::configured_model(&self.preferences, service)
    }

    fn configured_model(p: &Preferences, service: &Service) -> Option<String> {
        match service {
            Service::Ollama => Some(p.ollama_model().to_owned()),
            Service::OpenAi => Some(p.openai_model().to_owned()),
            Service::Named(i) => {
                let profile = &PROFILES[*i];
                let configured = p.profiles.get(profile.id).map_or("", |c| c.model.as_str());
                profile.model(configured).map(str::to_owned)
            }
            _ => None,
        }
    }

    fn provider(&self, service: &Service) -> Option<Provider> {
        Self::configured_provider(&self.preferences, &self.credentials, service)
    }

    fn configured_provider(
        p: &Preferences,
        keys: &Credentials,
        service: &Service,
    ) -> Option<Provider> {
        match service {
            Service::Google => (!keys.google.trim().is_empty()).then(|| Provider::Google {
                api_key: keys.google.clone(),
            }),
            Service::Youdao => Some(Provider::Youdao),
            Service::Ollama => Some(Provider::Ollama {
                base_url: p.ollama_url.clone(),
                model: p.ollama_model().to_owned(),
            }),
            Service::OpenAi => Some(Provider::OpenAi {
                endpoint: p.openai_url.clone(),
                model: p.openai_model().to_owned(),
                api_key: keys.openai.clone(),
            }),
            Service::DeepL => Some(Provider::DeepL {
                api_key: keys.deepl.clone(),
            }),
            Service::Named(i) => {
                let profile = &PROFILES[*i];
                let config = p.profiles.get(profile.id).cloned().unwrap_or_default();
                let key = keys.profiles.get(profile.id).map_or("", String::as_str);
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
        let mut config = transio_server::ServerConfig {
            first_language: Some(p.primary.clone()),
            dictionaries: p
                .active_dictionaries()
                .filter(|_| !p.mute_mdict)
                .cloned()
                .collect(),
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
                    emit(
                        LogKind::Error,
                        "records::append_vocabulary",
                        "Notebook write failed",
                    );
                    eprintln!("Transio notebook: {e}");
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

    fn copy_text(&mut self, value: String, result: Option<usize>) -> Task<Message> {
        if value.is_empty() {
            return Task::none();
        }
        let stamp = std::time::Instant::now();
        self.current.copied = Some((stamp, result));
        iced::clipboard::write(value).chain(Task::perform(
            tokio::time::sleep(std::time::Duration::from_millis(1400)),
            move |_| Message::DismissCopy(stamp),
        ))
    }

    fn copy_ready(&mut self) -> Task<Message> {
        if self.current.auto_copy {
            for (i, card) in self.current.cards.iter().enumerate() {
                match &card.outcome {
                    Outcome::Pending => break,
                    Outcome::Text(value) if !value.is_empty() => {
                        self.current.auto_copy = false;
                        return self.copy_text(value.clone(), Some(i));
                    }
                    _ => (),
                }
            }
        }
        Task::none()
    }

    fn cancel_queries(&mut self) {
        self.current.stop_detection();
        self.current.copied = None;
        self.current.empty_clipboard = false;
        self.current.auto_copy = false;
        self.generation = self.generation.wrapping_add(1);
        for card in &mut self.current.cards {
            if let Some(handle) = card.handle.take() {
                handle.abort();
                card.partial = String::new();
                card.outcome = Outcome::Stopped;
            }
        }
    }

    fn query(&mut self) -> Task<Message> {
        // A pending typing debounce still refers to the previous editor contents.
        if self.current.active_screenshot().is_some() {
            return Task::none();
        }
        let mut input = self.current.editor.text();
        if input.trim().len() != input.len() {
            input = input.trim().to_owned();
        }
        if input.is_empty() {
            return Task::none();
        }
        self.cancel_queries();
        self.current.notice = None;
        self.current.selection_error = None;
        let source = if self.current.source == "auto" {
            transio_services::detect_language(&input)
                .unwrap_or("auto")
                .to_owned()
        } else {
            self.current.source.clone()
        };
        let detection = self.preferences.detection;
        if self.current.source == "auto"
            && detection.needs_check(
                &source,
                &[&self.preferences.primary, &self.preferences.secondary],
            )
            && !sys_locale::get_locales().any(|v| v.split('-').next() == Some(source.as_str()))
            && !self.active_services().is_empty()
        {
            let token = self.generation;
            let version = self.current.editor_version;
            self.current.cards.clear();
            self.current.request = None;
            let google_key = self.credentials.google.clone();
            self.current.notice = Some(self.label("Detecting language…", "正在识别语种…").into());
            let (task, handle) = Task::perform(
                async move {
                    let resolved = detection
                        .detect(&input, &google_key)
                        .await
                        .map_or(source, str::to_owned);
                    (input, resolved)
                },
                move |(text, source)| Message::Detected(token, version, text, source),
            )
            .abortable();
            self.current.detecting = Some((token, handle));
            return task;
        }
        self.start_query(input, source)
    }

    fn start_query(&mut self, input: String, source: String) -> Task<Message> {
        let target = self.target_for(&source);
        self.current.auto_copy = OptionKey::CopyResult.enabled(&self.preferences);
        self.current.growth = Default::default();
        self.current.request_version = self.current.editor_version;
        self.current.request = Some(Arc::new(Query {
            text: input,
            source,
            target,
        }));
        if self.preferences.history_enabled
            && let Some(query) = &self.current.request
        {
            let record = records::Record::from_query(query, None);
            if let Err(e) = self.records.update(|r| r.remember(record)) {
                self.current.notice = Some(e);
            }
        }
        self.current.cards = self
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
        if self.current.cards.is_empty() {
            self.current.notice = Some(
                self.label(
                    "Enable a service or add a dictionary in Preferences.",
                    "请在设置中启用服务或添加词典。",
                )
                .to_owned(),
            );
        }
        let speak = if OptionKey::PlayAudio.enabled(&self.preferences)
            && let Some(q) = &self.current.request
            && q.source == "en"
            && q.text.split_whitespace().nth(1).is_none()
        {
            Task::done(Message::Speak(
                q.text.clone(),
                self.preferences.pronunciation.clone(),
            ))
        } else {
            Task::none()
        };
        Task::batch([
            operation::snap_to(
                format!("results-{:?}", self.current.id),
                iced::widget::scrollable::RelativeOffset::START,
            ),
            speak,
            Task::batch((0..self.current.cards.len()).map(|i| self.lookup(i))),
        ])
    }

    fn lookup(&mut self, index: usize) -> Task<Message> {
        let Some(query) = self.current.request.clone() else {
            return Task::none();
        };
        let Some(card) = self.current.cards.get(index) else {
            return Task::none();
        };
        if card.handle.is_some() {
            return Task::none();
        }
        let service = card.service.clone();
        let provider = self.provider(&service);
        let card = &mut self.current.cards[index];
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
        #[cfg(target_os = "macos")]
        let names = self.preferences.apple_names.clone();
        let mode = self.current.mode;
        let answer = self.preferences.primary.clone();
        let chinese = self.preferences.chinese;
        let (push, chunks) = streaming_text();
        let pending = Task::perform(
            async move {
                if let Some(provider) = provider {
                    let result = transio_services::translate_query_with_answer(
                        &provider,
                        &query.text,
                        &query.source,
                        &query.target,
                        &answer,
                        {
                            use transio_services::QueryMode as Q;
                            match mode {
                                Mode::Standard => Q::Translation,
                                Mode::Dictionary => Q::Dictionary,
                                Mode::Sentence => Q::Sentence,
                                Mode::Polishing => Q::Polishing,
                                Mode::Summary => Q::Summary,
                                Mode::Explain => Q::Explain,
                            }
                        },
                        push,
                    )
                    .await;
                    return provider_result(result, chinese);
                }
                if service == Service::Google {
                    return Err(if chinese {
                        "请在「设置 → 服务 → Google 翻译」中填写 Google Cloud Translation API 密钥。"
                    } else {
                        "Add a Google Cloud Translation API key in service settings."
                    }
                    .into());
                }
                tokio::task::spawn_blocking(move || match service {
                    #[cfg(target_os = "macos")]
                    Service::AppleDictionary if !names.is_empty() => {
                        transio_platform::apple_dictionary_entries(&query.text, Some(&names)).map(
                            |entries| {
                                (!entries.is_empty()).then(|| {
                                    entries
                                        .iter()
                                        .map(|v| format!("{}\n{}", v.dictionary, v.text))
                                        .collect::<Vec<_>>()
                                        .join("\n\n")
                                })
                            },
                        )
                    }
                    #[cfg(target_os = "macos")]
                    Service::AppleDictionary => transio_platform::system_definition(&query.text),
                    #[cfg(target_os = "macos")]
                    Service::AppleTranslation => {
                        transio_platform::apple_translate(&query.text, &query.source, &query.target)
                            .map(Some)
                    }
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
        let (task, handle) = Task::batch([
            pending,
            Task::run(chunks, move |text| Message::Delta(generation, index, text)),
        ])
        .abortable();
        card.handle = Some(handle);
        task
    }

    fn dismiss_icon(&mut self) -> Task<Message> {
        self.icon
            .take()
            .map_or_else(Task::none, |(id, _)| window::close(id))
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        if self.ocr_test.is_some()
            && matches!(
                &message,
                Message::OcrEngine(_)
                    | Message::OcrModel(_)
                    | Message::ProfileKey(..)
                    | Message::ProfileModel(..)
                    | Message::ProfileAccount(..)
                    | Message::KeyResult(..)
                    | Message::OpenAiKey(_)
                    | Message::OpenAiUrl(_)
                    | Message::OpenAiModel(_)
                    | Message::OllamaUrl(_)
                    | Message::OllamaModel(_)
                    | Message::Migrated(..)
            )
        {
            self.ocr_test = None;
        }
        if self.current.actions_open
            && !matches!(
                message,
                Message::Actions
                    | Message::Layout(..)
                    | Message::ContentHeight(..)
                    | Message::Theme(_)
                    | Message::DismissCopy(_)
                    | Message::Delta(..)
                    | Message::Complete(..)
            )
        {
            self.current.actions_open = false;
            if matches!(message, Message::Escape) {
                return Task::none();
            }
        }
        match message {
            Message::Actions => {
                self.current.actions_open = !self.current.actions_open;
                self.current.action_index = None;
            }
            Message::BrowserSearch => {
                let query = self.current.editor.text();
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            transio_platform::open_in_browser(&query)
                        })
                        .await
                        .map_err(|e| e.to_string())?
                    },
                    Message::ActionFinished,
                );
            }
            Message::SelectionChanged(candidate) => {
                let close = self.dismiss_icon();
                if let Some(selection::Candidate {
                    position: Some(position),
                    text,
                }) = candidate
                    && self.watch_selection()
                {
                    let p = &self.preferences;
                    if text.chars().count() < p.selection_min
                        || (!p.excluded_language.is_empty()
                            && transio_services::detect_language(&text)
                                == Some(p.excluded_language.as_str()))
                    {
                        return close;
                    }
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
                return window::close(id).chain(Task::done(Message::Window(
                    self.preferences.selection_window,
                    Some(text),
                )));
            }
            Message::SelectionError(version, e) if version == self.current.editor_version => {
                let clear = if !OptionKey::KeepPrevious.enabled(&self.preferences) {
                    self.update(Message::Clear)
                } else {
                    Task::none()
                };
                self.current.notice = None;
                self.current.selection_error = Some(e);
                return clear.chain(self.present(None));
            }
            #[cfg(target_os = "macos")]
            Message::DismissSelectionError => self.current.selection_error = None,
            Message::Present(value) => return self.present(value),
            Message::ToggleInput => {
                self.current.show_input = !self.current.show_input;
                if self.current.show_input {
                    return self.update(Message::FocusInput);
                }
            }
            Message::ToggleLanguages => self.current.show_languages = !self.current.show_languages,
            Message::SetMode(mode) => {
                self.current.mode = mode;
                return self.query();
            }
            Message::Edit(action) => {
                let edited = action.is_edit();
                let paste = matches!(
                    action,
                    text_editor::Action::Edit(text_editor::Edit::Paste(_))
                );
                self.current.editor.perform(action);
                if edited {
                    self.current.selection_error = None;
                    self.current.copied = None;
                    self.current.empty_clipboard = false;
                    self.current.stop_detection();
                    self.current.editor_version += 1;
                    if (paste && OptionKey::QueryPaste.enabled(&self.preferences))
                        || OptionKey::QueryTyping.enabled(&self.preferences)
                    {
                        let version = self.current.editor_version;
                        let (task, handle) = Task::perform(
                            tokio::time::sleep(std::time::Duration::from_millis(if paste {
                                40
                            } else {
                                450
                            })),
                            move |_| Message::Debounced(version),
                        )
                        .abortable();
                        self.current.debounce = Some(handle.abort_on_drop());
                        return task;
                    }
                }
            }
            Message::Debounced(version)
                if self.current.editor_version == version
                    && self.current.debounce.take().is_some() =>
            {
                return self.query();
            }
            Message::FocusInput => {
                self.current.show_input = true;
                return operation::snap_to(
                    format!("results-{:?}", self.current.id),
                    iced::widget::scrollable::RelativeOffset::START,
                )
                .chain(operation::focus(self.current.input_id()));
            }
            Message::ClearInput => {
                self.current.copied = None;
                self.current.empty_clipboard = false;
                self.current.stop_detection();
                self.current.editor = text_editor::Content::new();
                self.current.editor_version += 1;
                return self.update(Message::FocusInput);
            }
            Message::CopyInput => return self.copy_text(self.current.editor.text(), None),
            Message::Paste => {
                let version = self.current.editor_version;
                return iced::clipboard::read()
                    .map(move |value| Message::PasteReady(version, value));
            }
            Message::PasteReady(version, value) if version == self.current.editor_version => {
                if let Some(value) = value.filter(|v| !v.trim().is_empty()) {
                    return self
                        .update(Message::FocusInput)
                        .chain(self.update(Message::Edit(text_editor::Action::Edit(
                            text_editor::Edit::Paste(value.into()),
                        ))));
                }
                self.current.empty_clipboard = true;
            }
            Message::ManageServices => {
                self.service_kind = self.current.kind;
                self.service_search.clear();
                self.service_detail = None;
                return Task::batch([
                    self.select_section(Section::Services),
                    self.open_preferences(),
                ]);
            }
            Message::SpeakInput => {
                let input = self.current.editor.text();
                let source = self
                    .current
                    .request
                    .as_ref()
                    .filter(|q| q.text == input.trim())
                    .map_or(&self.current.source, |q| &q.source);
                return self.update(Message::Speak(input, source.clone()));
            }
            Message::SpeakResult(i) => {
                if let Some(Card {
                    outcome: Outcome::Text(value),
                    ..
                }) = self.current.cards.get(i)
                {
                    let language = self
                        .current
                        .request
                        .as_ref()
                        .map_or_else(String::new, |q| q.target.clone());
                    return self.update(Message::Speak(value.clone(), language));
                }
            }
            Message::HidePane => return self.update(Message::CloseWindow(self.current.id)),
            Message::AnkiFirst if self.preferences.anki.enabled => {
                if let Some(i) = self
                    .current
                    .cards
                    .iter()
                    .position(|c| matches!(c.outcome, Outcome::Text(_)))
                {
                    return self.update(Message::AddNote(i));
                }
            }
            Message::FontStep(n) => {
                self.preferences.font_size = self
                    .preferences
                    .font_size
                    .saturating_add_signed(n)
                    .clamp(11, 24);
                self.current.notice = self.preferences.save().err();
            }
            Message::CopyFirst => {
                if let Some(i) = self
                    .current
                    .cards
                    .iter()
                    .position(|c| matches!(c.outcome, Outcome::Text(_)))
                {
                    return self.update(Message::CopyResult(i));
                }
            }
            Message::CopyResult(i) => {
                if let Some(Outcome::Text(value)) = self.current.cards.get(i).map(|c| &c.outcome) {
                    return self.copy_text(value.clone(), Some(i));
                }
            }
            Message::DismissCopy(stamp) => {
                if self.current.copied.is_some_and(|(time, _)| time == stamp) {
                    self.current.copied = None;
                }
            }
            Message::DictionaryAnchor(id) => return dictionaries::jump(id),
            Message::DictionaryAudio(audio) => {
                return Task::perform(dictionaries::play(audio), Message::ActionFinished);
            }
            Message::Detected(token, version, text, source) => {
                if self
                    .current
                    .detecting
                    .as_ref()
                    .is_some_and(|(id, _)| *id == token)
                {
                    self.current.stop_detection();
                    if version == self.current.editor_version
                        && self.current.source == "auto"
                        && text == self.current.editor.text().trim()
                    {
                        return self.start_query(text, source);
                    }
                }
            }
            Message::Submit => {
                self.current.editor_version += 1;
                return self.query();
            }
            Message::Clear => {
                self.cancel_queries();
                self.current.editor = text_editor::Content::new();
                self.current.editor_version = self.current.editor_version.wrapping_add(1);
                self.current.cards.clear();
                self.current.notice = None;
                self.current.selection_error = None;
                self.current.request = None;
                return window::resize(self.current.id, self.current.query_size)
                    .chain(operation::focus(self.current.input_id()));
            }
            Message::Source(lang) => {
                self.current.source = lang.code.into();
                if self.current.detecting.is_some() || !self.current.cards.is_empty() {
                    return self.query();
                }
            }
            Message::Target(lang) => {
                self.current.target = lang.code.into();
                if self.current.detecting.is_some() || !self.current.cards.is_empty() {
                    return self.query();
                }
            }
            Message::Swap => {
                let previous = if self.current.source == "auto" {
                    let value = self.current.editor.text();
                    self.current
                        .request
                        .as_ref()
                        .filter(|q| q.text == value.trim() && q.source != "auto")
                        .map(|q| q.source.clone())
                        .or_else(|| transio_services::detect_language(&value).map(str::to_owned))
                } else {
                    Some(self.current.source.clone())
                };
                if let Some(previous) = previous {
                    let next = self.target_for(&previous);
                    self.current.target = previous;
                    self.current.source = next;
                    if self.current.detecting.is_some() || !self.current.cards.is_empty() {
                        return self.query();
                    }
                }
            }

            Message::Delta(token, index, chunk) => {
                if let Some(card) = self.current.cards.get_mut(index)
                    && card.token == token
                    && card.handle.is_some()
                {
                    card.partial.push_str(&chunk);
                }
            }
            Message::EntryLink(word) => {
                self.current.replace_input(word);
                return self.query();
            }
            Message::Local(token, i, result) => {
                if let Some(card) = self.current.cards.get_mut(i)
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
                if let Some(card) = self.current.cards.get_mut(i)
                    && card.token == generation
                    && card.handle.take().is_some()
                {
                    if let (Ok(Some(translation)), Some(dir), Some(query)) =
                        (&result, &self.preferences.notebook, &self.current.request)
                        && let Err(e) = records::append_vocabulary(
                            dir,
                            query,
                            &translation.text,
                            translation.dictionary_entry.as_ref(),
                        )
                    {
                        self.current.notice = Some(e);
                    }
                    card.partial = String::new();
                    card.outcome = match result {
                        Ok(Some(s)) => {
                            if self.preferences.history_enabled
                                && let Some(q) = &self.current.request
                                && self.records.pending(&q.text)
                            {
                                let _ = self.records.update(|records| {
                                    if let Some(r) = records
                                        .history
                                        .iter_mut()
                                        .find(|r| r.text == q.text && r.translation.is_none())
                                    {
                                        r.translation = Some(s.text.clone());
                                    }
                                });
                            }
                            card.dictionary = s.dictionary_entry;
                            Outcome::Text(s.text)
                        }
                        Ok(None) => Outcome::NotFound,
                        Err(e) => Outcome::Error(e),
                    };
                    return self.copy_ready();
                }
            }

            Message::Stop(i) => {
                if let Some(card) = self.current.cards.get_mut(i)
                    && let Some(handle) = card.handle.take()
                {
                    handle.abort();
                    card.partial = String::new();
                    card.outcome = Outcome::Stopped;
                    return self.copy_ready();
                }
            }
            Message::Toggle(i) => {
                if let Some(card) = self.current.cards.get_mut(i) {
                    card.expanded = !card.expanded;
                }
            }
            Message::Retry(i) => return self.lookup(i),
            #[cfg(target_os = "linux")]
            Message::ShortcutError(e) => self.shortcuts.unavailable.push(e),
            #[cfg(windows)]
            Message::KeysStored(session, close, changes, result) => {
                for (id, _) in &changes {
                    self.pending_keys.remove(id);
                }
                if self.settings_id != Some(session) {
                    return Task::none();
                }
                if let Err(error) = result {
                    self.current.notice = Some(error);
                    return Task::none();
                }
                return self.save_with_keys(close, &changes);
            }
            Message::KeyAction(slot, action) => {
                if let Some((p, keys)) = &self.editing {
                    match slot.id(p) {
                        Ok(id) if self.pending_keys.insert(id.clone()) => {
                            return keychain::run(slot, id, action, slot.current(keys).into());
                        }
                        Ok(_) => {}
                        Err(e) => self.current.notice = Some(e),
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
                            self.current.notice = Some(
                                self.label(
                                    "Loaded from the system key store.",
                                    "已从系统密钥库读取。",
                                )
                                .into(),
                            );
                        }
                        Ok(None) if matches!(action, keychain::Action::Forget) => {
                            slot.set(keys, String::new());

                            self.current.notice = Some(
                                self.label(
                                    "Removed from the system key store.",
                                    "已从系统密钥库移除。",
                                )
                                .into(),
                            );
                        }
                        Ok(None) if matches!(action, keychain::Action::Save) => {
                            self.current.notice = Some(
                                self.label("Saved in the system key store.", "已存入系统密钥库。")
                                    .into(),
                            )
                        }
                        Ok(None) => {
                            self.current.notice = Some(
                                self.label("No saved key.", "系统密钥库中没有此密钥。")
                                    .into(),
                            )
                        }
                        Err(e) => self.current.notice = Some(e),
                    }
                }
            }
            Message::ListenerStatus(s) => self.listener_status = s,
            Message::Url(url) => match transio_platform::query_from_url(&url) {
                Ok(value) => {
                    self.current.replace_input(value);
                    let show = self.present(None);
                    return Task::batch([show, self.query()]);
                }
                Err(e) => self.current.notice = Some(e),
            },
            Message::AddNote(i) if self.preferences.anki.enabled && !self.adding_note => {
                let (Some(query), Some(card)) = (&self.current.request, self.current.cards.get(i))
                else {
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
                            async move { transio_services::anki::add_note(&endpoint, note).await },
                            Message::NoteResult,
                        );
                    }
                    Err(error) => self.current.notice = Some(error),
                }
            }
            Message::NoteResult(result) => {
                self.adding_note = false;
                self.current.notice = Some(match result {
                    Ok(()) => self.label("Added to Anki.", "已添加到 Anki。").to_owned(),
                    Err(error) => format!("Anki: {error}"),
                });
            }
            Message::Favorite(i) => {
                if let (Some(query), Some(card)) =
                    (&self.current.request, self.current.cards.get(i))
                    && let Outcome::Text(value) = &card.outcome
                {
                    let record = records::Record::from_query(query, Some(value.clone()));
                    if let Err(e) = self.records.update(|r| {
                        if !r.favorites.iter().any(|f| f.text == record.text) {
                            r.favorites.insert(0, record);
                        }
                    }) {
                        self.current.notice = Some(e);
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
                    self.current.notice = Some(e);
                }
            }
            Message::RecordsLoaded(id, page) => {
                if let Err(e) = self.records.finish_open(id, page) {
                    self.current.notice = Some(e);
                }
            }
            Message::OpenRecord(text, source, target) => {
                self.current.replace_input(text);
                self.current.source = source;
                self.current.target = target;
                return self.present(None).chain(self.query());
            }
            Message::ExportCsv => {
                let history = self.history_tab;
                let Some(data) = self.records.snapshot() else {
                    return Task::none();
                };
                let label = if history { "History" } else { "Favorites" };
                let name = format!(
                    "Transio {label} {}.csv",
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
                                records::export(file.path(), data.list(history), chinese)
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
                    self.current.notice = self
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
                Err(error) => self.current.notice = Some(error),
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
                        .set_title("Transio")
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
                self.current.notice = self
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
            Message::HistoryTab(history) => {
                self.history_tab = history;
                self.record_search.clear();
                return operation::snap_to(
                    "prefs-scroll",
                    iced::widget::scrollable::RelativeOffset::START,
                );
            }
            Message::Section(s) => {
                self.studio.recording = false;
                return Task::batch([
                    self.select_section(s),
                    operation::snap_to(
                        "prefs-scroll",
                        iced::widget::scrollable::RelativeOffset::START,
                    ),
                ]);
            }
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
            Message::OpenPreferences => return self.open_preferences(),
            Message::ClosePreferences => return self.close_preferences(),
            Message::SavePreferences => return self.save_preferences(false),
            Message::Dropped(path) => {
                let ext = path
                    .extension()
                    .and_then(|v| v.to_str())
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                if matches!(ext.as_str(), "mdx" | "mdd") {
                    let section = self.select_section(Section::Services);
                    let resize = self.update(Message::OpenPreferences);
                    self.service_detail = Some(Service::Dictionary(PathBuf::new()));
                    return Task::batch([
                        section,
                        resize,
                        self.update(Message::DictionaryPicked(self.settings_id, Some(path))),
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
            Message::DictionaryTitles(id, titles) => {
                if self.settings_id == Some(id) {
                    self.dictionary_titles.extend(titles);
                }
            }
            Message::DictionaryPicked(session, Some(path))
                if self.settings_id == session && session.is_some() =>
            {
                let kind = self.service_kind;
                let imported = self
                    .editing
                    .as_ref()
                    .map(|(prefs, _)| prefs.dictionaries.clone())
                    .unwrap_or_default();
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            transio_mdict::catalog::headword_path(path, &imported)
                        })
                        .await
                        .map_err(|e| e.to_string())?
                    },
                    move |result| Message::DictionaryChecked(session, kind, result),
                );
            }
            Message::PickDictionary => {
                let session = self.settings_id;
                return Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .add_filter("MDict", &["mdx", "mdd"])
                            .pick_file()
                            .await
                            .map(|f| f.path().to_owned())
                    },
                    move |path| Message::DictionaryPicked(session, path),
                );
            }
            Message::Speak(value, lang) => {
                #[cfg(target_os = "macos")]
                let voice = self.preferences.voice.clone();
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            #[cfg(target_os = "macos")]
                            if !voice.is_empty() {
                                return transio_platform::speak_with_voice(&value, &voice);
                            }
                            transio_platform::speak(&value, &lang)
                        })
                        .await
                        .map_err(|e| e.to_string())?
                    },
                    Message::ActionFinished,
                );
            }
            Message::ActionFinished(result) => self.current.notice = result.err(),
            Message::ContentHeight(size) => {
                self.current.layout_version = self.current.layout_version.wrapping_add(1);
                let version = self.current.layout_version;
                let id = self.current.id;
                return window::size(id).then(move |current| {
                    window::monitor_size(id).map(move |monitor| {
                        Message::Layout(
                            version,
                            current,
                            (size.height + view::TITLE_HEIGHT).ceil(),
                            monitor.map_or(900., |s| s.height),
                        )
                    })
                });
            }
            Message::Layout(version, current, content, screen)
                if version == self.current.layout_version =>
            {
                let cap = (screen * f32::from(self.preferences.max_height.clamp(30, 100)) / 100.)
                    .max(self.current.minimum());
                let height = if !self.current.pinned
                    && self
                        .current
                        .cards
                        .iter()
                        .any(|c| c.handle.is_some() && !c.partial.is_empty())
                {
                    let (height, next) = transio_platform::streaming_viewport(
                        content.into(),
                        current.height.into(),
                        screen.into(),
                        cap.into(),
                        self.current.growth,
                    );
                    self.current.growth = next;
                    height as f32
                } else {
                    content.clamp(self.current.minimum().min(cap), cap)
                };
                self.current.query_size = iced::Size::new(current.width, height);
                if (current.height - height).abs() > 0.5 {
                    return window::resize(self.current.id, self.current.query_size);
                }
            }

            Message::Theme(mode) => self.dark = matches!(mode, iced::theme::Mode::Dark),
            Message::DragPreferences => {
                return self.settings_id.map_or_else(Task::none, window::drag);
            }
            Message::Drag => return window::drag(self.current.id),
            Message::Pin => {
                self.current.pinned = !self.current.pinned;
                let level = if self.current.pinned {
                    window::Level::AlwaysOnTop
                } else {
                    window::Level::Normal
                };
                return window::set_level(self.current.id, level);
            }
            Message::TraySettings => return self.update(Message::OpenPreferences),
            Message::Update(update::Action::Restart) => return self.exit_with_update(true),
            Message::Update(action) => return self.updater.handle(action),
            Message::Quit => return self.exit_with_update(false),
            Message::CloseWindow(id) if id == self.current.id => {
                return if self.tray_active || id != self.main_window {
                    windows::hide_pane(id)
                } else {
                    self.exit_with_update(false)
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
                if OptionKey::ClearInput.enabled(&self.preferences) {
                    let clear = self.update(Message::Clear);
                    return clear.chain(self.present(None));
                }
                return self.present(None);
            }
            #[cfg(target_os = "macos")]
            Message::Replace(polish) => return self.replace_selection(polish),
            #[cfg(target_os = "macos")]
            Message::Replaced(result) => {
                self.replacing = false;
                self.current.selection_error = result.err();
                if self.current.selection_error.is_some() {
                    self.current.notice = None;
                    return self.activate();
                }
            }
            Message::Capture | Message::CaptureOnly if !self.ocr_running => {
                let ocr = recognition::Recognition::new(self);
                let version = self.current.editor_version;
                let silent = matches!(message, Message::CaptureOnly);
                self.ocr_running = true;
                self.current.notice = None;
                let id = self.current.id;
                return window::mode(id).then(move |mode| {
                    window::set_mode(id, window::Mode::Hidden)
                        .chain(ocr.clone().screenshot(mode, version, silent))
                });
            }
            Message::CaptureStopped(mode, error) => {
                self.ocr_running = false;
                self.current.notice = error;
                return window::set_mode(self.current.id, mode);
            }
            Message::ScreenshotReady(version, path) => {
                if self.current.editor_version != version {
                    return Task::none();
                }
                self.cancel_queries();
                let token = self.generation;
                self.current.screenshot = Some(windows::Screenshot {
                    token,
                    version,
                    thumbnail: None,
                });
                // Preview decoding is optional and must never delay the window or OCR.
                let preview = Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || preview::thumbnail(&path))
                            .await
                            .ok()
                            .flatten()
                    },
                    move |image| Message::ScreenshotPreview(token, image),
                );
                let id = self.current.id;
                let show = self
                    .position_pane(id, self.current.kind)
                    .chain(window::set_mode(id, window::Mode::Windowed))
                    .chain(window::gain_focus(id));
                return Task::batch([show, preview]);
            }
            Message::ScreenshotPreview(token, image) => {
                if let Some(progress) = &mut self.current.screenshot
                    && progress.token == token
                {
                    progress.thumbnail = image;
                }
            }
            Message::SilentOcrDone(mode, result) => {
                self.ocr_running = false;
                let restore = window::set_mode(self.current.id, mode);
                return match result {
                    Ok(text) if !text.trim().is_empty() => {
                        restore.chain(iced::clipboard::write(text))
                    }
                    Err(e) => {
                        self.current.notice = Some(e);
                        restore
                    }
                    _ => restore,
                };
            }
            Message::Capture | Message::CaptureOnly => {}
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
            Message::ImagePicked(Some(_)) | Message::ClipboardOcr if !self.ocr_running => {
                let input = match message {
                    Message::ImagePicked(Some(path)) => recognition::Input::File(path),
                    _ => recognition::Input::Clipboard,
                };
                let ocr = recognition::Recognition::new(self);
                let version = self.current.editor_version;
                self.ocr_running = true;
                self.current.notice = None;
                return Task::perform(ocr.run(input), move |r| Message::Recognized(version, r));
            }
            Message::ImagePicked(_) | Message::ClipboardOcr | Message::PickImage => {}
            Message::Recognized(version, result) => {
                self.ocr_running = false;
                if self.current.screenshot.take().is_some()
                    && self.current.editor_version != version
                {
                    return Task::none();
                }
                match result {
                    Ok(value)
                        if self.current.editor_version == version && !value.trim().is_empty() =>
                    {
                        let copy = if OptionKey::CopyOcr.enabled(&self.preferences) {
                            iced::clipboard::write(value.clone())
                        } else {
                            Task::none()
                        };
                        self.current.replace_input(value);
                        self.current.show_input = true;
                        self.current.selection_error = None;
                        if OptionKey::QueryOcr.enabled(&self.preferences) {
                            return copy.chain(self.query());
                        }
                        self.cancel_queries();
                        self.current.cards.clear();
                        self.current.request = None;
                        return copy;
                    }
                    Ok(_) if self.current.editor_version != version => {
                        self.current.notice = Some(
                            self.label(
                                "OCR finished after the input was edited.",
                                "识别期间输入已更改。",
                            )
                            .into(),
                        )
                    }
                    Ok(_) => {
                        self.current.notice =
                            Some(self.label("No text recognized.", "未识别到文字。").into())
                    }
                    Err(e) => self.current.notice = Some(e),
                }
            }
            Message::Escape
                if self.current.detecting.is_some()
                    || self.current.cards.iter().any(|c| c.handle.is_some()) =>
            {
                self.cancel_queries()
            }
            Message::Escape => return self.update(Message::CloseWindow(self.current.id)),
            msg => {
                if let Some((p, keys)) = &mut self.editing {
                    match msg {
                        Message::Enable(service, on) if self.service_kind != WindowKind::Main => {
                            let mut order = Self::service_keys(p, self.service_kind);
                            let key = service.key();
                            order.retain(|v| v != &key);
                            if on {
                                order.push(key);
                            }
                            p.window_services.insert(self.service_kind, order);
                        }
                        Message::Enable(Service::Dictionary(_), on) => p.mute_mdict = !on,
                        #[cfg(target_os = "macos")]
                        Message::ReplacementModel(i, value) => p.replacement_models[i] = value,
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
                        Message::GoogleKey(s) => keys.google = s.0.trim().to_owned(),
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
                            let profile = PROFILES[i];
                            let cfg = p.profiles.entry(profile.id.into()).or_default();
                            if profile.custom_endpoint() && cfg.account != v {
                                keys.profiles.remove(profile.id);
                            }
                            cfg.account = v;
                        }
                        Message::ProfileKey(i, v) => {
                            keys.profiles.insert(PROFILES[i].id.into(), v.0);
                        }
                        Message::DictionaryChecked(session, kind, result)
                            if session == self.settings_id =>
                        {
                            match result {
                                Ok(path) => {
                                    if transio_mdict::catalog::insert(&mut p.dictionaries, &path) {
                                        p.mute_mdict = false;
                                        if let Some(services) = p.window_services.get_mut(&kind)
                                            && !services.iter().any(|v| v == "MDict")
                                        {
                                            services.push("MDict".into())
                                        }
                                    } else {
                                        self.dictionaries = Default::default();
                                    }
                                    if let Some(id) = session {
                                        return dictionaries::titles(id, vec![path]);
                                    }
                                }
                                Err(error) => self.current.notice = Some(error),
                            }
                        }
                        Message::Appearance(mode) => p.dark_mode = mode,
                        Message::AnkiEnabled(v) => p.anki.enabled = v,
                        Message::AnkiUrl(v) => {
                            self.metadata = None;
                            p.anki.endpoint = v
                        }
                        Message::AnkiDeck(v) => p.anki.deck = v,
                        Message::AnkiModel(v) => {
                            self.metadata = None;
                            p.anki.model = v
                        }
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
                            transio_mdict::catalog::set_enabled(
                                &p.dictionaries,
                                &mut p.disabled_dictionaries,
                                &path,
                                enabled,
                            );
                        }
                        Message::MoveDictionary(i, j) => {
                            transio_mdict::catalog::move_dictionary(&mut p.dictionaries, i, j)
                        }
                        Message::RemoveDictionary(path) => {
                            self.dictionaries = Default::default();
                            transio_mdict::catalog::remove(
                                &mut p.dictionaries,
                                &mut p.disabled_dictionaries,
                                &path,
                            );
                        }
                        other => return self.configure(other),
                    }
                } else {
                    return self.configure(msg);
                }
            }
        }
        Task::none()
    }
}

fn sort_services(p: &Preferences, services: &mut [Service]) {
    if !p.service_order.is_empty() {
        services.sort_by_cached_key(|s| {
            let key = s.key();
            p.service_order
                .iter()
                .position(|id| *id == key)
                .unwrap_or(usize::MAX)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn streaming_bursts_preserve_text_with_a_single_pending_update() {
        use iced::futures::StreamExt;
        let (push, stream) = streaming_text();
        iced::futures::pin_mut!(stream);
        push("first");
        assert_eq!(stream.next().await.as_deref(), Some("first"));
        for _ in 0..1_000 {
            push("中🙂");
        }
        drop(push);
        assert_eq!(stream.next().await.unwrap(), "中🙂".repeat(1_000));
        assert!(stream.next().await.is_none());
    }

    #[test]
    fn dictionary_misses_are_empty_but_rate_limits_remain_retryable() {
        assert!(matches!(
            provider_result(Err(ServiceError::NoDictionaryEntry), true),
            Ok(None)
        ));
        let limited = || Err(ServiceError::Status(reqwest::StatusCode::TOO_MANY_REQUESTS));
        assert_eq!(
            provider_result(limited(), true).unwrap_err(),
            "服务暂时限流，请稍后重试。"
        );
        let until = chrono::Local::now() + chrono::Duration::seconds(30);
        for chinese in [true, false] {
            let message =
                provider_result(Err(ServiceError::RateLimited(until)), chinese).unwrap_err();
            assert!(message.contains(&until.format("%H:%M:%S").to_string()));
        }
        assert!(
            provider_result(limited(), false)
                .unwrap_err()
                .contains("try again later")
        );
        assert!(provider_result(Err(ServiceError::Rejected("50".into())), true).is_err());
    }
}
