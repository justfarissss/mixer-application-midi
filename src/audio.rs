//! Windows audio (WASAPI) access: enumerates audio sessions and endpoints,
//! reads/writes volume & mute, reads peak meters and switches the default
//! playback/recording device.
//!
//! All COM objects live on the engine thread that owns this struct.

#![allow(non_snake_case)]

use std::collections::HashMap;
use std::ffi::c_void;

use windows::core::{Interface, Result as WinResult, PCWSTR, PWSTR};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioMeterInformation};
use windows::Win32::Media::Audio::{
    eCapture, eCommunications, eConsole, eMultimedia, eRender, IAudioSessionControl2,
    IAudioSessionEnumerator, IAudioSessionManager2, IMMDevice, IMMDeviceCollection,
    IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
};
use windows::Win32::System::Com::StructuredStorage::{
    PropVariantClear, PropVariantToStringAlloc, PROPVARIANT,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_MULTITHREADED, STGM_READ,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;

// ---------------------------------------------------------------------------
// RAII COM initialisation
// ---------------------------------------------------------------------------

/// Keeps COM initialised (MTA) for the lifetime of the engine thread.
pub struct ComGuard {
    initialised: bool,
}

impl ComGuard {
    pub fn new() -> Self {
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        Self {
            initialised: hr.is_ok(),
        }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.initialised {
            unsafe { CoUninitialize() };
        }
    }
}

// ---------------------------------------------------------------------------
// IPolicyConfig (undocumented COM interface used to change the default
// audio endpoint – the same trick used by the original MIDI Mixer Core).
// ---------------------------------------------------------------------------

#[windows::core::interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: windows::core::IUnknown {
    fn GetMixFormat(&self, pszdevicein: PCWSTR, ppformatout: *mut *mut c_void) -> windows::core::HRESULT;
    fn GetDeviceFormat(
        &self,
        pszdevicein: PCWSTR,
        bdefault: i32,
        ppformatout: *mut *mut c_void,
    ) -> windows::core::HRESULT;
    fn ResetDeviceFormat(&self, pszdevicein: PCWSTR) -> windows::core::HRESULT;
    fn SetDeviceFormat(
        &self,
        pszdevicein: PCWSTR,
        pformatdevice: *mut c_void,
        pformatformat: *mut c_void,
    ) -> windows::core::HRESULT;
    fn GetProcessingPeriod(
        &self,
        pszdevicein: PCWSTR,
        bdefault: i32,
        ppmdftperiod: *mut i64,
        ppminperiod: *mut i64,
    ) -> windows::core::HRESULT;
    fn SetProcessingPeriod(&self, pszdevicein: PCWSTR, pperiod: *mut i64) -> windows::core::HRESULT;
    fn GetShareMode(&self, pszdevicein: PCWSTR, psharemode: *mut c_void) -> windows::core::HRESULT;
    fn SetShareMode(&self, pszdevicein: PCWSTR, sharemode: *mut c_void) -> windows::core::HRESULT;
    fn GetPropertyValue(
        &self,
        pszdevicein: PCWSTR,
        key: *const windows::Win32::Foundation::PROPERTYKEY,
        pv: *mut PROPVARIANT,
    ) -> windows::core::HRESULT;
    fn SetPropertyValue(
        &self,
        pszdevicein: PCWSTR,
        key: *const windows::Win32::Foundation::PROPERTYKEY,
        pv: *const PROPVARIANT,
    ) -> windows::core::HRESULT;
    fn SetDefaultEndpoint(&self, wszdeviceid: PCWSTR, erole: i32) -> windows::core::HRESULT;
    fn SetEndpointVisibility(&self, wszdeviceid: PCWSTR, bvisible: i32) -> windows::core::HRESULT;
}

fn policy_config() -> WinResult<IPolicyConfig> {
    // CPolicyConfigClient
    let clsid = windows::core::GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
    unsafe { CoCreateInstance(&clsid, None, CLSCTX_ALL) }
}

// ---------------------------------------------------------------------------
// Plain data snapshots (Send + Sync, shared with the UI thread)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum DeviceFlow {
    #[default]
    Render,
    Capture,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SessionInfo {
    /// Unique per session instance (WASAPI instance identifier).
    pub instance_id: String,
    pub pid: u32,
    /// DOS path of the audio process, when it could be resolved.
    pub exe: Option<String>,
    pub name: String,
    pub volume: f32,
    pub mute: bool,
    pub peak: f32,
    pub is_active: bool,
    pub is_system: bool,
}

