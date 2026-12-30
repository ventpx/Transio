use super::*;
use crate::settings::OcrEngine;
use crate::{Language, Position, Preferences, shortcuts};
use iced::Font;
use iced::widget::column;
use iced::widget::{Column, toggler};
use transio_services::Detection;
type Rows<'a> = Column<'a, Message, Theme>;

pub(super) fn line<'a>(name: impl Into<String>, widget: Ui<'a>) -> Ui<'a> {
    form_row(
        row![
            container(
                text(name.into())
                    .size(14)
                    .wrapping(text::Wrapping::WordOrGlyph)
            )
            .width(Fill)
            .padding([8, 0]),
            widget
        ]
        .spacing(12)
        .align_y(Alignment::Center)
        .into(),
    )
}

fn form_row(content: Ui<'_>) -> Ui<'_> {
    container(column![
        container(content).width(Fill).padding([5, 0]),
        iced::widget::rule::horizontal(1)
    ])
    .width(Fill)
    .padding([0, 14])
    .into()
}

pub(super) fn group<'a>(name: &'static str, rows: Rows<'a>) -> Ui<'a> {
    column![
        container(text(name).size(14).font(STRONG)).padding([0, 4]),
        section_card(rows).padding([2, 0])
    ]
    .spacing(8)
    .into()
}

fn switch<'a>(name: &'static str, on: bool, change: impl Fn(bool) -> Message + 'a) -> Ui<'a> {
    let action = change(!on);
    form_row(
        button(
            row![
                text(name)
                    .size(14)
                    .width(Fill)
                    .wrapping(text::Wrapping::WordOrGlyph),
                toggler(on).size(22).on_toggle(change)
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        )
        .width(Fill)
        .padding([6, 0])
        .on_press(action)
        .style(theme::quiet)
        .into(),
    )
}

pub(super) fn segments<'a, T: Copy + PartialEq>(
    items: [(T, &'static str); 3],
    current: T,
    message: impl Fn(T) -> Message,
) -> Ui<'a> {
    let mut controls = row![].spacing(2);
    for (value, label) in items {
        let selected = value == current;
        controls = controls.push(
            button(container(text(label).size(13)).center_y(28))
                .padding([0, 12])
                .on_press(message(value))
                .style(move |t, status| {
                    if selected {
                        button::Style {
                            shadow: iced::Shadow {
                                color: Color::BLACK.scale_alpha(0.13),
                                offset: iced::Vector::new(0., 1.),
                                blur_radius: 3.,
                            },
                            ..theme::quiet(t, status).with_background(theme::paper(t))
                        }
                    } else {
                        theme::quiet(t, status)
                    }
                }),
        );
    }
    container(controls)
        .padding(3)
        .style(|t| container::Style {
            background: Some(original_color(t, 0xececf0, 0x414247).into()),
            border: Border::default().rounded(10),
            ..Default::default()
        })
        .into()
}

/// The list retains its full hit area and keyboard handling. Draw the
/// current value at the trailing edge, like a macOS Form picker.
fn picker<'a, T: Clone + PartialEq + ToString + 'a>(
    items: Vec<T>,
    selected: Option<T>,
    change: impl Fn(T) -> Message + 'a,
) -> Ui<'a> {
    let value = selected
        .as_ref()
        .map(ToString::to_string)
        .unwrap_or_default();
    let control = pick_list(items, selected, change)
        .text_size(13)
        .padding([6, 13])
        .style(|theme, status| pick_list::Style {
            text_color: Color::TRANSPARENT,
            handle_color: Color::TRANSPARENT,
            ..language_menu(theme, status)
        });
    let mark = container(image(arrows()).width(9).height(10))
        .center(20)
        .style(|t| container::Style {
            border: Border::default().rounded(10),
            background: Some(original_color(t, 0xe8e8e8, 0xb8b8bb).into()),
            ..Default::default()
        });
    let label = row![text(value).size(13), mark]
        .align_y(Alignment::Center)
        .spacing(12);
    iced::widget::stack![
        control,
        container(label)
            .padding([0, 3])
            .align_right(Fill)
            .center_y(Fill)
    ]
    .into()
}

fn arrows() -> image::Handle {
    static ICON: std::sync::LazyLock<image::Handle> = std::sync::LazyLock::new(|| {
        let bitmap = ::image::RgbaImage::from_fn(36, 40, |x, y| {
            let dx = (x as f32 - 17.5).abs();
            let dy = (y as f32 - 19.5).abs();
            let alpha = if dx <= 13. && (dy + dx - 17.).abs() < 3.5 {
                255
            } else {
                0
            };
            ::image::Rgba([45, 45, 48, alpha])
        });
        image::Handle::from_rgba(36, 40, bitmap.into_raw())
    });
    ICON.clone()
}

#[derive(Clone, Copy, PartialEq)]
struct LanguageChoice(Language);
impl std::fmt::Display for LanguageChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if cfg!(target_os = "macos") && !self.0.flag.is_empty() {
            write!(f, "{}  {}", self.0.flag, self.0.name)
        } else {
            f.write_str(self.0.name)
        }
    }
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
        picker(labels, chosen, move |s| {
            change(
                items
                    .iter()
                    .find(|(_, v)| *v == s)
                    .map_or(selected, |(v, _)| *v),
            )
        }),
    )
}
fn ocr_settings<'a>(app: &'a App, p: &'a Preferences) -> Ui<'a> {
    use crate::recognition::{OcrTest, Recognition};
    let l = |en, zh| app.label(en, zh);
    let mut engines = vec![
        (OcrEngine::Local, l("On device", "本机识别")),
        (OcrEngine::Youdao, l("Youdao", "有道")),
        (OcrEngine::Ollama, "Ollama"),
        (OcrEngine::OpenAi, "OpenAI"),
    ];
    for profile in PROFILES.iter().filter(|v| v.accepts_image_requests()) {
        engines.push((
            OcrEngine::Profile(profile.id.to_owned()),
            profile_title(app, profile),
        ));
    }
    let chosen = engines
        .iter()
        .find(|(id, _)| *id == p.ocr_engine)
        .map(|(_, label)| *label);
    let names = engines.iter().map(|(_, label)| *label).collect();
    let mut rows = column![line(
        l("OCR service", "OCR 服务"),
        picker(names, chosen, move |name| {
            let id = &engines
                .iter()
                .find(|(_, label)| *label == name)
                .expect("listed OCR service")
                .0;
            Message::OcrEngine(id.clone())
        })
    )];
    if p.ocr_engine == OcrEngine::Local {
        rows = rows
            .push(switch(
                l("Merge lines and detect columns", "分栏识别与合并断行"),
                O::OcrMerge.enabled(p),
                |v| Message::SetOption(O::OcrMerge, v),
            ))
            .push(switch(
                l("Normalize recognized text", "规范化识别结果"),
                O::OcrNormalize.enabled(p),
                |v| Message::SetOption(O::OcrNormalize, v),
            ));
    } else {
        let service = p.ocr_engine.model_service();
        if let Some(s) = &service {
            let model = p.ocr_models.get(&s.key()).map_or("", String::as_str);
            let inherited = App::configured_model(p, s).filter(|m| !m.is_empty());
            let placeholder = inherited.map_or_else(
                || l("Enter model ID", "填写模型 ID").to_owned(),
                |m| format!("{} · {m}", l("Use service model", "跟随服务")),
            );
            rows = rows.push(line(
                l("OCR model", "识别模型"),
                row![
                    text_input(&placeholder, model)
                        .size(13)
                        .width(250)
                        .padding([5, 8])
                        .on_input(Message::OcrModel),
                    (!model.is_empty()).then(|| subtle(
                        l("Reset", "重置"),
                        Some(Message::OcrModel(String::new()))
                    ))
                ]
                .align_y(Alignment::Center)
                .spacing(4)
                .into(),
            ));
        }
        let target = if p.ocr_engine == OcrEngine::Youdao {
            PROFILES
                .iter()
                .position(|v| v.id == "YoudaoCloud")
                .map(Service::Named)
        } else {
            service
        };
        let (_, keys) = app.editing.as_ref().expect("settings draft");
        let config = Recognition::configured(p, keys, "auto");
        let running = matches!(app.ocr_test, Some(OcrTest::Running(_)));
        let test = subtle(
            if running {
                l("Testing…", "测试中…")
            } else {
                l("Test with sample", "测试识别")
            },
            (!running && config.config_error().is_none()).then_some(Message::TestOcr),
        );
        let actions = row![
            target.map(|s| subtle(
                l("Configure service…", "配置服务…"),
                Some(Message::ConfigureOcr(s))
            )),
            test
        ]
        .spacing(6);
        let hint = if p.ocr_engine == OcrEngine::Youdao {
            l(
                "Images go to Youdao. Without cloud credentials, anonymous OCR may be rejected.",
                "图片将发送到有道。未配置有道智云密钥时使用匿名识别，可能被拒绝。",
            )
        } else {
            l(
                "Images go to the selected service. Enter a vision model for OCR only, or leave blank to use the service model.",
                "图片将发送给所选服务。识别模型可单独填写，留空则跟随服务设置。",
            )
        };
        let mut detail = column![
            text(hint).size(12).style(theme::caption),
            text(l(
                "Testing sends only the built-in sample and may incur charges.",
                "测试只发送内置样图，可能产生费用。"
            ))
            .size(12)
            .style(theme::caption)
        ]
        .spacing(5);
        if let Some(error) = config.config_error() {
            detail = detail.push(text(error.to_owned()).size(12).style(theme::warning));
        } else if let Some(OcrTest::Done(result)) = &app.ocr_test {
            detail = detail.push(match result {
                Ok(true) => text(l("Sample recognized successfully.", "样图识别成功。")).size(12),
                Ok(false) => text(l(
                    "The sample text did not match. Check that the model supports images.",
                    "识别结果与样图不符，请确认模型支持图片。",
                ))
                .size(12)
                .style(theme::warning),
                Err(e) => text(e).size(12).style(theme::warning),
            });
        }
        rows = rows
            .push(container(detail).padding([8, 10]))
            .push(container(actions).padding([0, 3]).align_right(Fill));
    }
    group("OCR", rows)
}

