mod components;
pub(crate) mod icons;
use components::*;
use icons::*;
pub(crate) mod actions;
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
use transio_platform::SelectionError;
use transio_services::PROFILES;

pub(super) const TITLE_HEIGHT: f32 = 38.;

type Ui<'a> = Element<'a, Message, Theme>;

fn scrollable<'a>(content: impl Into<Ui<'a>>) -> iced::widget::Scrollable<'a, Message, Theme> {
    use iced::widget::scrollable::{Direction, Scrollbar};
    iced::widget::scrollable(content).direction(Direction::Vertical(Scrollbar::hidden()))
}

use theme::card as panel;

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

// Only localized language names and their automatic variants reach this
// cache. No query text is stored or shaped again during a window resize.
fn language_width(value: &str, size: u8) -> f32 {
    use std::{cell::RefCell, collections::HashMap};
    thread_local! {
        static WIDTHS: RefCell<HashMap<(String, u8), f32>> = RefCell::default();
    }
    WIDTHS.with_borrow_mut(|cache| {
        *cache.entry((value.to_owned(), size)).or_insert_with(|| {
            use iced::advanced::text::{self, Paragraph};
            <iced::Renderer as text::Renderer>::Paragraph::with_text(text::Text {
                content: value,
                bounds: iced::Size::INFINITE,
                size: iced::Pixels(f32::from(size)),
                font: STRONG,
                line_height: text::LineHeight::default(),
                align_x: text::Alignment::Default,
                align_y: iced::alignment::Vertical::Center,
                shaping: text::Shaping::Advanced,
                wrapping: text::Wrapping::None,
            })
            .min_width()
            .ceil()
        })
    })
}

fn fit_language<'a>(name: &'a str, automatic: Option<&'a str>, available: f32) -> (&'a str, u8) {
    if let Some(label) = automatic.filter(|s| language_width(s, 13) <= available) {
        return (label, 13);
    }
    let size = [13, 12]
        .into_iter()
        .find(|&size| language_width(name, size) <= available)
        .unwrap_or(11);
    (name, size)
}

fn language_picker<'a>(
    app: &'a App,
    choices: &'a [crate::Language],
    selected: Option<crate::Language>,
    resolved: Option<&'a str>,
    auto_label: &'static str,
    change: impl Fn(crate::Language) -> Message + 'a,
) -> Ui<'a> {
    let control = pick_list(choices, selected, change)
        .handle(pick_list::Handle::None)
        .width(Fill)
        .text_size(13)
        .padding([7, 4])
        .menu_height(183)
        .style(|theme, status| pick_list::Style {
            text_color: Color::TRANSPARENT,
            ..language_menu(theme, status)
        });
    let name = resolved.unwrap_or_else(|| selected.map_or("", |v| v.name));
    let automatic = resolved.map(|value| format!("{value} · {auto_label}"));
    let label = iced::widget::responsive(move |bounds| {
        const GAP: f32 = 5.;
        // Keep the chevron visible. Drop only the redundant auto suffix
        // before reducing type or allowing a second line for a long name.
        let available = (bounds.width - CHEVRON_SIZE - GAP - 2.).max(1.);
        let (display, size) = fit_language(name, automatic.as_deref(), available);
        let line_height = if size == 11 { 14. } else { 18. };
        let label = row![
            container(
                text(display.to_owned())
                    .font(STRONG)
                    .size(f32::from(size))
                    .line_height(text::LineHeight::Absolute(iced::Pixels(line_height)))
                    .wrapping(text::Wrapping::WordOrGlyph)
                    .center()
            )
            .max_width(available),
            chevron(app, true)
        ]
        .spacing(GAP)
        .align_y(Alignment::Center);
        container(label).center(Fill).into()
    });
    iced::widget::stack![control, label].into()
}

fn profile_title(app: &App, profile: &transio_services::ServiceProfile) -> &'static str {
    match profile.id {
        "MiMo" => app.label("Xiaomi MiMo", "小米 MiMo"),
        "Qwen" => app.label("Qwen", "通义千问"),
        "CustomModel" => app.label("Custom model", "自定义模型"),
        "Zhipu" => app.label("Zhipu", "智谱 GLM"),
        _ => profile.name,
    }
}