impl SessionInfo {
    /// Lower-case path key used for matching against the config.
    pub fn path_key(&self) -> Option<String> {
        self.exe.as_ref().map(|p| crate::config::path_key(p))
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeviceInfo {
    pub id: String,
    pub name: String,
    pub flow: DeviceFlow,
    pub is_default: bool,
    pub is_default_multimedia: bool,
    pub is_default_comms: bool,
    pub volume: f32,
    pub mute: bool,
    pub peak: f32,
}

// ---------------------------------------------------------------------------
// COM-backed entries kept on the engine thread
// ---------------------------------------------------------------------------

struct SessionEntry {
    info: SessionInfo,
    simple: ISimpleAudioVolume,
    meter: Option<IAudioMeterInformation>,
}

struct DeviceEntry {
    info: DeviceInfo,
    endpoint: IAudioEndpointVolume,
    meter: Option<IAudioMeterInformation>,
}

pub struct AudioSystem {
    enumerator: IMMDeviceEnumerator,
    sessions: Vec<SessionEntry>,
    devices: Vec<DeviceEntry>,
    /// Default endpoint IDs (console role).
    pub default_render: Option<String>,
    pub default_capture: Option<String>,
    default_render_multimedia: Option<String>,
    default_render_comms: Option<String>,
    last_defaults_refresh: Option<std::time::Instant>,
    meters_enabled: bool,
    /// Friendly names of devices, cached by device id.
    device_names: HashMap<String, String>,
    /// Process image path cache: pid -> (exe path, timestamp).
    process_cache: HashMap<u32, (Option<String>, std::time::Instant)>,
    /// Executable path -> display name.
    name_cache: HashMap<String, String>,
}

const DEFAULTS_REFRESH: std::time::Duration = std::time::Duration::from_secs(3);
const PROCESS_CACHE_TTL: std::time::Duration = std::time::Duration::from_secs(5);

impl AudioSystem {
    pub fn new() -> Result<Self, String> {
        let enumerator: IMMDeviceEnumerator =
            unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
                .map_err(|e| format!("Failed to create MMDeviceEnumerator: {e}"))?;
        let mut sys = Self {
            enumerator,
            sessions: Vec::new(),
            devices: Vec::new(),
            default_render: None,
            default_capture: None,
            default_render_multimedia: None,
            default_render_comms: None,
            last_defaults_refresh: None,
            meters_enabled: true,
            device_names: HashMap::new(),
            process_cache: HashMap::new(),
            name_cache: HashMap::new(),
        };
        sys.refresh_devices();
        sys.refresh_sessions();
        Ok(sys)
    }

    /// Meters are only activated when needed (live mixer page or peak meters in
    /// groups), saving a lot of COM work otherwise.
    pub fn set_meters_enabled(&mut self, enabled: bool) {
        self.meters_enabled = enabled;
    }

    pub fn meters_enabled(&self) -> bool {
        self.meters_enabled
    }

    /// Query the current default endpoints from Windows. `GetDefaultAudioEndpoint`
    /// is surprisingly slow (~5 ms per call), so only the console-role endpoints
    /// are polled continuously; the multimedia/communications roles (only shown
    /// in the live mixer) are polled when meters/details are enabled.
    pub fn refresh_defaults(&mut self) {
        let t = std::time::Instant::now();
        self.default_render = self.default_id(eRender, eConsole);
        self.default_capture = self.default_id(eCapture, eConsole);
        if self.meters_enabled {
            self.default_render_multimedia = self.default_id(eRender, eMultimedia);
            self.default_render_comms = self.default_id(eRender, eCommunications);
        }
        self.last_defaults_refresh = Some(t);
    }

    fn default_id(
        &self,
        dataflow: windows::Win32::Media::Audio::EDataFlow,
        role: windows::Win32::Media::Audio::ERole,
    ) -> Option<String> {
        let dev: IMMDevice = unsafe { self.enumerator.GetDefaultAudioEndpoint(dataflow, role) }.ok()?;
        let pw = unsafe { dev.GetId() }.ok()?;
        let s = unsafe { pw.to_string() }.ok();
        unsafe { CoTaskMemFree(Some(pw.0 as *const c_void)) };
        s
    }

    // ---------------- devices ----------------

    pub fn refresh_devices(&mut self) -> bool {
        if self
            .last_defaults_refresh
            .map(|t| t.elapsed() >= DEFAULTS_REFRESH)
            .unwrap_or(true)
        {
            self.refresh_defaults();
        }
        let prev_infos: Vec<DeviceInfo> = self.devices.iter().map(|d| d.info.clone()).collect();
        let mut old: HashMap<String, DeviceEntry> = self
            .devices
            .drain(..)
            .map(|d| (d.info.id.clone(), d))
            .collect();
        let mut new_devices: Vec<DeviceEntry> = Vec::new();

        for flow in [DeviceFlow::Render, DeviceFlow::Capture] {
            let dataflow = if flow == DeviceFlow::Render { eRender } else { eCapture };
            let collection: IMMDeviceCollection =
                match unsafe { self.enumerator.EnumAudioEndpoints(dataflow, DEVICE_STATE_ACTIVE) } {
                    Ok(c) => c,
                    Err(_) => continue,
                };
            let count = unsafe { collection.GetCount() }.unwrap_or(0);
            for i in 0..count {
                let dev: IMMDevice = match unsafe { collection.Item(i) } {
                    Ok(d) => d,
                    Err(_) => continue,
                };
                let id = match unsafe { dev.GetId() } {
                    Ok(pw) => {
                        let s = unsafe { pw.to_string() }.unwrap_or_default();
                        unsafe { CoTaskMemFree(Some(pw.0 as *const c_void)) };
                        s
                    }
                    Err(_) => continue,
                };
                let name = match self.device_names.get(&id) {
                    Some(n) => n.clone(),
                    None => {
                        let n = self.read_friendly_name(&dev).unwrap_or_else(|| id.clone());
                        self.device_names.insert(id.clone(), n.clone());
                        n
                    }
                };
                // Reuse the COM interfaces of an existing device with the same id.
                let reused = old.remove(&id);
                let (endpoint, meter) = match reused {
                    Some(entry) => {
                        let meter = if self.meters_enabled { entry.meter } else { None };
                        (entry.endpoint, meter)
                    }
                    None => {
                        let endpoint: IAudioEndpointVolume =
                            match unsafe { dev.Activate(CLSCTX_ALL, None) } {
                                Ok(e) => e,
                                Err(_) => continue,
                            };
                        let meter: Option<IAudioMeterInformation> = if self.meters_enabled {
                            unsafe { dev.Activate(CLSCTX_ALL, None) }.ok()
                        } else {
                            None
                        };
                        (endpoint, meter)
                    }
                };
                // Activate the meter lazily if meters were enabled after the device was created.
                let meter = if meter.is_none() && self.meters_enabled {
                    unsafe { dev.Activate(CLSCTX_ALL, None) }.ok()
                } else {
                    meter
                };
                let volume = unsafe { endpoint.GetMasterVolumeLevelScalar() }.unwrap_or(0.0);
                let mute = unsafe { endpoint.GetMute() }.map(|b| b.as_bool()).unwrap_or(false);
                let peak = meter
                    .as_ref()
                    .and_then(|m| unsafe { m.GetPeakValue() }.ok())
                    .unwrap_or(0.0);
                let info = DeviceInfo {
                    id: id.clone(),
                    name,
                    flow,
                    is_default: self.default_render_or_capture(flow).as_deref() == Some(id.as_str()),
                    is_default_multimedia: flow == DeviceFlow::Render
                        && self.default_render_multimedia.as_deref() == Some(id.as_str()),
                    is_default_comms: flow == DeviceFlow::Render
                        && self.default_render_comms.as_deref() == Some(id.as_str()),
                    volume,
                    mute,
                    peak,
                };
                new_devices.push(DeviceEntry {
                    info,
                    endpoint,
                    meter,
                });
            }
        }
        let changed = new_devices.len() != prev_infos.len()
            || new_devices
                .iter()
                .zip(prev_infos.iter())
                .any(|(a, b)| a.info != *b);
        self.devices = new_devices;
        changed
    }

    fn default_render_or_capture(&self, flow: DeviceFlow) -> Option<&str> {
        match flow {
            DeviceFlow::Render => self.default_render.as_deref(),
            DeviceFlow::Capture => self.default_capture.as_deref(),
        }
    }

    fn read_friendly_name(&self, dev: &IMMDevice) -> Option<String> {
        let store: IPropertyStore = unsafe { dev.OpenPropertyStore(STGM_READ) }.ok()?;
        let mut pv: PROPVARIANT = unsafe { store.GetValue(&PKEY_Device_FriendlyName) }.ok()?;
        let result = unsafe {
            match PropVariantToStringAlloc(&pv) {
                Ok(pw) => {
                    let s = pw.to_string().ok();
                    CoTaskMemFree(Some(pw.0 as *const c_void));
                    s
                }
                Err(_) => None,
            }
        };
        unsafe {
            let _ = PropVariantClear(&mut pv);
        }
        result.filter(|s| !s.is_empty())
    }

    pub fn devices(&self) -> Vec<DeviceInfo> {
        self.devices.iter().map(|d| d.info.clone()).collect()
    }

    pub fn device_info(&self, id: &str) -> Option<&DeviceInfo> {
        self.devices.iter().find(|d| d.info.id == id).map(|d| &d.info)
    }

    pub fn set_device_volume(&mut self, id: &str, volume: f32) -> bool {
        let volume = volume.clamp(0.0, 1.0);
        if let Some(d) = self.devices.iter_mut().find(|d| d.info.id == id) {
            match unsafe { d.endpoint.SetMasterVolumeLevelScalar(volume, std::ptr::null()) } {
                Ok(()) => {
                    d.info.volume = volume;
                    return true;
                }
                Err(_) => return false,
            }
        }
        false
    }

    pub fn set_device_mute(&mut self, id: &str, mute: bool) -> bool {
        if let Some(d) = self.devices.iter_mut().find(|d| d.info.id == id) {
            match unsafe { d.endpoint.SetMute(mute, std::ptr::null()) } {
                Ok(()) => {
                    d.info.mute = mute;
                    return true;
                }
                Err(_) => return false,
            }
        }
        false
    }

    /// Change the default endpoint for the given device ID (all three roles).
    pub fn set_default_device(&mut self, device_id: &str) -> Result<(), String> {
        let cfg = policy_config().map_err(|e| format!("IPolicyConfig unavailable: {e}"))?;
        let wide: Vec<u16> = device_id.encode_utf16().chain(std::iter::once(0)).collect();
        let mut last_err = None;
        for role in [eConsole, eMultimedia, eCommunications] {
            let hr = unsafe { cfg.SetDefaultEndpoint(PCWSTR(wide.as_ptr()), role.0 as i32) };
            if hr.is_err() {
                last_err = Some(format!("role {}: {}", role.0, hr.message()));
            }
        }
        match last_err {
            Some(e) => Err(e),
            None => {
                self.defaults_changed_externally();
                Ok(())
            }
        }
    }

    /// Force the next `refresh_devices` to re-read the default endpoints.
    fn defaults_changed_externally(&mut self) {
        self.last_defaults_refresh = None;
    }

    // ---------------- sessions ----------------

    pub fn refresh_sessions(&mut self) -> bool {
        let prev_infos: Vec<SessionInfo> = self.sessions.iter().map(|s| s.info.clone()).collect();
        let mut old: HashMap<String, SessionEntry> = self
            .sessions
            .drain(..)
            .map(|s| (s.info.instance_id.clone(), s))
            .collect();
        let mut new_sessions: Vec<SessionEntry> = Vec::new();
        let mut seen: Vec<String> = Vec::new();
        let mut pids: Vec<u32> = Vec::new();

        // Enumerate every active render endpoint so that sessions living on a
        // non-default output device are still found.
        let collection: IMMDeviceCollection = match unsafe {
            self.enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)
        } {
            Ok(c) => c,
            Err(_) => return false,
        };
        let dev_count = unsafe { collection.GetCount() }.unwrap_or(0);
        for di in 0..dev_count {
            let dev: IMMDevice = match unsafe { collection.Item(di) } {
                Ok(d) => d,
                Err(_) => continue,
            };
            let manager: IAudioSessionManager2 = match unsafe { dev.Activate(CLSCTX_ALL, None) } {
                Ok(m) => m,
                Err(_) => continue,
            };
            let enumerator: IAudioSessionEnumerator =
                match unsafe { manager.GetSessionEnumerator() } {
                    Ok(e) => e,
                    Err(_) => continue,
                };
            let count = unsafe { enumerator.GetCount() }.unwrap_or(0);
            for si in 0..count {
                let ctrl = match unsafe { enumerator.GetSession(si) } {
                    Ok(c) => c,
                    Err(_) => continue,
                };
                let ctrl2: IAudioSessionControl2 = match ctrl.cast() {
                    Ok(c) => c,
                    Err(_) => continue,
                };
                let instance_id = match unsafe { ctrl2.GetSessionInstanceIdentifier() } {
                    Ok(pw) => {
                        let s = unsafe { pw.to_string() }.unwrap_or_default();
                        unsafe { CoTaskMemFree(Some(pw.0 as *const c_void)) };
                        s
                    }
                    Err(_) => continue,
                };
                if seen.iter().any(|s| s == &instance_id) {
                    continue;
                }
                seen.push(instance_id.clone());
                let pid = unsafe { ctrl2.GetProcessId() }.unwrap_or(0);
                let state = unsafe { ctrl.GetState() }.ok();
                let is_active = matches!(
                    state,
                    Some(s) if s == windows::Win32::Media::Audio::AudioSessionStateActive
                );

                // Reuse the existing COM interfaces when the session instance is known.
                let (simple, mut meter) = match old.remove(&instance_id) {
                    Some(entry) => (entry.simple, entry.meter),
                    None => {
                        let simple: ISimpleAudioVolume = match ctrl.cast() {
                            Ok(s) => s,
                            Err(_) => continue,
                        };
                        let meter: Option<IAudioMeterInformation> = if self.meters_enabled {
                            ctrl.cast().ok()
                        } else {
                            None
                        };
                        (simple, meter)
                    }
                };
                if meter.is_none() && self.meters_enabled {
                    meter = ctrl.cast().ok();
                }
                let volume = unsafe { simple.GetMasterVolume() }.unwrap_or(0.0);
                let mute = unsafe { simple.GetMute() }.map(|b| b.as_bool()).unwrap_or(false);
                let peak = meter
                    .as_ref()
                    .and_then(|m| unsafe { m.GetPeakValue() }.ok())
                    .unwrap_or(0.0);

                let (exe, name, is_system) = self.resolve_session_process(pid, &instance_id);
                pids.push(pid);
                new_sessions.push(SessionEntry {
                    info: SessionInfo {
                        instance_id,
                        pid,
                        exe,
                        name,
                        volume,
                        mute,
                        peak,
                        is_active,
                        is_system,
                    },
                    simple,
                    meter,
                });
            }
        }

        self.process_cache.retain(|pid, (_, at)| pids.contains(pid) && at.elapsed() < PROCESS_CACHE_TTL);
        let changed = new_sessions.len() != prev_infos.len()
            || new_sessions
                .iter()
                .zip(prev_infos.iter())
                .any(|(a, b)| a.info != *b);
        self.sessions = new_sessions;
        changed
    }

    /// Resolve the process behind a session to (exe path, display name, is_system).
    fn resolve_session_process(&mut self, pid: u32, _instance_id: &str) -> (Option<String>, String, bool) {
        if pid == 0 {
            return (None, "System Sounds".to_string(), true);
        }
        let exe = match self.process_cache.get(&pid) {
            Some((cached, at)) if at.elapsed() < PROCESS_CACHE_TTL => cached.clone(),
            _ => {
                let path = process_image_path(pid);
                self.process_cache
                    .insert(pid, (path.clone(), std::time::Instant::now()));
                path
            }
        };
        let name = match &exe {
            Some(path) => self.display_name_for(path),
            None => format!("Process {}", pid),
        };
        (exe, name, false)
    }

    fn display_name_for(&mut self, path: &str) -> String {
        let key = crate::config::path_key(path);
        if let Some(n) = self.name_cache.get(&key) {
            return n.clone();
        }
        let name = file_description(path)
            .or_else(|| {
                std::path::Path::new(path)
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
            })
            .unwrap_or_else(|| path.to_string());
        self.name_cache.insert(key, name.clone());
        name
    }

    pub fn sessions(&self) -> Vec<SessionInfo> {
        self.sessions.iter().map(|s| s.info.clone()).collect()
    }

    /// Executable path of the session with the given instance id.
    pub fn session_exe(&self, instance_id: &str) -> Option<String> {
        self.sessions
            .iter()
            .find(|s| s.info.instance_id == instance_id)
            .and_then(|s| s.info.exe.clone())
    }

    /// All sessions belonging to an executable path (case-insensitive).
    fn matching_indices(&self, path: &str) -> Vec<usize> {
        let key = crate::config::path_key(path);
        self.sessions
            .iter()
            .enumerate()
            .filter(|(_, s)| s.info.path_key().as_deref() == Some(key.as_str()))
            .map(|(i, _)| i)
            .collect()
    }

    /// Set the volume of every session running the given executable.
    /// Returns the number of sessions that were updated.
    pub fn set_session_volume(&mut self, path: &str, volume: f32) -> usize {
        let volume = volume.clamp(0.0, 1.0);
        let mut n = 0;
        for i in self.matching_indices(path) {
            let s = &mut self.sessions[i];
            if unsafe { s.simple.SetMasterVolume(volume, std::ptr::null()) }.is_ok() {
                s.info.volume = volume;
                n += 1;
            }
        }
        n
    }

    pub fn set_session_mute(&mut self, path: &str, mute: bool) -> usize {
        let mut n = 0;
        for i in self.matching_indices(path) {
            let s = &mut self.sessions[i];
            if unsafe { s.simple.SetMute(mute, std::ptr::null()) }.is_ok() {
                s.info.mute = mute;
                n += 1;
            }
        }
        n
    }

    /// Effective volume of a set of executable paths: the first matching session.
    pub fn volume_for_paths(&self, paths: &[String]) -> Option<(f32, bool)> {
        for p in paths {
            if let Some(i) = self.matching_indices(p).first() {
                let s = &self.sessions[*i];
                return Some((s.info.volume, s.info.mute));
            }
        }
        None
    }

    pub fn refresh_session_peaks(&mut self) {
        for s in self.sessions.iter_mut() {
            if let Some(m) = &s.meter {
                if let Ok(peak) = unsafe { m.GetPeakValue() } {
                    s.info.peak = peak;
                }
            }
        }
    }

    pub fn refresh_device_peaks(&mut self) {
        for d in self.devices.iter_mut() {
            if let Some(m) = &d.meter {
                if let Ok(peak) = unsafe { m.GetPeakValue() } {
                    d.info.peak = peak;
                }
            }
        }
    }

    pub fn default_device_id(&self, flow: DeviceFlow) -> Option<&str> {
        let want = match flow {
            DeviceFlow::Render => self.default_render.as_deref(),
            DeviceFlow::Capture => self.default_capture.as_deref(),
        }?;
        self.devices
            .iter()
            .find(|d| d.info.id == want)
            .map(|d| d.info.id.as_str())
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Resolve a PID to its executable path.
pub fn process_image_path(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    unsafe {
        let handle: HANDLE =
            OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let res = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_FORMAT(0),
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(handle);
        res.ok()?;
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }
}

/// Read the FileDescription (then ProductName) from a PE's version resource.
pub fn file_description(path: &str) -> Option<String> {
    use windows::Win32::Storage::FileSystem::{
        GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
    };
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let size = GetFileVersionInfoSizeW(PCWSTR(wide.as_ptr()), None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        if GetFileVersionInfoW(PCWSTR(wide.as_ptr()), None, size, data.as_mut_ptr() as *mut c_void)
            .is_err()
        {
            return None;
        }
        for key in ["FileDescription", "ProductName"] {
            let sub: Vec<u16> = format!("\\StringFileInfo\\040904b0\\{key}")
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            let mut ptr: *mut c_void = std::ptr::null_mut();
            let mut len: u32 = 0;
            if VerQueryValueW(
                data.as_ptr() as *const c_void,
                PCWSTR(sub.as_ptr()),
                &mut ptr,
                &mut len,
            )
            .as_bool()
                && !ptr.is_null()
                && len > 1
            {
                let slice = std::slice::from_raw_parts(ptr as *const u16, len as usize);
                let s = String::from_utf16_lossy(slice);
                let s = s.trim_matches('\0').trim().to_string();
                if !s.is_empty() {
                    return Some(s);
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn can_enumerate_audio() {
        let _com = ComGuard::new();
        let sys = AudioSystem::new();
        match sys {
            Ok(s) => {
                println!("devices: {:#?}", s.devices());
                println!("sessions: {:#?}", s.sessions());
            }
            Err(e) => panic!("audio system failed: {e}"),
        }
    }
}
