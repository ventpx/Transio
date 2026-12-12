use super::*;
use crate::preview::{Action, Pane};
use iced::widget::column;
use iced::widget::{PaneGrid, pane_grid, text_editor};

pub(super) fn view(app: &App) -> Ui<'_> {
    let p = &app.preview;
    let l = |en, zh| app.label(en, zh);
    let title = iced::widget::mouse_area(
        container(
            row![
                space().width(72),
                tool(
                    if p.pinned { &PINNED } else { &PIN },
                    l("Pin", "置顶"),
                    Some(Message::Preview(Action::Pin))
                ),
                text(l("OCR Preview", "OCR 预览"))
                    .size(16)
                    .width(Fill)
                    .center(),
                space().width(95),
            ]
            .align_y(Alignment::Center),
        )
        .center_y(45)
        .width(Fill),
    )
    .on_press(Message::Preview(Action::Drag));
    let panes = PaneGrid::new(&p.layout.0, |_, pane, _| {
        pane_grid::Content::new(match pane {
            Pane::Source => source(app),
            Pane::Bands => bands(app),
            Pane::Text => result(app),
        })
    })
    .spacing(2)
    .min_size(268)
    .on_resize(8, |e| Message::Preview(Action::Resize(e)));
    column![title, panes].into()
}

fn source(app: &App) -> Ui<'_> {
    let p = &app.preview;
    let l = |en, zh| app.label(en, zh);
    let command = |name, action| {
        button(text(name).size(13))
            .style(theme::secondary)
            .padding([6, 10])
            .on_press_maybe((!p.busy).then_some(Message::Preview(action)))
    };
    let mut left = column![
        row![
            command(l("Open image…", "打开图片…"), Action::Choose),
            command(l("Screenshot", "截图"), Action::Capture),
            command(l("Clipboard", "剪贴板"), Action::Clipboard),
        ]
        .spacing(9)
    ]
    .spacing(12);
    if let Some(err) = &p.error {
        left = left.push(text(err).size(13).color(Color::from_rgb8(225, 92, 75)))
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
            container(text(l("Drop an image here", "拖入图片进行本机识别")).size(15)).center(Fill),
        );
    }
    if let Some(doc) = &p.document {
        left = left.push(text(doc.page.engine).size(12));
    }
    if p.document.as_ref().is_some_and(|doc| doc.page.reflowed) {
        left = left.push(text(l("Vertical text reflowed", "竖排文字已按阅读顺序重排")).size(12));
    }

    container(left)
        .padding(14)
        .width(Fill)
        .height(Fill)
        .style(panel)
        .into()
}

fn bands(app: &App) -> Ui<'_> {
    let p = &app.preview;
    let l = |en, zh| app.label(en, zh);
    let mut middle = column![text(l("OCR Band Analysis", "OCR 分区分析")).size(16)].spacing(12);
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
                let select = button(text(content).size(14))
                    .width(Fill)
                    .padding(9)
                    .style(if highlight {
                        theme::primary
                    } else {
                        theme::secondary
                    })
                    .on_press(Message::Preview(Action::Highlight(i)));
                items = items.push(select);
                i += 1;
            }
            middle = middle.push(container(items).style(header).padding(10).width(Fill));
        }
    }
    container(scrollable(middle).height(Fill))
        .padding(14)
        .width(Fill)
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
    let command = |name, action| {
        button(text(name).size(13))
            .style(theme::secondary)
            .padding([6, 10])
            .on_press_maybe((!p.busy).then_some(Message::Preview(action)))
    };
    let mut right = column![text(l("All Merged Text", "合并文本")).size(16)].spacing(12);
    if let Some(doc) = &p.document {
        let page = &doc.page;
        right = right
            .push(
                row![
                    command(
                        if p.selectable {
                            l("Bands", "分区")
                        } else {
                            l("Select", "选取")
                        },
                        Action::SelectText
                    ),
                    command(l("Copy", "复制"), Action::Copy),
                    button(text(l("Translate", "翻译")).size(13))
                        .padding([6, 10])
                        .on_press_maybe((!p.busy).then_some(Message::Preview(Action::Translate)))
                ]
                .spacing(8),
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
                            .padding(0)
                            .style(|t: &Theme, status| text_editor::Style {
                                background: Color::TRANSPARENT.into(),
                                border: Border::default().rounded(theme::CONTROL),
                                ..text_editor::default(t, status)
                            }),
                    )
                } else {
                    Ui::from(scrollable(merged(page, p.selected)).height(Fill))
                })
                .width(Fill)
                .padding(14)
                .style(|theme| surface(theme, 0xffffff, 0x202122)),
            );
    }

    container(right)
        .padding(14)
        .width(Fill)
        .height(Fill)
        .style(panel)
        .into()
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
