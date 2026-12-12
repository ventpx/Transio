use super::*;
use crate::preview::{Action, Pane};
use iced::widget::column;
use iced::widget::{PaneGrid, pane_grid, text_editor};

pub(super) fn view(app: &App) -> Ui<'_> {
    let p = &app.preview;
    let l = |en, zh| app.label(en, zh);
    let title = title_strip(
        app,
        iced::widget::stack![
            container(text(l("OCR Preview", "OCR 预览")).size(14).font(STRONG))
                .center_x(Fill)
                .center_y(app.title_bar.row_height),
            container(pin_button(app, p.pinned, Message::Preview(Action::Pin)))
                .padding(iced::Padding::default().left(app.title_bar.leading))
                .center_y(Fill),
        ],
        44.,
        Message::Preview(Action::Drag),
    );
    let panes = PaneGrid::new(&p.layout.0, |_, pane, _| {
        pane_grid::Content::new(match pane {
            Pane::Source => source(app),
            Pane::Bands => bands(app),
            Pane::Text => result(app),
        })
    })
    .spacing(10)
    .min_size(268)
    .on_resize(8, |e| Message::Preview(Action::Resize(e)));
    column![
        title,
        container(panes).padding(iced::Padding::new(12.).top(0))
    ]
    .into()
}

fn command(busy: bool, name: &str, action: Action) -> Ui<'_> {
    button(container(text(name).size(13)).center_y(30))
        .style(theme::secondary)
        .padding([0, 10])
        .on_press_maybe((!busy).then_some(Message::Preview(action)))
        .into()
}

fn source(app: &App) -> Ui<'_> {
    let p = &app.preview;
    let l = |en, zh| app.label(en, zh);
    let mut left = column![
        row![
            command(p.busy, l("Open image…", "打开图片…"), Action::Choose),
            command(p.busy, l("Screenshot", "截图"), Action::Capture),
            command(p.busy, l("Clipboard", "剪贴板"), Action::Clipboard),
        ]
        .spacing(6)
        .wrap()
    ]
    .spacing(12);
    if let Some(err) = &p.error {
        left = left.push(
            text(err)
                .size(13)
                .style(theme::warning)
                .wrapping(text::Wrapping::WordOrGlyph),
        )
    }
    if p.busy {
        left = left.push(text(l("Recognizing locally…", "正在本机识别…")).size(13));
    }
    if let Some(img) = &p.image {
        left = left.push(
            image::viewer(img.clone())
                .min_scale(0.5)
                .max_scale(10.)
                .width(Fill)
                .height(Fill)
                .content_fit(iced::ContentFit::Contain),
        );
    } else if !p.busy {
        left = left.push(
            container(
                column![
                    text(l("Drop an image here", "将图片拖到这里"))
                        .size(17)
                        .font(STRONG),
                    text(l(
                        "Text recognition runs on this device.",
                        "文字识别在本机完成。"
                    ))
                    .size(13)
                    .style(theme::caption)
                ]
                .align_x(Alignment::Center)
                .spacing(7),
            )
            .center(Fill),
        );
    }
    if let Some(doc) = &p.document {
        left = left.push(text(doc.page.engine).size(12).style(theme::caption));
    }
    if p.document.as_ref().is_some_and(|doc| doc.page.reflowed) {
        left = left.push(text(l("Vertical text reflowed", "竖排文字已按阅读顺序重排")).size(12));
    }

    section_card(left).padding(14).height(Fill).into()
}

fn bands(app: &App) -> Ui<'_> {
    let p = &app.preview;
    let l = |en, zh| app.label(en, zh);
    let mut middle =
        column![container(text(l("Reading Order", "阅读顺序")).size(16).font(STRONG)).center_y(30)]
            .spacing(12);
    if let Some(doc) = &p.document {
        let page = &doc.page;
        middle = middle.push(
            text(format!(
                "{} {}",
                page.bands.len(),
                l("bands detected", "个分区")
            ))
            .size(12),
        );
        let mut i = 0;
        for (band, sections) in page.bands.iter().enumerate() {
            let mut items =
                column![text(format!("{} {}", l("Band", "分区"), band + 1)).size(14)].spacing(7);
            for lines in sections {
                let content = lines
                    .iter()
                    .map(|line| line.text.as_str())
                    .collect::<Vec<_>>()
                    .join("\n");
                let highlight = p.selected == Some(i);
                let select = button(text(content).size(14).wrapping(text::Wrapping::WordOrGlyph))
                    .width(Fill)
                    .padding(9)
                    .style(if highlight {
                        theme::selected
                    } else {
                        theme::quiet
                    })
                    .on_press(Message::Preview(Action::Highlight(i)));
                items = items.push(select);
                i += 1;
            }
            middle = middle.push(container(items).padding(4).width(Fill));
        }
    } else {
        middle = middle.push(
            text(l(
                "Select a section to highlight it in the image and text.",
                "识别后，选择分区可在原图和合并文本中高亮对应内容。",
            ))
            .size(13)
            .style(theme::caption),
        );
    }
    section_card(scrollable(middle).height(Fill))
        .padding(14)
        .height(Fill)
        .into()
}

