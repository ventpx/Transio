use super::{Message, shortcuts::Shortcuts};
#[cfg(any(target_os = "macos", target_os = "windows"))]
use global_hotkey::hotkey::HotKey;
use iced::Subscription;
use std::sync::OnceLock;
#[cfg(any(target_os = "macos", target_os = "windows"))]
use tray_icon::menu::{Menu, MenuId, MenuItem, accelerator::Accelerator};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(super) enum Item {
    Show,
    Selection,
    Screenshot,
    Studio,
    Recent,
    Color,
    Clipboard,
    Mini,
    Fixed,
    Image,
    Ocr,
    Preview,
    ClipboardImage,
    Favorites,
    Auto,
    Settings,
    Quit,
}

impl Item {
    fn visible(self, enabled: bool) -> bool {
        enabled || !matches!(self, Self::Studio | Self::Recent | Self::Color)
    }
    pub(super) fn message(self) -> Message {
        match self {
            Self::Show => Message::Show,
            Self::Selection => Message::Selection,
            Self::Studio => Message::Studio(crate::capture::Action::Start),
            Self::Recent => Message::Studio(crate::capture::Action::Library),
            Self::Color => Message::Studio(crate::capture::Action::Color),
            Self::Screenshot => Message::Capture,
            Self::Clipboard => Message::Clipboard,
            Self::Mini => Message::Window(crate::WindowKind::Mini, None),
            Self::Fixed => Message::Window(crate::WindowKind::Fixed, None),
            Self::Image => Message::PickImage,
            Self::ClipboardImage => Message::ClipboardOcr,
            Self::Ocr => Message::CaptureOnly,
            Self::Preview => Message::Preview(crate::preview::Action::Open),
            Self::Favorites => Message::Favorites,
            Self::Auto => Message::ToggleSelection,
            Self::Settings => Message::TraySettings,
            Self::Quit => Message::Quit,
        }
    }
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
impl Item {
    // The event handler lives for the whole process, across menu rebuilds.
    fn menu_id(self) -> MenuId {
        format!("transio.tray.{self:?}").into()
    }

