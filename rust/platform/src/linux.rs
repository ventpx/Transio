use std::{path::Path, process::Command};

pub(crate) use super::tesseract::recognize;

pub(crate) fn speak(text: &str, language: &str) -> Result<(), String> {
    let mut cmd = Command::new("espeak-ng");
    cmd.arg("--stdin");
    if !language.is_empty() && language != "auto" {
        cmd.args(["-v", language]);
    }
    super::run_with_text(&mut cmd, text)
}

pub(crate) fn capture(path: &Path) -> Result<(), String> {
    // Each chooser handles its own compositor's permission and selection UI.
    let desktop = std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .to_lowercase();
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
    let mut capture = if desktop.contains("kde") {
        let mut cmd = Command::new("spectacle");
        cmd.args(["-r", "-b", "-n", "-o"]);
        cmd
    } else if desktop.contains("gnome") {
        let mut cmd = Command::new("gnome-screenshot");
        cmd.args(["-a", "-f"]);
        cmd
    } else if wayland {
        let area = Command::new("slurp")
            .output()
            .map_err(|e| format!("Start region chooser (slurp): {e}"))?;
        if !area.status.success() {
            return Err("Screen capture cancelled.".into());
        }
        let mut cmd = Command::new("grim");
        cmd.args(["-g", String::from_utf8_lossy(&area.stdout).trim()]);
        cmd
    } else {
        Command::new("import")
    };
    let name = capture.get_program().to_string_lossy().into_owned();
    let status = capture
        .arg(path)
        .status()
        .map_err(|e| format!("{name}: {e}"))?;
    if !status.success() || !path.exists() {
        return Err("Screen capture cancelled or unavailable.".into());
    }
    Ok(())
}
pub(crate) fn selection() -> Result<String, String> {
    let mut cmd = if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        let mut cmd = Command::new("wl-paste");
        cmd.args(["--primary", "--no-newline"]);
        cmd
    } else {
        let mut cmd = Command::new("xclip");
        cmd.args(["-selection", "primary", "-out"]);
        cmd
    };
    let result = cmd
        .output()
        .map_err(|e| format!("{}: {e}", cmd.get_program().to_string_lossy()))?;
    if !result.status.success() {
        return Err("No readable primary selection is available.".into());
    }
    String::from_utf8(result.stdout).map_err(|e| e.to_string())
}
