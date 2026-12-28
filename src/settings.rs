use crate::{Result, windows};
use serde::{Deserialize, Serialize};
#[cfg(test)]
mod tests;
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process,
};

const PIN: &str = "onedrive.exe";
const SHOWN: &str = "hide_onedrive=0";
const HIDDEN: &str = "hide_onedrive=1";
const NEW_CONFIG: &str = "hide_onedrive=0\n";

pub fn read(path: &Path) -> Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(s) => Ok(Some(s.strip_prefix('\u{feff}').unwrap_or(&s).to_owned())),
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
    let tmp = path.with_extension(format!("{}.tmp", process::id()));
    let mut file = fs::File::create_new(&tmp)?;
    let result = file.write_all(bytes).and_then(|_| file.sync_all());
    drop(file);
    if let Err(e) = result.and_then(|_| fs::rename(&tmp, path)) {
        let _ = fs::remove_file(tmp);
        return Err(e.into());
    }
    Ok(())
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
        _ => Err("topbar.cfg 中的 hide_onedrive 设置重复或格式异常，未改动。".into()),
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
        fs::File::create_new(path)?.write_all(NEW_CONFIG.as_bytes())?;
        return Ok(());
    }
    let raw = fs::read_to_string(path)?;
    let text = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
    let new = match (arg, option(text)?) {
        ("--enable", Some(false)) => edit_line(text, HIDDEN, SHOWN),
        ("--insert", None) => format!("{NEW_CONFIG}{text}"),
        ("--disable", Some(true)) => edit_line(text, SHOWN, HIDDEN),
        ("--remove", Some(true)) if raw == NEW_CONFIG => return remove(path),
        ("--remove" | "--unset", Some(true)) => edit_line(text, SHOWN, ""),
        _ => return Err("顶栏配置已改变，请重试。".into()),
    };
    let prefix = &raw[..raw.len() - text.len()];
    write(path, format!("{prefix}{new}").as_bytes())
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

    fn state(&self) -> Result<State> {
        match read(&self.state)? {
            Some(s) => Ok(serde_json::from_str(&s)?),
            None => Ok(State::default()),
        }
    }

    fn save(&self, state: &State) -> Result<()> {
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
        if self.blocked()? || !read(&self.config)?.is_some_and(|s| s.contains(SHOWN)) {
            Ok("WinRust 配置为隐藏图标。")
        } else if self.pin_list()?.0.lines().any(|s| s == PIN) {
            Ok("已设置固定图标。")
        } else {
            Ok("可在托盘展开区查找图标。")
        }
    }

    pub fn show(&self, change: impl Fn(&str) -> Result<()>) -> Result<()> {
        if self.blocked()? {
            return Err(
                "topbar-hide-tray-icons.txt 中有手动隐藏 OneDrive 的规则，请先移除该规则。".into(),
            );
        }
        let mut state = self.state()?;
        let config = read(&self.config)?;
        let (mut pins, exists) = self.pin_list()?;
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
        if !pins.lines().any(|s| s == PIN) {
            state.had_newline = pins.ends_with('\n');
            if !pins.is_empty() && !state.had_newline {
                pins.push('\n');
            }
            pins.push_str(PIN);
            state.added_pin = true;
            // A custom list edited later must never be deleted during restoration.
            if !exists {
                state.created_list = true;
                state.initial_list.clone_from(&pins);
            }
            self.save(&state)?;
            write(&self.pins, pins.as_bytes())?;
        }
        Ok(())
    }

    pub fn restore(&self, change: impl Fn(&str) -> Result<()>) -> Result<()> {
        let state = self.state()?;
        if state.undo != Undo::None
            && let Some(config) = read(&self.config)?
            && option(&config)? == Some(true)
        {
            change(match state.undo {
                Undo::Disable => "--disable",
                Undo::Remove => "--remove",
                Undo::Unset => "--unset",
                Undo::None => unreachable!(),
            })?;
        }
        if state.added_pin
            && let Some(pins) = read(&self.pins)?
            && pins.lines().any(|s| s == PIN)
        {
            if state.created_list && pins == state.initial_list {
                remove(&self.pins)?;
            } else {
                let mut remaining = edit_line(&pins, PIN, "");
                if !state.had_newline && pins.ends_with(PIN) && remaining.ends_with('\n') {
                    remaining.pop();
                    if remaining.ends_with('\r') {
                        remaining.pop();
                    }
                }
                write(&self.pins, remaining.as_bytes())?;
            }
        }
        remove(&self.state)
    }
}
