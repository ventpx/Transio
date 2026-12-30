//! Native preferences operations and staged changes shared by query windows.
use super::*;
use settings::OptionKey as O;

impl App {
    pub fn open_preferences(&mut self) -> Task<Message> {
        if let Some(id) = self.settings_id {
            return window::gain_focus(id);
        }
        self.editing = Some((self.preferences.clone(), self.credentials.clone()));
        self.current.notice = None;
        let mut settings = main_settings();
        settings.size = iced::Size::new(900., 680.);
        settings.min_size = Some(iced::Size::new(570., 280.));
        let (id, task) = window::open(settings);
        self.settings_id = Some(id);
        self.dictionary_titles.clear();
        Task::batch([
            dictionaries::titles(id, self.preferences.dictionaries.clone()),
            self.dismiss_icon(),
            task.discard().chain(window::gain_focus(id)),
            #[cfg(target_os = "macos")]
            Task::perform(
                async {
                    tokio::task::spawn_blocking(transio_platform::apple_dictionary_names)
                        .await
                        .map_err(|e| e.to_string())?
                },
                Message::AppleNames,
            ),
            #[cfg(target_os = "macos")]
            Task::perform(
                async {
                    tokio::task::spawn_blocking(transio_platform::system_voices)
                        .await
                        .map_err(|e| e.to_string())?
                },
                Message::Voices,
            ),
        ])
    }

    pub fn close_preferences(&mut self) -> Task<Message> {
        self.studio.recording = false;
        self.editing = None;
        self.ocr_test = None;
        self.pending_import = None;
        self.current.notice = None;
        self.metadata = None;
        self.settings_id
            .take()
            .map_or_else(Task::none, window::close)
    }

    pub fn save_preferences(&mut self, close_after_save: bool) -> Task<Message> {
        self.save_with_keys(close_after_save, &[])
    }

