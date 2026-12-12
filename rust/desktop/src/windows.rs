//! Each query window owns its editor, asynchronous results and size. Settings and
//! application integrations are shared. Only the UI thread dispatches these events.
use super::*;

pub(super) struct Pane {
    pub id: window::Id,
    pub kind: WindowKind,
    pub pinned: bool,
    pub editor: text_editor::Content,
    pub cards: Vec<Card>,
    pub detecting: Option<(u64, task::Handle)>,
    pub request: Option<Query>,
    pub source: String,
    pub target: String,
    pub actions_open: bool,
    pub layout_version: u64,
    pub editor_version: u64,
    pub growth: easydict_platform::GrowthStage,
    pub query_size: iced::Size,
    pub notice: Option<String>,
    pub auto_copy: bool,
    pub mode: Mode,
    pub show_input: bool,
    pub show_languages: bool,
}

impl Pane {
    pub fn new(id: window::Id, kind: WindowKind, p: &Preferences, size: iced::Size) -> Self {
        Self {
            id,
            kind,
            pinned: OptionKey::Pinned.enabled(p),
            editor: text_editor::Content::new(),
            cards: vec![],
            detecting: None,
            request: None,
            source: p.source.clone(),
            target: p.target.clone(),
            actions_open: false,
            layout_version: 0,
            editor_version: 0,
            growth: Default::default(),
            query_size: size,
            notice: None,
            auto_copy: false,
            mode: Mode::Standard,
            show_input: match kind {
                WindowKind::Main => true,
                WindowKind::Mini => OptionKey::ShowMiniInput.enabled(p),
                WindowKind::Fixed => OptionKey::ShowFixedInput.enabled(p),
            },
            show_languages: match kind {
                WindowKind::Main => true,
                WindowKind::Mini => OptionKey::ShowMiniLanguages.enabled(p),
                WindowKind::Fixed => OptionKey::ShowFixedLanguages.enabled(p),
            },
        }
    }

    pub fn stop_detection(&mut self) {
        if let Some((_, handle)) = self.detecting.take() {
            handle.abort();
            self.notice = None;
        }
    }

    pub fn input_id(&self) -> &'static str {
        match self.kind {
            WindowKind::Main => "query",
            WindowKind::Mini => "mini-query",
            WindowKind::Fixed => "fixed-query",
        }
    }

    pub fn minimum(&self) -> f32 {
        if !self.show_input {
            112.
        } else if self.show_languages {
            302.
        } else {
            207.
        }
    }
}

impl Section {
    pub fn name(self, app: &App) -> &'static str {
        let (en, zh) = match self {
            Self::General => ("General", "通用"),
            Self::Services => ("Services", "服务"),
            Self::Records => ("Favorites", "收藏"),
            Self::Disabled => ("Excluded Apps", "禁止名单"),
            Self::Shortcut => ("Shortcuts", "快捷键"),
            Self::Advanced => ("Advanced", "高级"),
            Self::Privacy => ("Privacy", "隐私"),
            Self::About => ("About", "关于"),
            Self::Anki => ("AnkiConnect", "AnkiConnect"),
        };
        app.label(en, zh)
    }
    pub fn size(self) -> iced::Size {
        let height = match self {
            Self::Disabled => 500.,
            Self::Privacy => 340.,
            Self::About => 300.,
            Self::Records => 640.,
            _ => 720.,
        };
        iced::Size::new(960., height + 88.)
    }
}

impl App {
    pub const TABS: [Section; 8] = [
        Section::General,
        Section::Services,
        Section::Records,
        Section::Disabled,
        Section::Shortcut,
        Section::Advanced,
        Section::Privacy,
        Section::About,
    ];
    fn find_kind(&self, kind: WindowKind) -> Option<&Pane> {
        std::iter::once(&self.current)
            .chain(self.others.iter())
            .find(|p| p.kind == kind)
    }
    pub fn pane(&self, id: window::Id) -> Option<&Pane> {
        std::iter::once(&self.current)
            .chain(self.others.iter())
            .find(|w| w.id == id)
    }