fn service_title<'a>(app: &App, service: &'a Service) -> &'a str {
    if app.preferences.chinese {
        match service {
            Service::Named(i) => profile_title(app, &PROFILES[*i]),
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
    if app.studio.owns(id) {
        return app
            .studio
            .view(
                id,
                &app.preferences.capture,
                app.preferences.chinese,
                app.is_dark(),
            )
            .map(Message::Studio);
    }
    if app.preview.id == Some(id) {
        return preview::view(app);
    }
    if app.settings_id == Some(id) && app.editing.is_some() {
        return iced::widget::responsive(move |size| preferences(app, size.width >= 840.)).into();
    }
    if let Some(pane) = app.pane(id) {
        return query(app, pane).map(move |msg| Message::In(id, Box::new(msg)));
    }
    if app.icon.as_ref().is_some_and(|i| i.0 == id) {
        use crate::selection::{ICON_PADDING, ICON_SIZE};
        return button(image(APP_ICON.clone()).width(ICON_SIZE).height(ICON_SIZE))
            .padding(ICON_PADDING)
            .style(theme::quiet)
            .on_press(Message::QuerySelection(id))
            .into();
    }
    space().into()
}

fn selection_notice<'a>(app: &App, error: &'a SelectionError) -> Ui<'a> {
    let l = |en, zh| app.label(en, zh);
    let message = match error {
        SelectionError::AccessibilityRequired => l(
            "Allow Accessibility for Transio. If it’s already on, choose Reauthorize.",
            "请为 Transio 开启辅助功能。若已开启，请点「重新授权」。",
        ),
        SelectionError::Blocked => l(
            "Selection is disabled in this app.",
            "已在此应用中停用划词翻译。",
        ),
        SelectionError::SecureField => l(
            "Transio can’t read text in a secure field.",
            "无法读取安全输入框中的文字。",
        ),
        SelectionError::NoSelection => l(
            "Select text in another app, then try again.",
            "请先在其他应用中选中文字，再试一次。",
        ),
        SelectionError::ReadOnly => l("This selection is read-only.", "所选文字无法编辑。"),
        SelectionError::EmptyReplacement => l(
            "The result was empty. No text was replaced.",
            "返回内容为空，未替换原文。",
        ),
        SelectionError::SelectionChanged => l(
            "The selection changed. Select the text again and retry.",
            "选区已变化，请重新选中文字后再试。",
        ),
        SelectionError::Other(message) => message,
    };
    #[cfg(target_os = "macos")]
    if *error == SelectionError::AccessibilityRequired {
        let settings = button(text(l("Settings…", "打开系统设置…")).size(13).font(STRONG))
            .style(theme::selected)
            .padding([6, 11])
            .on_press(Message::PrivacyPanel(crate::PrivacyPanel::Accessibility));
        let actions = row![
            space::horizontal(),
            subtle(l("Not Now", "稍后"), Some(Message::DismissSelectionError)),
            subtle(
                l("Reauthorize…", "重新授权…"),
                Some(Message::RepairAccessibility)
            ),
            settings
        ]
        .align_y(Alignment::Center)
        .spacing(6);
        return section_card(column![reading_text(message, 13), actions].spacing(7))
            .padding([10, 12])
            .into();
    }
    reading_text(message, 13).style(theme::caption).into()
}

fn screenshot_progress<'a>(app: &App, pane: &Pane, preview: Option<&image::Handle>) -> Ui<'a> {
    let tools = row![
        pin_button(app, pane.pinned, Message::Pin),
        space::horizontal()
    ];
    let mut body = column![].spacing(12).align_x(Alignment::Center);
    if let Some(handle) = preview {
        body = body.push(
            container(
                image(handle.clone())
                    .width(Fill)
                    .height(Fill)
                    .content_fit(iced::ContentFit::Contain),
            )
            .max_height(130),
        );
    }
    body = body.push(
        text(app.label("Recognizing screenshot…", "正在识别截图…"))
            .font(STRONG)
            .size(15),
    );
    column![
        title_strip(
            app,
            container(tools).padding(iced::Padding::default().left(app.title_bar.leading)),
            TITLE_HEIGHT,
            Message::Drag,
        ),
        container(section_card(body.width(Fill)).padding(12))
            .padding([5, 12])
            .center_y(Fill)
    ]
    .into()
}