pub(super) fn sections<'a>(app: &'a App, p: &'a Preferences) -> Rows<'a> {
    let l = |en, zh| app.label(en, zh);
    let opt = |key: O, en, zh| {
        switch(l(en, zh), key.enabled(p), move |v| {
            Message::SetOption(key, v)
        })
    };
    let modes = [
        (WindowKind::Main, l("Main", "主窗口")),
        (WindowKind::Mini, l("Mini", "迷你窗口")),
        (WindowKind::Fixed, l("Fixed", "固定窗口")),
    ];
    let mut out = column![].spacing(22);
    match app.section {
        Section::General => {
            let mut selection = column![switch(
                l("Show icon when text is selected", "选中文字时显示翻译图标"),
                p.selection_icon,
                Message::SelectionIcon
            )];
            if p.selection_icon {
                selection = selection.push(line(
                    l("Open on click", "点击图标打开"),
                    segments(modes, p.selection_window, |v| {
                        Message::SelectionWindow(true, v)
                    }),
                ));
            }
            let hint = l(
                "Select text in another app, then click the icon to open Transio. Selection alone never sends a query.",
                "在其他应用中选中文字，点击图标打开翻译窗口。仅选中文字不会发起查询。",
            );
            selection = selection
                .push(opt(
                    O::QuerySelection,
                    "Translate when opening selected text",
                    "打开选中文字后自动查询",
                ))
                .push(container(text(hint).size(13).style(theme::caption)).padding([10, 14]));
            let first = app.languages.iter().find(|v| v.code == p.primary).copied();
            let second = app
                .languages
                .iter()
                .find(|v| v.code == p.secondary)
                .copied();
            let languages = || app.languages.iter().copied().map(LanguageChoice).collect();
            let language = column![
                line(
                    l("First language", "第一语言"),
                    picker(
                        languages(),
                        first.map(LanguageChoice),
                        |v| Message::Primary(v.0)
                    )
                ),
                line(
                    l("Second language", "第二语言"),
                    picker(languages(), second.map(LanguageChoice), |v| {
                        Message::Secondary(v.0)
                    })
                ),
                choose(
                    l("Language detection", "语种识别"),
                    [
                        (
                            Detection::Local,
                            if cfg!(target_os = "macos") {
                                l("System detection only", "仅使用系统语种识别")
                            } else {
                                l("Local detection only", "仅使用本地语种识别")
                            }
                        ),
                        (
                            Detection::Baidu,
                            l("Optimize with Baidu", "使用百度优化语种识别")
                        ),
                        (
                            Detection::Google,
                            l("Google (API key required)", "Google 优化识别（需密钥）")
                        )
                    ],
                    p.detection,
                    Message::Detection
                )
            ];
            let auto = column![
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
            let voice = {
                let default = l("Automatic", "自动");
                let names = std::iter::once(default.to_owned())
                    .chain(app.voices.iter().map(|(v, _)| v.clone()))
                    .collect::<Vec<_>>();
                column![line(
                    l("System voice", "系统朗读声音"),
                    picker(
                        names,
                        Some(if p.voice.is_empty() {
                            default.to_owned()
                        } else {
                            p.voice.clone()
                        }),
                        move |s| Message::Voice(if s == default { String::new() } else { s }),
                    ),
                )]
            };
            out = out
                .push(group(l("Selection translation", "划词翻译"), selection))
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
                        opt(O::CopyOcr, "Copy OCR text", "自动复制截图 OCR 结果"),
                        opt(
                            O::CopyResult,
                            "Copy first translation",
                            "自动复制第一条翻译结果"
                        )
                    ],
                ));
            #[cfg(target_os = "macos")]
            {
                out = out.push(group(l("Speech", "朗读"), voice));
            }
            out = out
                .push(group(
                    l("Quick links", "快捷链接"),
                    column![
                        opt(O::BrowserSearch, "Search in browser", "在浏览器中搜索"),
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
                        line(
                            l("Appearance", "外观"),
                            segments(
                                [
                                    (None, l("System", "跟随系统")),
                                    (Some(false), l("Light", "浅色")),
                                    (Some(true), l("Dark", "深色")),
                                ],
                                p.dark_mode,
                                Message::Appearance
                            )
                        ),
                        line(
                            l("Result font size", "翻译结果字号"),
                            picker(
                                (11..=24u8).collect::<Vec<_>>(),
                                Some(p.font_size),
                                Message::FontSize
                            )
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
                "Download updates automatically and install on quit",
                "自动下载更新，退出时安装"
            )];
            #[cfg(target_os = "macos")]
            let startup = startup.push(opt(O::Login, "Launch at login", "登录时启动"));
            out = out.push(group(l("Startup", "启动"), startup));
        }
        Section::Studio => {
            use crate::capture::Action;
            let c = &p.capture;
            let change = move |f: fn(&mut crate::capture::Config, bool), v| {
                let mut next = c.clone();
                f(&mut next, v);
                Message::CaptureConfig(next)
            };
            let mut settings = column![switch(
                l("Enable capture and annotation", "启用截图与标注"),
                c.enabled,
                move |v| change(|c, v| c.enabled = v, v)
            )];
            let title = if app.studio.recording {
                l("Press F1 or a shortcut…", "按 F1 或组合键…")
            } else if c.shortcut.is_empty() {
                l("Record shortcut", "录制快捷键")
            } else {
                c.shortcut.as_str()
            };
            settings = settings.push(line(
                l("Global shortcut", "全局快捷键"),
                row![
                    button(container(text(title).font(STRONG).size(14)).center_y(30))
                        .padding([0, 14])
                        .style(if app.studio.recording {
                            theme::selected
                        } else {
                            theme::secondary
                        })
                        .on_press(Message::Studio(Action::Record)),
                    subtle(l("Reset", "重置"), Some(Message::Studio(Action::Reset)))
                ]
                .spacing(5)
                .into(),
            ));
            #[cfg(target_os = "macos")]
            if c.enabled {
                settings = settings
                    .push(switch(
                        l("Double-tap ⌘", "双击 ⌘"),
                        c.double,
                        move |v| change(|c, v| c.double = v, v),
                    ))
                    .push(switch(
                        l(
                            "Edit one selected Finder image",
                            "编辑 Finder 选中的单张图片",
                        ),
                        c.finder,
                        move |v| change(|c, v| c.finder = v, v),
                    ));
            }
            out = out.push(group(l("Capture shortcut", "启动方式"), settings));
            if c.enabled && !c.shortcut.is_empty() {
                for error in &app.shortcuts.unavailable {
                    if error
                        .to_ascii_lowercase()
                        .starts_with(&c.shortcut.to_ascii_lowercase())
                    {
                        out = out.push(text(error).size(13).style(theme::warning));
                    }
                }
            }
            if !c.enabled || !app.preferences.capture.enabled {
                out = out.push(text(l(
                    "Enable and save to capture an area or window, then annotate, pin or copy it. Screenshot translation has its own shortcut.",
                    "开启并保存后，可框选区域或单击窗口，再标注、钉图或复制。也可在工具栏提取文字或翻译选区。"
                )).size(13).style(theme::caption));
            }
            if app.preferences.capture.enabled && c.enabled {
                let mut tools = row![].spacing(6);
                for (icon, label, action) in [
                    (Symbol::Studio, l("Capture", "开始截图"), Action::Start),
                    (Symbol::Pencil, l("Open image…", "打开图片…"), Action::Open),
                    (
                        Symbol::Eyedropper,
                        l("Pick color", "屏幕取色"),
                        Action::Color,
                    ),
                    (Symbol::History, l("History", "截图历史"), Action::Library),
                ] {
                    let content = column![
                        image(symbol_image(icon, app.is_dark()))
                            .width(22)
                            .height(22),
                        text(label).size(13)
                    ]
                    .spacing(6)
                    .align_x(Alignment::Center);
                    tools = tools.push(
                        button(container(content).center_x(Fill).center_y(62))
                            .width(Fill)
                            .padding(0)
                            .on_press(Message::Studio(action))
                            .style(theme::quiet),
                    );
                }
                out = out.push(group(l("Tools", "工具"), column![tools.padding(4)]));
            }
            if c.enabled {
                out = out.push(group(l("History and sharing", "历史与分享"), column![
                    line(l("Recent items (excluding stars)", "保留最近记录（不含星标）"),
                        picker(vec![0usize, 10, 25, 50, 100, 200], Some(c.limit), move |limit| {
                            Message::CaptureConfig(crate::capture::Config { limit, ..c.clone() })
                        })),
                    line(l("Image upload URL", "图片上传地址"),
                        text_input("https://…", &c.endpoint).width(240).size(13)
                            .on_input(move |endpoint| Message::CaptureConfig(crate::capture::Config { endpoint, ..c.clone() })).into()),
                    container(text(l("Only Upload sends a PNG to this address and copies the returned link.",
                        "只有点击上传时才会发送 PNG 到该地址，并复制返回的链接。")).size(13).style(theme::caption)).padding([10, 14])
                ]));
            }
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
                        picker(models.clone(), Some(selected), move |v| {
                            Message::ReplacementModel(
                                i,
                                if v == disabled { String::new() } else { v },
                            )
                        }),
                    ));
                }
                out = out.push(group(l("Send selection to", "将选中文本发送给"), fields));
            }
            for e in &app.shortcuts.unavailable {
                out = out.push(text(e).size(13).style(theme::warning))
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
                ("Settings sections", "切换设置分类", "1 – 9"),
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
            let (example, add, hint) = if cfg!(target_os = "windows") {
                (
                    "notepad.exe",
                    l("Add app", "添加应用"),
                    l(
                        "Enter the executable name, including .exe. Manual lookups are still available.",
                        "输入应用的可执行文件名，包含 .exe。仍可用快捷键手动查询。",
                    ),
                )
            } else {
                (
                    "com.apple.keychainaccess",
                    l("Add bundle ID", "添加应用 ID"),
                    l(
                        "Bundle ID filtering applies to macOS automatic selection.",
                        "按应用标识过滤 macOS 自动划词。",
                    ),
                )
            };
            let mut entries = column![].spacing(6);
            if p.blocked_apps.is_empty() {
                entries = entries.push(
                    container(
                        text(l(
                            "No exclusions. Add an app to turn off its selection icon.",
                            "暂无排除的应用。添加后，该应用中将不再显示划词图标。",
                        ))
                        .size(13)
                        .style(theme::caption),
                    )
                    .padding(14),
                );
            }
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
                .push(group(l("Excluded apps", "排除的应用"), entries))
                .push(
                    row![
                        text_input(example, &app.blocked_input)
                            .on_input(Message::BlockedInput)
                            .on_submit(Message::AddBlocked)
                            .size(13),
                        button(text(add).size(13)).on_press(Message::AddBlocked)
                    ]
                    .spacing(8),
                )
                .push(text(hint).size(13).style(theme::caption));
        }
        Section::Advanced => {
            let positions = [
                (Position::Right, l("Right", "屏幕右侧")),
                (Position::Mouse, l("Mouse", "跟随鼠标")),
                (Position::Former, l("Previous", "上次位置")),
                (Position::Center, l("Center", "屏幕中央")),
            ];
            let none = LanguageChoice(Language {
                code: "",
                name: l("None", "无"),
                flag: "",
            });
            let excluded = std::iter::once(none)
                .chain(app.languages.iter().copied().map(LanguageChoice))
                .collect::<Vec<_>>();
            let selected = excluded
                .iter()
                .find(|v| v.0.code == p.excluded_language)
                .copied()
                .unwrap_or(none);
            out = out
                .push(group(
                    l("Text selection", "划词"),
                    column![
                        line(
                            l("Minimum selection length", "最少字符数"),
                            picker(
                                (0..=100).collect::<Vec<usize>>(),
                                Some(p.selection_min),
                                Message::Minimum
                            )
                        ),
                        line(
                            l("Excluded language", "排除语言"),
                            picker(excluded, Some(selected), |lang| Message::Excluded(
                                lang.0.code.into()
                            ))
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
                .push(ocr_settings(app, p))
                .push(group(
                    l("Windows", "窗口"),
                    column![
                        choose(
                            l("Selection & screenshot shortcuts", "快捷键划词与截图翻译"),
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
                            picker(
                                (30..=100u8).collect::<Vec<_>>(),
                                Some(p.max_height),
                                Message::MaxHeight
                            )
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
                    l("Import data", "导入数据"),
                    column![
                    line(
                        l("Preferences, history and favorites", "偏好设置、历史和收藏"),
                        row![
                            subtle(
                                l("Choose plist…", "选择 plist…"),
                                Some(Message::Migrate(false))
                            ),
                            cfg!(target_os = "macos").then(|| subtle(
                                l("Browse preferences…", "浏览本机偏好设置…"),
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
                let access = transio_platform::accessibility_allowed();
                let screen = transio_platform::screen_recording_allowed();
                let permission = |ok: bool, panel| {
                    subtle(
                        if ok {
                            l("Allowed", "已允许")
                        } else {
                            l("Open System Settings…", "打开系统设置…")
                        },
                        Some(Message::PrivacyPanel(panel)),
                    )
                };
                out = out.push(group(
                    l("Permissions", "系统权限"),
                    column![
                        line(
                            l("Accessibility", "辅助功能"),
                            row![
                                (!access).then(|| subtle(
                                    l("Reauthorize…", "重新授权…"),
                                    Some(Message::RepairAccessibility)
                                )),
                                permission(access, crate::PrivacyPanel::Accessibility)
                            ]
                            .spacing(4)
                            .into()
                        ),
                        line(
                            l("Screen Recording", "屏幕录制"),
                            permission(screen, crate::PrivacyPanel::ScreenRecording)
                        )
                    ],
                ))
            }
        }
        Section::About => {
            use crate::update::{Action, State};
            let check = Some(Message::Update(Action::Check));
            let (title, action, status) = match &app.updater {
                State::Idle => (l("Check for updates", "检查更新"), check, String::new()),
                State::Checking => (l("Checking…", "正在检查…"), None, String::new()),
                State::Current => (
                    l("Check again", "重新检查"),
                    check,
                    l("You're up to date.", "已是最新版本。").into(),
                ),
                State::Manual(v) => (
                    l("Check again", "重新检查"),
                    check,
                    if app.preferences.chinese {
                        format!("发现 {v}。请先从发行版本安装 Transio，才能使用自动更新。")
                    } else {
                        format!(
                            "Version {v} is available. Install Transio from Releases to enable automatic updates."
                        )
                    },
                ),
                State::Downloading(v, percent) => (
                    l("Downloading…", "正在下载…"),
                    None,
                    format!("Transio {v}  ·  {percent}%"),
                ),
                State::Ready(pkg) => {
                    let hint = if O::AutoUpdate.enabled(&app.preferences) {
                        l(
                            "Ready to install when you quit.",
                            "将在退出 Transio 时安装。",
                        )
                    } else {
                        l("Ready to install.", "已下载，可立即安装。")
                    };
                    (
                        l("Update & Restart", "立即更新并重启"),
                        Some(Message::Update(Action::Restart)),
                        format!("Transio {}  ·  {hint}", pkg.version),
                    )
                }
                State::Installing => (l("Installing…", "正在安装…"), None, String::new()),
                State::Failed(error) => (
                    l("Try again", "重试"),
                    check,
                    format!("{}  {error}", l("Update failed.", "更新失败。")),
                ),
                State::Incomplete => (
                    l("Try again", "重试"),
                    check,
                    l(
                        "Update incomplete. Close other Transio processes and try again.",
                        "上次更新未完成。请关闭其他 Transio 进程后重试。",
                    )
                    .into(),
                ),
            };
            out = out.push(
                container(
                    column![
                        image(APP_ICON.clone()).width(72).height(72),
                        text("Transio").size(24).font(Font {
                            weight: iced::font::Weight::Semibold,
                            ..Font::DEFAULT
                        }),
                        text(format!(
                            "{} {}  ·  GPL-3.0",
                            l("Version", "版本"),
                            env!("TRANSIO_VERSION")
                        ))
                        .size(12),
                        text(format!(
                            "{} {}",
                            l("Developed by", "开发者"),
                            env!("CARGO_PKG_AUTHORS")
                        ))
                        .size(12)
                        .style(theme::caption),
                        row![
                            button(
                                row![browser_icon(app), text(l("Releases", "发行版本")).size(13)]
                                    .spacing(6)
                                    .align_y(Alignment::Center)
                            )
                            .on_press(Message::Project)
                            .style(theme::secondary)
                            .padding([6, 14]),
                            button(text(title).size(13))
                                .on_press_maybe(action)
                                .padding([6, 14])
                        ]
                        .spacing(8),
                        if let State::Downloading(_, percent) = &app.updater {
                            Some(
                                iced::widget::progress_bar(0.0..=100.0, f32::from(*percent))
                                    .length(240)
                                    .girth(5),
                            )
                        } else {
                            None
                        },
                        (!status.is_empty()).then(|| text(status).size(12).center().style(
                            if matches!(app.updater, State::Failed(_) | State::Incomplete) {
                                theme::warning
                            } else {
                                theme::caption
                            }
                        ))
                    ]
                    .spacing(8)
                    .align_x(Alignment::Center),
                )
                .center_x(Fill),
            );
            out = out.push(group(l("Updates", "软件更新"), column![
                opt(O::AutoUpdate, "Automatic updates", "自动更新"),
                container(text(if cfg!(target_os = "linux") {
                    l("Downloads stable releases in the background. Linux requests authorization when you quit.", "后台下载正式版，退出时由系统请求安装授权。")
                } else {
                    l("Downloads stable releases in the background and installs them when you quit Transio.", "后台下载正式版，退出 Transio 时安装。关闭窗口到托盘不会安装。")
                }).size(12).style(theme::caption)).padding([8,12])
            ]));
        }
        _ => (),
    }
    out
}

pub(super) fn frame<'a>(app: &'a App, contents: Rows<'a>, wide: bool) -> Ui<'a> {
    let l = |en, zh| app.label(en, zh);
    let section = if app.section == Section::Anki {
        Section::Advanced
    } else {
        app.section
    };
    let heading: Ui = if wide {
        text(app.section.name(app)).size(21).font(STRONG).into()
    } else {
        let titles = App::TABS.map(|s| s.name(app));
        pick_list(titles.to_vec(), Some(section.name(app)), move |name| {
            let index = titles.iter().position(|s| *s == name).unwrap();
            Message::Section(App::TABS[index])
        })
        .text_size(15)
        .padding([7, 12])
        .style(language_menu)
        .into()
    };
    let header = iced::widget::mouse_area(container(heading).width(Fill).center_y(56).padding(
        iced::Padding::new(0.).left(if wide {
            24.
        } else {
            app.title_bar.leading.max(14.)
        }),
    ))
    .on_press(Message::DragPreferences);
    let page: Ui = if app.section == Section::Services
        && let Some((p, _)) = &app.editing
    {
        super::services::split(app, p, contents)
    } else {
        scrollable(
            container(container(contents).width(Fill).max_width(704))
                .padding([12, 24])
                .center_x(Fill),
        )
        .id("prefs-scroll")
        .height(Fill)
        .width(Fill)
        .into()
    };
    let footer = row![
        container(
            app.current
                .notice
                .as_ref()
                .map(|v| text(v).size(12).wrapping(text::Wrapping::WordOrGlyph))
        )
        .width(Fill),
        button(container(text(l("Cancel", "取消")).size(13)).center_y(30))
            .on_press(Message::ClosePreferences)
            .style(theme::secondary)
            .padding([0, 18]),
        primary_action(l("Save", "保存"), Some(Message::SavePreferences))
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let detail = column![
        header,
        page,
        iced::widget::rule::horizontal(1),
        container(footer).padding([12, 20])
    ]
    .width(Fill);
    if !wide {
        return detail.into();
    }
    let mut items = column![].spacing(3);
    for tab in App::TABS {
        let active = tab == section;
        let label = text(tab.name(app))
            .size(14)
            .font(if active { STRONG } else { Font::DEFAULT });
        let item = button(
            row![toolbar_icon(tab, app.is_dark(), active), label]
                .align_y(Alignment::Center)
                .spacing(9),
        )
        .padding([8, 10])
        .width(Fill)
        .style(if active {
            theme::selected
        } else {
            theme::quiet
        })
        .on_press(Message::Section(tab));
        items = items.push(item);
    }
    let sidebar = container(column![
        iced::widget::mouse_area(
            container(text(l("Settings", "设置")).size(16).font(STRONG))
                .padding(
                    iced::Padding::new(0.)
                        .left(12.)
                        .top(if cfg!(target_os = "macos") { 30. } else { 0. })
                )
                .width(Fill)
                .center_y(if cfg!(target_os = "macos") { 72. } else { 56. })
        )
        .on_press(Message::DragPreferences),
        scrollable(items).height(Fill)
    ])
    .padding([0, 10])
    .width(188)
    .height(Fill)
    .style(|t| container::background(original_color(t, 0xeff0f3, 0x242529)));
    row![sidebar, iced::widget::rule::vertical(1), detail].into()
}
