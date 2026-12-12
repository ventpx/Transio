//! Native, on-device OCR preview. A completion belongs to exactly one open
//! window and one input. Closing the window releases its image and text.
use crate::{Message, main_settings, recognition::clipboard_png};
use easydict_platform::{OcrPage, capture_image, preview_image};
use iced::{Size, Task, widget::image::Handle, window};
use image::{ImageDecoder, ImageReader, Rgba, RgbaImage};
use std::{path::PathBuf, sync::Arc};

#[derive(Clone, Debug)]
pub enum Action {
    Open,
    Choose,
    Capture,
    Clipboard,
    File(PathBuf),
    Drag,
    Pin,
    Highlight(usize),
    Copy,
    Decoded(window::Id, u64, Handle),
    Ready(window::Id, u64, Result<Option<Arc<Document>>, String>),
}

#[derive(Debug)]
pub struct Document {
    pub page: OcrPage,
    pixels: RgbaImage,
}

impl Document {
    fn load(
        input: Action,
        sender: async_channel::Sender<Handle>,
    ) -> Result<Option<Arc<Self>>, String> {
        let temporary = tempfile::tempdir().map_err(|e| e.to_string())?;
        let file = temporary.path().join("preview.png");
        let path = match input {
            Action::File(path) => path,
            Action::Clipboard => {
                clipboard_png(&file)?;
                file
            }
            Action::Capture => {
                capture_image(&file)?;
                file
            }
            Action::Choose => {
                let Some(path) = rfd::FileDialog::new()
                    .add_filter(
                        "Image",
                        &["png", "jpeg", "jpg", "bmp", "gif", "tiff", "webp"],
                    )
                    .pick_file()
                else {
                    return Ok(None);
                };
                path
            }
            _ => return Ok(None),
        };
        if !path.is_file() {
            return Err("Choose an image file.".into());
        }
        let decoder = ImageReader::open(&path)
            .and_then(|r| r.with_guessed_format())
            .map_err(|e| e.to_string())?
            .into_decoder()
            .map_err(|e| e.to_string())?;
        let (w, h) = decoder.dimensions();
        if w == 0 || h == 0 || u64::from(w) * u64::from(h) > 40_000_000 {
            return Err("Image exceeds the 40 megapixel preview limit.".into());
        }
        let decoded = image::DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
        let pixels = if w.max(h) > 1600 {
            decoded.thumbnail(1600, 1600).into_rgba8()
        } else {
            decoded.into_rgba8()
        };
        let handle = Handle::from_rgba(pixels.width(), pixels.height(), pixels.as_raw().clone());
        if sender.try_send(handle).is_err() {
            return Ok(None);
        }
        drop(sender);
        let page = preview_image(&path, "auto")?;
        Ok(Some(Arc::new(Self { page, pixels })))
    }

    fn overlay(&self, selected: Option<usize>) -> Handle {
        let mut out = self.pixels.clone();
        let (w, h) = out.dimensions();
        if !self.page.reflowed {
            for (i, lines) in self.page.bands.iter().flatten().enumerate() {
                let chosen = selected == Some(i);
                let color = if chosen {
                    Rgba([255, 132, 0, 255])
                } else {
                    Rgba([28, 128, 245, 255])
                };
                for line in lines {
                    let x = |f: f64| (f.clamp(0., 1.) * f64::from(w - 1)).round() as u32;
                    let y = |f: f64| ((1. - f.clamp(0., 1.)) * f64::from(h - 1)).round() as u32;
                    let (left, right, top, bottom) = (
                        x(line.x),
                        x(line.right()),
                        y(line.y + line.height),
                        y(line.y),
                    );
                    for d in 0..if chosen { 4 } else { 2 } {
                        for a in left..=right {
                            out.put_pixel(a, (top + d).min(h - 1), color);
                            out.put_pixel(a, bottom.saturating_sub(d), color);
                        }
                        for b in top..=bottom {
                            out.put_pixel((left + d).min(w - 1), b, color);
                            out.put_pixel(right.saturating_sub(d), b, color);
                        }
                    }
                }
            }
        }
        Handle::from_rgba(w, h, out.into_raw())
    }
}

#[derive(Default)]
pub struct Preview {
    pub id: Option<window::Id>,
    pub document: Option<Arc<Document>>,
    pub image: Option<Handle>,
    pub selected: Option<usize>,
    pub pinned: bool,
    pub busy: bool,
    pub error: Option<String>,
    version: u64,
    hidden: bool,
}