fn query<'a>(app: &'a App, pane: &'a Pane) -> Ui<'a> {
    if let Some(progress) = pane.active_screenshot() {
        return screenshot_progress(app, pane, progress.thumbnail.as_ref());
    }
    let l = |en, zh| app.label(en, zh);
    let input = pane.view_input();
    let trimmed = input.trim();
    let typed = !trimmed.is_empty();
    let current = pane.request.as_ref().filter(|q| q.text == trimmed);
    let resolve = |code: &str| {
        app.languages
            .iter()
            .find(|v| v.code == code)
            .map(|v| v.name)
    };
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
    let languages = row![
        language_picker(
            app,
            &app.source_languages,
            source,
            current
                .filter(|_| pane.source == "auto")
                .and_then(|q| resolve(&q.source)),
            l("Auto", "自动"),
            Message::Source
        ),
        swap_button(app, typed || pane.source != "auto"),
        language_picker(
            app,
            &app.target_languages,
            target,
            current
                .filter(|_| pane.target == "auto")
                .and_then(|q| resolve(&q.target)),
            l("Auto", "自动"),
            Message::Target
        )
    ]
    .spacing(4)
    .align_y(Alignment::Center);

    let mut content = column![].spacing(9).padding([5, 12]);
    if pane.show_input {
        let editor = text_editor(&pane.editor)
            .id(pane.input_id())
            .size(16)
            .padding([9, 8])
            .height((80.0 + pane.editor.line_count().saturating_sub(3) as f32 * 21.).min(195.))
            .wrapping(text::Wrapping::WordOrGlyph)
            .placeholder(if pane.composing {
                ""
            } else {
                l("Type or paste text to translate", "输入或粘贴要翻译的文本")
            })
            .on_action(Message::Edit)
            .key_binding(move |event| {
                if pane.actions_open
                    && matches!(
                        event.key,
                        keyboard::Key::Named(
                            keyboard::key::Named::ArrowUp
                                | keyboard::key::Named::ArrowDown
                                | keyboard::key::Named::Enter
                        )
                    )
                {
                    return None;
                }
                editor_key(event)
            })
            .style(|t: &Theme, status| {
                let mut s = text_editor::default(t, status);
                s.border = Border::default().rounded(theme::CONTROL);
                if matches!(status, text_editor::Status::Focused { .. }) {
                    s.border = s
                        .border
                        .width(if t.high_contrast { 2. } else { 1.5 })
                        .color(theme::link(t).scale_alpha(if t.high_contrast { 1. } else { 0.72 }));
                }
                s.value = theme::ink(t);
                s.placeholder = theme::muted(t);
                s.background = theme::paper(t).into();
                s
            });
        let mut actions = row![].spacing(3).align_y(Alignment::Center);
        if typed {
            actions = actions
                .push(speak_button(app, Message::SpeakInput))
                .push(copy_button(app, pane, None));
        } else {
            actions = actions.push(
                button(text(l("Paste", "粘贴")).size(13).font(STRONG))
                    .style(theme::quiet)
                    .padding([7, 10])
                    .on_press(Message::Paste),
            );
        }
        actions = actions
            .push(space::horizontal())
            .push((!input.is_empty() || !pane.cards.is_empty()).then(|| clear_button(app)))
            .push(primary_action(l("Query", "查询"), typed.then_some(Message::Submit)).height(26));
        let mut input_box = column![].spacing(7);
        if pane.show_languages {
            input_box = input_box.push(languages);
        }
        input_box = input_box.push(editor).push(actions);
        content = content.push(section_card(input_box).padding(9));
    } else {
        if typed {
            content = content.push(
                row![
                    text(input)
                        .size(16)
                        .font(STRONG)
                        .width(Fill)
                        .wrapping(text::Wrapping::WordOrGlyph),
                    copy_button(app, pane, None)
                ]
                .align_y(Alignment::Center),
            );
        }
        if pane.show_languages {
            content = content.push(section_card(languages).padding(6));
        }
    }
    let tools = row![
        pin_button(app, pane.pinned, Message::Pin),
        space::horizontal(),
        O::BrowserSearch
            .enabled(&app.preferences)
            .then(|| search_button(app)),
    ]
    .push((pane.kind != WindowKind::Main).then(|| {
        symbol(
            app,
            if pane.show_input {
                Symbol::Up
            } else {
                Symbol::Down
            },
            if pane.show_input {
                l("Hide input", "隐藏输入框")
            } else {
                l("Show input", "显示输入框")
            },
            Some(Message::ToggleInput),
        )
    }))
    .push(O::ActionLink.enabled(&app.preferences).then(|| {
        symbol(
            app,
            Symbol::Actions,
            if cfg!(target_os = "macos") {
                l("Quick actions  ⌘/", "快捷操作  ⌘/")
            } else {
                l("Quick actions  Ctrl+/", "快捷操作  Ctrl+/")
            },
            Some(Message::Actions),
        )
    }))
    .align_y(Alignment::Center)
    .spacing(2);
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
    if pane.empty_clipboard && pane.show_input {
        content = content.push(
            text(l("No text on the clipboard.", "剪贴板中没有可粘贴的文字。"))
                .size(13)
                .style(theme::caption),
        );
    }
    if let Some(notice) = &pane.notice {
        content = content.push(text(notice).size(13).wrapping(text::Wrapping::WordOrGlyph));
    }
    if let Some(error) = &pane.selection_error {
        content = content.push(selection_notice(app, error));
    }
    if pane.cards.is_empty() && pane.detecting.is_none() {
        let services = App::services_for(&app.preferences, pane.kind);
        let mut summary = row![].spacing(7).align_y(Alignment::Center);
        for s in services.iter().take(3) {
            summary = summary.push(icon(app, s));
        }
        let title = match services.len() {
            0 => l("Add a translation service", "添加翻译服务").to_owned(),
            1 => service_title(app, &services[0]).to_owned(),
            n => format!("{n} {}", l("services enabled", "项服务已启用")),
        };
        summary = summary
            .push(text(title).size(13).width(Fill))
            .push(container(chevron(app, false)).center_y(25));
        content = content.push(section_card(
            button(summary)
                .width(Fill)
                .padding([10, 12])
                .style(theme::quiet)
                .on_press(Message::ManageServices),
        ));
        if pane.show_input
            && !typed
            && !pane.empty_clipboard
            && pane.notice.is_none()
            && pane.selection_error.is_none()
        {
            content = content.push(
                text(l(
                    "Enter to query  ·  Shift + Enter for a new line",
                    "按 Enter 查询，Shift + Enter 换行",
                ))
                .size(12)
                .width(Fill)
                .center()
                .style(theme::caption),
            );
        }
    } else {
        if (current.is_none() || pane.selection_error.is_some()) && !pane.cards.is_empty() {
            content = content.push(
                text(l("Previous results", "上次翻译结果"))
                    .size(12)
                    .style(theme::caption),
            );
        }
        for (i, card) in pane.cards.iter().enumerate() {
            content = content.push(result(app, pane, i, card));
        }
    }
    let page = column![
        title_strip(
            app,
            container(tools).padding(
                iced::Padding::default()
                    .left(app.title_bar.leading)
                    .right(8)
            ),
            TITLE_HEIGHT,
            Message::Drag
        ),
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
    let menu = actions::menu(app, pane);
    iced::widget::stack![
        page,
        iced::widget::mouse_area(space().width(Fill).height(Fill)).on_press(Message::Actions),
        container(iced::widget::opaque(menu))
            .padding(iced::Padding {
                top: TITLE_HEIGHT,
                right: 8.,
                bottom: 6.,
                left: 8.
            })
            .align_right(Fill),
    ]
    .into()
}

fn result<'a>(app: &'a App, pane: &'a Pane, i: usize, card: &'a Card) -> Ui<'a> {
    let l = |en, zh| app.label(en, zh);
    let heading = button(
        row![
            icon(app, &card.service),
            text(service_title(app, &card.service))
                .font(STRONG)
                .size(14)
                .width(Fill)
                .wrapping(text::Wrapping::WordOrGlyph),
            card.model.as_ref().map(|m| text(m)
                .size(12)
                .width(Fill)
                .wrapping(text::Wrapping::WordOrGlyph)
                .style(theme::caption)),
            container(chevron(app, card.expanded)).center_y(21)
        ]
        .spacing(7)
        .align_y(Alignment::Center),
    )
    .on_press(Message::Toggle(i))
    .padding([6, 8])
    .width(Fill)
    .style(theme::quiet);
    let mut body = column![heading].spacing(3);
    if card.expanded {
        let panel: Ui = match &card.outcome {
            Outcome::Pending => row![
                reading_text(
                    if card.partial.is_empty() {
                        l("Looking up…", "查询中…")
                    } else {
                        &card.partial
                    },
                    app.preferences.font_size
                )
                .width(Fill),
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
                        iced::widget::lazy(
                            (card.token, app.preferences.font_size),
                            move |(_, size)| markdown::render(s, *size),
                        )
                        .into()
                    } else {
                        definition(s, card.dictionary.as_ref(), app.preferences.font_size)
                    }
                }),
                row![
                    speak_button(app, Message::SpeakResult(i)),
                    copy_button(app, pane, Some(i)),
                    if let Some(q) = &pane.request
                        && app.records.favorite(&q.text)
                    {
                        symbol(
                            app,
                            Symbol::Favorite,
                            l("Remove favorite", "取消收藏"),
                            Some(Message::DeleteRecord(false, q.text.clone())),
                        )
                    } else {
                        symbol(
                            app,
                            Symbol::Star,
                            l("Favorite", "收藏"),
                            Some(Message::Favorite(i)),
                        )
                    },
                    app.preferences.anki.enabled.then(|| subtle(
                        l("Add to Anki", "添加到 Anki"),
                        (!app.adding_note).then_some(Message::AddNote(i))
                    ))
                ]
            ]
            .spacing(5)
            .into(),
            Outcome::NotFound => text(l(
                "No entry found. Check the spelling or try another word.",
                "未找到词条，请检查拼写或换个词试试。",
            ))
            .size(13)
            .style(theme::caption)
            .wrapping(text::Wrapping::WordOrGlyph)
            .into(),
            Outcome::Error(s) => column![
                text(s)
                    .size(13)
                    .style(theme::warning)
                    .wrapping(text::Wrapping::WordOrGlyph),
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
        body = body.push(container(panel).width(Fill).padding([4, 9]));
    }
    section_card(body).padding([5, 6]).into()
}

