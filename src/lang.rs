use std::{env, fs, path::PathBuf, sync::OnceLock};
use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;

fn chinese(winrust: &str, windows_language: u16) -> bool {
    let code = winrust.trim().trim_start_matches('\u{feff}').trim();
    if code.is_empty() {
        // PRIMARYLANGID is common to all Chinese Windows UI variants.
        windows_language & 0x3ff == 0x04
    } else {
        code.split(['-', '_'])
            .next()
            .is_some_and(|s| s.eq_ignore_ascii_case("zh"))
    }
}

pub fn tr(zh: &'static str, en: &'static str) -> &'static str {
    static ZH: OnceLock<bool> = OnceLock::new();
    if *ZH.get_or_init(|| {
        let language = env::var_os("ProgramData")
            .and_then(|p| fs::read_to_string(PathBuf::from(p).join(r"WinRust\lang.txt")).ok())
            .unwrap_or_default();
        chinese(&language, unsafe { GetUserDefaultUILanguage() })
    }) {
        zh
    } else {
        en
    }
}

#[test]
fn follows_winrust_then_windows() {
    assert!(chinese("\u{feff}zh-TW\r\n", 0x409));
    assert!(!chinese("en", 0x804));
    assert!(chinese("", 0x804));
    assert!(!chinese("", 0x409));
    assert!(!chinese("de", 0x804));
}

#[test]
fn accepts_language_variants_and_surrounding_whitespace() {
    assert!(chinese("  \u{feff} zh-Hans-CN \r\n", 0x409));
    assert!(chinese("ZH_hk", 0x409));
    assert!(chinese("", 0x0004));
    assert!(chinese("", 0x7c04));
    assert!(!chinese(" en-US ", 0x804));
    assert!(!chinese("zhx", 0x804));
}
