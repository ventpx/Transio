use crate::{
    Message,
    settings::{Credentials, Preferences},
};
use iced::Task;
use std::fmt;
use transio_services::{PROFILES, credentials};

/// Values are never included in widget event debug output.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(pub String);
impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret")
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Slot {
    OpenAi,
    Google,
    DeepL,
    Profile(usize),
}
#[derive(Copy, Clone, Debug)]
pub enum Action {
    Load,
    Save,
    Forget,
}

impl Slot {
    fn endpoint(self, p: &Preferences) -> &str {
        match self {
            Self::OpenAi => &p.openai_url,
            Self::Profile(i) if PROFILES[i].custom_endpoint() => p
                .profiles
                .get(PROFILES[i].id)
                .map_or("", |c| c.account.as_str()),
            _ => "",
        }
    }

    pub fn id(self, p: &Preferences) -> Result<String, String> {
        match self {
            Self::OpenAi => credentials::custom_id(self.endpoint(p)).map_err(|e| e.to_string()),
            Self::Google => Ok("GoogleCloudTranslation".into()),
            Self::DeepL => Ok("DeepL".into()),
            Self::Profile(i) if PROFILES[i].custom_endpoint() => {
                let url = transio_services::custom_chat_url(self.endpoint(p))
                    .map_err(|e| e.to_string())?;
                credentials::custom_id(url.as_str())
                    .map(|id| format!("Model:{id}"))
                    .map_err(|e| e.to_string())
            }
            Self::Profile(i) => Ok(PROFILES[i].id.into()),
        }
    }
    pub fn current(self, keys: &Credentials) -> &str {
        match self {
            Self::OpenAi => &keys.openai,
            Self::Google => &keys.google,
            Self::DeepL => &keys.deepl,
            Self::Profile(i) => keys.profiles.get(PROFILES[i].id).map_or("", String::as_str),
        }
    }
    pub fn set(self, keys: &mut Credentials, value: String) {
        match self {
            Self::OpenAi => keys.openai = value,
            Self::Google => keys.google = value,
            Self::DeepL => keys.deepl = value,
            Self::Profile(i) => {
                keys.profiles.insert(PROFILES[i].id.into(), value);
            }
        }
    }
}

#[cfg(windows)]
fn slots() -> impl Iterator<Item = Slot> {
    [Slot::OpenAi, Slot::Google, Slot::DeepL].into_iter().chain(
        PROFILES.iter().enumerate().filter_map(|(i, profile)| {
            (profile.needs_key || profile.custom_endpoint()).then_some(Slot::Profile(i))
        }),
    )
}

#[cfg(windows)]
pub fn restore(
    prefs: &Preferences,
    load: impl Fn(&str) -> Result<Option<String>, credentials::CredentialError>,
) -> (Credentials, Option<String>) {
    let mut keys = Credentials::default();
    let mut warning = None;
    for slot in slots() {
        // An unconfigured custom endpoint has no credential identity yet.
        let Ok(id) = slot.id(prefs) else { continue };
        match load(&id) {
            Ok(Some(value)) => slot.set(&mut keys, value),
            Ok(None) => {}
            Err(e) => warning = Some(e.to_string()),
        }
    }
    (keys, warning)
}

#[cfg(windows)]
pub fn changes(
    previous: &Preferences,
    current: &Credentials,
    prefs: &Preferences,
    draft: &Credentials,
) -> Result<Vec<(String, Secret)>, String> {
    let mut changes = Vec::new();
    for slot in slots() {
        let value = slot.current(draft);
        let old = slot.current(current);
        // Editing an endpoint clears its field even for equivalent URL spellings.
        // Only an explicit clear at the same address should remove a stored key.
        let changed_address = slot.endpoint(previous) != slot.endpoint(prefs);
        if (changed_address && value.is_empty()) || (!changed_address && value == old) {
            continue;
        }
        changes.push((slot.id(prefs)?, Secret(value.to_owned())));
    }
    Ok(changes)
}

