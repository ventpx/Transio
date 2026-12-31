//! Service artwork and small actions. All platforms use the same control artwork.
use super::*;
use std::sync::OnceLock;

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

// Row order in assets/controls/symbols.svg. Each cell is 24 units at 4x.
#[derive(Clone, Copy)]
pub(crate) enum Symbol {
    Pin,
    Pinned,
    Speak,
    Swap,
    Copy,
    Copied,
    Browser,
    Actions,
    Trash,
    Star,
    Favorite,
    Excluded,
    Down,
    Right,
    Up,
    MoveUp,
    MoveDown,
    General,
    Services,
    Shortcuts,
    Advanced,
    Privacy,
    About,
    Studio,
    Select,
    Rectangle,
    Oval,
    Line,
    Dashed,
    Arrow,
    Pencil,
    Highlight,
    Mosaic,
    Number,
    Text,
    Properties,
    Style,
    Undo,
    Redo,
    Scroll,
    Cancel,
    Save,
    Upload,
    CopyImage,
    ScanText,
    Translate,
    Eyedropper,
    History,
}

pub(crate) fn symbol_image(symbol: Symbol, dark: bool) -> image::Handle {
    symbol_tint(symbol, dark, false)
}

pub(crate) fn symbol_on_accent(symbol: Symbol) -> image::Handle {
    cached_symbol(symbol, Tint::White)
}

enum Tint {
    Light,
    Dark,
    AccentLight,
    AccentDark,
    White,
}

fn symbol_tint(symbol: Symbol, dark: bool, selected: bool) -> image::Handle {
    let active = selected || matches!(symbol, Symbol::Copied);
    let tint = match (active, dark) {
        (true, false) => Tint::AccentLight,
        (true, true) => Tint::AccentDark,
        (false, false) => Tint::Light,
        (false, true) => Tint::Dark,
    };
    cached_symbol(symbol, tint)
}

fn cached_symbol(symbol: Symbol, tint: Tint) -> image::Handle {
    const COUNT: usize = Symbol::History as usize + 1;
    const VARIANTS: usize = Tint::White as usize + 1;
    static ICONS: [OnceLock<image::Handle>; COUNT * VARIANTS] =
        [const { OnceLock::new() }; COUNT * VARIANTS];
    // Retain just the alpha mask and materialize tints as controls appear.
    static MASK: LazyLock<Vec<u8>> = LazyLock::new(|| {
        ::image::load_from_memory(include_bytes!("../../assets/controls/symbols.png"))
            .expect("bundled control icons")
            .into_rgba8()
            .pixels()
            .map(|p| p[3])
            .collect()
    });
    let index = symbol as usize;
    let [r, g, b] = match tint {
        Tint::Light => [78; 3],
        Tint::Dark => [222; 3],
        Tint::AccentLight => [7, 95, 199],
        Tint::AccentDark => [130, 190, 255],
        Tint::White => [255; 3],
    };
    ICONS[index * VARIANTS + tint as usize]
        .get_or_init(|| {
            let mut rgba = Vec::with_capacity(96 * 96 * 4);
            for row in 0..96 {
                let start = (index / 6 * 96 + row) * 576 + index % 6 * 96;
                for &a in &MASK[start..start + 96] {
                    rgba.extend_from_slice(&[r, g, b, a]);
                }
            }
            image::Handle::from_rgba(96, 96, rgba)
        })
        .clone()
}

pub(super) fn chevron(app: &App, down: bool) -> Ui<'static> {
    let icon = if down { Symbol::Down } else { Symbol::Right };
    image(symbol_image(icon, app.is_dark()))
        .width(CHEVRON_SIZE)
        .height(CHEVRON_SIZE)
        .into()
}

pub(super) fn move_button(app: &App, up: bool, message: Option<Message>) -> Ui<'static> {
    let icon = if up { Symbol::MoveUp } else { Symbol::MoveDown };
    button(
        image(symbol_image(icon, app.is_dark()))
            .width(12)
            .height(15)
            .opacity(if message.is_some() { 1. } else { 0.4_f32 }),
    )
    .on_press_maybe(message)
    .style(theme::quiet)
    .padding([6, 7])
    .into()
}

