mod preview;
use super::{
    App, Card, Message, Mode, OptionKey as O, Outcome, Pane, Section, Service, WindowKind,
};
use crate::keychain::{Action as KeyAction, Secret, Slot};
use crate::theme::{self, Theme, original_color};
use iced::widget::{
    button, checkbox, column, container, image, pick_list, row, space, text, text_editor,
    text_input, tooltip,
};
use iced::{Alignment, Border, Color, Element, Fill, keyboard};
use std::sync::LazyLock;
use transio_services::PROFILES;

pub(super) const TITLE_HEIGHT: f32 = 29.;

type Ui<'a> = Element<'a, Message, Theme>;

fn scrollable<'a>(content: impl Into<Ui<'a>>) -> iced::widget::Scrollable<'a, Message, Theme> {
    use iced::widget::scrollable::{Direction, Scrollbar};
    iced::widget::scrollable(content).direction(Direction::Vertical(Scrollbar::hidden()))
}

macro_rules! asset {
    ($name:ident, $path:literal) => {
        static $name: LazyLock<image::Handle> = LazyLock::new(|| {
            image::Handle::from_bytes(
                include_bytes!(concat!("../assets/controls/", $path)).as_slice(),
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
asset!(ICON_MINIMAX, "icon-minimax.png");
asset!(ICON_NIUTRANS, "icon-niutrans.png");
asset!(ICON_QIANFAN, "icon-qianfan.png");
asset!(ICON_TOKENHUB, "icon-tokenhub.png");
asset!(ICON_VOLCANO, "icon-volcano.png");
asset!(ICON_ZHIPU, "icon-zhipu.png");

fn profile_icon(name: &str) -> &'static LazyLock<image::Handle> {
    match name {
        "AntigravityCLI" => &ICON_ANTIGRAVITYCLI,
        "Apple" => &ICON_APPLE,
        "AppleDictionary" => &ICON_APPLEDICTIONARY,
        "Baidu" => &ICON_BAIDU,
        "Caiyun" => &ICON_CAIYUN,
        "Claude" => &ICON_CLAUDE,
        "ClaudeCode" => &ICON_CLAUDECODE,
        "CodexCLI" => &ICON_CODEXCLI,
        "CustomOpenAI" => &ICON_CUSTOMOPENAI,
        "DeepSeek" => &ICON_DEEPSEEK,
        "Doubao" => &ICON_DOUBAO,
        "Gemini" => &ICON_GEMINI,
        "GitHubCopilot" => &ICON_GITHUBCOPILOT,
        "Groq" => &ICON_GROQ,
        "MiniMax" => &ICON_MINIMAX,
        "NiuTrans" => &ICON_NIUTRANS,
        "Qianfan" => &ICON_QIANFAN,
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
asset!(CLEAR, "clear.png");
asset!(SWAP, "swap.png");
asset!(SWAP_DARK, "swap-dark.png");
asset!(PIN, "pin.png");
asset!(PINNED, "pinned.png");
asset!(SETTINGS, "settings.png");
asset!(EUDIC, "eudic.png");
asset!(BROWSER, "browser.png");
asset!(LOOKUP, "lookup.png");

// The original NSColor+MyColors palette defines distinct tones for a card and its header.
fn surface(theme: &Theme, light: u32, dark: u32) -> container::Style {
    container::Style {
        background: Some(original_color(theme, light, dark).into()),
        border: Border {
            radius: theme::CARD.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}
fn panel(theme: &Theme) -> container::Style {
    surface(theme, 0xf4f4f4, 0x303132)
}
fn header(theme: &Theme) -> container::Style {
    container::Style {
        border: Border::default().rounded(10),
        ..surface(theme, 0xf1f1f1, 0x2c2d2e)
    }
}
fn language_menu(theme: &Theme, status: pick_list::Status) -> pick_list::Style {
    let mut style = pick_list::default(theme, status);
    style.border = Border::default().rounded(theme::CONTROL);
    style.background = match status {
        pick_list::Status::Active => Color::TRANSPARENT,
        _ => original_color(theme, 0x142f56, 0xffffff).scale_alpha(0.07),
    }
    .into();
    style
}

fn language_picker<'a>(
    choices: &'a [crate::Language],
    selected: Option<crate::Language>,
    change: impl Fn(crate::Language) -> Message + 'a,
) -> Ui<'a> {
    // Fit five whole rows above the language bar without overlapping macOS title buttons.
    const FONT_SIZE: f32 = 12.;
    const PAD: f32 = 3.;
    let line = text::LineHeight::default().to_absolute(iced::Pixels(FONT_SIZE));
    let control = pick_list(choices, selected, change)
        .handle(pick_list::Handle::None)
        .width(Fill)
        .text_size(FONT_SIZE)
        .padding([PAD, 5.])
        .menu_height(5. * (line.0 + PAD * 2.))
        .style(|theme, status| pick_list::Style {
            text_color: Color::TRANSPARENT,
            ..language_menu(theme, status)
        });
    let name = selected.map(|value| value.to_string()).unwrap_or_default();
    let size = if name.chars().count() > 17 { 11 } else { 13 };
    let label = row![text("▾").size(14), text(name).size(size)]
        .spacing(5)
        .align_y(Alignment::Center);
    iced::widget::stack![control, container(label).center(Fill)].into()
}

fn tool<'a>(asset: &image::Handle, label: &'a str, message: Option<Message>) -> Ui<'a> {
    tooltip(
        button(image(asset.clone()).width(15).height(15))
            .on_press_maybe(message)
            .padding([3, 4])
            .style(theme::quiet),
        container(text(label).size(12)).padding(5).style(panel),
        tooltip::Position::Bottom,
    )
    .into()
}
fn glyph<'a>(symbol: &'a str, label: &'a str, message: Option<Message>) -> Ui<'a> {
    tooltip(
        button(text(symbol).size(15))
            .on_press_maybe(message)
            .padding([1, 5])
            .style(theme::quiet),
        container(text(label).size(12)).padding(5).style(panel),
        tooltip::Position::Bottom,
    )
    .into()
}
fn service_title<'a>(app: &App, service: &'a Service) -> &'a str {
    if app.preferences.chinese {
        match service {
            Service::Youdao => "有道词典",
            Service::Google => "Google 翻译",
            Service::DeepL => "DeepL 翻译",
            #[cfg(target_os = "macos")]
            Service::AppleDictionary => "系统词典",
            #[cfg(target_os = "macos")]
            Service::AppleTranslation => "系统翻译",
            _ => service.name(),
        }
    } else {
        service.name()
    }
}

fn subtle<'a>(label: &'a str, message: Option<Message>) -> Ui<'a> {
    button(text(label).size(12))
        .on_press_maybe(message)
        .style(theme::quiet)
        .padding([4, 6])
        .into()
}

