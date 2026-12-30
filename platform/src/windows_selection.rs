use crate::SelectionError;
#[path = "windows_terminal.rs"]
mod terminal;
use std::time::Duration;
use windows::Win32::{
    System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
    UI::Accessibility::{
        CUIAutomation, IUIAutomation, IUIAutomationTextPattern, UIA_EditControlTypeId,
        UIA_TextPatternId,
    },
};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::{
        Controls::{EM_GETPASSWORDCHAR, EM_GETSEL},
        WindowsAndMessaging::*,
    },
};

#[derive(Clone, Copy, PartialEq, Eq)]
struct Focus {
    window: isize,
    control: isize,
    process: u32,
}

fn focus() -> Option<Focus> {
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    let mut process = 0;
    // SAFETY: thread zero queries the foreground input queue. Both outputs are local.
    unsafe {
        if GetGUIThreadInfo(0, &mut info) == 0 || info.hwndActive.is_null() {
            return None;
        }
        let control = if info.hwndFocus.is_null() {
            info.hwndActive
        } else {
            info.hwndFocus
        };
        if GetWindowThreadProcessId(control, &mut process) == 0 {
            return None;
        }
        Some(Focus {
            window: info.hwndActive as _,
            control: control as _,
            process,
        })
    }
}

/// Bind a manual lookup to the source window before dispatching to the worker.
pub fn selection_request() -> impl FnOnce() -> Result<String, SelectionError> + Send {
    let source = focus();
    move || read(source, true)
}

fn process_name(source: Focus) -> Option<String> {
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        System::Threading::{
            OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
        },
    };
    let mut path = [0u16; 1024];
    let mut len = path.len() as u32;
    // SAFETY: query only the foreground process image name and close our handle.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, source.process);
        if process.is_null() {
            return None;
        }
        let ok = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut len);
        CloseHandle(process);
        (ok != 0).then(|| {
            String::from_utf16_lossy(&path[..len as usize])
                .rsplit('\\')
                .next()
                .unwrap_or_default()
                .to_owned()
        })
    }
}

pub(crate) fn selection(blocked: &[String]) -> Result<String, SelectionError> {
    let source = focus().ok_or(SelectionError::NoSelection)?;
    if source.process == std::process::id() {
        return Err(SelectionError::NoSelection);
    }
    if !blocked.is_empty() {
        let name = process_name(source).ok_or(SelectionError::Blocked)?;
        if blocked.iter().any(|app| app.eq_ignore_ascii_case(&name)) {
            return Err(SelectionError::Blocked);
        }
    }
    read(Some(source), false)
}

fn read(source: Option<Focus>, manual: bool) -> Result<String, SelectionError> {
    use SelectionError::{NoSelection, SelectionChanged};
    let source = source.ok_or(NoSelection)?;
    if focus() != Some(source) {
        return Err(SelectionChanged);
    }
    let hwnd = source.control as HWND;
    let mut class = [0u16; 64];
    // SAFETY: GetClassNameW writes at most the supplied number of UTF-16 units.
    let len = unsafe { GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32) };
    let class = String::from_utf16_lossy(&class[..len as usize]);
    let terminal = manual && terminal::supports_copy(source, &class);
    let result = if class.eq_ignore_ascii_case("Edit") {
        edit_selection(hwnd)
    } else {
        super::with_runtime(|| {
            // SAFETY: the automation client and its elements stay in this COM apartment.
            let automation: IUIAutomation =
                unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)? };
            // Chromium may expose only its window until the first accessibility request.
            for delay in [0, 40, 100] {
                if delay != 0 {
                    if terminal || (!manual && !class.starts_with("Chrome_")) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(delay));
                    if focus() != Some(source) {
                        return Ok(Err(SelectionChanged));
                    }
                }
                match accessible_selection(&automation, source.process) {
                    Err(NoSelection) => continue,
                    result => return Ok(result),
                }
            }
            Ok(Err(NoSelection))
        })?
    };
    if focus() != Some(source) {
        return Err(SelectionChanged);
    }
    match result {
        Ok(text) if !text.trim().is_empty() => Ok(text),
        Err(NoSelection) if terminal => terminal::copy_selection(source),
        Ok(_) => Err(NoSelection),
        Err(e) => Err(e),
    }
}

