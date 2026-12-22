//! Independent screenshot tool. Only the host's event loop, settings draft,
//! theme and native tray are shared with the query windows.
mod document;
mod export;
use export::Export;
mod floating_ui;
mod history;
#[cfg(target_os = "linux")]
mod linux;
mod native;
mod scroll;
mod trigger;
mod ui;
mod wallpaper;

use document::{Background, COLORS, Editor, Tool};
use history::{Kind, Library};
use iced::{Point, Rectangle, Size, Subscription, Task, widget::image::Handle, window};
use image::RgbaImage;
use native::{Region, Screen};
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};
use window::Id;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub enabled: bool,
    pub double: bool,
    pub finder: bool,
    pub shortcut: String,
    pub limit: usize,
    pub endpoint: String,
    pub beautify: document::Beautify,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: false,
            double: true,
            finder: true,
            shortcut: if cfg!(target_os = "macos") {
                String::new()
            } else {
                "Ctrl+Shift+4".into()
            },
            limit: 50,
            endpoint: String::new(),
            beautify: Default::default(),
        }
    }
}
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn handle(img: &Arc<RgbaImage>) -> Handle {
    struct Pixels(Arc<RgbaImage>);
    impl AsRef<[u8]> for Pixels {
        fn as_ref(&self) -> &[u8] {
            self.0.as_raw()
        }
    }
    let bytes = iced::advanced::graphics::core::Bytes::from_owner(Pixels(Arc::clone(img)));
    Handle::from_rgba(img.width(), img.height(), bytes)
}
fn clipboard(
    f: impl FnOnce(&mut arboard::Clipboard) -> Result<(), arboard::Error>,
) -> Result<(), String> {
    // X11 needs a live selection owner after the editor closes.
    thread_local! {static BOARD:std::cell::RefCell<Option<arboard::Clipboard>>=const{std::cell::RefCell::new(None)};}
    BOARD.with_borrow_mut(|board| {
        if board.is_none() {
            *board = Some(arboard::Clipboard::new().map_err(err)?)
        }
        f(board.as_mut().unwrap()).map_err(err)
    })
}

#[derive(Clone, Debug)]
pub enum Source {
    Screens(Vec<Screen>),
    File(PathBuf, Arc<RgbaImage>),
    #[cfg(target_os = "linux")]
    Portal(PathBuf, Arc<RgbaImage>),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Output {
    Copy,
    Save,
    Pin,
    Upload,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Properties,
    Style,
    Color,
}
#[derive(Clone, Debug)]
pub enum Edit {
    Toggle(Panel),
    Tool(Tool),
    Down(Point, f32),
    Move(Point),
    Up,
    Color(u32),
    Hex(String),
    Line(Tool),
    GrabText(Point),
    CommitText,
    Resize(Rectangle, bool),
    Width(f32),
    Scale(f32),
    Rotate(f32),
    Bend(f32),
    Text(String),
    Delete,
    Undo(bool),
    Background(Background),
    OuterRadius(i32),
    Padding(i32),
    Radius(i32),
    Shadow,
    Zoom(f32),
}
#[derive(Clone, Debug)]
pub enum Action {
    Start,
    Open,
    Record,
    Reset,
    Color,
    Sampled(Option<String>),
    Library,
    Loaded(Result<Option<Source>, String>),
    Chosen(Id, Rectangle),
    Close(Id),
    Drag(Id),
    Change(Edit),
    Pan(Id, iced::Vector),
    #[cfg(not(target_os = "macos"))]
    ResizeSurface(Id, Size),
    Preview(Id, Option<Rectangle>, Result<Handle, String>),
    Wallpaper(Id, Option<Arc<RgbaImage>>),
    Output(Output),
    Rendered(Id, Output, Result<Option<Arc<Rendered>>, String>),
    PinAt(Id, Arc<Rendered>, Option<Rectangle>),
    Scroll,
    Tick,
    Frame(Id, Result<(scroll::Outcome, Option<Handle>, u32), String>),
    Finish,
    Filter(Option<Kind>),
    Stars,
    Query(String),
    Star(i64),
    Delete(i64),
    Recopy(i64),
    Reopen(i64),
    ImportVideo,
    Video(Option<PathBuf>),
    ImportText,
    Text(Option<String>),
    Keys(Id, iced::keyboard::Key, iced::keyboard::Modifiers),
}
#[derive(Debug)]
pub struct Rendered {
    img: Arc<RgbaImage>,
    png: Vec<u8>,
    thumbnail: Vec<u8>,
    link: Option<String>,
}
struct Overlay {
    screen: Screen,
    handle: Handle,
}
enum WallpaperState {
    Idle,
    Loading(Option<Output>),
    Finished,
}
struct Session {
    id: Id,
    base: Arc<RgbaImage>,
    preview: Arc<RgbaImage>,
    painting: bool,
    dirty: bool,
    scale: f32,
    zoom: f32,
    offset: iced::Vector,
    render: Handle,
    editor: Editor,
    path: Option<PathBuf>,
    region: Option<Region>,
    backdrop: Option<Overlay>,
    resizing: Option<Rectangle>,
    typing: bool,
    hex: String,
    wallpaper_state: WallpaperState,
    panel: Option<Panel>,
    busy: bool,
}
impl Session {
    fn load_wallpaper(&mut self) -> Task<Action> {
        if !matches!(self.wallpaper_state, WallpaperState::Idle) {
            return Task::none();
        }
        self.wallpaper_state = WallpaperState::Loading(None);
        let id = self.id;
        Task::perform(
            async move {
                tokio::task::spawn_blocking(|| wallpaper::load().map(Arc::new))
                    .await
                    .ok()
                    .flatten()
            },
            move |wall| Action::Wallpaper(id, wall),
        )
    }
    fn preview(base: &Arc<RgbaImage>) -> (Arc<RgbaImage>, f32) {
        let (w, h) = base.dimensions();
        let scale = (1700. / w as f32).min(3000. / h as f32).min(1.);
        let preview = if scale < 1. {
            Arc::new(image::imageops::resize(
                base.as_ref(),
                (w as f32 * scale).round().max(1.) as u32,
                (h as f32 * scale).round().max(1.) as u32,
                image::imageops::FilterType::Triangle,
            ))
        } else {
            base.clone()
        };
        (preview, scale)
    }

