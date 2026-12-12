use super::*;
use crate::Preferences;
use iced::widget::{Column, column, rule, toggler};

pub(super) fn split<'a>(
    app: &'a App,
    p: &'a Preferences,
    details: Column<'a, Message, Theme>,
) -> Ui<'a> {
    let l = |en, zh| app.label(en, zh);
    let mut modes = row![].spacing(2);
    for (kind, en, zh) in [
        (WindowKind::Main, "Main", "主窗口"),
        (WindowKind::Fixed, "Fixed", "固定窗口"),
        (WindowKind::Mini, "Mini", "迷你窗口"),
    ] {
        modes = modes.push(
            button(container(text(l(en, zh)).size(12)).center_x(Fill))
                .width(Fill)
                .style(if kind == app.service_kind {
                    theme::primary
                } else {
                    theme::quiet
                })
                .on_press(Message::ServiceKind(kind)),
        );
    }
    let mut catalog = App::catalog();
    let order = App::service_keys(p, app.service_kind);
    catalog.sort_by_cached_key(|s| {
        order
            .iter()
            .position(|id| *id == s.key())
            .unwrap_or(usize::MAX)
    });
    let window = l("Window configuration", "窗口配置");
    let mut list = column![
        button(text(window).size(13))
            .width(Fill)
            .on_press(Message::ServiceDetail(None))
            .style(if app.service_detail.is_none() {
                theme::primary
            } else {
                theme::quiet
            })
    ]
    .spacing(3);
    let needle = app.service_search.trim().to_lowercase();
    for s in catalog {
        let name = service_title(app, &s).to_owned();
        if !needle.is_empty()
            && !name.to_lowercase().contains(&needle)
            && !s.name().to_lowercase().contains(&needle)
        {
            continue;
        }
        let key = s.key();
        let index = order.iter().position(|id| id == &key);
        let active = app.service_detail.as_ref() == Some(&s);
        let toggle = s.clone();
        let entry = button(
            row![icon(&s), text(name).size(13).width(Fill)]
                .spacing(7)
                .align_y(Alignment::Center),
        )
        .padding([7, 6])
        .width(Fill)
        .on_press(Message::ServiceDetail(Some(s)))
        .style(if active { theme::primary } else { theme::quiet });
        list = list.push(
            row![
                entry,
                index.map(|i| subtle(
                    "↑",
                    (i > 0).then(|| Message::ServiceMove(key.clone(), true))
                )),
                index.map(|i| subtle(
                    "↓",
                    (i + 1 < order.len()).then(|| Message::ServiceMove(key.clone(), false))
                )),
                toggler(index.is_some())
                    .size(16)
                    .on_toggle(move |v| Message::Enable(toggle.clone(), v))
            ]
            .align_y(Alignment::Center)
            .spacing(2),
        );
    }
    let left = column![
        container(modes).padding(3).style(header),
        text_input(l("Find a service", "搜索服务"), &app.service_search)
            .on_input(Message::ServiceSearch)
            .padding([7, 10])
            .size(13),
        scrollable(list.padding([0, 3])).height(Fill),
        (app.service_kind != WindowKind::Main).then(|| subtle(
            if p.window_services.contains_key(&app.service_kind) {
                l("Use main window services", "恢复跟随主窗口")
            } else {
                l("Following main window", "当前跟随主窗口")
            },
            p.window_services
                .contains_key(&app.service_kind)
                .then_some(Message::Inherit)
        ))
    ]
    .width(310)
    .spacing(10)
    .padding(12);
    let right = if let Some(s) = &app.service_detail {
        let on = order.iter().any(|k| *k == s.key());
        let service = s.clone();
        let header = row![
            icon(s),
            text(service_title(app, s)).size(17).width(Fill),
            toggler(on)
                .on_toggle(move |v| Message::Enable(service.clone(), v))
                .size(18)
        ]
        .align_y(Alignment::Center)
        .spacing(10);
        let mut view = column![header, rule::horizontal(1)].spacing(18);
        let no_config = match s {
            Service::Google | Service::Youdao => true,
            #[cfg(target_os = "macos")]
            Service::AppleTranslation => true,
            Service::Named(i) => {
                let p = PROFILES[*i];
                p.default_model.is_none() && p.account_label.is_none() && !p.needs_key
            }
            _ => false,
        };
        if no_config {
            view = view.push(
                text(l(
                    "This service needs no additional configuration.",
                    "此服务无需额外配置。",
                ))
                .size(13),
            )
        } else {
            view = view.push(details)
        }
        view
    } else {
        let mut body = column![].spacing(4);
        if app.service_kind != WindowKind::Main {
            let (input, langs) = if app.service_kind == WindowKind::Mini {
                (O::ShowMiniInput, O::ShowMiniLanguages)
            } else {
                (O::ShowFixedInput, O::ShowFixedLanguages)
            };
            for (key, en, zh) in [
                (input, "Show input field", "显示输入框"),
                (langs, "Show language bar", "显示语言选择栏"),
            ] {
                body = body.push(line(
                    l(en, zh),
                    toggler(key.enabled(p))
                        .size(18)
                        .on_toggle(move |v| Message::SetOption(key, v))
                        .into(),
                ))
            }
        }
        let hint = text(l(
            "Select a service to configure it. Use the arrows to change the order of results.",
            "选择左侧服务进行配置，使用箭头调整结果顺序。",
        ))
        .size(13);
        let options = container(body.push(container(hint).padding(10)))
            .width(Fill)
            .padding(5)
            .style(|t| surface(t, 0xf8f8f8, 0x303032));
        column![text(window).size(18), options].spacing(14)
    };
    row![
        left,
        rule::vertical(1),
        scrollable(right.padding(24).width(Fill))
            .id("service-detail")
            .width(Fill)
            .height(Fill)
    ]
    .height(Fill)
    .into()
}
