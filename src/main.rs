#![windows_subsystem = "windows"]

mod lang;
mod settings;
mod windows;

use lang::tr;
use settings::{Settings, read, remove, write};
use std::{env, fs, path::PathBuf, process::ExitCode};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    IDYES, MB_ICONERROR, MB_ICONINFORMATION, MB_OK, MB_YESNO,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const ZH: &str = include_str!("../onedrive-tray.txt");
const EN: &str = include_str!("../onedrive-tray.en.txt");

fn require_topbar(topbar: &std::path::Path, action: &str) -> Result<()> {
    if !matches!(
        action,
        "uninstall" | "restore" | "--disable" | "--remove" | "--unset"
    ) && !topbar.join("topbar.exe").is_file()
    {
        return Err(tr("请先安装 WinRust topbar。", "Install WinRust topbar first.").into());
    }
    Ok(())
}

fn run(action: &str) -> Result<String> {
    let topbar = windows::topbar_dir()?;
    require_topbar(&topbar, action)?;
    if matches!(
        action,
        "--create" | "--insert" | "--enable" | "--remove" | "--unset" | "--disable"
    ) {
        settings::edit_config(&topbar.join("topbar.cfg"), action)?;
        return Ok(String::new());
    }
    let appdata = PathBuf::from(
        env::var_os("APPDATA").ok_or(tr("未找到 APPDATA。", "APPDATA is unavailable."))?,
    );
    let settings = Settings::new(&topbar, &appdata);
    let mods = appdata.join(r"WinRust\mods");
    let exe = mods.join(r"data\onedrive-tray.exe");
    let commands = mods.join("onedrive-tray.txt");
    let source = env::current_exe()?;
    let action = if action.is_empty() {
        if source == exe {
            "status"
        } else if windows::dialog(
            tr(
                "为当前用户安装或更新 OneDrive Tray 搜索命令？",
                "Install or update OneDrive Tray search commands for this user?",
            ),
            MB_YESNO,
        ) == IDYES
        {
            "install"
        } else {
            return Ok(String::new());
        }
    } else {
        action
    };

    // Hold the lock across prompts and both the configuration and file changes.
    let _guard = if matches!(action, "install" | "uninstall" | "show" | "restore") {
        Some(settings.lock()?)
    } else {
        None
    };
    match action {
        "install" | "uninstall" => {
            if let Some(old) = read(&commands)?
                && ![ZH, EN].iter().any(|known| old.lines().eq(known.lines()))
                && !(action == "install"
                    && old.starts_with("# OneDrive Tray | WinRust v0.9.0")
                    && old.contains("onedrive-tray.ps1"))
            {
                return Err(tr(
                    "现有 onedrive-tray.txt 与发行版不同，请先备份并移走该文件。",
                    "Back up and move the customized onedrive-tray.txt before continuing.",
                )
                .into());
            }
            if action == "install" {
                fs::create_dir_all(mods.join("data"))?;
                if source != exe {
                    write(&exe, &fs::read(source)?)?;
                }
                write(&commands, tr(ZH, EN).as_bytes())?;
                return Ok(tr("已安装 OneDrive Tray。按 Alt + Space，搜索 OneDrive，选择「显示或刷新托盘图标」。", "OneDrive Tray installed. Press Alt + Space and search for OneDrive. Choose Show or refresh tray icons.").into());
            }
            if source == exe {
                return Err(tr(
                    "请从解压目录运行卸载命令。",
                    "Run uninstall from the extracted release folder.",
                )
                .into());
            }
            settings.restore(windows::elevate)?;
            remove(&commands)?;
            remove(&exe)?;
            Ok(tr(
                "已卸载并还原模组修改的设置。托盘图标会在下次登录时更新。",
                "Uninstalled and restored settings. Tray changes may take effect at next sign-in.",
            )
            .into())
        }
        "restore" => {
            settings.restore(windows::elevate)?;
            Ok(tr(
                "已还原模组修改的设置。托盘图标会在下次登录时更新。",
                "Settings restored. Tray changes may take effect at next sign-in.",
            )
            .into())
        }
        "status" => {
            let ids = windows::clients()?;
            Ok(format!(
                "{} {}\n{} {}\n{}\n{}",
                tr(
                    "本会话 OneDrive 进程数",
                    "OneDrive processes in this session"
                ),
                ids.len(),
                tr("已确认的托盘图标数", "Confirmed tray icons"),
                windows::icon_count(&ids),
                settings.visibility()?,
                tr(
                    "同步进度和错误请点击对应的云朵查看。",
                    "Click a cloud icon for sync progress and errors."
                )
            ))
        }
        "show" => {
            settings.show(windows::elevate)?;
            let ids = windows::clients()?;
            if ids.is_empty() {
                return Ok(tr(
                    "OneDrive 未运行，已保存显示设置。请启动 OneDrive。",
                    "Display preferences saved. Start OneDrive to see its icons.",
                )
                .into());
            }
            let (sent, confirmed) = windows::refresh(&ids)?;
            let hint = if confirmed < sent {
                tr(
                    "部分图标尚未确认，请稍后检查运行状态。",
                    "Some icons are unconfirmed. Check status again shortly.",
                )
            } else {
                tr(
                    "若图标仍在展开区，按住 Ctrl 左击云朵可固定，也可等到下次登录。",
                    "If an icon is in the overflow, Ctrl-click it to pin it or wait until next sign-in.",
                )
            };
            Ok(format!(
                "{} {sent}\n{} {confirmed}\n{hint}",
                tr("已请求刷新的账户窗口数", "Account windows notified"),
                tr("已确认的托盘图标数", "Confirmed tray icons")
            ))
        }
        _ => Err(format!(
            "{}  onedrive-tray.exe [install|show|status|restore|uninstall] [--console]",
            tr("用法", "Usage")
        )
        .into()),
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    #[test]
    fn missing_topbar_blocks_normal_actions_but_allows_cleanup() {
        static ID: AtomicU32 = AtomicU32::new(0);
        let root = env::temp_dir().join(format!(
            "onedrive-tray-topbar-test-{}-{}",
            std::process::id(),
            ID.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        for action in ["install", "show", "status", "--enable"] {
            assert!(require_topbar(&root, action).is_err(), "{action}");
        }
        for action in ["uninstall", "restore", "--disable", "--remove", "--unset"] {
            assert!(require_topbar(&root, action).is_ok(), "{action}");
        }
        fs::write(root.join("topbar.exe"), b"").unwrap();
        for action in ["install", "show", "status", "--enable"] {
            assert!(require_topbar(&root, action).is_ok(), "{action}");
        }
        fs::remove_dir_all(root).unwrap();
    }
}
