//! Auto-start via the per-user Run registry key (HKCU).
//!
//! Mixer Application MIDI registers itself as `Mixer Application MIDI` in
//! `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` with the argument
//! `--minimised`, so after a Windows boot it is already running in the system
//! tray. Entries from earlier names (the original `MIDI Mixer` and the
//! previous `MIDI Mixer RS`) are removed automatically.

use winreg::enums::{HKEY_CURRENT_USER, KEY_ALL_ACCESS, KEY_READ};
use winreg::RegKey;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub const VALUE_NAME: &str = "Mixer Application MIDI";
/// Old Run value names that are replaced by `VALUE_NAME`.
pub const LEGACY_VALUE_NAMES: &[&str] = &["MIDI Mixer", "MIDI Mixer RS"];
pub const START_ARG: &str = "--minimised";

fn open_run_key(access: u32) -> Result<RegKey, String> {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(RUN_KEY, access)
        .map_err(|e| e.to_string())
}

/// Value currently registered for Mixer Application MIDI, if any.
pub fn current() -> Option<String> {
    let key = open_run_key(KEY_READ).ok()?;
    key.get_value::<String, _>(VALUE_NAME).ok()
}

/// The command line registered in the Run key.
pub fn run_command(exe: &std::path::Path) -> String {
    format!("\"{}\" {}", exe.display(), START_ARG)
}

/// Enable (and remove the legacy entries) or disable the auto-start entry.
pub fn set_enabled(enabled: bool, exe: &std::path::Path) -> Result<(), String> {
    let key = open_run_key(KEY_ALL_ACCESS)?;
    if enabled {
        key.set_value(VALUE_NAME, &run_command(exe))
            .map_err(|e| e.to_string())?;
        remove_legacy_from(&key);
        Ok(())
    } else {
        match key.delete_value(VALUE_NAME) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}

/// Remove old auto-start entries (`MIDI Mixer`, `MIDI Mixer RS`).
/// Returns the names that were removed.
pub fn remove_legacy() -> Vec<String> {
    match open_run_key(KEY_ALL_ACCESS) {
        Ok(key) => remove_legacy_from(&key),
        Err(_) => Vec::new(),
    }
}

fn remove_legacy_from(key: &RegKey) -> Vec<String> {
    let mut removed = Vec::new();
    for name in LEGACY_VALUE_NAMES {
        if key.delete_value(*name).is_ok() {
            removed.push((*name).to_string());
        }
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_command_starts_minimised() {
        let cmd = run_command(std::path::Path::new(r"C:\Apps\mam.exe"));
        assert_eq!(cmd, r#""C:\Apps\mam.exe" --minimised"#);
    }
}
