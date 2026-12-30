//! Stable releases only. Never run an installer from a URL or path supplied by settings.
use crate::{App, Message, OptionKey, settings};
use iced::Task;
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

const LATEST: &str = "https://api.github.com/repos/ventpx/Transio/releases/latest";
const MAX_PACKAGE: u64 = 128 * 1024 * 1024;

#[derive(Debug)]
pub enum State {
    Idle,
    Checking,
    Current,
    Manual(String),
    Downloading(String, u8),
    Ready(Package),
    Installing,
    Incomplete,
    Failed(String),
}

#[derive(Clone, Debug)]
pub enum Action {
    Check,
    Progress(String, u8),
    Finished(Result<Option<Package>, String>),
    Restart,
    Launched(Result<(), String>, bool),
}

#[derive(Clone, Debug)]
pub struct Package {
    pub version: String,
    size: u64,
    sha256: String,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    digest: Option<String>,
}

fn platform() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => Some("windows-x86_64.exe"),
        ("macos", "aarch64") => Some("macos-arm64.dmg"),
        ("linux", "x86_64") => Some("linux-x86_64.deb"),
        _ => None,
    }
}

fn installed(exe: &Path) -> bool {
    if platform().is_none() {
        return false;
    }
    #[cfg(windows)]
    return exe.ends_with("Transio.exe") && exe.with_file_name("Uninstall.exe").is_file();
    #[cfg(target_os = "macos")]
    return exe.ends_with("Transio.app/Contents/MacOS/Transio") && !exe.starts_with("/Volumes");
    #[cfg(target_os = "linux")]
    return exe == Path::new("/usr/bin/transio");
}

fn managed() -> bool {
    static INSTALLED: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| std::env::current_exe().is_ok_and(|exe| installed(&exe)));
    *INSTALLED
}

fn cache() -> Result<PathBuf, String> {
    settings::project_dirs()
        .map(|p| p.cache_dir().join("updates"))
        .ok_or_else(|| "No update cache".to_owned())
}

fn installer(dir: &Path) -> PathBuf {
    dir.join(if cfg!(windows) {
        "TransioSetup.exe"
    } else if cfg!(target_os = "macos") {
        "Transio.dmg"
    } else {
        "Transio.deb"
    })
}

fn select(release: Release, current: &str, target: &str) -> Result<Option<Package>, String> {
    let version = release
        .tag_name
        .strip_prefix('v')
        .ok_or("Invalid release tag")?;
    let remote = Version::parse(version).map_err(|e| e.to_string())?;
    let local = Version::parse(current).map_err(|e| e.to_string())?;
    if release.draft
        || release.prerelease
        || !remote.pre.is_empty()
        || !remote.build.is_empty()
        || remote.cmp_precedence(&local).is_le()
    {
        return Ok(None);
    }
    let name = format!("Transio-v{remote}-{target}");
    let asset = release
        .assets
        .into_iter()
        .find(|a| a.name == name)
        .ok_or("Missing installer")?;
    let sha256 = asset
        .digest
        .as_deref()
        .and_then(|s| s.strip_prefix("sha256:"))
        .filter(|s| s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit()))
        .ok_or("Missing release SHA-256")?
        .to_ascii_lowercase();
    if !(1..=MAX_PACKAGE).contains(&asset.size) {
        return Err("Invalid installer size".into());
    }
    Ok(Some(Package {
        version: remote.to_string(),
        size: asset.size,
        sha256,
    }))
}

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent("Transio-Desktop")
        .https_only(true)
        .connect_timeout(Duration::from_secs(12))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            let host = attempt.url().host_str().unwrap_or_default();
            if attempt.previous().len() < 5
                && attempt.url().scheme() == "https"
                && (host == "github.com" || host.ends_with(".githubusercontent.com"))
            {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .build()
        .map_err(|e| e.to_string())
}

