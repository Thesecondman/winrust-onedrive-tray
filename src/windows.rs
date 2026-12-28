use crate::Result;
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
        Foundation::{CloseHandle, ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_ITEMS, WAIT_OBJECT_0},
        Globalization::lstrcmpiW,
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
        return Err(format!("找不到 Program Files ({hr:#x})").into());
    }
    let end = buf
        .iter()
        .position(|&c| c == 0)
        .ok_or("Program Files 路径过长")?;
    let dir = PathBuf::from(OsString::from_wide(&buf[..end])).join("topbar");
    if !dir.join("topbar.exe").is_file() {
        return Err("请先安装 WinRust topbar。".into());
    }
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
            return Err("无法更新 topbar.cfg，请检查配置格式和管理员权限。".into());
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

pub fn refresh(ids: &[u32]) -> Result<usize> {
    let mut sent = 0;
    unsafe {
        let msg = RegisterWindowMessageW(w!("TaskbarCreated"));
        if msg == 0 {
            return Err(io::Error::last_os_error().into());
        }
        // OneDrive may use a message-only window. Never broadcast to other apps.
        for parent in [null_mut(), HWND_MESSAGE] {
            let mut hwnd = null_mut();
            loop {
                hwnd = FindWindowExW(parent, hwnd, null(), null());
                if hwnd.is_null() {
                    break;
                }
                let mut pid = 0;
                GetWindowThreadProcessId(hwnd, &mut pid);
                if ids.contains(&pid) && PostMessageW(hwnd, msg, 0, 0) != 0 {
                    sent += 1;
                }
            }
        }
    }
    if sent == 0 {
        return Err("OneDrive 尚未就绪，请稍后刷新。".into());
    }
    Ok(sent)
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
