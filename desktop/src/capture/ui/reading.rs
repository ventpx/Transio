use super::*;
use crate::capture::reader::{Command, Reader};
use iced::widget::{column, text_editor};

pub(super) fn lines(r: &Reader, (w, h): (u32, u32), scale: f32, pad: f32) -> Ui<'_> {
    let mut layer = stack![space().width(Fill).height(Fill)];
    if let Some(page) = r.page.as_ref().filter(|p| !p.reflowed) {
        let w = w as f32 * scale;
        let h = h as f32 * scale;
        for (i, line) in page.bands.iter().flatten().flatten().enumerate() {
            let selected = r.line == Some(i);
            let hit =
                button(space())
                    .width((w * line.width as f32).max(1.))
                    .height((h * line.height as f32).max(1.))
                    .padding(0)
                    .style(move |t: &Theme, status| {
                        let active = selected || matches!(status, button::Status::Hovered);
                        let accent = theme::link(t);
                        button::Style {
                            border: iced::Border::default()
                                .rounded(3)
                                .width(1.)
                                .color(accent.scale_alpha(if active { 0.85 } else { 0.4 })),
                            ..button::Style::default().with_background(
                                accent.scale_alpha(if active { 0.28 } else { 0.09 }),
                            )
                        }
                    })
                    .on_press(Action::Read(Command::Line(Some(i))));
            layer = layer.push(
                pin(hit)
                    .x(pad * scale + w * line.x as f32)
                    .y(pad * scale + h * (1. - line.y - line.height) as f32),
            );
        }
    }
    layer.into()
}

fn position(size: Size, art: Rectangle, at: Point) -> Rectangle {
    let width = 390_f32.min(size.width - 2. * GAP);
    let above = at.y - 2. * GAP;
    let below = size.height - at.y - BAR_HEIGHT - 2. * GAP;
    let height = 226_f32.min(above.max(below));
    let max_x = size.width - width - GAP;
    let right = art.x + art.width + GAP;
    let left = art.x - width - GAP;
    let (x, y) = if right <= max_x {
        (right, art.y)
    } else if left >= GAP {
        (left, art.y)
    } else if below >= height && at.y >= art.y {
        (art.x + art.width - width, at.y + BAR_HEIGHT + GAP)
    } else if art.y >= height + 2. * GAP {
        (art.x + art.width - width, art.y - height - GAP)
    } else {
        (art.x + art.width - width, art.y + GAP)
    };
    let y = if above >= height && (y <= at.y || below < height) {
        y.min(at.y - height - GAP)
    } else {
        y.max(at.y + BAR_HEIGHT + GAP)
    };
    Rectangle {
        x: x.clamp(GAP, max_x),
        y: y.clamp(GAP, size.height - height - GAP),
        width,
        height,
    }
}

pub(super) fn panel(r: &Reader, lang: Language, size: Size, art: Rectangle, at: Point) -> Ui<'_> {
    let l = |en, zh| lang.l(en, zh);
    let rect = position(size, art, at);
    let mut header = bar()
        .push(control(
            l("Original", "原文"),
            Action::Read(Command::Original),
            !r.translated,
        ))
        .push(control(
            l("Translate", "翻译"),
            Action::Read(Command::Translate),
            r.translated,
        ));
    if r.line.is_some() && !r.translated {
        header = header.push(control(
            l("All text", "显示全文"),
            Action::Read(Command::Line(None)),
            false,
        ));
    }
    header = header.push(space().width(Fill)).push(control(
        l("Close", "关闭"),
        Action::Read(Command::Close),
        false,
    ));

    let mut panel = column![header].spacing(9);
    if r.pending() {
        let status = if r.page.is_none() {
            l("Recognizing on this device…", "正在本机识别文字…").to_owned()
        } else {
            format!("{}  {}", r.service, l("Translating…", "正在翻译…"))
        };
        panel = panel.push(container(text(status).size(14).style(theme::caption)).center(Fill));
    } else if let Some(e) = &r.error {
        panel = panel
            .push(scrollable(text(e).size(14).style(theme::warning)).height(Fill))
            .push(control(
                l("Try again", "重试"),
                Action::Read(if r.translated {
                    Command::Translate
                } else {
                    Command::Original
                }),
                false,
            ));
    } else {
        let editor = text_editor(&r.editor)
            .height(Fill)
            .size(15)
            .padding(8)
            .key_binding(|event| {
                use text_editor::Binding;
                match Binding::from_key_press(event)? {
                    Binding::Copy => Some(Binding::Custom(Action::Read(Command::Copy))),
                    Binding::Cut
                    | Binding::Paste
                    | Binding::Insert(_)
                    | Binding::Enter
                    | Binding::Delete
                    | Binding::Backspace => None,
                    other => Some(other),
                }
            })
            .on_action(|action| Action::Read(Command::Select(action)));
        let label = if r.copied {
            l("Copied", "已复制")
        } else if r.editor.selection().is_some() {
            l("Copy selection", "复制选中内容")
        } else if r.translated {
            l("Copy translation", "复制译文")
        } else {
            l("Copy text", "复制文字")
        };
        let hint = if r.translated {
            &r.service
        } else {
            l("Select text to copy", "可拖选部分文字")
        };
        panel = panel.push(editor).push(
            bar()
                .push(text(hint).size(12).style(theme::caption).width(Fill))
                .push(primary(label, Action::Read(Command::Copy))),
        );
    }
    pin(opaque(
        container(panel)
            .width(rect.width)
            .height(rect.height)
            .padding(12)
            .style(material),
    ))
    .position(rect.position())
    .into()
}
