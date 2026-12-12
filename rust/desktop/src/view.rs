use super::{App, Card, Message, Outcome, Section, Service};
use crate::keychain::{Action as KeyAction, Secret, Slot};
use easydict_services::PROFILES;
use iced::widget::{
    button, checkbox, column, container, image, pick_list, row, scrollable, space, text,
    text_editor, text_input, tooltip,
};
use iced::{Alignment, Border, Color, Element, Fill, Theme, keyboard};
use std::sync::LazyLock;

type Ui<'a> = Element<'a, Message>;
macro_rules! asset {
    ($name:ident, $path:literal) => {
        static $name: LazyLock<image::Handle> = LazyLock::new(|| {
            image::Handle::from_bytes(
                include_bytes!(concat!("../../../Easydict/App/Assets.xcassets/", $path)).as_slice(),
            )
        });
    };
}
asset!(
    GOOGLE,
    "service-icon/Google.imageset/service_google_translate_Normal@2x.png"
);
asset!(YOUDAO, "service-icon/Youdao.imageset/Youdao Translate.png");
asset!(OLLAMA, "service-icon/Ollama.imageset/Ollama@x2.png");
asset!(OPENAI, "service-icon/OpenAI.imageset/OpenAI.png");
asset!(DEEPL, "service-icon/DeepL.imageset/DeepL Translate.png");
asset!(MDICT, "service-icon/MDict.imageset/MDict@2x.png");

asset!(
    ICON_ANTIGRAVITYCLI,
    "service-icon/AntigravityCLI.imageset/AntigravityCLI.png"
);
asset!(
    ICON_APPLE,
    "service-icon/Apple.imageset/Apple Translate.png"
);
asset!(
    ICON_APPLEDICTIONARY,
    "service-icon/AppleDictionary.imageset/510a9fda2f51de7416af54a20772b6cd_MzvUX28YSg.png"
);
asset!(
    ICON_BAIDU,
    "service-icon/Baidu.imageset/Baidu_Translate.png"
);
asset!(
    ICON_CAIYUN,
    "service-icon/Caiyun.imageset/Caiyun Translate.png"
);
asset!(ICON_CLAUDE, "service-icon/Claude.imageset/Claude.png");
asset!(
    ICON_CLAUDECODE,
    "service-icon/ClaudeCode.imageset/ClaudeCode.png"
);
asset!(ICON_CODEXCLI, "service-icon/CodexCLI.imageset/CodexCLI.png");
asset!(
    ICON_CUSTOMOPENAI,
    "service-icon/CustomOpenAI.imageset/customOpenAI.png"
);
asset!(
    ICON_DEEPSEEK,
    "service-icon/DeepSeek.imageset/deepseek-logo-icon.png"
);
asset!(ICON_DOUBAO, "service-icon/Doubao.imageset/Doubao.png");
asset!(ICON_GEMINI, "service-icon/Gemini.imageset/Gemini.png");
asset!(
    ICON_GITHUBCOPILOT,
    "service-icon/GitHubCopilot.imageset/GitHubCopilot.png"
);
asset!(ICON_GROQ, "service-icon/Groq.imageset/Groq.png");
asset!(ICON_MINIMAX, "service-icon/MiniMax.imageset/MiniMax.png");
asset!(ICON_NIUTRANS, "service-icon/NiuTrans.imageset/小牛翻译.png");
asset!(ICON_QIANFAN, "service-icon/Qianfan.imageset/Qianfan@2x.png");
asset!(
    ICON_TOKENHUB,
    "service-icon/TokenHub.imageset/TokenHub@2x.png"
);
asset!(
    ICON_VOLCANO,
    "service-icon/Volcano.imageset/Volcano Translate.png"
);
asset!(ICON_ZHIPU, "service-icon/Zhipu.imageset/bigmodel.cn.png");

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

asset!(AUDIO, "audio.imageset/audio@2x.png");
asset!(AUDIO_DARK, "audio.imageset/喇叭_暗黑@2x.png");
asset!(COPY, "copy.imageset/copy_Normal@2x.png");
asset!(COPY_DARK, "copy.imageset/copy_dark@2x.png");
asset!(CLEAR, "clear_circle.imageset/AppIcon-40.0x40.0@2x.png");
asset!(SWAP, "transform.imageset/transform@2x.png");
asset!(SWAP_DARK, "transform.imageset/交换_暗黑@2x.png");
asset!(
    PIN,
    "titlebar/new_pin_normal.imageset/tw_navigation_pin_normal_Normal@2x.png"
);
asset!(
    PINNED,
    "titlebar/new_pin_selected.imageset/tw_navigation_pin_selected_Normal@2x.png"
);
asset!(
    SETTINGS,
    "setting/toolbar_setting_general.imageset/toolbar_setting.png"
);
asset!(EUDIC, "titlebar/Eudic.imageset/Eudic_64@2x.png");
asset!(BROWSER, "titlebar/Chrome.imageset/Chrome_64@2x.png");
asset!(LOOKUP, "magnifier.imageset/magnifier.png");

