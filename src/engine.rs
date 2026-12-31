//! Core engine: owns audio (WASAPI), MIDI ports and the config store.
//! Runs on its own thread; the UI communicates through commands and a
//! lock-protected snapshot.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, Sender};
use parking_lot::RwLock;

use crate::actions;
use crate::audio::{AudioSystem, ComGuard, DeviceFlow, DeviceInfo, SessionInfo};
use crate::config::{
    AppSettings, ButtonConfig, ConfigStore, ControlConfig, GroupAssignment, Profile, KIND_BUTTON,
    KIND_FADER, KIND_INDICATOR,
};
use crate::logging;
use crate::midi::{MidiDevice, MidiInMessage, MidiPorts};
use crate::midi_msg::{encode_message, MidiCommand, MidiEvent};

pub const HEARTBEAT_INTERVAL: Duration = Duration::from_millis(150);
pub const SYSEX_HEARTBEAT_INTERVAL: Duration = Duration::from_secs(5);
pub const HEARTBEAT_SYSEX: [u8; 4] = [0xF0, 0x00, 0x00, 0xF7];
pub const MIDI_LOG_LIMIT: usize = 40;
/// How long the OSD stays on screen after the last volume / mute change.
pub const OSD_DURATION_SECS: f32 = 1.9;
/// Peak meters are sampled at ~60 Hz while visible.
pub const PEAK_INTERVAL: Duration = Duration::from_millis(16);
/// Half-life of the peak-meter fall-off (attack is instant, release is smooth).
pub const PEAK_HALF_LIFE_SECS: f32 = 0.14;

// ---------------------------------------------------------------------------
// Plain data shared with the UI
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
#[allow(dead_code)]
pub struct GroupState {
    pub id: String,
    pub name: String,
    /// Actual audio volume (0..1) of the assigned target, if live.
    pub volume: f32,
    /// Linear fader fraction (0..1): `volume^(1/curve)`.
    pub fraction: f32,
    pub muted: bool,
    pub assigned: bool,
    pub running: bool,
    /// Human readable names of the assignment targets (unique).
    pub targets: Vec<String>,
    pub peak: f32,
}

#[derive(Clone, Debug, Default)]
#[allow(dead_code)]
pub struct ActiveProfileInfo {
    pub profile_id: String,
    pub name: String,
    pub input: String,
    pub output: String,
    pub inputs: Vec<String>,
    pub connected: bool,
    pub error: Option<String>,
    pub groups: Vec<GroupState>,
    pub last_midi: Option<String>,
    /// Last raw MIDI value received for each control id (for the Control page).
    pub values: HashMap<String, u16>,
}

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct MidiLogEntry {
    pub time: String,
    pub profile_id: String,
    pub direction: &'static str,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LearnTarget {
    All,
    DeltaUp,
    DeltaDown,
}

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct LearnState {
    pub profile_id: String,
    pub control_id: String,
    pub target: LearnTarget,
    pub started: Instant,
}

#[derive(Clone, Debug)]
pub struct OsdMessage {
    pub seq: u64,
    pub title: String,
    pub volume: f32,
    pub curve: f32,
    pub mute: bool,
    /// When this OSD session first became visible (start of the fade-in).
    /// Kept across volume changes while the OSD stays visible.
    pub appeared_at: Instant,
    /// When the last volume / mute change happened (start of the fade-out
    /// countdown). Updated on every event.
    pub last_event_at: Instant,
}

impl OsdMessage {
    pub fn is_active(&self) -> bool {
        self.last_event_at.elapsed().as_secs_f32() < OSD_DURATION_SECS
    }
}

/// Timing for the next OSD update: the fade-in start (`appeared_at`) is kept
/// while the OSD is still visible, the fade-out countdown (`last_event_at`)
/// restarts on every event. This prevents the OSD from restarting its fade-in
/// (and blinking) when MIDI events arrive faster than the fade-in duration.
pub fn next_osd_timing(prev: Option<&OsdMessage>, now: Instant) -> (Instant, Instant) {
    let appeared = match prev {
        Some(p) if now.saturating_duration_since(p.last_event_at).as_secs_f32() < OSD_DURATION_SECS => {
            p.appeared_at
        }
        _ => now,
    };
    (appeared, now)
}

#[derive(Clone)]
pub struct Snapshot {
    pub config: Arc<ConfigStore>,
    pub sessions: Vec<SessionInfo>,
    pub devices: Vec<DeviceInfo>,
    pub default_render: Option<String>,
    pub default_capture: Option<String>,
    pub midi_ports: MidiPorts,
    pub active: BTreeMap<String, ActiveProfileInfo>,
    pub midi_log: Vec<MidiLogEntry>,
    pub learn: Option<LearnState>,
    pub osd: Option<OsdMessage>,
    pub audio_error: Option<String>,
    pub config_rev: u64,
}

// ---------------------------------------------------------------------------
// Commands / events
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub enum EngineCmd {
    LoadProfile(String),
    UnloadProfile(String),
    SaveProfile { id: String, profile: Profile },
    CreateProfile,
    DuplicateProfile(String),
    DeleteProfile(String),
    AssignGroup { profile_id: String, group_id: String, assignment: GroupAssignment },
    UnassignGroup { profile_id: String, group_id: String, key: String },
    ClearGroupAssignments { profile_id: String, group_id: String },
    AssignButton { profile_id: String, control_id: String, button: Option<ButtonConfig> },
    UpdateSettings(Box<AppSettings>),
    SetPassthru(Option<String>),
    SetSessionVolume { path: String, volume: f32 },
    SetSessionMute { path: String, mute: bool },
    SetDeviceVolume { id: String, volume: f32 },
    SetDeviceMute { id: String, mute: bool },
    SetDefaultDevice { flow: DeviceFlow, id: String },
    StartLearn { profile_id: String, control_id: String, target: LearnTarget },
    CancelLearn,
    SendTestOutput { profile_id: String, control: ControlConfig, value: u16 },
    SendKeyCombination { key_code: u16, ctrl: bool, shift: bool, alt: bool },
    RefreshMidiPorts,
    SetLiveUi(bool),
    Quit,
}

#[derive(Clone, Debug)]
pub enum EngineEvent {
    ProfileCreated(String),
    Toast { error: bool, message: String },
    QuitRequested,
}

pub struct EngineHandle {
    pub tx_cmd: Sender<EngineCmd>,
    pub snapshot: Arc<RwLock<Snapshot>>,
    pub rx_event: Receiver<EngineEvent>,
}

// ---------------------------------------------------------------------------
// Engine internals
// ---------------------------------------------------------------------------

/// Automatic encoder detection for plain faders (controls without a `delta`
/// config): an endless encoder that sends an absolute 0–127 position is
/// detected by its wrap-around, a relative encoder by its repeated marker
/// values.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum AutoFaderMode {
    #[default]
    Absolute,
    /// Endless encoder sending an absolute 0–127 position → use the movement.
    Endless,
    /// Relative encoder sending up/down marker values → use the markers.
    Relative,
}

#[derive(Default)]
struct AutoFaderState {
    history: Vec<u16>,
    wraps: Vec<Instant>,
    mode: AutoFaderMode,
    up: u16,
    down: u16,
}

struct ActiveDevice {
    profile: Profile,
    midi: MidiDevice,
    /// Running fader fraction per control (delta faders keep their level).
    control_fraction: HashMap<String, f32>,
    /// Last fader fraction per group (used when the assigned app is not running).
    group_fraction: HashMap<String, f32>,
    last_raw: HashMap<String, u16>,
    /// Automatic endless / relative encoder detection state per control id.
    auto_faders: HashMap<String, AutoFaderState>,
    /// Last indicator value sent per control id.
    indicator_last: HashMap<String, u16>,
    /// Button edge detection (pressed / released).
    button_down: HashMap<String, bool>,
    /// Last raw MIDI value per control id.
    control_values: HashMap<String, u16>,
    last_midi_text: Option<String>,
}

enum GroupTarget {
    Session(String),
    Device(String),
    Focus,
    Plugin(String),
}

pub(crate) struct Engine {
    cfg: ConfigStore,
    config_arc: Arc<ConfigStore>,
    audio: AudioSystem,
    tx_midi: Sender<MidiInMessage>,
    rx_midi: Receiver<MidiInMessage>,
    rx_cmd: Receiver<EngineCmd>,
    tx_event: Sender<EngineEvent>,
    snapshot: Arc<RwLock<Snapshot>>,
    devices: BTreeMap<String, ActiveDevice>,
    passthru_out: Option<midir::MidiOutputConnection>,
    midi_ports: MidiPorts,
    midi_log: Vec<MidiLogEntry>,
    learn: Option<LearnState>,
    osd: Option<OsdMessage>,
    osd_seq: u64,
    config_rev: u64,
    focus_exe: Option<String>,
    live_ui: bool,
    smoothed_session_peaks: HashMap<String, f32>,
    smoothed_device_peaks: HashMap<String, f32>,
    last_audio_refresh: Instant,
    last_peak_refresh: Instant,
    last_port_refresh: Instant,
    last_heartbeat: Instant,
    last_sysex: Instant,
    reconnect_logged: HashSet<String>,
    snapshot_dirty: bool,
    last_publish: Instant,
    /// Debug builds only: file from which raw MIDI lines (`<profile_id> B0 20 6E`)
    /// are injected – used for automated end-to-end tests.
    #[cfg(debug_assertions)]
    test_input: Option<std::path::PathBuf>,
    quit: bool,
}