fn editor_key(event: text_editor::KeyPress) -> Option<text_editor::Binding<Message>> {
    if let text_editor::Status::Focused { .. } = event.status {
        if let Some(msg) = crate::shortcuts::local(event.key.as_ref(), event.modifiers) {
            return Some(text_editor::Binding::Custom(msg));
        }
        match event.key.as_ref() {
            keyboard::Key::Named(keyboard::key::Named::Enter) if !event.modifiers.shift() => {
                return Some(text_editor::Binding::Custom(Message::Submit));
            }
            keyboard::Key::Named(keyboard::key::Named::Escape) => {
                return Some(text_editor::Binding::Custom(Message::Escape));
            }
            _ => (),
        }
    }
    text_editor::Binding::from_key_press(event)
}

static APP_ICON: LazyLock<image::Handle> =
    LazyLock::new(|| image::Handle::from_bytes(crate::APP_ICON_BYTES));
pub(super) fn view(app: &App, id: iced::window::Id) -> Ui<'_> {
    if app.preview.id == Some(id) {
        return preview::view(app);
    }
    if app.settings_id == Some(id) && app.editing.is_some() {
        return preferences(app);
    }
    if let Some(pane) = app.pane(id) {
        return query(app, pane).map(move |msg| Message::In(id, Box::new(msg)));
    }
    if app.icon.as_ref().is_some_and(|i| i.0 == id) {
        return button(image(APP_ICON.clone()).width(28).height(28))
            .padding(2)
            .style(theme::quiet)
            .on_press(Message::QuerySelection(id))
            .into();
    }
    space().into()
}