    // Route replies back to their originating window, even when a later
    // keyboard shortcut has activated another editor.
    pub fn route(&mut self, message: Message) -> Task<Message> {
        let (id, msg) = match message {
            Message::Preview(action) => return self.preview.action(action),
            Message::CloseWindow(id) if self.preview.id == Some(id) => return self.preview.close(),
            Message::In(id, msg) if self.preview.id == Some(id) => {
                return match *msg {
                    Message::Escape | Message::HidePane => self.preview.close(),
                    Message::CopyInput | Message::CopyFirst => {
                        self.preview.action(preview::Action::Copy)
                    }
                    Message::Dropped(path) => self.preview.action(preview::Action::File(path)),
                    Message::Pin => self.preview.action(preview::Action::Pin),
                    Message::Swap => self.preview.action(preview::Action::SelectText),
                    Message::Submit => self.preview.action(preview::Action::Translate),
                    Message::Number(n) => self.preview.action(preview::Action::Highlight(n)),
                    Message::Preview(action) => self.preview.action(action),
                    _ => Task::none(),
                };
            }
            Message::In(_, msg) if matches!(*msg, Message::Preview(_)) => {
                self.current.actions_open = false;
                for pane in &mut self.others {
                    pane.actions_open = false;
                }
                return self.route(*msg);
            }
            Message::In(id, msg) => (id, *msg),
            Message::Focus(id, focused) => {
                if focused {
                    self.focused = Some(id)
                } else if self.focused == Some(id) {
                    self.focused = None
                }
                if !focused
                    && self
                        .pane(id)
                        .is_some_and(|p| p.kind != WindowKind::Main && !p.pinned)
                {
                    return Task::perform(
                        tokio::time::sleep(std::time::Duration::from_millis(140)),
                        move |_| Message::HideIfInactive(id),
                    );
                }
                return if focused && self.icon.as_ref().is_none_or(|i| i.0 != id) {
                    self.dismiss_icon()
                } else {
                    Task::none()
                };
            }
            Message::HideIfInactive(id) => {
                if self.focused != Some(id)
                    && !self.ocr_running
                    && self.settings_id.is_none()
                    && self
                        .pane(id)
                        .is_some_and(|p| !p.pinned && p.kind != WindowKind::Main)
                {
                    return window::set_mode(id, window::Mode::Hidden);
                }
                return Task::none();
            }
            Message::CloseWindow(id) if Some(id) == self.settings_id => {
                return self.update(Message::SavePreferences);
            }
            Message::CloseWindow(id) if self.pane(id).is_some() => (id, Message::CloseWindow(id)),
            Message::Window(kind, text) => return self.show_pane(kind, text),
            Message::SelectionReady(kind, version, result) => {
                self.ocr_running = false;
                if self.find_kind(kind).map(|p| p.editor_version) != version {
                    return Task::none();
                }
                return match result {
                    Ok(text) => self.show_pane(kind, Some(text)),
                    Err(e) => {
                        let open = self.show_pane(kind, None);
                        let id = self.find_kind(kind).map_or(self.main_window, |p| p.id);
                        open.chain(Task::done(Message::In(
                            id,
                            Box::new(Message::SelectionError(
                                self.pane(id).map_or(0, |p| p.editor_version),
                                e,
                            )),
                        )))
                    }
                };
            }
            Message::Clipboard => {
                return iced::clipboard::read()
                    .map(|text| Message::Window(WindowKind::Fixed, text));
            }
            Message::Favorites => {
                self.history_tab = false;
                let open = self.update(Message::OpenPreferences);
                return open.chain(self.update(Message::Section(Section::Records)));
            }
            Message::ToggleSelection => {
                self.preferences.selection_icon = !self.preferences.selection_icon;
                self.current.notice = self.preferences.save().err();
                return self.dismiss_icon();
            }
            msg => (self.main_window, msg),
        };
        if self.settings_id == Some(id) {
            return match msg {
                Message::Dropped(path) => self.update(Message::Dropped(path)),
                Message::Number(n) => Self::TABS.get(n).map_or_else(Task::none, |section| {
                    self.update(Message::Section(*section))
                }),
                Message::Migrate(true)
                    if cfg!(target_os = "macos") && self.section == Section::Advanced =>
                {
                    self.update(Message::Migrate(true))
                }
                Message::SpeakInput | Message::HidePane => self.update(Message::SavePreferences),
                Message::Escape => self.update(Message::ClosePreferences),
                _ => Task::none(),
            };
        }
        match msg {
            Message::Number(n) => {
                let Some(kind) = [WindowKind::Main, WindowKind::Mini, WindowKind::Fixed]
                    .get(n)
                    .copied()
                else {
                    return Task::none();
                };
                return self.show_pane(kind, None);
            }
            Message::Window(kind, content) => return self.show_pane(kind, content),
            Message::Clipboard
            | Message::Favorites
            | Message::ToggleSelection
            | Message::SelectionReady(..) => return self.route(msg),
            Message::Selection if !self.ocr_running => {
                let kind = self.preferences.shortcut_window;
                let version = self.find_kind(kind).map(|p| p.editor_version);
                self.ocr_running = true;
                let blocked = self.preferences.blocked_apps.clone();
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            easydict_platform::selected_text_excluding(&blocked)
                        })
                        .await
                        .map_err(|e| e.to_string())?
                    },
                    move |r| Message::SelectionReady(kind, version, r),
                );
            }
            Message::Selection => return Task::none(),

            Message::CloseWindow(w) if w != self.main_window && self.pane(w).is_some() => {
                return window::set_mode(w, window::Mode::Hidden);
            }
            _ => (),
        }
        if id == self.main_window || Some(id) == self.settings_id {
            return self.update(msg);
        }
        let Some(at) = self.others.iter().position(|p| p.id == id) else {
            return Task::none();
        };
        std::mem::swap(&mut self.current, &mut self.others[at]);
        let task = self.update(msg);
        std::mem::swap(&mut self.current, &mut self.others[at]);
        task.map(move |msg| Message::In(id, Box::new(msg)))
    }

    pub(crate) fn activate(&self) -> Task<Message> {
        let id = self.current.id;
        window::set_mode(id, window::Mode::Windowed)
            .chain(window::gain_focus(id))
            .chain(operation::focus(self.current.input_id()))
    }

    fn show_pane(&mut self, kind: WindowKind, value: Option<String>) -> Task<Message> {
        let mut open = Task::none();
        let mut newly_opened = false;
        let place = match kind {
            WindowKind::Main => Position::Former,
            WindowKind::Mini => self.preferences.mini_position,
            WindowKind::Fixed => self.preferences.fixed_position,
        };
        let id = if kind == WindowKind::Main {
            self.main_window
        } else if let Some(pane) = self.others.iter().find(|p| p.kind == kind) {
            pane.id
        } else {
            let mut settings = main_settings();
            settings.size =
                iced::Size::new(if kind == WindowKind::Mini { 340. } else { 380. }, 302.);
            settings.min_size = Some(iced::Size::new(300., 112.));
            if OptionKey::Pinned.enabled(&self.preferences) {
                settings.level = window::Level::AlwaysOnTop;
            }
            let size = settings.size;
            let (id, task) = window::open(settings);
            self.others
                .push(Pane::new(id, kind, &self.preferences, size));
            newly_opened = true;
            open = task.discard();
            id
        };
        let pane = self.pane(id).unwrap();
        let size = pane.query_size;
        let cursor = selection::cursor();
        let position = if place == Position::Former && !newly_opened {
            Task::none()
        } else {
            window::monitor_size(id).then(move |screen| {
                let Some(screen) = screen else {
                    return Task::none();
                };
                let center = iced::Point::new(
                    (screen.width - size.width) / 2.,
                    (screen.height - size.height) / 2.,
                );
                let position = match place {
                    Position::Mouse => {
                        cursor.map_or(center, |point| limit_to_screen(point, screen, size))
                    }
                    Position::Right => {
                        iced::Point::new((screen.width - size.width - 18.).max(0.), 55.)
                    }
                    _ => center,
                };
                window::move_to(id, position)
            })
        };
        let launch = self.route(Message::In(id, Box::new(Message::Present(value))));
        open.chain(position).chain(launch)
    }

    pub fn present(&mut self, value: Option<String>) -> Task<Message> {
        let show = self.activate();
        if let Some(value) = value.filter(|v| !v.trim().is_empty()) {
            let p = &self.preferences;
            let text = selected_input(&value, p);
            let copy = if OptionKey::CopySelection.enabled(p) {
                iced::clipboard::write(value)
            } else {
                Task::none()
            };
            self.current.editor = text_editor::Content::with_text(&text);
            self.current.editor_version += 1;
            self.current.notice = None;
            self.current.mode = Mode::Standard;
            if OptionKey::QuerySelection.enabled(p) {
                return show.chain(Task::batch([copy, self.query()]));
            }
            self.current.show_input = true;
            self.cancel_queries();
            self.current.cards.clear();
            self.current.request = None;
            return show.chain(copy);
        }
        self.current.show_input = true;
        if OptionKey::SelectInput.enabled(&self.preferences) {
            self.current.editor.perform(text_editor::Action::SelectAll);
        }
        show
    }
}

fn limit_to_screen(point: iced::Point, screen: iced::Size, size: iced::Size) -> iced::Point {
    let mut p = point + iced::Vector::new(10., 14.);
    // A global point outside the primary display belongs to another monitor.
    if (0.0..=screen.width).contains(&point.x) && (0.0..=screen.height).contains(&point.y) {
        p.x = p.x.min((screen.width - size.width - 6.).max(0.));
        p.y = p.y.min((screen.height - size.height - 6.).max(0.));
    }
    p
}

fn selected_input(text: &str, p: &Preferences) -> String {
    let join = if OptionKey::ReplaceNewline.enabled(p) {
        " "
    } else {
        "\n"
    };
    text.lines()
        .map(|line| {
            let trimmed = line.trim_start();
            if OptionKey::StripComments.enabled(p) {
                for prefix in ["/// ", "// ", "/* ", "* ", "# ", "-- "] {
                    if let Some(value) = trimmed.strip_prefix(prefix) {
                        return value.trim_end_matches(" */");
                    }
                }
            }
            line
        })
        .collect::<Vec<_>>()
        .join(join)
}
