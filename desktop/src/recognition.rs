//! Acquire a single image, then run only the OCR engine the user requested.
//! Local recognition never falls back to a network service.
use crate::{App, Message, OptionKey, Service, settings::OcrEngine};
use crate::{Credentials, Preferences};
use iced::{
    Task,
    futures::{Stream, StreamExt, stream},
    window,
};
use std::path::{Path, PathBuf};
use transio_platform::CaptureError;
use transio_services::{PROFILES, Provider, ServiceError};

pub enum Input {
    File(PathBuf),
    Clipboard,
}

pub enum OcrTest {
    Running(std::time::Instant),
    Done(Result<bool, String>),
}

impl OcrEngine {
    pub fn model_service(&self) -> Option<Service> {
        match self {
            Self::OpenAi => Some(Service::OpenAi),
            Self::Ollama => Some(Service::Ollama),
            Self::Profile(id) => PROFILES
                .iter()
                .position(|p| p.id == id && p.accepts_image_requests())
                .map(Service::Named),
            Self::Local | Self::Youdao => None,
        }
    }
}

#[derive(Clone)]
enum Engine {
    Local,
    Youdao(Option<(String, String)>),
    Vision(Provider),
}

#[derive(Clone)]
pub struct Recognition {
    language: String,
    merge: bool,
    normalize: bool,
    engine: Result<Engine, String>,
    chinese: bool,
    ollama: bool,
}

fn model_provider(p: &Preferences, keys: &Credentials) -> Result<Provider, ServiceError> {
    let service = p
        .ocr_engine
        .model_service()
        .ok_or(ServiceError::UnsupportedImage)?;
    let mut provider =
        App::configured_provider(p, keys, &service).ok_or(ServiceError::UnsupportedImage)?;
    if let Some(value) = p
        .ocr_models
        .get(&service.key())
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
    {
        match &mut provider {
            Provider::Named { model, .. }
            | Provider::OpenAi { model, .. }
            | Provider::Ollama { model, .. } => *model = value.into(),
            _ => return Err(ServiceError::UnsupportedImage),
        }
    }
    transio_services::validate_vision(&provider)?;
    Ok(provider)
}

fn error_message(error: ServiceError, zh: bool, ollama: bool) -> String {
    use ServiceError::*;
    let (en, cn) = match error {
        UnsupportedImage => (
            "This model does not support images. Choose a vision model.",
            "当前模型不支持图片识别，请更换视觉模型。",
        ),
        MissingOcrKey => (
            "Enter or load the API key in Services.",
            "请在「服务」中填写或读取 API 密钥。",
        ),
        MissingOcrModel => ("Enter a vision model name.", "请填写视觉模型名称。"),
        InvalidOcrEndpoint => (
            "Check the service URL in Services.",
            "请在「服务」中检查接口地址。",
        ),
        OcrCredit => (
            "The OCR service has insufficient credit. Check the account balance.",
            "识别服务余额或额度不足，请检查账户。",
        ),
        Network(_) if ollama => (
            "Cannot reach Ollama. Start it and check the server URL.",
            "无法连接 Ollama，请启动服务并检查服务器地址。",
        ),
        Network(_) => (
            "Cannot reach the OCR service. Check the address and network.",
            "无法连接识别服务，请检查接口地址和网络。",
        ),
        Timeout => (
            "Image recognition timed out. Try again.",
            "图片识别超时，请稍后重试。",
        ),
        Status(code) => match code.as_u16() {
            401 | 403 => (
                "OCR authorization failed. Check the API key and model access.",
                "识别服务授权失败，请检查 API 密钥和模型访问权限。",
            ),
            404 if ollama => (
                "Check the Ollama URL and download the selected model.",
                "请检查 Ollama 地址，并确认已下载所选模型。",
            ),
            404 => (
                "Check the OCR endpoint and model name.",
                "请检查识别服务的接口地址和模型名称。",
            ),
            413 => (
                "The image is too large. Try a smaller image.",
                "图片过大，请缩小图片后重试。",
            ),
            429 => (
                "Too many OCR requests. Please try again later.",
                "识别服务已限流，请稍后重试。",
            ),
            _ if zh => {
                return format!(
                    "识别服务返回 HTTP {}，请检查模型和接口配置。",
                    code.as_u16()
                );
            }
            _ => {
                return format!(
                    "OCR service returned HTTP {}. Check the model and endpoint.",
                    code.as_u16()
                );
            }
        },
        NoTranslation | NoRecognizedText => ("No text was recognized.", "未识别到文字。"),
        AnonymousOcrRejected => (
            "Youdao rejected anonymous OCR. Configure Youdao Cloud or use on-device OCR.",
            "有道拒绝了匿名识别，请配置有道智云或使用本机识别。",
        ),
        ImageTooLarge => ("The image is too large.", "图片过大，请缩小后重试。"),
        InvalidImage => ("Cannot read this image.", "无法读取这张图片。"),
        _ => (
            "Recognition failed. Check the service and image format.",
            "识别失败，请检查服务配置和图片格式。",
        ),
    };
    if zh { cn } else { en }.to_owned()
}

