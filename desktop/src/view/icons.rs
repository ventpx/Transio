//! Service artwork and small actions. Native symbols are cached by appearance.
use super::*;

macro_rules! asset {
    ($name:ident, $path:literal) => {
        static $name: LazyLock<image::Handle> = LazyLock::new(|| {
            image::Handle::from_bytes(
                include_bytes!(concat!("../../assets/controls/", $path)).as_slice(),
            )
        });
    };
}
asset!(GOOGLE, "google.png");
asset!(YOUDAO, "youdao.png");
asset!(OLLAMA, "ollama.png");
asset!(OPENAI, "openai.png");
asset!(DEEPL, "deepl.png");
asset!(MDICT, "mdict.png");

asset!(ICON_ANTIGRAVITYCLI, "icon-antigravitycli.png");
asset!(ICON_APPLE, "icon-apple.png");
asset!(ICON_APPLEDICTIONARY, "icon-appledictionary.png");
asset!(ICON_BAIDU, "icon-baidu.png");
asset!(ICON_CAIYUN, "icon-caiyun.png");
asset!(ICON_CLAUDE, "icon-claude.png");
asset!(ICON_CLAUDECODE, "icon-claudecode.png");
asset!(ICON_CODEXCLI, "icon-codexcli.png");
asset!(ICON_CUSTOMOPENAI, "icon-customopenai.png");
asset!(ICON_DEEPSEEK, "icon-deepseek.png");
asset!(ICON_DOUBAO, "icon-doubao.png");
asset!(ICON_GEMINI, "icon-gemini.png");
asset!(ICON_GITHUBCOPILOT, "icon-githubcopilot.png");
asset!(ICON_GROQ, "icon-groq.png");
// The software renderer ignores image corner radii. Clip the square site
// icon once at its original resolution, before the renderer downsamples it.
static ICON_MIMO: LazyLock<image::Handle> = LazyLock::new(|| {
    let mut pixels =
        ::image::load_from_memory(include_bytes!("../../assets/controls/icon-mimo.png"))
            .expect("bundled MiMo PNG")
            .into_rgba8();
    let (w, h) = pixels.dimensions();
    let radius = w.min(h) as f32 * 4.0 / 18.0;
    for (x, y, pixel) in pixels.enumerate_pixels_mut() {
        let dx = (radius - x.min(w - 1 - x) as f32 - 0.5).max(0.0);
        let dy = (radius - y.min(h - 1 - y) as f32 - 0.5).max(0.0);
        if dx * dx + dy * dy > radius * radius {
            pixel[3] = 0;
        }
    }
    image::Handle::from_rgba(w, h, pixels.into_raw())
});
asset!(ICON_MINIMAX, "icon-minimax.png");
asset!(ICON_NIUTRANS, "icon-niutrans.png");
asset!(ICON_QIANFAN, "icon-qianfan.png");
asset!(ICON_QWEN, "icon-qwen.png");
asset!(ICON_QWEN_DARK, "icon-qwen-dark.png");
asset!(ICON_TOKENHUB, "icon-tokenhub.png");
asset!(ICON_VOLCANO, "icon-volcano.png");
asset!(ICON_ZHIPU, "icon-zhipu.png");

fn profile_icon(name: &str, dark: bool) -> &'static LazyLock<image::Handle> {
    match name {
        "AntigravityCLI" => &ICON_ANTIGRAVITYCLI,
        "Apple" => &ICON_APPLE,
        "AppleDictionary" => &ICON_APPLEDICTIONARY,
        "Baidu" => &ICON_BAIDU,
        "Caiyun" => &ICON_CAIYUN,
        "Claude" => &ICON_CLAUDE,
        "ClaudeCode" => &ICON_CLAUDECODE,
        "CodexCLI" => &ICON_CODEXCLI,
        "CustomOpenAI" | "CustomModel" => &ICON_CUSTOMOPENAI,
        "DeepSeek" => &ICON_DEEPSEEK,
        "Doubao" => &ICON_DOUBAO,
        "Gemini" => &ICON_GEMINI,
        "GitHubCopilot" => &ICON_GITHUBCOPILOT,
        "Groq" => &ICON_GROQ,
        "MiMo" => &ICON_MIMO,
        "MiniMax" => &ICON_MINIMAX,
        "NiuTrans" => &ICON_NIUTRANS,
        "Qianfan" => &ICON_QIANFAN,
        "Qwen" if dark => &ICON_QWEN_DARK,
        "Qwen" => &ICON_QWEN,
        "TokenHub" => &ICON_TOKENHUB,
        "Volcano" => &ICON_VOLCANO,
        "Zhipu" => &ICON_ZHIPU,
        _ => &OPENAI,
    }
}