impl Engine {
    fn new(
        cfg: ConfigStore,
        audio: AudioSystem,
        tx_midi: Sender<MidiInMessage>,
        rx_midi: Receiver<MidiInMessage>,
        rx_cmd: Receiver<EngineCmd>,
        tx_event: Sender<EngineEvent>,
        snapshot: Arc<RwLock<Snapshot>>,
    ) -> Self {
        let midi_ports = crate::midi::list_ports();
        let config_arc = Arc::new(cfg.clone());
        let osd = None;
        Self {
            cfg,
            config_arc,
            audio,
            tx_midi,
            rx_midi,
            rx_cmd,
            tx_event,
            snapshot,
            devices: BTreeMap::new(),
            passthru_out: None,
            midi_ports,
            midi_log: Vec::new(),
            learn: None,
            osd,
            osd_seq: 0,
            config_rev: 1,
            focus_exe: None,
            live_ui: false,
            smoothed_session_peaks: HashMap::new(),
            smoothed_device_peaks: HashMap::new(),
            last_audio_refresh: Instant::now() - Duration::from_secs(1),
            last_peak_refresh: Instant::now(),
            last_port_refresh: Instant::now(),
            last_heartbeat: Instant::now(),
            last_sysex: Instant::now(),
            reconnect_logged: HashSet::new(),
            snapshot_dirty: true,
            last_publish: Instant::now(),
            #[cfg(debug_assertions)]
            test_input: std::env::var_os("MM_RS_TEST_INPUT").map(std::path::PathBuf::from),
            quit: false,
        }
    }

    fn bump_config(&mut self) {
        self.config_rev += 1;
        self.config_arc = Arc::new(self.cfg.clone());
        self.snapshot_dirty = true;
    }

    fn log_midi(&mut self, profile_id: &str, direction: &'static str, text: String) {
        let entry = MidiLogEntry {
            time: chrono::Local::now().format("%H:%M:%S%.3f").to_string(),
            profile_id: profile_id.to_string(),
            direction,
            text,
        };
        self.midi_log.push(entry);
        if self.midi_log.len() > MIDI_LOG_LIMIT {
            let excess = self.midi_log.len() - MIDI_LOG_LIMIT;
            self.midi_log.drain(0..excess);
        }
        self.snapshot_dirty = true;
    }

    fn curve(&self) -> f64 {
        self.cfg.user.settings.curve()
    }

    fn osd_active(&self) -> bool {
        self.osd.as_ref().map(|o| o.is_active()).unwrap_or(false)
    }

    // ---------------- config helpers ----------------

    fn group_targets(&self, profile_id: &str, group_id: &str) -> Vec<GroupTarget> {
        let mut out = Vec::new();
        let assignments = self
            .cfg
            .user
            .device
            .get(profile_id)
            .and_then(|d| d.groups.get(group_id))
            .cloned()
            .unwrap_or_default();
        for a in assignments {
            match a.kind.as_str() {
                "session" => {
                    for p in a.session_paths() {
                        out.push(GroupTarget::Session(p));
                    }
                }
                "device" => {
                    if let Some(id) = a.id {
                        out.push(GroupTarget::Device(id));
                    }
                }
                "focus" => out.push(GroupTarget::Focus),
                "plugin" => {
                    if let Some(id) = a.id {
                        out.push(GroupTarget::Plugin(id));
                    }
                }
                _ => {}
            }
        }
        out
    }

    fn session_state(&self, path: &str) -> Option<(f32, bool)> {
        self.audio.volume_for_paths(&[path.to_string()])
    }

    /// First live (volume, mute) across a group's targets, unique display names
    /// and whether any target is currently live.
    fn group_live(&self, profile_id: &str, group_id: &str) -> (Option<(f32, bool)>, Vec<String>, bool) {
        let targets = self.group_targets(profile_id, group_id);
        let mut live: Option<(f32, bool)> = None;
        let mut names: Vec<String> = Vec::new();
        let mut any_live = false;
        let add_name = |n: String, names: &mut Vec<String>| {
            if !names.iter().any(|x| x == &n) {
                names.push(n);
            }
        };
        for t in &targets {
            match t {
                GroupTarget::Session(path) => {
                    if let Some(st) = self.session_state(path) {
                        any_live = true;
                        if live.is_none() {
                            live = Some(st);
                        }
                    }
                    add_name(short_name(path), &mut names);
                }
                GroupTarget::Device(id) => {
                    if let Some(d) = self.audio.device_info(id) {
                        any_live = true;
                        if live.is_none() {
                            live = Some((d.volume, d.mute));
                        }
                        add_name(d.name.clone(), &mut names);
                    } else {
                        add_name(format!("Device {}", &id[..id.len().min(18)]), &mut names);
                    }
                }
                GroupTarget::Focus => {
                    add_name("Focus".to_string(), &mut names);
                    if let Some(exe) = &self.focus_exe {
                        if let Some(st) = self.session_state(exe) {
                            any_live = true;
                            if live.is_none() {
                                live = Some(st);
                            }
                        }
                    }
                }
                GroupTarget::Plugin(id) => add_name(format!("Plugin {id}"), &mut names),
            }
        }
        (live, names, any_live)
    }

    fn fraction_from_volume(&self, volume: f32) -> f32 {
        let curve = self.curve();
        if curve > 0.0 {
            volume.clamp(0.0, 1.0).powf(1.0 / curve as f32)
        } else {
            volume
        }
    }

    fn group_state_for(&self, profile_id: &str, group_id: &str, name: &str, with_peak: bool) -> GroupState {
        let (live, targets, any_live) = self.group_live(profile_id, group_id);
        let (volume, muted, fraction) = match live {
            Some((v, m)) => (v, m, self.fraction_from_volume(v)),
            None => {
                let f = self
                    .devices
                    .get(profile_id)
                    .and_then(|d| d.group_fraction.get(group_id).copied())
                    .unwrap_or(0.0);
                (f.powf(self.curve() as f32), false, f)
            }
        };
        GroupState {
            id: group_id.to_string(),
            name: name.to_string(),
            volume,
            fraction,
            muted,
            assigned: !targets.is_empty(),
            running: any_live,
            targets,
            peak: if with_peak {
                self.group_peak(profile_id, group_id)
            } else {
                0.0
            },
        }
    }

    /// Linear fader fraction for a group: live audio volume when the target is
    /// running, otherwise the last fader position.
    fn group_fraction(&self, profile_id: &str, group_id: &str) -> (f32, bool, bool, bool) {
        let (live, targets, any_live) = self.group_live(profile_id, group_id);
        let muted = live.map(|(_, m)| m).unwrap_or(false);
        let fraction = match live {
            Some((v, _)) => self.fraction_from_volume(v),
            None => self
                .devices
                .get(profile_id)
                .and_then(|d| d.group_fraction.get(group_id).copied())
                .unwrap_or(0.0),
        };
        (fraction, muted, !targets.is_empty(), any_live)
    }

    fn group_peak(&self, profile_id: &str, group_id: &str) -> f32 {
        let targets = self.group_targets(profile_id, group_id);
        let mut best = 0.0f32;
        for t in &targets {
            match t {
                GroupTarget::Session(path) => {
                    let key = crate::config::path_key(path);
                    for (inst, peak) in &self.smoothed_session_peaks {
                        if let Some(s) = self.audio.session_exe(inst) {
                            if crate::config::path_key(&s) == key {
                                best = best.max(*peak);
                            }
                        }
                    }
                }
                GroupTarget::Device(id) => {
                    if let Some(p) = self.smoothed_device_peaks.get(id) {
                        best = best.max(*p);
                    }
                }
                _ => {}
            }
        }
        best
    }

    // ---------------- profile activation ----------------

    fn load_profile(&mut self, id: &str) -> Result<(), String> {
        if self.devices.contains_key(id) {
            return Ok(());
        }
        let profile = match self.cfg.profile(id) {
            Some(p) => p.clone(),
            None => return Err(format!("Unknown profile \"{id}\"")),
        };
        if profile.input.trim().is_empty() {
            let e = format!("No input device selected for profile \"{}\"", profile.name);
            logging::warn(&e);
            return Err(e);
        }
        let mut midi = MidiDevice::detached();
        midi.open_input(id, &profile.input, self.tx_midi.clone())?;
        for extra in profile.extra_inputs() {
            if let Err(e) = midi.open_input(id, &extra, self.tx_midi.clone()) {
                logging::warn(&format!(
                    "Profile \"{}\": extra MIDI input \"{}\" not opened: {e}",
                    profile.name, extra
                ));
            }
        }
        if !profile.output.trim().is_empty() {
            if let Err(e) = midi.open_output(&profile.output) {
                logging::warn(&format!(
                    "Profile \"{}\": MIDI output \"{}\" not opened: {e}",
                    profile.name, profile.output
                ));
            }
        }
        logging::info(&format!(
            "Activated profile \"{}\" ({}): inputs {:?}, output \"{}\"{}",
            profile.name,
            id,
            midi.input_names(),
            profile.output,
            if midi.has_output() { "" } else { " (output not opened)" }
        ));
        self.devices.insert(
            id.to_string(),
            ActiveDevice {
                profile,
                midi,
                control_fraction: HashMap::new(),
                group_fraction: HashMap::new(),
                last_raw: HashMap::new(),
                auto_faders: HashMap::new(),
                indicator_last: HashMap::new(),
                button_down: HashMap::new(),
                control_values: HashMap::new(),
                last_midi_text: None,
            },
        );
        self.cfg.user.active_midi_devices.insert(id.to_string(), true);
        let _ = self.cfg.save_user();
        self.bump_config();
        self.update_indicators(Some(id), true);
        Ok(())
    }

    fn unload_profile(&mut self, id: &str) {
        if self.devices.remove(id).is_some() {
            logging::info(&format!("Deactivated profile {id}"));
        }
        // `false` = explicitly unloaded: the controller auto-loader must not
        // reactivate it until the user loads it again.
        self.cfg.user.active_midi_devices.insert(id.to_string(), false);
        let _ = self.cfg.save_user();
        self.bump_config();
    }

    fn reload_profile_if_active(&mut self, id: &str) {
        if !self.devices.contains_key(id) {
            return;
        }
        let Some(profile) = self.cfg.profile(id).cloned() else { return };
        let (inputs_changed, output_changed) = self
            .devices
            .get(id)
            .map(|d| {
                (
                    d.profile.all_inputs() != profile.all_inputs(),
                    d.profile.output != profile.output,
                )
            })
            .unwrap_or((false, false));
        if inputs_changed || output_changed {
            self.devices.remove(id);
            if let Err(e) = self.load_profile(id) {
                logging::error(&format!("Failed to reactivate profile {}: {e}", profile.name));
                let _ = self.tx_event.send(EngineEvent::Toast { error: true, message: e });
            }
        } else {
            if let Some(d) = self.devices.get_mut(id) {
                d.profile = profile;
                d.indicator_last.clear();
            }
            self.update_indicators(Some(id), true);
        }
    }

