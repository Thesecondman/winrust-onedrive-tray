use crate::{Result, lang::tr, windows};
use serde::{Deserialize, Serialize};
#[cfg(test)]
mod tests;
use std::{
    fs,
    io::{self, Write},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process,
};
use windows_sys::Win32::Storage::FileSystem::{
    DELETE, FILE_FLAG_DELETE_ON_CLOSE, FILE_GENERIC_WRITE,
};

const PIN: &str = "onedrive.exe";
const SHOWN: &str = "hide_onedrive=0";
const HIDDEN: &str = "hide_onedrive=1";
const NEW_CONFIG: &str = "hide_onedrive=0\n";

pub fn read(path: &Path) -> Result<Option<String>> {
    Ok(raw(path)?.map(|mut s| {
        if s.starts_with('\u{feff}') {
            s.remove(0);
        }
        s
    }))
}

fn raw(path: &Path) -> Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(s) => Ok(Some(s)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

pub fn remove(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        other => Ok(other?),
    }
}

// Replace only after the new file has been fully written in the same directory.
pub fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    staged(path, bytes, |tmp| Ok(fs::rename(tmp, path)?))
}

fn staged(path: &Path, bytes: &[u8], commit: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    let tmp = path.with_extension(format!("{}.tmp", process::id()));
    let mut file = fs::File::create_new(&tmp)?;
    let result: io::Result<()> = file.write_all(bytes).and_then(|_| file.sync_all());
    drop(file);
    if let Err(e) = result.map_err(Into::into).and_then(|_| commit(&tmp)) {
        let _ = fs::remove_file(tmp);
        return Err(e);
    }
    Ok(())
}

// Check for changes made outside this mod, including while a UAC prompt was open.
fn replace(path: &Path, old: Option<&str>, new: Option<&str>) -> Result<()> {
    let unchanged = || -> Result<()> {
        if raw(path)?.as_deref() != old {
            return Err(tr(
                "设置已被其他程序更改，请重试。",
                "Settings changed in another program. Please retry.",
            )
            .into());
        }
        Ok(())
    };
    if let Some(contents) = new {
        staged(path, contents.as_bytes(), |tmp| {
            if old.is_none() {
                return windows::move_new(tmp, path);
            }
            unchanged()?;
            fs::rename(tmp, path)?;
            Ok(())
        })
    } else {
        unchanged()?;
        remove(path)
    }
}

#[derive(Default, Deserialize, Serialize, Clone, Copy, PartialEq, Debug)]
enum Undo {
    #[default]
    #[serde(rename = "")]
    None,
    Disable,
    Remove,
    Unset,
}

// Keep the original PowerShell version's JSON field names and undo values.
#[derive(Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct State {
    undo: Undo,
    added_pin: bool,
    created_list: bool,
    initial_list: String,
    #[serde(default)]
    had_newline: bool,
}

fn hidden(rules: &str) -> bool {
    rules.lines().any(|s| {
        s.split('#')
            .next()
            .unwrap_or_default()
            .trim()
            .eq_ignore_ascii_case(PIN)
    })
}

fn option(text: &str) -> Result<Option<bool>> {
    let mut lines = text
        .lines()
        .filter(|s| s.trim_start().starts_with("hide_onedrive"));
    match (lines.next(), lines.next()) {
        (None, _) if !text.contains(SHOWN) => Ok(None),
        (Some(SHOWN), None) => Ok(Some(true)),
        (Some(HIDDEN), None) if !text.contains(SHOWN) => Ok(Some(false)),
        _ => Err(tr(
            "topbar.cfg 中的 hide_onedrive 设置重复或格式异常，未改动。",
            "Duplicate or invalid hide_onedrive entry in topbar.cfg. No change made.",
        )
        .into()),
    }
}

