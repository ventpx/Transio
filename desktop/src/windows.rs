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

pub(super) struct Screenshot {
    pub token: u64,
    pub version: u64,
    pub thumbnail: Option<iced::widget::image::Handle>,
}

pub(super) struct Pane {
    pub screenshot: Option<Screenshot>,
    pub id: window::Id,
    pub kind: WindowKind,
    pub pinned: bool,
    pub editor: text_editor::Content,
    pub composing: bool,
    pub cards: Vec<Card>,
    pub detecting: Option<(u64, task::Handle)>,
    pub debounce: Option<task::Handle>,
    pub request: Option<Arc<Query>>,
    pub request_version: u64,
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
            debounce: None,
            request: None,
            request_version: 0,
            source: p.source.clone(),
            target: p.target.clone(),
            actions_open: false,
            action_index: None,
            layout_version: 0,
            editor_version: 0,
            screenshot: None,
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

    pub fn replace_input(&mut self, text: String) {
        use text_editor::{Action, Edit, Motion};
        // Keep the current viewport. A new Content::with_text initially lays
        // out the entire document with unbounded width and height.
        self.editor.perform(Action::SelectAll);
        self.editor
            .perform(Action::Edit(Edit::Paste(Arc::new(text))));
        self.editor.perform(Action::Move(Motion::DocumentStart));
        self.editor_version = self.editor_version.wrapping_add(1);
    }

