//! On-device OCR for the original crop. Only an explicit translation request
//! may forward the recognized text to the user's service.
use super::{Action, Session, clipboard, err};
use crate::{App, Message, WindowKind, provider_result};
use iced::{Task, task, widget::text_editor, window::Id};
use std::sync::Arc;
use transio_platform::OcrPage;

#[derive(Clone, Debug)]
pub enum Command {
    Original,
    Translate,
    Close,
    Select(text_editor::Action),
    Line(Option<usize>),
    Copy,
    Recognized(Id, Result<Arc<OcrPage>, String>),
    Translated(Id, Result<String, String>),
}

#[derive(Default)]
pub(super) struct Reader {
    pub open: bool,
    pub translated: bool,
    pub page: Option<Arc<OcrPage>>,
    pub line: Option<usize>,
    pub editor: text_editor::Content,
    pub copied: bool,
    pub error: Option<String>,
    pub service: String,
    translation: Option<String>,
    job: Option<(Id, task::Handle)>,
}

impl Reader {
    pub fn close(&mut self) {
        if self.open {
            // Retain the OCR result for reopening, release the text layout.
            *self = Self {
                page: self.page.take(),
                ..Default::default()
            };
        }
    }

    pub fn pending(&self) -> bool {
        self.job.is_some()
    }

    fn finish(&mut self, id: Id) -> bool {
        self.job.take_if(|(token, _)| *token == id).is_some()
    }

    fn original(&self) -> &str {
        let Some(page) = &self.page else { return "" };
        self.line
            .and_then(|index| page.bands.iter().flatten().flatten().nth(index))
            .map_or(&page.text, |line| &line.text)
    }

    fn display(&mut self) {
        self.copied = false;
        let text = if self.translated {
            self.translation.as_deref().unwrap_or_default()
        } else {
            self.original()
        };
        self.editor = text_editor::Content::with_text(text);
    }

    fn copy_text(&self) -> String {
        self.editor
            .selection()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| self.editor.text())
    }

    fn run(&mut self, id: Id, task: Task<Command>) -> Task<Message> {
        let (task, handle) = task.abortable();
        self.job = Some((id, handle.abort_on_drop()));
        task.map(|cmd| Message::Studio(Action::Read(cmd)))
    }
}

impl Session {
    fn recognize(&mut self, language: String) -> Task<Message> {
        let base = self.base.clone();
        let crop = self.source_crop();
        let id = Id::unique();
        self.reader.run(
            id,
            Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || {
                        let dir = tempfile::tempdir().map_err(err)?;
                        let file = dir.path().join("selection.png");
                        let base = match crop {
                            Some(r) => r.selection(&base)?,
                            None => base,
                        };
                        base.save(&file).map_err(err)?;
                        transio_platform::preview_image(&file, &language).map(Arc::new)
                    })
                    .await
                    .map_err(err)?
                },
                move |result| Command::Recognized(id, result),
            ),
        )
    }
}

impl App {
    pub(crate) fn read_capture(&mut self, cmd: Command) -> Task<Message> {
        let paint = if matches!(cmd, Command::Original | Command::Translate)
            && let Some(s) = self.studio.session.as_mut().filter(|s| s.typing && !s.busy)
        {
            s.typing = false;
            s.repaint().map(Message::Studio)
        } else {
            Task::none()
        };
        Task::batch([paint, self.update_reader(cmd)])
    }