#[cfg(windows)]
pub fn persist(changes: &[(String, Secret)]) -> Result<(), String> {
    for (id, value) in changes {
        if value.0.is_empty() {
            credentials::remove(id)
        } else {
            credentials::save(id, &value.0)
        }
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn run(slot: Slot, id: String, action: Action, value: String) -> Task<Message> {
    let target = id.clone();
    Task::perform(
        async move {
            tokio::task::spawn_blocking(move || match action {
                Action::Load => credentials::load(&id).map(|v| v.map(Secret)),
                Action::Save => credentials::save(&id, &value).map(|()| None),
                Action::Forget => credentials::remove(&id).map(|()| None),
            })
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())
        },
        move |result| Message::KeyResult(slot, target.clone(), action, result),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn google_requires_a_separate_key_and_keeps_it_out_of_settings() {
        use crate::{App, Service};
        let p = Preferences::default();
        let empty = Credentials::default();
        assert!(App::configured_provider(&p, &empty, &Service::Google).is_none());
        let (keys, _) = restore(&p, |id| {
            Ok((id == "GoogleCloudTranslation").then(|| "sample-key".into()))
        });
        assert!(App::configured_provider(&p, &keys, &Service::Google).is_some());
        let updates = changes(&p, &empty, &p, &keys).unwrap();
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].0, "GoogleCloudTranslation");
        assert!(!format!("{updates:?}").contains("sample-key"));
        assert!(!serde_json::to_string(&p).unwrap().contains("sample-key"));
    }

    #[cfg(windows)]
    #[test]
    fn upgrade_restores_ocr_keys_even_if_translation_is_off() {
        let prefs: Preferences = serde_json::from_str(
            r#"{"ocr_engine":{"Profile":"MiMo"},"profiles":{"MiMo":{"model":"custom-model"}},"font_size":16}"#,
        ).unwrap();
        let (keys, warning) = restore(&prefs, |id| match id {
            "MiMo" => Ok(Some("test-secret".into())),
            "DeepL" => Err(credentials::CredentialError::Locked),
            _ => Ok(None),
        });
        assert!(warning.is_some());
        assert_eq!(keys.profiles["MiMo"], "test-secret");
        assert!(!prefs.profiles["MiMo"].enabled);
        assert_eq!(prefs.profiles["MiMo"].model, "custom-model");
        assert_eq!(prefs.font_size, 16);
        assert!(changes(&prefs, &keys, &prefs, &keys).unwrap().is_empty());
        let mut edited = keys.clone();
        edited.profiles.clear();
        edited.deepl = "replacement".into();
        let updates = changes(&prefs, &keys, &prefs, &edited).unwrap();
        assert_eq!(updates.len(), 2);
        assert!(updates.iter().any(|(id, s)| id == "MiMo" && s.0.is_empty()));
        assert!(
            updates
                .iter()
                .any(|(id, s)| id == "DeepL" && s.0 == "replacement")
        );
        assert!(!format!("{updates:?}").contains("replacement"));
    }

    #[cfg(windows)]
    #[test]
    fn switching_endpoints_does_not_transfer_or_delete_saved_keys() {
        let old = Preferences::default();
        let new = Preferences {
            openai_url: "https://other.example/v1/chat/completions".into(),
            ..old.clone()
        };
        let old_id = Slot::OpenAi.id(&old).unwrap();
        let load = |id: &str| Ok((id == old_id).then(|| "test-secret".into()));
        let (keys, _) = restore(&old, load);
        let (empty, _) = restore(&new, load);
        assert!(empty.openai.is_empty());
        assert!(changes(&old, &keys, &new, &empty).unwrap().is_empty());
        let equivalent = Preferences {
            openai_url: format!("{}#fragment", old.openai_url),
            ..old.clone()
        };
        assert!(
            changes(&old, &keys, &equivalent, &empty)
                .unwrap()
                .is_empty()
        );
        let updates = changes(&old, &keys, &new, &keys).unwrap();
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].0, Slot::OpenAi.id(&new).unwrap());
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "writes and removes a temporary Windows credential"]
    fn windows_credential_round_trip() {
        let prefs = Preferences {
            openai_url: format!(
                "https://transio-{}.invalid/v1/chat/completions",
                std::process::id()
            ),
            ..Default::default()
        };
        let id = Slot::OpenAi.id(&prefs).unwrap();
        assert!(credentials::load(&id).unwrap().is_none());
        let draft = Credentials {
            openai: "test-secret".into(),
            ..Default::default()
        };
        let empty = Credentials::default();
        persist(&changes(&prefs, &empty, &prefs, &draft).unwrap()).unwrap();
        let load = |name: &str| {
            if name == id {
                credentials::load(name)
            } else {
                Ok(None)
            }
        };
        let (loaded, warning) = restore(&prefs, load);
        persist(&changes(&prefs, &draft, &prefs, &empty).unwrap()).unwrap();
        assert!(warning.is_none());
        assert!(loaded == draft);
        assert!(credentials::load(&id).unwrap().is_none());
    }

    #[test]
    fn compatible_credentials_follow_the_normalized_endpoint() {
        let index = PROFILES
            .iter()
            .position(|profile| profile.custom_endpoint())
            .unwrap();
        let mut prefs = Preferences::default();
        let slot = Slot::Profile(index);
        let mut id = |address: &str| {
            prefs
                .profiles
                .entry(PROFILES[index].id.into())
                .or_default()
                .account = address.into();
            slot.id(&prefs).unwrap()
        };
        let a = id("https://example.org/v1");
        assert_eq!(a, id("https://example.org/v1/chat/completions"));
        assert_ne!(a, id("https://elsewhere.example.org/v1"));
        assert_ne!(
            a,
            credentials::custom_id("https://example.org/v1/chat/completions").unwrap()
        );
    }
}