    // Reading iced's editor materializes every line. During streaming the
    // editor draws itself, so only the trimmed query is needed for controls.
    pub fn view_input(&self) -> std::borrow::Cow<'_, str> {
        if self.show_input
            && self.request_version == self.editor_version
            && let Some(q) = &self.request
        {
            return std::borrow::Cow::Borrowed(&q.text);
        }
        std::borrow::Cow::Owned(self.editor.text())
    }

    pub fn active_screenshot(&self) -> Option<&Screenshot> {
        self.screenshot
            .as_ref()
            .filter(|s| s.version == self.editor_version)
    }

    pub fn stop_detection(&mut self) {
        self.debounce = None;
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
            Self::Studio => ("Capture", "截图"),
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
    #[cfg(target_os = "macos")]
    pub(super) fn refresh_accessibility(&mut self) {
        // One permission covers all windows, even when returning to Preferences.
        let allowed = std::cell::LazyCell::new(transio_platform::accessibility_allowed);
        for pane in std::iter::once(&mut self.current).chain(&mut self.others) {
            pane.refresh_accessibility(|| *allowed);
        }
    }

    pub const TABS: [Section; 9] = [
        Section::Studio,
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
            Message::Studio(capture::Action::Start) if self.studio.recording => {
                // A registered chord is delivered as a global action instead of a local key.
                if let Some((draft, _)) = &mut self.editing {
                    draft
                        .capture
                        .shortcut
                        .clone_from(&self.preferences.capture.shortcut);
                }
                self.studio.recording = false;
                return Task::none();
            }
            Message::Studio(capture::Action::Read(cmd)) => return self.read_capture(cmd),
            Message::Studio(action) => {
                if self.studio.configure(
                    &action,
                    self.settings_id,
                    self.editing.as_mut().map(|(p, _)| &mut p.capture),
                ) {
                    return Task::none();
                }
                let (task, changed) = self
                    .studio
                    .update_preferences(action, &mut self.preferences.capture);
                if changed {
                    if let Some((draft, _)) = &mut self.editing {
                        draft.capture.beautify = self.preferences.capture.beautify;
                    }
                    if let Err(error) = self.preferences.save() {
                        self.current.notice = Some(error);
                    }
                }
                let task = task.map(Message::Studio);
                if self.studio.capturing() && self.icon.is_some() {
                    return self.dismiss_icon().chain(task);
                }
                return task;
            }
            Message::CloseWindow(id) if self.studio.owns(id) => {
                return self.route(Message::Studio(capture::Action::Close(id)));
            }
            Message::In(id, _)
                if self.studio.owns(id)
                    || self.studio.recording && self.settings_id == Some(id) =>
            {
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
                if focused {
                    self.refresh_accessibility();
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
                    return hide_pane(id);
                }
                return Task::none();
            }
            Message::CloseWindow(id) if Some(id) == self.settings_id => {
                return self.save_preferences(true);
            }
            Message::CloseWindow(id) if self.pane(id).is_some() => (id, Message::CloseWindow(id)),
            // Global shortcuts and the tray have no originating editor. Bind the
            // whole capture, including its asynchronous replies, to the chosen pane.
            Message::Capture if !self.ocr_running => {
                let (id, open) = self.ensure_pane(self.preferences.shortcut_window);
                let capture = self.route(Message::In(id, Box::new(Message::Capture)));
                return open.chain(capture);
            }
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
                if let Some((draft, _)) = &mut self.editing {
                    draft.selection_icon = self.preferences.selection_icon;
                }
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
                #[cfg(target_os = "windows")]
                let read = transio_platform::selection_request();
                #[cfg(not(target_os = "windows"))]
                let read = {
                    let blocked = self.preferences.blocked_apps.clone();
                    move || transio_platform::selected_text_excluding(&blocked)
                };
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(read)
                            .await
                            .map_err(|e| e.to_string())?
                    },
                    move |r| Message::SelectionReady(kind, version, r),
                );
            }
            Message::Selection => return Task::none(),

            Message::CloseWindow(w) if w != self.main_window && self.pane(w).is_some() => {
                return hide_pane(w);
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

    fn ensure_pane(&mut self, kind: WindowKind) -> (window::Id, Task<Message>) {
        if let Some(pane) = self.find_kind(kind) {
            return (pane.id, Task::none());
        }
        let mut settings = main_settings();
        // Opening a capture target must not show it in the screenshot.
        settings.visible = false;
        settings.size = iced::Size::new(if kind == WindowKind::Mini { 340. } else { 380. }, 302.);
        settings.min_size = Some(iced::Size::new(300., 112.));
        if OptionKey::Pinned.enabled(&self.preferences) {
            settings.level = window::Level::AlwaysOnTop;
        }
        let size = settings.size;
        let (id, task) = window::open(settings);
        self.others
            .push(Pane::new(id, kind, &self.preferences, size));
        (id, task.discard())
    }

    fn show_pane(&mut self, kind: WindowKind, value: Option<String>) -> Task<Message> {
        let (id, open) = self.ensure_pane(kind);
        let position = self.position_pane(id, kind);
        let launch = self.route(Message::In(id, Box::new(Message::Present(value))));
        open.chain(position).chain(launch)
    }

    pub(super) fn position_pane(&self, id: window::Id, kind: WindowKind) -> Task<Message> {
        let place = pane_position(&self.preferences, kind);
        if place == Position::Former {
            // A new pane already starts centered, as specified by main_settings.
            return Task::none();
        }
        let cursor = selection::cursor();
        #[cfg(target_os = "windows")]
        if let Some(point) = cursor {
            return window::run(id, move |window| {
                use iced::window::raw_window_handle::RawWindowHandle;
                if let Ok(handle) = window.window_handle()
                    && let RawWindowHandle::Win32(raw) = handle.as_raw()
                {
                    place_window(raw.hwnd, point, Some(place));
                }
            })
            .discard();
        }
        let screen = display_frame(id, cursor);
        screen.then(move |frame| {
            let Some(frame) = frame else {
                return Task::none();
            };
            window::size(id)
                .then(move |size| window::move_to(id, placement(place, frame, size, cursor)))
        })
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
            self.current.replace_input(text);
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

pub(super) fn hide_pane(id: window::Id) -> Task<Message> {
    let hide = window::set_mode(id, window::Mode::Hidden);
    #[cfg(windows)]
    let hide = hide.chain(
        window::run(id, |window| {
            use iced::window::raw_window_handle::RawWindowHandle;
            use windows_sys::Win32::UI::WindowsAndMessaging::IsWindowVisible;
            if let Ok(handle) = window.window_handle()
                && let RawWindowHandle::Win32(raw) = handle.as_raw()
            {
                // The pane may already have reopened. The borrowed handle
                // stays valid for the duration of this event loop callback.
                if unsafe { IsWindowVisible(raw.hwnd.get() as _) } == 0 {
                    iced_tiny_skia::window::compositor::suspend(raw.hwnd);
                }
            }
        })
        .discard(),
    );
    hide
}

fn pane_position(prefs: &Preferences, kind: WindowKind) -> Position {
    match kind {
        WindowKind::Main => Position::Former,
        WindowKind::Mini => prefs.mini_position,
        WindowKind::Fixed => prefs.fixed_position,
    }
}

#[cfg(target_os = "windows")]
pub(super) fn place_window(
    handle: std::num::NonZeroIsize,
    cursor: iced::Point,
    pane: Option<Position>,
) {
    use windows_sys::Win32::{
        Foundation::{POINT, RECT},
        Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint},
        UI::{
            HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI},
            WindowsAndMessaging::{
                GetWindowRect, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos,
            },
        },
    };
    let hwnd = handle.get() as _;
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let mut rect = RECT::default();
    // SAFETY: called on the event thread with iced's live HWND and stack outputs.
    unsafe {
        let monitor = MonitorFromPoint(
            POINT {
                x: cursor.x as i32,
                y: cursor.y as i32,
            },
            MONITOR_DEFAULTTONEAREST,
        );
        let current = GetDpiForWindow(hwnd);
        if current == 0
            || GetMonitorInfoW(monitor, &mut info) == 0
            || GetWindowRect(hwnd, &mut rect) == 0
        {
            return;
        }
        let (mut dpi, mut dy) = (current, current);
        if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dy) < 0 || dpi == 0 {
            dpi = current;
        }
        let work = info.rcWork;
        let frame = iced::Rectangle {
            x: work.left as f32,
            y: work.top as f32,
            width: (work.right - work.left) as f32,
            height: (work.bottom - work.top) as f32,
        };
        let size = iced::Size::new(
            (rect.right - rect.left) as f32,
            (rect.bottom - rect.top) as f32,
        ) * (96. / current as f32);
        let p = windows_position(frame, cursor, size, dpi as f32 / 96., pane);
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            p.x.round() as i32,
            p.y.round() as i32,
            0,
            0,
            SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOZORDER,
        );
    }
}