    fn accelerator(self, registered: &[(HotKey, usize)]) -> Option<Accelerator> {
        if let Some((key, _)) = registered
            .iter()
            .find(|(_, index)| crate::shortcuts::tray_item(*index) == Some(self))
        {
            return key.to_string().parse().ok();
        }
        // Show the query-window equivalent only if a global binding doesn't override it.
        let local = match self {
            Self::Mini => "CmdOrCtrl+2",
            Self::Fixed => "CmdOrCtrl+3",
            Self::Preview => "CmdOrCtrl+Shift+O",
            Self::Favorites => "CmdOrCtrl+Shift+F",
            Self::Settings => "CmdOrCtrl+,",
            #[cfg(target_os = "macos")]
            Self::Quit => "Cmd+Q",
            _ => return None,
        };
        let key = local.parse::<HotKey>().ok()?;
        if registered.iter().any(|(other, _)| *other == key) {
            return None;
        }
        local.parse().ok()
    }
}

fn items(zh: bool) -> [(Item, &'static str); 17] {
    [
        (
            Item::Studio,
            if zh {
                "截图与标注"
            } else {
                "Capture & Annotate"
            },
        ),
        (
            Item::Color,
            if zh {
                "屏幕取色"
            } else {
                "Pick Screen Color"
            },
        ),
        (
            Item::Recent,
            if zh {
                "截图历史"
            } else {
                "Capture History"
            },
        ),
        (
            Item::Show,
            if zh {
                "输入翻译"
            } else {
                "Input translation"
            },
        ),
        (
            Item::Selection,
            if zh {
                "划词翻译"
            } else {
                "Translate selection"
            },
        ),
        (
            Item::Screenshot,
            if zh { "截图翻译" } else { "Screenshot OCR" },
        ),
        (
            Item::Clipboard,
            if zh {
                "剪贴板翻译"
            } else {
                "Translate clipboard"
            },
        ),
        (
            Item::ClipboardImage,
            if zh {
                "剪贴板图片识别"
            } else {
                "Clipboard OCR"
            },
        ),
        (
            Item::Image,
            if zh {
                "打开图片…"
            } else {
                "Open image…"
            },
        ),
        (
            Item::Ocr,
            if zh {
                "静默截图识别"
            } else {
                "Silent screenshot OCR"
            },
        ),
        (Item::Preview, if zh { "OCR 预览" } else { "OCR Preview" }),
        (Item::Mini, if zh { "迷你窗口" } else { "Mini window" }),
        (Item::Fixed, if zh { "固定窗口" } else { "Fixed window" }),
        (
            Item::Auto,
            if zh {
                "切换划词图标"
            } else {
                "Toggle selection icon"
            },
        ),
        (Item::Favorites, if zh { "收藏" } else { "Favorites" }),
        (Item::Settings, if zh { "设置…" } else { "Preferences…" }),
        (Item::Quit, if zh { "退出 Transio" } else { "Quit Transio" }),
    ]
}

#[cfg(target_os = "macos")]
const ICON: &[u8] = include_bytes!("../assets/TransioTemplate.png");
#[cfg(not(target_os = "macos"))]
const ICON: &[u8] = include_bytes!("../assets/Transio-32.png");

#[cfg(any(target_os = "macos", target_os = "windows"))]
pub struct Tray(Option<tray_icon::TrayIcon>);
#[cfg(target_os = "linux")]
pub struct Tray((bool, bool));

#[cfg(target_os = "macos")]
pub(super) fn configure_dock(id: iced::window::Id, tray_active: bool) -> iced::Task<Message> {
    // LSUIElement covers the bundle. After launch, winit also needs this for
    // standalone binaries. Keep a Dock entry if the menu bar item failed.
    iced::window::run(id, move |_| {
        use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
        let Some(mtm) = objc2::MainThreadMarker::new() else {
            return;
        };
        let app = NSApplication::sharedApplication(mtm);
        let policy = if tray_active {
            NSApplicationActivationPolicy::Accessory
        } else {
            NSApplicationActivationPolicy::Regular
        };
        if app.activationPolicy() != policy {
            app.setActivationPolicy(policy);
        }
    })
    .discard()
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
impl Tray {
    fn menu(zh: bool, enabled: bool, registered: &[(HotKey, usize)]) -> Option<Menu> {
        let menu = Menu::new();
        for (action, label) in items(zh) {
            if !action.visible(enabled) {
                continue;
            }
            let item = MenuItem::with_id(action.menu_id(), label, true, None);
            menu.append(&item).ok()?;
            // A key the native menu cannot render must not disable the tray.
            if let Some(key) = action.accelerator(registered) {
                let _ = item.set_accelerator(Some(key));
            }
        }
        Some(menu)
    }

    pub fn refresh(&mut self, zh: bool, shortcuts: &Shortcuts, enabled: bool) {
        // Rebuild to clear removed shortcuts as well as updating localized titles.
        if let Some(tray) = &self.0
            && let Some(menu) = Self::menu(zh, enabled, &shortcuts.registered())
        {
            tray.set_menu(Some(Box::new(menu)));
        }
    }

    pub fn install(zh: bool, shortcuts: &Shortcuts, enabled: bool) -> Self {
        use tray_icon::{Icon, TrayIconBuilder, menu::MenuEvent};
        let build = || -> Option<tray_icon::TrayIcon> {
            let menu = Self::menu(zh, enabled, &shortcuts.registered())?;
            let (tx, rx) = async_channel::bounded(16);
            let actions = items(zh).map(|(action, _)| (action.menu_id(), action));
            let rgba = image::load_from_memory(ICON).ok()?.into_rgba8();
            let (width, height) = rgba.dimensions();
            let builder = TrayIconBuilder::new();
            // The 2x mask occupies 18 points. AppKit supplies the foreground
            // color, including when the menu is open or the wallpaper changes.
            #[cfg(target_os = "macos")]
            let builder = builder.with_icon_templated(
                Icon::from_rgba_with_scale(rgba.into_raw(), width, height, 2.0).ok()?,
            );
            #[cfg(target_os = "windows")]
            let builder = builder.with_icon(Icon::from_rgba(rgba.into_raw(), width, height).ok()?);
            let tray = builder
                .with_tooltip("Transio")
                .with_menu(Box::new(menu))
                .build()
                .ok()?;
            let _ = TRAY_EVENTS.set(rx);
            MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |event: MenuEvent| {
                if let Some((_, action)) = actions.iter().find(|(id, _)| *id == event.id) {
                    let _ = tx.try_send(*action);
                }
            })));
            Some(tray)
        };
        Self(build())
    }
    pub fn active(&self) -> bool {
        self.0.is_some()
    }
    pub fn events(&self) -> Subscription<Message> {
        if !self.active() {
            return Subscription::none();
        }
        Subscription::run(|| TRAY_EVENTS.get().expect("tray was installed").clone())
            .map(Item::message)
    }
}
#[cfg(any(target_os = "macos", target_os = "windows"))]
static TRAY_EVENTS: OnceLock<async_channel::Receiver<Item>> = OnceLock::new();

#[cfg(all(test, any(target_os = "macos", target_os = "windows")))]
mod tests {
    use super::*;
    use crate::shortcuts::{PREVIEW, defaults};

