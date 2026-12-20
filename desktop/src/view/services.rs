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
                    theme::selected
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
                theme::selected
            } else {
                theme::quiet
            })
    ]
    .spacing(3);
    let mut found = false;
    let needle = app.service_search.trim().to_lowercase();
    for s in &catalog {
        let name = service_title(app, s).to_owned();
        if !needle.is_empty()
            && !name.to_lowercase().contains(&needle)
            && !s.name().to_lowercase().contains(&needle)
        {
            continue;
        }
        found = true;
        let key = s.key();
        let index = order.iter().position(|id| id == &key);
        let active = app.service_detail.as_ref() == Some(s);
        let toggle = s.clone();
        let entry = button(
            row![icon(app, s), text(name).size(13).width(Fill)]
                .spacing(7)
                .align_y(Alignment::Center),
        )
        .padding([7, 6])
        .width(Fill)
        .on_press(Message::ServiceDetail(Some(s.clone())))
        .style(if active {
            theme::selected
        } else {
            theme::quiet
        });
        list = list.push(
            row![
                entry,
                index.map(|i| move_button(
                    app,
                    true,
                    (i > 0).then(|| Message::ServiceMove(key.clone(), true))
                )),
                index.map(|i| move_button(
                    app,
                    false,
                    (i + 1 < order.len()).then(|| Message::ServiceMove(key.clone(), false))
                )),
                toggler(index.is_some())
                    .size(20)
                    .on_toggle(move |v| Message::Enable(toggle.clone(), v))
            ]
            .align_y(Alignment::Center)
            .spacing(2),
        );
    }
    if !found {
        list = list
            .push(
                container(
                    text(l("No matching services", "没有匹配的服务"))
                        .size(13)
                        .style(theme::caption),
                )
                .padding(10),
            )
            .push(subtle(
                l("Clear search", "清除搜索"),
                Some(Message::ServiceSearch(String::new())),
            ));
    }
    let left = column![
        section_card(modes).padding(3),
        text_input(l("Find a service", "搜索服务"), &app.service_search)
            .id("service-search")
            .on_input(Message::ServiceSearch)
            .padding([7, 10])
            .size(13),
        scrollable(list.padding([0, 3]))
            .id("service-list")
            .height(Fill),
        (app.service_kind != WindowKind::Main).then(|| {
            if p.window_services.contains_key(&app.service_kind) {
                subtle(
                    l("Use main window services", "恢复跟随主窗口"),
                    Some(Message::Inherit),
                )
            } else {
                container(
                    text(l("Following main window", "当前跟随主窗口"))
                        .size(12)
                        .style(theme::caption),
                )
                .padding([6, 7])
                .into()
            }
        })
    ]
    .width(280)
    .spacing(10)
    .padding(10);
    let right = if let Some(s) = &app.service_detail {
        let on = order.iter().any(|k| *k == s.key());
        let service = s.clone();
        let header = row![
            icon(app, s),
            text(service_title(app, s))
                .size(17)
                .font(STRONG)
                .width(Fill),
            toggler(on)
                .on_toggle(move |v| Message::Enable(service.clone(), v))
                .size(20)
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
                        .size(20)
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
        let mut summary = column![text(window).size(18).font(STRONG)].spacing(14);
        if app.service_kind != WindowKind::Main {
            summary = summary.push(section_card(body).padding(5));
        }
        summary = summary.push(hint.style(theme::caption));
        let mut active = column![].spacing(3);
        for (i, service) in order
            .iter()
            .filter_map(|key| catalog.iter().find(|s| s.key() == *key))
            .enumerate()
        {
            let name = service_title(app, service).to_owned();
            active = active.push(
                button(
                    row![
                        text((i + 1).to_string())
                            .size(12)
                            .width(20)
                            .style(theme::caption),
                        icon(app, service),
                        text(name).size(13).width(Fill),
                        container(chevron(app, false)).center_y(22)
                    ]
                    .spacing(7)
                    .align_y(Alignment::Center),
                )
                .style(theme::quiet)
                .padding([7, 10])
                .width(Fill)
                .on_press(Message::ServiceDetail(Some(service.clone()))),
            );
        }
        if order.is_empty() {
            active = active.push(
                container(
                    text(l(
                        "Enable a service to start translating.",
                        "在左侧启用服务后即可翻译。",
                    ))
                    .size(13),
                )
                .padding(10),
            );
        }
        summary.push(group(l("Result order", "结果顺序"), active))
    };
    row![
        left,
        rule::vertical(1),
        scrollable(right.padding(16).width(Fill))
            .id("service-detail")
            .width(Fill)
            .height(Fill)
    ]
    .height(Fill)
    .into()
}