#[cfg(target_os = "windows")]
fn windows_position(
    work: iced::Rectangle,
    cursor: iced::Point,
    size: iced::Size,
    scale: f32,
    pane: Option<Position>,
) -> iced::Point {
    let frame = work * (1. / scale);
    let cursor = iced::Point::new(cursor.x / scale, cursor.y / scale);
    let p = match pane {
        Some(place) => placement(place, frame, size, Some(cursor)),
        None => {
            let dx = if cursor.x + 8. + size.width <= frame.x + frame.width {
                8.
            } else {
                -size.width - 8.
            };
            let dy = if cursor.y + 12. + size.height <= frame.y + frame.height {
                12.
            } else {
                -size.height - 12.
            };
            cursor + iced::Vector::new(dx, dy)
        }
    };
    iced::Point::new(
        (p.x * scale).clamp(work.x, work.x + (work.width - size.width * scale).max(0.)),
        (p.y * scale).clamp(work.y, work.y + (work.height - size.height * scale).max(0.)),
    )
}

fn display_frame(id: window::Id, _cursor: Option<iced::Point>) -> Task<Option<iced::Rectangle>> {
    // On macOS the hidden window may still be on a different display. Use the
    // screen where the selection ended, including its global origin in points.
    #[cfg(target_os = "macos")]
    if let Some(point) = _cursor {
        use core_graphics::display::CGDisplay;
        if let Ok(displays) = CGDisplay::active_displays() {
            for display in displays {
                let bounds = CGDisplay::new(display).bounds();
                let frame = iced::Rectangle {
                    x: bounds.origin.x as f32,
                    y: bounds.origin.y as f32,
                    width: bounds.size.width as f32,
                    height: bounds.size.height as f32,
                };
                if frame.contains(point) {
                    return Task::done(Some(frame));
                }
            }
        }
    }
    window::monitor_size(id).map(|size| size.map(iced::Rectangle::with_size))
}

