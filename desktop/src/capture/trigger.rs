use super::*;
use iced::keyboard::{Key, Modifiers, key::Named};
use std::time::Duration;

impl Studio {
    pub fn events(&self, cfg: &Config) -> Subscription<Action> {
        let mut subscriptions = vec![];
        #[cfg(target_os = "macos")]
        if cfg.enabled
            && cfg.double
            && !self.recording
            && !self.loading
            && self.screens.is_empty()
            && self.scroll.is_none()
            && self.session.is_none()
        {
            subscriptions.push(Subscription::run(|| {
                iced::stream::channel(1, async |mut out| {
                    use iced::futures::SinkExt;
                    let mut tap = Tap::default();
                    loop {
                        tokio::time::sleep(Duration::from_millis(24)).await;
                        if tap.poll() && out.send(Action::Start).await.is_err() {
                            break;
                        }
                    }
                })
            }));
        }
        #[cfg(not(target_os = "macos"))]
        let _ = cfg;
        #[cfg(not(target_os = "macos"))]
        if !self.pin_radii.is_empty() || self.session.as_ref().is_some_and(|s| s.region.is_none()) {
            subscriptions
                .push(window::resize_events().map(|(id, size)| Action::ResizeSurface(id, size)));
        }
        if self.scroll.is_some() {
            subscriptions.push(iced::time::every(Duration::from_millis(160)).map(|_| Action::Tick));
        }
        if self.active() || self.recording {
            subscriptions.push(iced::event::listen_with(|event, status, id| {
                if let iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                    key,
                    modifiers,
                    ..
                }) = event
                    && (status == iced::event::Status::Ignored || key == Key::Named(Named::Escape))
                {
                    Some(Action::Keys(id, key, modifiers))
                } else {
                    None
                }
            }));
        }
        Subscription::batch(subscriptions)
    }
    pub fn configure(&mut self, a: &Action, id: Option<Id>, cfg: Option<&mut Config>) -> bool {
        let Some(cfg) = cfg else { return false };
        match a {
            Action::Record => self.recording = !self.recording,
            Action::Reset => {
                self.recording = false;
                cfg.shortcut = Config::default().shortcut;
                cfg.double = true;
            }
            Action::Keys(w, key, mods) if Some(*w) == id && self.recording => {
                if key == &Key::Named(Named::Escape) {
                    self.recording = false;
                } else if let Some(combo) = combination(key, *mods) {
                    cfg.shortcut = combo;
                    cfg.double = false;
                    self.recording = false;
                }
            }
            _ => return false,
        }
        true
    }
    pub(super) fn key(&self, id: Id, key: Key, mods: Modifiers) -> Task<Action> {
        if !self.owns(id) {
            return Task::none();
        }
        if self
            .session
            .as_ref()
            .is_some_and(|s| s.id == id && s.reader.open)
        {
            return match key.as_ref() {
                Key::Named(Named::Escape) => Task::done(Action::Read(reader::Command::Close)),
                Key::Character("c") if mods.command() => {
                    Task::done(Action::Read(reader::Command::Copy))
                }
                Key::Character("w") if mods.command() => Task::done(Action::Close(id)),
                _ => Task::none(),
            };
        }
        if key == Key::Named(Named::Escape)
            || matches!(key.as_ref(),Key::Character("w") if mods.command())
        {
            return Task::done(Action::Close(id));
        }
        if self.scroll.as_ref().is_some_and(|s| s.owns(id)) && key == Key::Named(Named::Enter) {
            return Task::done(Action::Finish);
        }
        let Some(session) = self
            .session
            .as_ref()
            .filter(|s| s.id == id && s.resizing.is_none())
        else {
            return Task::none();
        };
        let action = match key.as_ref() {
            Key::Named(Named::Delete | Named::Backspace) => Action::Change(Edit::Delete),
            Key::Named(Named::Enter) if session.typing => Action::Change(Edit::CommitText),
            Key::Named(Named::Enter) => Action::Output(Output::Copy),
            Key::Character("+" | "=" | "-")
                if !mods.command()
                    && !mods.alt()
                    && !session.typing
                    && session.panel == Some(Panel::Properties)
                    && (session.editor.tool != Tool::Select
                        || session.editor.selected.is_some()) =>
            {
                Action::Change(Edit::Width(if key.as_ref() == Key::Character("-") {
                    -1.
                } else {
                    1.
                }))
            }
            Key::Character(c) if mods.command() => match c.to_ascii_lowercase().as_str() {
                "s" => Action::Output(Output::Save),
                "c" => Action::Output(Output::Copy),
                "z" => Action::Change(Edit::Undo(mods.shift())),
                "y" => Action::Change(Edit::Undo(true)),
                _ => return Task::none(),
            },
            _ => return Task::none(),
        };
        Task::done(action)
    }
}
fn combination(key: &Key, mods: Modifiers) -> Option<String> {
    let mut parts = vec![];
    if mods.control() {
        parts.push("Ctrl")
    }
    if mods.alt() {
        parts.push("Alt")
    }
    if mods.logo() {
        parts.push("Super")
    }
    if mods.shift() {
        parts.push("Shift")
    }
    if parts.is_empty() && key != &Key::Named(Named::F1) {
        return None;
    }
    let name = match key.as_ref() {
        Key::Character(c) => c.to_ascii_uppercase(),
        Key::Named(Named::Space) => "Space".into(),
        Key::Named(k) => format!("{k:?}"),
        _ => return None,
    };
    parts.push(&name);
    let value = parts.join("+");
    value
        .parse::<global_hotkey::hotkey::HotKey>()
        .ok()
        .map(|_| value)
}

