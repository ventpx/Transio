use crate::{
    Message,
    settings::{Credentials, Preferences},
};
use easydict_services::{PROFILES, credentials};
use iced::Task;
use std::fmt;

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
