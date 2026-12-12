use super::*;
use crate::settings::OcrEngine;
use crate::{Position, Preferences, shortcuts};
use iced::Font;
use iced::widget::column;
use iced::widget::{Column, toggler};
type Rows<'a> = Column<'a, Message>;

pub(super) fn line<'a>(name: impl Into<String>, widget: Ui<'a>) -> Ui<'a> {
    container(
        row![text(name.into()).size(13).width(Fill), widget]
            .spacing(10)
            .align_y(Alignment::Center),
    )
    .width(Fill)
    .padding([0, 10])
    .center_y(38)
    .into()
}

pub(super) fn group<'a>(name: &'static str, rows: Rows<'a>) -> Ui<'a> {
    column![
        container(text(name).size(13).font(Font {
            weight: iced::font::Weight::Semibold,
            ..Font::DEFAULT
        }))
        .padding([0, 10]),
        container(rows.width(Fill))
            .width(Fill)
            .padding([1, 2])
            .style(|t| surface(t, 0xf7f7f8, 0x303032))
    ]
    .spacing(9)
    .into()
}
fn switch<'a>(name: &'static str, on: bool, change: impl Fn(bool) -> Message + 'a) -> Ui<'a> {
    line(
        name,
        toggler(on)
            .size(18)
            .on_toggle(change)
            .style(move |t, status| {
                let mut style = toggler::default(t, status);
                style.background = if on {
                    original_color(t, 0x1876f2, 0x1685fc)
                } else {
                    original_color(t, 0xe0e0e2, 0x58585c)
                }
                .into();
                style.foreground = Color::WHITE.into();
                style.padding_ratio = 0.07;
                style
            })
            .into(),
    )
}
fn choose<'a, T: Copy + PartialEq + 'a, const N: usize>(
    name: &'static str,
    items: [(T, &'static str); N],
    selected: T,
    change: impl Fn(T) -> Message + 'a,
) -> Ui<'a> {
    let labels = items.map(|(_, s)| s).to_vec();
    let chosen = items
        .iter()
        .find(|(id, _)| *id == selected)
        .map(|(_, s)| *s);
    line(
        name,
        pick_list(labels, chosen, move |s| {
            change(
                items
                    .iter()
                    .find(|(_, v)| *v == s)
                    .map_or(selected, |(v, _)| *v),
            )
        })
        .style(language_menu)
        .text_size(13)
        .padding([4, 6])
        .into(),
    )
}
pub(super) fn sections<'a>(app: &'a App, p: &'a Preferences) -> Rows<'a> {
    let l = |en, zh| app.label(en, zh);
    let opt = |key: O, en, zh| {
        switch(l(en, zh), key.enabled(p), move |v| {
            Message::SetOption(key, v)
        })
    };
    let mut out = column![].spacing(28);
    match app.section {
        Section::General => {
            let first = app.languages.iter().find(|v| v.code == p.primary).copied();
            let second = app
                .languages
                .iter()
                .find(|v| v.code == p.secondary)
                .copied();
            let language = column![
                line(
                    l("First language", "第一语言"),
                    pick_list(app.languages.as_slice(), first, Message::Primary)
                        .text_size(13)
                        .style(language_menu)
                        .into()
                ),
                line(
                    l("Second language", "第二语言"),
                    pick_list(app.languages.as_slice(), second, Message::Secondary)
                        .text_size(13)
                        .style(language_menu)
                        .into()
                ),
            ];
            #[cfg(target_os = "macos")]
            let language = language.push(line(
                l("Language detection", "语种识别"),
                text(l("System and local recognition", "系统及本地语种识别"))
                    .size(13)
                    .into(),
            ));
            let auto = column![
                opt(O::QuerySelection, "Query after selection", "划词后自动查询"),
                opt(O::QueryOcr, "Query after OCR", "图片 OCR 后自动查询"),
                opt(O::QueryPaste, "Query after paste", "粘贴后自动查询"),
                opt(O::QueryTyping, "Query while typing", "输入时自动查询"),
                opt(
                    O::PlayAudio,
                    "Pronounce English words",
                    "查询英语单词后自动播放发音"
                ),
                choose(
                    l("English pronunciation", "英语发音"),
                    [(false, l("US", "美音")), (true, l("UK", "英音"))],
                    p.pronunciation == "en-GB",
                    |uk| Message::Pronunciation(if uk { "en-GB" } else { "en-US" }.into())
                )
            ];
            #[cfg(target_os = "macos")]
            let auto = {
                let default = l("Automatic", "自动");
                let names = std::iter::once(default.to_owned())
                    .chain(app.voices.iter().map(|(v, _)| v.clone()))
                    .collect::<Vec<_>>();
                auto.push(line(
                    l("System voice", "系统朗读声音"),
                    pick_list(
                        names,
                        Some(if p.voice.is_empty() {
                            default.to_owned()
                        } else {
                            p.voice.clone()
                        }),
                        move |s| Message::Voice(if s == default { String::new() } else { s }),
                    )
                    .text_size(13)
                    .style(language_menu)
                    .into(),
                ))
            };
            out = out
                .push(group(l("Query languages", "查询语言"), language))
                .push(group(
                    l("Input", "输入框"),
                    column![
                        opt(
                            O::ClearInput,
                            "Clear the input when opening",
                            "输入翻译时，清空查询内容"
                        ),
                        opt(
                            O::KeepPrevious,
                            "Keep results when no text is selected",
                            "划词翻译未选中文本时，保留上次结果"
                        ),
                        opt(
                            O::SelectInput,
                            "Select text when opening",
                            "打开窗口时自动选中查询文本"
                        )
                    ],
                ))
                .push(group(l("Automatic queries", "自动查询"), auto))
                .push(group(
                    l("Auto copy", "自动复制"),
                    column![
                        opt(O::CopySelection, "Copy selection", "自动复制划词文本"),
                        opt(O::CopyOcr, "Copy OCR text", "自动复制 OCR 结果"),
                        opt(
                            O::CopyResult,
                            "Copy first translation",
                            "自动复制第一条翻译结果"
                        )
                    ],
                ))
                .push(group(
                    l("Quick links", "快捷链接"),
                    column![
                        opt(O::GoogleLink, "Google", "Google 搜索"),
                        opt(O::EudicLink, "Eudic", "欧路词典"),
                        cfg!(target_os = "macos").then(|| opt(
                            O::AppleLink,
                            "Apple Dictionary",
                            "系统词典"
                        )),
                        opt(O::ActionLink, "Quick actions", "快捷操作")
                    ],
                ))
                .push(group(
                    l("Appearance", "外观"),
                    column![
                        choose(
                            l("Language", "界面语言"),
                            [(true, "简体中文"), (false, "English")],
                            p.chinese,
                            Message::Chinese
                        ),
                        choose(
                            l("Appearance", "外观"),
                            [
                                (None, l("System", "跟随系统")),
                                (Some(false), l("Light", "浅色")),
                                (Some(true), l("Dark", "深色"))
                            ],
                            p.dark_mode,
                            Message::Appearance
                        ),
                        line(
                            l("Result font size", "翻译结果字号"),
                            pick_list(
                                (11..=24u8).collect::<Vec<_>>(),
                                Some(p.font_size),
                                Message::FontSize
                            )
                            .style(language_menu)
                            .text_size(13)
                            .into()
                        ),
                        opt(
                            O::Markdown,
                            "Render Markdown in AI results",
                            "AI 翻译结果使用 Markdown 排版"
                        )
                    ],
                ));
            let startup = column![opt(
                O::AutoUpdate,
                "Check for updates at startup",
                "启动时检查更新"
            )];
            #[cfg(target_os = "macos")]
            let startup = startup.push(opt(O::Login, "Launch at login", "登录时启动"));
            out = out.push(group(l("Startup", "启动"), startup));
        }
        Section::Shortcut => {
            let mut keys = column![].spacing(2);
            for (i, (en, zh)) in shortcuts::NAMES.iter().copied().enumerate() {
                keys = keys.push(line(
                    l(en, zh),
                    text_input(l("None", "未设置"), &p.keys[i])
                        .size(13)
                        .width(178)
                        .on_input(move |v| Message::Shortcut(i, v))
                        .into(),
                ));
            }
            out = out
                .push(group(l("Global shortcuts", "全局快捷键"), keys))
                .push(row![
                    text(l(
                        "Use Alt, Ctrl, Shift or Super plus a key. Clear to disable.",
                        "输入 Alt、Ctrl、Shift 或 Super 与按键组合，留空停用。"
                    ))
                    .size(12)
                    .width(Fill),
                    subtle(
                        l("Restore defaults", "恢复默认值"),
                        Some(Message::ResetShortcuts)
                    )
                ]);
            #[cfg(target_os = "macos")]
            {
                let disabled = l("Disabled", "停用");
                let mut models = vec![disabled.to_owned()];
                models.extend(
                    app.replacement_services(p)
                        .iter()
                        .map(|s| s.name().to_owned()),
                );
                let mut fields = column![];
                for (i, name) in [
                    l("Translate and replace", "翻译并替换"),
                    l("Polish and replace", "润色并替换"),
                ]
                .into_iter()
                .enumerate()
                {
                    let selected = models
                        .iter()
                        .find(|s| **s == p.replacement_models[i])
                        .unwrap_or(&models[0])
                        .clone();
                    fields = fields.push(line(
                        name,
                        pick_list(models.clone(), Some(selected), move |v| {
                            Message::ReplacementModel(
                                i,
                                if v == disabled { String::new() } else { v },
                            )
                        })
                        .style(language_menu)
                        .text_size(13)
                        .padding([4, 6])
                        .into(),
                    ));
                }
                out = out.push(group(l("Send selection to", "将选中文本发送给"), fields));
            }
            for e in &app.shortcuts.unavailable {
                out = out.push(text(e).size(12))
            }
            let mut local = column![];
            for (en, zh, key) in [
                ("Translate", "查询", "Enter"),
                ("New line", "换行", "Shift + Enter"),
                ("Switch languages", "交换语言", "T"),
                ("Pin", "置顶", "P"),
                (
                    "Main / Mini / Fixed",
                    "主窗口 / 迷你窗口 / 固定窗口",
                    "1 / 2 / 3",
                ),
                ("Preferences", "设置", ","),
            ] {
                let key = if key.contains("Enter") {
                    key.to_owned()
                } else {
                    format!(
                        "{} {key}",
                        if cfg!(target_os = "macos") {
                            "⌘"
                        } else {
                            "Ctrl +"
                        }
                    )
                };
                local = local.push(line(l(en, zh), text(key).size(13).into()));
            }
            out = out.push(group(l("In-app shortcuts", "应用内快捷键"), local));
        }
        Section::Disabled => {
            let mut entries = column![].spacing(6);
            for id in &p.blocked_apps {
                entries = entries.push(line(
                    id,
                    subtle(
                        l("Remove", "移除"),
                        Some(Message::RemoveBlocked(id.clone())),
                    ),
                ));
            }
            out = out
                .push(group(
                    l(
                        "Ignore selections in these applications",
                        "在以下应用中不读取自动划词内容",
                    ),
                    entries,
                ))
                .push(
                    row![
                        text_input("com.apple.keychainaccess", &app.blocked_input)
                            .on_input(Message::BlockedInput)
                            .on_submit(Message::AddBlocked)
                            .size(13),
                        button(text(l("Add bundle ID", "添加应用 ID")).size(13))
                            .on_press(Message::AddBlocked)
                    ]
                    .spacing(8),
                )
                .push(
                    text(l(
                        "Bundle ID filtering applies to macOS automatic selection.",
                        "按应用标识过滤 macOS 自动划词。",
                    ))
                    .size(12),
                );
        }
        Section::Advanced => {
            let modes = [
                (WindowKind::Main, l("Main", "主窗口")),
                (WindowKind::Mini, l("Mini", "迷你窗口")),
                (WindowKind::Fixed, l("Fixed", "固定窗口")),
            ];
            let positions = [
                (Position::Right, l("Right", "屏幕右侧")),
                (Position::Mouse, l("Mouse", "跟随鼠标")),
                (Position::Former, l("Previous", "上次位置")),
                (Position::Center, l("Center", "屏幕中央")),
            ];
            let excluded = app
                .source_languages
                .iter()
                .find(|v| v.code == p.excluded_language)
                .copied();
            out = out
                .push(group(
                    l("Text selection", "划词"),
                    column![
                        switch(
                            l("Show lookup icon", "自动显示划词图标"),
                            p.selection_icon,
                            Message::SelectionIcon
                        ),
                        line(
                            l("Minimum selection length", "最少字符数"),
                            pick_list(
                                (0..=100).collect::<Vec<usize>>(),
                                Some(p.selection_min),
                                Message::Minimum
                            )
                            .text_size(13)
                            .style(language_menu)
                            .into()
                        ),
                        line(
                            l("Excluded language", "排除语言"),
                            row![
                                pick_list(app.languages.as_slice(), excluded, |lang| {
                                    Message::Excluded(lang.code.into())
                                })
                                .placeholder(l("None", "无"))
                                .text_size(13)
                                .style(language_menu),
                                subtle("×", Some(Message::Excluded(String::new())))
                            ]
                            .into()
                        ),
                        opt(
                            O::ReplaceNewline,
                            "Replace newlines with spaces",
                            "将换行替换为空格"
                        ),
                        opt(
                            O::StripComments,
                            "Remove comment prefixes",
                            "自动移除代码注释符号"
                        )
                    ],
                ))
                .push(group(
                    "OCR",
                    column![
                        choose(l("OCR service","OCR 服务"),[(OcrEngine::Local,l("On device","本机识别")),(OcrEngine::Youdao,"Youdao"),(OcrEngine::Ollama,"Ollama"),(OcrEngine::OpenAi,"OpenAI")],p.ocr_engine,Message::OcrEngine),
                        (p.ocr_engine!=OcrEngine::Local).then(||container(text(l("Images and screenshots will be sent to the chosen service. Model and endpoint follow Services.","所选图片、剪贴板图片和截图将发送给该服务。模型及地址在服务页设置。")).size(12)).padding(10)),
                        opt(
                            O::OcrMerge,
                            "Merge lines and detect columns",
                            "分栏识别与合并断行"
                        ),
                        opt(
                            O::OcrNormalize,
                            "Normalize recognized text",
                            "规范化识别结果"
                        )
                    ],
                ))
                .push(group(
                    l("Windows", "窗口"),
                    column![
                        choose(
                            l("On icon click", "点击划词图标"),
                            modes,
                            p.selection_window,
                            |v| Message::SelectionWindow(true, v)
                        ),
                        choose(
                            l("On selection shortcut", "快捷键划词"),
                            modes,
                            p.shortcut_window,
                            |v| Message::SelectionWindow(false, v)
                        ),
                        choose(
                            l("Fixed position", "固定窗口位置"),
                            positions,
                            p.fixed_position,
                            |v| Message::Position(false, v)
                        ),
                        choose(
                            l("Mini position", "迷你窗口位置"),
                            positions,
                            p.mini_position,
                            |v| Message::Position(true, v)
                        ),
                        opt(O::Pinned, "Pin new windows", "显示窗口时置顶"),
                        opt(
                            O::HideMain,
                            "Start with main window hidden",
                            "启动时隐藏主窗口"
                        ),
                        line(
                            l("Maximum height (%)", "窗口最大高度 (%)"),
                            pick_list(
                                (30..=100u8).collect::<Vec<_>>(),
                                Some(p.max_height),
                                Message::MaxHeight
                            )
                            .text_size(13)
                            .style(language_menu)
                            .into()
                        ),
                        opt(O::ShowMiniInput, "Mini input", "迷你窗口显示输入框"),
                        opt(
                            O::ShowMiniLanguages,
                            "Mini language bar",
                            "迷你窗口显示语言栏"
                        ),
                        opt(O::ShowFixedInput, "Fixed input", "固定窗口显示输入框"),
                        opt(
                            O::ShowFixedLanguages,
                            "Fixed language bar",
                            "固定窗口显示语言栏"
                        )
                    ],
                ));
            let mut local = column![switch(
                l("Local HTTP server", "本地 HTTP 服务"),
                p.http_enabled,
                Message::HttpEnabled
            )];
            if p.http_enabled {
                local = local
                    .push(line(
                        l("Port", "端口"),
                        text_input("8080", &p.http_port)
                            .on_input(Message::HttpPort)
                            .width(95)
                            .size(13)
                            .into(),
                    ))
                    .push(text(&app.listener_status).size(12));
            }
            local = local.push(line(
                l("Vocabulary notebook", "生词本"),
                subtle(
                    l("Choose folder…", "选择目录…"),
                    Some(Message::ChooseNotebook),
                ),
            ));
            if let Some(path) = &p.notebook {
                local = local.push(line(
                    path.display().to_string(),
                    subtle(l("Disable", "停用"), Some(Message::DisableNotebook)),
                ));
            }
            local = local.push(line(
                "AnkiConnect",
                subtle(
                    l("Configure…", "配置…"),
                    Some(Message::Section(Section::Anki)),
                ),
            ));
            out = out
                .push(group(l("Integrations", "扩展功能"), local))
                .push(group(
                    l("Import from Easydict", "导入原版 Easydict 数据"),
                    column![
                    line(
                        l("Preferences, history and favorites", "偏好设置、历史和收藏"),
                        row![
                            subtle(
                                l("Choose plist…", "选择 plist…"),
                                Some(Message::Migrate(false))
                            ),
                            cfg!(target_os = "macos").then(|| subtle(
                                l("Read local installation", "读取本机原版"),
                                Some(Message::Migrate(true))
                            ))
                        ]
                        .into()
                    ),
                    container(
                        text(l(
                            "Save to merge. Credentials and service addresses are not imported.",
                            "保存时合并数据，不导入密钥和服务地址。"
                        ))
                        .size(12)
                    )
                    .padding(10)
                ],
                ));
        }
        Section::Privacy => {
            out=out.push(group(l("Local storage","本地存储"),column![
                switch(l("Save query history on this computer","在本机保存查询历史"),p.history_enabled,Message::HistoryEnabled),
                container(text(l("Queries are sent to enabled services. No usage statistics are collected.","查询将提交给已启用的服务。此版本不收集使用统计。")).size(12)).padding(10)
            ]));
            #[cfg(target_os = "macos")]
            {
                let access = easydict_platform::accessibility_allowed();
                let screen = easydict_platform::screen_recording_allowed();
                let permission = |ok: bool, screen| {
                    subtle(
                        if ok {
                            l("Allowed", "已允许")
                        } else {
                            l("Open System Settings…", "打开系统设置…")
                        },
                        Some(Message::PrivacyPanel(screen)),
                    )
                };
                out = out.push(group(
                    l("Permissions", "系统权限"),
                    column![
                        line(l("Accessibility", "辅助功能"), permission(access, false)),
                        line(l("Screen Recording", "屏幕录制"), permission(screen, true))
                    ],
                ))
            }
        }
        Section::About => {
            out = out.push(
                container(
                    column![
                        image(APP_ICON.clone()).width(48).height(48),
                        text("Easydict").size(23),
                        text(format!(
                            "Transio  {}  ·  GPL-3.0",
                            env!("CARGO_PKG_VERSION")
                        ))
                        .size(12),
                        row![
                            subtle(l("Releases", "发行版本"), Some(Message::Project)),
                            subtle(
                                l("Check for updates", "检查更新"),
                                (!app.checking_update).then_some(Message::CheckUpdate)
                            )
                        ],
                        app.update_news.as_ref().map(|s| text(s).size(12))
                    ]
                    .spacing(8)
                    .align_x(Alignment::Center),
                )
                .center_x(Fill),
            );
        }
        _ => (),
    }
    out
}

pub(super) fn frame<'a>(app: &'a App, contents: Rows<'a>) -> Ui<'a> {
    let l = |en, zh| app.label(en, zh);
    let mut tabs = row![].spacing(0);
    for (i, section) in App::TABS.into_iter().enumerate() {
        let title = section.name(app);
        let active = section == app.section
            || (app.section == Section::Anki && section == Section::Advanced);
        let symbol = toolbar_icon(i);
        let label = column![
            container(symbol).center_x(Fill).center_y(24),
            text(title).size(11)
        ]
        .align_x(Alignment::Center)
        .spacing(1);
        let item = button(container(label).center_x(Fill).center_y(48))
            .width(if app.preferences.chinese { 56 } else { 86 })
            .padding(0)
            .on_press(Message::Section(section))
            .style(move |t, status| {
                let mut s = button::text(t, status);
                s.text_color = if active {
                    original_color(t, 0x1579e5, 0x68afff)
                } else {
                    original_color(t, 0x565659, 0xcacacc)
                };
                if active || status == button::Status::Hovered {
                    s.background = Some(original_color(t, 0xededee, 0x414143).into());
                    s.border.radius = 9.into();
                }
                s
            });
        tabs = tabs.push(item)
    }
    let top = column![
        container(text(app.section.name(app)).size(13))
            .center_x(Fill)
            .center_y(30),
        container(tabs).center_x(Fill)
    ]
    .spacing(1);
    let header =
        iced::widget::mouse_area(container(top).height(88)).on_press(Message::DragPreferences);
    let page: Ui = if app.section == Section::Services
        && let Some((p, _)) = &app.editing
    {
        super::services::split(app, p, contents)
    } else {
        scrollable(
            container(container(contents).width(Fill).max_width(704))
                .padding([20, 22])
                .center_x(Fill),
        )
        .id("prefs-scroll")
        .height(Fill)
        .width(Fill)
        .into()
    };
    let footer = row![
        app.current.notice.as_ref().map(|v| text(v).size(12)),
        space::horizontal(),
        button(text(l("Cancel", "取消")).size(13))
            .on_press(Message::ClosePreferences)
            .style(button::secondary)
            .padding([4, 16]),
        button(text(l("Save", "保存")).size(13))
            .on_press(Message::SavePreferences)
            .padding([4, 16])
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    column![header, page, container(footer).padding([8, 18])].into()
}

fn toolbar_icon(index: usize) -> Ui<'static> {
    #[cfg(target_os = "macos")]
    {
        use std::sync::OnceLock;
        static ICONS: OnceLock<Vec<Option<image::Handle>>> = OnceLock::new();
        let icons = ICONS.get_or_init(|| {
            [
                "gear",
                "briefcase",
                "star",
                "nosign",
                "command.square",
                "gearshape.2",
                "hand.raised.square",
                "info.bubble",
            ]
            .into_iter()
            .map(system_symbol)
            .collect()
        });
        if let Some(icon) = &icons[index] {
            return image(icon.clone()).height(21).width(26).into();
        }
    }
    text(["⚙", "▣", "☆", "⊘", "⌘", "⚙", "◇", "ⓘ"][index])
        .size(21)
        .into()
}

#[cfg(target_os = "macos")]
fn system_symbol(name: &str) -> Option<image::Handle> {
    use objc2::{class, msg_send, runtime::AnyObject};
    use objc2_foundation::NSString;
    let symbol = NSString::from_str(name);
    // SAFETY: Called on the AppKit thread while the view is built. Copy the
    // autoreleased NSData contents into Rust-owned pixels before returning.
    unsafe {
        let native: *mut AnyObject = msg_send![class!(NSImage),imageWithSystemSymbolName:&*symbol,accessibilityDescription:std::ptr::null::<AnyObject>()];
        if native.is_null() {
            return None;
        }
        let data: *mut AnyObject = msg_send![native, TIFFRepresentation];
        if data.is_null() {
            return None;
        }
        let length: usize = msg_send![data, length];
        let bytes: *const std::ffi::c_void = msg_send![data, bytes];
        if bytes.is_null() || length == 0 {
            return None;
        }
        let mut bitmap =
            ::image::load_from_memory(std::slice::from_raw_parts(bytes.cast::<u8>(), length))
                .ok()?
                .to_rgba8();
        for pixel in bitmap.pixels_mut() {
            pixel.0[..3].fill(139)
        }
        Some(image::Handle::from_rgba(
            bitmap.width(),
            bitmap.height(),
            bitmap.into_raw(),
        ))
    }
}