asset!(AUDIO, "audio.png");
asset!(AUDIO_DARK, "audio-dark.png");
asset!(COPY, "copy.png");
asset!(COPY_DARK, "copy-dark.png");

asset!(SWAP, "swap.png");
asset!(SWAP_DARK, "swap-dark.png");
asset!(PIN, "pin.png");
asset!(PINNED, "pinned.png");

pub(super) fn icon(app: &App, service: &Service) -> Ui<'static> {
    let handle = match service {
        Service::Google => &GOOGLE,
        Service::Ollama => &OLLAMA,
        Service::OpenAi => &OPENAI,
        Service::DeepL => &DEEPL,
        Service::Youdao => &YOUDAO,
        Service::Dictionary(_) => &MDICT,
        Service::Named(i) => profile_icon(PROFILES[*i].id, app.is_dark()),
        #[cfg(target_os = "macos")]
        Service::AppleDictionary => profile_icon("AppleDictionary", app.is_dark()),
        #[cfg(target_os = "macos")]
        Service::AppleTranslation => profile_icon("Apple", app.is_dark()),
    };
    glyph((**handle).clone())
}

fn glyph(handle: image::Handle) -> Ui<'static> {
    image(handle).width(18).height(18).into()
}

pub(super) const CHEVRON_SIZE: f32 = 10.;

/// Keep the indicator centered independently of the label font and baseline.
pub(super) fn chevron(_app: &App, down: bool) -> Ui<'static> {
    use iced::advanced::text::Renderer as _;
    #[cfg(target_os = "macos")]
    if let Some(handle) = symbol_image(
        if down {
            "chevron.down"
        } else {
            "chevron.right"
        },
        _app.is_dark(),
    ) {
        return image(handle)
            .width(CHEVRON_SIZE)
            .height(CHEVRON_SIZE)
            .into();
    }
    let icon = if down {
        iced::Renderer::SCROLL_DOWN_ICON
    } else {
        iced::Renderer::SCROLL_RIGHT_ICON
    };
    text(icon)
        .font(iced::Renderer::ICON_FONT)
        .size(CHEVRON_SIZE)
        .line_height(1.0)
        .width(CHEVRON_SIZE)
        .height(CHEVRON_SIZE)
        .center()
        .style(theme::caption)
        .into()
}

fn icon_button<'a>(
    app: &App,
    name: &'static str,
    fallback: &image::Handle,
    label: &'a str,
    message: Option<Message>,
) -> Ui<'a> {
    #[cfg(target_os = "macos")]
    let handle = symbol_image(name, app.is_dark()).unwrap_or_else(|| fallback.clone());
    #[cfg(not(target_os = "macos"))]
    let handle = {
        let _ = (app, name);
        fallback.clone()
    };
    tool_button(glyph(handle), label, message)
}

pub(super) fn pin_button(app: &App, pinned: bool, message: Message) -> Ui<'static> {
    icon_button(
        app,
        if pinned { "pin.fill" } else { "pin" },
        if pinned { &PINNED } else { &PIN },
        if pinned {
            app.label("Unpin window", "取消置顶")
        } else {
            app.label("Pin window", "窗口置顶")
        },
        Some(message),
    )
}

pub(super) fn speak_button(app: &App, value: String, language: String) -> Ui<'static> {
    icon_button(
        app,
        "speaker.wave.2",
        if app.is_dark() { &AUDIO_DARK } else { &AUDIO },
        app.label("Speak", "朗读"),
        Some(Message::Speak(value, language)),
    )
}

