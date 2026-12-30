//! The Windows installer runs this isolated view before the single-instance
//! check. NSIS still owns extraction, shortcuts, protocol and uninstall data.
mod process;

use crate::theme::{self, Theme};
use iced::{
    Alignment, Element, Fill, Font, Subscription, Task, font,
    widget::{button, column, container, image, row, space, text, text_input},
    window,
};
use std::{
    fs::OpenOptions,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

#[derive(Clone, Debug)]
enum Event {
    Edit(String),
    Browse,
    Picked(Option<PathBuf>),
    Install,
    CloseApp(&'static str),
    Recheck,
    Finished(Result<(), Problem>),
    Open,
    Exit,
}

#[derive(Clone, Copy, Debug)]
enum Problem {
    Location,
    Locked(&'static str),
    Close,
    Write,
    Start,
}

#[derive(Default)]
enum Step {
    #[default]
    Location,
    Waiting(&'static str),
    Working,
    Done,
}

struct Wizard {
    setup: PathBuf,
    dir: String,
    version: String,
    zh: bool,
    step: Step,
    error: Option<Problem>,
    icon: image::Handle,
}

pub(super) fn start() -> Option<iced::Result> {
    if std::env::args_os().nth(1)? != "--transio-setup"
        || !std::env::current_exe()
            .ok()?
            .ends_with("TransioSetupUI.exe")
    {
        return None;
    }
    let setup = process::parent()?;
    let dir = std::env::args().nth(2)?;
    let version = std::env::args().nth(3).unwrap_or_default();
    let zh = sys_locale::get_locale().is_some_and(|s| s.to_lowercase().starts_with("zh"));
    let size = iced::Size::new(520., 436.);
    Some(
        iced::application(
            move || Wizard {
                setup: setup.clone(),
                dir: dir.clone(),
                version: version.clone(),
                zh,
                step: Step::Location,
                error: None,
                icon: image::Handle::from_bytes(
                    include_bytes!("../assets/Transio-256.png").as_slice(),
                ),
            },
            Wizard::update,
            Wizard::view,
        )
        .title(if zh {
            "安装 Transio"
        } else {
            "Transio Setup"
        })
        .window(window::Settings {
            size,
            min_size: Some(size),
            position: window::Position::Centered,
            resizable: false,
            exit_on_close_request: false,
            icon: crate::window_icon(),
            ..Default::default()
        })
        .style(|_, theme: &Theme| iced::theme::Style {
            background_color: theme::canvas(theme),
            text_color: theme::ink(theme),
        })
        .subscription(Wizard::events)
        .run(),
    )
}

// NSIS consumes the rest of the command line after /D=, including spaces.
pub(super) fn destination(command: &mut Command, dir: &Path) {
    let mut arg = std::ffi::OsString::from("/D=");
    arg.push(dir);
    command.raw_arg(arg);
}

fn blocked(dir: &Path) -> Option<&'static str> {
    ["Transio.exe", "transio-server.exe"]
        .into_iter()
        .find(|name| {
            let path = dir.join(name);
            path.exists() && OpenOptions::new().write(true).open(path).is_err()
        })
}

fn install(setup: &Path, dir: &Path, close: Option<&'static str>) -> Result<(), Problem> {
    if let Some(name) = close
        && blocked(dir) == Some(name)
    {
        process::close(dir, name);
        if blocked(dir) == Some(name) {
            return Err(Problem::Close);
        }
    }
    if let Some(name) = blocked(dir) {
        return Err(Problem::Locked(name));
    }
    let mut command = Command::new(setup);
    command.arg("/S");
    destination(&mut command, dir);
    let result = command.status().map_err(|_| Problem::Write)?;
    if result.success() && dir.join("Transio.exe").is_file() {
        Ok(())
    } else {
        Err(blocked(dir).map_or(Problem::Write, Problem::Locked))
    }
}

impl Wizard {
    fn events(&self) -> Subscription<Event> {
        let check = if matches!(self.step, Step::Waiting(_)) {
            iced::time::every(Duration::from_millis(750)).map(|_| Event::Recheck)
        } else {
            Subscription::none()
        };
        Subscription::batch([
            check,
            window::close_requests().map(|_| Event::Exit),
            iced::keyboard::listen().filter_map(|event| match event {
                iced::keyboard::Event::KeyPressed {
                    key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
                    ..
                } => Some(Event::Exit),
                _ => None,
            }),
        ])
    }

    fn update(&mut self, event: Event) -> Task<Event> {
        match event {
            Event::Exit if !matches!(self.step, Step::Working) => return iced::exit(),
            Event::Edit(dir) if matches!(self.step, Step::Location) => {
                if dir != self.dir {
                    self.version.clear();
                }
                self.dir = dir;
                self.error = None;
            }
            Event::Browse => {
                let dir = self.dir.clone();
                return Task::perform(
                    async move {
                        rfd::AsyncFileDialog::new()
                            .set_directory(dir)
                            .pick_folder()
                            .await
                            .map(|h| h.path().to_path_buf())
                    },
                    Event::Picked,
                );
            }
            Event::Picked(Some(path)) => {
                return self.update(Event::Edit(path.to_string_lossy().into_owned()));
            }
            Event::Recheck if matches!(self.step, Step::Waiting(_)) => {
                if let Some(name) = blocked(Path::new(&self.dir)) {
                    self.step = Step::Waiting(name);
                } else {
                    return self.update(Event::Install);
                }
            }
            Event::Install | Event::CloseApp(_)
                if !matches!(self.step, Step::Working | Step::Done) =>
            {
                let close = match event {
                    Event::CloseApp(name) => Some(name),
                    _ => None,
                };
                self.dir = self.dir.trim().replace('/', "\\");
                let dir = PathBuf::from(&self.dir);
                if !dir.is_absolute()
                    || dir.parent().is_none()
                    || dir.is_file()
                    || self
                        .dir
                        .contains(['"', '\r', '\n', '*', '?', '<', '>', '|'])
                {
                    self.error = Some(Problem::Location);
                    return Task::none();
                }
                self.step = Step::Working;
                self.error = None;
                let setup = self.setup.clone();
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || install(&setup, &dir, close))
                            .await
                            .unwrap_or(Err(Problem::Write))
                    },
                    Event::Finished,
                );
            }
            Event::Finished(Ok(())) => self.step = Step::Done,
            Event::Finished(Err(Problem::Locked(name))) => self.step = Step::Waiting(name),
            Event::Finished(Err(e)) => {
                self.error = Some(e);
                self.step = Step::Location;
            }
            Event::Open if matches!(self.step, Step::Done) => {
                if Command::new(Path::new(&self.dir).join("Transio.exe"))
                    .current_dir(&self.dir)
                    .spawn()
                    .is_ok()
                {
                    return iced::exit();
                }
                self.error = Some(Problem::Start);
            }
            _ => {}
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Event, Theme> {
        let l = |en, zh| if self.zh { zh } else { en };
        let strong = Font {
            weight: font::Weight::Semibold,
            ..Font::DEFAULT
        };
        let (heading, primary, panel): (_, _, Element<'_, Event, Theme>) = match self.step {
            Step::Location => {
                let upgrade = !self.version.is_empty();
                let title = if upgrade {
                    l("Update Transio", "更新 Transio")
                } else {
                    l("Install Transio", "安装 Transio")
                };
                let action = if upgrade {
                    l("Update", "更新")
                } else {
                    l("Install", "安装")
                };
                let input = text_input(l("Choose a folder", "选择安装文件夹"), &self.dir)
                    .on_input(Event::Edit)
                    .on_submit(Event::Install)
                    .size(14)
                    .padding(9);
                (
                    title,
                    Some((action, Event::Install)),
                    column![
                        text(l("Install location", "安装位置"))
                            .size(14)
                            .font(strong),
                        row![
                            input,
                            button(text(l("Browse…", "更改…")).size(14))
                                .on_press(Event::Browse)
                                .style(theme::secondary)
                                .padding([9, 14])
                        ]
                        .spacing(10)
                        .align_y(Alignment::Center),
                        text(l(
                            "Your settings and history will be preserved.",
                            "保留已有设置、词典和历史记录。"
                        ))
                        .size(13)
                        .style(theme::caption)
                    ]
                    .spacing(10)
                    .into(),
                )
            }
            Step::Waiting(name) => {
                let desktop = name == "Transio.exe";
                let heading = if desktop {
                    l("Transio is running", "Transio 正在运行")
                } else {
                    l("The server is running", "本地服务正在运行")
                };
                let hint = if desktop {
                    l(
                        "Save your work, then quit Transio from the system tray. Setup will continue automatically.",
                        "请先保存当前内容，在系统托盘中选择「退出 Transio」。退出后将自动继续安装。",
                    )
                } else {
                    l(
                        "Setup will continue once transio-server stops.",
                        "停止 transio-server 后，安装将自动继续。",
                    )
                };
                (
                    heading,
                    Some((
                        l("End task and continue", "结束并继续安装"),
                        Event::CloseApp(name),
                    )),
                    column![
                        text(hint).size(14),
                        text(if desktop {
                            l(
                                "Ending the process may discard unsaved changes.",
                                "直接结束进程可能丢失未保存的内容。",
                            )
                        } else {
                            l(
                                "Ending the server interrupts active requests.",
                                "直接结束服务会中断正在处理的请求。",
                            )
                        })
                        .size(13)
                        .style(theme::warning)
                    ]
                    .spacing(10)
                    .into(),
                )
            }
            Step::Working => (
                l("Installing Transio…", "正在安装 Transio…"),
                None,
                text(l(
                    "Please wait while setup updates the application files.",
                    "正在更新应用文件，请稍候。",
                ))
                .size(15)
                .into(),
            ),
            Step::Done => (
                l("Transio is ready", "安装完成"),
                Some((l("Open Transio", "打开 Transio"), Event::Open)),
                text(l(
                    "Open Transio to translate text or capture your screen.",
                    "现在可以打开 Transio，使用划词翻译和截图标注。",
                ))
                .size(15)
                .into(),
            ),
        };
        let version = env!("TRANSIO_VERSION");
        let author = env!("CARGO_PKG_AUTHORS");
        let label = if matches!(self.step, Step::Location)
            && !self.version.is_empty()
            && self.version != version
        {
            format!("{}  →  {version}    ·    {author}", self.version)
        } else {
            format!("Transio {version}    ·    {author}")
        };
        let error = self.error.map(|problem| {
            text(match problem {
                Problem::Location => l(
                    "Choose a valid installation folder.",
                    "请选择有效的安装文件夹。",
                ),
                Problem::Close | Problem::Locked(_) => l(
                    "File still in use. Quit the app or check folder permissions.",
                    "文件仍被占用或目录不可写。请手动退出或更改安装位置。",
                ),
                Problem::Write => l(
                    "Installation failed. Check disk space and folder permissions.",
                    "安装未完成，请检查磁盘空间和文件夹权限。",
                ),
                Problem::Start => l(
                    "Open Transio from the Start menu.",
                    "请从开始菜单打开 Transio。",
                ),
            })
            .size(13)
            .style(theme::warning)
        });
        let action = primary.map(|(name, msg)| {
            row![
                button(
                    text(if matches!(self.step, Step::Done) {
                        l("Done", "完成")
                    } else {
                        l("Cancel", "取消")
                    })
                    .size(14)
                )
                .padding([10, 20])
                .style(theme::secondary)
                .on_press(Event::Exit),
                button(text(name).size(14).font(strong))
                    .padding([10, 24])
                    .on_press(msg),
            ]
            .spacing(10)
        });
        container(
            column![
                image(self.icon.clone()).width(78).height(78),
                text(heading).size(26).font(strong),
                text(label).size(14).style(theme::caption),
                space().height(4),
                container(panel).padding(18).width(Fill).style(theme::card),
                error,
                space().height(Fill),
                action
            ]
            .align_x(Alignment::Center)
            .spacing(10),
        )
        .padding([26, 32])
        .width(Fill)
        .height(Fill)
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::fs::OpenOptionsExt;

    #[test]
    fn checks_both_files_without_touching_existing_data() {
        let dir = tempfile::tempdir().unwrap();
        let lock = |name| {
            let path = dir.path().join(name);
            std::fs::write(&path, b"original").unwrap();
            OpenOptions::new()
                .read(true)
                .share_mode(1)
                .open(path)
                .unwrap()
        };
        let desktop = lock("Transio.exe");
        let server = lock("transio-server.exe");
        assert_eq!(blocked(dir.path()), Some("Transio.exe"));
        drop(desktop);
        assert_eq!(blocked(dir.path()), Some("transio-server.exe"));
        drop(server);
        assert_eq!(blocked(dir.path()), None);
        for file in ["Transio.exe", "transio-server.exe"] {
            assert_eq!(std::fs::read(dir.path().join(file)).unwrap(), b"original");
        }
    }
}