fn query<'a>(app: &'a App, pane: &'a Pane) -> Ui<'a> {
    let l = |en, zh| app.label(en, zh);
    let input = pane.editor.text();
    let typed = !input.trim().is_empty();
    let editor = text_editor(&pane.editor)
        .id(pane.input_id())
        .size(15)
        .padding([5, 5])
        .height((73.0 + input.lines().count().saturating_sub(3) as f32 * 19.).min(174.))
        .placeholder(l(
            "`Enter` to query, `Shift + Enter` to newline",
            "输入内容，Enter 查询，Shift + Enter 换行",
        ))
        .on_action(Message::Edit)
        .key_binding(editor_key)
        .style(|theme: &Theme, status| {
            let mut s = text_editor::default(theme, status);
            s.border = Border::default().rounded(theme::CONTROL);
            s.placeholder = original_color(theme, 0x858585, 0xb2b2b2);
            s.background = Color::TRANSPARENT.into();
            s
        });

    let speak = if app.is_dark() { &*AUDIO_DARK } else { &*AUDIO };
    let copy = if app.is_dark() { &*COPY_DARK } else { &*COPY };
    let swap = if app.is_dark() { &*SWAP_DARK } else { &*SWAP };
    let mut actions = row![
        tool(
            speak,
            l("Speak", "朗读"),
            typed.then(|| Message::Speak(input.clone(), pane.source.clone()))
        ),
        tool(
            copy,
            l("Copy", "拷贝文本"),
            typed.then(|| Message::Copy(input.clone()))
        )
    ]
    .spacing(2)
    .align_y(Alignment::Center);
    if let Some(q) = &pane.request
        && q.text == input.trim()
        && pane.source == "auto"
    {
        let name = app
            .languages
            .iter()
            .find(|x| x.code == q.source)
            .map_or(q.source.as_str(), |x| x.name);
        actions = actions.push(text(format!("{} {name}", l("Detected", "识别为"))).size(11));
    }
    if typed {
        actions = actions
            .push(space::horizontal())
            .push(tool(
                &LOOKUP,
                l("Query", "查询"),
                typed.then_some(Message::Submit),
            ))
            .push(tool(
                &CLEAR,
                l("Clear", "清空"),
                typed.then_some(Message::Clear),
            ));
    }
    let box_view = container(column![editor, actions].spacing(2))
        .padding(6)
        .style(panel);
    let source = app
        .source_languages
        .iter()
        .find(|l| l.code == pane.source)
        .copied();
    let target = app
        .target_languages
        .iter()
        .find(|l| l.code == pane.target)
        .copied();
    let languages = container(
        row![
            language_picker(&app.source_languages, source, Message::Source),
            tool(
                swap,
                l("Swap languages", "交换翻译语言"),
                (typed || pane.source != "auto").then_some(Message::Swap)
            ),
            language_picker(&app.target_languages, target, Message::Target)
        ]
        .align_y(Alignment::Center),
    )
    .padding([7, 5])
    .style(header);
    use transio_platform::QuickLink;
    let tools = row![
        space().width(if cfg!(target_os = "macos") { 68 } else { 0 }),
        tool(
            if pane.pinned { &PINNED } else { &PIN },
            l("Pin window", "窗口置顶"),
            Some(Message::Pin)
        ),
        space::horizontal(),
        O::EudicLink.enabled(&app.preferences).then(|| tool(
            &EUDIC,
            l("Open in Eudic", "在欧路词典中打开"),
            Some(Message::Link(QuickLink::Eudic))
        )),
    ];
    #[cfg(target_os = "macos")]
    let tools = tools.push(O::AppleLink.enabled(&app.preferences).then(|| {
        tool(
            &ICON_APPLEDICTIONARY,
            l("Open in Dictionary", "在系统词典中打开"),
            Some(Message::Link(QuickLink::Dictionary)),
        )
    }));
    let tools = tools
        .push(O::GoogleLink.enabled(&app.preferences).then(|| {
            tool(
                &BROWSER,
                l("Search in browser", "在浏览器中搜索"),
                Some(Message::Link(QuickLink::Search)),
            )
        }))
        .push((pane.kind != WindowKind::Main).then(|| {
            glyph(
                if pane.show_input { "−" } else { "+" },
                l("Toggle input", "显示或隐藏输入框"),
                Some(Message::ToggleInput),
            )
        }))
        .push(O::ActionLink.enabled(&app.preferences).then(|| {
            if pane.actions_open {
                Ui::from(
                    button(image(SETTINGS.clone()).width(15).height(15))
                        .padding([3, 4])
                        .style(theme::quiet)
                        .on_press(Message::Actions),
                )
            } else {
                tool(
                    &SETTINGS,
                    l("Quick actions", "快捷操作"),
                    Some(Message::Actions),
                )
            }
        }))
        .align_y(Alignment::Center)
        .spacing(5);
    let mut content = column![].spacing(7).padding([5, 10]);
    if pane.show_input {
        content = content.push(box_view);
    } else if let Some(q) = &pane.request {
        content = content.push(
            row![
                text(&q.text).size(16).width(Fill),
                tool(copy, l("Copy", "复制"), Some(Message::Copy(q.text.clone())))
            ]
            .align_y(Alignment::Center),
        );
    }
    if pane.show_languages {
        content = content.push(languages);
    }
    if pane.mode != Mode::Standard {
        content = content.push(row![
            text(pane.mode.label(app)).size(12),
            space::horizontal(),
            subtle(
                l("Translation", "返回翻译"),
                Some(Message::SetMode(Mode::Standard))
            )
        ]);
    }
    if let Some(notice) = &pane.notice {
        content = content.push(text(notice).size(13));
    }
    if pane.cards.is_empty() {
        for s in App::services_for(&app.preferences, pane.kind) {
            let name = service_title(app, &s).to_owned();
            content = content.push(
                container(
                    row![
                        icon(&s),
                        text(name).size(13),
                        space::horizontal(),
                        text("‹").size(16)
                    ]
                    .spacing(7)
                    .align_y(Alignment::Center),
                )
                .width(Fill)
                .padding([5, 8])
                .style(header),
            );
        }
    } else {
        for (i, card) in pane.cards.iter().enumerate() {
            content = content.push(result(app, pane, i, card));
        }
    }
    let page = column![
        iced::widget::mouse_area(container(tools).center_y(TITLE_HEIGHT).padding([0, 8]))
            .on_press(Message::Drag),
        // Measure intrinsic content, independent of the scroll viewport's minimum height.
        scrollable(
            container(iced::widget::sensor(content).on_resize(Message::ContentHeight)).width(Fill)
        )
        .id(format!("results-{:?}", pane.id))
        .height(Fill)
    ];
    if !pane.actions_open {
        return page.into();
    }
    let action = |label, msg| {
        button(text(label).size(13))
            .width(Fill)
            .padding([7, 10])
            .on_press(msg)
            .style(theme::quiet)
    };
    let mut menu_items = column![
        action(l("Translate selection", "划词翻译"), Message::Selection),
        action(l("Translate clipboard", "剪贴板翻译"), Message::Clipboard),
        action(l("Screenshot OCR", "截图 OCR"), Message::Capture),
        action(l("Open image…", "打开图片…"), Message::PickImage),
        action(
            l("OCR Preview", "OCR 预览"),
            Message::Preview(crate::preview::Action::Open)
        ),
        action(l("Clipboard OCR", "剪贴板图片识别"), Message::ClipboardOcr),
        action(l("Preferences…", "设置…"), Message::OpenPreferences),
        action(l("Favorites", "收藏"), Message::Favorites)
    ];
    for (kind, en, zh) in [
        (WindowKind::Main, "Main window    ⌘1", "主窗口    ⌘1"),
        (WindowKind::Mini, "Mini window    ⌘2", "迷你窗口    ⌘2"),
        (WindowKind::Fixed, "Fixed window    ⌘3", "固定窗口    ⌘3"),
    ] {
        if pane.kind != kind {
            menu_items = menu_items.push(action(
                l(en, zh),
                Message::Window(kind, typed.then(|| input.clone())),
            ))
        }
    }
    if pane.kind != WindowKind::Main {
        menu_items = menu_items.push(action(
            l("Show/hide language bar", "显示或隐藏语言栏"),
            Message::ToggleLanguages,
        ))
    }
    if typed {
        for mode in [
            Mode::Dictionary,
            Mode::Sentence,
            Mode::Polishing,
            Mode::Summary,
            Mode::Explain,
        ] {
            menu_items = menu_items.push(action(mode.label(app), Message::SetMode(mode)));
        }
        menu_items = menu_items.push(action(
            l("Copy first result", "复制首条结果"),
            Message::CopyFirst,
        ))
    }
    menu_items = menu_items.push(action(l("Quit Transio", "退出 Transio"), Message::Quit));
    let menu = container(scrollable(menu_items))
        .width(172)
        .padding(5)
        .style(|theme| container::Style {
            shadow: theme::menu_shadow(),
            border: Border {
                color: original_color(theme, 0xdadade, 0x646468),
                width: 1.,
                radius: theme::CARD.into(),
            },
            ..surface(theme, 0xf9f9fa, 0x37373a)
        });
    iced::widget::stack![
        page,
        iced::widget::mouse_area(space().width(Fill).height(Fill)).on_press(Message::Actions),
        container(iced::widget::opaque(menu))
            .padding(iced::Padding {
                top: 30.,
                right: 8.,
                bottom: 6.,
                left: 8.
            })
            .align_right(Fill),
    ]
    .into()
}

