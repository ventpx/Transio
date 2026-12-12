use super::*;
use crate::preview::Action;
use iced::Length::FillPortion;
use iced::widget::column;

pub(super) fn view(app: &App) -> Ui<'_> {
    let p = &app.preview;
    let l = |en, zh| app.label(en, zh);
    let command = |name, action| {
        button(text(name).size(13))
            .style(button::secondary)
            .padding([6, 10])
            .on_press_maybe((!p.busy).then_some(Message::Preview(action)))
    };
    let title = iced::widget::mouse_area(
        container(
            row![
                space().width(72),
                tool(
                    if p.pinned { &PINNED } else { &PIN },
                    l("Pin", "置顶"),
                    Some(Message::Preview(Action::Pin))
                ),
                text("OCR Debug Preview").size(16).width(Fill).center(),
                space().width(95),
            ]
            .align_y(Alignment::Center),
        )
        .center_y(45)
        .width(Fill),
    )
    .on_press(Message::Preview(Action::Drag));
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
            image(img.clone())
                .width(Fill)
                .height(Fill)
                .content_fit(iced::ContentFit::Contain),
        );
    } else if !p.busy {
        left = left.push(
            container(text(l("Drop an image here", "拖入图片进行本机识别")).size(15)).center(Fill),
        );
    }
    let mut middle = column![text(l("OCR Band Analysis", "OCR 分区分析")).size(16)].spacing(12);
    let mut right = column![text(l("All Merged Text", "合并文本")).size(16)].spacing(12);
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
        if page.reflowed {
            left =
                left.push(text(l("Vertical text reflowed", "竖排文字已按阅读顺序重排")).size(12));
        }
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
                        button::primary
                    } else {
                        button::secondary
                    })
                    .on_press(Message::Preview(Action::Highlight(i)));
                items = items.push(select);
                i += 1;
            }
            middle = middle.push(container(items).style(header).padding(10).width(Fill));
        }
        right = right
            .push(
                row![
                    command(l("Copy", "复制"), Action::Copy),
                    button(text(l("Translate", "翻译")).size(13))
                        .padding([6, 10])
                        .on_press(Message::Window(WindowKind::Fixed, Some(page.text.clone())))
                ]
                .spacing(8),
            )
            .push(
                container(scrollable(merged(page, p.selected)).height(Fill))
                    .width(Fill)
                    .padding(14)
                    .style(|theme| surface(theme, 0xffffff, 0x202122)),
            );
    }
    column![
        title,
        row![
            container(left)
                .padding(14)
                .width(FillPortion(42))
                .height(Fill)
                .style(panel),
            container(scrollable(middle).height(Fill))
                .padding(14)
                .width(FillPortion(26))
                .height(Fill),
            container(right)
                .padding(14)
                .width(FillPortion(32))
                .height(Fill)
                .style(panel)
        ]
        .spacing(2)
        .height(Fill)
    ]
    .into()
}

// Punctuation cleanup can change the OCR string. Color literal matches only,
// preserving the exact merged text and its original line breaks.
fn merged(page: &easydict_platform::OcrPage, selected: Option<usize>) -> Ui<'_> {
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
