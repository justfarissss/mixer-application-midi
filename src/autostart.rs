//! Auto-start via the per-user Run registry key (HKCU).
//!
//! MIDI Mixer RS registers itself as `MIDI Mixer RS` in
//! `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` with the argument
//! `--minimised`, so after a Windows boot it is already running in the system
//! tray. The original Electron app's entry (`MIDI Mixer`) is replaced: when
//! the primary entry is written, the legacy value is removed.

use winreg::enums::{HKEY_CURRENT_USER, KEY_ALL_ACCESS, KEY_READ};
use winreg::RegKey;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub const VALUE_NAME: &str = "MIDI Mixer RS";
pub const LEGACY_VALUE_NAME: &str = "MIDI Mixer";
pub const START_ARG: &str = "--minimised";

fn open_run_key(access: u32) -> Result<RegKey, String> {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(RUN_KEY, access)
        .map_err(|e| e.to_string())
}

/// Value currently registered for MIDI Mixer RS, if any.
pub fn current() -> Option<String> {
    let key = open_run_key(KEY_READ).ok()?;
    key.get_value::<String, _>(VALUE_NAME).ok()
}

/// The command line registered in the Run key.
pub fn run_command(exe: &std::path::Path) -> String {
    format!("\"{}\" {}", exe.display(), START_ARG)
}

/// Enable (and replace the legacy entry) or disable the auto-start entry.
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

/// Remove the original MIDI Mixer auto-start entry (replaced by MIDI Mixer RS).
/// Returns true when an entry was removed.
pub fn remove_legacy() -> bool {
    match open_run_key(KEY_ALL_ACCESS) {
        Ok(key) => remove_legacy_from(&key),
        Err(_) => false,
    }
}

fn remove_legacy_from(key: &RegKey) -> bool {
    match key.delete_value(LEGACY_VALUE_NAME) {
        Ok(()) => true,
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_command_starts_minimised() {
        let cmd = run_command(std::path::Path::new(r"C:\Apps\midi-mixer-rs.exe"));
        assert_eq!(cmd, r#""C:\Apps\midi-mixer-rs.exe" --minimised"#);
    }
}