pub(super) fn swap_button(app: &App, enabled: bool) -> Ui<'static> {
    icon_button(
        app,
        "arrow.left.arrow.right",
        if app.is_dark() { &SWAP_DARK } else { &SWAP },
        app.label("Swap languages", "交换语言"),
        enabled.then_some(Message::Swap),
    )
}

// Draw the same outline on every platform. Coordinates are in the 18-point
// toolbar grid. Supersampling keeps the thin strokes smooth at fractional DPI.
fn trash(ink: u8) -> image::Handle {
    const SCALE: u32 = 8;
    const SIDE: u32 = 18 * SCALE;
    let pixels = ::image::RgbaImage::from_fn(SIDE, SIDE, |x, y| {
        let x = ((x as f32 + 0.5) / SCALE as f32 - 9.).abs();
        let y = (y as f32 + 0.5) / SCALE as f32;
        let stroke = 0.65;
        let lid = (x - 6.5).max(0.).hypot(y - 4.5) <= stroke;
        let handle = y <= 4.5 && ((x - 1.5).max(0.).hypot((3. - y).max(0.)) - 1.25).abs() <= stroke;
        let bin = y >= 4.5 && ((x - 3.).max(0.).hypot((y - 14.).max(0.)) - 2.).abs() <= stroke;
        let slots = (x - 1.75).hypot(y - y.clamp(7.25, 13.25)) <= stroke;
        let alpha = if lid || handle || bin || slots {
            255
        } else {
            0
        };
        ::image::Rgba([ink, ink, ink, alpha])
    });
    image::Handle::from_rgba(SIDE, SIDE, pixels.into_raw())
}

pub(super) fn clear_button(app: &App) -> Ui<'static> {
    static LIGHT: LazyLock<image::Handle> = LazyLock::new(|| trash(78));
    static DARK: LazyLock<image::Handle> = LazyLock::new(|| trash(222));
    let icon = if app.is_dark() { &DARK } else { &LIGHT };
    let label = if cfg!(target_os = "macos") {
        app.label("Clear text and results  ⇧⌘K", "清空原文和结果  ⇧⌘K")
    } else {
        app.label(
            "Clear text and results  Ctrl+Shift+K",
            "清空原文和结果  Ctrl+Shift+K",
        )
    };
    tool_button(glyph((**icon).clone()), label, Some(Message::Clear))
}

// Draw the same neutral globe at 4× for every browser action, regardless of platform.
fn globe(ink: u8) -> image::Handle {
    let pixels = ::image::RgbaImage::from_fn(72, 72, |x, y| {
        let x = (x as f32 - 35.5).abs();
        let y = (y as f32 - 35.5).abs();
        let radius = x.hypot(y);
        let outline = (radius - 31.).abs() <= 2.5;
        let longitude = ((2. * x).hypot(y) - 31.).abs() <= 4.;
        let latitude = (y - 10.).abs() <= 2.25;
        let stroke = outline || (radius < 31. && (longitude || latitude));
        ::image::Rgba([ink, ink, ink, if stroke { 255 } else { 0 }])
    });
    image::Handle::from_rgba(72, 72, pixels.into_raw())
}

pub(super) fn browser_icon(app: &App) -> Ui<'static> {
    static LIGHT: LazyLock<image::Handle> = LazyLock::new(|| globe(78));
    static DARK: LazyLock<image::Handle> = LazyLock::new(|| globe(222));
    let icon = if app.is_dark() { &DARK } else { &LIGHT };
    glyph((**icon).clone())
}

pub(super) fn search_button(app: &App) -> Ui<'static> {
    tool_button(
        browser_icon(app),
        if cfg!(target_os = "macos") {
            app.label("Search in browser  ⌘↩", "在浏览器中搜索  ⌘↩")
        } else {
            app.label(
                "Search in browser  Ctrl+Enter",
                "在浏览器中搜索  Ctrl+Enter",
            )
        },
        Some(Message::BrowserSearch),
    )
}

