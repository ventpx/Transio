use crate::{Message, tray::Item};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState, hotkey::HotKey};
use iced::Subscription;
use std::sync::{Arc, OnceLock, RwLock};

pub const PREVIEW: usize = if cfg!(target_os = "macos") { 11 } else { 9 };
pub const COUNT: usize = PREVIEW + 3;

pub fn read_keys<'de, D: serde::Deserializer<'de>>(d: D) -> Result<[String; COUNT], D::Error> {
    use serde::Deserialize;
    let keys = Vec::<String>::deserialize(d)?;
    if !matches!(keys.len(), 9 | 11 | 12 | 14) {
        return Err(serde::de::Error::custom("Invalid global shortcuts"));
    }
    let mut result = defaults();
    let base = if matches!(keys.len(), 11 | 14) { 11 } else { 9 };
    let common = base.min(PREVIEW);
    result[..common].clone_from_slice(&keys[..common]);
    if keys.len() > base {
        result[PREVIEW..].clone_from_slice(&keys[base..]);
    }
    Ok(result)
}

pub fn defaults() -> [String; COUNT] {
    [
        "Alt+A",
        "Alt+D",
        "Alt+S",
        "",
        "Alt+F",
        "",
        "",
        "Alt+Shift+S",
        "",
        #[cfg(target_os = "macos")]
        "",
        #[cfg(target_os = "macos")]
        "",
        "",
        "",
        "",
    ]
    .map(String::from)
}

pub const NAMES: [(&str, &str); COUNT] = [
    ("Input translation", "输入翻译"),
    ("Translate selection", "划词翻译"),
    ("Screenshot translation", "截图翻译"),
    ("Translate clipboard", "剪贴板翻译"),
    ("Mini window", "迷你窗口"),
    ("Fixed window", "固定窗口"),
    ("Show favorites", "显示收藏"),
    ("Silent screenshot OCR", "静默截图识别"),
    ("Toggle lookup icon", "切换划词图标"),
    #[cfg(target_os = "macos")]
    ("Translate and replace", "翻译并替换"),
    #[cfg(target_os = "macos")]
    ("Polish and replace", "润色并替换"),
    ("Open OCR preview", "显示 OCR 预览"),
    ("Preview screenshot", "截图 OCR 预览"),
    ("Preview clipboard image", "剪贴板 OCR 预览"),
];

// Global dispatch and the tray must agree even when the menu order changes.
pub(super) fn tray_item(index: usize) -> Option<Item> {
    match index {
        0 => Some(Item::Show),
        1 => Some(Item::Selection),
        2 => Some(Item::Screenshot),
        3 => Some(Item::Clipboard),
        4 => Some(Item::Mini),
        5 => Some(Item::Fixed),
        6 => Some(Item::Favorites),
        7 => Some(Item::Ocr),
        8 => Some(Item::Auto),
        COUNT => Some(Item::Studio),
        PREVIEW => Some(Item::Preview),
        _ => None,
    }
}

fn message(index: usize) -> Message {
    match index {
        #[cfg(target_os = "macos")]
        9 | 10 => Message::Replace(index == 10),
        i if i == PREVIEW + 1 => Message::Preview(crate::preview::Action::Capture),
        i if i == PREVIEW + 2 => Message::Preview(crate::preview::Action::Clipboard),
        _ => tray_item(index).expect("registered tray action").message(),
    }
}

static EVENTS: OnceLock<async_channel::Receiver<usize>> = OnceLock::new();

pub struct Shortcuts {
    manager: Option<GlobalHotKeyManager>,
    active: Arc<RwLock<Vec<(HotKey, usize)>>>,
    pub unavailable: Vec<String>,
}

fn parse(keys: &[String]) -> Result<Vec<(HotKey, usize)>, String> {
    let mut found = Vec::new();
    for (index, key) in keys.iter().enumerate() {
        if key.trim().is_empty() {
            continue;
        }
        let hot = key.trim().parse::<HotKey>().map_err(|e| e.to_string())?;
        if hot.mods.is_empty() && !(index == COUNT && hot.key == global_hotkey::hotkey::Code::F1) {
            return Err(format!("{key} · Modifier required / 需要修饰键"));
        }
        if found.iter().any(|(h, _)| *h == hot) {
            return Err(format!("{key} · Duplicate shortcut / 快捷键重复"));
        }
        found.push((hot, index));
    }
    Ok(found)
}

