//! The visible menu and its keyboard navigation share the same ordered commands.
use super::*;
use iced::Task;
use iced::keyboard::key::Named;
use iced::widget::{column, operation, rule, scrollable};

struct Item {
    label: &'static str,
    shortcut: &'static str,
    command: Message,
    divider: bool,
}

fn items(app: &App, pane: &Pane) -> Vec<Item> {
    let l = |en, zh| app.label(en, zh);
    let input = pane.editor.text();
    let typed = !input.trim().is_empty();
    let mut items = Vec::new();
    let mut add = |label, shortcut, command, divider| {
        items.push(Item {
            label,
            shortcut,
            command,
            divider,
        })
    };
    add(
        l("Settings…", "设置…"),
        ",",
        Message::OpenPreferences,
        false,
    );
    add(l("Favorites", "收藏"), "Shift+F", Message::Favorites, false);
    add(
        l("Translate selection", "划词翻译"),
        "",
        Message::Selection,
        true,
    );
    add(
        l("Translate clipboard", "剪贴板翻译"),
        "",
        Message::Clipboard,
        false,
    );
    if pane
        .cards
        .iter()
        .any(|c| matches!(c.outcome, Outcome::Text(_)))
    {
        add(
            l("Copy first result", "复制首条结果"),
            "Shift+J",
            Message::CopyFirst,
            false,
        );
    }
    add(
        l("OCR Preview", "OCR 预览"),
        "Shift+O",
        Message::Preview(crate::preview::Action::Open),
        true,
    );
    add(l("Screenshot OCR", "截图 OCR"), "", Message::Capture, false);
    add(l("Open image…", "打开图片…"), "", Message::PickImage, false);
    add(
        l("Clipboard OCR", "剪贴板图片识别"),
        "",
        Message::ClipboardOcr,
        false,
    );
    let mut divider = true;
    for (kind, en, zh, key) in [
        (WindowKind::Main, "Main window", "主窗口", "1"),
        (WindowKind::Mini, "Mini window", "迷你窗口", "2"),
        (WindowKind::Fixed, "Fixed window", "固定窗口", "3"),
    ] {
        if pane.kind != kind {
            add(
                l(en, zh),
                key,
                Message::Window(kind, typed.then(|| input.clone())),
                divider,
            );
            divider = false;
        }
    }
    if pane.kind != WindowKind::Main {
        add(
            if pane.show_languages {
                l("Hide language bar", "隐藏语言栏")
            } else {
                l("Show language bar", "显示语言栏")
            },
            "",
            Message::ToggleLanguages,
            false,
        );
    }
    if typed {
        for mode in [
            Mode::Dictionary,
            Mode::Sentence,
            Mode::Polishing,
            Mode::Summary,
            Mode::Explain,
        ] {
            add(
                mode.label(app),
                "",
                Message::SetMode(mode),
                mode == Mode::Dictionary,
            );
        }
    }
    add(l("Quit Transio", "退出 Transio"), "", Message::Quit, true);
    items
}

fn scroll_id(id: iced::window::Id) -> String {
    format!("actions-{id:?}")
}

fn next_index(current: Option<usize>, len: usize, up: bool) -> usize {
    match (current, up) {
        (Some(i), false) => (i + 1) % len,
        (Some(i), true) if i > 0 => (i - 1).min(len - 1),
        (_, true) => len - 1,
        (_, false) => 0,
    }
}

pub(crate) fn navigate(app: &mut App, id: iced::window::Id, key: Named) -> Task<Message> {
    let Some(pane) = app.pane(id).filter(|p| p.actions_open) else {
        return Task::none();
    };
    let entries = items(app, pane);
    if key == Named::Enter {
        return pane
            .action_index
            .and_then(|i| entries.into_iter().nth(i))
            .map_or_else(Task::none, |item| {
                app.route(Message::In(id, Box::new(item.command)))
            });
    }
    let index = next_index(pane.action_index, entries.len(), key == Named::ArrowUp);
    if let Some(pane) = app.pane_mut(id) {
        pane.action_index = Some(index);
    }
    operation::snap_to(
        scroll_id(id),
        scrollable::RelativeOffset {
            x: 0.,
            y: index as f32 / (entries.len() - 1) as f32,
        },
    )
}

pub(super) fn menu<'a>(app: &App, pane: &Pane) -> Ui<'a> {
    let mut list = column![];
    for (i, item) in items(app, pane).into_iter().enumerate() {
        let shortcut = if item.shortcut.is_empty() {
            String::new()
        } else if cfg!(target_os = "macos") {
            format!(
                "{}⌘{}",
                if item.shortcut.starts_with("Shift+") {
                    "⇧"
                } else {
                    ""
                },
                item.shortcut.trim_start_matches("Shift+")
            )
        } else {
            format!("Ctrl+{}", item.shortcut)
        };
        let entry = button(
            row![
                text(item.label).size(13).width(Fill),
                text(shortcut).size(12).style(theme::caption)
            ]
            .align_y(Alignment::Center),
        )
        .width(Fill)
        .padding([6, 10])
        .on_press(item.command)
        .style(if pane.action_index == Some(i) {
            theme::selected
        } else {
            theme::quiet
        });
        if item.divider {
            list = list.push(container(rule::horizontal(1)).padding([3, 8]));
        }
        list = list.push(entry);
    }
    let scroll = iced::widget::scrollable(list.padding([0, 5]))
        .id(scroll_id(pane.id))
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new().width(4).scroller_width(4),
        ))
        .style(|t: &Theme, status| {
            let mut style = scrollable::default(t, status);
            style.vertical_rail.background = None;
            style.vertical_rail.scroller.background = theme::muted(t).scale_alpha(0.48).into();
            style
        });
    container(scroll)
        .width(235)
        .padding(5)
        .style(|t| container::Style {
            shadow: theme::menu_shadow(),
            ..panel(t)
        })
        .into()
}

#[cfg(test)]
mod tests {
    use super::next_index;
    #[test]
    fn keyboard_menu_wraps_at_both_ends() {
        assert_eq!(next_index(None, 4, false), 0);
        assert_eq!(next_index(None, 4, true), 3);
        assert_eq!(next_index(Some(3), 4, false), 0);
        assert_eq!(next_index(Some(0), 4, true), 3);
    }
}