    #[test]
    fn menu_uses_registered_keys_and_falls_back_to_window_shortcuts() {
        let keys: Vec<_> = defaults()
            .iter()
            .enumerate()
            .filter_map(|(i, key)| Some((key.parse().ok()?, i)))
            .collect();
        for (action, expected) in [
            (Item::Show, "Alt+A"),
            (Item::Selection, "Alt+D"),
            (Item::Screenshot, "Alt+S"),
            (Item::Ocr, "Alt+Shift+S"),
            (Item::Mini, "Alt+F"),
            (Item::Fixed, "CmdOrCtrl+3"),
            (Item::Settings, "CmdOrCtrl+,"),
            (Item::Preview, "CmdOrCtrl+Shift+O"),
            (Item::Favorites, "CmdOrCtrl+Shift+F"),
            #[cfg(target_os = "macos")]
            (Item::Quit, "Cmd+Q"),
        ] {
            assert_eq!(action.accelerator(&keys), Some(expected.parse().unwrap()));
        }
        assert_eq!(Item::Selection.accelerator(&[]), None);
        assert_eq!(
            Item::Mini.accelerator(&[]),
            Some("CmdOrCtrl+2".parse().unwrap())
        );
    }

    #[test]
    fn overrides_do_not_label_unrelated_or_shadowed_commands() {
        let keys = [
            ("CmdOrCtrl+3".parse().unwrap(), 3),
            ("Alt+Shift+P".parse().unwrap(), PREVIEW),
            ("Alt+I".parse().unwrap(), PREVIEW + 2),
        ];
        assert_eq!(
            Item::Clipboard.accelerator(&keys),
            Some("CmdOrCtrl+3".parse().unwrap())
        );
        assert_eq!(
            Item::Preview.accelerator(&keys),
            Some("Alt+Shift+P".parse().unwrap())
        );
        for item in [Item::Fixed, Item::Image, Item::ClipboardImage, Item::Auto] {
            assert_eq!(item.accelerator(&keys), None);
        }
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use iced::futures::SinkExt;
    use ksni::TrayMethods;

    struct Indicator {
        send: async_channel::Sender<Message>,
        zh: bool,
        enabled: bool,
    }

    impl ksni::Tray for Indicator {
        fn id(&self) -> String {
            "com.ventpx.Transio".into()
        }
        fn title(&self) -> String {
            "Transio".into()
        }
        fn icon_pixmap(&self) -> Vec<ksni::Icon> {
            static ICON_DATA: OnceLock<Vec<ksni::Icon>> = OnceLock::new();
            ICON_DATA
                .get_or_init(|| {
                    let Ok(image) = image::load_from_memory(ICON) else {
                        return Vec::new();
                    };
                    let mut data = image.into_rgba8().into_raw();
                    for px in data.as_chunks_mut::<4>().0 {
                        px.rotate_right(1);
                    }
                    vec![ksni::Icon {
                        width: 32,
                        height: 32,
                        data,
                    }]
                })
                .clone()
        }
        fn activate(&mut self, _x: i32, _y: i32) {
            let _ = self.send.try_send(Message::Show);
        }
        fn watcher_online(&self) {
            let _ = self.send.try_send(Message::TrayActive(true));
        }
        fn watcher_offline(&self, _: ksni::OfflineReason) -> bool {
            let _ = self.send.try_send(Message::TrayActive(false));
            true
        }
        fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
            items(self.zh)
                .into_iter()
                .filter(|(action, _)| action.visible(self.enabled))
                .map(|(action, label)| {
                    ksni::menu::StandardItem {
                        label: label.into(),
                        activate: Box::new(move |tray: &mut Self| {
                            let _ = tray.send.try_send(action.message());
                        }),
                        ..Default::default()
                    }
                    .into()
                })
                .collect()
        }
    }
    impl Tray {
        pub fn install(zh: bool, _shortcuts: &Shortcuts, enabled: bool) -> Self {
            Self((zh, enabled))
        }
        pub fn refresh(&mut self, zh: bool, _shortcuts: &Shortcuts, enabled: bool) {
            self.0 = (zh, enabled);
        }
        pub fn active(&self) -> bool {
            false
        }
        pub fn events(&self) -> Subscription<Message> {
            Subscription::run_with(self.0, |zh| {
                let (zh, enabled) = *zh;
                iced::stream::channel(8, async move |mut out| {
                    let (send, recv) = async_channel::bounded(16);
                    let Ok(_handle) = (Indicator { send, zh, enabled }).spawn().await else {
                        return;
                    };
                    while let Ok(message) = recv.recv().await {
                        if out.send(message).await.is_err() {
                            break;
                        }
                    }
                })
            })
        }
    }
}