    fn update_reader(&mut self, cmd: Command) -> Task<Message> {
        use Command::*;
        let chinese = self.preferences.chinese;
        let Some(session) = self.studio.session.as_mut().filter(|s| !s.busy) else {
            return Task::none();
        };
        let r = &mut session.reader;
        match cmd {
            Close => {
                r.close();
                return Task::none();
            }
            Original | Translate => {
                self.studio.notice = None;
                session.panel = None;
                r.open = true;
                r.error = None;
                let translate = matches!(cmd, Translate);
                if r.pending() && (r.page.is_none() || translate) {
                    r.translated = translate;
                    return Task::none();
                }
                r.job = None;
                r.translated = translate;
                if r.page.is_none() {
                    return session.recognize(self.current.source.clone());
                }
            }
            Recognized(id, result) if r.finish(id) => match result {
                Ok(page) => r.page = Some(page),
                Err(e) => {
                    r.error = Some(if chinese && e == "No text was recognized in this image." {
                        "未识别到文字，请调整选区后重试。".into()
                    } else {
                        e
                    });
                    return Task::none();
                }
            },
            Translated(id, result) if r.finish(id) => match result {
                Ok(text) => r.translation = Some(text),
                Err(e) => {
                    r.error = Some(e);
                    return Task::none();
                }
            },
            Select(action) if !action.is_edit() => {
                r.editor.perform(action);
                r.copied = false;
                return Task::none();
            }
            Line(line) if !r.translated => {
                r.line = line.filter(|&n| r.line != Some(n));
                r.translation = None;
                r.error = None;
            }
            Copy if !r.pending() && r.error.is_none() => {
                let value = r.copy_text();
                if !value.is_empty() {
                    match clipboard(|c| c.set_text(value)) {
                        Ok(()) => r.copied = true,
                        Err(e) => r.error = Some(e),
                    }
                }
                return Task::none();
            }
            _ => return Task::none(),
        }
        r.display();
        if !r.translated || r.translation.is_some() {
            return Task::none();
        }
        let text = r.original().to_owned();
        let source = if self.current.source == "auto" {
            transio_services::detect_language(&text)
                .unwrap_or("auto")
                .to_owned()
        } else {
            self.current.source.clone()
        };
        let target = self.target_for(&source);
        let backend = Self::services_for(&self.preferences, WindowKind::Main)
            .into_iter()
            .find_map(|s| {
                #[cfg(target_os = "macos")]
                if s == crate::Service::AppleTranslation {
                    return Some((s.name().to_owned(), None));
                }
                self.provider(&s)
                    .map(|provider| (s.name().to_owned(), Some(provider)))
            });
        let r = &mut self.studio.session.as_mut().unwrap().reader;
        let Some((name, provider)) = backend else {
            r.error = Some(
                if chinese {
                    "请先在设置中配置并启用翻译服务。"
                } else {
                    "Configure and enable a translation service in Settings."
                }
                .into(),
            );
            return Task::none();
        };
        r.service = format!("{name} · {target}");
        let id = Id::unique();
        r.run(
            id,
            Task::perform(
                async move {
                    if let Some(provider) = provider {
                        let result = transio_services::translate_detailed(
                            &provider, &text, &source, &target,
                        )
                        .await;
                        return provider_result(result, chinese)?
                            .map(|t| t.text)
                            .ok_or_else(|| {
                                if chinese {
                                    "未找到译文。".into()
                                } else {
                                    "No translation found.".into()
                                }
                            });
                    }
                    #[cfg(target_os = "macos")]
                    return tokio::task::spawn_blocking(move || {
                        transio_platform::apple_translate(&text, &source, &target)
                    })
                    .await
                    .map_err(err)?;
                    #[cfg(not(target_os = "macos"))]
                    unreachable!()
                },
                move |result| Command::Translated(id, result),
            ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_prefers_selected_text_and_switches_to_translation() {
        let mut reader = Reader {
            page: Some(Arc::new(OcrPage {
                engine: "test",
                text: "Hello 世界".into(),
                bands: vec![],
                reflowed: false,
            })),
            translation: Some("你好，世界".into()),
            ..Default::default()
        };
        reader.display();
        assert_eq!(reader.copy_text(), "Hello 世界");
        reader
            .editor
            .perform(text_editor::Action::Select(text_editor::Motion::Right));
        assert_eq!(reader.copy_text(), "H");
        reader.translated = true;
        reader.display();
        assert_eq!(reader.copy_text(), "你好，世界");
        reader.open = true;
        reader.close();
        assert!(reader.editor.is_empty());
        assert!(reader.translation.is_none());
        assert_eq!(reader.original(), "Hello 世界");
    }

    #[test]
    fn late_completions_cannot_replace_another_selection() {
        let mut reader = Reader {
            open: true,
            ..Default::default()
        };
        let first = Id::unique();
        let _ = reader.run(first, Task::none());
        reader.close();
        let next = Id::unique();
        let _ = reader.run(next, Task::none());
        assert!(!reader.finish(first));
        assert!(reader.finish(next));
        assert!(!reader.finish(next));
    }
}