    // ---------------- applying audio changes ----------------

    fn apply_group_volume(&mut self, profile_id: &str, group_id: &str, fraction: f32) {
        let curve = self.curve();
        let volume = fraction.clamp(0.0, 1.0).powf(curve as f32);
        let targets = self.group_targets(profile_id, group_id);
        for t in &targets {
            match t {
                GroupTarget::Session(path) => {
                    self.audio.set_session_volume(path, volume);
                }
                GroupTarget::Device(id) => {
                    self.audio.set_device_volume(id, volume);
                }
                GroupTarget::Focus => {
                    if let Some(exe) = self.focus_exe.clone() {
                        self.audio.set_session_volume(&exe, volume);
                    }
                }
                GroupTarget::Plugin(_) => {}
            }
        }
        if let Some(dev) = self.devices.get_mut(profile_id) {
            dev.control_fraction.insert(group_id.to_string(), fraction);
            dev.group_fraction.insert(group_id.to_string(), fraction);
        }
        let muted = self.group_muted(profile_id, group_id);
        self.show_osd(profile_id, group_id, volume, curve, muted);
        self.update_indicators(Some(profile_id), false);
    }

    fn group_muted(&self, profile_id: &str, group_id: &str) -> bool {
        self.group_live(profile_id, group_id).0.map(|(_, m)| m).unwrap_or(false)
    }

    fn toggle_group_mute(&mut self, profile_id: &str, group_id: &str) {
        let new_mute = !self.group_muted(profile_id, group_id);
        let targets = self.group_targets(profile_id, group_id);
        for t in &targets {
            match t {
                GroupTarget::Session(path) => {
                    self.audio.set_session_mute(path, new_mute);
                }
                GroupTarget::Device(id) => {
                    self.audio.set_device_mute(id, new_mute);
                }
                GroupTarget::Focus => {
                    if let Some(exe) = self.focus_exe.clone() {
                        self.audio.set_session_mute(&exe, new_mute);
                    }
                }
                GroupTarget::Plugin(_) => {}
            }
        }
        let curve = self.curve();
        let volume = self
            .group_live(profile_id, group_id)
            .0
            .map(|(v, _)| v)
            .unwrap_or(0.0);
        self.show_osd(profile_id, group_id, volume, curve, new_mute);
        self.update_indicators(Some(profile_id), false);
    }

    fn toggle_group_assign(&mut self, profile_id: &str, group_id: &str) {
        let targets = self.group_targets(profile_id, group_id);
        if targets.is_empty() {
            if let Some(exe) = self.focus_exe.clone() {
                let assignment = GroupAssignment::session(vec![exe]);
                self.add_assignment(profile_id, group_id, assignment);
            }
        } else {
            self.clear_group_assignments(profile_id, group_id);
        }
        self.update_indicators(Some(profile_id), false);
    }

    fn add_assignment(&mut self, profile_id: &str, group_id: &str, assignment: GroupAssignment) {
        let dev = self.cfg.user.device.entry(profile_id.to_string()).or_default();
        let list = dev.groups.entry(group_id.to_string()).or_default();
        let key = assignment.key();
        if !list.iter().any(|a| a.key() == key) {
            list.push(assignment);
            let _ = self.cfg.save_user();
            self.bump_config();
        }
    }

    fn clear_group_assignments(&mut self, profile_id: &str, group_id: &str) {
        if let Some(dev) = self.cfg.user.device.get_mut(profile_id) {
            if let Some(list) = dev.groups.get_mut(group_id) {
                if !list.is_empty() {
                    list.clear();
                    let _ = self.cfg.save_user();
                    self.bump_config();
                }
            }
        }
    }

    fn run_group(&mut self, profile_id: &str, group_id: &str) {
        let targets = self.group_targets(profile_id, group_id);
        for t in targets {
            match t {
                GroupTarget::Session(path) => {
                    let _ = actions::focus_or_run(&path);
                }
                GroupTarget::Device(id) => {
                    let _ = self.set_default_device(DeviceFlow::Render, &id);
                }
                GroupTarget::Focus => {
                    if let Some(exe) = self.focus_exe.clone() {
                        let _ = actions::focus_or_run(&exe);
                    }
                }
                GroupTarget::Plugin(_) => {}
            }
        }
    }

    fn set_default_device(&mut self, flow: DeviceFlow, id: &str) -> Result<(), String> {
        match self.audio.set_default_device(id) {
            Ok(()) => {
                logging::info(&format!("Default {:?} device set to {id}", flow));
                self.audio.refresh_devices();
                Ok(())
            }
            Err(e) => {
                logging::error(&format!("Failed to set default device: {e}"));
                let _ = self.tx_event.send(EngineEvent::Toast {
                    error: true,
                    message: format!("Failed to set default device: {e}"),
                });
                Err(e)
            }
        }
    }

    // ---------------- OSD ----------------

    fn show_osd(&mut self, profile_id: &str, group_id: &str, volume: f32, curve: f64, mute: bool) {
        if !self.cfg.user.settings.osd.enabled {
            return;
        }
        let title = self
            .devices
            .get(profile_id)
            .and_then(|d| d.profile.groups.get(group_id))
            .map(|g| g.name.clone())
            .unwrap_or_else(|| group_id.to_string());
        let now = Instant::now();
        let (appeared_at, last_event_at) = next_osd_timing(self.osd.as_ref(), now);
        self.osd_seq += 1;
        self.osd = Some(OsdMessage {
            seq: self.osd_seq,
            title,
            volume: volume.clamp(0.0, 1.0),
            curve: curve as f32,
            mute,
            appeared_at,
            last_event_at,
        });
        self.snapshot_dirty = true;
    }

    // ---------------- indicators ----------------

    fn map_output(control: &ControlConfig, fraction: f32) -> u16 {
        let min = control.min_value_or_default() as f32;
        let max = control.max_value_or_default() as f32;
        let f = fraction.clamp(0.0, 1.0);
        (min + f * (max - min)).round().clamp(0.0, 65535.0) as u16
    }

    fn send_indicator(&mut self, profile_id: &str, control_id: &str, value: u16) {
        let Some(dev) = self.devices.get_mut(profile_id) else { return };
        let Some(control) = dev.profile.controls.get(control_id).cloned() else { return };
        if !dev.midi.has_output() {
            return;
        }
        let changed = dev.indicator_last.get(control_id).copied() != Some(value);
        let cmd = MidiCommand::from_config_name(control.command_str()).unwrap_or(MidiCommand::Cc);
        if let Some(bytes) = encode_message(cmd, control.channel_0(), control.control.unwrap_or(0), value) {
            if dev.midi.send(&bytes).is_ok() {
                dev.indicator_last.insert(control_id.to_string(), value);
                if changed {
                    let text = format!("{} -> {}", control.name, hex_bytes(&bytes));
                    self.log_midi(profile_id, "OUT", text);
                }
            }
        }
    }

    /// Recompute all indicator values for a profile (or all profiles) and send
    /// the ones that changed (or all of them when `force` is true / heartbeat).
    fn update_indicators(&mut self, only_profile: Option<&str>, force: bool) {
        let ids: Vec<String> = match only_profile {
            Some(id) => vec![id.to_string()],
            None => self.devices.keys().cloned().collect(),
        };
        let mut outputs: Vec<(String, String, u16)> = Vec::new();
        for pid in &ids {
            let Some(dev) = self.devices.get(pid) else { continue };
            let profile = &dev.profile;
            for (gid, g) in &profile.groups {
                let (fraction, muted, assigned, any_live) = self.group_fraction(pid, gid);
                for cid in &g.indicators {
                    if let Some(c) = profile.controls.get(cid) {
                        outputs.push((pid.clone(), cid.clone(), Self::map_output(c, fraction)));
                    }
                }
                for cid in &g.mute_indicators {
                    if let Some(c) = profile.controls.get(cid) {
                        outputs.push((
                            pid.clone(),
                            cid.clone(),
                            Self::map_output(c, if muted { 1.0 } else { 0.0 }),
                        ));
                    }
                }
                for cid in &g.assign_indicators {
                    if let Some(c) = profile.controls.get(cid) {
                        outputs.push((
                            pid.clone(),
                            cid.clone(),
                            Self::map_output(c, if assigned { 1.0 } else { 0.0 }),
                        ));
                    }
                }
                for cid in &g.run_indicators {
                    if let Some(c) = profile.controls.get(cid) {
                        outputs.push((
                            pid.clone(),
                            cid.clone(),
                            Self::map_output(c, if any_live { 1.0 } else { 0.0 }),
                        ));
                    }
                }
                for cid in &g.meters {
                    if let Some(c) = profile.controls.get(cid) {
                        let peak = self.group_peak(pid, gid);
                        outputs.push((pid.clone(), cid.clone(), Self::map_output(c, peak)));
                    }
                }
            }
        }
        // De-duplicate (same control used in several lists: last wins).
        let mut dedup: BTreeMap<(String, String), u16> = BTreeMap::new();
        for (pid, cid, val) in outputs {
            dedup.insert((pid, cid), val);
        }
        for ((pid, cid), val) in dedup {
            let last = self.devices.get(&pid).and_then(|d| d.indicator_last.get(&cid)).copied();
            let changed = last != Some(val);
            if force || changed {
                self.send_indicator(&pid, &cid, val);
            }
        }
    }

    // ---------------- MIDI handling ----------------

    fn handle_midi_message(&mut self, msg: MidiInMessage) {
        let Some(ev) = MidiEvent::parse(&msg.bytes) else {
            self.log_midi(&msg.profile_id, "IN", format!("raw {}", hex_bytes(&msg.bytes)));
            return;
        };
        self.log_midi(&msg.profile_id, "IN", ev.describe());
        if let Some(dev) = self.devices.get_mut(&msg.profile_id) {
            dev.last_midi_text = Some(ev.describe());
        }
        if let Some(out) = self.passthru_out.as_mut() {
            let _ = out.send(&msg.bytes);
        }
        if let Some(learn) = self.learn.clone() {
            if learn.profile_id == msg.profile_id {
                self.finish_learn(&learn, &ev);
                return;
            }
        }
        let profile = match self.devices.get(&msg.profile_id) {
            Some(d) => d.profile.clone(),
            None => return,
        };
        let matches: Vec<(String, ControlConfig)> = profile
            .controls
            .iter()
            .filter(|(_, c)| control_matches(c, &ev))
            .map(|(id, c)| (id.clone(), c.clone()))
            .collect();
        for (cid, c) in matches {
            match c.kind.as_str() {
                KIND_FADER => self.handle_fader(&msg.profile_id, &cid, &c, &ev),
                KIND_BUTTON => self.handle_button(&msg.profile_id, &cid, &c, &ev),
                _ => {}
            }
        }
    }