async fn latest(client: &reqwest::Client, current: &str) -> Result<Option<Package>, String> {
    let mut response = client
        .get(LATEST)
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|e| e.to_string())?;
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
        if body.len() + chunk.len() > 1024 * 1024 {
            return Err("Release description too large".into());
        }
        body.extend_from_slice(&chunk);
    }
    let release = serde_json::from_slice(&body).map_err(|e| e.to_string())?;
    select(release, current, platform().ok_or("Unsupported platform")?)
}

impl Package {
    fn verify(&self, size: u64, hash: Sha256) -> Result<(), String> {
        if self.size != size || self.sha256 != format!("{:x}", hash.finalize()) {
            return Err("SHA-256 mismatch".into());
        }
        Ok(())
    }

    fn verified_file(&self, path: &Path) -> Result<File, String> {
        let mut options = File::options();
        options.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.share_mode(windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ);
        }
        let mut file = options.open(path).map_err(|e| e.to_string())?;
        let mut hash = Sha256::new();
        let size = std::io::copy(&mut (&mut file).take(self.size + 1), &mut hash)
            .map_err(|e| e.to_string())?;
        self.verify(size, hash)?;
        Ok(file)
    }

    async fn download(
        &self,
        client: &reqwest::Client,
        dir: &Path,
        mut progress: impl FnMut(u8),
    ) -> Result<(), String> {
        let path = installer(dir);
        progress(0);
        if self.verified_file(&path).is_ok() {
            return Ok(());
        }
        let name = format!(
            "Transio-v{}-{}",
            self.version,
            platform().ok_or("Unsupported platform")?
        );
        let url = format!(
            "https://github.com/ventpx/Transio/releases/download/v{}/{name}",
            self.version
        );
        let mut response = client
            .get(url)
            .timeout(Duration::from_secs(300))
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|e| e.without_url().to_string())?;
        if response.status() != reqwest::StatusCode::OK
            || response
                .content_length()
                .is_some_and(|size| size != self.size)
        {
            return Err("Invalid download size".into());
        }
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let mut file = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
        let mut hash = Sha256::new();
        let mut total = 0;
        let mut last = 0;
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|e| e.without_url().to_string())?
        {
            total += chunk.len() as u64;
            if total > self.size {
                return Err("Invalid download size".into());
            }
            file.write_all(&chunk).map_err(|e| e.to_string())?;
            hash.update(&chunk);
            let percent = (total * 100 / self.size) as u8;
            if percent > last {
                progress(percent);
                last = percent;
            }
        }
        self.verify(total, hash)?;
        file.as_file().sync_all().map_err(|e| e.to_string())?;
        file.persist(path).map_err(|e| e.to_string())?;
        Ok(())
    }
}

impl State {
    pub fn startup() -> Self {
        if managed()
            && let Ok(dir) = cache()
        {
            let marker = dir.join("pending");
            if let Ok(target) = fs::read_to_string(&marker) {
                let _ = fs::remove_file(marker);
                if target == env!("TRANSIO_VERSION") {
                    let _ = fs::remove_file(installer(&dir));
                } else {
                    return Self::Incomplete;
                }
            }
        }
        Self::Idle
    }

    pub fn automatic(&self, prefs: &settings::Preferences) -> bool {
        managed()
            && OptionKey::AutoUpdate.enabled(prefs)
            && !matches!(self, Self::Incomplete | Self::Installing)
    }

