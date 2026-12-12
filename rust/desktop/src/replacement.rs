//! Explicit shortcuts for editable macOS selections. No implicit provider fallback.
use super::{App, Message, Preferences, Service, Task};
use easydict_services::{Provider, QueryMode, translate_query};

impl App {
    pub(crate) fn replacement_services(&self, prefs: &Preferences) -> Vec<Service> {
        Self::enabled(prefs)
            .into_iter()
            .filter(|s| self.provider(s).is_some_and(|p| p.is_streaming()))
            .collect()
    }

    pub(crate) fn replace_selection(&mut self, polish: bool) -> Task<Message> {
        if self.replacing || self.editing.is_some() || self.ocr_running {
            return Task::none();
        }
        let p = &self.preferences;
        let name = &p.replacement_models[usize::from(polish)];
        let provider = self
            .replacement_services(p)
            .into_iter()
            .find(|s| s.name() == name)
            .and_then(|s| self.provider(&s));
        let Some(provider) = provider else {
            self.current.notice = Some(
                self.label(
                    "Choose an enabled replacement model in Shortcuts.",
                    "请在快捷键设置中选择已启用的替换模型。",
                )
                .into(),
            );
            return self.activate();
        };
        self.replacing = true;
        let blocked = p.blocked_apps.clone();
        let first = p.primary.clone();
        let second = p.secondary.clone();
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    easydict_platform::replace_selection(&blocked, |input| {
                        tokio::runtime::Handle::current()
                            .block_on(transform(&provider, input, &first, &second, polish))
                    })
                })
                .await
                .map_err(|e| e.to_string())?
            },
            Message::Replaced,
        )
    }
}

async fn transform(
    provider: &Provider,
    input: &str,
    first: &str,
    second: &str,
    polish: bool,
) -> Result<String, String> {
    let source = easydict_services::detect_language(input).unwrap_or("auto");
    let target = if source.split('-').next() == first.split('-').next() {
        second
    } else {
        first
    };
    let mode = if polish {
        QueryMode::Polishing
    } else {
        QueryMode::Translation
    };
    let response = tokio::time::timeout(
        std::time::Duration::from_secs(60),
        translate_query(provider, input, source, target, mode, |_| {}),
    )
    .await
    .map_err(|_| "Selection request timed out.")?
    .map_err(|e| e.to_string())?;
    Ok(response.text)
}
