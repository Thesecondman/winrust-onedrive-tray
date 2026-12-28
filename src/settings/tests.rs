use super::*;
use std::{
    env,
    sync::atomic::{AtomicU32, Ordering},
};

fn fixture(test: impl FnOnce(&Settings) -> Result<()>) -> Result<()> {
    static ID: AtomicU32 = AtomicU32::new(0);
    let root = env::temp_dir().join(format!(
        "onedrive-tray-test-{}-{}",
        process::id(),
        ID.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&root)?;
    let settings = Settings::new(&root, &root);
    fs::write(&settings.pins, "other.exe")?;
    let outcome = test(&settings);
    fs::remove_dir_all(root)?;
    outcome
}

#[test]
fn repeated_show_and_restore_preserve_other_settings() -> Result<()> {
    fixture(|s| {
        let cfg = "\u{feff}size=14\r\nhide_onedrive=1\r\ncolor=blue";
        let list = "other.exe\r\nsecond.exe\r\n";
        fs::write(&s.config, cfg)?;
        fs::write(&s.pins, list)?;
        fs::write(&s.rules, "# ONEDRIVE.EXE\r\nother.exe # onedrive.exe")?;
        s.show(|op| edit_config(&s.config, op))?;
        s.show(|_| panic!("already enabled"))?;
        assert_eq!(fs::read_to_string(&s.config)?, cfg.replace("=1\r", "=0\r"));
        assert_eq!(fs::read_to_string(&s.pins)?, format!("{list}{PIN}"));
        s.restore(|op| edit_config(&s.config, op))?;
        assert_eq!(fs::read_to_string(&s.config)?, cfg);
        assert_eq!(fs::read_to_string(&s.pins)?, list);
        assert!(!s.state.exists());
        Ok(())
    })
}

#[test]
fn explicit_hide_or_conflicting_settings_stop_before_writing() -> Result<()> {
    fixture(|s| {
        fs::write(&s.rules, "  OneDrive.EXE # manual\n")?;
        assert!(s.show(|_| panic!()).is_err());
        assert!(!s.config.exists());
        fs::remove_file(&s.rules)?;
        fs::write(&s.config, "hide_onedrive=0\nhide_onedrive=1\n")?;
        assert!(s.show(|_| panic!()).is_err());
        assert!(!s.state.exists());
        assert_eq!(fs::read_to_string(&s.pins)?, "other.exe");
        Ok(())
    })
}

#[test]
fn legacy_state_restores_only_what_it_added() -> Result<()> {
    fixture(|s| {
        fs::write(&s.config, "hide_onedrive=0\nsize=17\n")?;
        fs::write(&s.pins, "other.exe\nonedrive.exe\nlater.exe")?;
        fs::create_dir_all(s.state.parent().unwrap())?;
        fs::write(
            &s.state,
            r#"{"undo":"Remove","addedPin":true,"createdList":true,"initialList":"other.exe\nonedrive.exe"}"#,
        )?;
        s.restore(|op| edit_config(&s.config, op))?;
        assert_eq!(fs::read_to_string(&s.pins)?, "other.exe\nlater.exe");
        assert_eq!(fs::read_to_string(&s.config)?, "size=17\n");
        Ok(())
    })
}

#[test]
fn cancelled_changes_do_not_take_ownership_of_existing_pins() -> Result<()> {
    fixture(|s| {
        fs::write(&s.pins, PIN)?;
        assert!(s.show(|_| Err("cancelled".into())).is_err());
        assert_eq!(s.state()?.undo, Undo::None);
        s.show(|op| edit_config(&s.config, op))?;
        assert!(s.restore(|_| Err("cancelled".into())).is_err());
        assert!(s.state.exists());
        s.restore(|op| edit_config(&s.config, op))?;
        assert!(!s.config.exists());
        assert_eq!(fs::read_to_string(&s.pins)?, PIN);
        Ok(())
    })
}

#[test]
fn missing_key_is_reversible_without_losing_later_edits() -> Result<()> {
    fixture(|s| {
        fs::write(&s.config, "size=18\n")?;
        s.show(|op| edit_config(&s.config, op))?;
        fs::OpenOptions::new()
            .append(true)
            .open(&s.config)?
            .write_all(b"color=1\n")?;
        s.restore(|op| edit_config(&s.config, op))?;
        assert_eq!(fs::read_to_string(&s.config)?, "size=18\ncolor=1\n");
        assert_eq!(fs::read_to_string(&s.pins)?, "other.exe");
        Ok(())
    })
}