impl Shortcuts {
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    pub(super) fn registered(&self) -> Vec<(HotKey, usize)> {
        self.active
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn install(keys: &[String]) -> Self {
        let mut owner = Self {
            manager: None,
            active: Default::default(),
            unavailable: vec![],
        };
        #[cfg(target_os = "linux")]
        if std::env::var_os("WAYLAND_DISPLAY").is_some() {
            return owner;
        }
        let manager = match GlobalHotKeyManager::new() {
            Ok(m) => m,
            Err(e) => {
                owner.unavailable.push(e.to_string());
                return owner;
            }
        };
        let (send, receive) = async_channel::bounded(16);
        let _ = EVENTS.set(receive);
        let active = owner.active.clone();
        GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
            if event.state == HotKeyState::Pressed
                && let Ok(keys) = active.read()
                && let Some((_, index)) = keys.iter().find(|(key, _)| key.id() == event.id)
            {
                let _ = send.try_send(*index);
            }
        }));
        // A bad capture binding in an imported config must not
        // disable the existing translation shortcuts at launch.
        let parsed = parse(keys).or_else(|error| {
            if keys.len() == COUNT + 1 {
                owner.unavailable.push(error);
                parse(&keys[..COUNT])
            } else {
                Err(error)
            }
        });
        match parsed {
            Ok(keys) => {
                for (key, index) in keys {
                    match manager.register(key) {
                        Ok(()) => owner.active.write().unwrap().push((key, index)),
                        Err(e) => owner.unavailable.push(format!("{key}: {e}")),
                    }
                }
            }
            Err(e) => owner.unavailable.push(e),
        }
        owner.manager = Some(manager);
        owner
    }

    // Register new combinations first, preserving current hotkeys if any registration fails.
    pub fn change(&mut self, keys: &[String]) -> Result<(), String> {
        let desired = parse(keys)?;
        let Some(manager) = &self.manager else {
            return Ok(());
        };
        let old = self.active.read().map_err(|e| e.to_string())?.clone();
        let mut acquired = Vec::new();
        for &(key, _) in &desired {
            if old.iter().any(|(k, _)| *k == key) {
                continue;
            }
            if let Err(e) = manager.register(key) {
                let _ = manager.unregister_all(&acquired);
                return Err(format!("{key}: {e}"));
            }
            acquired.push(key);
        }
        for &(k, _) in &old {
            if !desired.iter().any(|(key, _)| *key == k) {
                let _ = manager.unregister(k);
            }
        }
        *self.active.write().map_err(|e| e.to_string())? = desired;
        self.unavailable.clear();
        Ok(())
    }

    pub fn events(&self, _studio: Option<&str>) -> Subscription<Message> {
        #[cfg(target_os = "linux")]
        if std::env::var_os("WAYLAND_DISPLAY").is_some() {
            return wayland_events(_studio.map(str::to_owned));
        }
        if self.manager.is_none() {
            return Subscription::none();
        }
        Subscription::run(|| EVENTS.get().expect("shortcuts are installed").clone()).map(message)
    }
}

#[cfg(target_os = "linux")]
fn wayland_events(studio: Option<String>) -> Subscription<Message> {
    use ashpd::desktop::global_shortcuts::{GlobalShortcuts, NewShortcut};
    use iced::futures::{SinkExt, StreamExt};
    Subscription::run_with(studio, |studio| {
        let studio = studio.clone();
        iced::stream::channel(8, async move |mut messages| {
            let events = async {
                let portal = GlobalShortcuts::new().await?;
                let session = portal.create_session().await?;
                let shortcuts = portal.list_shortcuts(&session).await?.response()?;
                let mut activated = portal.receive_activated().await?;
                let capture = studio.as_ref().filter(|v| !v.is_empty());
                let mut bindings = vec![];
                if shortcuts.shortcuts().is_empty() {
                    bindings.extend([
                        NewShortcut::new("input", "Transio: input translation")
                            .preferred_trigger("ALT+a"),
                        NewShortcut::new("selection", "Transio: translate selection")
                            .preferred_trigger("ALT+d"),
                        NewShortcut::new("screenshot", "Transio: screenshot OCR")
                            .preferred_trigger("ALT+s"),
                    ]);
                }
                if let Some(key) = capture
                    && !shortcuts.shortcuts().iter().any(|s| s.id() == "annotate")
                {
                    let trigger = key
                        .replace("Ctrl+", "CTRL+")
                        .replace("Shift+", "SHIFT+")
                        .replace("Alt+", "ALT+")
                        .replace("Super+", "LOGO+");
                    bindings.push(
                        NewShortcut::new("annotate", "Transio: capture & annotate")
                            .preferred_trigger(trigger.as_str()),
                    );
                }
                if !bindings.is_empty() {
                    portal
                        .bind_shortcuts(&session, &bindings, None)
                        .await?
                        .response()?;
                }
                while let Some(event) = activated.next().await {
                    let msg = match event.shortcut_id() {
                        "input" => Message::Show,
                        "selection" => Message::Selection,
                        "screenshot" => Message::Capture,
                        "annotate" if capture.is_some() => Item::Studio.message(),
                        _ => continue,
                    };
                    if messages.send(msg).await.is_err() {
                        break;
                    }
                }
                Ok::<(), ashpd::Error>(())
            }
            .await;
            if let Err(e) = events {
                let _ = messages.send(Message::ShortcutError(e.to_string())).await;
            }
        })
    })
}

