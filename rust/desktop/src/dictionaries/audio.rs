use std::sync::Arc;

#[derive(Clone)]
pub struct Audio(pub(super) Arc<[u8]>);

impl std::fmt::Debug for Audio {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Pronunciation").field(&self.0.len()).finish()
    }
}

pub async fn play(clip: Audio) -> Result<(), String> {
    tokio::task::spawn_blocking(move || {
        let pcm = easydict_mdict::decode_pronunciation(clip.0).map_err(|e| e.to_string())?;
        output(&pcm).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(target_os = "windows")]
fn output(pcm: &[u8]) -> std::io::Result<()> {
    #[link(name = "winmm")]
    unsafe extern "system" {
        fn PlaySoundW(sound: *const u16, module: *mut std::ffi::c_void, flags: u32) -> i32;
    }
    // SAFETY: SND_MEMORY (4) takes a pointer to a complete WAVE buffer. The
    // call is synchronous, so the byte slice stays alive until playback ends.
    if unsafe { PlaySoundW(pcm.as_ptr().cast(), std::ptr::null_mut(), 4 | 2) } == 0 {
        return Err(std::io::Error::other("Windows audio output unavailable."));
    }
    Ok(())
}

#[cfg(not(target_os = "windows"))]
fn output(pcm: &[u8]) -> std::io::Result<()> {
    use std::{io::Write, process::Command};
    #[cfg(target_os = "macos")]
    let players = ["/usr/bin/afplay"];
    #[cfg(not(target_os = "macos"))]
    let players = ["pw-play", "paplay", "aplay"];
    let mut file = tempfile::Builder::new().suffix(".wav").tempfile()?;
    file.write_all(pcm)?;
    file.flush()?;
    for player in players {
        if Command::new(player)
            .arg(file.path())
            .output()
            .is_ok_and(|result| result.status.success())
        {
            return Ok(());
        }
    }
    Err(std::io::Error::other(format!(
        "Cannot play the pronunciation using {}.",
        players.join(", ")
    )))
}
