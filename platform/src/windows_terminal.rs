//! Manual terminal lookups only. Never synthesize Ctrl+C (interrupt) or
//! trigger clipboard operations from the selection watcher or HTTP server.
use super::{Focus, focus};
use crate::SelectionError::{self, NoSelection, SelectionChanged};
use clipboard_win::{Clipboard, EnumFormats, formats::*, raw};
use std::{thread::sleep, time::Duration};
use windows_sys::Win32::{
    Foundation::CloseHandle,
    System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    },
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::GetWindowThreadProcessId},
};

// Windows Terminal exposes UIA TextPattern. Only Winc and its Crow fork
// need the copy fallback for their custom-drawn terminal.
pub(super) fn supports_copy(source: Focus, class: &str) -> bool {
    if class != "Window Class" || source.control != source.window {
        return false;
    }
    let mut path = [0u16; 1024];
    let mut len = path.len() as u32;
    // SAFETY: query only the foreground process image name and close our handle.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, source.process);
        if process.is_null() {
            return false;
        }
        let ok = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut len);
        CloseHandle(process);
        ok != 0
            && String::from_utf16_lossy(&path[..len as usize])
                .rsplit('\\')
                .next()
                .is_some_and(|name| {
                    name.eq_ignore_ascii_case("winc.exe") || name.eq_ignore_ascii_case("crow.exe")
                })
    }
}

fn modifiers_down() -> bool {
    [VK_MENU, VK_SHIFT, VK_CONTROL, VK_LWIN, VK_RWIN]
        .into_iter()
        // SAFETY: querying the state of these virtual keys needs no pointers.
        .any(|key| unsafe { GetAsyncKeyState(key.into()) < 0 })
}

fn copy_keys() -> bool {
    let key = |vk, flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                dwFlags: flags,
                ..Default::default()
            },
        },
    };
    let keys = [
        key(VK_CONTROL, 0),
        key(VK_INSERT, KEYEVENTF_EXTENDEDKEY),
        key(VK_INSERT, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP),
        key(VK_CONTROL, KEYEVENTF_KEYUP),
    ];
    // SAFETY: the entire chord is submitted in one call from a live INPUT array.
    unsafe { SendInput(4, keys.as_ptr(), size_of::<INPUT>() as i32) == 4 }
}

// Keep the actual payloads, not OLE's process-local bookkeeping handles.
// Decline the copy if any format cannot be safely round-tripped.
fn snapshot() -> Option<Vec<(u32, Vec<u8>)>> {
    let mut saved = Vec::new();
    let mut budget = 64 * 1024 * 1024usize;
    for format in EnumFormats::new() {
        match format {
            CF_BITMAP if raw::is_format_avail(CF_DIB) => continue,
            CF_UNICODETEXT | CF_TEXT | CF_OEMTEXT | CF_LOCALE | CF_DIB | CF_DIBV5 | CF_HDROP => {}
            0xc000..=0xffff => match raw::format_name_big(format)?.as_str() {
                "DataObject" | "Ole Private Data" => continue,
                "HTML Format"
                | "Rich Text Format"
                | "PNG"
                | "Preferred DropEffect"
                | "CanIncludeInClipboardHistory"
                | "CanUploadToCloudClipboard"
                | "ExcludeClipboardContentFromMonitorProcessing" => {}
                _ => return None,
            },
            _ => return None,
        }
        budget = budget.checked_sub(raw::size(format)?.get())?;
        let mut data = Vec::new();
        raw::get_vec(format, &mut data).ok()?;
        saved.push((format, data));
    }
    Some(saved)
}

pub(super) fn copy_selection(source: Focus) -> Result<String, SelectionError> {
    for _ in 0..60 {
        if !modifiers_down() {
            break;
        }
        sleep(Duration::from_millis(10));
    }
    let (saved, before) = {
        let _clip = Clipboard::new_attempts(5).map_err(|_| NoSelection)?;
        (snapshot().ok_or(NoSelection)?, raw::seq_num())
    };
    if focus() != Some(source) || modifiers_down() || raw::seq_num() != before {
        return Err(SelectionChanged);
    }
    if !copy_keys() {
        return Err(NoSelection);
    }
    for _ in 0..40 {
        sleep(Duration::from_millis(10));
        if raw::seq_num() == before {
            continue;
        }
        let Ok(_clip) = Clipboard::new() else {
            continue;
        };
        // Winc can publish ownerless text. Never restore over another app's copy.
        if let Some(owner) = raw::get_owner() {
            let mut pid = 0;
            // SAFETY: the output PID is local; the clipboard remains locked.
            unsafe { GetWindowThreadProcessId(owner.as_ptr().cast(), &mut pid) };
            if pid != source.process {
                return Err(SelectionChanged);
            }
        } else if focus() != Some(source)
            || EnumFormats::new()
                .any(|f| !matches!(f, CF_UNICODETEXT | CF_TEXT | CF_OEMTEXT | CF_LOCALE))
        {
            return Err(SelectionChanged);
        }
        if !raw::is_format_avail(CF_UNICODETEXT) {
            return Err(NoSelection);
        }
        let text = clipboard_win::get::<String, _>(clipboard_win::Unicode);
        raw::empty().map_err(|_| NoSelection)?;
        for (format, bytes) in saved {
            raw::set_without_clear(format, &bytes).map_err(|_| NoSelection)?;
        }
        if focus() != Some(source) {
            return Err(SelectionChanged);
        }
        return text.ok().filter(|s| is_selection(s)).ok_or(NoSelection);
    }
    Err(NoSelection)
}

fn is_selection(text: &str) -> bool {
    // With no selection Winc's editor copies the current line, always
    // including a line ending, even on the last line of a file.
    let line = text.trim_end_matches(['\r', '\n']);
    !line.trim().is_empty() && (line == text || line.contains(['\r', '\n']))
}

#[cfg(test)]
#[test]
fn reject_editor_line_copy_without_a_selection() {
    assert!(!is_selection("old input\r\n"));
    assert!(!is_selection("old input\n"));
    assert!(!is_selection(" \r\n"));
    assert!(is_selection("中文"));
    assert!(is_selection("a\r\nb\r\n"));
}
