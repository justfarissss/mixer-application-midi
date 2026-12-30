//! Configuration model that is fully compatible with MIDI Mixer 2.7.3's
//! `%APPDATA%\midi-mixer-app\user-settings.json` and `profiles\<id>\spec.json`.
//!
//! Unknown keys are preserved through `#[serde(flatten)]` maps so that files
//! written by the original Electron app are never damaged and so that MIDI
//! Mixer RS can be installed as a drop-in replacement without losing the
//! existing profile.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub const APP_NAME: &str = "Mixer Application MIDI";
pub const APP_SHORT: &str = "MAM";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
/// Version of the original app whose data format and behaviour are mirrored.
pub const UPSTREAM_VERSION: &str = "2.7.3";
/// Folder used by MIDI Mixer 2.7.3 and shared by Mixer Application MIDI.
pub const DATA_FOLDER: &str = "midi-mixer-app";

pub type Extra = Map<String, Value>;

fn default_true() -> bool {
    true
}
fn default_curve() -> f64 {
    3.0
}
fn default_osd_position() -> String {
    "topLeft".to_string()
}
fn default_theme() -> String {
    "dark".to_string()
}
fn default_language() -> String {
    "en".to_string()
}

/// `%APPDATA%\midi-mixer-app` – the exact folder used by the original app.
/// `MM_RS_CONFIG_DIR` can override it (used for tests / portable setups).
pub fn config_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("MM_RS_CONFIG_DIR") {
        if !dir.is_empty() {
            return PathBuf::from(dir);
        }
    }
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join(DATA_FOLDER)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OsdSettings {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub extended: bool,
    #[serde(default = "default_osd_position")]
    pub position: String,
    #[serde(default)]
    pub screen: Option<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

impl Default for OsdSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            extended: false,
            position: default_osd_position(),
            screen: None,
            extra: Extra::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    #[serde(default = "default_true")]
    pub start_on_boot: bool,
    #[serde(default)]
    pub start_minimised: bool,
    #[serde(default)]
    pub update_heartbeat: bool,
    #[serde(default = "default_true")]
    pub logarithmic: bool,
    #[serde(default = "default_curve")]
    pub logarithmic_curve: f64,
    #[serde(default)]
    pub osd: OsdSettings,
    #[serde(default)]
    pub release_channel: Option<String>,
    #[serde(default)]
    pub analytics: Option<bool>,
    #[serde(default)]
    pub auto_update: Option<bool>,
    /// Mixer Application MIDI extension: automatically follow applications whose
    /// executable path changes between versions (Discord, Roblox, WebView2…).
    #[serde(default = "default_true")]
    pub path_follow: bool,
    /// Mixer Application MIDI extension: automatically load a profile as soon as the
    /// MIDI controller it is bound to is connected (controller presets).
    #[serde(default = "default_true")]
    pub auto_load_controllers: bool,
    /// UI theme: "dark" (default) or "light" (original MIDI Mixer look).
    #[serde(default = "default_theme")]
    pub theme: String,
    /// UI language code: "en" (default) or "id".
    #[serde(default = "default_language")]
    pub language: String,
    #[serde(flatten)]
    pub extra: Extra,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            start_on_boot: true,
            start_minimised: true,
            update_heartbeat: false,
            logarithmic: true,
            logarithmic_curve: 3.0,
            osd: OsdSettings::default(),
            release_channel: None,
            analytics: None,
            auto_update: None,
            path_follow: true,
            auto_load_controllers: true,
            theme: default_theme(),
            language: default_language(),
            extra: Extra::new(),
        }
    }
}

