//! The three title bar targets supported by EZOpenLinkButton.
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};

#[derive(Clone, Copy, Debug)]
pub enum QuickLink {
    Eudic,
    Search,
    #[cfg(target_os = "macos")]
    Dictionary,
}

impl QuickLink {
    fn address(self, query: &str) -> String {
        let query = query.trim();
        let encoded = utf8_percent_encode(query, NON_ALPHANUMERIC);
        match self {
            Self::Eudic => format!("eudic://dict/{encoded}"),
            #[cfg(target_os = "macos")]
            Self::Dictionary => format!("dict://{encoded}"),
            Self::Search if query.starts_with("https://") || query.starts_with("http://") => {
                query.into()
            }
            Self::Search => format!("https://www.google.com/search?q={encoded}"),
        }
    }

    pub fn open(self, query: &str) -> Result<(), String> {
        let address = self.address(query);
        #[cfg(target_os = "windows")]
        let success = {
            use std::ptr::{null, null_mut};
            use windows_sys::Win32::UI::Shell::ShellExecuteW;
            let wide: Vec<_> = address.encode_utf16().chain(Some(0)).collect();
            // SAFETY: The null-terminated URL is alive throughout this ShellExecuteW call.
            let result =
                unsafe { ShellExecuteW(null_mut(), null(), wide.as_ptr(), null(), null(), 1) };
            result as isize > 32
        };
        #[cfg(not(target_os = "windows"))]
        let success = std::process::Command::new(if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        })
        .arg(address)
        .status()
        .map_err(|e| e.to_string())?
        .success();
        if success {
            Ok(())
        } else {
            Err("No application could open this link.".into())
        }
    }
}