fn icon(service: &Service) -> iced::widget::Image {
    let handle = match service {
        Service::Google => &GOOGLE,
        Service::Ollama => &OLLAMA,
        Service::OpenAi => &OPENAI,
        Service::DeepL => &DEEPL,
        Service::Youdao => &YOUDAO,
        Service::Dictionary(_) => &MDICT,
        Service::Named(i) => profile_icon(PROFILES[*i].id),
        #[cfg(target_os = "macos")]
        Service::AppleDictionary => profile_icon("AppleDictionary"),
        #[cfg(target_os = "macos")]
        Service::AppleTranslation => profile_icon("Apple"),
    };
    image((**handle).clone()).width(16).height(16)
}

fn result<'a>(app: &'a App, pane: &'a Pane, i: usize, card: &'a Card) -> Ui<'a> {
    let l = |en, zh| app.label(en, zh);
    let arrow = if card.expanded { "⌄" } else { "›" };
    let heading = button(
        row![
            icon(&card.service),
            text(service_title(app, &card.service)).size(13),
            text(card.model.as_deref().unwrap_or("")).size(12),
            space::horizontal(),
            text(arrow).size(16)
        ]
        .spacing(7)
        .align_y(Alignment::Center),
    )
    .on_press(Message::Toggle(i))
    .padding([4, 5])
    .width(Fill)
    .style(theme::quiet);
    let mut body = column![container(heading).width(Fill).style(header)].spacing(4);
    if card.expanded {
        let panel: Ui = match &card.outcome {
            Outcome::Pending => row![
                text(if card.partial.is_empty() {
                    l("Looking up…", "查询中…")
                } else {
                    &card.partial
                })
                .size(14),
                space::horizontal(),
                subtle(l("Stop", "停止"), Some(Message::Stop(i)))
            ]
            .align_y(Alignment::Center)
            .into(),
            Outcome::Text(s) => column![
                card.media.view(app.is_dark()).unwrap_or_else(|| {
                    if card.dictionary.is_none()
                        && card.model.is_some()
                        && O::Markdown.enabled(&app.preferences)
                    {
                        markdown::render(s, app.preferences.font_size)
                    } else {
                        definition(s, card.dictionary.as_ref(), app.preferences.font_size)
                    }
                }),
                row![
                    tool(
                        if app.is_dark() { &AUDIO_DARK } else { &AUDIO },
                        l("Speak", "朗读"),
                        Some(Message::Speak(
                            s.clone(),
                            pane.request
                                .as_ref()
                                .map_or_else(String::new, |q| q.target.clone())
                        ))
                    ),
                    tool(
                        if app.is_dark() { &COPY_DARK } else { &COPY },
                        l("Copy", "拷贝文本"),
                        Some(Message::Copy(s.clone()))
                    ),
                    if let Some(q) = &pane.request
                        && app.records.favorites.iter().any(|r| r.text == q.text)
                    {
                        glyph(
                            "★",
                            l("Remove favorite", "取消收藏"),
                            Some(Message::DeleteRecord(false, q.text.clone())),
                        )
                    } else {
                        glyph("☆", l("Favorite", "收藏"), Some(Message::Favorite(i)))
                    },
                    app.preferences.anki.enabled.then(|| subtle(
                        l("Add to Anki", "添加到 Anki"),
                        (!app.adding_note).then_some(Message::AddNote(i))
                    ))
                ]
            ]
            .spacing(5)
            .into(),
            Outcome::NotFound => text(l("No dictionary entry found.", "词典中未找到此词条。"))
                .size(14)
                .into(),
            Outcome::Error(s) => column![
                text(s).size(13),
                subtle(l("Retry", "重试"), Some(Message::Retry(i)))
            ]
            .into(),
            Outcome::Stopped => row![
                text(l("Stopped", "已停止")).size(13),
                space::horizontal(),
                subtle(l("Retry", "重试"), Some(Message::Retry(i)))
            ]
            .align_y(Alignment::Center)
            .into(),
        };
        body = body.push(container(panel).width(Fill).padding([5, 7]));
    }
    container(body)
        .padding([3, 5])
        .width(Fill)
        .style(panel)
        .into()
}