impl Preview {
    fn restore(&mut self, id: window::Id) -> Task<Message> {
        if std::mem::take(&mut self.hidden) {
            window::set_mode(id, window::Mode::Windowed).chain(window::gain_focus(id))
        } else {
            Task::none()
        }
    }

    pub fn close(&mut self) -> Task<Message> {
        let old = std::mem::take(self);
        old.id.map_or_else(Task::none, window::close)
    }

    pub fn action(&mut self, input: Action) -> Task<Message> {
        if let Action::Decoded(id, version, image) = input {
            if self.id == Some(id) && self.version == version && self.busy {
                self.image = Some(image);
                self.document = None;
                self.selected = None;
                return self.restore(id);
            }
            return Task::none();
        }
        if let Action::Ready(id, version, result) = input {
            if self.id != Some(id) || self.version != version {
                return Task::none();
            }
            self.busy = false;
            match result {
                Ok(Some(doc)) => {
                    self.image = Some(doc.overlay(None));
                    self.document = Some(doc);
                    self.selected = None;
                }
                Ok(None) => (),
                Err(e) => self.error = Some(e),
            }
            return self.restore(id);
        }
        let mut create = Task::none();
        let id = match self.id {
            Some(id) => id,
            None if matches!(
                input,
                Action::Open | Action::Capture | Action::File(_) | Action::Clipboard
            ) =>
            {
                let mut settings = main_settings();
                settings.size = Size::new(1120., 680.);
                settings.min_size = Some(Size::new(1000., 600.));
                settings.visible = !matches!(input, Action::Capture);
                let (id, open) = window::open(settings);
                self.id = Some(id);
                create = open.discard();
                id
            }
            None => return Task::none(),
        };
        let task = match input {
            Action::Open => window::gain_focus(id),
            Action::Pin => {
                self.pinned = !self.pinned;
                window::set_level(
                    id,
                    if self.pinned {
                        window::Level::AlwaysOnTop
                    } else {
                        window::Level::Normal
                    },
                )
            }
            Action::Drag => window::drag(id),
            Action::Copy => self.document.as_ref().map_or_else(Task::none, |doc| {
                iced::clipboard::write(doc.page.text.clone())
            }),
            Action::Highlight(i) => {
                if let Some(doc) = &self.document
                    && doc.page.bands.iter().flatten().nth(i).is_some()
                {
                    self.selected = (self.selected != Some(i)).then_some(i);
                    self.image = Some(doc.overlay(self.selected));
                }
                Task::none()
            }
            Action::Ready(..) | Action::Decoded(..) => unreachable!(),
            Action::Choose | Action::File(_) | Action::Clipboard | Action::Capture => {
                if self.busy {
                    return Task::none();
                }
                self.busy = true;
                self.error = None;
                self.version += 1;
                let version = self.version;
                let capture = matches!(input, Action::Capture);
                self.hidden = capture;
                let (send, recv) = async_channel::bounded(1);
                let hide = if capture {
                    window::set_mode(id, window::Mode::Hidden)
                } else {
                    Task::none()
                };
                hide.chain(Task::batch([
                    Task::run(recv, move |image| {
                        Message::Preview(Action::Decoded(id, version, image))
                    }),
                    Task::perform(
                        async move {
                            if capture {
                                tokio::time::sleep(std::time::Duration::from_millis(180)).await;
                            }
                            tokio::task::spawn_blocking(move || Document::load(input, send))
                                .await
                                .map_err(|e| e.to_string())?
                        },
                        move |result| Message::Preview(Action::Ready(id, version, result)),
                    ),
                ]))
            }
        };
        create.chain(task)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closed_or_replaced_preview_ignores_old_completions() {
        let old = window::Id::unique();
        let current = window::Id::unique();
        let mut preview = Preview {
            id: Some(current),
            version: 2,
            busy: true,
            ..Default::default()
        };
        for (id, v) in [(old, 2), (current, 1)] {
            let _ = preview.action(Action::Ready(id, v, Err("expired".into())));
            assert!(preview.busy && preview.error.is_none());
        }
        let _ = preview.action(Action::Ready(current, 2, Err("active".into())));
        assert!(!preview.busy);
        assert_eq!(preview.error.as_deref(), Some("active"));
    }
}
