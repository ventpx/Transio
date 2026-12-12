use crate::Message;
use global_hotkey::{
    GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState,
    hotkey::{Code, HotKey, Modifiers},
};
use iced::Subscription;
use std::sync::OnceLock;

#[derive(Copy, Clone)]
enum Action {
    Input,
    Selection,
    Screenshot,
}

static EVENTS: OnceLock<async_channel::Receiver<Action>> = OnceLock::new();

pub struct Shortcuts {
    // The native manager owns the key registrations for the lifetime of the window.
    _manager: Option<GlobalHotKeyManager>,
    pub unavailable: Vec<String>,
}

impl Shortcuts {
    pub fn install() -> Self {
        #[cfg(target_os = "linux")]
        if std::env::var_os("WAYLAND_DISPLAY").is_some() {
            return Self {
                _manager: None,
                unavailable: vec![],
            };
        }
        let manager = match GlobalHotKeyManager::new() {
            Ok(m) => m,
            Err(e) => {
                return Self {
                    _manager: None,
                    unavailable: vec![e.to_string()],
                };
            }
        };
        let (send, receive) = async_channel::bounded(16);
        let _ = EVENTS.set(receive);
        let mut unavailable = Vec::new();
        let mut installed = Vec::new();
        for (key, label, action) in [
            (Code::KeyA, "Alt+A", Action::Input),
            (Code::KeyD, "Alt+D", Action::Selection),
            (Code::KeyS, "Alt+S", Action::Screenshot),
        ] {
            let hotkey = HotKey::new(Some(Modifiers::ALT), key);
            match manager.register(hotkey) {
                Ok(()) => installed.push((hotkey.id(), action)),
                Err(e) => unavailable.push(format!("{label}: {e}")),
            }
        }
        GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
            if event.state == HotKeyState::Pressed
                && let Some((_, action)) = installed.iter().find(|(id, _)| *id == event.id)
            {
                let _ = send.try_send(*action);
            }
        }));
        Self {
            _manager: Some(manager),
            unavailable,
        }
    }

    pub fn events(&self) -> Subscription<Message> {
        #[cfg(target_os = "linux")]
        if std::env::var_os("WAYLAND_DISPLAY").is_some() {
            return wayland_events();
        }

        if self._manager.is_none() {
            return Subscription::none();
        }
        Subscription::run(|| EVENTS.get().expect("shortcuts are installed").clone()).map(
            |a| match a {
                Action::Input => Message::Show,
                Action::Selection => Message::Selection,
                Action::Screenshot => Message::Capture,
            },
        )
    }
}

#[cfg(target_os = "linux")]
fn wayland_events() -> Subscription<Message> {
    use ashpd::desktop::global_shortcuts::{GlobalShortcuts, NewShortcut};
    use iced::futures::{SinkExt, StreamExt};
    Subscription::run(|| {
        iced::stream::channel(8, async |mut messages| {
            let events = async {
                let portal = GlobalShortcuts::new().await?;
                let session = portal.create_session().await?;
                let shortcuts = portal.list_shortcuts(&session).await?.response()?;
                let mut activated = portal.receive_activated().await?;
                if shortcuts.shortcuts().is_empty() {
                    let bindings = [
                        NewShortcut::new("input", "Easydict: input translation")
                            .preferred_trigger("ALT+a"),
                        NewShortcut::new("selection", "Easydict: translate selection")
                            .preferred_trigger("ALT+d"),
                        NewShortcut::new("screenshot", "Easydict: screenshot OCR")
                            .preferred_trigger("ALT+s"),
                    ];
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