    pub fn handle(&mut self, action: Action) -> Task<Message> {
        match action {
            Action::Check
                if !matches!(
                    self,
                    Self::Checking | Self::Downloading(..) | Self::Installing | Self::Ready(_)
                ) =>
            {
                *self = Self::Checking;
                let (tx, rx) = async_channel::bounded(1);
                let fetch = Task::perform(
                    async move {
                        let client = client()?;
                        let result = latest(&client, env!("TRANSIO_VERSION")).await?;
                        if let Some(pkg) = &result
                            && managed()
                        {
                            pkg.download(&client, &cache()?, |percent| {
                                let _ = tx.try_send(Action::Progress(pkg.version.clone(), percent));
                            })
                            .await?;
                        }
                        Ok(result)
                    },
                    |result| Message::Update(Action::Finished(result)),
                );
                return Task::batch([fetch, Task::run(rx, Message::Update)]);
            }
            Action::Progress(version, percent)
                if matches!(self, Self::Checking | Self::Downloading(..)) =>
            {
                *self = Self::Downloading(version, percent);
            }
            Action::Finished(result) if matches!(self, Self::Checking | Self::Downloading(..)) => {
                *self = match result {
                    Ok(Some(pkg)) if managed() => Self::Ready(pkg),
                    Ok(Some(pkg)) => Self::Manual(pkg.version),
                    Ok(None) => Self::Current,
                    Err(error) => Self::Failed(error),
                };
            }
            Action::Launched(result, restart) => {
                if let Err(error) = result
                    && restart
                {
                    *self = Self::Failed(error);
                } else {
                    return iced::exit();
                }
            }
            _ => {}
        }
        Task::none()
    }
}

impl App {
    pub fn exit_with_update(&mut self, restart: bool) -> Task<Message> {
        if matches!(self.updater, State::Installing) {
            return Task::none();
        }
        if let State::Ready(pkg) = &self.updater
            && (restart || self.updater.automatic(&self.preferences))
        {
            if restart {
                if self.studio.capturing() {
                    self.current.notice = Some(
                        self.label(
                            "Finish your capture before restarting.",
                            "请先完成当前截图，再重启更新。",
                        )
                        .into(),
                    );
                    return Task::none();
                }
                if self.pending_import.is_some()
                    || self.editing.as_ref().is_some_and(|(draft, keys)| {
                        keys != &self.credentials
                            || serde_json::to_vec(draft).ok()
                                != serde_json::to_vec(&self.preferences).ok()
                    })
                {
                    self.current.notice = Some(
                        self.label(
                            "Save or discard your changes before restarting.",
                            "请先保存或取消设置更改，再重启更新。",
                        )
                        .into(),
                    );
                    return Task::none();
                }
            }
            let pkg = pkg.clone();
            self.updater = State::Installing;
            return Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || launch(&pkg, restart))
                        .await
                        .map_err(|e| e.to_string())?
                },
                move |r| Message::Update(Action::Launched(r, restart)),
            );
        }
        if restart { Task::none() } else { iced::exit() }
    }
}

fn launch(pkg: &Package, restart: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    if !installed(&exe) {
        return Err("Unsupported installation".into());
    }
    let dir = cache()?;
    let path = installer(&dir);
    let marker = dir.join("pending");
    // Keep the verified Windows file locked against replacement until CreateProcess.
    let _verified = pkg.verified_file(&path)?;
    let mut cmd = install_command(&path, &exe, pkg, restart)?;
    fs::write(&marker, &pkg.version).map_err(|e| e.to_string())?;
    cmd.spawn().map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(windows)]
fn install_command(
    path: &Path,
    exe: &Path,
    _pkg: &Package,
    restart: bool,
) -> Result<Command, String> {
    use std::os::windows::process::CommandExt;
    // NSIS consumes the unquoted remainder after /D=, including spaces.
    let dir = exe.parent().ok_or("Missing installation directory")?;
    let mut destination = std::ffi::OsString::from("/D=");
    destination.push(dir);
    let mut cmd = Command::new(path);
    cmd.arg("/S")
        .arg(format!("/TRANSIOPID={}", std::process::id()));
    if restart {
        cmd.arg("/RELAUNCH");
    }
    cmd.raw_arg(destination);
    Ok(cmd)
}