// An editor captures key presses before the application subscription.
fn preview_key(
    id: iced::window::Id,
    event: text_editor::KeyPress,
) -> Option<text_editor::Binding<Message>> {
    use text_editor::Binding;
    if matches!(event.status, text_editor::Status::Focused { .. }) {
        let message = if matches!(
            event.key.as_ref(),
            keyboard::Key::Named(keyboard::key::Named::Escape)
        ) {
            Some(Message::Escape)
        } else {
            crate::shortcuts::local(event.key.as_ref(), event.modifiers)
        };
        if let Some(
            msg @ (Message::Escape
            | Message::Submit
            | Message::Swap
            | Message::Pin
            | Message::HidePane
            | Message::CopyInput
            | Message::CopyFirst
            | Message::Number(_)),
        ) = message
        {
            return Some(Binding::Custom(Message::In(id, Box::new(msg))));
        }
    }
    match Binding::from_key_press(event)? {
        Binding::Paste
        | Binding::Cut
        | Binding::Insert(_)
        | Binding::Enter
        | Binding::Delete
        | Binding::Backspace => None,
        other => Some(other),
    }
}

fn result(app: &App) -> Ui<'_> {
    let p = &app.preview;
    let l = |en, zh| app.label(en, zh);
    let mut right = column![
        container(text(l("Recognized Text", "合并文本")).size(16).font(STRONG)).center_y(30)
    ]
    .spacing(12);
    if let Some(doc) = &p.document {
        let page = &doc.page;
        if page.text.trim().is_empty() {
            right = right.push(
                text(l(
                    "No text found. Try a clearer image.",
                    "未识别到文字，请尝试更清晰的图片。",
                ))
                .size(13)
                .style(theme::caption),
            );
        } else {
            right = right
                .push(
                    row![
                        command(
                            p.busy,
                            if p.selectable {
                                l("Bands", "分区")
                            } else {
                                l("Select", "选取")
                            },
                            Action::SelectText
                        ),
                        command(
                            p.busy,
                            if p.copied.is_some() {
                                l("Copied", "已复制")
                            } else {
                                l("Copy", "复制")
                            },
                            Action::Copy
                        ),
                        primary_action(
                            l("Translate", "翻译"),
                            (!p.busy).then_some(Message::Preview(Action::Translate))
                        )
                    ]
                    .spacing(6)
                    .wrap(),
                )
                .push(
                    container(if p.selectable {
                        Ui::from(
                            text_editor(&p.editor)
                                .id("ocr-selection")
                                .key_binding(move |event| preview_key(p.id?, event))
                                .on_action(|a| Message::Preview(Action::Select(a)))
                                .size(14)
                                .height(Fill)
                                .padding(6)
                                .style(|t: &Theme, status| text_editor::Style {
                                    background: Color::TRANSPARENT.into(),
                                    border: Border::default()
                                        .rounded(theme::CONTROL)
                                        .width(
                                            if matches!(status, text_editor::Status::Focused { .. })
                                            {
                                                1.5
                                            } else {
                                                0.
                                            },
                                        )
                                        .color(theme::link(t)),
                                    ..text_editor::default(t, status)
                                }),
                        )
                    } else {
                        Ui::from(scrollable(merged(page, p.selected)).height(Fill))
                    })
                    .width(Fill)
                    .padding(4),
                );
        }
    } else {
        right = right.push(
            text(l(
                "Copy the full text or select a passage to translate.",
                "识别后，可以复制全文，也可以选取一段文字翻译。",
            ))
            .size(13)
            .style(theme::caption),
        );
    }

    section_card(right).padding(14).height(Fill).into()
}

// Punctuation cleanup can change the OCR string. Color literal matches only,
// preserving the exact merged text and its original line breaks.
fn merged(page: &transio_platform::OcrPage, selected: Option<usize>) -> Ui<'_> {
    use iced::widget::{rich_text, span};
    let colors = [
        [0.13, 0.53, 1.0],
        [0.15, 0.73, 0.36],
        [1., 0.52, 0.12],
        [0.7, 0.38, 0.96],
    ];
    let mut rest = page.text.as_str();
    let mut spans = Vec::new();
    for (i, section) in page.bands.iter().flatten().enumerate() {
        let [r, g, b] = colors[i % colors.len()];
        let color = Color::from_rgba(r, g, b, if selected == Some(i) { 0.44 } else { 0.20 });
        for line in section {
            let phrase = line.text.trim();
            if phrase.is_empty() {
                continue;
            }
            if let Some((before, after)) = rest.split_once(phrase) {
                if !before.is_empty() {
                    spans.push(span::<usize, iced::Font>(before));
                }
                spans.push(span(phrase).background(color).link(i));
                rest = after;
            }
        }
    }
    if !rest.is_empty() {
        spans.push(span(rest));
    }
    rich_text(spans)
        .size(14)
        .width(Fill)
        .on_link_click(|i| Message::Preview(Action::Highlight(i)))
        .into()
}