fn definition<'a>(
    text_value: &'a str,
    entry: Option<&'a transio_services::DictionaryEntry>,
    size: u8,
) -> Ui<'a> {
    let Some(entry) = entry else {
        return text(text_value).size(f32::from(size)).into();
    };
    let mut content = column![].spacing(4);
    if !entry.phonetics.is_empty() {
        content = content.push(
            text(
                entry
                    .phonetics
                    .iter()
                    .map(|p| format!("{} /{}/", p.accent, p.value))
                    .collect::<Vec<_>>()
                    .join("    "),
            )
            .size(13),
        );
    }
    if entry.parts.is_empty()
        || entry
            .parts
            .iter()
            .flat_map(|p| &p.means)
            .all(|m| !text_value.contains(m))
    {
        content = content.push(text(text_value).size(f32::from(size)));
    }
    for part in &entry.parts {
        content = content.push(
            text(
                format!(
                    "{} {}",
                    part.part.as_deref().unwrap_or(""),
                    part.means.join("；")
                )
                .trim()
                .to_owned(),
            )
            .size(f32::from(size)),
        );
    }
    for exchange in &entry.exchanges {
        content = content
            .push(text(format!("{}  {}", exchange.name, exchange.words.join(" / "))).size(12));
    }
    for item in entry.simple_words.iter().take(4) {
        content = content.push(
            row![
                subtle(&item.word, Some(Message::EntryLink(item.word.clone()))),
                text(item.means.join("；")).size(13)
            ]
            .align_y(Alignment::Center),
        )
    }
    for (heading, parts) in [
        ("≈", &entry.synonyms),
        ("≠", &entry.antonyms),
        ("·", &entry.collocation),
    ] {
        for part in parts.iter().take(3) {
            content = content.push(
                text(format!(
                    "{heading} {} {}",
                    part.part.as_deref().unwrap_or(""),
                    part.means.join("；")
                ))
                .size(12),
            );
        }
    }
    if let Some(value) = &entry.etymology {
        content = content.push(text(value).size(12))
    }
    if !entry.tags.is_empty() {
        content = content.push(text(entry.tags.join("   ")).size(11));
    }
    content.into()
}