#[cfg(unix)]
fn install_command(
    path: &Path,
    exe: &Path,
    pkg: &Package,
    restart: bool,
) -> Result<Command, String> {
    #[cfg(target_os = "macos")]
    {
        let parent = exe.ancestors().nth(4).ok_or("Invalid app bundle")?;
        tempfile::tempdir_in(parent)
            .map_err(|e| format!("Cannot update this app in place. {e}"))?;
    }
    #[cfg(target_os = "linux")]
    if !Path::new("/usr/bin/pkexec").is_file() {
        return Err("Install pkexec to authorize updates.".into());
    }
    let script = include_str!("update/install.sh");
    let mut cmd = Command::new("/bin/sh");
    cmd.arg("-c")
        .arg(script)
        .arg("Transio")
        .arg(std::process::id().to_string())
        .arg(path)
        .arg(exe)
        .arg(if restart { "1" } else { "0" })
        .arg(&pkg.sha256)
        .arg(&pkg.version);
    Ok(cmd)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str) -> Release {
        Release {
            tag_name: tag.into(),
            draft: false,
            prerelease: false,
            assets: vec![Asset {
                name: format!("Transio-{tag}-windows-x86_64.exe"),
                size: 3,
                digest: Some(format!("sha256:{:x}", Sha256::digest(b"abc"))),
            }],
        }
    }

    #[test]
    fn stable_upgrades_previews_without_downgrades_or_cross_platform_installs() {
        let target = "windows-x86_64.exe";
        for tag in ["v0.3.1", "v0.4.0", "v0.4.1-preview.1", "v0.4.1+ci"] {
            assert!(select(release(tag), "0.4.0", target).unwrap().is_none());
        }
        let mut next = release("v0.5.0");
        next.prerelease = true;
        assert!(select(next, "0.4.0", target).unwrap().is_none());
        assert!(
            select(release("v0.4.0"), "0.4.0-preview.1", target)
                .unwrap()
                .is_some()
        );
        assert!(select(release("v0.4.0"), "0.3.3", "macos-arm64.dmg").is_err());
        assert!(select(release("v../0.4.0"), "0.3.3", target).is_err());
        assert!(!installed(Path::new("target/debug/Transio")));
    }

    #[test]
    fn missing_digest_oversize_and_tampered_packages_are_rejected() {
        let pick = |release| select(release, "0.3.3", "windows-x86_64.exe");
        let mut missing = release("v0.4.0");
        missing.assets[0].digest = None;
        assert!(pick(missing).is_err());
        let mut large = release("v0.4.0");
        large.assets[0].size = MAX_PACKAGE + 1;
        assert!(pick(large).is_err());
        let pkg = pick(release("v0.4.0")).unwrap().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = installer(dir.path());
        for text in ["abc", "xyz", "ab", "abcd"] {
            fs::write(&path, text).unwrap();
            assert_eq!(pkg.verified_file(&path).is_ok(), text == "abc");
        }
    }

    #[test]
    fn updates_default_on_and_preserve_an_explicit_opt_out() {
        let defaults = settings::Preferences::default();
        assert!(OptionKey::AutoUpdate.enabled(&defaults));
        let saved: settings::Preferences =
            serde_json::from_str(r#"{"options":{"AutoUpdate":false}}"#).unwrap();
        assert!(!OptionKey::AutoUpdate.enabled(&saved));
    }

    #[test]
    fn late_download_progress_cannot_overwrite_finished_state() {
        let mut state = State::Checking;
        let _ = state.handle(Action::Progress("0.5.0".into(), 20));
        assert!(matches!(state, State::Downloading(_, 20)));
        let _ = state.handle(Action::Finished(Err("offline".into())));
        let _ = state.handle(Action::Progress("0.5.0".into(), 90));
        assert!(matches!(state, State::Failed(_)));
    }

    #[tokio::test]
    #[ignore = "downloads the latest official installer without running it"]
    async fn download_live_release_and_recheck_cache() {
        let client = client().unwrap();
        let pkg = latest(&client, "0.0.1").await.unwrap().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let mut progress = 0;
        pkg.download(&client, dir.path(), |p| {
            assert!(p >= progress);
            progress = p;
        })
        .await
        .unwrap();
        assert_eq!(progress, 100);
        let path = installer(dir.path());
        let verified = pkg.verified_file(&path).unwrap();
        println!(
            "{} {} bytes {}",
            pkg.version,
            verified.metadata().unwrap().len(),
            pkg.sha256
        );
        drop(verified);
        pkg.download(&client, dir.path(), |p| assert_eq!(p, 0))
            .await
            .unwrap();
    }
}
