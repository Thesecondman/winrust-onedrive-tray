#![windows_subsystem = "windows"]

mod settings;
mod windows;

use settings::{Settings, read, remove, write};
use std::{env, fs, path::PathBuf, process::ExitCode};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    IDYES, MB_ICONERROR, MB_ICONINFORMATION, MB_OK, MB_YESNO,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const COMMANDS: &str = include_str!("../onedrive-tray.txt");
const INSTALLED: &str =
    "已安装 OneDrive Tray。按 Alt + Space，搜索 OneDrive，选择「显示或刷新托盘图标」。";

fn run(action: &str) -> Result<String> {
    let topbar = windows::topbar_dir()?;
    if matches!(
        action,
        "--create" | "--insert" | "--enable" | "--remove" | "--unset" | "--disable"
    ) {
        settings::edit_config(&topbar.join("topbar.cfg"), action)?;
        return Ok(String::new());
    }
    let appdata = PathBuf::from(env::var_os("APPDATA").ok_or("未找到 APPDATA。")?);
    let settings = Settings::new(&topbar, &appdata);
    let mods = appdata.join(r"WinRust\mods");
    let exe = mods.join(r"data\onedrive-tray.exe");
    let commands = mods.join("onedrive-tray.txt");
    let source = env::current_exe()?;
    let action = if action.is_empty() {
        if source == exe {
            "status"
        } else if windows::dialog("为当前用户安装或更新 OneDrive Tray 搜索命令？", MB_YESNO)
            == IDYES
        {
            "install"
        } else {
            return Ok(String::new());
        }
    } else {
        action
    };

    match action {
        "install" | "uninstall" => {
            if let Some(old) = read(&commands)?
                && !old.lines().eq(COMMANDS.lines())
                && !(action == "install"
                    && old.starts_with("# OneDrive Tray | WinRust v0.9.0")
                    && old.contains("onedrive-tray.ps1"))
            {
                return Err("现有 onedrive-tray.txt 与发行版不同，请先备份并移走该文件。".into());
            }
            if action == "install" {
                fs::create_dir_all(mods.join("data"))?;
                if source != exe {
                    write(&exe, &fs::read(source)?)?;
                }
                write(&commands, COMMANDS.as_bytes())?;
                return Ok(INSTALLED.into());
            }
            if source == exe {
                return Err("请从解压目录运行卸载命令。".into());
            }
            settings.restore(windows::elevate)?;
            remove(&commands)?;
            remove(&exe)?;
            Ok("已卸载并还原模组修改的设置。托盘图标会在下次登录时更新。".into())
        }
        "restore" => {
            settings.restore(windows::elevate)?;
            Ok("已还原模组修改的设置。托盘图标会在下次登录时更新。".into())
        }
        "status" => {
            let count = windows::clients()?.len();
            let running = if count == 0 {
                "当前登录会话未检测到 OneDrive 进程。".into()
            } else {
                format!("OneDrive 正在运行（{count} 个进程）。")
            };
            Ok(format!(
                "{running}{}同步进度和错误请点击对应的云朵查看。",
                settings.visibility()?
            ))
        }
        "show" => {
            settings.show(windows::elevate)?;
            let ids = windows::clients()?;
            if ids.is_empty() {
                return Ok("当前登录会话未检测到 OneDrive 进程。下次启动时将显示图标。".into());
            }
            let sent = windows::refresh(&ids)?;
            Ok(format!(
                "已向 {sent} 个 OneDrive 窗口发送刷新请求。若图标仍在托盘展开区，按住 Ctrl 左击云朵即可固定，也可等到下次登录。"
            ))
        }
        _ => Err(
            "用法　onedrive-tray.exe [install|show|status|restore|uninstall] [--console]".into(),
        ),
    }
}

fn main() -> ExitCode {
    let mut args = env::args().skip(1).collect::<Vec<_>>();
    let console = args.last().is_some_and(|a| a == "--console");
    if console {
        args.pop();
    }
    let action = match args.as_slice() {
        [] if console => "status",
        [] => "",
        [arg] => arg,
        _ => "invalid",
    };
    let (message, code, icon) = match run(action) {
        Ok(text) => (text, ExitCode::SUCCESS, MB_ICONINFORMATION),
        Err(e) => (e.to_string(), ExitCode::FAILURE, MB_ICONERROR),
    };
    if console {
        println!("{message}");
    } else if !message.is_empty() && !action.starts_with("--") {
        windows::dialog(&message, MB_OK | icon);
    }
    code
}