    // Undo stores geometry, never another screen bitmap. Moving the top
    // left edge changes the local origin, not the marks' screen positions.
    fn recrop(&mut self, rect: Rectangle, record: bool) -> Result<(), String> {
        let (Some(overlay), Some(old)) = (&self.backdrop, self.region) else {
            return Ok(());
        };
        if rect == old.rect {
            return Ok(());
        }
        let new = overlay.screen.crop(rect);
        let base = new.selection(&overlay.screen.pixels)?;
        if record {
            self.editor.finish();
            self.editor.checkpoint();
            let delta = iced::Vector::new(old.x as f32 - new.x as f32, old.y as f32 - new.y as f32);
            for m in &mut self.editor.design.marks {
                for p in &mut m.points {
                    *p += delta;
                }
            }
            self.editor.design.selection = Some(rect);
        }
        self.region = Some(new);
        (self.preview, self.scale) = Self::preview(&base);
        self.render = handle(&self.preview);
        self.base = base;
        self.zoom = 1.;
        Ok(())
    }

    fn editing_text(&self) -> Option<&document::Mark> {
        self.editor
            .selected()
            .filter(|m| self.typing && m.tool == Tool::Text)
    }

    // Coalesce pointer motion: at most one bitmap render per active editor.
    // Intermediate frames can be dropped, input samples are always retained.
    fn repaint(&mut self) -> Task<Action> {
        if self.painting {
            self.dirty = true;
            return Task::none();
        }
        self.painting = true;
        self.dirty = false;
        let (id, base, scale, mut design, wall) = (
            self.id,
            self.preview.clone(),
            self.scale,
            self.editor.design.clone(),
            self.editor.wallpaper.clone(),
        );
        // The live on-canvas field draws the active text, while exports
        // always render the complete design, even before Return is pressed.
        if self.editing_text().is_some()
            && let Some(i) = self.editor.selected
        {
            design.marks.remove(i);
        }
        let crop = design.selection;
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    let image = design.render(&base, scale, wall.as_deref());
                    Handle::from_rgba(image.width(), image.height(), image.into_raw())
                })
                .await
                .map_err(err)
            },
            move |frame| Action::Preview(id, crop, frame),
        )
    }
    fn edit(&mut self, e: Edit) -> Result<(), String> {
        let ed = &mut self.editor;
        match e {
            Edit::Resize(rect, finish) => {
                self.resizing = (!finish).then_some(rect);
                if finish {
                    self.typing = false;
                    self.recrop(rect, true)?;
                }
                return Ok(());
            }
            Edit::CommitText => {
                self.typing = false;
                self.panel = None;
            }
            Edit::GrabText(p) => ed.grab_text(p),
            Edit::Line(kind) if kind.is_line() => {
                if ed.tool.is_line() {
                    ed.tool = kind;
                }
                if let Some(i) = ed.selected
                    && ed.design.marks[i].tool.is_line()
                    && ed.design.marks[i].tool != kind
                {
                    ed.checkpoint();
                    ed.design.marks[i].tool = kind;
                }
            }
            Edit::Hex(value) => {
                self.hex = value
                    .trim_start_matches('#')
                    .chars()
                    .filter(char::is_ascii_hexdigit)
                    .take(6)
                    .collect();
                if self.hex.len() == 6
                    && let Ok(color) = u32::from_str_radix(&self.hex, 16)
                {
                    self.edit(Edit::Color(color))?;
                }
            }
            Edit::Toggle(panel) => {
                if panel == Panel::Color {
                    self.hex = format!("{:06X}", ed.color);
                }
                self.panel = (self.panel != Some(panel)).then_some(panel);
                return Ok(());
            }
            Edit::Tool(t) => {
                ed.finish();
                self.panel = Some(Panel::Properties);
                self.typing = false;
                ed.tool = t;
                ed.selected = None;
                return Ok(());
            }
            Edit::Down(p, t) => {
                ed.start(p, t);
                self.typing = ed.selected().is_some_and(|m| m.tool == Tool::Text);
                self.panel = match ed.tool {
                    Tool::Text => Some(Panel::Properties),
                    Tool::Select => ed.selected.map(|_| Panel::Properties),
                    _ => self.panel.filter(|p| *p == Panel::Properties),
                };
            }
            Edit::Move(p) => ed.motion(p),
            Edit::Up => {
                ed.finish();
                return Ok(());
            }
            Edit::Undo(redo) => {
                self.typing = false;
                ed.history(redo);
                if let Some(r) = ed.design.selection {
                    self.recrop(r, false)?;
                }
            }
            Edit::Zoom(f) => {
                self.zoom = (self.zoom * f).clamp(1., 16.);
                return Ok(());
            }
            Edit::Background(bg) => {
                if bg == Background::Wallpaper && ed.wallpaper.is_none() {
                    return Ok(());
                }
                ed.checkpoint();
                ed.design.style.background = bg;
            }
            Edit::Padding(v) => {
                ed.checkpoint();
                ed.design.style.padding = ed.design.style.padding.saturating_add_signed(v).min(320);
            }
            Edit::Radius(v) => {
                ed.checkpoint();
                let radius = ed.design.style.available(ed.wallpaper.is_some()).radius();
                ed.design.style.radius = Some(radius.saturating_add_signed(v).min(320));
            }
            Edit::OuterRadius(v) => {
                ed.checkpoint();
                ed.design.style.outer_radius = ed
                    .design
                    .style
                    .outer_radius
                    .saturating_add_signed(v)
                    .min(320);
            }
            Edit::Shadow => {
                ed.checkpoint();
                ed.design.style.shadow = !ed.design.style.shadow;
            }
            e => {
                if let Edit::Color(i) = e {
                    self.hex = format!("{i:06X}");
                    ed.color = i
                }
                if let Edit::Width(v) = e {
                    ed.width = (ed.width + v).clamp(1., 64.)
                }
                let Some(i) = ed.selected else { return Ok(()) };
                ed.finish();
                if ed.selected != Some(i) {
                    return Ok(());
                }
                ed.checkpoint();
                let m = &mut ed.design.marks[i];
                match e {
                    Edit::Color(i) => m.color = i,
                    Edit::Width(_) => m.width = ed.width,
                    Edit::Text(v) if m.tool == Tool::Text => {
                        m.text = v.chars().take(1024).collect()
                    }
                    Edit::Delete => {
                        self.typing = false;
                        ed.design.marks.remove(i);
                        ed.selected = None;
                    }
                    Edit::Rotate(v) => {
                        self.typing = false;
                        m.angle = (m.angle + v) % 360.;
                    }
                    Edit::Bend(v) => m.bend = (m.bend + v).clamp(-2., 2.),
                    Edit::Scale(f) => {
                        let c = m.bounds().center();
                        for p in &mut m.points {
                            *p = c + (*p - c) * f;
                        }
                        if matches!(
                            m.tool,
                            Tool::Text | Tool::Number | Tool::Pen | Tool::Highlight | Tool::Mosaic
                        ) {
                            m.width = (m.width * f).clamp(1., 64.);
                            ed.width = m.width;
                        }
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    }
}
struct Scrolling {
    id: Id,
    edges: Vec<Id>,
    preview: Id,
    layout: floating_ui::Layout,
    region: Region,
    stitcher: Arc<Mutex<scroll::Stitcher>>,
    thumbnail: Handle,
    height: u32,
    status: scroll::Outcome,
    busy: bool,
    finish: bool,
}
impl Scrolling {
    fn windows(&self) -> impl Iterator<Item = Id> + '_ {
        [self.id, self.preview]
            .into_iter()
            .chain(self.edges.iter().copied())
    }
    fn owns(&self, id: Id) -> bool {
        self.windows().any(|w| w == id)
    }
}

#[derive(Default)]
pub struct Studio {
    pub recording: bool,

    loading: bool,
    picking: bool,
    screens: std::collections::HashMap<Id, Overlay>,
    session: Option<Session>,
    scroll: Option<Scrolling>,
    pins: std::collections::HashMap<Id, Handle>,
    #[cfg(not(target_os = "macos"))]
    pin_radii: std::collections::HashMap<Id, f32>,
    history: Option<Id>,
    library: Library,
    notice: Option<String>,
}

impl Studio {
    fn active(&self) -> bool {
        self.loading
            || self.session.is_some()
            || !self.screens.is_empty()
            || self.scroll.is_some()
            || self.history.is_some()
            || !self.pins.is_empty()
    }
    pub fn owns(&self, id: Id) -> bool {
        self.history == Some(id)
            || self.pins.contains_key(&id)
            || self.screens.contains_key(&id)
            || self.session.as_ref().is_some_and(|s| s.id == id)
            || self.scroll.as_ref().is_some_and(|s| s.owns(id))
    }
    pub fn close(&mut self, id: Id) -> Task<Action> {
        if self.screens.contains_key(&id) {
            return self.close_screens();
        }
        if self.history == Some(id) {
            self.history = None;
        }
        if self.session.as_ref().is_some_and(|s| s.id == id) {
            self.session = None;
        }
        if let Some(scroll) = self.scroll.take_if(|s| s.owns(id)) {
            return Task::batch(scroll.windows().map(window::close));
        }
        self.pins.remove(&id);
        #[cfg(not(target_os = "macos"))]
        self.pin_radii.remove(&id);
        window::close(id)
    }
    fn close_screens(&mut self) -> Task<Action> {
        self.picking = false;
        Task::batch(self.screens.drain().map(|(id, _)| window::close(id)))
    }
    pub fn trim(&mut self, limit: usize) {
        if let Err(e) = self
            .library
            .load()
            .and_then(|_| self.library.commit(self.library.items.clone(), limit))
        {
            self.notice = Some(e);
        }
    }
    fn show_history(&mut self) -> Task<Action> {
        if let Some(id) = self.history {
            return window::gain_focus(id);
        }
        if let Err(e) = self.library.load() {
            self.notice = Some(e)
        }
        let (id, open) = window::open(window::Settings {
            size: Size::new(700., 540.),
            min_size: Some(Size::new(590., 300.)),
            position: window::Position::Centered,
            exit_on_close_request: false,
            ..Default::default()
        });
        self.history = Some(id);
        open.discard().chain(window::gain_focus(id))
    }
    fn show_editor(
        &mut self,
        base: Arc<RgbaImage>,
        path: Option<PathBuf>,
        overlay: Option<(Id, Region, Overlay)>,
        style: document::Beautify,
    ) -> Task<Action> {
        let (id, region, backdrop, open) = if let Some((id, region, handle)) = overlay {
            (id, Some(region), Some(handle), Task::none())
        } else {
            // Files and stitched images have no screen selection to reuse.
            let (id, open) = window::open(window::Settings {
                transparent: cfg!(target_os = "macos"),
                visible: !cfg!(target_os = "macos"),
                size: Size::new(960., 680.),
                min_size: Some(Size::new(720., 390.)),
                position: window::Position::Centered,
                decorations: false,
                exit_on_close_request: false,
                ..Default::default()
            });
            (id, None, None, open)
        };
        let (preview, scale) = Session::preview(&base);
        let mut editor = Editor::new(8.);
        editor.design.selection = region.map(|r| r.rect);
        editor.design.style = style.bounded();
        let mut session = Session {
            id,
            base,
            render: handle(&preview),
            preview,
            resizing: None,
            typing: false,
            hex: String::new(),
            wallpaper_state: WallpaperState::Idle,
            painting: false,
            dirty: false,
            scale,
            zoom: 1.,
            offset: iced::Vector::ZERO,
            editor,
            path,
            region,
            backdrop,
            panel: None,
            busy: false,
        };
        let initial = match style.background {
            Background::Wallpaper => session.load_wallpaper(),
            Background::None if style.radius() == 0 => Task::none(),
            _ => session.repaint(),
        };
        self.session = Some(session);
        self.notice = None;
        let open = if region.is_none() {
            open.discard().chain(floating_ui::shape(id, None, 14.))
        } else {
            open.discard()
        };
        Task::batch([open.chain(window::gain_focus(id)), initial])
    }
    pub fn update_preferences(&mut self, action: Action, cfg: &mut Config) -> (Task<Action>, bool) {
        let style = |studio: &Self| studio.session.as_ref().map(|s| s.editor.design.style);
        let previous = style(self);
        let task = self.update(action, cfg);
        if let (Some(before), Some(after)) = (previous, style(self))
            && before != after
            && after != cfg.beautify
        {
            cfg.beautify = after;
            return (task, true);
        }
        (task, false)
    }

    pub fn update(&mut self, a: Action, cfg: &Config) -> Task<Action> {
        if !cfg.enabled
            && (!self.active()
                || matches!(
                    a,
                    Action::Start | Action::Open | Action::Library | Action::Color
                ))
        {
            return Task::none();
        }
        match self.try_action(a, cfg) {
            Ok(task) => task,
            Err(e) => {
                self.notice = Some(e);
                if self.session.is_none() && self.scroll.is_none() {
                    self.show_history()
                } else {
                    Task::none()
                }
            }
        }
    }
    fn try_action(&mut self, a: Action, cfg: &Config) -> Result<Task<Action>, String> {
        use Action as A;
        let none = Task::none();
        match a {
            A::Record | A::Reset => {}
            A::Keys(id, key, mods) => return Ok(self.key(id, key, mods)),
            A::Close(id) => return Ok(self.close(id)),
            A::Drag(id) => return Ok(window::drag(id)),
            A::Start | A::Open | A::Color | A::Reopen(_) => {
                if self.loading || !self.screens.is_empty() {
                    return Ok(none);
                }
                if let Some(s) = &self.session {
                    return Ok(window::gain_focus(s.id));
                }
                if let Some(s) = &self.scroll {
                    return Ok(window::gain_focus(s.id));
                }
                self.notice = None;
                #[cfg(target_os = "macos")]
                if matches!(a, A::Color) {
                    return Ok(native::sample_color());
                }
                #[cfg(target_os = "linux")]
                if std::env::var_os("WAYLAND_DISPLAY").is_some() {
                    if matches!(a, A::Color) {
                        return Ok(Task::perform(linux::pick(), A::Sampled));
                    }
                    if matches!(a, A::Start) {
                        self.loading = true;
                        return Ok(Task::perform(linux::portal(), A::Loaded));
                    }
                }
                self.picking = matches!(a, A::Color);
                self.loading = true;
                let from_history = if let A::Reopen(id) = a {
                    Some(self.library.path(id))
                } else {
                    None
                };
                #[cfg(target_os = "macos")]
                let finder = cfg.finder && matches!(a, A::Start);
                return Ok(Task::perform(
                    async move {
                        let path = if matches!(a, A::Open) {
                            let Some(file) = rfd::AsyncFileDialog::new()
                                .add_filter(
                                    "Image",
                                    &["png", "jpg", "jpeg", "bmp", "tiff", "webp", "gif"],
                                )
                                .pick_file()
                                .await
                            else {
                                return Ok(None);
                            };
                            Some(file.path().to_owned())
                        } else {
                            from_history
                        };
                        tokio::task::spawn_blocking(move || {
                            if let Some(p) = path {
                                return native::open(p).map(Some);
                            }
                            #[cfg(target_os = "macos")]
                            if finder
                                && let Some(path) = native::finder()
                                && let Ok(file) = native::open(path)
                            {
                                return Ok(Some(file));
                            }
                            native::screens().map(|v| Some(Source::Screens(v)))
                        })
                        .await
                        .map_err(err)?
                    },
                    A::Loaded,
                ));
            }
            A::Loaded(result) => {
                self.loading = false;
                match result? {
                    None => {}
                    #[cfg(target_os = "linux")]
                    Some(Source::Portal(path, img)) => {
                        return Ok(self.show_editor(img, Some(path), None, cfg.beautify));
                    }
                    // Files, including flattened history entries, already have
                    // their own framing. Do not add a second background.
                    Some(Source::File(path, img)) => {
                        return Ok(self.show_editor(img, Some(path), None, Default::default()));
                    }
                    Some(Source::Screens(screens)) => {
                        let mut tasks = vec![];
                        for screen in screens {
                            let b = screen.bounds;
                            let (id, open) = window::open(window::Settings {
                                // On Windows, place() shows the overlay at its final physical bounds.
                                visible: !cfg!(target_os = "windows"),
                                #[cfg(target_os = "windows")]
                                platform_specific: window::settings::PlatformSpecific {
                                    skip_taskbar: true,
                                    ..Default::default()
                                },
                                ..floating(b.position(), b.size())
                            });
                            let place = native::place(id, &screen);
                            self.screens.insert(
                                id,
                                Overlay {
                                    handle: handle(&screen.pixels),
                                    screen,
                                },
                            );
                            tasks.push(open.discard().chain(place));
                        }
                        return Ok(Task::batch(tasks));
                    }
                }
            }
            A::Chosen(id, r) => {
                let Some(overlay) = self.screens.get(&id) else {
                    return Ok(none);
                };
                let region = overlay.screen.crop(r);
                let img = region.selection(&overlay.screen.pixels)?;
                if self.picking {
                    let [r, g, b, _] = img.get_pixel(0, 0).0;
                    return Ok(self
                        .close_screens()
                        .chain(Task::done(A::Sampled(Some(format!(
                            "#{r:02X}{g:02X}{b:02X}"
                        ))))));
                }
                // Keep the active screen frozen in place and dismiss only its peers.
                let backdrop = self
                    .screens
                    .remove(&id)
                    .expect("the chosen overlay is still open");
                return Ok(self.close_screens().chain(self.show_editor(
                    img,
                    None,
                    Some((id, region, backdrop)),
                    cfg.beautify,
                )));
            }
            A::Sampled(Some(value)) => {
                clipboard(|c| c.set_text(value.clone()))?;
                self.library.add(Kind::Color, value, None, cfg.limit)?;
            }
            A::Sampled(None) => {}
            #[cfg(not(target_os = "macos"))]
            A::ResizeSurface(id, size) => {
                if let Some(radius) = self.pin_radii.get(&id) {
                    return Ok(floating_ui::shape(
                        id,
                        None,
                        radius * size.width.min(size.height),
                    ));
                }
                if self
                    .session
                    .as_ref()
                    .is_some_and(|s| s.id == id && s.region.is_none())
                {
                    return Ok(floating_ui::shape(id, None, 14.));
                }
            }
            A::Pan(id, offset) => {
                if let Some(s) = &mut self.session
                    && s.id == id
                {
                    s.offset = offset;
                }
            }
            A::Change(edit) => {
                if let Some(s) = &mut self.session
                    && !s.busy
                {
                    self.notice = None;
                    let down = matches!(edit, Edit::Down(..));
                    let repaint = !matches!(
                        edit,
                        Edit::Toggle(_) | Edit::Zoom(_) | Edit::Resize(_, false) | Edit::Text(_)
                    );
                    s.edit(edit)?;
                    let focus = down && s.typing;
                    let wallpaper = if s.panel == Some(Panel::Style) {
                        s.load_wallpaper()
                    } else {
                        Task::none()
                    };
                    return Ok(Task::batch([
                        wallpaper,
                        if focus {
                            iced::widget::operation::focus("capture-text")
                        } else {
                            Task::none()
                        },
                        if repaint { s.repaint() } else { Task::none() },
                    ]));
                }
            }
            A::Wallpaper(id, wall) => {
                if let Some(s) = &mut self.session
                    && s.id == id
                {
                    let WallpaperState::Loading(waiting) = s.wallpaper_state else {
                        return Ok(none);
                    };
                    s.wallpaper_state = WallpaperState::Finished;
                    s.editor.wallpaper = wall;
                    if s.editor.design.style.background == Background::Wallpaper {
                        let preview = s.repaint();
                        if let Some(output) = waiting {
                            s.busy = false;
                            return Ok(Task::batch([
                                preview,
                                self.try_action(A::Output(output), cfg)?,
                            ]));
                        }
                        return Ok(preview);
                    }
                }
            }
            A::Preview(id, crop, frame) => {
                if let Some(s) = &mut self.session
                    && s.id == id
                {
                    s.painting = false;
                    if crop == s.editor.design.selection {
                        s.render = frame?;
                    }
                    if s.dirty {
                        return Ok(s.repaint());
                    }
                }
            }
            A::Output(output) => {
                let Some(s) = &mut self.session else {
                    return Ok(none);
                };
                if s.busy {
                    return Ok(none);
                }
                s.busy = true;
                self.notice = None;
                let id = s.id;
                if s.editor.design.style.background == Background::Wallpaper
                    && let WallpaperState::Loading(waiting) = &mut s.wallpaper_state
                {
                    // A fast Enter or pin must use the same restored wallpaper as the preview.
                    *waiting = Some(output);
                    return Ok(none);
                }
                let job = Export {
                    output,
                    base: s.base.clone(),
                    source: s.path.clone(),
                    design: s.editor.design.clone(),
                    wall: s.editor.wallpaper.clone(),
                    endpoint: cfg.endpoint.clone(),
                };
                let export = Task::perform(job.run(), move |r| A::Rendered(id, output, r));
                // The native save dialog must not open behind a topmost overlay.
                if s.region.is_some() && output == Output::Save {
                    return Ok(window::set_mode(id, window::Mode::Hidden).chain(export));
                }
                return Ok(export);
            }
            A::Rendered(id, out, result) => {
                let Some(s) = &mut self.session else {
                    return Ok(none);
                };
                if s.id != id {
                    return Ok(none);
                }
                s.busy = false;
                if s.region.is_some() && out == Output::Save && !matches!(result, Ok(Some(_))) {
                    self.notice = result.err();
                    return Ok(
                        window::set_mode(id, window::Mode::Windowed).chain(window::gain_focus(id))
                    );
                }
                let Some(rendered) = result? else {
                    return Ok(none);
                };
                let Rendered {
                    img,
                    png,
                    thumbnail,
                    link,
                } = rendered.as_ref();
                if out == Output::Copy {
                    native::copy_image(img, png)?
                }
                if let Some(url) = link {
                    clipboard(|c| c.set_text(url.clone()))?;
                }
                let title = format!(
                    "{}  ·  {} × {}",
                    chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
                    img.width(),
                    img.height()
                );
                if let Err(error) =
                    self.library
                        .add(Kind::Image, title, Some((png, thumbnail)), cfg.limit)
                {
                    if s.region.is_some() && out == Output::Save {
                        self.notice = Some(error);
                        return Ok(window::set_mode(id, window::Mode::Windowed)
                            .chain(window::gain_focus(id)));
                    }
                    return Err(error);
                }
                if out == Output::Pin {
                    // The selection already has desktop coordinates. For files and
                    // stitched images, ask the current editor where the image sits.
                    s.busy = true;
                    if let Some(region) = s.region {
                        let r = region.desktop_rect();
                        return self.try_action(A::PinAt(id, rendered, Some(r)), cfg);
                    }
                    return Ok(window::position(id).then(move |pos| {
                        let rendered = rendered.clone();
                        window::size(id).map(move |size| {
                            let pixels = Size::new(
                                rendered.img.width() as f32,
                                rendered.img.height() as f32,
                            );
                            let area = ui::viewport(size, None, pixels, 1.).0;
                            A::PinAt(
                                id,
                                rendered.clone(),
                                pos.map(|p| area + (p - Point::ORIGIN)),
                            )
                        })
                    }));
                }
                return Ok(self.close(id));
            }
            A::PinAt(id, rendered, anchor) => {
                if self.session.as_ref().is_none_or(|s| s.id != id) {
                    return Ok(none);
                }
                let img = &rendered.img;
                let (w, h) = (img.width() as f32, img.height() as f32);
                let area = anchor.unwrap_or_else(|| Rectangle::with_size(Size::new(640., 560.)));
                let scale = (area.width / w).min(area.height / h);
                let size = Size::new((w * scale).round().max(1.), (h * scale).round().max(1.));
                let origin = Point::new(
                    (area.center_x() - size.width / 2.).round(),
                    (area.center_y() - size.height / 2.).round(),
                );
                let (pin, open) = window::open(window::Settings {
                    resizable: true,
                    transparent: cfg!(target_os = "macos"),
                    visible: !cfg!(target_os = "macos"),
                    position: if anchor.is_some() {
                        window::Position::Specific(origin)
                    } else {
                        window::Position::Centered
                    },
                    ..floating(origin, size)
                });
                self.pins.insert(pin, handle(img));
                #[cfg(not(target_os = "macos"))]
                let open = {
                    let editor = &self.session.as_ref().expect("active pin source").editor;
                    let style = editor.design.style.available(editor.wallpaper.is_some());
                    let radius = if style.background == Background::None {
                        style.radius()
                    } else {
                        style.outer_radius
                    };
                    if radius > 0 {
                        self.pin_radii.insert(pin, radius as f32 / w.min(h));
                    }
                    let position = anchor.map(|_| Rectangle::new(origin, size));
                    open.discard::<Action>().chain(floating_ui::shape(
                        pin,
                        position,
                        radius as f32 * scale,
                    ))
                };
                #[cfg(target_os = "macos")]
                let open = open.then(move |id| {
                    native::show_pin(
                        id,
                        rendered.clone(),
                        anchor.map(|_| Rectangle::new(origin, size)),
                    )
                });
                return Ok(self.close(id).chain(open.discard()));
            }
            A::Scroll => {
                let Some(s) = &self.session else {
                    return Ok(none);
                };
                let Some(region) = s.region else {
                    return Ok(none);
                };
                if !s.editor.design.marks.is_empty() || s.busy {
                    return Ok(none);
                }
                let layout = floating_ui::Layout::new(region)
                    .ok_or("Leave room around the selection. / 请在选区旁留出预览空间。")?;
                let (id, controls) = floating_ui::open(layout.controls, false);
                let (preview, thumb) =
                    floating_ui::open(layout.thumbnail(region.w, region.h), false);
                let mut tasks = vec![thumb];
                let mut edges = Vec::new();
                for rect in layout.edges {
                    let (edge, show) = floating_ui::open(rect, true);
                    edges.push(edge);
                    tasks.push(show);
                }
                self.scroll = Some(Scrolling {
                    id,
                    preview,
                    layout,
                    edges,
                    region,
                    stitcher: Arc::new(Mutex::new(scroll::Stitcher::new(s.base.as_ref().clone()))),
                    thumbnail: handle(&s.preview),
                    height: s.base.height(),
                    status: scroll::Outcome::Still,
                    busy: false,
                    finish: false,
                });
                let editor = s.id;
                return Ok(self
                    .close(editor)
                    .chain(Task::batch(tasks))
                    .chain(controls)
                    .chain(window::gain_focus(id)));
            }
            A::Tick => {
                let Some(s) = &mut self.scroll else {
                    return Ok(none);
                };
                if s.busy || s.status == scroll::Outcome::Limit {
                    return Ok(none);
                }
                s.busy = true;
                let (id, region, worker) = (s.id, s.region, s.stitcher.clone());
                return Ok(Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            let next = region.sample()?;
                            let mut st = worker.lock().map_err(err)?;
                            let outcome = st.add(next);
                            let thumb = (outcome == scroll::Outcome::Appended).then(|| {
                                let img = &st.canvas;
                                let scale = (240. / img.width() as f32)
                                    .min(800. / img.height() as f32)
                                    .min(1.);
                                let thumb = image::imageops::thumbnail(
                                    img,
                                    (img.width() as f32 * scale).max(1.) as u32,
                                    (img.height() as f32 * scale).max(1.) as u32,
                                );
                                Handle::from_rgba(thumb.width(), thumb.height(), thumb.into_raw())
                            });
                            Ok((outcome, thumb, st.canvas.height()))
                        })
                        .await
                        .map_err(err)?
                    },
                    move |v| A::Frame(id, v),
                ));
            }
            A::Frame(id, result) => {
                let Some(s) = &mut self.scroll else {
                    return Ok(none);
                };
                if s.id != id {
                    return Ok(none);
                }
                s.busy = false;
                if s.finish {
                    return self.try_action(A::Finish, cfg);
                }
                let (status, thumb, h) = result?;
                self.notice = None;
                s.status = status;
                s.height = h;
                if let Some(img) = thumb {
                    s.thumbnail = img;
                    return Ok(floating_ui::fit(
                        s.preview,
                        s.layout.thumbnail(s.region.w, h),
                    ));
                }
            }
            A::Finish => {
                let Some(s) = &mut self.scroll else {
                    return Ok(none);
                };
                if s.busy {
                    s.finish = true;
                    return Ok(none);
                }
                let img = std::mem::take(&mut s.stitcher.lock().map_err(err)?.canvas);
                let id = s.id;
                return Ok(self.close(id).chain(self.show_editor(
                    Arc::new(img),
                    None,
                    None,
                    cfg.beautify,
                )));
            }
            A::Library => {
                self.notice = None;
                return Ok(self.show_history());
            }
            A::Filter(k) => self.library.filter = k,
            A::Stars => self.library.stars = !self.library.stars,
            A::Query(q) => self.library.query = q,
            A::Star(id) | A::Delete(id) => {
                let mut entries = self.library.items.clone();
                if matches!(a, A::Star(_)) {
                    if let Some(item) = entries.iter_mut().find(|i| i.id == id) {
                        item.star = !item.star
                    }
                } else {
                    entries.retain(|i| i.id != id)
                }
                self.library.commit(entries, cfg.limit)?;
            }
            A::Recopy(id) => {
                if let Some(item) = self.library.items.iter().find(|i| i.id == id) {
                    match item.kind {
                        Kind::Image => {
                            let png = std::fs::read(self.library.path(id)).map_err(err)?;
                            native::copy_image(
                                &image::load_from_memory(&png).map_err(err)?.into_rgba8(),
                                &png,
                            )?;
                        }
                        Kind::Recording => history::copy_file(std::path::Path::new(&item.value))?,
                        _ => clipboard(|c| c.set_text(item.value.clone()))?,
                    }
                    self.notice = Some("Copied · 已复制".into());
                }
            }
            A::ImportVideo => {
                return Ok(Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .add_filter("Video", &["mov", "mp4", "mkv", "webm", "avi"])
                            .pick_file()
                            .await
                            .map(|f| f.path().to_owned())
                    },
                    A::Video,
                ));
            }
            A::Video(Some(p)) => {
                self.library
                    .add(Kind::Recording, p.to_string_lossy().into(), None, cfg.limit)?
            }
            A::ImportText => return Ok(iced::clipboard::read().map(A::Text)),
            A::Text(Some(v)) if !v.is_empty() => {
                self.library.add(Kind::Text, v, None, cfg.limit)?
            }
            A::Text(_) | A::Video(None) => {}
        }
        Ok(none)
    }
}

