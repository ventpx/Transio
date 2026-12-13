//! Each query window owns its editor, asynchronous results and size. Settings and
//! application integrations are shared. Only the UI thread dispatches these events.
use super::*;

/// The decorated windows all use the same full-size content style. The
/// control row and the space below it are independent layout dimensions.
#[derive(Clone, Copy, Debug)]
pub(super) struct TitleBar {
    pub leading: f32,
    pub row_height: f32,
}

impl Default for TitleBar {
    fn default() -> Self {
        Self {
            leading: if cfg!(target_os = "macos") { 77. } else { 8. },
            row_height: if cfg!(target_os = "macos") { 32. } else { 36. },
        }
    }
}

#[cfg(target_os = "macos")]
impl TitleBar {
    fn measure_view(view: &objc2_app_kit::NSView) -> Option<Self> {
        use objc2_app_kit::NSWindowButton;
        let zoom = view
            .window()?
            .standardWindowButton(NSWindowButton::ZoomButton)?;
        let frame = zoom.convertRect_toView(zoom.bounds(), Some(view));
        let mid_y = frame.origin.y + frame.size.height / 2.;
        let center = if view.isFlipped() {
            mid_y
        } else {
            view.bounds().size.height - mid_y
        };
        let right = frame.origin.x + frame.size.width;
        Self::from_button(center, right)
    }

    fn from_button(center: f64, right: f64) -> Option<Self> {
        // An initially hidden window may not have laid out its controls yet.
        if !(10.0..=19.0).contains(&center) || !(45.0..=100.0).contains(&right) {
            return None;
        }
        Some(Self {
            leading: right.ceil() as f32 + 8.,
            row_height: (2. * center).round() as f32,
        })
    }

    pub fn measure(id: window::Id) -> Task<Message> {
        window::run(id, |window| {
            use iced::window::raw_window_handle::RawWindowHandle;
            let RawWindowHandle::AppKit(raw) = window.window_handle().ok()?.as_raw() else {
                return None;
            };
            // SAFETY: iced supplies the live content view on the AppKit thread
            // for this callback. Only point measurements escape the callback.
            let view = unsafe { raw.ns_view.cast::<objc2_app_kit::NSView>().as_ref() };
            Self::measure_view(view)
        })
        .then(|metrics| metrics.map_or_else(Task::none, |bar| Task::done(Message::TitleBar(bar))))
    }
}

pub(super) struct Pane {
    pub id: window::Id,
    pub kind: WindowKind,
    pub pinned: bool,
    pub editor: text_editor::Content,
    pub composing: bool,
    pub cards: Vec<Card>,
    pub detecting: Option<(u64, task::Handle)>,
    pub request: Option<Query>,
    pub source: String,
    pub target: String,
    pub actions_open: bool,
    pub action_index: Option<usize>,
    pub layout_version: u64,
    pub editor_version: u64,
    pub growth: transio_platform::GrowthStage,
    pub query_size: iced::Size,
    pub notice: Option<String>,
    pub selection_error: Option<SelectionError>,
    pub auto_copy: bool,
    pub empty_clipboard: bool,
    pub copied: Option<(std::time::Instant, Option<usize>)>,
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
            composing: false,
            cards: vec![],
            detecting: None,
            request: None,
            source: p.source.clone(),
            target: p.target.clone(),
            actions_open: false,
            action_index: None,
            layout_version: 0,
            editor_version: 0,
            growth: Default::default(),
            query_size: size,
            notice: None,
            selection_error: None,
            auto_copy: false,
            empty_clipboard: false,
            copied: None,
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

    #[cfg(target_os = "macos")]
    fn refresh_accessibility(&mut self, allowed: impl FnOnce() -> bool) {
        if self.selection_error == Some(SelectionError::AccessibilityRequired) && allowed() {
            self.selection_error = None;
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

    pub fn pane_mut(&mut self, id: window::Id) -> Option<&mut Pane> {
        std::iter::once(&mut self.current)
            .chain(self.others.iter_mut())
            .find(|p| p.id == id)
    }

    // Route replies back to their originating window, even when a later
    // keyboard shortcut has activated another editor.
    pub fn route(&mut self, message: Message) -> Task<Message> {
        let (id, msg) = match message {
            #[cfg(target_os = "macos")]
            Message::TitleBar(bar) => {
                self.title_bar = bar;
                return Task::none();
            }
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
            Message::In(id, msg) => {
                if let Message::MenuKey(key) = *msg {
                    return view::actions::navigate(self, id, key);
                }
                // Actions routed before update (e.g. opening another window) also dismiss the menu.
                if matches!(
                    *msg,
                    Message::Window(..)
                        | Message::Clipboard
                        | Message::Favorites
                        | Message::Selection
                        | Message::Number(_)
                ) && let Some(pane) = self.pane_mut(id)
                {
                    pane.actions_open = false;
                }
                (id, *msg)
            }
            Message::Composing(id, active) => {
                if let Some(pane) = self.pane_mut(id) {
                    pane.composing = active;
                }
                return Task::none();
            }
            Message::Focus(id, focused) => {
                #[cfg(target_os = "macos")]
                if focused && let Some(pane) = self.pane_mut(id) {
                    pane.refresh_accessibility(transio_platform::accessibility_allowed);
                }
                if !focused && let Some(pane) = self.pane_mut(id) {
                    pane.composing = false;
                    pane.actions_open = false;
                }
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
                return self.save_preferences(true);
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
                self.record_search.clear();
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
                Message::Traverse(true) => operation::focus_previous(),
                Message::Traverse(false) => operation::focus_next(),
                Message::Find if self.section == Section::Services => {
                    operation::focus("service-search")
                }
                Message::Find if self.section == Section::Records => operation::snap_to(
                    "prefs-scroll",
                    iced::widget::scrollable::RelativeOffset::START,
                )
                .chain(operation::focus("record-search")),
                Message::Number(n) => Self::TABS.get(n).map_or_else(Task::none, |section| {
                    self.update(Message::Section(*section))
                }),
                Message::Migrate(true)
                    if cfg!(target_os = "macos") && self.section == Section::Advanced =>
                {
                    self.update(Message::Migrate(true))
                }
                Message::SpeakInput => self.update(Message::SavePreferences),
                Message::HidePane => self.save_preferences(true),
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
                            transio_platform::selected_text_excluding(&blocked)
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
            self.current.selection_error = None;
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

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn returning_from_settings_only_clears_a_granted_permission() {
        let mut pane = Pane::new(
            window::Id::unique(),
            WindowKind::Main,
            &Preferences::default(),
            iced::Size::new(360., 302.),
        );
        pane.selection_error = Some(SelectionError::AccessibilityRequired);
        pane.refresh_accessibility(|| false);
        assert_eq!(
            pane.selection_error,
            Some(SelectionError::AccessibilityRequired)
        );
        pane.refresh_accessibility(|| true);
        assert!(pane.selection_error.is_none());
        pane.selection_error = Some(SelectionError::NoSelection);
        pane.refresh_accessibility(|| panic!("no permission check needed"));
        assert_eq!(pane.selection_error, Some(SelectionError::NoSelection));
    }

    #[test]
    fn title_controls_share_native_axis_and_clear_zoom_button() {
        for (center, right) in [(16., 69.), (14., 66.5), (11., 61.)] {
            let bar = TitleBar::from_button(center, right).unwrap();
            assert_eq!(f64::from(bar.row_height) / 2., center);
            assert!(f64::from(bar.leading) >= right + 8.);
        }
        assert!(TitleBar::from_button(0., 0.).is_none());
    }
}