fn definition<'a>(
    text_value: &'a str,
    entry: Option<&'a transio_services::DictionaryEntry>,
    size: u8,
) -> Ui<'a> {
    let Some(entry) = entry else {
        return reading_text(text_value, size).into();
    };
    let detail = size.saturating_sub(1).max(13).min(size);
    let mut content = column![].spacing(5);
    if !entry.phonetics.is_empty() {
        content = content.push(reading_text(
            entry
                .phonetics
                .iter()
                .map(|p| format!("{} /{}/", p.accent, p.value))
                .collect::<Vec<_>>()
                .join("    "),
            detail,
        ));
    }
    if entry.parts.is_empty()
        || entry
            .parts
            .iter()
            .flat_map(|p| &p.means)
            .all(|m| !text_value.contains(m))
    {
        content = content.push(reading_text(text_value, size));
    }
    for part in &entry.parts {
        content = content.push(reading_text(
            format!(
                "{} {}",
                part.part.as_deref().unwrap_or(""),
                part.means.join("；")
            )
            .trim()
            .to_owned(),
            size,
        ));
    }
    for exchange in &entry.exchanges {
        content = content.push(reading_text(
            format!("{}  {}", exchange.name, exchange.words.join(" / ")),
            detail,
        ));
    }
    for item in entry.simple_words.iter().take(4) {
        content = content.push(
            row![
                button(
                    reading_text(item.word.as_str(), detail).style(|t| text::Style {
                        color: Some(theme::link(t))
                    })
                )
                .style(theme::quiet)
                .padding([3, 5])
                .on_press(Message::EntryLink(item.word.clone())),
                reading_text(item.means.join("；"), detail)
            ]
            .align_y(Alignment::Center)
            .wrap(),
        )
    }
    for (heading, parts) in [
        ("≈", &entry.synonyms),
        ("≠", &entry.antonyms),
        ("·", &entry.collocation),
    ] {
        for part in parts.iter().take(3) {
            content = content.push(reading_text(
                format!(
                    "{heading} {} {}",
                    part.part.as_deref().unwrap_or(""),
                    part.means.join("；")
                ),
                detail,
            ));
        }
    }
    if let Some(value) = &entry.etymology {
        content = content.push(reading_text(value.as_str(), size))
    }
    if !entry.tags.is_empty() {
        content = content.push(reading_text(entry.tags.join("   "), detail).style(theme::caption));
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
    let buttons = row![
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
    .wrap();
    #[cfg(windows)]
    let buttons = column![
        buttons,
        text(l(
            "Saving settings stores keys in Windows Credential Manager. Transio loads them at startup.",
            "保存设置时，密钥会存入 Windows 凭据管理器，下次启动时自动读取。"
        ))
        .size(12)
        .style(theme::caption)
    ]
    .spacing(4);
    buttons.into()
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
fn preferences(app: &App, wide: bool) -> Ui<'_> {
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
                    text_input(crate::settings::OLLAMA_URL, &p.ollama_url)
                        .on_input(Message::OllamaUrl),
                )
                .push(text(l("Model", "模型")).size(12))
                .push(
                    text_input(transio_services::OLLAMA_MODEL, &p.ollama_model)
                        .on_input(Message::OllamaModel),
                );
        }
        if matches(&Service::OpenAi) {
            contents = contents
                .push(text(l("Chat completions URL", "聊天补全地址")).size(12))
                .push(
                    text_input(crate::settings::OPENAI_URL, &p.openai_url)
                        .on_input(Message::OpenAiUrl),
                )
                .push(text(l("Model", "模型")).size(12))
                .push(
                    text_input(transio_services::OPENAI_MODEL, &p.openai_model)
                        .on_input(Message::OpenAiModel),
                )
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
        if matches(&Service::Google) {
            contents = contents
                .push(text(l("Google Cloud Translation API key (required)", "Google Cloud Translation API 密钥（必填）")).size(12))
                .push(text_input("API Key", &keys.google).secure(true)
                    .on_input(|v| Message::GoogleKey(Secret(v))))
                .push(text(l("Enable Cloud Translation API (Basic v2) in your project. Translation and optional language detection use this key and may incur charges.", "请在项目中启用 Cloud Translation API（Basic v2）。翻译和可选的 Google 语种识别共用此密钥，可能产生费用。")).size(12).style(theme::caption))
                .push(key_buttons(app, Slot::Google, !keys.google.is_empty()));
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

            if profile.custom_endpoint() {
                contents = contents.push(text(l("OpenAI-compatible URL","OpenAI 兼容接口地址")).size(12))
                    .push(text_input("https://example.com/v1",config.map_or("", |c| c.account.as_str())).on_input(move |v| Message::ProfileAccount(i,v)))
                    .push(text(l("Enter the API base URL or full Chat Completions URL. Changing it clears the current key.","填写 API 基础地址或完整的聊天补全地址。更改地址会清空当前密钥。")).size(12).style(theme::caption));
            }
            if let Some(default) = profile.default_model {
                let default = if profile.custom_endpoint() {
                    l("Model ID", "模型 ID")
                } else {
                    default
                };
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
            if profile.needs_key || profile.custom_endpoint() {
                let key_title = if profile.needs_key {
                    l("API key", "API 密钥")
                } else {
                    l("API key (optional)", "API 密钥（可选）")
                };
                contents = contents.push(text(key_title).size(12)).push(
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
                                text(file.to_string()).size(11).style(theme::caption)
                            ]
                            .spacing(2)
                            .width(Fill),
                            container(text(path.to_string_lossy().into_owned()).size(12))
                                .padding(6)
                                .style(panel),
                            tooltip::Position::Top
                        ),
                        move_button(
                            app,
                            true,
                            i.checked_sub(1).map(|j| Message::MoveDictionary(i, j))
                        ),
                        move_button(
                            app,
                            false,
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
        let records = app.records.list(app.history_tab);
        let segment = |history, title| {
            button(container(text(title).size(13)).center_x(Fill))
                .padding([6, 10])
                .width(92)
                .style(if history == app.history_tab {
                    theme::selected
                } else {
                    theme::quiet
                })
                .on_press(Message::HistoryTab(history))
        };
        let selector = container(
            row![
                segment(false, l("Favorites", "收藏")),
                segment(true, l("History", "历史"))
            ]
            .spacing(2),
        )
        .style(panel)
        .padding(3);
        let search = text_input(
            l("Search text and translations", "搜索原文或译文"),
            &app.record_search,
        )
        .id("record-search")
        .size(13)
        .padding([8, 10])
        .on_input(Message::RecordSearch);
        let needle = app.record_search.trim().to_lowercase();
        let mut matches = records
            .iter()
            .filter(|r| {
                needle.is_empty()
                    || r.text.to_lowercase().contains(&needle)
                    || r.translation
                        .as_ref()
                        .is_some_and(|v| v.to_lowercase().contains(&needle))
            })
            .peekable();
        contents = column![
            row![selector, search]
                .spacing(12)
                .align_y(Alignment::Center),
            row![
                subtle(l("Import CSV…", "导入 CSV…"), Some(Message::ImportCsv)),
                subtle(
                    l("Export all…", "导出全部…"),
                    (!records.is_empty()).then_some(Message::ExportCsv)
                ),
                space::horizontal(),
                button(text(l("Clear all…", "清空全部…")).size(13))
                    .padding([6, 8])
                    .style(theme::destructive)
                    .on_press_maybe(
                        (!records.is_empty() && needle.is_empty()).then_some(Message::ClearRecords)
                    )
            ]
            .align_y(Alignment::Center)
        ]
        .spacing(12);
        if app.records.loading() {
            contents = contents.push(text(l("Loading…", "正在加载…")).style(theme::caption));
        } else if matches.peek().is_none() {
            let (title, hint) = if !needle.is_empty() {
                (
                    l("No matches", "没有匹配的记录"),
                    l(
                        "Try another word or clear the search.",
                        "请尝试其他关键词，或清除搜索。",
                    ),
                )
            } else if !app.history_tab {
                (
                    l("No favorites yet", "还没有收藏"),
                    l(
                        "Click the star on a translation to save it here.",
                        "点击翻译结果中的星标，即可在这里查看收藏。",
                    ),
                )
            } else if !app.preferences.history_enabled {
                (
                    l("History is off", "尚未开启历史记录"),
                    l(
                        "Enable local history in Privacy to keep your searches.",
                        "在“隐私”中开启历史记录，即可在本机保存查询。",
                    ),
                )
            } else {
                (
                    l("No history yet", "还没有历史记录"),
                    l(
                        "Your next search will appear here.",
                        "下次查询后，记录会显示在这里。",
                    ),
                )
            };
            let mut empty = column![
                text(title).font(STRONG).size(17),
                text(hint).size(13).style(theme::caption)
            ]
            .align_x(Alignment::Center)
            .spacing(8);
            if !needle.is_empty() {
                empty = empty.push(subtle(
                    l("Clear search", "清除搜索"),
                    Some(Message::RecordSearch(String::new())),
                ));
            } else if app.history_tab && !app.preferences.history_enabled {
                empty = empty.push(subtle(
                    l("Open Privacy", "打开隐私设置"),
                    Some(Message::Section(Section::Privacy)),
                ));
            }
            contents = contents.push(section_card(empty).center_x(Fill).padding([50, 16]));
        }
        for r in matches {
            let mut entry = column![
                text(&r.text)
                    .size(15)
                    .font(STRONG)
                    .wrapping(text::Wrapping::WordOrGlyph),
                text(format!("{} → {} · {}", r.source, r.target, r.timestamp))
                    .size(12)
                    .style(theme::caption)
            ]
            .spacing(5);
            if let Some(result) = &r.translation {
                entry = entry.push(text(result).size(14).wrapping(text::Wrapping::WordOrGlyph));
            }
            contents = contents.push(
                section_card(
                    row![
                        button(entry.width(Fill))
                            .width(Fill)
                            .padding(10)
                            .on_press_with(move || Message::OpenRecord(
                                r.text.clone(),
                                r.source.clone(),
                                r.target.clone()
                            ))
                            .style(theme::quiet),
                        button(text(l("Remove", "移除")).size(13))
                            .padding(8)
                            .style(theme::destructive)
                            .on_press_with(move || Message::DeleteRecord(
                                app.history_tab,
                                r.text.clone()
                            ))
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .padding(5),
            );
        }
    }

    frame(app, contents, wide)
}

#[cfg(test)]
mod tests {
    use super::{fit_language, language_width};

    #[test]
    fn keep_language_and_arrow_when_auto_suffix_does_not_fit() {
        let name = "Portuguese (Brazil)";
        let full = "Portuguese (Brazil) · Auto";
        let width = language_width(name, 13);
        assert_eq!(fit_language(name, Some(full), width), (name, 13));
        assert_eq!(
            fit_language(name, Some(full), language_width(full, 13)),
            (full, 13)
        );
        assert_eq!(fit_language(name, Some(full), 1.), (name, 11));
    }
}