pub(super) fn toolbar_icon(section: Section, dark: bool, selected: bool) -> Ui<'static> {
    let icon = match section {
        Section::Studio => Symbol::Studio,
        Section::General => Symbol::General,
        Section::Services => Symbol::Services,
        Section::Records => Symbol::Star,
        Section::Disabled => Symbol::Excluded,
        Section::Shortcut => Symbol::Shortcuts,
        Section::Advanced | Section::Anki => Symbol::Advanced,
        Section::Privacy => Symbol::Privacy,
        Section::About => Symbol::About,
    };
    image(symbol_tint(icon, dark, selected))
        .height(21)
        .width(26)
        .into()
}

pub(super) fn pin_button(app: &App, pinned: bool, message: Message) -> Ui<'static> {
    symbol(
        app,
        if pinned { Symbol::Pinned } else { Symbol::Pin },
        if pinned {
            app.label("Unpin window", "取消置顶")
        } else {
            app.label("Pin window", "窗口置顶")
        },
        Some(message),
    )
}

pub(super) fn speak_button(app: &App, message: Message) -> Ui<'static> {
    symbol(
        app,
        Symbol::Speak,
        app.label("Speak", "朗读"),
        Some(message),
    )
}

pub(super) fn swap_button(app: &App, enabled: bool) -> Ui<'static> {
    symbol(
        app,
        Symbol::Swap,
        app.label("Swap languages", "交换语言"),
        enabled.then_some(Message::Swap),
    )
}

pub(super) fn clear_button(app: &App) -> Ui<'static> {
    let label = if cfg!(target_os = "macos") {
        app.label("Clear text and results  ⇧⌘K", "清空原文和结果  ⇧⌘K")
    } else {
        app.label(
            "Clear text and results  Ctrl+Shift+K",
            "清空原文和结果  Ctrl+Shift+K",
        )
    };
    symbol(app, Symbol::Trash, label, Some(Message::Clear))
}

pub(super) fn browser_icon(app: &App) -> Ui<'static> {
    glyph(symbol_image(Symbol::Browser, app.is_dark()))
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
    icon: Symbol,
    label: &'a str,
    message: Option<Message>,
) -> Ui<'a> {
    tool_button(glyph(symbol_image(icon, app.is_dark())), label, message)
}

pub(super) fn copy_button<'a>(app: &App, pane: &Pane, result: Option<usize>) -> Ui<'a> {
    let message = Some(result.map_or(Message::CopyInput, Message::CopyResult));
    if pane.copied.is_some_and(|(_, item)| item == result) {
        symbol(app, Symbol::Copied, app.label("Copied", "已复制"), message)
    } else {
        symbol(app, Symbol::Copy, app.label("Copy", "复制"), message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_icons_share_the_same_mask_in_both_appearances() {
        let sheet =
            ::image::load_from_memory(include_bytes!("../../assets/controls/symbols.png")).unwrap();
        assert_eq!((sheet.width(), sheet.height()), (576, 768));
        for index in 0..=Symbol::History as u32 {
            let cell = sheet
                .crop_imm(index % 6 * 96, index / 6 * 96, 96, 96)
                .into_rgba8();
            assert!(cell.pixels().any(|p| p[3] == 255), "empty icon {index}");
            assert!(
                cell.enumerate_pixels()
                    .all(|(x, y, p)| p[3] == 0 || (x > 0 && y > 0 && x < 95 && y < 95)),
                "clipped icon {index}"
            );
        }
        let mask = |dark| {
            let image::Handle::Rgba { pixels, .. } = symbol_image(Symbol::Actions, dark) else {
                unreachable!()
            };
            pixels
                .iter()
                .skip(3)
                .step_by(4)
                .copied()
                .collect::<Vec<_>>()
        };
        assert_eq!(mask(false), mask(true));
    }
}
