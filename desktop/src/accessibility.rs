//! macOS may keep an enabled entry for an older build with a different signature.
use crate::{App, Message, PrivacyPanel};
use iced::Task;
use std::process::Command;
use transio_platform::accessibility_allowed;

const BUNDLE_ID: &str = "com.ventpx.Transio";

fn reset_command(bundle: Option<&str>, trusted: bool) -> Option<Command> {
    // Never touch another application's entry, including the terminal used by cargo run.
    if trusted || bundle != Some(BUNDLE_ID) {
        return None;
    }
    let mut command = Command::new("/usr/bin/tccutil");
    command.args(["reset", "Accessibility", BUNDLE_ID]);
    Some(command)
}

pub(super) fn repair(app: &App) -> Task<Message> {
    if accessibility_allowed() {
        return Task::done(Message::RefreshAccessibility);
    }
    let description = app.label(
        "Reset only Transio’s Accessibility permission? If the switch belongs to an older build, macOS will ask you to allow this copy again. Other permissions stay unchanged.",
        "要重置 Transio 的辅助功能授权吗？如果开关对应的是旧版本，请在系统提示后允许当前版本。其他权限不受影响。",
    );
    let manual = app.label(
        "In Accessibility settings, remove the old Transio entry with −, then use + to add the current Transio.app and turn it on.",
        "请在辅助功能设置中选中旧的 Transio，点「−」移除，再点「+」添加当前的 Transio.app 并开启。",
    );
    Task::future(async move {
        let choice = rfd::AsyncMessageDialog::new()
            .set_title("Transio")
            .set_description(description)
            .set_buttons(rfd::MessageButtons::OkCancel)
            .show()
            .await;
        if choice != rfd::MessageDialogResult::Ok {
            return None;
        }
        let reset = tokio::task::spawn_blocking(|| {
            let bundle = objc2::rc::autoreleasepool(|_| {
                objc2_app_kit::NSRunningApplication::currentApplication()
                    .bundleIdentifier()
                    .map(|id| id.to_string())
            });
            reset_command(bundle.as_deref(), accessibility_allowed())
                .and_then(|mut command| command.output().ok())
                .is_some_and(|out| out.status.success())
        })
        .await
        .unwrap_or(false);
        if reset {
            transio_platform::request_accessibility();
        } else if !accessibility_allowed() {
            rfd::AsyncMessageDialog::new()
                .set_title("Transio")
                .set_description(manual)
                .show()
                .await;
            return Some(Message::PrivacyPanel(PrivacyPanel::Accessibility));
        }
        Some(Message::RefreshAccessibility)
    })
    .and_then(|message| match message {
        Message::RefreshAccessibility => wait_for_grant(),
        other => Task::done(other),
    })
}

/// Settings may stay frontmost after the user enables access. Stop checking
/// after a minute. A later window focus or shortcut also checks live access.
pub(super) fn wait_for_grant() -> Task<Message> {
    Task::future(async {
        for _ in 0..60 {
            if accessibility_allowed() {
                return Some(Message::RefreshAccessibility);
            }
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        }
        None
    })
    .and_then(Task::done)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repair_only_targets_untrusted_bundled_transio() {
        for bundle in [None, Some(""), Some("com.apple.Terminal")] {
            assert!(reset_command(bundle, false).is_none());
        }
        assert!(reset_command(Some(BUNDLE_ID), true).is_none());
        let command = reset_command(Some(BUNDLE_ID), false).unwrap();
        assert_eq!(command.get_program(), "/usr/bin/tccutil");
        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            ["reset", "Accessibility", "com.ventpx.Transio"]
        );
    }
}