    fn handle_fader(&mut self, profile_id: &str, cid: &str, c: &ControlConfig, ev: &MidiEvent) {
        if c.delta.is_none() {
            self.update_auto_fader(profile_id, cid, c, ev.value);
        }
        let fraction = self.compute_fraction(profile_id, cid, c, ev);
        if let Some(dev) = self.devices.get_mut(profile_id) {
            dev.control_fraction.insert(cid.to_string(), fraction);
            dev.last_raw.insert(cid.to_string(), ev.value);
            dev.control_values.insert(cid.to_string(), ev.value);
        }
        self.snapshot_dirty = true;
        let profile = match self.devices.get(profile_id) {
            Some(d) => d.profile.clone(),
            None => return,
        };
        for (gid, g) in &profile.groups {
            if g.faders.iter().any(|c| c == cid) {
                self.apply_group_volume(profile_id, gid, fraction);
            }
        }
    }

    /// Inspect the incoming values of a plain fader and detect endless
    /// encoders: an absolute endless encoder wraps from the top to the bottom
    /// of the 0–127 range, a relative encoder repeatedly sends the same
    /// up/down marker values.
    fn update_auto_fader(&mut self, profile_id: &str, cid: &str, c: &ControlConfig, raw: u16) {
        let Some(dev) = self.devices.get_mut(profile_id) else { return };
        let Some(last_raw) = dev.last_raw.get(cid).copied() else {
            return;
        };
        let st = dev.auto_faders.entry(cid.to_string()).or_default();
        let before = st.mode;
        auto_fader_step(st, last_raw, raw, Instant::now());
        if st.mode != before {
            match st.mode {
                AutoFaderMode::Relative => logging::info(&format!(
                    "Auto-detected relative encoder on \"{}\": up value {}, down value {}",
                    c.name, st.up, st.down
                )),
                AutoFaderMode::Endless => logging::info(&format!(
                    "Auto-detected endless encoder (0-127 position) on \"{}\": using relative movement",
                    c.name
                )),
                AutoFaderMode::Absolute => {}
            }
        }
    }

    fn compute_fraction(&self, profile_id: &str, cid: &str, c: &ControlConfig, ev: &MidiEvent) -> f32 {
        let raw = ev.value as i32;
        let prev = self
            .devices
            .get(profile_id)
            .and_then(|d| d.control_fraction.get(cid).copied());
        let last_raw = self
            .devices
            .get(profile_id)
            .and_then(|d| d.last_raw.get(cid).copied())
            .map(|v| v as i32);

        if let Some(delta) = &c.delta {
            return delta_fraction(prev.unwrap_or(0.5), raw, last_raw, delta);
        }

        // Plain fader – an endless encoder may have been auto-detected at runtime.
        if let Some(dev) = self.devices.get(profile_id) {
            if let Some(st) = dev.auto_faders.get(cid) {
                match st.mode {
                    AutoFaderMode::Endless => {
                        let prev = prev.unwrap_or(raw as f32 / 127.0);
                        let diff = last_raw.map(|l| signed_diff_7bit(raw, l)).unwrap_or(0) as f32;
                        return (prev + diff / 127.0).clamp(0.0, 1.0);
                    }
                    AutoFaderMode::Relative => {
                        let prev = prev.unwrap_or(0.5);
                        let clicks = relative_clicks(raw, st.up as i32, st.down as i32);
                        return (prev + clicks / 127.0).clamp(0.0, 1.0);
                    }
                    AutoFaderMode::Absolute => {}
                }
            }
        }

        let max = match c.command_str() {
            "pitch" | "position" => 16256.0f32,
            _ => 127.0f32,
        };
        (ev.value as f32 / max).clamp(0.0, 1.0)
    }

    fn handle_button(&mut self, profile_id: &str, cid: &str, c: &ControlConfig, ev: &MidiEvent) {
        let push = c.push_value.unwrap_or(1).max(1);
        let pressed = ev.value >= push;
        // Edge detection: only act on the release → press transition.
        let was_down = self
            .devices
            .get(profile_id)
            .and_then(|d| d.button_down.get(cid).copied())
            .unwrap_or(false);
        if let Some(dev) = self.devices.get_mut(profile_id) {
            dev.button_down.insert(cid.to_string(), pressed);
            dev.control_values.insert(cid.to_string(), ev.value);
        }
        self.snapshot_dirty = true;
        if !pressed || was_down {
            return;
        }
        let profile = match self.devices.get(profile_id) {
            Some(d) => d.profile.clone(),
            None => return,
        };
        for (gid, g) in &profile.groups {
            if g.mute.iter().any(|x| x == cid) {
                self.toggle_group_mute(profile_id, gid);
            }
            if g.assign.iter().any(|x| x == cid) {
                self.toggle_group_assign(profile_id, gid);
            }
            if g.run.iter().any(|x| x == cid) {
                self.run_group(profile_id, gid);
            }
        }
        let btn = self
            .cfg
            .user
            .device
            .get(profile_id)
            .and_then(|d| d.buttons.get(cid))
            .cloned();
        if let Some(btn) = btn {
            self.run_button_action(profile_id, cid, &btn);
        }
    }

    fn run_button_action(&mut self, profile_id: &str, cid: &str, btn: &ButtonConfig) {
        let control_name = self
            .devices
            .get(profile_id)
            .and_then(|d| d.profile.controls.get(cid))
            .map(|c| c.name.clone())
            .unwrap_or_else(|| cid.to_string());
        logging::info(&format!("Button \"{}\" pressed: {}", control_name, btn.kind));
        match btn.kind.as_str() {
            "Media: Play" | "Media: Pause" => actions::media_play_pause(),
            "Media: Stop" => actions::media_stop(),
            "Media: Next" => actions::media_next(),
            "Media: Previous" => actions::media_previous(),
            "Run file" => {
                if let Some(path) = btn.data_str("path") {
                    if let Err(e) = actions::run_file(path) {
                        let _ = self.tx_event.send(EngineEvent::Toast {
                            error: true,
                            message: format!("Failed to run \"{path}\": {e}"),
                        });
                    }
                }
            }
            "Set default output device" => {
                let ids = device_ids_from_data(&btn.data);
                self.apply_default_device_button(DeviceFlow::Render, &ids);
            }
            "Set default input device" => {
                let ids = device_ids_from_data(&btn.data);
                self.apply_default_device_button(DeviceFlow::Capture, &ids);
            }
            "Send key combination" => {
                let code = btn.data.get("keyCode").and_then(|v| v.as_u64()).unwrap_or(0) as u16;
                let ctrl = btn.data.get("ctrlKey").and_then(|v| v.as_bool()).unwrap_or(false);
                let shift = btn.data.get("shiftKey").and_then(|v| v.as_bool()).unwrap_or(false);
                let alt = btn.data.get("altKey").and_then(|v| v.as_bool()).unwrap_or(false);
                if let Err(e) = actions::send_key_combination(code, ctrl, shift, alt) {
                    let _ = self.tx_event.send(EngineEvent::Toast {
                        error: true,
                        message: format!("Failed to send key combination: {e}"),
                    });
                }
            }
            other => {
                logging::warn(&format!("Unknown button type: {other}"));
            }
        }
    }

    fn apply_default_device_button(&mut self, flow: DeviceFlow, ids: &[String]) {
        if ids.is_empty() {
            return;
        }
        let current = self.audio.default_device_id(flow).map(|s| s.to_string());
        let available: Vec<String> = ids
            .iter()
            .filter(|id| self.audio.device_info(id).is_some())
            .cloned()
            .collect();
        if available.is_empty() {
            let _ = self.tx_event.send(EngineEvent::Toast {
                error: true,
                message: "None of the assigned devices are connected".into(),
            });
            return;
        }
        let next = match &current {
            Some(cur) => match available.iter().position(|id| id == cur) {
                Some(i) => available[(i + 1) % available.len()].clone(),
                None => available[0].clone(),
            },
            None => available[0].clone(),
        };
        let _ = self.set_default_device(flow, &next);
    }

    // ---------------- MIDI learn ----------------

    fn start_learn(&mut self, profile_id: String, control_id: String, target: LearnTarget) {
        self.learn = Some(LearnState {
            profile_id,
            control_id,
            target,
            started: Instant::now(),
        });
        logging::info("MIDI learn started");
    }

    fn finish_learn(&mut self, learn: &LearnState, ev: &MidiEvent) {
        self.learn = None;
        let Some(profile) = self.cfg.custom_profiles.get_mut(&learn.profile_id) else { return };
        let Some(control) = profile.controls.get_mut(&learn.control_id) else { return };
        match learn.target {
            LearnTarget::All => {
                control.command = Some(ev.command.config_name().to_string());
                control.channel = Some(ev.channel);
                if ev.command.uses_number() {
                    control.control = Some(ev.number);
                } else {
                    control.control = None;
                }
            }
            LearnTarget::DeltaUp => {
                control.delta.get_or_insert_with(Default::default).up = Some(ev.value.min(127) as u16);
            }
            LearnTarget::DeltaDown => {
                control.delta.get_or_insert_with(Default::default).down = Some(ev.value.min(127) as u16);
            }
        }
        let _ = self.cfg.save_profile(&learn.profile_id);
        self.bump_config();
        self.reload_profile_if_active(&learn.profile_id);
        logging::info(&format!("MIDI learn captured: {}", ev.describe()));
        let _ = self.tx_event.send(EngineEvent::Toast {
            error: false,
            message: format!("Learned: {}", ev.describe()),
        });
        self.snapshot_dirty = true;
    }

