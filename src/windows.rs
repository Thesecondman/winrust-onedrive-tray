use crate::{Result, lang::tr};
use std::{
    env,
    ffi::{OsStr, OsString},
    io,
    mem::size_of,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::{
            CloseHandle, ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_ITEMS, HWND, RECT, WAIT_OBJECT_0,
        },
        Globalization::lstrcmpiW,
        Storage::FileSystem::MoveFileW,
        System::{
            Registry::*,
            RemoteDesktop::*,
            Threading::{GetCurrentProcessId, GetExitCodeProcess, INFINITE, WaitForSingleObject},
        },
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::w,
};

fn wide(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(Some(0)).collect()
}

// Unlike fs::rename, MoveFileW will never replace a destination that appeared meanwhile.
pub fn move_new(from: &Path, to: &Path) -> Result<()> {
    if unsafe {
        MoveFileW(
            wide(from.as_os_str()).as_ptr(),
            wide(to.as_os_str()).as_ptr(),
        )
    } == 0
    {
        return Err(io::Error::last_os_error().into());
    }
    Ok(())
}

pub fn dialog(text: &str, flags: MESSAGEBOX_STYLE) -> i32 {
    let message = wide(text.as_ref());
    unsafe {
        MessageBoxW(
            null_mut(),
            message.as_ptr(),
            w!("WinRust · OneDrive"),
            flags,
        )
    }
}

pub fn topbar_dir() -> Result<PathBuf> {
    // The elevated code never takes a target path from arguments or the environment.
    let mut buf = [0u16; 260];
    let hr = unsafe {
        SHGetFolderPathW(
            null_mut(),
            CSIDL_PROGRAM_FILES as i32,
            null_mut(),
            0,
            buf.as_mut_ptr(),
        )
    };
    if hr != 0 {
        return Err(format!(
            "{} ({hr:#x})",
            tr("找不到 Program Files", "Cannot locate Program Files")
        )
        .into());
    }
    let end = buf.iter().position(|&c| c == 0).ok_or(tr(
        "Program Files 路径过长",
        "Program Files path is too long.",
    ))?;
    let dir = PathBuf::from(OsString::from_wide(&buf[..end])).join("topbar");
    Ok(dir)
}

pub fn elevate(arg: &str) -> Result<()> {
    let exe = wide(env::current_exe()?.as_os_str());
    let params = wide(arg.as_ref());
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: exe.as_ptr(),
        lpParameters: params.as_ptr(),
        nShow: SW_HIDE,
        ..Default::default()
    };
    unsafe {
        if ShellExecuteExW(&mut info) == 0 {
            return Err(io::Error::last_os_error().into());
        }
        let mut code = 1;
        let ok = WaitForSingleObject(info.hProcess, INFINITE) == WAIT_OBJECT_0
            && GetExitCodeProcess(info.hProcess, &mut code) != 0
            && code == 0;
        CloseHandle(info.hProcess);
        if !ok {
            return Err(tr(
                "无法更新 topbar.cfg，请检查配置格式和管理员权限。",
                "Cannot update topbar.cfg. Check its format and administrator permissions.",
            )
            .into());
        }
    }
    Ok(())
}

pub fn clients() -> Result<Vec<u32>> {
    let mut session = 0;
    let mut entries = null_mut();
    let mut count = 0;
    let mut ids = Vec::new();
    unsafe {
        if ProcessIdToSessionId(GetCurrentProcessId(), &mut session) == 0
            || WTSEnumerateProcessesW(WTS_CURRENT_SERVER_HANDLE, 0, 1, &mut entries, &mut count)
                == 0
        {
            return Err(io::Error::last_os_error().into());
        }
        // WTS owns both the array and the null-terminated names until WTSFreeMemory.
        for index in 0..count {
            let p = &*entries.add(index as usize);
            if p.SessionId != session || p.pProcessName.is_null() {
                continue;
            }
            if lstrcmpiW(p.pProcessName, w!("OneDrive.exe")) == 0 {
                ids.push(p.ProcessId);
            }
        }
        WTSFreeMemory(entries.cast());
    }
    Ok(ids)
}

// Observed on the Windows OneDrive desktop client for both personal and work accounts.
// The account suffix varies. The window must still belong to a local OneDrive process.
const ACCOUNT_CLASS: &str = "SkyDrive Class Name {090B42FF-7B26-4416-99B6-CB17896CF07C}";
const ICON_ID: u32 = 501;

fn account_class(name: &str) -> bool {
    name.strip_prefix(ACCOUNT_CLASS)
        .is_some_and(|tail| tail.is_empty() || tail.starts_with('-'))
}

fn registered(hwnd: HWND) -> bool {
    let key = NOTIFYICONIDENTIFIER {
        cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
        hWnd: hwnd,
        uID: ICON_ID,
        ..Default::default()
    };
    let mut rect = RECT::default();
    let hr = unsafe { Shell_NotifyIconGetRect(&key, &mut rect) };
    hr >= 0 && rect.right > rect.left && rect.bottom > rect.top
}