// The original NSColor+MyColors palette defines distinct tones for a card and its header.
pub(super) fn original_color(theme: &Theme, light: u32, dark: u32) -> Color {
    let v = if theme.extended_palette().is_dark {
        dark
    } else {
        light
    };
    Color::from_rgb8((v >> 16) as u8, (v >> 8) as u8, v as u8)
}
fn surface(theme: &Theme, light: u32, dark: u32) -> container::Style {
    container::Style {
        background: Some(original_color(theme, light, dark).into()),
        border: Border {
            radius: 8.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}
fn panel(theme: &Theme) -> container::Style {
    surface(theme, 0xf4f4f4, 0x303132)
}
fn header(theme: &Theme) -> container::Style {
    surface(theme, 0xf1f1f1, 0x2c2d2e)
}
fn language_menu(theme: &Theme, status: pick_list::Status) -> pick_list::Style {
    let mut style = pick_list::default(theme, status);
    style.border = Border::default();
    style.background = Color::TRANSPARENT.into();
    style
}
fn tool<'a>(asset: &image::Handle, label: &'a str, message: Option<Message>) -> Ui<'a> {
    tooltip(
        button(image(asset.clone()).width(15).height(15))
            .on_press_maybe(message)
            .padding([3, 4])
            .style(button::text),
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
            .style(button::text),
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
        .style(button::text)
        .padding([4, 6])
        .into()
}

fn editor_key(event: text_editor::KeyPress) -> Option<text_editor::Binding<Message>> {
    if let text_editor::Status::Focused { .. } = event.status {
        match event.key.as_ref() {
            keyboard::Key::Named(keyboard::key::Named::Enter) if !event.modifiers.shift() => {
                return Some(text_editor::Binding::Custom(Message::Submit));
            }
            keyboard::Key::Named(keyboard::key::Named::Escape) => {
                return Some(text_editor::Binding::Custom(Message::Escape));
            }
            keyboard::Key::Character("t") if event.modifiers.command() => {
                return Some(text_editor::Binding::Custom(Message::Swap));
            }
            keyboard::Key::Character(",") if event.modifiers.command() => {
                return Some(text_editor::Binding::Custom(Message::OpenPreferences));
            }
            _ => {}
        }
    }
    text_editor::Binding::from_key_press(event)
}

asset!(APP_ICON, "white-black-icon.appiconset/icon_32x32.png");
pub(super) fn view(app: &App, id: iced::window::Id) -> Ui<'_> {
    if id != app.main_window {
        return button(image(APP_ICON.clone()).width(28).height(28))
            .padding(2)
            .style(button::text)
            .on_press(Message::QuerySelection(id))
            .into();
    }
    if app.editing.is_some() {
        preferences(app)
    } else {
        query(app)
    }
}