    pub(super) fn save_with_keys(
        &mut self,
        close_after_save: bool,
        #[allow(unused_variables)] stored: &[(String, keychain::Secret)],
    ) -> Task<Message> {
        let Some((p, keys)) = &self.editing else {
            return Task::none();
        };
        // Existing installations may still have Google enabled from before keys were required.
        let newly_enabled = [WindowKind::Main, WindowKind::Mini, WindowKind::Fixed]
            .into_iter()
            .any(|kind| {
                Self::service_keys(p, kind).iter().any(|s| s == "Google")
                    && !Self::service_keys(&self.preferences, kind)
                        .iter()
                        .any(|s| s == "Google")
            });
        if keys.google.trim().is_empty()
            && (newly_enabled
                || (p.detection == transio_services::Detection::Google
                    && p.detection != self.preferences.detection))
        {
            self.current.notice = Some(
                self.label(
                    "Enter your Google Cloud Translation API key under Services → Google.",
                    "请在「服务 → Google 翻译」填写自己的 Google Cloud Translation API 密钥。",
                )
                .into(),
            );
            return Task::none();
        }
        if p.http_enabled && !matches!(p.http_port.parse::<u16>(), Ok(1..=65535)) {
            self.current.notice = Some(
                self.label("Choose a port from 1 to 65535.", "端口应为 1 至 65535。")
                    .into(),
            );
            return Task::none();
        }
        if p.primary == p.secondary {
            self.current.notice = Some(
                self.label(
                    "Choose two different languages.",
                    "第一语言和第二语言不能相同。",
                )
                .into(),
            );
            return Task::none();
        }
        #[cfg(windows)]
        if let Some(session) = self.settings_id {
            if !self.pending_keys.is_empty() {
                self.current.notice = Some(
                    self.label("Waiting for the key store.", "正在访问系统密钥库。")
                        .into(),
                );
                return Task::none();
            }
            let changes = match keychain::changes(&self.preferences, &self.credentials, p, keys) {
                Ok(changes) => changes,
                Err(error) => {
                    self.current.notice = Some(error);
                    return Task::none();
                }
            };
            if !stored.is_empty() && changes != stored {
                self.current.notice = Some(
                    self.label("Keys changed. Save again.", "密钥已更改，请重新保存。")
                        .into(),
                );
                return Task::none();
            }
            if stored.is_empty() && !changes.is_empty() {
                self.pending_keys
                    .extend(changes.iter().map(|(id, _)| id.clone()));
                return Task::future(async move {
                    let batch = changes.clone();
                    let result = tokio::task::spawn_blocking(move || keychain::persist(&batch))
                        .await
                        .map_err(|e| e.to_string())
                        .and_then(|r| r);
                    Message::KeysStored(session, close_after_save, changes, result)
                });
            }
        }
        let mut shortcuts_changed = false;
        #[cfg(target_os = "macos")]
        let mut login_changed = false;
        let saved = (|| {
            if p.active_keys() != self.preferences.active_keys() {
                self.shortcuts.change(&p.active_keys())?;
                shortcuts_changed = true;
            }
            #[cfg(target_os = "macos")]
            if O::Login.enabled(p) != O::Login.enabled(&self.preferences) {
                login(O::Login.enabled(p))?;
                login_changed = true;
            }
            p.save()?;
            if let Some(import) = &self.pending_import
                && let Err(error) = self.records.update(|data| migration::merge(data, import))
            {
                self.preferences
                    .save()
                    .map_err(|e| format!("{error}. Rollback: {e}"))?;
                return Err(error);
            }
            Ok::<(), String>(())
        })();
        if let Err(e) = saved {
            if shortcuts_changed {
                let _ = self.shortcuts.change(&self.preferences.active_keys());
            }
            #[cfg(target_os = "macos")]
            if login_changed {
                let _ = login(O::Login.enabled(&self.preferences));
            }
            self.current.notice = Some(e);
            return Task::none();
        }
        let changed = p.detection != self.preferences.detection
            || Self::enabled(p) != Self::enabled(&self.preferences)
            || p.window_services != self.preferences.window_services
            || p.apple_names != self.preferences.apple_names
            || self.pending_import.is_some()
            || p.source != self.preferences.source
            || p.target != self.preferences.target
            || p.primary != self.preferences.primary
            || p.secondary != self.preferences.secondary
            || p.ollama_model != self.preferences.ollama_model
            || p.ollama_url != self.preferences.ollama_url
            || p.openai_model != self.preferences.openai_model
            || p.openai_url != self.preferences.openai_url
            || p.notebook != self.preferences.notebook
            || p.dictionaries != self.preferences.dictionaries
            || p.disabled_dictionaries != self.preferences.disabled_dictionaries
            || p.profiles != self.preferences.profiles
            || *keys != self.credentials;
        if changed {
            self.dictionaries = Default::default();
        }
        for pane in std::iter::once(&mut self.current).chain(self.others.iter_mut()) {
            if p.source != self.preferences.source {
                pane.source = p.source.clone()
            }
            if p.target != self.preferences.target {
                pane.target = p.target.clone()
            }
            if pane.kind != WindowKind::Main {
                let mini = pane.kind == WindowKind::Mini;
                pane.show_input = if mini {
                    O::ShowMiniInput
                } else {
                    O::ShowFixedInput
                }
                .enabled(p);
                pane.show_languages = if mini {
                    O::ShowMiniLanguages
                } else {
                    O::ShowFixedLanguages
                }
                .enabled(p);
            }
            if changed {
                pane.stop_detection();
                for card in pane.cards.drain(..) {
                    if let Some(handle) = card.handle {
                        handle.abort()
                    }
                }
                pane.request = None;
            }
        }

        emit(LogKind::Verbose, "App::save_preferences", "Settings saved");
        if shortcuts_changed || p.chinese != self.preferences.chinese {
            self.tray
                .refresh(p.chinese, &self.shortcuts, p.capture.enabled);
        }
        if self.preferences.capture.limit != p.capture.limit {
            self.studio.trim(p.capture.limit);
        }
        self.preferences = p.clone();
        self.credentials = keys.clone();
        self.set_source_languages();
        self.configure_listener();
        if close_after_save {
            return self.close_preferences();
        }
        self.pending_import = None;
        self.current.notice = None;
        Task::none()
    }