// Observe only modifier state and event counts. A chord or click between
// presses invalidates the gesture without reading other applications' keys.
#[cfg(target_os = "macos")]
#[derive(Default)]
pub(super) struct Tap {
    down: Option<std::time::Instant>,
    first: Option<std::time::Instant>,
    count: u32,
    blocked: bool,
}
#[cfg(target_os = "macos")]
impl Tap {
    pub fn poll(&mut self) -> bool {
        unsafe extern "C" {
            fn CGEventSourceFlagsState(state: i32) -> u64;
            fn CGEventSourceCounterForEventType(state: i32, kind: u32) -> u32;
        }
        // Combined session (0), key down (10), left/right mouse down (1,3).
        let (flags, count) = unsafe {
            (
                CGEventSourceFlagsState(0),
                [10, 1, 3].into_iter().fold(0u32, |v, k| {
                    v.wrapping_add(CGEventSourceCounterForEventType(0, k))
                }),
            )
        };
        let changed = count != self.count;
        self.count = count;
        self.step(
            std::time::Instant::now(),
            flags & (1 << 20) != 0,
            changed || flags & 0x0e0000 != 0,
        )
    }
    fn step(&mut self, now: std::time::Instant, down: bool, changed: bool) -> bool {
        if changed {
            self.first = None;
            self.down = None;
            self.blocked = down;
        }
        if down {
            if !self.blocked {
                self.down.get_or_insert(now);
            }
        } else {
            self.blocked = false;
            if let Some(start) = self.down.take() {
                if now.duration_since(start) > Duration::from_millis(240) {
                    self.first = None;
                    return false;
                }
                if self
                    .first
                    .take()
                    .is_some_and(|first| now.duration_since(first) < Duration::from_millis(420))
                {
                    return true;
                }
                self.first = Some(now);
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn capture_accepts_f1_or_modified_keys_and_starts_disabled() {
        assert!(!Config::default().enabled);
        assert_eq!(
            combination(&Key::Named(Named::F1), Modifiers::empty()).as_deref(),
            Some("F1")
        );
        assert_eq!(
            combination(&Key::Named(Named::Enter), Modifiers::empty()),
            None
        );
        let key = Key::Character("k".into());
        assert_eq!(combination(&key, Modifiers::empty()), None);
        assert_eq!(
            combination(&key, Modifiers::CTRL | Modifiers::SHIFT).as_deref(),
            Some("Ctrl+Shift+K")
        );
    }
    #[cfg(target_os = "macos")]
    #[test]
    fn double_command_ignores_chords_and_holds() {
        let mut tap = Tap::default();
        let t = std::time::Instant::now();
        let mut step = |ms, down, event| tap.step(t + Duration::from_millis(ms), down, event);
        assert!(!step(0, true, false));
        assert!(!step(70, false, false));
        assert!(!step(120, true, false));
        assert!(step(175, false, false));
        assert!(!step(205, true, false));
        assert!(!step(220, true, true));
        assert!(!step(230, false, false));
        assert!(!step(250, true, false));
        assert!(!step(265, false, false));
        assert!(!step(285, true, false));
        assert!(!step(610, false, false));
    }
}
