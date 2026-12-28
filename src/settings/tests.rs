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

#[test]
fn overlapping_operations_are_blocked_until_the_lock_is_released() -> Result<()> {
    fixture(|s| {
        let lock_path = s.pins.with_file_name("winrust-onedrive-tray.lock");
        let first = s.lock()?;
        assert!(s.lock().is_err());
        drop(first);
        assert!(!lock_path.exists());
        let third = s.lock()?;
        drop(third);
        Ok(())
    })
}

#[test]
fn failed_config_change_restores_previous_undo_record() -> Result<()> {
    fixture(|s| {
        let config = "hide_onedrive=1\nsize=14\n";
        let pins = format!("other.exe\n{PIN}\n");
        fs::write(&s.config, config)?;
        fs::write(&s.pins, pins.as_bytes())?;
        s.save(&State {
            undo: Undo::Unset,
            added_pin: true,
            created_list: false,
            initial_list: String::new(),
            had_newline: true,
        })?;
        assert!(s.show(|_| Err("access denied".into())).is_err());
        assert_eq!(fs::read_to_string(&s.config)?, config);
        assert_eq!(fs::read_to_string(&s.pins)?, pins);
        let state = s.state()?;
        assert_eq!(state.undo, Undo::Unset);
        assert!(state.added_pin);
        Ok(())
    })
}

#[test]
fn failed_undo_save_rolls_back_a_new_pin() -> Result<()> {
    fixture(|s| {
        fs::write(&s.config, "hide_onedrive=0\n")?;
        fs::write(&s.pins, "other.exe")?;
        fs::create_dir_all(s.state.parent().unwrap())?;
        let blocker = s.state.with_extension(format!("{}.tmp", process::id()));
        fs::write(&blocker, "keep")?;
        assert!(s.show(|op| edit_config(&s.config, op)).is_err());
        assert_eq!(fs::read_to_string(&s.pins)?, "other.exe");
        assert_eq!(fs::read_to_string(&s.config)?, "hide_onedrive=0\n");
        assert!(!s.state.exists());
        fs::remove_file(blocker)?;
        Ok(())
    })
}

#[test]
fn failed_restore_keeps_the_undo_record_for_a_retry() -> Result<()> {
    fixture(|s| {
        fs::write(&s.config, "size=14\n")?;
        fs::write(&s.pins, "other.exe\n")?;
        s.show(|op| edit_config(&s.config, op))?;
        assert!(s.restore(|_| Err("access denied".into())).is_err());
        assert_eq!(fs::read_to_string(&s.config)?, "hide_onedrive=0\nsize=14\n");
        assert_eq!(fs::read_to_string(&s.pins)?, format!("other.exe\n{PIN}"));
        assert_eq!(s.state()?.undo, Undo::Unset);
        assert!(s.state()?.added_pin);
        s.restore(|op| edit_config(&s.config, op))?;
        assert_eq!(fs::read_to_string(&s.config)?, "size=14\n");
        assert_eq!(fs::read_to_string(&s.pins)?, "other.exe\n");
        assert!(!s.state.exists());
        Ok(())
    })
}

#[test]
fn cleanup_without_topbar_config_does_not_call_elevated_edit() -> Result<()> {
    fixture(|s| {
        fs::write(&s.pins, format!("other.exe\n{PIN}"))?;
        s.save(&State {
            undo: Undo::Remove,
            added_pin: true,
            created_list: false,
            initial_list: String::new(),
            had_newline: false,
        })?;
        s.restore(|_| panic!("must not edit missing topbar.cfg"))?;
        assert_eq!(fs::read_to_string(&s.pins)?, "other.exe");
        assert!(!s.state.exists());
        Ok(())
    })
}