impl AppSettings {
    /// Effective exponent applied to the linear fader position (0..1).
    /// 1.0 when the logarithmic curve is disabled.
    pub fn curve(&self) -> f64 {
        if self.logarithmic {
            self.logarithmic_curve.clamp(1.0, 10.0)
        } else {
            1.0
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ButtonConfig {
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default)]
    pub data: Value,
    #[serde(flatten)]
    pub extra: Extra,
}

impl ButtonConfig {
    pub fn data_field(&self, key: &str) -> Option<&Value> {
        self.data.get(key)
    }
    pub fn data_str(&self, key: &str) -> Option<&str> {
        self.data_field(key).and_then(|v| v.as_str())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct DeviceConfig {
    #[serde(default)]
    pub groups: BTreeMap<String, Vec<GroupAssignment>>,
    #[serde(default)]
    pub buttons: BTreeMap<String, ButtonConfig>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GroupAssignment {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paths: Option<Vec<String>>,
    #[serde(flatten)]
    pub extra: Extra,
}

impl GroupAssignment {
    pub fn focus() -> Self {
        Self {
            kind: "focus".into(),
            id: None,
            paths: None,
            extra: Extra::new(),
        }
    }
    pub fn device(id: impl Into<String>) -> Self {
        Self {
            kind: "device".into(),
            id: Some(id.into()),
            paths: None,
            extra: Extra::new(),
        }
    }
    pub fn session(paths: Vec<String>) -> Self {
        Self {
            kind: "session".into(),
            id: None,
            paths: Some(paths),
            extra: Extra::new(),
        }
    }
    /// All executable paths this assignment refers to.
    pub fn session_paths(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(p) = &self.paths {
            out.extend(p.iter().cloned());
        }
        if out.is_empty() {
            if let Some(id) = &self.id {
                if id.starts_with("\\\\") || id.contains(":\\") {
                    out.push(id.clone());
                }
            }
        }
        out
    }
    /// Stable key used for de-duplication in the UI.
    pub fn key(&self) -> String {
        match self.kind.as_str() {
            "session" => format!("session:{}", self.session_paths().join("|").to_lowercase()),
            "device" => format!("device:{}", self.id.clone().unwrap_or_default()),
            other => format!("{}:{}", other, self.id.clone().unwrap_or_default()),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct UserSettingsFile {
    #[serde(default)]
    pub user_id: Option<String>,
    #[serde(default)]
    pub upgraded_legacy_profiles: Option<bool>,
    #[serde(default)]
    pub settings: AppSettings,
    #[serde(default)]
    pub active_midi_devices: BTreeMap<String, bool>,
    #[serde(default)]
    pub active_passthru_device: Option<String>,
    #[serde(default)]
    pub device: BTreeMap<String, DeviceConfig>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DeltaConfig {
    #[serde(default)]
    pub up: Option<u16>,
    #[serde(default)]
    pub down: Option<u16>,
    #[serde(default)]
    pub steps: Option<u16>,
    #[serde(default)]
    pub up_direction: Option<String>,
    #[serde(default)]
    pub down_direction: Option<String>,
    /// "relative" (default: encoder sends up/down marker values like 1 and 65)
    /// or "absolute" (endless encoder sending an absolute 0–127 position).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

pub const KIND_FADER: &str = "input-fader";
pub const KIND_BUTTON: &str = "input-button";
pub const KIND_INDICATOR: &str = "output";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ControlConfig {
    #[serde(default)]
    pub name: String,
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_value: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_value: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub push_value: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub velocity_sensitive: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub automatic_indicator: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delta: Option<DeltaConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_trusted: Option<bool>,
    #[serde(flatten)]
    pub extra: Extra,
}

impl Default for ControlConfig {
    fn default() -> Self {
        Self {
            name: String::new(),
            kind: KIND_FADER.to_string(),
            command: None,
            channel: None,
            control: None,
            min_value: None,
            max_value: None,
            push_value: None,
            velocity_sensitive: None,
            automatic_indicator: None,
            delta: None,
            is_trusted: None,
            extra: Extra::new(),
        }
    }
}

impl ControlConfig {
    pub fn channel_0(&self) -> u8 {
        self.channel.unwrap_or(0)
    }
    /// The MIDI command this control listens for / sends. Mirrors the
    /// defaults used by the renderer: input controls default to CC and
    /// output (indicator) controls default to NoteOn.
    pub fn command_str(&self) -> &str {
        match &self.command {
            Some(c) if !c.is_empty() => c.as_str(),
            _ => {
                if self.kind == KIND_INDICATOR {
                    "noteon"
                } else {
                    "cc"
                }
            }
        }
    }
    pub fn is_fader(&self) -> bool {
        self.kind == KIND_FADER
    }
    pub fn is_button(&self) -> bool {
        self.kind == KIND_BUTTON
    }
    pub fn is_indicator(&self) -> bool {
        self.kind == KIND_INDICATOR
    }
    pub fn min_value_or_default(&self) -> u16 {
        self.min_value.unwrap_or(0)
    }
    pub fn max_value_or_default(&self) -> u16 {
        self.max_value.unwrap_or_else(|| {
            if matches!(self.command_str(), "pitch" | "position") {
                16256
            } else {
                127
            }
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GroupConfig {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub faders: Vec<String>,
    #[serde(default)]
    pub indicators: Vec<String>,
    #[serde(default)]
    pub meters: Vec<String>,
    #[serde(default)]
    pub mute: Vec<String>,
    #[serde(default)]
    pub mute_indicators: Vec<String>,
    #[serde(default)]
    pub assign: Vec<String>,
    #[serde(default)]
    pub assign_indicators: Vec<String>,
    #[serde(default)]
    pub run: Vec<String>,
    #[serde(default)]
    pub run_indicators: Vec<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub input: String,
    #[serde(default)]
    pub output: String,
    #[serde(default)]
    pub preset: bool,
    #[serde(default)]
    pub groups: BTreeMap<String, GroupConfig>,
    #[serde(default)]
    pub controls: BTreeMap<String, ControlConfig>,
    #[serde(flatten)]
    pub extra: Extra,
}

impl Profile {
    pub fn new_custom() -> Self {
        Self {
            name: "New profile".to_string(),
            input: String::new(),
            output: String::new(),
            preset: false,
            groups: BTreeMap::new(),
            controls: BTreeMap::new(),
            extra: Extra::new(),
        }
    }
    /// Additional MIDI input devices this profile listens to (Mixer Application MIDI
    /// extension, stored as `extraInputs` in the profile JSON so the original
    /// app simply ignores it).
    pub fn extra_inputs(&self) -> Vec<String> {
        self.extra
            .get("extraInputs")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.as_str().map(|s| s.to_string()))
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn set_extra_inputs(&mut self, inputs: Vec<String>) {
        let mut clean: Vec<String> = Vec::new();
        for i in inputs {
            if !i.is_empty() && i != self.input && !clean.contains(&i) {
                clean.push(i);
            }
        }
        if clean.is_empty() {
            self.extra.remove("extraInputs");
        } else {
            self.extra
                .insert("extraInputs".into(), serde_json::json!(clean));
        }
    }

    /// Every MIDI input this profile should listen to (primary first).
    pub fn all_inputs(&self) -> Vec<String> {
        let mut out = Vec::new();
        if !self.input.trim().is_empty() {
            out.push(self.input.clone());
        }
        for i in self.extra_inputs() {
            if !out.contains(&i) {
                out.push(i);
            }
        }
        out
    }

    /// Whether a control is referenced by any group.
    pub fn control_in_use(&self, control_id: &str) -> bool {
        self.groups.values().any(|g| {
            g.faders.iter().any(|c| c == control_id)
                || g.indicators.iter().any(|c| c == control_id)
                || g.meters.iter().any(|c| c == control_id)
                || g.mute.iter().any(|c| c == control_id)
                || g.mute_indicators.iter().any(|c| c == control_id)
                || g.assign.iter().any(|c| c == control_id)
                || g.assign_indicators.iter().any(|c| c == control_id)
                || g.run.iter().any(|c| c == control_id)
                || g.run_indicators.iter().any(|c| c == control_id)
        })
    }
}

/// Everything loaded from disk: the user's settings plus all profiles.
///
/// Mixer Application MIDI (MAM) deliberately ships **no bundled device presets**: every MIDI
/// controller can be used by creating controls (fader / button / indicator)
/// in a profile, optionally using MIDI learn. Profiles are always the user's
/// own profiles found in `profiles\<id>\spec.json`.
#[derive(Clone, Debug)]
pub struct ConfigStore {
    pub dir: PathBuf,
    pub user: UserSettingsFile,
    /// User profiles, keyed by profile id.
    pub custom_profiles: BTreeMap<String, Profile>,
    pub load_errors: Vec<String>,
}

impl ConfigStore {
    pub fn load(dir: Option<PathBuf>) -> Self {
        let dir = dir.unwrap_or_else(config_dir);
        let mut load_errors = Vec::new();
        let user_path = dir.join("user-settings.json");
        let user = if user_path.exists() {
            match std::fs::read_to_string(&user_path) {
                Ok(text) => match serde_json::from_str::<UserSettingsFile>(&text) {
                    Ok(u) => u,
                    Err(e) => {
                        load_errors.push(format!("Failed to parse user-settings.json: {e}"));
                        UserSettingsFile::default()
                    }
                },
                Err(e) => {
                    load_errors.push(format!("Failed to read user-settings.json: {e}"));
                    UserSettingsFile::default()
                }
            }
        } else {
            UserSettingsFile {
                user_id: Some(uuid::Uuid::new_v4().to_string()),
                upgraded_legacy_profiles: Some(true),
                settings: AppSettings::default(),
                ..Default::default()
            }
        };

        let mut custom_profiles = BTreeMap::new();
        let profiles_dir = dir.join("profiles");
        if let Ok(entries) = std::fs::read_dir(&profiles_dir) {
            for entry in entries.flatten() {
                let id = entry.file_name().to_string_lossy().to_string();
                let spec = entry.path().join("spec.json");
                if !spec.exists() {
                    continue;
                }
                match std::fs::read_to_string(&spec)
                    .map_err(|e| e.to_string())
                    .and_then(|t| serde_json::from_str::<Profile>(&t).map_err(|e| e.to_string()))
                {
                    Ok(mut p) => {
                        p.preset = false;
                        custom_profiles.insert(id, p);
                    }
                    Err(e) => {
                        load_errors.push(format!("Failed to load profile {id}: {e}"));
                    }
                }
            }
        }

        let mut store = Self {
            dir,
            user,
            custom_profiles,
            load_errors,
        };
        store.normalise();
        store
    }

    fn normalise(&mut self) {
        // Make sure a profile referenced by activeMidiDevices actually exists,
        // otherwise the profile would be "active" with nothing behind it.
        let known: BTreeSet<&String> = self.custom_profiles.keys().collect();
        let missing: Vec<String> = self
            .user
            .active_midi_devices
            .keys()
            .filter(|k| !known.contains(k))
            .cloned()
            .collect();
        for k in missing {
            self.user.active_midi_devices.remove(&k);
        }
    }

    pub fn user_settings_path(&self) -> PathBuf {
        self.dir.join("user-settings.json")
    }

    pub fn profile_dir(&self, id: &str) -> PathBuf {
        self.dir.join("profiles").join(id)
    }

    /// Look up a profile by id.
    pub fn profile(&self, id: &str) -> Option<&Profile> {
        self.custom_profiles.get(id)
    }

    /// All profiles sorted by display name, like the original UI.
    pub fn sorted_profiles(&self) -> Vec<(String, Profile)> {
        let mut all: Vec<(String, Profile)> = self
            .custom_profiles
            .iter()
            .map(|(id, p)| (id.clone(), p.clone()))
            .collect();
        all.sort_by(|a, b| {
            a.1.name
                .to_lowercase()
                .cmp(&b.1.name.to_lowercase())
                .then_with(|| a.0.cmp(&b.0))
        });
        all
    }

    pub fn active_profile_ids(&self) -> Vec<String> {
        self.user
            .active_midi_devices
            .iter()
            .filter(|(_, v)| **v)
            .map(|(k, _)| k.clone())
            .collect()
    }

    pub fn is_active(&self, id: &str) -> bool {
        self.user
            .active_midi_devices
            .get(id)
            .copied()
            .unwrap_or(false)
    }

    pub fn device_config(&self, profile_id: &str) -> DeviceConfig {
        self.user
            .device
            .get(profile_id)
            .cloned()
            .unwrap_or_default()
    }

    pub fn save_user(&self) -> Result<(), String> {
        std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        let path = self.user_settings_path();
        let text = serde_json::to_string_pretty(&self.user).map_err(|e| e.to_string())?;
        write_atomic(&path, text.as_bytes())
    }

    pub fn save_profile(&self, id: &str) -> Result<(), String> {
        let profile = self
            .custom_profiles
            .get(id)
            .ok_or_else(|| format!("Unknown profile {id}"))?;
        let dir = self.profile_dir(id);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let mut p = profile.clone();
        p.preset = false;
        let text = serde_json::to_string(&p).map_err(|e| e.to_string())?;
        write_atomic(&dir.join("spec.json"), text.as_bytes())
    }

    /// Create a new empty custom profile and return its id.
    pub fn create_profile(&mut self) -> String {
        let id = crate::ulid::new_ulid();
        let p = Profile::new_custom();
        self.custom_profiles.insert(id.clone(), p);
        let _ = self.save_profile(&id);
        id
    }

    /// Copy a profile into a new profile.
    pub fn duplicate_profile(&mut self, source_id: &str) -> Option<String> {
        let source = self.profile(source_id)?.clone();
        let id = crate::ulid::new_ulid();
        let mut p = source;
        p.preset = false;
        p.name = format!("{} (copy)", p.name);
        self.custom_profiles.insert(id.clone(), p);
        let _ = self.save_profile(&id);
        // The new profile has no assignments yet.
        self.user.device.entry(id.clone()).or_default();
        let _ = self.save_user();
        Some(id)
    }

    pub fn delete_profile(&mut self, id: &str) -> Result<(), String> {
        self.custom_profiles.remove(id);
        self.user.active_midi_devices.remove(id);
        self.user.device.remove(id);
        let dir = self.profile_dir(id);
        if dir.exists() {
            std::fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
        }
        self.save_user()
    }
}

/// Write a file atomically (temp file + rename) so a crash can never leave a
/// half written config behind.
pub fn write_atomic(path: &Path, data: &[u8]) -> Result<(), String> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let tmp = path.with_extension(format!(
        "{}.tmp{}",
        path.extension().and_then(|e| e.to_str()).unwrap_or(""),
        std::process::id()
    ));
    std::fs::write(&tmp, data).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })
}

/// Case-insensitive, slash-normalised path key used for matching sessions.
pub fn path_key(p: &str) -> String {
    p.replace('/', "\\").to_lowercase()
}

/// Short controller name derived from a MIDI input port name:
/// `MIDIIN2 (SMC-PAD)` -> `SMC-PAD`, `SMC-PAD-bt` -> `SMC-PAD-bt`.
pub fn controller_name(input: &str) -> String {
    let s = input.trim();
    if let (Some(open), Some(close)) = (s.find('('), s.rfind(')')) {
        if close > open + 1 {
            let inner = s[open + 1..close].trim();
            if !inner.is_empty() {
                return inner.to_string();
            }
        }
    }
    s.to_string()
}

/// Remove version-like path segments so that
/// `C:\...\Discord\app-1.0.9270\Discord.exe` and
/// `C:\...\Discord\phoenix-2.0.102170\Discord.exe` compare equal.
pub fn normalised_path_key(p: &str) -> String {
    let key = path_key(p);
    let parts: Vec<&str> = key.split('\\').collect();
    let mut out: Vec<String> = Vec::with_capacity(parts.len());
    for (i, part) in parts.iter().enumerate() {
        let is_last = i + 1 == parts.len();
        if !is_last && is_version_like_segment(part) {
            // Keep a placeholder so different app layouts do not collapse together.
            out.push("<ver>".to_string());
        } else {
            out.push((*part).to_string());
        }
    }
    out.join("\\")
}

fn is_version_like_segment(seg: &str) -> bool {
    if seg.is_empty() {
        return false;
    }
    let mut stripped = seg;
    for prefix in ["app-", "phoenix-", "version-", "vers-", "ver-"] {
        if let Some(rest) = stripped.strip_prefix(prefix) {
            stripped = rest;
            break;
        }
    }
    let stripped = stripped.strip_prefix('v').unwrap_or(stripped);
    if stripped.len() < 2 {
        return false;
    }
    let all_hex = stripped.chars().all(|c| c.is_ascii_hexdigit());
    let has_digit = stripped.chars().any(|c| c.is_ascii_digit());
    if all_hex && has_digit && stripped.len() >= 6 {
        // e.g. version-dd5930ab197f4590
        return true;
    }
    let mut digit_groups = 0;
    let mut other = 0;
    for part in stripped.split(|c| c == '.' || c == '-' || c == '_' || c == '+') {
        if part.is_empty() {
            continue;
        }
        if part.chars().all(|c| c.is_ascii_digit()) {
            digit_groups += 1;
        } else {
            other += 1;
        }
    }
    digit_groups >= 1 && other == 0 && stripped.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_keys() {
        assert_eq!(
            normalised_path_key(r"C:\Users\X\AppData\Local\Discord\app-1.0.9270\Discord.exe"),
            normalised_path_key(r"C:\Users\X\AppData\Local\Discord\phoenix-2.0.102170\Discord.exe")
        );
        assert_ne!(
            normalised_path_key(r"C:\Users\X\AppData\Local\Discord\app-1.0.9270\Discord.exe"),
            normalised_path_key(r"C:\Users\X\AppData\Local\DiscordCanary\app-1.0.1445\DiscordCanary.exe")
        );
        assert_eq!(
            normalised_path_key(r"C:\Users\X\AppData\Local\Roblox\Versions\version-dd5930ab197f4590\RobloxPlayerBeta.exe"),
            normalised_path_key(r"C:\Users\X\AppData\Local\Roblox\Versions\version-c1f9d027352b4852\RobloxPlayerBeta.exe")
        );
        assert_ne!(
            normalised_path_key(r"C:\Users\X\AppData\Local\Roblox\Versions\version-dd5930ab197f4590\RobloxPlayerBeta.exe"),
            normalised_path_key(r"C:\Users\X\AppData\Local\Voidstrap\RblxVersions\version-dd5930ab197f4590\RobloxPlayerBeta.exe")
        );
        assert_eq!(normalised_path_key(r"C:\Program Files\Aeri\ytm-rs.exe"), r"c:\program files\aeri\ytm-rs.exe");
    }

    #[test]
    fn curve_defaults() {
        let mut s = AppSettings::default();
        assert_eq!(s.curve(), 3.0);
        s.logarithmic = false;
        assert_eq!(s.curve(), 1.0);
        s.logarithmic = true;
        s.logarithmic_curve = 2.0;
        assert_eq!(s.curve(), 2.0);
    }

    #[test]
    fn assignment_roundtrip() {
        let a = GroupAssignment::session(vec![r"C:\x\y.exe".into()]);
        let j = serde_json::to_string(&a).unwrap();
        assert_eq!(j, r#"{"type":"session","paths":["C:\\x\\y.exe"]}"#);
        let b: GroupAssignment = serde_json::from_str(&j).unwrap();
        assert_eq!(b.session_paths(), vec![r"C:\x\y.exe".to_string()]);
    }

    #[test]
    fn preserves_unknown_fields() {
        let json = r#"{"userId":"u1","settings":{"startOnBoot":true,"releaseChannel":"latest","someFutureKey":42},"device":{"p1":{"groups":{},"buttons":{}}},"topLevelExtra":{"a":1}}"#;
        let u: UserSettingsFile = serde_json::from_str(json).unwrap();
        assert_eq!(u.user_id.as_deref(), Some("u1"));
        assert!(u.settings.start_on_boot);
        assert!(u.extra.contains_key("topLevelExtra"));
        let out = serde_json::to_string(&u).unwrap();
        assert!(out.contains("someFutureKey"));
        assert!(out.contains("topLevelExtra"));
        assert!(out.contains("releaseChannel"));
    }

    #[test]
    fn extra_inputs_roundtrip() {
        let mut p = Profile::new_custom();
        p.input = "MIDIIN2 (SMC-PAD)".into();
        assert_eq!(p.all_inputs(), vec!["MIDIIN2 (SMC-PAD)".to_string()]);
        p.set_extra_inputs(vec![
            "MIDIIN3 (SMC-PAD)".into(),
            "MIDIIN2 (SMC-PAD)".into(), // duplicate of primary: ignored
            "SMC-PAD-bt".into(),
            "MIDIIN3 (SMC-PAD)".into(), // duplicate extra: ignored
        ]);
        assert_eq!(p.extra_inputs(), vec!["MIDIIN3 (SMC-PAD)".to_string(), "SMC-PAD-bt".to_string()]);
        assert_eq!(
            p.all_inputs(),
            vec![
                "MIDIIN2 (SMC-PAD)".to_string(),
                "MIDIIN3 (SMC-PAD)".to_string(),
                "SMC-PAD-bt".to_string()
            ]
        );
        // Unknown to the original app: stored in `extra`, survives a JSON roundtrip.
        let json = serde_json::to_string(&p).unwrap();
        assert!(json.contains("extraInputs"));
        let p2: Profile = serde_json::from_str(&json).unwrap();
        assert_eq!(p2.extra_inputs(), p.extra_inputs());
        // Clearing removes the key.
        p.set_extra_inputs(vec![]);
        assert!(p.extra_inputs().is_empty());
        assert!(!serde_json::to_string(&p).unwrap().contains("extraInputs"));
    }

    #[test]
    fn no_bundled_presets() {
        // Mixer Application MIDI ships without device presets: only profiles in the
        // user's profiles folder exist, and the preset ids from the original
        // app are unknown.
        let tmp = std::env::temp_dir().join(format!("mm-rs-test-config-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let store = ConfigStore::load(Some(tmp.clone()));
        assert!(store.custom_profiles.is_empty());
        assert!(store.sorted_profiles().is_empty());
        assert!(store.profile("01FP5SAZEBR2CZAJR94P0Y20NH").is_none());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn custom_profile_roundtrip() {
        let tmp = std::env::temp_dir().join(format!("mm-rs-test-config2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let mut store = ConfigStore::load(Some(tmp.clone()));
        let id = store.create_profile();
        assert_eq!(store.sorted_profiles().len(), 1);
        let p = store.custom_profiles.get_mut(&id).unwrap();
        p.name = "Universal controller".into();
        p.groups.insert(
            "G1".into(),
            GroupConfig {
                name: "Everything".into(),
                faders: vec!["F1".into()],
                ..Default::default()
            },
        );
        store.save_profile(&id).unwrap();
        store.user.active_midi_devices.insert(id.clone(), true);
        store.save_user().unwrap();

        let store2 = ConfigStore::load(Some(tmp.clone()));
        assert_eq!(store2.sorted_profiles().len(), 1);
        let p2 = store2.profile(&id).unwrap();
        assert_eq!(p2.name, "Universal controller");
        assert!(!p2.preset);
        assert_eq!(p2.groups["G1"].faders, vec!["F1".to_string()]);
        assert_eq!(store2.active_profile_ids(), vec![id.clone()]);
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