fn placement(
    place: Position,
    frame: iced::Rectangle,
    size: iced::Size,
    cursor: Option<iced::Point>,
) -> iced::Point {
    let width = frame.width - size.width;
    let height = frame.height - size.height;
    match (place, cursor) {
        (Position::Right, _) => iced::Point::new(frame.x + (width - 18.).max(0.), frame.y + 55.),
        (Position::Mouse, Some(point)) => {
            let mut p = point + iced::Vector::new(10., 14.);
            if frame.contains(point) {
                p.x = p.x.min(frame.x + (width - 6.).max(0.));
                p.y = p.y.min(frame.y + (height - 6.).max(0.));
            }
            p
        }
        _ => iced::Point::new(frame.x + width / 2., frame.y + height / 2.),
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replacing_editor_content_preserves_line_endings_and_resets_selection() {
        let mut pane = Pane::new(
            window::Id::unique(),
            WindowKind::Main,
            &Preferences::default(),
            iced::Size::ZERO,
        );
        for (i, text) in [
            "first\nsecond\n",
            "\r\nHello 🌐\r\n中文\n\n",
            "",
            "  again  ",
        ]
        .iter()
        .enumerate()
        {
            pane.editor.perform(text_editor::Action::SelectAll);
            pane.replace_input((*text).into());
            assert_eq!(pane.editor.text(), *text);
            assert!(pane.editor.selection().is_none());
            let pos = pane.editor.cursor().position;
            assert_eq!((pos.line, pos.column), (0, 0));
            assert_eq!(pane.editor_version, i as u64 + 1);
        }
    }

    #[test]
    fn view_borrows_only_the_active_query_and_preserves_collapsed_text() {
        let mut pane = Pane::new(
            window::Id::unique(),
            WindowKind::Main,
            &Preferences::default(),
            iced::Size::ZERO,
        );
        pane.editor = text_editor::Content::with_text("  first\nsecond  ");
        pane.request = Some(Arc::new(Query {
            text: "first\nsecond".into(),
            source: "en".into(),
            target: "zh".into(),
        }));
        assert!(matches!(
            pane.view_input(),
            std::borrow::Cow::Borrowed("first\nsecond")
        ));
        pane.show_input = false;
        assert_eq!(pane.view_input(), "  first\nsecond  ");
        pane.show_input = true;
        pane.editor = text_editor::Content::with_text("   ");
        pane.editor_version += 1;
        assert_eq!(pane.view_input(), "   ");
        pane.request = None;
        assert_eq!(pane.view_input(), "   ");
    }

    #[test]
    fn editing_again_cancels_the_previous_auto_query_timer() {
        let mut pane = Pane::new(
            window::Id::unique(),
            WindowKind::Main,
            &Preferences::default(),
            iced::Size::ZERO,
        );
        let (_task, handle) = Task::<Message>::future(std::future::pending()).abortable();
        pane.debounce = Some(handle.clone().abort_on_drop());
        assert!(!handle.is_aborted());
        pane.stop_detection();
        assert!(handle.is_aborted());
        assert!(pane.debounce.is_none());
    }

    #[test]
    fn right_aligned_capture_stays_on_the_selected_display_regardless_of_cursor() {
        let prefs = Preferences {
            shortcut_window: WindowKind::Fixed,
            fixed_position: Position::Right,
            mini_position: Position::Mouse,
            ..Preferences::default()
        };
        let place = pane_position(&prefs, prefs.shortcut_window);
        let frame = iced::Rectangle {
            x: -1440.,
            y: -120.,
            width: 1440.,
            height: 900.,
        };
        let size = iced::Size::new(380., 302.);
        for point in [iced::Point::new(-1370., 80.), iced::Point::new(-75., 740.)] {
            assert_eq!(
                placement(place, frame, size, Some(point)),
                iced::Point::new(-398., -65.)
            );
        }
        let mini = Preferences {
            shortcut_window: WindowKind::Mini,
            mini_position: Position::Right,
            fixed_position: Position::Mouse,
            ..prefs
        };
        let place = pane_position(&mini, mini.shortcut_window);
        assert_eq!(
            placement(place, frame, iced::Size::new(340., 302.), None),
            iced::Point::new(-358., -65.)
        );
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn popup_stays_inside_secondary_work_area_at_mixed_dpi() {
        let work = iced::Rectangle {
            x: -1920.,
            y: -240.,
            width: 1920.,
            height: 1040.,
        };
        let cursor = iced::Point::new(-2., 798.);
        let size = iced::Size::new(32., 32.);
        assert_eq!(
            windows_position(work, cursor, size, 1.5, None),
            iced::Point::new(-62., 732.)
        );
        assert_eq!(
            windows_position(
                work,
                cursor,
                iced::Size::new(380., 302.),
                1.5,
                Some(Position::Right)
            ),
            iced::Point::new(-597., -157.5)
        );
    }

    #[test]
    fn pane_placement_respects_center_mouse_and_previous_position() {
        let prefs = Preferences {
            mini_position: Position::Mouse,
            fixed_position: Position::Center,
            ..Preferences::default()
        };
        let frame = iced::Rectangle::with_size(iced::Size::new(1440., 900.));
        let size = iced::Size::new(380., 302.);
        let cursor = Some(iced::Point::new(120., 90.));
        assert_eq!(
            placement(pane_position(&prefs, WindowKind::Mini), frame, size, cursor),
            iced::Point::new(130., 104.)
        );
        assert_eq!(
            placement(
                pane_position(&prefs, WindowKind::Fixed),
                frame,
                size,
                cursor
            ),
            iced::Point::new(530., 299.)
        );
        assert_eq!(pane_position(&prefs, WindowKind::Main), Position::Former);
    }

    #[cfg(target_os = "macos")]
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

    #[cfg(target_os = "macos")]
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