fn tool_button<'a>(content: Ui<'a>, label: &'a str, message: Option<Message>) -> Ui<'a> {
    tooltip(
        button(container(content).center(30))
            .on_press_maybe(message)
            .padding(0)
            .style(theme::quiet),
        container(text(label).size(12)).padding([5, 8]).style(panel),
        tooltip::Position::Bottom,
    )
    .gap(3)
    .delay(std::time::Duration::from_millis(400))
    .snap_within_viewport(true)
    .into()
}

pub(super) fn symbol<'a>(
    app: &App,
    name: &'static str,
    fallback: &'static str,
    label: &'a str,
    message: Option<Message>,
) -> Ui<'a> {
    #[cfg(target_os = "macos")]
    if let Some(icon) = symbol_image(name, app.is_dark()) {
        return tool_button(glyph(icon), label, message);
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (app, name);
    tool_button(text(fallback).size(17).into(), label, message)
}

pub(super) fn copy_button<'a>(app: &App, pane: &Pane, result: Option<usize>) -> Ui<'a> {
    let message = Some(result.map_or(Message::CopyInput, Message::CopyResult));
    if pane.copied.is_some_and(|(_, item)| item == result) {
        return tool_button(
            text("✓")
                .size(17)
                .font(STRONG)
                .style(|t| text::Style {
                    color: Some(theme::link(t)),
                })
                .into(),
            app.label("Copied", "已复制"),
            message,
        );
    }
    icon_button(
        app,
        "doc.on.doc",
        if app.is_dark() { &COPY_DARK } else { &COPY },
        app.label("Copy", "复制"),
        message,
    )
}
#[cfg(target_os = "macos")]
pub(super) fn symbol_image(name: &'static str, dark: bool) -> Option<image::Handle> {
    use std::{cell::RefCell, collections::HashMap};
    type Icons = HashMap<(&'static str, bool), Option<image::Handle>>;
    thread_local! { static ICONS: RefCell<Icons> = RefCell::new(HashMap::new()); }
    ICONS.with_borrow_mut(|icons| {
        icons
            .entry((name, dark))
            .or_insert_with(|| system_symbol(name, dark))
            .clone()
    })
}

#[cfg(target_os = "macos")]
fn system_symbol(name: &str, dark: bool) -> Option<image::Handle> {
    use objc2::{class, msg_send, runtime::AnyObject};
    use objc2_foundation::NSString;
    let symbol = NSString::from_str(name);
    // SAFETY: Called on the AppKit thread while the view is built. Copy the
    // autoreleased NSData contents into Rust-owned pixels before returning.
    unsafe {
        let native: *mut AnyObject = msg_send![class!(NSImage),imageWithSystemSymbolName:&*symbol,accessibilityDescription:std::ptr::null::<AnyObject>()];
        if native.is_null() {
            return None;
        }
        // The small disclosure marks need a little more stroke at 1x.
        let weight = if name.starts_with("chevron.") {
            0.23_f64
        } else {
            0.0
        };
        let config: *mut AnyObject = msg_send![class!(NSImageSymbolConfiguration), configurationWithPointSize:44.0_f64, weight:weight];
        let scaled: *mut AnyObject = msg_send![native, imageWithSymbolConfiguration:config];
        let data: *mut AnyObject = msg_send![scaled, TIFFRepresentation];
        if data.is_null() {
            return None;
        }
        let length: usize = msg_send![data, length];
        let bytes: *const std::ffi::c_void = msg_send![data, bytes];
        if bytes.is_null() || length == 0 {
            return None;
        }
        let mut bitmap =
            ::image::load_from_memory(std::slice::from_raw_parts(bytes.cast::<u8>(), length))
                .ok()?
                .to_rgba8();
        for pixel in bitmap.pixels_mut() {
            pixel.0[..3].fill(if dark { 222 } else { 78 })
        }
        Some(image::Handle::from_rgba(
            bitmap.width(),
            bitmap.height(),
            bitmap.into_raw(),
        ))
    }
}
