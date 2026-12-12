//! Shared surfaces, actions and typography across the desktop windows.
use super::*;

pub(super) const STRONG: iced::Font = iced::Font {
    weight: iced::font::Weight::Semibold,
    ..iced::Font::DEFAULT
};

/// Anchor controls to the window buttons and put surplus height below them.
/// The entire strip, including the gap, remains draggable.
pub(super) fn title_strip<'a>(
    app: &App,
    tools: impl Into<Ui<'a>>,
    height: f32,
    drag: Message,
) -> Ui<'a> {
    iced::widget::mouse_area(
        container(
            container(tools)
                .width(Fill)
                .center_y(app.title_bar.row_height),
        )
        .width(Fill)
        .height(height),
    )
    .on_press(drag)
    .into()
}

pub(super) fn section_card<'a>(
    content: impl Into<Ui<'a>>,
) -> iced::widget::Container<'a, Message, Theme> {
    container(content).width(Fill).style(theme::card)
}

pub(super) fn primary_action<'a>(
    label: &'a str,
    message: Option<Message>,
) -> iced::widget::Button<'a, Message, Theme> {
    button(container(text(label).font(STRONG).size(13)).center_y(Fill))
        .height(30)
        .padding([0, 17])
        .on_press_maybe(message)
}

pub(super) fn reading_text<'a>(
    value: impl Into<std::borrow::Cow<'a, str>>,
    size: u8,
) -> iced::widget::Text<'a, Theme> {
    let px = f32::from(size);
    text(value.into())
        .size(px)
        .line_height(text::LineHeight::Absolute(iced::Pixels(
            (px * 1.45).round(),
        )))
        .shaping(text::Shaping::Advanced)
        .wrapping(text::Wrapping::WordOrGlyph)
}

pub(super) fn subtle<'a>(label: &'a str, message: Option<Message>) -> Ui<'a> {
    button(text(label).size(12))
        .on_press_maybe(message)
        .style(theme::quiet)
        .padding([6, 7])
        .into()
}