    // ---------------- path following ----------------

    fn follow_paths(&mut self) {
        if !self.cfg.user.settings.path_follow {
            return;
        }
        let sessions = self.audio.sessions();
        let mut changed = false;
        for (_profile_id, dev_cfg) in self.cfg.user.device.iter_mut() {
            for (_group_id, assignments) in dev_cfg.groups.iter_mut() {
                // De-duplicate session paths across all assignments of a group
                // (several stale entries often resolve to the same executable).
                let mut seen_before_this: HashSet<String> = HashSet::new();
                for a in assignments.iter_mut() {
                    if a.kind != "session" {
                        continue;
                    }
                    let Some(paths) = a.paths.as_mut() else { continue };
                    let any_live = paths.iter().any(|p| sessions.iter().any(|s| path_matches(s, p)));
                    if !any_live && !paths.is_empty() {
                        // Re-bind the first stale path that matches a live session.
                        if let Some((idx, new_path)) = find_rebind(paths, &sessions) {
                            logging::info(&format!("Path follow: {} -> {}", paths[idx], new_path));
                            paths[idx] = new_path;
                            changed = true;
                        }
                        // Collapse duplicates inside this assignment.
                        let before = paths.len();
                        let mut seen: HashSet<String> = HashSet::new();
                        paths.retain(|p| seen.insert(crate::config::path_key(p)));
                        if paths.len() != before {
                            changed = true;
                        }
                    }
                    // Remove paths that were already listed in an earlier assignment.
                    let before = paths.len();
                    paths.retain(|p| {
                        let k = crate::config::path_key(p);
                        if seen_before_this.contains(&k) {
                            false
                        } else {
                            seen_before_this.insert(k);
                            true
                        }
                    });
                    if paths.len() != before {
                        changed = true;
                    }
                }
                // Drop session assignments that no longer reference any path.
                let before = assignments.len();
                assignments.retain(|a| {
                    !(a.kind == "session"
                        && a.id.is_none()
                        && a.paths.as_ref().map(|p| p.is_empty()).unwrap_or(true))
                });
                if assignments.len() != before {
                    changed = true;
                }
            }
        }
        if changed {
            let _ = self.cfg.save_user();
            self.bump_config();
        }
    }

    // ---------------- audio refresh & snapshot ----------------

    fn refresh_audio(&mut self) {
        let devices_changed = self.audio.refresh_devices();
        let sessions_changed = self.audio.refresh_sessions();
        if devices_changed || sessions_changed {
            self.update_indicators(None, false);
        }
    }

    /// Sample peak meters and apply fast-attack / smooth-release smoothing.
    fn refresh_peaks(&mut self) {
        let dt = self.last_peak_refresh.elapsed().as_secs_f32().max(0.001);
        self.last_peak_refresh = Instant::now();
        let decay = 0.5f32.powf(dt / PEAK_HALF_LIFE_SECS);
        self.audio.refresh_session_peaks();
        self.audio.refresh_device_peaks();

        let mut new_sessions: HashMap<String, f32> = HashMap::new();
        for s in self.audio.sessions() {
            let prev = self
                .smoothed_session_peaks
                .get(&s.instance_id)
                .copied()
                .unwrap_or(0.0)
                * decay;
            new_sessions.insert(s.instance_id.clone(), s.peak.max(prev));
        }
        self.smoothed_session_peaks = new_sessions;

        let mut new_devices: HashMap<String, f32> = HashMap::new();
        for d in self.audio.devices() {
            let prev = self.smoothed_device_peaks.get(&d.id).copied().unwrap_or(0.0) * decay;
            new_devices.insert(d.id.clone(), d.peak.max(prev));
        }
        self.smoothed_device_peaks = new_devices;
    }

    fn build_snapshot(&mut self) -> Snapshot {
        let mut raw_sessions = self.audio.sessions();
        for s in raw_sessions.iter_mut() {
            if let Some(smoothed) = self.smoothed_session_peaks.get(&s.instance_id) {
                s.peak = *smoothed;
            }
        }
        let sessions = dedupe_sessions(raw_sessions);
        let mut devices = self.audio.devices();
        for d in devices.iter_mut() {
            if let Some(smoothed) = self.smoothed_device_peaks.get(&d.id) {
                d.peak = *smoothed;
            }
        }
        let mut active = BTreeMap::new();
        for (pid, dev) in &self.devices {
            let groups = dev
                .profile
                .groups
                .iter()
                .map(|(gid, g)| {
                    let with_peak = self.live_ui || !g.meters.is_empty();
                    self.group_state_for(pid, gid, &g.name, with_peak)
                })
                .collect();
            active.insert(
                pid.clone(),
                ActiveProfileInfo {
                    profile_id: pid.clone(),
                    name: dev.profile.name.clone(),
                    input: dev.profile.input.clone(),
                    output: dev.profile.output.clone(),
                    inputs: dev.midi.input_names(),
                    connected: true,
                    error: None,
                    groups,
                    last_midi: dev.last_midi_text.clone(),
                    values: dev.control_values.clone(),
                },
            );
        }
        Snapshot {
            config: self.config_arc.clone(),
            sessions,
            devices,
            default_render: self.audio.default_render.clone(),
            default_capture: self.audio.default_capture.clone(),
            midi_ports: self.midi_ports.clone(),
            active,
            midi_log: self.midi_log.clone(),
            learn: self.learn.clone(),
            osd: self.osd.clone(),
            audio_error: None,
            config_rev: self.config_rev,
        }
    }

    fn publish(&mut self) {
        let snap = self.build_snapshot();
        *self.snapshot.write() = snap;
    }

    // ---------------- command handling ----------------

    fn handle_command(&mut self, cmd: EngineCmd) {
        match cmd {
            EngineCmd::LoadProfile(id) => {
                if let Err(e) = self.load_profile(&id) {
                    logging::error(&format!("Failed to load profile {id}: {e}"));
                    let _ = self.tx_event.send(EngineEvent::Toast { error: true, message: e });
                }
            }
            EngineCmd::UnloadProfile(id) => self.unload_profile(&id),
            EngineCmd::SaveProfile { id, profile } => {
                let mut p = profile;
                p.preset = false;
                self.cfg.custom_profiles.insert(id.clone(), p.clone());
                match self.cfg.save_profile(&id) {
                    Ok(()) => {
                        // Buttons that are now used by a group are no longer generic action buttons.
                        if let Some(dev) = self.cfg.user.device.get_mut(&id) {
                            let before = dev.buttons.len();
                            dev.buttons.retain(|cid, _| !p.control_in_use(cid));
                            if dev.buttons.len() != before {
                                let _ = self.cfg.save_user();
                            }
                        }
                        self.bump_config();
                        self.reload_profile_if_active(&id);
                    }
                    Err(e) => {
                        logging::error(&format!("Failed to save profile {id}: {e}"));
                        let _ = self.tx_event.send(EngineEvent::Toast {
                            error: true,
                            message: format!("Failed to save profile: {e}"),
                        });
                    }
                }
            }
            EngineCmd::CreateProfile => {
                let id = self.cfg.create_profile();
                let _ = self.cfg.save_user();
                self.bump_config();
                let _ = self.tx_event.send(EngineEvent::ProfileCreated(id));
            }
            EngineCmd::DuplicateProfile(source) => {
                if let Some(id) = self.cfg.duplicate_profile(&source) {
                    self.bump_config();
                    let _ = self.tx_event.send(EngineEvent::ProfileCreated(id));
                }
            }
            EngineCmd::DeleteProfile(id) => {
                if self.devices.contains_key(&id) {
                    self.devices.remove(&id);
                }
                match self.cfg.delete_profile(&id) {
                    Ok(()) => self.bump_config(),
                    Err(e) => {
                        let _ = self.tx_event.send(EngineEvent::Toast { error: true, message: e });
                    }
                }
            }
            EngineCmd::AssignGroup { profile_id, group_id, assignment } => {
                self.add_assignment(&profile_id, &group_id, assignment);
                self.update_indicators(Some(&profile_id), false);
            }
            EngineCmd::UnassignGroup { profile_id, group_id, key } => {
                if let Some(dev) = self.cfg.user.device.get_mut(&profile_id) {
                    if let Some(list) = dev.groups.get_mut(&group_id) {
                        let before = list.len();
                        list.retain(|a| a.key() != key);
                        if list.len() != before {
                            let _ = self.cfg.save_user();
                            self.bump_config();
                        }
                    }
                }
                self.update_indicators(Some(&profile_id), false);
            }
            EngineCmd::ClearGroupAssignments { profile_id, group_id } => {
                self.clear_group_assignments(&profile_id, &group_id);
                self.update_indicators(Some(&profile_id), false);
            }
            EngineCmd::AssignButton { profile_id, control_id, button } => {
                let dev = self.cfg.user.device.entry(profile_id).or_default();
                match button {
                    Some(b) => {
                        dev.buttons.insert(control_id, b);
                    }
                    None => {
                        dev.buttons.remove(&control_id);
                    }
                }
                let _ = self.cfg.save_user();
                self.bump_config();
            }
            EngineCmd::UpdateSettings(settings) => {
                let old_start = self.cfg.user.settings.start_on_boot;
                self.cfg.user.settings = *settings;
                let _ = self.cfg.save_user();
                self.bump_config();
                if old_start != self.cfg.user.settings.start_on_boot {
                    if let Ok(exe) = std::env::current_exe() {
                        if let Err(e) = crate::autostart::set_enabled(self.cfg.user.settings.start_on_boot, &exe) {
                            logging::error(&format!("Autostart update failed: {e}"));
                        }
                    }
                }
                self.update_indicators(None, true);
                // Re-evaluate controller auto-loading immediately.
                self.last_port_refresh = Instant::now() - Duration::from_secs(10);
            }
            EngineCmd::SetPassthru(device) => {
                self.cfg.user.active_passthru_device = device.clone();
                let _ = self.cfg.save_user();
                self.bump_config();
                self.passthru_out = match device {
                    Some(name) if !name.is_empty() => match crate::midi::open_output(&name) {
                        Ok(c) => Some(c),
                        Err(e) => {
                            logging::error(&format!("Failed to open passthru device \"{name}\": {e}"));
                            let _ = self.tx_event.send(EngineEvent::Toast { error: true, message: e });
                            None
                        }
                    },
                    _ => None,
                };
            }
            EngineCmd::SetSessionVolume { path, volume } => {
                self.audio.set_session_volume(&path, volume);
            }
            EngineCmd::SetSessionMute { path, mute } => {
                self.audio.set_session_mute(&path, mute);
            }
            EngineCmd::SetDeviceVolume { id, volume } => {
                self.audio.set_device_volume(&id, volume);
            }
            EngineCmd::SetDeviceMute { id, mute } => {
                self.audio.set_device_mute(&id, mute);
            }
            EngineCmd::SetDefaultDevice { flow, id } => {
                let _ = self.set_default_device(flow, &id);
            }
            EngineCmd::StartLearn { profile_id, control_id, target } => {
                self.start_learn(profile_id, control_id, target);
            }
            EngineCmd::CancelLearn => {
                self.learn = None;
            }
            EngineCmd::SendTestOutput { profile_id, control, value } => {
                if let Some(cmd) = MidiCommand::from_config_name(control.command_str()) {
                    if let Some(bytes) =
                        encode_message(cmd, control.channel_0(), control.control.unwrap_or(0), value)
                    {
                        if let Some(dev) = self.devices.get_mut(&profile_id) {
                            let _ = dev.midi.send(&bytes);
                        }
                        let text = format!("test {} -> {}", control.name, hex_bytes(&bytes));
                        self.log_midi(&profile_id, "OUT", text);
                    }
                }
            }
            EngineCmd::SendKeyCombination { key_code, ctrl, shift, alt } => {
                let _ = actions::send_key_combination(key_code, ctrl, shift, alt);
            }
            EngineCmd::RefreshMidiPorts => {
                self.midi_ports = crate::midi::list_ports();
                self.reconnect_devices();
            }
            EngineCmd::SetLiveUi(v) => {
                if self.live_ui != v {
                    self.live_ui = v;
                }
            }
            EngineCmd::Quit => {
                self.quit = true;
                let _ = self.tx_event.send(EngineEvent::QuitRequested);
            }
        }
    }