impl Recognition {
    pub fn new(app: &App) -> Self {
        Self::configured(&app.preferences, &app.credentials, &app.current.source)
    }

    pub fn configured(p: &Preferences, keys: &Credentials, language: &str) -> Self {
        let ollama = p.ocr_engine == OcrEngine::Ollama;
        let engine = match &p.ocr_engine {
            OcrEngine::Local => Ok(Engine::Local),
            OcrEngine::Youdao => {
                let cloud = p
                    .profiles
                    .get("YoudaoCloud")
                    .zip(keys.profiles.get("YoudaoCloud"))
                    .filter(|(p, k)| !p.account.trim().is_empty() && !k.trim().is_empty())
                    .map(|(p, k)| (p.account.clone(), k.clone()));
                Ok(Engine::Youdao(cloud))
            }
            _ => model_provider(p, keys)
                .map(Engine::Vision)
                .map_err(|e| error_message(e, p.chinese, ollama)),
        };
        Self {
            engine,
            language: language.into(),
            merge: OptionKey::OcrMerge.enabled(p),
            normalize: OptionKey::OcrNormalize.enabled(p),
            chinese: p.chinese,
            ollama,
        }
    }

    pub fn config_error(&self) -> Option<&str> {
        self.engine.as_ref().err().map(String::as_str)
    }

    pub async fn test(self) -> Result<bool, String> {
        let file = tempfile::NamedTempFile::new().map_err(|e| e.to_string())?;
        std::fs::write(
            file.path(),
            include_bytes!("../../platform/tests/fixtures/english.png"),
        )
        .map_err(|e| e.to_string())?;
        let text = self.run(Input::File(file.path().to_owned())).await?;
        Ok(text
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
            .contains("translation practice"))
    }

    pub fn screenshot(self, mode: window::Mode, version: u64, silent: bool) -> Task<Message> {
        Task::future(async move {
            wait_for_picker().await;
            let captured = match self.config_error() {
                Some(error) => Err(CaptureError::Failed(error.to_owned())),
                None => temporary_image(transio_platform::capture_image).await,
            };
            (self, captured)
        })
        .then(move |(ocr, captured)| {
            Task::stream(screenshot_events(
                mode,
                version,
                silent,
                captured,
                async move |path| ocr.run(Input::File(path)).await,
            ))
        })
    }

    pub async fn run(self, source: Input) -> Result<String, String> {
        let engine = self.engine?;
        let (path, _guard) = match source {
            Input::File(path) => (path, None),
            Input::Clipboard => {
                let (path, dir) = temporary_image(clipboard_png).await?;
                (path, Some(dir))
            }
        };
        let error = |e| error_message(e, self.chinese, self.ollama);
        match engine {
            Engine::Vision(model) => transio_services::vision_ocr(&model, &path, &self.language)
                .await
                .map_err(error),
            Engine::Youdao(cloud) => match cloud {
                Some((account, key)) => {
                    transio_services::youdao_cloud_ocr(&path, &account, &key).await
                }
                None => transio_services::youdao_ocr(&path).await,
            }
            .map(|o| o.text)
            .map_err(error),
            Engine::Local => tokio::task::spawn_blocking(move || {
                transio_platform::recognize_image_with(
                    &path,
                    &self.language,
                    self.merge,
                    self.normalize,
                )
            })
            .await
            .map_err(|e| e.to_string())?,
        }
    }
}