fn edit_line(text: &str, from: &str, to: &str) -> String {
    text.split_inclusive('\n')
        .map(|line| {
            if line.trim_end_matches(['\r', '\n']) != from {
                return line.to_owned();
            }
            if to.is_empty() {
                return String::new();
            }
            line.replacen(from, to, 1)
        })
        .collect()
}

// This is the only operation invoked via runas. Re-check the expected state after UAC.
pub fn edit_config(path: &Path, arg: &str) -> Result<()> {
    if arg == "--create" {
        return replace(path, None, Some(NEW_CONFIG));
    }
    let raw = fs::read_to_string(path)?;
    let text = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
    let new = match (arg, option(text)?) {
        ("--enable", Some(false)) => edit_line(text, HIDDEN, SHOWN),
        ("--insert", None) => format!("{NEW_CONFIG}{text}"),
        ("--disable", Some(true)) => edit_line(text, SHOWN, HIDDEN),
        ("--remove", Some(true)) if raw == NEW_CONFIG => return replace(path, Some(&raw), None),
        ("--remove" | "--unset", Some(true)) => edit_line(text, SHOWN, ""),
        _ => {
            return Err(tr(
                "顶栏配置已改变，请重试。",
                "Topbar settings have changed. Please retry.",
            )
            .into());
        }
    };
    let prefix = &raw[..raw.len() - text.len()];
    replace(path, Some(&raw), Some(&format!("{prefix}{new}")))
}

pub struct Settings {
    config: PathBuf,
    pins: PathBuf,
    rules: PathBuf,
    state: PathBuf,
}

impl Settings {
    pub fn new(topbar: &Path, appdata: &Path) -> Self {
        Self {
            config: topbar.join("topbar.cfg"),
            pins: appdata.join("topbar-tray.txt"),
            rules: appdata.join("topbar-hide-tray-icons.txt"),
            state: appdata.join(r"WinRust\mods\data\onedrive-tray.json"),
        }
    }

    pub fn lock(&self) -> Result<fs::File> {
        // Windows closes and removes the file on process exit, including a crash.
        let path = self.pins.with_file_name("winrust-onedrive-tray.lock");
        match fs::File::options()
            .write(true)
            .create_new(true)
            .share_mode(0)
            .access_mode(FILE_GENERIC_WRITE | DELETE)
            .custom_flags(FILE_FLAG_DELETE_ON_CLOSE)
            .open(path)
        {
            Ok(file) => Ok(file),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists || e.raw_os_error() == Some(32) => {
                Err(tr(
                    "另一项 OneDrive Tray 操作正在进行，请稍后重试。",
                    "Another OneDrive Tray operation is in progress. Try again shortly.",
                )
                .into())
            }
            Err(e) => Err(e.into()),
        }
    }

    fn state(&self) -> Result<State> {
        match read(&self.state)? {
            Some(s) => Ok(serde_json::from_str(&s)?),
            None => Ok(State::default()),
        }
    }

    fn save(&self, state: &State) -> Result<()> {
        if state.undo == Undo::None && !state.added_pin {
            return remove(&self.state);
        }
        fs::create_dir_all(self.state.parent().unwrap())?;
        write(&self.state, &serde_json::to_vec(state)?)
    }

    fn blocked(&self) -> Result<bool> {
        Ok(hidden(&read(&self.rules)?.unwrap_or_default()))
    }

    fn pin_list(&self) -> Result<(String, bool)> {
        match read(&self.pins)? {
            Some(list) => Ok((list, true)),
            None => Ok((windows::default_pins()?, false)),
        }
    }

