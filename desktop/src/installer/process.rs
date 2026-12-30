//! Only target the desktop and server from the directory selected in the wizard.
use std::{
    ffi::OsString,
    fs, io,
    os::windows::{
        ffi::OsStringExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::{Path, PathBuf},
    ptr,
};
use windows_sys::Win32::{
    Foundation::{FILETIME, INVALID_HANDLE_VALUE},
    System::{
        Diagnostics::ToolHelp::*,
        RestartManager::*,
        Threading::{
            GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
            QueryFullProcessImageNameW,
        },
    },
};

fn processes(mut visit: impl FnMut(&PROCESSENTRY32W)) -> io::Result<()> {
    // SAFETY: the snapshot is owned for the entire enumeration. The API writes
    // into an initialized PROCESSENTRY32W of the specified size.
    unsafe {
        let raw = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if raw == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let handle = OwnedHandle::from_raw_handle(raw);
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(handle.as_raw_handle(), &mut entry);
        while more != 0 {
            visit(&entry);
            more = Process32NextW(handle.as_raw_handle(), &mut entry);
        }
    }
    Ok(())
}

fn image(pid: u32) -> Option<(PathBuf, RM_UNIQUE_PROCESS)> {
    // SAFETY: use the same process handle for the path and creation time,
    // so a recycled PID cannot redirect a shutdown request.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let handle = OwnedHandle::from_raw_handle(handle);
        let mut path = [0u16; 1024];
        let mut len = path.len() as u32;
        let mut process = RM_UNIQUE_PROCESS {
            dwProcessId: pid,
            ..Default::default()
        };
        let mut exit = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        if QueryFullProcessImageNameW(handle.as_raw_handle(), 0, path.as_mut_ptr(), &mut len) == 0
            || GetProcessTimes(
                handle.as_raw_handle(),
                &mut process.ProcessStartTime,
                &mut exit,
                &mut kernel,
                &mut user,
            ) == 0
        {
            return None;
        }
        Some((
            PathBuf::from(OsString::from_wide(&path[..len as usize])),
            process,
        ))
    }
}

// The installer engine is the still-running NSIS parent, never a command from a URL.
pub(super) fn parent() -> Option<PathBuf> {
    let mut parent = None;
    processes(|p| {
        if p.th32ProcessID == std::process::id() {
            parent = image(p.th32ParentProcessID).map(|(path, _)| path);
        }
    })
    .ok()?;
    parent
}

pub(super) fn close(dir: &Path, name: &str) -> bool {
    let Ok(target) = dir.join(name).canonicalize() else {
        return false;
    };
    let mut apps = vec![];
    let _ = processes(|p| {
        let len = p
            .szExeFile
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(p.szExeFile.len());
        if String::from_utf16_lossy(&p.szExeFile[..len]).eq_ignore_ascii_case(name)
            && let Some((path, process)) = image(p.th32ProcessID)
            && fs::canonicalize(path).is_ok_and(|file| file == target)
        {
            apps.push(process);
        }
    });
    if apps.is_empty() {
        return false;
    }
    // SAFETY: register only the exact process identities, never all users of
    // a file. Windows first requests shutdown and handles unresponsive apps.
    unsafe {
        let mut session = 0;
        let mut key = [0u16; 33];
        if RmStartSession(&mut session, 0, key.as_mut_ptr()) != 0 {
            return false;
        }
        let ok = RmRegisterResources(
            session,
            0,
            ptr::null(),
            apps.len() as u32,
            apps.as_ptr(),
            0,
            ptr::null(),
        ) == 0
            && RmShutdown(session, RmForceShutdown as u32, None) == 0;
        RmEndSession(session);
        ok
    }
}
