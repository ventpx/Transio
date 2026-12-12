//! Keep operational events, never clipboard contents, OCR results, model prompts,
//! provider errors or credentials. Use the app's private data directory.
mod event;
pub use event::Kind;
use event::dispatch;
use std::{
    fs,
    io::Write,
    path::Path,
    sync::{Mutex, OnceLock, mpsc},
};

const FILE_SIZE: u64 = 200 * 1024;
const MAX_FILES: usize = 100;

#[track_caller]
pub fn emit(kind: Kind, function: &'static str, message: &'static str) {
    let site = std::panic::Location::caller();
    let Some(event) = dispatch(
        kind,
        cfg!(debug_assertions),
        message,
        site.file(),
        function,
        site.line(),
    ) else {
        return;
    };
    if event.level == "info" && event.severity == "verbose" {
        return;
    }
    let entry = format!(
        "{} [{}] {} {} {}:{}\n",
        chrono::Utc::now().to_rfc3339(),
        event.severity,
        event.message,
        event.function,
        event.file.rsplit(['/', '\\']).next().unwrap_or(""),
        event.line
    );
    if event.asynchronous {
        static SENDER: OnceLock<mpsc::SyncSender<String>> = OnceLock::new();
        let sender = SENDER.get_or_init(|| {
            let (tx, rx) = mpsc::sync_channel::<String>(128);
            let _ = std::thread::Builder::new()
                .name("diagnostics".into())
                .spawn(move || {
                    for row in rx {
                        persist(&row);
                    }
                });
            tx
        });
        if let Err(mpsc::TrySendError::Full(e) | mpsc::TrySendError::Disconnected(e)) =
            sender.try_send(entry)
        {
            persist(&e)
        }
    } else {
        persist(&entry);
        debug_assert!(!matches!(kind, Kind::Assertion(false)), "{message}");
    }
}

fn persist(entry: &str) {
    static LOCK: Mutex<()> = Mutex::new(());
    eprint!("{entry}");
    if let Ok(_guard) = LOCK.lock()
        && let Ok(dir) = crate::settings::config_path("logs")
    {
        let _ = append(&dir, entry);
    }
}

fn append(dir: &Path, entry: &str) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    let current = dir.join("desktop.log");
    if fs::symlink_metadata(&current).is_ok_and(|f| f.is_symlink()) {
        return Err(std::io::Error::other("Unexpected log link"));
    }
    if fs::metadata(&current).is_ok_and(|f| f.len() + entry.len() as u64 > FILE_SIZE) {
        // After rotating, keep at most 99 backups plus the active file.
        let backup = |num: usize| dir.join(format!("desktop.{num}.log"));
        for i in (1..MAX_FILES).rev() {
            let prev = if i == 1 {
                current.clone()
            } else {
                backup(i - 1)
            };
            if prev.exists() {
                fs::rename(prev, backup(i))?;
            }
        }
    }
    let mut options = fs::OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
        .create(true)
        .append(true)
        .open(current)?
        .write_all(entry.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn log_rotation_preserves_the_previous_file_and_expires_the_oldest() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        fs::write(dir.join("desktop.99.log"), "oldest").unwrap();
        fs::write(dir.join("desktop.98.log"), "recent").unwrap();
        append(dir, &"a".repeat(FILE_SIZE as usize)).unwrap();
        append(dir, "new").unwrap();
        assert_eq!(
            fs::read_to_string(dir.join("desktop.99.log")).unwrap(),
            "recent"
        );
        assert_eq!(
            fs::metadata(dir.join("desktop.1.log")).unwrap().len(),
            FILE_SIZE
        );
        assert_eq!(fs::read_to_string(dir.join("desktop.log")).unwrap(), "new");
    }
}
