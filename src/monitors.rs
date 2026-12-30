//! Monitor enumeration for the OSD window, including the real monitor names
//! (from QueryDisplayConfig / EDID friendly name, e.g. "LG ULTRAGEAR").

use std::collections::HashMap;

use windows::core::BOOL;
use windows::Win32::Foundation::{LPARAM, RECT, WIN32_ERROR};
use windows::Win32::Devices::Display::{
    DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QueryDisplayConfig,
    DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
    DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_SOURCE_DEVICE_NAME,
    DISPLAYCONFIG_TARGET_DEVICE_NAME, QDC_ONLY_ACTIVE_PATHS,
};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
};
use windows::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;

#[derive(Clone, Debug, Default)]
pub struct MonitorInfo {
    /// GDI device name, e.g. `\\.\DISPLAY1`.
    pub name: String,
    /// Real monitor name from EDID, e.g. `LG ULTRAGEAR`.
    pub friendly: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub primary: bool,
}

impl MonitorInfo {
    pub fn right(&self) -> i32 {
        self.x + self.width
    }
    pub fn bottom(&self) -> i32 {
        self.y + self.height
    }
    /// The best human-readable name for this monitor.
    pub fn display_name(&self) -> String {
        if !self.friendly.is_empty() {
            self.friendly.clone()
        } else {
            self.name
                .trim_start_matches(r"\\.\")
                .trim_start_matches("\\\\.")
                .to_string()
        }
    }
}

struct EnumCtx {
    monitors: Vec<MonitorInfo>,
}

unsafe extern "system" fn enum_proc(
    monitor: HMONITOR,
    _hdc: HDC,
    _rect: *mut RECT,
    lparam: LPARAM,
) -> BOOL {
    let ctx = &mut *(lparam.0 as *mut EnumCtx);
    let mut info: MONITORINFOEXW = std::mem::zeroed();
    info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    if GetMonitorInfoW(monitor, &mut info.monitorInfo as *mut MONITORINFO).as_bool() {
        let r = info.monitorInfo.rcMonitor;
        let name_len = info
            .szDevice
            .iter()
            .position(|c| *c == 0)
            .unwrap_or(info.szDevice.len());
        let name = String::from_utf16_lossy(&info.szDevice[..name_len]);
        ctx.monitors.push(MonitorInfo {
            name,
            friendly: String::new(),
            x: r.left,
            y: r.top,
            width: r.right - r.left,
            height: r.bottom - r.top,
            primary: (info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY) != 0,
        });
    }
    BOOL(1)
}

fn u16_to_string(buf: &[u16]) -> String {
    let len = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len]).trim().to_string()
}

/// Map GDI device name (lower-case, e.g. `\\.\display1`) → EDID monitor name.
fn friendly_names() -> HashMap<String, String> {
    let mut map = HashMap::new();
    unsafe {
        let mut num_paths = 0u32;
        let mut num_modes = 0u32;
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut num_paths, &mut num_modes)
            != WIN32_ERROR(0)
            || num_paths == 0
        {
            return map;
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); num_paths as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); num_modes as usize];
        if QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut num_paths,
            paths.as_mut_ptr(),
            &mut num_modes,
            modes.as_mut_ptr(),
            None,
        ) != WIN32_ERROR(0)
        {
            return map;
        }
        paths.truncate(num_paths as usize);
        for p in &paths {
            let mut src = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
            src.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
            src.header.size = std::mem::size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32;
            src.header.adapterId = p.sourceInfo.adapterId;
            src.header.id = p.sourceInfo.id;
            if DisplayConfigGetDeviceInfo(&mut src.header) != 0 {
                continue;
            }
            let gdi = u16_to_string(&src.viewGdiDeviceName).to_lowercase();
            if gdi.is_empty() {
                continue;
            }
            let mut tgt = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
            tgt.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
            tgt.header.size = std::mem::size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32;
            tgt.header.adapterId = p.targetInfo.adapterId;
            tgt.header.id = p.targetInfo.id;
            if DisplayConfigGetDeviceInfo(&mut tgt.header) != 0 {
                continue;
            }
            let friendly = u16_to_string(&tgt.monitorFriendlyDeviceName);
            let device_path = u16_to_string(&tgt.monitorDevicePath);
            let mut label = friendly;
            if label.is_empty() {
                // Fall back to the device path hardware id, e.g. DISPLAY#LEN66A0#...
                let parts: Vec<&str> = device_path.split('#').collect();
                if parts.len() >= 3 {
                    label = format!("{} ({})", parts[1], parts[2]);
                }
            }
            if !label.is_empty() {
                map.insert(gdi, label);
            }
        }
    }
    map
}

pub fn list_monitors() -> Vec<MonitorInfo> {
    let mut ctx = EnumCtx { monitors: Vec::new() };
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(enum_proc), LPARAM(&mut ctx as *mut EnumCtx as isize));
    }
    if ctx.monitors.is_empty() {
        ctx.monitors.push(MonitorInfo {
            name: r"\\.\DISPLAY1".into(),
            friendly: String::new(),
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
            primary: true,
        });
    }
    let names = friendly_names();
    for m in ctx.monitors.iter_mut() {
        if let Some(f) = names.get(&m.name.to_lowercase()) {
            m.friendly = f.clone();
        }
    }
    ctx.monitors
}

/// Pick a monitor by a stored identifier (GDI device name like `\\.\DISPLAY1`).
/// Unknown ids (such as Electron's numeric display ids from the original app)
/// fall back to the primary monitor.
pub fn resolve_monitor(monitors: &[MonitorInfo], screen: Option<&str>) -> MonitorInfo {
    if let Some(id) = screen {
        if let Some(m) = monitors.iter().find(|m| m.name.eq_ignore_ascii_case(id)) {
            return m.clone();
        }
        if let Ok(idx) = id.parse::<usize>() {
            if let Some(m) = monitors.get(idx) {
                return m.clone();
            }
        }
    }
    monitors
        .iter()
        .find(|m| m.primary)
        .cloned()
        .unwrap_or_default()
}
