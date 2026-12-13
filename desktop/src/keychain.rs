use crate::{
    Message,
    settings::{Credentials, Preferences},
};
use iced::Task;
use std::fmt;
use transio_services::{PROFILES, credentials};

/// Values are never included in widget event debug output.
#[derive(Clone)]
pub struct Secret(pub String);
impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret")
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Slot {
    OpenAi,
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
    pub fn id(self, p: &Preferences) -> Result<String, String> {
        match self {
            Self::OpenAi => credentials::custom_id(&p.openai_url).map_err(|e| e.to_string()),
            Self::DeepL => Ok("DeepL".into()),
            Self::Profile(i) if PROFILES[i].custom_endpoint() => {
                let address = p
                    .profiles
                    .get(PROFILES[i].id)
                    .map_or("", |c| c.account.as_str());
                let url = transio_services::custom_chat_url(address).map_err(|e| e.to_string())?;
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
            Self::DeepL => &keys.deepl,
            Self::Profile(i) => keys.profiles.get(PROFILES[i].id).map_or("", String::as_str),
        }
    }
    pub fn set(self, keys: &mut Credentials, value: String) {
        match self {
            Self::OpenAi => keys.openai = value,
            Self::DeepL => keys.deepl = value,
            Self::Profile(i) => {
                keys.profiles.insert(PROFILES[i].id.into(), value);
            }
        }
    }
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