/// Query-window actions from ShortcutManager+Default.swift.
pub fn local(key: iced::keyboard::Key<&str>, mods: iced::keyboard::Modifiers) -> Option<Message> {
    use iced::keyboard::{Key, key::Named};
    if !mods.command() {
        return None;
    }
    if let Key::Named(Named::Enter) = key {
        return (!mods.shift()).then_some(Message::BrowserSearch);
    }
    let Key::Character(name) = key else {
        return None;
    };
    let action = match (name.to_ascii_lowercase().as_str(), mods.shift()) {
        ("o", true) => Message::Preview(crate::preview::Action::Open),
        ("k", true) => Message::Clear,
        ("k", false) => Message::ClearInput,
        ("c", true) => Message::CopyInput,
        ("j", true) => Message::CopyFirst,
        ("i", false) => Message::FocusInput,
        ("s", _) => Message::SpeakInput,
        ("r", _) => Message::Submit,
        ("t", _) => Message::Swap,
        ("p", _) => Message::Pin,
        ("y" | "w", _) => Message::HidePane,
        ("+" | "=", _) => Message::FontStep(1),
        ("-", _) => Message::FontStep(-1),
        ("a", true) => Message::AnkiFirst,
        ("f", true) => Message::Favorites,
        ("f", false) => Message::Find,
        ("i", true) => Message::Migrate(true),
        (",", _) => Message::OpenPreferences,
        ("/", false) => Message::Actions,
        (n, _) if matches!(n, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9") => {
            Message::Number(usize::from(n.as_bytes()[0] - b'1'))
        }
        _ => return None,
    };
    Some(action)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn migrating_shortcuts_keeps_previous_keys_and_leaves_replacement_opt_in() {
        let mut keys = defaults()[..9].to_vec();
        keys[0] = "Alt+M".into();
        let p: crate::Preferences =
            serde_json::from_value(serde_json::json!({"keys": keys})).unwrap();
        assert_eq!(p.keys[..9], keys);
        assert!(p.keys[9..].iter().all(String::is_empty));
        assert!(p.replacement_models.iter().all(String::is_empty));
    }

    #[test]
    fn capture_binding_is_separate_from_legacy_translation_keys() {
        let mut prefs = crate::Preferences::default();
        assert_eq!(prefs.active_keys(), defaults());
        prefs.capture.enabled = true;
        #[cfg(not(target_os = "macos"))]
        assert_eq!(prefs.capture.shortcut, "F1");
        assert_eq!(prefs.keys[2], "Alt+S");
        prefs.capture.shortcut = "F1".into();
        let active = prefs.active_keys();
        assert_eq!(parse(&active).unwrap().last().unwrap().1, COUNT);
        assert_eq!(tray_item(COUNT), Some(Item::Studio));
        assert_eq!(tray_item(2), Some(Item::Screenshot));
        prefs.capture.shortcut = "Ctrl+F1".into();
        let saved: crate::Preferences =
            serde_json::from_value(serde_json::to_value(&prefs).unwrap()).unwrap();
        assert_eq!(saved.capture.shortcut, "Ctrl+F1");
        assert!(parse(&saved.active_keys()).is_ok());
        prefs.capture.shortcut = "A".into();
        assert!(parse(&prefs.active_keys()).is_err());
        prefs.capture.shortcut = "Alt+S".into();
        assert!(parse(&prefs.active_keys()).is_err());
        prefs.capture.enabled = false;
        assert_eq!(prefs.active_keys(), defaults());
    }

    #[test]
    fn ambiguous_and_unmodified_keys_are_rejected_before_registration() {
        let mut keys = defaults();
        keys[4] = "Alt+KeyA".into();
        assert!(parse(&keys).is_err());
        keys[4] = "A".into();
        assert!(parse(&keys).is_err());
        keys[4] = "Ctrl+Alt+A".into();
        assert_eq!(parse(&keys).unwrap().len(), 5);
    }
}