    pub fn visibility(&self) -> Result<&'static str> {
        if self.blocked()? || option(&read(&self.config)?.unwrap_or_default())? != Some(true) {
            Ok(tr(
                "WinRust 配置为隐藏图标。",
                "WinRust is configured to hide OneDrive.",
            ))
        } else if self.pin_list()?.0.lines().any(|s| s == PIN) {
            Ok(tr(
                "已设置固定图标。",
                "Pinning is enabled in the tray settings.",
            ))
        } else {
            Ok(tr(
                "可在托盘展开区查找图标。",
                "Check the tray overflow for the icons.",
            ))
        }
    }

    pub fn show(&self, change: impl Fn(&str) -> Result<()>) -> Result<()> {
        if self.blocked()? {
            return Err(tr(
                "topbar-hide-tray-icons.txt 中有手动隐藏 OneDrive 的规则，请先移除该规则。",
                "Remove the explicit OneDrive hide rule from topbar-hide-tray-icons.txt first.",
            )
            .into());
        }
        let mut state = self.state()?;
        let config = read(&self.config)?;
        let op = match config.as_deref().map(option).transpose()? {
            None => Some(("--create", Undo::Remove)),
            Some(None) => Some(("--insert", Undo::Unset)),
            Some(Some(false)) => Some(("--enable", Undo::Disable)),
            Some(Some(true)) => None,
        };
        if let Some((arg, undo)) = op {
            let previous = state.undo;
            state.undo = undo;
            self.save(&state)?;
            if let Err(e) = change(arg) {
                state.undo = previous;
                self.save(&state)?;
                return Err(e);
            }
        }
        let original = raw(&self.pins)?;
        let mut pins = match &original {
            Some(old) => old.clone(),
            None => windows::default_pins()?,
        };
        if !pins
            .trim_start_matches('\u{feff}')
            .lines()
            .any(|s| s == PIN)
        {
            state.had_newline = pins.ends_with('\n');
            if !pins.trim_start_matches('\u{feff}').is_empty() && !state.had_newline {
                pins.push_str(if pins.contains("\r\n") { "\r\n" } else { "\n" });
            }
            pins.push_str(PIN);
            state.added_pin = true;
            state.created_list = original.is_none();
            state.initial_list.clear();
            if state.created_list {
                state.initial_list.clone_from(&pins);
            }
            // Commit the pin first. If the undo record cannot be saved, roll back
            // only our own write, leaving any subsequent manual edits intact.
            replace(&self.pins, original.as_deref(), Some(&pins))?;
            if let Err(error) = self.save(&state) {
                replace(&self.pins, Some(&pins), original.as_deref())?;
                return Err(error);
            }
        }
        Ok(())
    }

    pub fn restore(&self, change: impl Fn(&str) -> Result<()>) -> Result<()> {
        let mut state = self.state()?;
        if state.undo != Undo::None {
            let undo = state.undo;
            let config_enabled = match read(&self.config)? {
                Some(config) => option(&config)? == Some(true),
                None => false,
            };
            // Clear the undo record before changing the file. If the elevated
            // edit fails, restore the record so the same cleanup can be retried.
            state.undo = Undo::None;
            self.save(&state)?;
            if config_enabled
                && let Err(error) = change(match undo {
                    Undo::Disable => "--disable",
                    Undo::Remove => "--remove",
                    Undo::Unset => "--unset",
                    Undo::None => unreachable!(),
                })
            {
                state.undo = undo;
                self.save(&state)?;
                return Err(error);
            }
        }
        if state.added_pin
            && let Some(raw_pins) = raw(&self.pins)?
            && let pins = raw_pins.trim_start_matches('\u{feff}')
            && pins.lines().any(|s| s == PIN)
        {
            if state.created_list && raw_pins == state.initial_list {
                replace(&self.pins, Some(&raw_pins), None)?;
            } else {
                let mut remaining = raw_pins[..raw_pins.len() - pins.len()].to_owned();
                remaining.push_str(&edit_line(pins, PIN, ""));
                if !state.had_newline && pins.ends_with(PIN) && remaining.ends_with('\n') {
                    remaining.pop();
                    if remaining.ends_with('\r') {
                        remaining.pop();
                    }
                }
                replace(&self.pins, Some(&raw_pins), Some(&remaining))?;
            }
        }
        remove(&self.state)
    }
}