    pub fn configure(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::CheckUpdate if !self.checking_update => {
                self.checking_update = true;
                let zh = self.preferences.chinese;
                return Task::perform(check_latest(zh), Message::News);
            }
            Message::News(result) => {
                self.checking_update = false;
                self.update_news = Some(result.unwrap_or_else(|e| e));
            }
            Message::Project => {
                return Task::perform(
                    async {
                        transio_platform::open_in_browser(
                            "https://github.com/ventpx/Transio/releases",
                        )
                    },
                    Message::ActionFinished,
                );
            }
            #[cfg(target_os = "macos")]
            Message::RepairAccessibility => return accessibility::repair(self),
            #[cfg(target_os = "macos")]
            Message::RefreshAccessibility => self.refresh_accessibility(),
            #[cfg(target_os = "macos")]
            Message::PrivacyPanel(panel) => {
                use objc2_app_kit::NSWorkspace;
                use objc2_foundation::{NSString, NSURL};
                let (name, fallback) = match panel {
                    PrivacyPanel::Accessibility => (
                        "Privacy_Accessibility",
                        self.label(
                            "Open System Settings → Privacy & Security → Accessibility.",
                            "请前往「系统设置 → 隐私与安全性 → 辅助功能」。",
                        ),
                    ),
                    PrivacyPanel::ScreenRecording => (
                        "Privacy_ScreenCapture",
                        self.label(
                            "Open System Settings → Privacy & Security → Screen Recording.",
                            "请前往「系统设置 → 隐私与安全性 → 屏幕录制」。",
                        ),
                    ),
                };
                let address = NSString::from_str(&format!(
                    "x-apple.systempreferences:com.apple.preference.security?{name}"
                ));
                if !NSURL::URLWithString(&address)
                    .is_some_and(|url| NSWorkspace::sharedWorkspace().openURL(&url))
                {
                    self.current.selection_error = None;
                    self.current.notice = Some(fallback.into());
                } else if matches!(panel, PrivacyPanel::Accessibility) {
                    return accessibility::wait_for_grant();
                }
            }
            #[cfg(target_os = "macos")]
            Message::AppleNames(Ok(names)) => self.apple_names = names,
            #[cfg(target_os = "macos")]
            Message::Voices(Ok(voices)) => self.voices = voices,
            #[cfg(target_os = "macos")]
            Message::AppleNames(Err(e)) | Message::Voices(Err(e)) => self.current.notice = Some(e),
            Message::ConfigureOcr(service) => {
                self.service_search.clear();
                self.service_detail = Some(service);
                return self
                    .update(Message::Section(Section::Services))
                    .chain(operation::snap_to(
                        "service-detail",
                        iced::widget::scrollable::RelativeOffset::START,
                    ));
            }
            Message::TestOcr => {
                if let Some((p, keys)) = &self.editing
                    && !matches!(self.ocr_test, Some(recognition::OcrTest::Running(_)))
                {
                    let test = recognition::Recognition::configured(p, keys, "auto");
                    let stamp = std::time::Instant::now();
                    self.ocr_test = Some(recognition::OcrTest::Running(stamp));
                    return Task::perform(test.test(), move |r| Message::OcrTested(stamp, r));
                }
            }
            Message::OcrTested(stamp, result) => {
                if matches!(self.ocr_test, Some(recognition::OcrTest::Running(id)) if id == stamp) {
                    self.ocr_test = Some(recognition::OcrTest::Done(result));
                }
            }
            Message::ServiceSearch(q) => {
                self.service_search = q;
                return operation::snap_to(
                    "service-list",
                    iced::widget::scrollable::RelativeOffset::START,
                );
            }
            Message::ServiceKind(kind) => {
                self.service_kind = kind;
                self.service_detail = None;
                return operation::snap_to(
                    "service-detail",
                    iced::widget::scrollable::RelativeOffset::START,
                );
            }
            Message::ServiceDetail(detail) => {
                self.service_detail = detail;
                return operation::snap_to(
                    "service-detail",
                    iced::widget::scrollable::RelativeOffset::START,
                );
            }
            Message::RecordSearch(q) => self.record_search = q,
            Message::BlockedInput(s) => self.blocked_input = s,
            _ => {
                let Some((p, _)) = &mut self.editing else {
                    return Task::none();
                };
                match msg {
                    Message::Migrate(local) => {
                        let current = p.clone();
                        let original = serde_json::to_vec(p).ok();
                        let session = self.settings_id;
                        return Task::perform(
                            async move {
                                let mut dialog = rfd::AsyncFileDialog::new()
                                    .add_filter("Property list", &["plist"]);
                                if local && let Some(base) = directories::BaseDirs::new() {
                                    dialog = dialog
                                        .set_directory(base.home_dir().join("Library/Preferences"));
                                }
                                let Some(file) = dialog.pick_file().await else {
                                    return Ok(None);
                                };
                                let path = file.path().to_owned();
                                tokio::task::spawn_blocking(move || {
                                    migration::read(&path, current).map(Box::new).map(Some)
                                })
                                .await
                                .map_err(|e| e.to_string())?
                            },
                            move |result| Message::Migrated(session, original.clone(), result),
                        );
                    }
                    Message::Migrated(session, _, _) if session != self.settings_id => (),
                    Message::Migrated(_, before, Ok(Some(import))) => {
                        if before.is_none() || before != serde_json::to_vec(p).ok() {
                            self.current.notice = Some(
                                if p.chinese {
                                    "设置已更改，请重新导入。"
                                } else {
                                    "Preferences changed. Import again."
                                }
                                .into(),
                            );
                            return Task::none();
                        }
                        *p = import.preferences.clone();
                        self.current.notice = Some(if p.chinese {
                            format!(
                                "待导入 {} 条历史、{} 条收藏，保存时按查询内容去重。",
                                import.history.len(),
                                import.favorites.len()
                            )
                        } else {
                            format!(
                                "{} history entries and {} favorites. Save to merge by text.",
                                import.history.len(),
                                import.favorites.len()
                            )
                        });
                        self.pending_import = Some(import)
                    }
                    Message::Migrated(_, _, Err(e)) => self.current.notice = Some(e),
                    Message::Detection(mode) => p.detection = mode,
                    Message::OcrEngine(value) => {
                        p.ocr_engine = value;
                        self.current.notice = None;
                    }
                    Message::OcrModel(value) => {
                        if let Some(service) = p.ocr_engine.model_service() {
                            if value.is_empty() {
                                p.ocr_models.remove(&service.key());
                            } else {
                                p.ocr_models.insert(service.key(), value);
                            }
                        }
                    }
                    Message::SetOption(k, v) => {
                        p.options.insert(k, v);
                    }
                    Message::CaptureConfig(c) => p.capture = c,
                    Message::Shortcut(i, s) => p.keys[i] = s,
                    Message::ResetShortcuts => p.keys = shortcuts::defaults(),
                    Message::SelectionWindow(true, w) => p.selection_window = w,
                    Message::SelectionWindow(false, w) => p.shortcut_window = w,
                    Message::Position(true, v) => p.mini_position = v,
                    Message::Position(false, v) => p.fixed_position = v,
                    Message::Excluded(tag) => p.excluded_language = tag,
                    Message::Minimum(v) => p.selection_min = v,
                    Message::MaxHeight(h) => p.max_height = h,
                    Message::FontSize(n) => p.font_size = n,
                    Message::Pronunciation(tag) => p.pronunciation = tag,
                    #[cfg(target_os = "macos")]
                    Message::Voice(v) => p.voice = v,
                    Message::AddBlocked => {
                        let id = self.blocked_input.trim();
                        if !id.is_empty()
                            && !p
                                .blocked_apps
                                .iter()
                                .any(|app| app.eq_ignore_ascii_case(id))
                        {
                            p.blocked_apps.push(id.into())
                        }
                        self.blocked_input.clear()
                    }
                    Message::RemoveBlocked(id) => p.blocked_apps.retain(|x| x != &id),
                    #[cfg(target_os = "macos")]
                    Message::AppleName(name, on) => {
                        p.apple_names.retain(|x| x != &name);
                        if on {
                            p.apple_names.push(name)
                        }
                    }
                    Message::Inherit => {
                        p.window_services.remove(&self.service_kind);
                    }
                    Message::ServiceMove(key, up) => {
                        let mut order = Self::service_keys(p, self.service_kind);
                        if let Some(i) = order.iter().position(|s| s == &key) {
                            let dest = if up {
                                i.saturating_sub(1)
                            } else {
                                (i + 1).min(order.len() - 1)
                            };
                            order.swap(i, dest);
                            if self.service_kind == WindowKind::Main {
                                p.service_order = order
                            } else {
                                p.window_services.insert(self.service_kind, order);
                            }
                        }
                    }
                    Message::RefreshAnki => {
                        let endpoint = p.anki.endpoint.clone();
                        let model = p.anki.model.clone();
                        return Task::perform(
                            async move {
                                let result =
                                    transio_services::anki::metadata(&endpoint, &model).await;
                                Message::Metadata(endpoint, model, result)
                            },
                            std::convert::identity,
                        );
                    }
                    Message::Metadata(endpoint, model, result)
                        if p.anki.endpoint == endpoint && p.anki.model == model =>
                    {
                        match result {
                            Ok(info) => {
                                self.metadata = Some(info);
                                self.current.notice = None;
                            }
                            Err(e) => self.current.notice = Some(e),
                        }
                    }
                    _ => (),
                }
            }
        }
        Task::none()
    }
}