// Yield the selection before the recognition future is even polled.
fn screenshot_events(
    mode: window::Mode,
    version: u64,
    silent: bool,
    captured: Result<(PathBuf, tempfile::TempDir), CaptureError>,
    recognize: impl AsyncFnOnce(PathBuf) -> Result<String, String>,
) -> impl Stream<Item = Message> {
    let ready = captured
        .as_ref()
        .ok()
        .filter(|_| !silent)
        .map(|(path, _)| Message::ScreenshotReady(version, path.clone()));
    stream::iter(ready).chain(stream::once(async move {
        let (path, _guard) = match captured {
            Ok(image) => image,
            Err(CaptureError::Cancelled) => return Message::CaptureStopped(mode, None),
            Err(CaptureError::Failed(error)) => return Message::CaptureStopped(mode, Some(error)),
        };
        let result = recognize(path).await;
        if silent {
            Message::SilentOcrDone(mode, result)
        } else {
            Message::Recognized(version, result)
        }
    }))
}

// Windows reads only after button-up and desktop composition. Other system
// pickers may snapshot immediately, so allow the hidden pane to disappear.
pub(crate) async fn wait_for_picker() {
    #[cfg(not(windows))]
    tokio::time::sleep(std::time::Duration::from_millis(180)).await;
}