fn accessible_selection(
    automation: &IUIAutomation,
    process: u32,
) -> Result<String, SelectionError> {
    use SelectionError::{NoSelection, SecureField};
    // SAFETY: only inspect the focused element and its ancestors in this application.
    unsafe {
        let mut element = automation.GetFocusedElement().map_err(|_| NoSelection)?;
        for _ in 0..6 {
            if element.CurrentProcessId().map_err(|_| NoSelection)? as u32 != process {
                break;
            }
            if element
                .CurrentIsPassword()
                .map_err(|_| NoSelection)?
                .as_bool()
            {
                return Err(SecureField);
            }
            if let Ok(pattern) =
                element.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
            {
                let ranges = pattern.GetSelection().map_err(|_| NoSelection)?;
                let mut parts = Vec::new();
                for i in 0..ranges.Length().map_err(|_| NoSelection)? {
                    let range = ranges.GetElement(i).map_err(|_| NoSelection)?;
                    parts.push(range.GetText(-1).map_err(|_| NoSelection)?.to_string());
                }
                return Ok(parts.join("\n"));
            }
            // Never substitute a document's old selection for an empty input field.
            if element.CurrentControlType().map_err(|_| NoSelection)? == UIA_EditControlTypeId {
                break;
            }
            element = automation
                .RawViewWalker()
                .and_then(|w| w.GetParentElement(&element))
                .map_err(|_| NoSelection)?;
        }
    }
    Err(NoSelection)
}

// Classic EDIT controls can expose a selection without implementing UIA TextPattern.
fn edit_selection(hwnd: HWND) -> Result<String, SelectionError> {
    use SelectionError::{NoSelection, SecureField};
    // SAFETY: only system-marshalled messages are used. Pointers refer to local
    // buffers that live through the synchronous calls, with lengths in UTF-16 units.
    unsafe {
        let send = |msg, w, l| {
            let mut result = 0;
            (SendMessageTimeoutW(
                hwnd,
                msg,
                w,
                l,
                SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT,
                150,
                &mut result,
            ) != 0)
                .then_some(result)
                .ok_or(NoSelection)
        };
        if GetWindowLongW(hwnd, GWL_STYLE) & ES_PASSWORD != 0
            || send(EM_GETPASSWORDCHAR, 0, 0)? != 0
        {
            return Err(SecureField);
        }
        let (mut start, mut end) = (0u32, 0u32);
        send(
            EM_GETSEL,
            (&mut start as *mut u32) as usize,
            (&mut end as *mut u32) as isize,
        )?;
        if start >= end || end > 4 * 1024 * 1024 {
            return Err(NoSelection);
        }
        let mut buf = vec![0u16; end as usize + 1];
        let len = send(WM_GETTEXT, buf.len(), buf.as_mut_ptr() as isize)?;
        if len < end as usize {
            return Err(SelectionError::SelectionChanged);
        }
        String::from_utf16(&buf[start as usize..end as usize]).map_err(|_| NoSelection)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::{Win32::UI::Controls::EM_SETSEL, w};

    #[test]
    fn classic_edit_reads_only_selected_utf16_units() {
        // SAFETY: create, use and destroy a hidden EDIT on the same thread.
        unsafe {
            let hwnd = CreateWindowExW(
                0,
                w!("EDIT"),
                w!("before😀中文after"),
                WS_POPUP,
                0,
                0,
                100,
                20,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
            );
            assert!(!hwnd.is_null());
            SendMessageW(hwnd, EM_SETSEL, 6, 10);
            let selected = edit_selection(hwnd);
            SendMessageW(hwnd, EM_SETSEL, 8, 8);
            let empty = edit_selection(hwnd);
            SendMessageW(hwnd, EM_SETSEL, 0, 6);
            SendMessageW(
                hwnd,
                windows_sys::Win32::UI::Controls::EM_SETPASSWORDCHAR,
                42,
                0,
            );
            let password = edit_selection(hwnd);
            DestroyWindow(hwnd);
            assert_eq!(selected.as_deref(), Ok("😀中文"));
            assert_eq!(empty, Err(SelectionError::NoSelection));
            assert_eq!(password, Err(SelectionError::SecureField));
        }
    }
}