async fn check_latest(zh: bool) -> Result<String, String> {
    let get = async {
        let response = reqwest::Client::new()
            .get("https://api.github.com/repos/ventpx/Transio/releases/latest")
            .header("User-Agent", "Transio-Desktop")
            .timeout(std::time::Duration::from_secs(12))
            .send()
            .await?;
        if response.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok::<_, reqwest::Error>(None);
        }
        let release = response
            .error_for_status()?
            .json::<serde_json::Value>()
            .await?;
        Ok(release["tag_name"].as_str().map(str::to_owned))
    };
    let Some(tag) = get.await.map_err(|e| e.to_string())? else {
        return Ok(if zh {
            "尚无可用的公开发行版"
        } else {
            "No public release is available"
        }
        .into());
    };
    let remote = semver::Version::parse(tag.trim_start_matches('v')).map_err(|e| e.to_string())?;
    let installed = semver::Version::parse(env!("TRANSIO_VERSION")).map_err(|e| e.to_string())?;
    Ok(if remote > installed {
        if zh {
            format!("有新版本 {remote}，可前往发布页下载。")
        } else {
            format!("Version {remote} is available on the releases page.")
        }
    } else if zh {
        "当前已是最新版本".into()
    } else {
        "Up to date".into()
    })
}

#[cfg(target_os = "macos")]
fn login(enabled: bool) -> Result<(), String> {
    let label = "com.ventpx.Transio";
    let dir = directories::BaseDirs::new()
        .ok_or("No home folder")?
        .home_dir()
        .join("Library/LaunchAgents");
    let path = dir.join(format!("{label}.plist"));
    if !enabled {
        return match std::fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.to_string()),
        };
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut plist = plist::Dictionary::new();
    plist.insert("Label".into(), label.into());
    plist.insert("RunAtLoad".into(), true.into());
    plist.insert(
        "ProgramArguments".into(),
        plist::Value::Array(vec![exe.to_string_lossy().into_owned().into()]),
    );
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let tmp = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    plist::Value::Dictionary(plist)
        .to_writer_xml(tmp.as_file())
        .map_err(|e| e.to_string())?;
    tmp.persist(path).map_err(|e| e.to_string())?;
    Ok(())
}