async fn temporary_image<E: From<String> + Send + 'static>(
    write: fn(&Path) -> Result<(), E>,
) -> Result<(PathBuf, tempfile::TempDir), E> {
    tokio::task::spawn_blocking(move || {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let path = dir.path().join("selection.png");
        write(&path)?;
        Ok((path, dir))
    })
    .await
    .map_err(|e| e.to_string())?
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

#[cfg(test)]
mod tests {
    use super::*;
    use iced::futures::FutureExt;

    #[test]
    fn screenshot_is_visible_before_ocr_starts_and_cleaned_up_afterwards() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("selection.png");
        std::fs::write(
            &path,
            include_bytes!("../../platform/tests/fixtures/english.png"),
        )
        .unwrap();
        let started = std::cell::Cell::new(false);
        let events = screenshot_events(
            window::Mode::Hidden,
            4,
            false,
            Ok((path.clone(), dir)),
            async |file| {
                started.set(true);
                assert!(file.exists());
                Err("OCR failed".to_owned())
            },
        );
        let mut events = std::pin::pin!(events);
        assert!(
            matches!(events.next().now_or_never().unwrap(), Some(Message::ScreenshotReady(4, p)) if p == path)
        );
        assert!(!started.get());
        assert!(
            matches!(crate::preview::thumbnail(&path), Some(iced::widget::image::Handle::Rgba {width, height, ..}) if width <= 600 && height <= 260)
        );
        assert!(matches!(
            events.next().now_or_never().unwrap(),
            Some(Message::Recognized(4, Err(_)))
        ));
        assert!(started.get());
        assert!(!path.exists());
    }

    #[test]
    fn failed_capture_preserves_the_reason_without_starting_ocr() {
        let failed = screenshot_events(
            window::Mode::Windowed,
            1,
            false,
            Err(CaptureError::Failed("readback".into())),
            async |_| panic!("unexpected OCR"),
        );
        assert!(matches!(
            failed.collect::<Vec<_>>().now_or_never().unwrap().as_slice(),
            [Message::CaptureStopped(window::Mode::Windowed, Some(e))] if e == "readback"
        ));
    }

    #[test]
    fn cancelled_and_silent_screenshots_skip_progress() {
        let hidden = window::Mode::Hidden;
        let cancelled =
            screenshot_events(hidden, 1, false, Err(CaptureError::Cancelled), async |_| {
                panic!("unexpected OCR")
            });
        assert!(matches!(
            cancelled
                .collect::<Vec<_>>()
                .now_or_never()
                .unwrap()
                .as_slice(),
            [Message::CaptureStopped(window::Mode::Hidden, None)]
        ));
        let dir = tempfile::tempdir().unwrap();
        let captured = Ok((dir.path().join("selection.png"), dir));
        let silent = screenshot_events(hidden, 2, true, captured, async |_| Ok("copied".into()));
        assert!(
            matches!(silent.collect::<Vec<_>>().now_or_never().unwrap().as_slice(),
                [Message::SilentOcrDone(window::Mode::Hidden, Ok(s))] if s == "copied")
        );
    }

    #[test]
    fn service_cards_and_ocr_use_the_same_catalog_defaults() {
        let mut prefs = Preferences::default();
        let mut keys = Credentials {
            openai: "test-key".into(),
            ..Default::default()
        };
        let mut engines = vec![OcrEngine::OpenAi, OcrEngine::Ollama];
        for profile in PROFILES
            .iter()
            .filter(|p| p.accepts_image_requests() && !p.custom_endpoint())
        {
            keys.profiles.insert(profile.id.into(), "test-key".into());
            engines.push(OcrEngine::Profile(profile.id.into()));
        }
        for engine in engines {
            prefs.ocr_engine = engine;
            let service = prefs.ocr_engine.model_service().unwrap();
            let expected = App::configured_model(&prefs, &service).unwrap();
            assert!(!expected.is_empty());
            match model_provider(&prefs, &keys).unwrap() {
                Provider::OpenAi { model, .. }
                | Provider::Ollama { model, .. }
                | Provider::Named { model, .. } => assert_eq!(model, expected),
                _ => panic!("Unexpected OCR service"),
            }
        }
    }

    #[test]
    fn ocr_reuses_inactive_service_credentials_and_overrides_only_its_own_model() {
        let mut prefs = Preferences {
            ocr_engine: OcrEngine::Profile("MiMo".into()),
            ..Default::default()
        };
        prefs.profiles.entry("MiMo".into()).or_default().model = "translation".into();
        let mut keys = Credentials::default();
        keys.profiles.insert("MiMo".into(), "mimo-secret".into());
        keys.openai = "unrelated-secret".into();
        let service = prefs.ocr_engine.model_service().unwrap();
        assert!(!App::enabled(&prefs).contains(&service));
        for expected in ["translation", "ocr-only"] {
            let Provider::Named {
                profile,
                key,
                model,
                ..
            } = model_provider(&prefs, &keys).unwrap()
            else {
                panic!()
            };
            assert_eq!(profile.id, "MiMo");
            assert_eq!(model, expected);
            assert_eq!(key, "mimo-secret");
            prefs.ocr_models.insert("MiMo".into(), "ocr-only".into());
        }
        assert_eq!(
            App::configured_model(&prefs, &service).as_deref(),
            Some("translation")
        );
        prefs.ocr_engine = OcrEngine::Profile("DeepSeek".into());
        assert!(matches!(
            model_provider(&prefs, &keys),
            Err(ServiceError::MissingOcrKey)
        ));
        let saved = serde_json::to_string(&prefs).unwrap();
        assert!(!saved.contains("secret"));
        let restored: Preferences = serde_json::from_str(&saved).unwrap();
        assert_eq!(restored.ocr_models, prefs.ocr_models);
        assert_eq!(restored.ocr_engine, prefs.ocr_engine);
    }

    #[test]
    fn old_engines_and_unavailable_services_do_not_switch_destinations() {
        for engine in [
            OcrEngine::Local,
            OcrEngine::Youdao,
            OcrEngine::OpenAi,
            OcrEngine::Ollama,
        ] {
            let value = format!(r#"{{"ocr_engine":"{engine:?}"}}"#);
            let p: Preferences = serde_json::from_str(&value).unwrap();
            assert_eq!(p.ocr_engine, engine);
        }
        for name in ["YoudaoCloud", "CodexCLI", "Unknown"] {
            let p = Preferences {
                ocr_engine: OcrEngine::Profile(name.into()),
                ..Default::default()
            };
            assert!(matches!(
                model_provider(&p, &Credentials::default()),
                Err(ServiceError::UnsupportedImage)
            ));
        }
        assert!(error_message(ServiceError::UnsupportedImage, true, false).contains("不支持图片"));
        assert!(
            error_message(ServiceError::UnsupportedImage, false, false)
                .contains("does not support images")
        );
    }
}
