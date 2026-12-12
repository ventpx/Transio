//! Acquire a single image, then run only the OCR engine the user requested.
//! Local recognition never falls back to a network service.
use crate::{App, OptionKey, Service, settings::OcrEngine};
use std::path::{Path, PathBuf};

pub enum Input {
    File(PathBuf),
    Clipboard,
    Selection,
}

#[derive(Clone)]
pub struct Recognition {
    language: String,
    cloud: Option<(String, String)>,
    merge: bool,
    normalize: bool,
    online: bool,
    model: Option<easydict_services::Provider>,
}

impl Recognition {
    pub fn new(app: &App) -> Self {
        let p = &app.preferences;
        let language = &app.current.source;
        let credentials = &app.credentials;
        let model = match p.ocr_engine {
            OcrEngine::OpenAi => app.provider(&Service::OpenAi),
            OcrEngine::Ollama => app.provider(&Service::Ollama),
            _ => None,
        };
        let cloud = if p.ocr_engine == OcrEngine::Youdao {
            p.profiles
                .get("YoudaoCloud")
                .zip(credentials.profiles.get("YoudaoCloud"))
                .filter(|(p, key)| !p.account.trim().is_empty() && !key.is_empty())
                .map(|(p, key)| (p.account.clone(), key.clone()))
        } else {
            None
        };
        Self {
            model,
            cloud,
            language: language.into(),
            merge: OptionKey::OcrMerge.enabled(p),
            normalize: OptionKey::OcrNormalize.enabled(p),
            online: p.ocr_engine == OcrEngine::Youdao,
        }
    }

    pub async fn run(self, source: Input) -> Result<String, String> {
        let (path, _guard) = tokio::task::spawn_blocking(move || {
            if let Input::File(path) = source {
                return Ok::<_, String>((path, None));
            }
            let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
            let path = dir.path().join("selection.png");
            match source {
                Input::Selection => easydict_platform::capture_image(&path)?,
                Input::Clipboard => clipboard_png(&path)?,
                Input::File(_) => unreachable!(),
            }
            Ok((path, Some(dir)))
        })
        .await
        .map_err(|e| e.to_string())??;
        if let Some(model) = self.model {
            return easydict_services::vision_ocr(&model, &path, &self.language)
                .await
                .map_err(|e| e.to_string());
        }
        if self.online {
            return match self.cloud {
                Some((account, key)) => {
                    easydict_services::youdao_cloud_ocr(&path, &account, &key).await
                }
                None => easydict_services::youdao_ocr(&path).await,
            }
            .map(|o| o.text)
            .map_err(|e| e.to_string());
        }
        tokio::task::spawn_blocking(move || {
            easydict_platform::recognize_image_with(
                &path,
                &self.language,
                self.merge,
                self.normalize,
            )
        })
        .await
        .map_err(|e| e.to_string())?
    }
}

pub(crate) fn clipboard_png(path: &Path) -> Result<(), String> {
    let mut clipboard = arboard::Clipboard::new().map_err(|e| e.to_string())?;
    let pixels = clipboard.get_image().map_err(|e| e.to_string())?;
    let width = u32::try_from(pixels.width).map_err(|e| e.to_string())?;
    let height = u32::try_from(pixels.height).map_err(|e| e.to_string())?;
    image::save_buffer_with_format(
        path,
        &pixels.bytes,
        width,
        height,
        image::ColorType::Rgba8,
        image::ImageFormat::Png,
    )
    .map_err(|e| e.to_string())
}