fn query(app: &App) -> Ui<'_> {
    let l = |en, zh| app.label(en, zh);
    let input = app.editor.text();
    let typed = !input.trim().is_empty();
    let editor = text_editor(&app.editor)
        .id("query")
        .size(15)
        .padding([7, 9])
        .height(73)
        .placeholder(l(
            "`Enter` to query, `Shift + Enter` to newline",
            "输入内容，Enter 查询，Shift + Enter 换行",
        ))
        .on_action(Message::Edit)
        .key_binding(editor_key)
        .style(|theme, status| {
            let mut s = text_editor::default(theme, status);
            s.border = Border::default();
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
            typed.then(|| Message::Speak(input.clone(), app.preferences.source.clone()))
        ),
        tool(
            copy,
            l("Copy", "拷贝文本"),
            typed.then(|| Message::Copy(input.clone()))
        )
    ]
    .spacing(2)
    .align_y(Alignment::Center);
    if let Some(q) = &app.request
        && q.text == input.trim()
        && app.preferences.source == "auto"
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
        .find(|l| l.code == app.preferences.source)
        .copied();
    let target = app
        .target_languages
        .iter()
        .find(|l| l.code == app.preferences.target)
        .copied();
    let languages = container(
        row![
            container(
                pick_list(app.source_languages.as_slice(), source, Message::Source)
                    .width(Fill)
                    .text_size(12)
                    .padding([3, 5])
                    .style(language_menu)
            )
            .center_x(Fill),
            tool(
                swap,
                l("Swap languages", "交换翻译语言"),
                (typed || app.preferences.source != "auto").then_some(Message::Swap)
            ),
            container(
                pick_list(app.target_languages.as_slice(), target, Message::Target)
                    .width(Fill)
                    .text_size(12)
                    .padding([3, 5])
                    .style(language_menu)
            )
            .center_x(Fill)
        ]
        .align_y(Alignment::Center),
    )
    .padding([7, 5])
    .style(header);
    use easydict_platform::QuickLink;
    let tools = row![
        space().width(if cfg!(target_os = "macos") { 68 } else { 0 }),
        tool(
            if app.pinned { &PINNED } else { &PIN },
            l("Pin window", "窗口置顶"),
            Some(Message::Pin)
        ),
        space::horizontal(),
        tool(
            &EUDIC,
            l("Open in Eudic", "在欧路词典中打开"),
            Some(Message::Link(QuickLink::Eudic))
        ),
    ];
    #[cfg(target_os = "macos")]
    let tools = tools.push(tool(
        &ICON_APPLEDICTIONARY,
        l("Open in Dictionary", "在系统词典中打开"),
        Some(Message::Link(QuickLink::Dictionary)),
    ));
    let tools = tools
        .push(tool(
            &BROWSER,
            l("Search in browser", "在浏览器中搜索"),
            Some(Message::Link(QuickLink::Search)),
        ))
        .push(if app.actions_open {
            Ui::from(
                button(image(SETTINGS.clone()).width(15).height(15))
                    .padding([3, 4])
                    .style(button::text)
                    .on_press(Message::Actions),
            )
        } else {
            tool(
                &SETTINGS,
                l("Quick actions", "快捷操作"),
                Some(Message::Actions),
            )
        })
        .align_y(Alignment::Center)
        .spacing(5);
    let mut content = column![box_view, languages].spacing(7).padding([4, 10]);
    if let Some(notice) = &app.notice {
        content = content.push(text(notice).size(13));
    }
    if app.cards.is_empty() {
        for s in app.active_services() {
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
        for (i, card) in app.cards.iter().enumerate() {
            content = content.push(result(app, i, card));
        }
    }
    let page = column![
        iced::widget::mouse_area(container(tools).height(29).center_y(29).padding([0, 8]))
            .on_press(Message::Drag),
        scrollable(
            iced::widget::sensor(content)
                .on_show(Message::ContentHeight)
                .on_resize(Message::ContentHeight)
        )
        .height(Fill)
    ];
    if !app.actions_open {
        return page.into();
    }
    let action = |label, msg| {
        button(text(label).size(13))
            .width(Fill)
            .padding([7, 10])
            .on_press(msg)
            .style(button::text)
    };
    let menu = container(column![
        action(l("Translate selection", "划词翻译"), Message::Selection),
        action(l("Screenshot OCR", "截图 OCR"), Message::Capture),
        action(l("Open image…", "打开图片…"), Message::PickImage),
        action(l("Preferences…", "设置…"), Message::OpenPreferences),
        action(l("Quit", "退出 Easydict"), Message::Quit),
    ])
    .width(172)
    .padding(5)
    .style(|theme| container::Style {
        border: Border {
            color: original_color(theme, 0xc2c2c5, 0x646468),
            width: 1.,
            radius: 8.into(),
        },
        ..surface(theme, 0xf9f9fa, 0x37373a)
    });
    iced::widget::stack![
        page,
        iced::widget::mouse_area(space().width(Fill).height(Fill)).on_press(Message::Actions),
        container(iced::widget::opaque(menu))
            .padding([30, 8])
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

fn result<'a>(app: &'a App, i: usize, card: &'a Card) -> Ui<'a> {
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
    .style(button::text);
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
                definition(s, card.dictionary.as_ref()),
                column(card.media.illustrations.iter().map(|handle| {
                    image(handle.clone())
                        .content_fit(iced::ContentFit::ScaleDown)
                        .into()
                })),
                row(card
                    .media
                    .links
                    .iter()
                    .map(|word| subtle(word, Some(Message::EntryLink(word.clone())))))
                .wrap(),
                row![
                    tool(
                        if app.is_dark() { &AUDIO_DARK } else { &AUDIO },
                        l("Speak", "朗读"),
                        Some(Message::Speak(
                            s.clone(),
                            app.request
                                .as_ref()
                                .map_or_else(String::new, |q| q.target.clone())
                        ))
                    ),
                    tool(
                        if app.is_dark() { &COPY_DARK } else { &COPY },
                        l("Copy", "拷贝文本"),
                        Some(Message::Copy(s.clone()))
                    ),
                    glyph(
                        "☆",
                        l("Favorite", "收藏"),
                        (!app
                            .records
                            .favorites
                            .iter()
                            .any(|r| app.request.as_ref().is_some_and(|q| q.text == r.text)))
                        .then_some(Message::Favorite(i))
                    ),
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
    entry: Option<&'a easydict_services::DictionaryEntry>,
) -> Ui<'a> {
    let Some(entry) = entry else {
        return text(text_value).size(14).into();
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
    if entry.parts.is_empty() {
        content = content.push(text(text_value).size(14));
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
            .size(14),
        );
    }
    for exchange in &entry.exchanges {
        content = content
            .push(text(format!("{}  {}", exchange.name, exchange.words.join(" / "))).size(12));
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
fn preferences(app: &App) -> Ui<'_> {
    let (p, keys) = app
        .editing
        .as_ref()
        .expect("preferences are only shown while editing");
    let l = |en, zh| app.label(en, zh);
    let toggle = |s: Service, checked| {
        checkbox(checked)
            .label(s.name().to_owned())
            .on_toggle(move |v| Message::Enable(s.clone(), v))
    };
    let mut contents = column![
        toggle(Service::Google, p.google),
        toggle(Service::Youdao, p.youdao)
    ]
    .spacing(9);
    #[cfg(target_os = "macos")]
    {
        contents = contents
            .push(toggle(Service::AppleDictionary, p.system_dictionary))
            .push(toggle(Service::AppleTranslation, p.apple_translation));
    }
    contents = contents.push(toggle(Service::Ollama, p.ollama));
    if p.ollama {
        contents = contents
            .push(text(l("Server URL", "服务器地址")).size(12))
            .push(text_input("http://localhost:11434", &p.ollama_url).on_input(Message::OllamaUrl))
            .push(text(l("Model", "模型")).size(12))
            .push(text_input("llama3.2", &p.ollama_model).on_input(Message::OllamaModel));
    }
    contents = contents.push(toggle(Service::OpenAi, p.openai));
    if p.openai {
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
    if p.openai {
        contents = contents.push(key_buttons(app, Slot::OpenAi, !keys.openai.is_empty()));
    }
    contents = contents.push(toggle(Service::DeepL, p.deepl));
    if p.deepl {
        contents = contents.push(text(l("API key", "API 密钥")).size(12)).push(
            text_input("DeepL API key", &keys.deepl)
                .secure(true)
                .on_input(|v| Message::DeepLKey(Secret(v))),
        );
    }
    if p.deepl {
        contents = contents.push(key_buttons(app, Slot::DeepL, !keys.deepl.is_empty()));
    }
    for (i, profile) in PROFILES.iter().enumerate() {
        let config = p.profiles.get(profile.id);
        let enabled = config.is_some_and(|c| c.enabled);
        contents = contents.push(toggle(Service::Named(i), enabled));
        if !enabled {
            continue;
        }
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
    contents = contents.push(text(l("Dictionaries", "词典")).size(19));
    for (i, path) in p.dictionaries.iter().enumerate() {
        let path_label = path.to_string_lossy().into_owned();
        contents = contents.push(
            row![
                checkbox(!p.disabled_dictionaries.contains(path))
                    .on_toggle(move |enabled| Message::EnableDictionary(path.clone(), enabled)),
                text(path_label).size(13).width(Fill),
                subtle("↑", i.checked_sub(1).map(|j| Message::MoveDictionary(i, j))),
                subtle(
                    "↓",
                    (i + 1 < p.dictionaries.len()).then_some(Message::MoveDictionary(i, i + 1))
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
            .style(button::secondary),
    );
    if app.section == Section::Anki {
        let config = &p.anki;
        contents = column![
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
    }
    if app.section == Section::General {
        contents = column![
            row![
                text(l("Appearance", "外观")).width(Fill),
                subtle(
                    l("System", "跟随系统"),
                    p.dark_mode.is_some().then_some(Message::Appearance(None))
                ),
                subtle(
                    l("Light", "浅色"),
                    (p.dark_mode != Some(false)).then_some(Message::Appearance(Some(false)))
                ),
                subtle(
                    l("Dark", "深色"),
                    (p.dark_mode != Some(true)).then_some(Message::Appearance(Some(true)))
                ),
            ]
            .align_y(Alignment::Center),
            checkbox(p.chinese)
                .label("简体中文")
                .on_toggle(Message::Chinese),
            checkbox(p.selection_icon)
                .label(l(
                    "Show a lookup icon after selecting text (macOS, Windows, X11)",
                    "选中文字后显示划词图标（macOS、Windows、X11）"
                ))
                .on_toggle(Message::SelectionIcon),
            checkbox(p.history_enabled)
                .label(l("Save query history", "保存查询历史"))
                .on_toggle(Message::HistoryEnabled),
            text(l("Vocabulary notebook", "生词本")).size(18),
            button(text(l("Choose notebook folder…", "选择生词本目录…")).size(13))
                .on_press(Message::ChooseNotebook)
                .style(button::secondary)
        ]
        .spacing(10);
        contents = contents.push(
            checkbox(p.http_enabled)
                .label(l("Local HTTP server", "本地 HTTP 服务"))
                .on_toggle(Message::HttpEnabled),
        );
        let primary = app.languages.iter().find(|l| l.code == p.primary).copied();
        let secondary = app
            .languages
            .iter()
            .find(|l| l.code == p.secondary)
            .copied();
        contents = contents
            .push(
                row![
                    text(l("First language", "第一语言")).width(Fill),
                    pick_list(app.languages.as_slice(), primary, Message::Primary)
                ]
                .align_y(Alignment::Center),
            )
            .push(
                row![
                    text(l("Second language", "第二语言")).width(Fill),
                    pick_list(app.languages.as_slice(), secondary, Message::Secondary)
                ]
                .align_y(Alignment::Center),
            );
        if p.http_enabled {
            contents = contents
                .push(text(l("Loopback port", "本机端口")).size(12))
                .push(text_input("8080", &p.http_port).on_input(Message::HttpPort));
            if !app.listener_status.is_empty() {
                contents = contents.push(text(&app.listener_status).size(12));
            }
        }
        if let Some(dir) = &p.notebook {
            contents = contents.push(row![
                text(dir.to_string_lossy().into_owned())
                    .size(12)
                    .width(Fill),
                subtle(l("Disable", "停用"), Some(Message::DisableNotebook))
            ]);
        }
        contents = contents
            .push(text(l("Global shortcuts", "全局快捷键")).size(19))
            .push(
                text(l(
                    "Alt+A   Input     Alt+D   Selection     Alt+S   Screenshot",
                    "Alt+A   输入翻译    Alt+D   划词翻译    Alt+S   截图翻译",
                ))
                .size(13),
            );
        for e in &app.shortcuts.unavailable {
            contents = contents.push(text(e).size(12));
        }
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
        for r in records {
            let head = button(text(&r.text).size(15))
                .on_press(Message::OpenRecord(r.clone()))
                .style(button::text);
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
    if let Some(e) = &app.notice {
        contents = contents.push(text(e).size(13));
    }
    let footer = row![
        space::horizontal(),
        button(text(l("Cancel", "取消")))
            .on_press(Message::ClosePreferences)
            .style(button::secondary),
        button(text(l("Save", "保存"))).on_press(Message::SavePreferences)
    ]
    .spacing(7);
    let mut tabs = row![space().width(if cfg!(target_os = "macos") { 60 } else { 0 })].spacing(6);
    for (section, name) in [
        (Section::General, l("General", "通用")),
        (Section::Services, l("Services", "服务")),
        (Section::Records, l("Favorites & History", "收藏与历史")),
        (Section::Anki, "Anki"),
    ] {
        let tab = button(text(name).size(13))
            .on_press(Message::Section(section))
            .padding([5, 10])
            .style(if section == app.section {
                button::primary
            } else {
                button::secondary
            });
        tabs = tabs.push(tab);
    }
    column![
        container(tabs).padding(9),
        scrollable(contents.width(Fill).padding(12))
            .width(Fill)
            .height(Fill),
        container(footer).padding(10)
    ]
    .into()
}