    fn tick(&mut self) {
        let now = Instant::now();
        #[cfg(debug_assertions)]
        self.poll_test_input();

        // Only activate WASAPI peak meters when they are actually displayed.
        let meters_needed = self.live_ui
            || self
                .devices
                .values()
                .any(|d| d.profile.groups.values().any(|g| !g.meters.is_empty()));
        if meters_needed != self.audio.meters_enabled() {
            self.audio.set_meters_enabled(meters_needed);
            self.last_audio_refresh = now - Duration::from_secs(1); // force refresh
        }

        let audio_interval = if self.live_ui {
            Duration::from_millis(350)
        } else if self.devices.is_empty() {
            Duration::from_millis(2000)
        } else {
            Duration::from_millis(1000)
        };
        if now.duration_since(self.last_audio_refresh) >= audio_interval {
            self.last_audio_refresh = now;
            self.focus_exe = actions::foreground_exe();
            self.refresh_audio();
            self.follow_paths();
        }

        // Smooth peak meters at ~60 Hz while something displays them.
        if meters_needed && now.duration_since(self.last_peak_refresh) >= PEAK_INTERVAL {
            self.refresh_peaks();
            // Keep meter indicators updated too.
            if self.live_ui || self.osd_active() {
                self.snapshot_dirty = true;
            }
        }

        if now.duration_since(self.last_port_refresh) >= Duration::from_secs(2) {
            self.last_port_refresh = now;
            let ports = crate::midi::list_ports();
            if ports != self.midi_ports {
                self.midi_ports = ports;
            }
            self.reconnect_devices();
        }

        let heartbeat_on = self.cfg.user.settings.update_heartbeat;
        if heartbeat_on && now.duration_since(self.last_heartbeat) >= HEARTBEAT_INTERVAL {
            self.last_heartbeat = now;
            self.update_indicators(None, true);
        }
        if heartbeat_on && now.duration_since(self.last_sysex) >= SYSEX_HEARTBEAT_INTERVAL {
            self.last_sysex = now;
            let ids: Vec<String> = self.devices.keys().cloned().collect();
            for pid in ids {
                if let Some(dev) = self.devices.get_mut(&pid) {
                    if dev.midi.has_output() {
                        let _ = dev.midi.send(&HEARTBEAT_SYSEX);
                    }
                }
            }
        }
    }

    fn reconnect_devices(&mut self) {
        let ports = self.midi_ports.clone();
        let ids: Vec<String> = self.devices.keys().cloned().collect();
        for id in ids {
            let Some(profile) = self.devices.get(&id).map(|d| d.profile.clone()) else { continue };
            let mut primary_lost = false;
            for input in profile.all_inputs() {
                if !ports.inputs.iter().any(|p| p == &input) {
                    if let Some(dev) = self.devices.get_mut(&id) {
                        dev.midi.close_input(&input);
                    }
                    if input == profile.input {
                        primary_lost = true;
                    }
                }
            }
            if primary_lost {
                logging::warn(&format!(
                    "MIDI input \"{}\" disappeared; profile \"{}\" is waiting for it to reconnect",
                    profile.input, profile.name
                ));
                self.devices.remove(&id);
                continue;
            }
            if let Some(dev) = self.devices.get_mut(&id) {
                for input in profile.all_inputs() {
                    if !dev.midi.has_input(&input) && ports.inputs.iter().any(|p| p == &input) {
                        if let Err(e) = dev.midi.open_input(&id, &input, self.tx_midi.clone()) {
                            logging::warn(&format!("Reconnect of input \"{input}\" failed: {e}"));
                        }
                    }
                }
                if !profile.output.trim().is_empty()
                    && !dev.midi.has_output()
                    && ports.outputs.iter().any(|p| p == &profile.output)
                {
                    let _ = dev.midi.open_output(&profile.output);
                }
            }
        }

        // (Re)load profiles: those marked active, or – when auto-load is on –
        // any profile whose MIDI controller is connected and that was not
        // explicitly unloaded.
        let auto = self.cfg.user.settings.auto_load_controllers;
        let profile_ids: Vec<String> = self.cfg.custom_profiles.keys().cloned().collect();
        for id in profile_ids {
            if self.devices.contains_key(&id) {
                continue;
            }
            let flag = self.cfg.user.active_midi_devices.get(&id).copied();
            if flag == Some(false) {
                continue; // explicitly unloaded by the user
            }
            if flag != Some(true) && !auto {
                continue;
            }
            let Some(profile) = self.cfg.profile(&id).cloned() else { continue };
            if profile.input.trim().is_empty() {
                continue;
            }
            if !ports.inputs.iter().any(|p| p == &profile.input) {
                continue;
            }
            if let Err(e) = self.load_profile(&id) {
                if self.reconnect_logged.insert(id.clone()) {
                    logging::warn(&format!(
                        "Profile \"{}\" is waiting for MIDI input \"{}\": {e}",
                        profile.name, profile.input
                    ));
                }
            }
        }
    }

    /// Profiles that still carry the generic "New profile" name are named after
    /// their MIDI controller (controller presets).
    fn migrate_profile_names(&mut self) {
        let mut changed_ids: Vec<String> = Vec::new();
        for (id, p) in self.cfg.custom_profiles.iter_mut() {
            if (p.name.trim().is_empty() || p.name == "New profile") && !p.input.trim().is_empty() {
                let new_name = crate::config::controller_name(&p.input);
                logging::info(&format!("Naming profile {} after its controller: \"{}\"", id, new_name));
                p.name = new_name;
                changed_ids.push(id.clone());
            }
        }
        for id in changed_ids {
            let _ = self.cfg.save_profile(&id);
            self.bump_config();
        }
    }