fn owner(hwnd: HWND) -> u32 {
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, &mut pid);
    }
    pid
}

fn targets(ids: &[u32]) -> Vec<(HWND, u32)> {
    let mut windows = Vec::new();
    if ids.is_empty() {
        return windows;
    }
    let mut buf = [0; 256];
    unsafe {
        let mut hwnd = null_mut();
        loop {
            hwnd = FindWindowExW(null_mut(), hwnd, null(), null());
            if hwnd.is_null() {
                break;
            }
            let pid = owner(hwnd);
            if !ids.contains(&pid) {
                continue;
            }
            let n = GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
            if n > 0 && account_class(&String::from_utf16_lossy(&buf[..n as usize])) {
                windows.push((hwnd, pid));
            }
        }
    }
    windows
}

fn confirmed(targets: &[(HWND, u32)]) -> usize {
    targets
        .iter()
        .filter(|&&(h, pid)| owner(h) == pid && registered(h))
        .count()
}

pub fn icon_count(ids: &[u32]) -> usize {
    confirmed(&targets(ids))
}

pub fn refresh(ids: &[u32]) -> Result<(usize, usize)> {
    let msg = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    if msg == 0 {
        return Err(io::Error::last_os_error().into());
    }
    let mut sent = targets(ids);
    sent.retain(|&(h, pid)| owner(h) == pid && unsafe { PostMessageW(h, msg, 0, 0) != 0 });
    if sent.is_empty() {
        return Err(tr(
            "未找到可刷新的 OneDrive 账户窗口，请稍后重试。",
            "No OneDrive account window accepted a refresh. Try again shortly.",
        )
        .into());
    }
    // A successful PostMessage only confirms queuing. Check the shell separately.
    let mut count = 0;
    for _ in 0..5 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        count = confirmed(&sent);
        if count == sent.len() {
            break;
        }
    }
    Ok((sent.len(), count))
}

#[test]
fn only_account_windows_receive_requests() {
    assert!(account_class(&format!("{ACCOUNT_CLASS}-Personal")));
    assert!(account_class(&format!("{ACCOUNT_CLASS}-Business2")));
    assert!(!account_class("OneDriveReactNativeWin32WindowClass"));
    assert!(!account_class(
        "SkyDrive Class Name {026CC316-C268-4EAC-B8FB-AA51BFE323E2}"
    ));
    assert!(!account_class("IME"));
}

fn reg_text(key: HKEY, sub: *const u16, value: *const u16) -> Option<String> {
    let mut buf = [0u16; 2048];
    let mut bytes = size_of_val(&buf) as u32;
    let rc = unsafe {
        RegGetValueW(
            key,
            sub,
            value,
            RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ,
            null_mut(),
            buf.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if rc != 0 {
        return None;
    }
    let end = buf.iter().position(|&c| c == 0)?;
    Some(String::from_utf16_lossy(&buf[..end]))
}

// WinRust uses Windows 11's promoted icons until a custom pin list exists.
pub fn default_pins() -> Result<String> {
    let build = reg_text(
        HKEY_LOCAL_MACHINE,
        w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion"),
        w!("CurrentBuildNumber"),
    );
    if build.and_then(|s| s.parse::<u32>().ok()).unwrap_or(0) < 22000 {
        return Ok(String::new());
    }
    let mut key = null_mut();
    let rc = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!(r"Control Panel\NotifyIconSettings"),
            0,
            KEY_READ,
            &mut key,
        )
    };
    if rc == ERROR_FILE_NOT_FOUND {
        return Ok(String::new());
    }
    if rc != 0 {
        return Err(io::Error::from_raw_os_error(rc as i32).into());
    }
    let mut pins = vec![];
    for index in 0.. {
        let mut name = [0u16; 256];
        let mut len = name.len() as u32;
        let rc = unsafe {
            RegEnumKeyExW(
                key,
                index,
                name.as_mut_ptr(),
                &mut len,
                null(),
                null_mut(),
                null_mut(),
                null_mut(),
            )
        };
        if rc == ERROR_NO_MORE_ITEMS {
            break;
        }
        if rc != 0 {
            unsafe {
                RegCloseKey(key);
            }
            return Err(io::Error::from_raw_os_error(rc as i32).into());
        }
        let mut flag = 0u32;
        let mut bytes = 4;
        let rc = unsafe {
            RegGetValueW(
                key,
                name.as_ptr(),
                w!("IsPromoted"),
                RRF_RT_REG_DWORD,
                null_mut(),
                (&mut flag as *mut u32).cast(),
                &mut bytes,
            )
        };
        if rc == 0
            && flag == 1
            && let Some(path) = reg_text(key, name.as_ptr(), w!("ExecutablePath"))
            && let Some(file) = Path::new(&path).file_name()
        {
            pins.push(file.to_string_lossy().to_lowercase());
        }
    }
    unsafe {
        RegCloseKey(key);
    }
    Ok(pins.join("\n"))
}