fn floating(p: Point, size: Size) -> window::Settings {
    window::Settings {
        size,
        position: window::Position::Specific(p),
        resizable: false,
        decorations: false,
        level: window::Level::AlwaysOnTop,
        exit_on_close_request: false,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screenshot_handle_shares_pixels_and_outlives_the_screen() {
        let img = Arc::new(RgbaImage::from_pixel(2, 2, image::Rgba([3, 4, 5, 255])));
        let Handle::Rgba { pixels, .. } = handle(&img) else {
            panic!()
        };
        assert_eq!(pixels.as_ptr(), img.as_raw().as_ptr());
        drop(img);
        assert_eq!(&pixels[..4], &[3, 4, 5, 255]);
    }

    #[test]
    fn cancelling_a_multi_monitor_selection_discards_every_overlay() {
        let mut studio = Studio::default();
        let config = Config {
            enabled: true,
            ..Default::default()
        };
        let screens = (0..2)
            .map(|monitor| Screen {
                monitor,
                bounds: Rectangle {
                    x: monitor as f32 * 50.,
                    y: 0.,
                    width: 50.,
                    height: 40.,
                },
                windows: vec![],
                pixels: Arc::new(RgbaImage::new(100, 80)),
            })
            .collect();
        let _ = studio.update(Action::Loaded(Ok(Some(Source::Screens(screens)))), &config);
        assert_eq!(studio.screens.len(), 2);
        let id = *studio.screens.keys().next().unwrap();
        let _ = studio.close(id);
        assert!(!studio.active());
        assert!(studio.library.items.is_empty());
        let _ = studio.update(
            Action::Chosen(id, Rectangle::with_size(Size::new(10., 10.))),
            &config,
        );
        assert!(studio.session.is_none());
    }

    #[test]
    fn choosing_a_retina_region_reuses_only_its_own_overlay() {
        let mut studio = Studio::default();
        let config = Config {
            enabled: true,
            ..Default::default()
        };
        let screen = Screen {
            monitor: 0,
            bounds: Rectangle::with_size(Size::new(200., 120.)),
            windows: vec![],
            pixels: Arc::new(RgbaImage::new(400, 240)),
        };
        let _ = studio.update(
            Action::Loaded(Ok(Some(Source::Screens(vec![screen.clone(), screen])))),
            &config,
        );
        let id = *studio.screens.keys().next().unwrap();
        let selection = Rectangle {
            x: 25.,
            y: 30.,
            width: 100.,
            height: 50.,
        };
        let _ = studio.update(Action::Chosen(id, selection), &config);
        assert!(studio.screens.is_empty());
        let session = studio.session.as_ref().unwrap();
        assert_eq!(session.id, id);
        assert!(session.backdrop.is_some());
        assert_eq!(session.base.dimensions(), (200, 100));
        assert_eq!(session.region.unwrap().rect, selection);
        assert!(session.panel.is_none());
        let _ = studio.close(id);
        assert!(!studio.active());
        assert!(studio.library.items.is_empty());
    }

    #[test]
    fn disabled_capture_does_not_open_windows_or_history() {
        let mut studio = Studio::default();
        for a in [Action::Start, Action::Open, Action::Color, Action::Library] {
            let _ = studio.update(a, &Config::default());
            assert!(!studio.active());
        }
    }
}