    fn run(mut self) {
        logging::info(&format!("Engine thread started (os thread id {})", current_thread_id()));
        self.migrate_profile_names();
        if let Some(name) = self.cfg.user.active_passthru_device.clone() {
            if !name.is_empty() {
                if let Ok(c) = crate::midi::open_output(&name) {
                    self.passthru_out = Some(c);
                }
            }
        }
        self.reconnect_devices();
        self.publish();

        #[derive(Clone)]
        enum Wake {
            Cmd(EngineCmd),
            Midi(MidiInMessage),
        }

        while !self.quit {
            loop {
                match self.rx_cmd.try_recv() {
                    Ok(cmd) => self.handle_command(cmd),
                    Err(_) => break,
                }
            }
            loop {
                match self.rx_midi.try_recv() {
                    Ok(msg) => self.handle_midi_message(msg),
                    Err(_) => break,
                }
            }
            self.tick();
            if self.snapshot_dirty
                || self.live_ui
                || self.last_publish.elapsed() >= Duration::from_millis(250)
            {
                self.snapshot_dirty = false;
                self.last_publish = Instant::now();
                self.publish();
            }
            let wake: Option<Wake> = crossbeam_channel::select! {
                recv(self.rx_cmd) -> msg => msg.ok().map(Wake::Cmd),
                recv(self.rx_midi) -> msg => msg.ok().map(Wake::Midi),
                default(Duration::from_millis(4)) => None,
            };
            match wake {
                Some(Wake::Cmd(c)) => self.handle_command(c),
                Some(Wake::Midi(m)) => self.handle_midi_message(m),
                None => {}
            }
        }
        logging::info("Engine stopped");
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

pub fn current_thread_id() -> u32 {
    use windows::Win32::System::Threading::GetCurrentThreadId;
    unsafe { GetCurrentThreadId() }
}

/// Debug builds only: inject raw MIDI messages from a file for automated
/// end-to-end tests. Each line is `<profile_id> <hex byte> <hex byte> …`.
#[cfg(debug_assertions)]
impl Engine {
    fn poll_test_input(&mut self) {
        if let Some(path) = self.test_input.clone() {
            if let Ok(text) = std::fs::read_to_string(&path) {
                if !text.trim().is_empty() {
                    let _ = std::fs::write(&path, "");
                    for line in text.lines() {
                        let mut it = line.split_whitespace();
                        if let Some(pid) = it.next() {
                            let bytes: Vec<u8> = it
                                .filter_map(|b| u8::from_str_radix(b.trim_start_matches("0x"), 16).ok())
                                .collect();
                            if !bytes.is_empty() {
                                self.handle_midi_message(MidiInMessage {
                                    profile_id: pid.to_string(),
                                    bytes,
                                });
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Hooks used by the `--selftest` command (and tests).
impl Engine {
    pub(crate) fn new_for_test(
        cfg: ConfigStore,
        audio: AudioSystem,
        tx_midi: Sender<MidiInMessage>,
        rx_midi: Receiver<MidiInMessage>,
        rx_cmd: Receiver<EngineCmd>,
        tx_event: Sender<EngineEvent>,
        snapshot: Arc<RwLock<Snapshot>>,
    ) -> Self {
        Self::new(cfg, audio, tx_midi, rx_midi, rx_cmd, tx_event, snapshot)
    }

    pub(crate) fn test_insert_device(&mut self, profile_id: &str, profile: Profile) {
        self.devices.insert(
            profile_id.to_string(),
            ActiveDevice {
                profile,
                midi: MidiDevice::detached(),
                control_fraction: HashMap::new(),
                group_fraction: HashMap::new(),
                last_raw: HashMap::new(),
                auto_faders: HashMap::new(),
                indicator_last: HashMap::new(),
                button_down: HashMap::new(),
                control_values: HashMap::new(),
                last_midi_text: None,
            },
        );
    }

    pub(crate) fn test_midi(&mut self, profile_id: &str, bytes: &[u8]) {
        self.handle_midi_message(MidiInMessage {
            profile_id: profile_id.to_string(),
            bytes: bytes.to_vec(),
        });
    }

    pub(crate) fn test_session_volume(&self, exe: &str) -> Option<f32> {
        self.audio.volume_for_paths(&[exe.to_string()]).map(|(v, _)| v)
    }

    pub(crate) fn test_session_mute(&self, exe: &str) -> Option<bool> {
        self.audio.volume_for_paths(&[exe.to_string()]).map(|(_, m)| m)
    }

    pub(crate) fn test_set_curve(&mut self, logarithmic: bool, curve: f64) {
        self.cfg.user.settings.logarithmic = logarithmic;
        self.cfg.user.settings.logarithmic_curve = curve;
        self.config_arc = Arc::new(self.cfg.clone());
    }

    pub(crate) fn test_audio_set_volume(&mut self, exe: &str, volume: f32) {
        self.audio.set_session_volume(exe, volume);
    }

    pub(crate) fn test_audio_set_mute(&mut self, exe: &str, mute: bool) {
        self.audio.set_session_mute(exe, mute);
    }

    pub(crate) fn test_set_default(&mut self, id: &str) -> Result<(), String> {
        let r = self.audio.set_default_device(id);
        let _ = self.audio.refresh_devices();
        r
    }

    pub(crate) fn test_default_render(&self) -> Option<String> {
        self.audio.default_device_id(DeviceFlow::Render).map(|s| s.to_string())
    }
}

pub fn control_matches(control: &ControlConfig, ev: &MidiEvent) -> bool {
    if control.kind == KIND_INDICATOR {
        return false;
    }
    let cmd = match MidiCommand::from_config_name(control.command_str()) {
        Some(c) => c,
        None => return false,
    };
    if cmd != ev.command {
        return false;
    }
    if cmd.is_channel_message() && control.channel_0() != ev.channel {
        return false;
    }
    if cmd.uses_number() {
        let want = control.control.unwrap_or(0);
        if want != ev.number {
            return false;
        }
    }
    true
}

pub fn circular_distance_7bit(a: i32, b: i32) -> i32 {
    let d = ((a - b) % 128 + 128) % 128;
    d.min(128 - d)
}

/// Signed distance from `b` to `a` in the cyclic 0..127 range, in [-64, 63].
pub fn signed_diff_7bit(a: i32, b: i32) -> i32 {
    let d = ((a - b) % 128 + 128) % 128;
    if d > 64 {
        d - 128
    } else {
        d
    }
}

/// Number of encoder clicks represented by a raw 7-bit value relative to the
/// learned "up" and "down" marker values. Positive = up, negative = down.
///
/// Works for the common relative encodings:
/// - two's complement (`up = 1`, `down = 127`): 2 → +2 … 126 → −2
/// - offset binary (`up = 1`, `down = 65`): 2 → +2 … 66 → −2
/// - marker only (encoder only sends the two values, e.g. 1 and 65) → ±1
pub fn relative_clicks(raw: i32, up: i32, down: i32) -> f32 {
    if raw == up {
        return 1.0;
    }
    if raw == down {
        return -1.0;
    }
    // 0 is "no movement" on many encoders; 64 is the centre of the offset-binary range.
    if raw == 0 || (raw == 64 && up != 64 && down != 64) {
        return 0.0;
    }
    let du = circular_distance_7bit(raw, up);
    let dd = circular_distance_7bit(raw, down);
    if du <= dd {
        (du as f32) + 1.0
    } else {
        -((dd as f32) + 1.0)
    }
}

/// Apply a delta (relative / endless) encoder message to the previous fader
/// fraction. `steps` = total steps across the full 0..100% range (default 127).
pub fn delta_fraction(
    prev: f32,
    raw: i32,
    last_raw: Option<i32>,
    delta: &crate::config::DeltaConfig,
) -> f32 {
    let total_steps = delta.steps.unwrap_or(127).clamp(1, 1000) as f32;
    let up_dir = delta.up_direction.as_deref() != Some("down");
    let down_dir = delta.down_direction.as_deref() != Some("up");
    let mode = delta.mode.as_deref().unwrap_or("relative");
    let clicks: f32 = if mode == "absolute" {
        // Endless encoder sending an absolute 0..127 position: use the movement.
        match last_raw {
            Some(last) => signed_diff_7bit(raw, last) as f32,
            None => 0.0,
        }
    } else {
        let up = delta.up.unwrap_or(1) as i32;
        let down = delta.down.unwrap_or(65) as i32;
        relative_clicks(raw, up, down)
    };
    let signed = if clicks >= 0.0 {
        if up_dir {
            clicks
        } else {
            -clicks
        }
    } else if down_dir {
        clicks
    } else {
        -clicks
    };
    (prev + signed / total_steps).clamp(0.0, 1.0)
}

/// Update the automatic encoder detection state of a plain fader.
fn auto_fader_step(st: &mut AutoFaderState, last_raw: u16, raw: u16, now: Instant) {
    if st.mode != AutoFaderMode::Absolute {
        return;
    }
    let l = last_raw as i32;
    let r = raw as i32;
    // Wrap-around: jumped from the top to the bottom of the range or vice versa.
    if (l >= 96 && r <= 31) || (l <= 31 && r >= 96) {
        st.wraps.push(now);
    }
    st.history.push(raw);
    if st.history.len() > 10 {
        let excess = st.history.len() - 10;
        st.history.drain(0..excess);
    }
    st.wraps
        .retain(|t| now.saturating_duration_since(*t) <= Duration::from_secs(30));

    // Relative marker encoder: a tiny set of repeated values far apart
    // (e.g. 1 and 65, or 1 and 127).
    if st.history.len() >= 6 {
        let mut distinct: Vec<u16> = st.history.clone();
        distinct.sort_unstable();
        distinct.dedup();
        let lo = distinct[0];
        let hi = *distinct.last().unwrap();
        if distinct.len() <= 3 && hi.saturating_sub(lo) >= 32 {
            let lo_n = st.history.iter().filter(|v| **v == lo).count();
            let hi_n = st.history.iter().filter(|v| **v == hi).count();
            if lo_n >= 2 && hi_n >= 2 {
                st.mode = AutoFaderMode::Relative;
                st.up = lo;
                st.down = hi;
                return;
            }
        }
    }
    if st.wraps.len() >= 2 {
        st.mode = AutoFaderMode::Endless;
    }
}

pub fn hex_bytes(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{:02X}", b)).collect::<Vec<_>>().join(" ")
}

fn short_name(path: &str) -> String {
    std::path::Path::new(path)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_string())
}

fn path_matches(session: &SessionInfo, path: &str) -> bool {
    session
        .exe
        .as_ref()
        .map(|e| crate::config::path_key(e) == crate::config::path_key(path))
        .unwrap_or(false)
}

/// Find a stale path in `paths` that can be re-bound to a live session.
pub fn find_rebind(paths: &[String], sessions: &[SessionInfo]) -> Option<(usize, String)> {
    // 1) Normalised path key (ignores version-like path segments).
    for (i, stale) in paths.iter().enumerate() {
        let nk = crate::config::normalised_path_key(stale);
        for s in sessions {
            if let Some(exe) = &s.exe {
                if crate::config::normalised_path_key(exe) == nk
                    && !paths.iter().any(|p| crate::config::path_key(p) == crate::config::path_key(exe))
                {
                    return Some((i, exe.clone()));
                }
            }
        }
    }
    // 2) Same executable file name, single candidate.
    for (i, stale) in paths.iter().enumerate() {
        let fname = std::path::Path::new(stale)
            .file_name()
            .map(|s| s.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if fname.is_empty() {
            continue;
        }
        let mut candidates: Vec<String> = Vec::new();
        for s in sessions {
            if let Some(exe) = &s.exe {
                if std::path::Path::new(exe)
                    .file_name()
                    .map(|n| n.to_string_lossy().to_lowercase() == fname)
                    .unwrap_or(false)
                    && !paths.iter().any(|p| crate::config::path_key(p) == crate::config::path_key(exe))
                    && !candidates.contains(exe)
                {
                    candidates.push(exe.clone());
                }
            }
        }
        if candidates.len() == 1 {
            return Some((i, candidates.remove(0)));
        }
    }
    None
}

/// Merge sessions that belong to the same executable (multiple processes /
/// endpoints) into one display entry.
pub fn dedupe_sessions(sessions: Vec<SessionInfo>) -> Vec<SessionInfo> {
    let mut out: Vec<SessionInfo> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    for s in sessions {
        let key = match &s.exe {
            Some(p) => format!("exe:{}", crate::config::path_key(p)),
            None => format!(
                "sys:{}",
                if s.is_system {
                    "system"
                } else {
                    s.instance_id.split('|').next().unwrap_or("")
                }
            ),
        };
        match index.get(&key) {
            Some(&i) => {
                let e = &mut out[i];
                e.peak = e.peak.max(s.peak);
                e.is_active = e.is_active || s.is_active;
                e.mute = e.mute || s.mute;
            }
            None => {
                index.insert(key, out.len());
                out.push(s);
            }
        }
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

fn device_ids_from_data(data: &serde_json::Value) -> Vec<String> {
    data.get("deviceIds")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Public entry point
// ---------------------------------------------------------------------------

pub fn spawn_engine(cfg: ConfigStore) -> EngineHandle {
    let (tx_midi, rx_midi) = crossbeam_channel::unbounded();
    let (tx_cmd, rx_cmd) = crossbeam_channel::unbounded();
    let (tx_event, rx_event) = crossbeam_channel::unbounded();
    let snapshot = Arc::new(RwLock::new(Snapshot {
        config: Arc::new(cfg.clone()),
        sessions: Vec::new(),
        devices: Vec::new(),
        default_render: None,
        default_capture: None,
        midi_ports: MidiPorts::default(),
        active: BTreeMap::new(),
        midi_log: Vec::new(),
        learn: None,
        osd: None,
        audio_error: None,
        config_rev: 0,
    }));
    let snap2 = snapshot.clone();
    std::thread::Builder::new()
        .name("midi-mixer-engine".into())
        .spawn(move || {
            let _com = ComGuard::new();
            let audio = match AudioSystem::new() {
                Ok(a) => a,
                Err(e) => {
                    logging::error(&format!("Audio init failed: {e}"));
                    let mut snap = snap2.write();
                    snap.audio_error = Some(e);
                    return;
                }
            };
            let engine = Engine::new(cfg, audio, tx_midi, rx_midi, rx_cmd, tx_event, snap2);
            engine.run();
        })
        .expect("Failed to spawn engine thread");
    EngineHandle {
        tx_cmd,
        snapshot,
        rx_event,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::SessionInfo;

    fn s(exe: &str) -> SessionInfo {
        SessionInfo {
            instance_id: format!("{}|1", exe),
            exe: Some(exe.to_string()),
            ..Default::default()
        }
    }

    #[test]
    fn rebind_matches_normalised_discord_path() {
        let paths = vec![r"C:\Users\X\AppData\Local\Discord\app-1.0.9270\Discord.exe".to_string()];
        let sessions = vec![s(r"C:\Users\X\AppData\Local\Discord\phoenix-2.0.102170\Discord.exe")];
        let (i, p) = find_rebind(&paths, &sessions).unwrap();
        assert_eq!(i, 0);
        assert_eq!(p, r"C:\Users\X\AppData\Local\Discord\phoenix-2.0.102170\Discord.exe");
    }

    #[test]
    fn rebind_does_not_cross_discord_and_canary() {
        let paths = vec![r"C:\Users\X\AppData\Local\DiscordCanary\app-1.0.1445\DiscordCanary.exe".to_string()];
        let sessions = vec![s(r"C:\Users\X\AppData\Local\Discord\phoenix-2.0.102170\Discord.exe")];
        assert!(find_rebind(&paths, &sessions).is_none());
    }

    #[test]
    fn rebind_skips_when_path_already_live() {
        let paths = vec![r"C:\A\app.exe".to_string()];
        let sessions = vec![s(r"C:\A\app.exe")];
        assert!(find_rebind(&paths, &sessions).is_none());
    }

    #[test]
    fn dedupe_merges_same_exe() {
        let list = vec![
            SessionInfo { exe: Some(r"C:\A\app.exe".into()), name: "App".into(), peak: 0.1, ..Default::default() },
            SessionInfo { exe: Some(r"c:\a\APP.exe".into()), name: "App".into(), peak: 0.5, is_active: true, ..Default::default() },
        ];
        let d = dedupe_sessions(list);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].peak, 0.5);
        assert!(d[0].is_active);
    }

    #[test]
    fn control_matching() {
        use crate::config::ControlConfig;
        let c = ControlConfig {
            kind: KIND_FADER.into(),
            command: Some("cc".into()),
            channel: Some(0),
            control: Some(32),
            ..Default::default()
        };
        let ev = MidiEvent::parse(&[0xB0, 32, 100]).unwrap();
        assert!(control_matches(&c, &ev));
        let ev2 = MidiEvent::parse(&[0xB1, 32, 100]).unwrap();
        assert!(!control_matches(&c, &ev2));
        let ev3 = MidiEvent::parse(&[0xB0, 33, 100]).unwrap();
        assert!(!control_matches(&c, &ev3));
        let mut ind = c.clone();
        ind.kind = KIND_INDICATOR.into();
        assert!(!control_matches(&ind, &ev));
    }

    #[test]
    fn volume_curve() {
        // 110/127 ^ 3 == 0.64978... (observed in the original app)
        let v = (110.0f32 / 127.0).powf(3.0);
        assert!((v - 0.6497808).abs() < 0.0005, "v={v}");
        let v111 = (111.0f32 / 127.0).powf(3.0);
        assert!((v111 - 0.6676637).abs() < 0.0005, "v={v111}");
    }

    #[test]
    fn signed_diff_and_relative_clicks() {
        assert_eq!(signed_diff_7bit(0, 127), 1);
        assert_eq!(signed_diff_7bit(127, 0), -1);
        assert_eq!(signed_diff_7bit(10, 5), 5);
        assert_eq!(signed_diff_7bit(5, 10), -5);

        // two's complement: up=1, down=127
        assert_eq!(relative_clicks(1, 1, 127), 1.0);
        assert_eq!(relative_clicks(2, 1, 127), 2.0);
        assert_eq!(relative_clicks(127, 1, 127), -1.0);
        assert_eq!(relative_clicks(126, 1, 127), -2.0);
        assert_eq!(relative_clicks(0, 1, 127), 0.0);
        assert_eq!(relative_clicks(64, 1, 127), 0.0);

        // offset binary: up=1, down=65
        assert_eq!(relative_clicks(1, 1, 65), 1.0);
        assert_eq!(relative_clicks(2, 1, 65), 2.0);
        assert_eq!(relative_clicks(65, 1, 65), -1.0);
        assert_eq!(relative_clicks(66, 1, 65), -2.0);
        assert_eq!(relative_clicks(64, 1, 65), 0.0);
    }

    #[test]
    fn delta_fraction_moves_smoothly() {
        use crate::config::DeltaConfig;
        let d = DeltaConfig {
            up: Some(1),
            down: Some(127),
            ..Default::default()
        };
        let mut v = 0.5f32;
        // turning one click "up" 10 times: +10/127
        for _ in 0..10 {
            v = delta_fraction(v, 1, None, &d);
        }
        assert!((v - (0.5 + 10.0 / 127.0)).abs() < 1e-4, "v={v}");
        // turning down 20 times: -20/127
        for _ in 0..20 {
            v = delta_fraction(v, 127, None, &d);
        }
        assert!((v - (0.5 - 10.0 / 127.0)).abs() < 1e-4, "v={v}");

        // absolute endless mode: values 10 -> 11 -> 12 = +2 steps
        let a = DeltaConfig {
            up: Some(1),
            down: Some(65),
            mode: Some("absolute".into()),
            ..Default::default()
        };
        let v1 = delta_fraction(0.5, 11, Some(10), &a);
        let v2 = delta_fraction(v1, 12, Some(11), &a);
        assert!((v2 - (0.5 + 2.0 / 127.0)).abs() < 1e-4, "v2={v2}");
        // wrap 127 -> 0 is +1
        let vw = delta_fraction(0.5, 0, Some(127), &a);
        assert!((vw - (0.5 + 1.0 / 127.0)).abs() < 1e-4, "vw={vw}");
    }

    #[test]
    fn auto_detects_absolute_endless_encoder() {
        let t0 = Instant::now();
        let mut st = AutoFaderState::default();
        let mut last = 10u16;
        for v in 11..=127u16 {
            auto_fader_step(&mut st, last, v, t0);
            last = v;
        }
        assert_eq!(st.mode, AutoFaderMode::Absolute);
        auto_fader_step(&mut st, last, 0, t0); // wrap 1: 127 -> 0
        last = 0;
        for v in 1..=127u16 {
            auto_fader_step(&mut st, last, v, t0);
            last = v;
        }
        assert_eq!(st.mode, AutoFaderMode::Absolute);
        auto_fader_step(&mut st, last, 0, t0); // wrap 2
        assert_eq!(st.mode, AutoFaderMode::Endless);
    }

    #[test]
    fn auto_detects_relative_encoder() {
        let t0 = Instant::now();
        let seq = [1u16, 65, 1, 65, 1, 65, 1];
        let mut st = AutoFaderState::default();
        for i in 1..seq.len() {
            auto_fader_step(&mut st, seq[i - 1], seq[i], t0);
        }
        assert_eq!(st.mode, AutoFaderMode::Relative);
        assert_eq!(st.up, 1);
        assert_eq!(st.down, 65);
    }

    #[test]
    fn osd_fade_in_not_restarted_by_new_events() {
        let t0 = Instant::now();
        let first = OsdMessage {
            seq: 1,
            title: "MUSIC".into(),
            volume: 0.25,
            curve: 2.0,
            mute: false,
            appeared_at: t0,
            last_event_at: t0,
        };
        // Rapid events while the OSD is visible: fade-in start is kept, countdown restarts.
        let (appeared, last) = next_osd_timing(Some(&first), t0 + std::time::Duration::from_millis(100));
        assert_eq!(appeared, t0);
        assert_eq!(last, t0 + std::time::Duration::from_millis(100));
        let (appeared2, last2) = next_osd_timing(Some(&first), t0 + std::time::Duration::from_millis(180));
        assert_eq!(appeared2, t0);
        assert_eq!(last2, t0 + std::time::Duration::from_millis(180));
        // After the OSD expired, a new event starts a fresh fade-in.
        let expired = t0 + std::time::Duration::from_millis((OSD_DURATION_SECS * 1000.0) as u64 + 50);
        let (appeared3, last3) = next_osd_timing(Some(&first), expired);
        assert_eq!(appeared3, expired);
        assert_eq!(last3, expired);
    }
}