fn key_buttons<'a>(app: &App, slot: Slot, can_save: bool) -> Ui<'a> {
    let l = |en, zh| app.label(en, zh);
    let available = !app
        .editing
        .as_ref()
        .and_then(|(p, _)| slot.id(p).ok())
        .is_some_and(|id| app.pending_keys.contains(&id));
    row![
        subtle(
            l("Load saved key", "读取密钥"),
            available.then_some(Message::KeyAction(slot, KeyAction::Load))
        ),
        subtle(
            l("Save to key store", "存入密钥库"),
            (available && can_save).then_some(Message::KeyAction(slot, KeyAction::Save))
        ),
        subtle(
            l("Forget saved key", "移除已存密钥"),
            available.then_some(Message::KeyAction(slot, KeyAction::Forget))
        )
    ]
    .spacing(4)
    .into()
}
mod form;
mod markdown;
mod services;
use form::*;
impl Mode {
    fn label(self, app: &App) -> &'static str {
        let (en, zh) = match self {
            Mode::Standard => ("Translation", "翻译"),
            Mode::Dictionary => ("AI dictionary", "AI 词典"),
            Mode::Sentence => ("Sentence analysis", "句子分析"),
            Mode::Summary => ("Summary", "总结"),
            Mode::Polishing => ("Polish", "润色"),
            Mode::Explain => ("Explain", "解释"),
        };
        app.label(en, zh)
    }
}
fn preferences(app: &App) -> Ui<'_> {
    let (p, keys) = app
        .editing
        .as_ref()
        .expect("preferences are only shown while editing");
    let l = |en, zh| app.label(en, zh);
    let mut contents = column![].spacing(9);
    if app.section == Section::Services {
        let matches = |s: &Service| app.service_detail.as_ref() == Some(s);
        #[cfg(target_os = "macos")]
        {
            if matches(&Service::AppleDictionary) {
                let mut list = column![
                    text(l(
                        "Empty selection uses system defaults.",
                        "不勾选时使用系统默认词典。"
                    ))
                    .size(12)
                ]
                .spacing(6);
                for name in &app.apple_names {
                    list = list.push(
                        checkbox(p.apple_names.contains(name))
                            .label(name)
                            .text_size(13)
                            .on_toggle(move |v| Message::AppleName(name.clone(), v)),
                    )
                }
                contents = contents.push(group(l("Apple Dictionary", "系统词典"), list))
            }
        }
        if matches(&Service::Ollama) {
            contents = contents
                .push(text(l("Server URL", "服务器地址")).size(12))
                .push(
                    text_input("http://localhost:11434", &p.ollama_url)
                        .on_input(Message::OllamaUrl),
                )
                .push(text(l("Model", "模型")).size(12))
                .push(text_input("llama3.2", &p.ollama_model).on_input(Message::OllamaModel));
        }
        if matches(&Service::OpenAi) {
            contents = contents
                .push(text(l("Chat completions URL", "聊天补全地址")).size(12))
                .push(
                    text_input("https://api.openai.com/v1/chat/completions", &p.openai_url)
                        .on_input(Message::OpenAiUrl),
                )
                .push(text(l("Model", "模型")).size(12))
                .push(text_input("gpt-4o-mini", &p.openai_model).on_input(Message::OpenAiModel))
                .push(text(l("API key", "API 密钥")).size(12))
                .push(
                    text_input("OpenAI API key", &keys.openai)
                        .secure(true)
                        .on_input(|v| Message::OpenAiKey(Secret(v))),
                );
        }
        if matches(&Service::OpenAi) {
            contents = contents.push(key_buttons(app, Slot::OpenAi, !keys.openai.is_empty()));
        }
        if matches(&Service::DeepL) {
            contents = contents
                .push(text(l("API key (optional)", "API 密钥（可选）")).size(12))
                .push(
                    text_input("DeepL API key", &keys.deepl)
                        .secure(true)
                        .on_input(|v| Message::DeepLKey(Secret(v))),
                );
        }
        if matches(&Service::DeepL) {
            contents = contents.push(key_buttons(app, Slot::DeepL, !keys.deepl.is_empty()));
        }
        for (i, profile) in PROFILES.iter().enumerate() {
            if !matches(&Service::Named(i)) {
                continue;
            }
            let config = p.profiles.get(profile.id);

            if let Some(default) = profile.default_model {
                contents = contents.push(text(l("Model", "模型")).size(12)).push(
                    text_input(default, config.map_or("", |c| c.model.as_str()))
                        .on_input(move |v| Message::ProfileModel(i, v)),
                );
            }
            if let Some(label) = profile.account_label {
                contents = contents.push(text(label).size(12)).push(
                    text_input(label, config.map_or("", |c| c.account.as_str()))
                        .on_input(move |v| Message::ProfileAccount(i, v)),
                );
            }
            if profile.needs_key {
                contents = contents.push(text(l("API key", "API 密钥")).size(12)).push(
                    text_input(
                        "API Key",
                        keys.profiles.get(profile.id).map_or("", String::as_str),
                    )
                    .secure(true)
                    .on_input(move |v| Message::ProfileKey(i, Secret(v))),
                );
                contents = contents.push(key_buttons(
                    app,
                    Slot::Profile(i),
                    !Slot::Profile(i).current(keys).is_empty(),
                ));
            }
        }
        if matches!(app.service_detail, Some(Service::Dictionary(_))) {
            for (i, path) in p.dictionaries.iter().enumerate() {
                let file = path.file_name().unwrap_or_default().to_string_lossy();
                let title = app.dictionary_titles.get(path).cloned().unwrap_or_else(|| {
                    path.file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned()
                });
                contents = contents.push(
                    row![
                        iced::widget::toggler(!p.disabled_dictionaries.contains(path))
                            .size(16)
                            .on_toggle(move |enabled| Message::EnableDictionary(
                                path.clone(),
                                enabled
                            )),
                        tooltip(
                            column![
                                text(title).size(13),
                                text(file.to_string())
                                    .size(11)
                                    .color(Color::from_rgb8(140, 140, 145))
                            ]
                            .spacing(2)
                            .width(Fill),
                            container(text(path.to_string_lossy().into_owned()).size(12))
                                .padding(6)
                                .style(panel),
                            tooltip::Position::Top
                        ),
                        subtle("↑", i.checked_sub(1).map(|j| Message::MoveDictionary(i, j))),
                        subtle(
                            "↓",
                            (i + 1 < p.dictionaries.len())
                                .then_some(Message::MoveDictionary(i, i + 1))
                        ),
                        subtle(
                            l("Remove", "移除"),
                            Some(Message::RemoveDictionary(path.clone()))
                        )
                    ]
                    .align_y(Alignment::Center),
                );
            }
            contents = contents.push(
                button(text(l("Add MDict dictionary…", "添加 MDict 词典…")).size(13))
                    .on_press(Message::PickDictionary)
                    .style(theme::secondary),
            );
        }
    }
    if app.section == Section::Anki {
        let config = &p.anki;
        contents = column![
            subtle(l("‹ Advanced","‹ 高级"),Some(Message::Section(Section::Advanced))),
            checkbox(config.enabled).label(l("Enable AnkiConnect","启用 AnkiConnect")).on_toggle(Message::AnkiEnabled),
            text(l("AnkiConnect URL","AnkiConnect 地址")).size(13),
            text_input("http://127.0.0.1:8765",&config.endpoint).on_input(Message::AnkiUrl),
            text(l("Deck","牌组")).size(13),
            text_input("Default",&config.deck).on_input(Message::AnkiDeck),
            text(l("Note type","笔记类型")).size(13),
            text_input("Basic",&config.model).on_input(Message::AnkiModel),
            text(l("Field names and templates","字段名与模板")).size(15),
            text("{Word}  {FullResult}  {Phonetic}  {Definition}  {Translation}  {Exchange}  {DictionaryText}  {DictionaryHTML}").size(12),
        ].spacing(8);
        contents = contents.push(subtle(
            l("Connect and load fields", "连接并读取字段"),
            Some(Message::RefreshAnki),
        ));
        if let Some(data) = &app.metadata {
            contents = contents
                .push(
                    row![
                        pick_list(data.decks.as_slice(), Some(&config.deck), Message::AnkiDeck)
                            .text_size(13),
                        pick_list(
                            data.models.as_slice(),
                            Some(&config.model),
                            Message::AnkiModel
                        )
                        .text_size(13)
                    ]
                    .spacing(8),
                )
                .push(text(data.fields.join("  ·  ")).size(12))
        }
        for (index, (name, template)) in config.fields.iter().enumerate() {
            contents = contents.push(
                row![
                    text_input("Front", name)
                        .width(130)
                        .on_input(move |v| Message::AnkiField(index, true, v)),
                    text_input("{Word}", template)
                        .on_input(move |v| Message::AnkiField(index, false, v)),
                    subtle(l("Remove", "移除"), Some(Message::DeleteField(index))),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            );
        }
        contents = contents.push(subtle(l("Add field", "添加字段"), Some(Message::AddField)));
        let card = app
            .current
            .cards
            .iter()
            .find(|c| matches!(c.outcome, Outcome::Text(_)));
        let value = card
            .and_then(|c| {
                if let Outcome::Text(v) = &c.outcome {
                    Some(v.as_str())
                } else {
                    None
                }
            })
            .unwrap_or("n. 书；书籍");
        let word = app
            .current
            .request
            .as_ref()
            .map_or("book", |q| q.text.as_str());
        let preview = config.preview(
            word,
            value,
            card.is_none_or(|c| app.provider(&c.service).is_none()),
            card.and_then(|c| c.dictionary.as_ref()),
        );
        contents = contents.push(group(
            l("Field preview", "字段预览"),
            column(
                preview
                    .into_iter()
                    .map(|(k, v)| line(k, text(v).size(13).width(Fill).into())),
            ),
        ));
    }
    if !matches!(
        app.section,
        Section::Records | Section::Services | Section::Anki
    ) {
        contents = form::sections(app, p);
    }
    if app.section == Section::Records {
        contents = column![
            row![
                subtle(
                    l("Favorites", "收藏"),
                    app.history_tab.then_some(Message::HistoryTab(false))
                ),
                subtle(
                    l("History", "历史"),
                    (!app.history_tab).then_some(Message::HistoryTab(true))
                )
            ]
            .spacing(6)
        ]
        .spacing(8);
        let records = if app.history_tab {
            &app.records.history
        } else {
            &app.records.favorites
        };
        contents = contents.push(row![
            subtle(l("Import CSV", "导入 CSV"), Some(Message::ImportCsv)),
            subtle(
                l("Export CSV", "导出 CSV"),
                (!records.is_empty()).then_some(Message::ExportCsv)
            ),
            space::horizontal(),
            subtle(
                l("Clear all", "清空"),
                (!records.is_empty()).then_some(Message::ClearRecords)
            ),
        ]);
        if records.is_empty() {
            contents = contents.push(text(l("No records", "暂无记录")).size(14));
        }
        contents = contents.push(
            text_input(l("Search", "搜索"), &app.record_search)
                .on_input(Message::RecordSearch)
                .size(13),
        );
        let needle = app.record_search.to_lowercase();
        for r in records.iter().filter(|r| {
            needle.is_empty()
                || r.text.to_lowercase().contains(&needle)
                || r.translation
                    .as_ref()
                    .is_some_and(|v| v.to_lowercase().contains(&needle))
        }) {
            let head = button(text(&r.text).size(15))
                .on_press(Message::OpenRecord(r.clone()))
                .style(theme::quiet);
            let mut entry = column![
                row![
                    head,
                    space::horizontal(),
                    subtle(
                        l("Remove", "移除"),
                        Some(Message::DeleteRecord(app.history_tab, r.text.clone()))
                    )
                ]
                .align_y(Alignment::Center),
                text(format!("{} → {} · {}", r.source, r.target, r.timestamp)).size(11)
            ]
            .spacing(3);
            if let Some(result) = &r.translation {
                entry = entry.push(text(result).size(13))
            }
            contents = contents.push(container(entry).padding(7).width(Fill).style(panel));
        }
    }

    frame(app, contents)
}
