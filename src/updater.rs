//! Online update via GitHub Releases.
//!
//! Every Mixer Application MIDI installation checks
//! `https://api.github.com/repos/justfarissss/mixer-application-midi/releases/latest`.
//! When a newer release exists:
//! - at startup the update is downloaded and installed **silently** (no prompt) and
//!   the new version is started right away – after a Windows boot the app is simply
//!   up to date and running in the tray;
//! - while the app is running, the UI shows "Update available – Update now / Later".
//!
//! The updater cannot be disabled from the UI. HTTP(S) is done with WinHTTP so no
//! extra TLS dependency is needed.

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use crossbeam_channel::{Receiver, Sender};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::config::APP_VERSION;
use crate::logging;

pub const REPO: &str = "justfarissss/mixer-application-midi";
pub const API_LATEST: &str =
    "https://api.github.com/repos/justfarissss/mixer-application-midi/releases/latest";
pub const RELEASES_PAGE: &str =
    "https://github.com/justfarissss/mixer-application-midi/releases";
/// Preferred release asset name.
pub const ASSET_NAME: &str = "MAM.exe";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct UpdateInfo {
    /// Version without the leading "v", e.g. "1.3.0".
    pub version: String,
    pub tag: String,
    pub name: String,
    pub notes: String,
    pub html_url: String,
    pub asset_url: Option<String>,
    pub asset_name: Option<String>,
    pub asset_size: u64,
    pub sha256: Option<String>,
}

#[derive(Clone, Debug)]
pub enum UpdateEvent {
    Checking,
    UpToDate(String),
    Available(UpdateInfo),
    Progress(f32),
    Downloaded(UpdateInfo),
    Error(String),
}

#[derive(Clone, Debug)]
pub enum UpdateCmd {
    Check,
    DownloadAndInstall(UpdateInfo),
}

pub struct UpdaterHandle {
    pub tx_cmd: Sender<UpdateCmd>,
    pub rx_event: Receiver<UpdateEvent>,
}

// ---------------------------------------------------------------------------
// GitHub release metadata
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    html_url: Option<String>,
    #[serde(default)]
    assets: Vec<GhAsset>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    digest: Option<String>,
}

/// Strip a leading "v" / "V" and whitespace.
pub fn clean_tag(tag: &str) -> String {
    tag.trim().trim_start_matches(['v', 'V']).to_string()
}

/// Parse a version string into (major, minor, patch); missing parts are 0.
pub fn parse_version(v: &str) -> (u64, u64, u64) {
    let core = clean_tag(v);
    let core = core.split(['-', '+']).next().unwrap_or("");
    let mut it = core.split('.').map(|p| p.parse::<u64>().unwrap_or(0));
    (it.next().unwrap_or(0), it.next().unwrap_or(0), it.next().unwrap_or(0))
}

/// True when `latest` is newer than `current`.
pub fn version_newer(latest: &str, current: &str) -> bool {
    parse_version(latest) > parse_version(current)
}

fn parse_release(json: &str) -> Result<Option<UpdateInfo>, String> {
    let rel: GhRelease = serde_json::from_str(json).map_err(|e| format!("Invalid release JSON: {e}"))?;
    if rel.draft || rel.prerelease {
        return Ok(None);
    }
    let version = clean_tag(&rel.tag_name);
    if version.is_empty() {
        return Ok(None);
    }
    // Prefer the asset named MAM.exe, otherwise the first .exe asset.
    let asset = rel
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case(ASSET_NAME))
        .or_else(|| rel.assets.iter().find(|a| a.name.to_lowercase().ends_with(".exe")));
    let (asset_url, asset_name, asset_size, sha256) = match asset {
        Some(a) => (
            Some(a.browser_download_url.clone()),
            Some(a.name.clone()),
            a.size,
            a.digest
                .as_deref()
                .and_then(|d| d.strip_prefix("sha256:"))
                .map(|s| s.to_string()),
        ),
        None => (None, None, 0, None),
    };
    Ok(Some(UpdateInfo {
        version,
        tag: rel.tag_name.clone(),
        name: rel.name.unwrap_or_default(),
        notes: rel.body.unwrap_or_default(),
        html_url: rel.html_url.unwrap_or_default(),
        asset_url,
        asset_name,
        asset_size,
        sha256,
    }))
}

/// Check GitHub for the latest release. Returns `Some(info)` if a release exists
/// (the caller compares versions), or an error message when offline / rate limited.
pub fn check_latest(timeout_ms: i32) -> Result<Option<UpdateInfo>, String> {
    let body = http_get(API_LATEST, timeout_ms)?;
    let text = String::from_utf8_lossy(&body);
    parse_release(&text)
}

// ---------------------------------------------------------------------------
// WinHTTP
// ---------------------------------------------------------------------------

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Parse `https://host[:port]/path` into (host, port, path, secure).
fn split_url(url: &str) -> Result<(String, u16, String, bool), String> {
    let (rest, secure, default_port) = if let Some(r) = url.strip_prefix("https://") {
        (r, true, 443u16)
    } else if let Some(r) = url.strip_prefix("http://") {
        (r, false, 80u16)
    } else {
        return Err(format!("Unsupported URL: {url}"));
    };
    let (hostport, path) = match rest.find('/') {
        Some(i) => (&rest[..i], rest[i..].to_string()),
        None => (rest, "/".to_string()),
    };
    let (host, port) = match hostport.rsplit_once(':') {
        Some((h, p)) => (h.to_string(), p.parse::<u16>().unwrap_or(default_port)),
        None => (hostport.to_string(), default_port),
    };
    if host.is_empty() {
        return Err(format!("Invalid URL: {url}"));
    }
    Ok((host, port, path, secure))
}

use windows::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable,
    WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
    WinHttpSetTimeouts, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
    WINHTTP_FLAG_SECURE, WINHTTP_OPEN_REQUEST_FLAGS, WINHTTP_QUERY_CONTENT_LENGTH,
    WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
};
use windows::core::PCWSTR;

struct HttpHandles {
    session: *mut c_void,
    connect: *mut c_void,
    request: *mut c_void,
}

impl Drop for HttpHandles {
    fn drop(&mut self) {
        unsafe {
            if !self.request.is_null() {
                let _ = WinHttpCloseHandle(self.request);
            }
            if !self.connect.is_null() {
                let _ = WinHttpCloseHandle(self.connect);
            }
            if !self.session.is_null() {
                let _ = WinHttpCloseHandle(self.session);
            }
        }
    }
}

fn http_open(url: &str, timeout_ms: i32) -> Result<HttpHandles, String> {
    let (host, port, path, secure) = split_url(url)?;
    let agent = wide(&format!("{}-Updater/{}", crate::config::APP_SHORT, APP_VERSION));
    let host_w = wide(&host);
    let path_w = wide(&path);
    unsafe {
        let mut session = WinHttpOpen(
            PCWSTR(agent.as_ptr()),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        );
        if session.is_null() {
            session = WinHttpOpen(
                PCWSTR(agent.as_ptr()),
                WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
                PCWSTR::null(),
                PCWSTR::null(),
                0,
            );
        }
        if session.is_null() {
            return Err("WinHttpOpen failed".into());
        }
        let connect = WinHttpConnect(session, PCWSTR(host_w.as_ptr()), port, 0);
        if connect.is_null() {
            let _ = WinHttpCloseHandle(session);
            return Err("WinHttpConnect failed".into());
        }
        let mut handles = HttpHandles {
            session,
            connect,
            request: std::ptr::null_mut(),
        };
        let _ = WinHttpSetTimeouts(session, timeout_ms, timeout_ms, timeout_ms, timeout_ms.max(5000));
        let flags = if secure {
            WINHTTP_FLAG_SECURE
        } else {
            WINHTTP_OPEN_REQUEST_FLAGS(0)
        };
        let request = WinHttpOpenRequest(
            connect,
            PCWSTR(wide("GET").as_ptr()),
            PCWSTR(path_w.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            flags,
        );
        if request.is_null() {
            return Err("WinHttpOpenRequest failed".into());
        }
        handles.request = request;
        // Header length is counted in characters and must not include a NUL terminator.
        let headers: Vec<u16> = "Accept: application/vnd.github+json\r\n".encode_utf16().collect();
        WinHttpSendRequest(request, Some(&headers), None, 0, 0, 0)
            .map_err(|e| format!("WinHttpSendRequest failed: {e}"))?;
        WinHttpReceiveResponse(request, std::ptr::null_mut())
            .map_err(|e| format!("WinHttpReceiveResponse failed: {e}"))?;
        let mut status: u32 = 0;
        let mut status_len = std::mem::size_of::<u32>() as u32;
        WinHttpQueryHeaders(
            request,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut status as *mut u32 as *mut c_void),
            &mut status_len,
            std::ptr::null_mut(),
        )
        .map_err(|e| format!("WinHttpQueryHeaders failed: {e}"))?;
        if status != 200 {
            return Err(format!("HTTP {status} from {url}"));
        }
        Ok(handles)
    }
}

fn http_content_length(request: *mut c_void) -> Option<u64> {
    unsafe {
        let mut len: u32 = 0;
        let mut size = std::mem::size_of::<u32>() as u32;
        if WinHttpQueryHeaders(
            request,
            WINHTTP_QUERY_CONTENT_LENGTH | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut len as *mut u32 as *mut c_void),
            &mut size,
            std::ptr::null_mut(),
        )
        .is_ok()
        {
            Some(len as u64)
        } else {
            None
        }
    }
}

fn http_read_all(request: *mut c_void, mut on_chunk: impl FnMut(&[u8])) -> Result<(), String> {
    let mut buf = vec![0u8; 32 * 1024];
    loop {
        let mut avail: u32 = 0;
        unsafe {
            WinHttpQueryDataAvailable(request, &mut avail)
                .map_err(|e| format!("WinHttpQueryDataAvailable failed: {e}"))?;
        }
        if avail == 0 {
            return Ok(());
        }
        let to_read = avail.min(buf.len() as u32);
        let mut read: u32 = 0;
        unsafe {
            WinHttpReadData(request, buf.as_mut_ptr() as *mut c_void, to_read, &mut read)
                .map_err(|e| format!("WinHttpReadData failed: {e}"))?;
        }
        if read == 0 {
            return Ok(());
        }
        on_chunk(&buf[..read as usize]);
    }
}

/// Simple GET returning the whole body (used for the small GitHub API JSON).
pub fn http_get(url: &str, timeout_ms: i32) -> Result<Vec<u8>, String> {
    let h = http_open(url, timeout_ms)?;
    let mut out: Vec<u8> = Vec::new();
    http_read_all(h.request, |chunk| out.extend_from_slice(chunk))?;
    if out.len() > 8 * 1024 * 1024 {
        return Err("Response too large".into());
    }
    Ok(out)
}

/// Download `url` into `dest` (atomically: `.part` file then rename).
pub fn http_download(
    url: &str,
    dest: &Path,
    timeout_ms: i32,
    mut on_progress: impl FnMut(f32),
) -> Result<u64, String> {
    let h = http_open(url, timeout_ms)?;
    let total = http_content_length(h.request).unwrap_or(0);
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let part = dest.with_extension("part");
    let mut file = std::fs::File::create(&part).map_err(|e| e.to_string())?;
    let mut written: u64 = 0;
    let mut last_pct: i32 = -1;
    let res = http_read_all(h.request, |chunk| {
        use std::io::Write;
        if let Err(e) = file.write_all(chunk) {
            logging::error(&format!("Update download write error: {e}"));
            return;
        }
        written += chunk.len() as u64;
        if total > 0 {
            let pct = ((written as f64 / total as f64) * 100.0).round() as i32;
            if pct != last_pct {
                last_pct = pct;
                on_progress((written as f64 / total as f64) as f32);
            }
        }
    });
    use std::io::Write;
    let _ = file.flush();
    drop(file);
    if let Err(e) = res {
        let _ = std::fs::remove_file(&part);
        return Err(e);
    }
    if total > 0 && written != total {
        let _ = std::fs::remove_file(&part);
        return Err(format!("Incomplete download ({written} of {total} bytes)"));
    }
    std::fs::rename(&part, dest).map_err(|e| {
        let _ = std::fs::remove_file(&part);
        e.to_string()
    })?;
    on_progress(1.0);
    Ok(written)
}

// ---------------------------------------------------------------------------
// Download + install
// ---------------------------------------------------------------------------

pub fn sha256_bytes(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    let out = hasher.finalize();
    out.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn sha256_file(path: &Path) -> Result<String, String> {
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    Ok(sha256_bytes(&data))
}

/// Folder for downloaded updates: `%LOCALAPPDATA%\MixerApplicationMIDI\update`.
pub fn update_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("MixerApplicationMIDI").join("update")
}

/// Download the release asset to the update folder and verify its SHA-256 when
/// the release provides a digest. Returns the path of the downloaded `.exe`.
pub fn download_update(
    info: &UpdateInfo,
    mut on_progress: impl FnMut(f32),
) -> Result<PathBuf, String> {
    let url = info
        .asset_url
        .clone()
        .ok_or_else(|| "This release has no Windows .exe asset".to_string())?;
    let dir = update_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dest = dir.join("MAM-update.exe");
    let _ = std::fs::remove_file(&dest);
    http_download(&url, &dest, 10_000, |p| on_progress(p))?;
    if let Some(expected) = &info.sha256 {
        let actual = sha256_file(&dest)?;
        if !actual.eq_ignore_ascii_case(expected) {
            let _ = std::fs::remove_file(&dest);
            return Err(format!("SHA-256 mismatch (expected {expected}, got {actual})"));
        }
    }
    // Remember what was downloaded.
    let meta = serde_json::json!({
        "version": info.version,
        "tag": info.tag,
        "htmlUrl": info.html_url,
        "sha256": info.sha256,
    });
    let _ = std::fs::write(dir.join("update.json"), serde_json::to_string_pretty(&meta).unwrap_or_default());
    logging::info(&format!("Update v{} downloaded to {}", info.version, dest.display()));
    Ok(dest)
}

/// Replace the running executable with `new_exe` and start it again.
/// Returns the spawned process id. The caller must exit afterwards.
pub fn apply_update(new_exe: &Path) -> Result<u32, String> {
    let current = std::env::current_exe().map_err(|e| e.to_string())?;
    let args: Vec<String> = std::env::args().skip(1).collect();
    apply_update_with(&current, new_exe, &args)
}

pub fn apply_update_with(current: &Path, new_exe: &Path, args: &[String]) -> Result<u32, String> {
    let old = current.with_file_name(format!(
        "{}.old",
        current.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "mam.exe".into())
    ));
    let _ = std::fs::remove_file(&old);
    match std::fs::rename(current, &old) {
        Ok(()) => {}
        Err(e) => {
            // No write permission (e.g. installed under Program Files): fall back
            // to an elevated helper that performs the swap + restart.
            if is_permission_error(&e) {
                return apply_update_elevated(current, new_exe, &old, args);
            }
            return Err(format!("Cannot replace running executable: {e}"));
        }
    }
    if let Err(e) = std::fs::copy(new_exe, current) {
        // Roll back
        let _ = std::fs::rename(&old, current);
        if is_permission_error(&e) {
            // Undo the rename we already did, then use the elevated path.
            let _ = std::fs::rename(&old, current);
            return apply_update_elevated(current, new_exe, &old, args);
        }
        return Err(format!("Cannot write new executable: {e}"));
    }
    logging::info(&format!("Update installed, restarting {}", current.display()));
    let mut cmd = std::process::Command::new(current);
    cmd.args(args);
    match cmd.spawn() {
        Ok(child) => Ok(child.id()),
        Err(e) => Err(format!("Update installed but restart failed: {e}")),
    }
}

fn is_permission_error(e: &std::io::Error) -> bool {
    matches!(
        e.kind(),
        std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem
    )
}

/// Perform the executable swap using an elevated PowerShell process. Used when
/// the installation directory is not writable by the current (non-elevated)
/// user (e.g. Program Files). Triggers a single UAC prompt.
fn apply_update_elevated(current: &Path, new_exe: &Path, old: &Path, args: &[String]) -> Result<u32, String> {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
    use windows::core::PCWSTR;

    // Write the swap script to a temp file so we don't have to fight quoting.
    let script_path = std::env::temp_dir().join("mam-update.ps1");
    let arg_list = args
        .iter()
        .map(|a| format!("'{}'", a.replace('\'', "''")))
        .collect::<Vec<_>>()
        .join(",");
    let script = format!(
        "$ErrorActionPreference = 'Stop'\n\
         $c = '{c}'\n\
         $n = '{n}'\n\
         $o = '{o}'\n\
         if (Test-Path -LiteralPath $o) {{ Remove-Item -LiteralPath $o -Force }}\n\
         Rename-Item -LiteralPath $c -NewName (Split-Path -Leaf $o)\n\
         Copy-Item -LiteralPath $n -Destination $c -Force\n\
         $args = @({args})\n\
         Start-Process -FilePath $c -ArgumentList $args\n\
         Start-Sleep -Seconds 2\n\
         Remove-Item -LiteralPath $o -Force -ErrorAction SilentlyContinue\n",
        c = current.display().to_string().replace('\'', "''"),
        n = new_exe.display().to_string().replace('\'', "''"),
        o = old.display().to_string().replace('\'', "''"),
        args = arg_list,
    );
    std::fs::write(&script_path, &script)
        .map_err(|e| format!("Cannot write update helper script: {e}"))?;

    let params = format!(
        "-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File \"{}\"",
        script_path.display()
    );
    let verb: Vec<u16> = "runas\0".encode_utf16().collect();
    let file: Vec<u16> = "powershell.exe\0".encode_utf16().collect();
    let params_w: Vec<u16> = params.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let r = ShellExecuteW(
            None,
            PCWSTR(verb.as_ptr()),
            PCWSTR(file.as_ptr()),
            PCWSTR(params_w.as_ptr()),
            None,
            SW_HIDE,
        );
        // ShellExecuteW returns HINSTANCE; values <= 32 indicate failure.
        if r.0 as usize <= 32 {
            return Err(format!("Elevated update helper failed to start (code {})", r.0 as usize));
        }
    }
    logging::info(&format!(
        "Elevated update helper started; swapping {} -> {}",
        current.display(),
        new_exe.display()
    ));
    Ok(0)
}

static SILENT_CHECK_DONE: AtomicBool = AtomicBool::new(false);

/// Startup update: check GitHub and, if a newer release exists, download and
/// install it silently and start the new version. Returns true when the current
/// process should exit because the new version was started.
pub fn silent_update_at_startup() -> bool {
    if std::env::var("MM_RS_NO_UPDATE").map(|v| v == "1").unwrap_or(false) {
        return false;
    }
    if SILENT_CHECK_DONE.swap(true, Ordering::SeqCst) {
        return false;
    }
    logging::info(&format!("Checking GitHub Releases for updates (current v{APP_VERSION})"));
    let info = match check_latest(4000) {
        Ok(Some(info)) => info,
        Ok(None) => return false,
        Err(e) => {
            logging::warn(&format!("Update check failed: {e}"));
            return false;
        }
    };
    if !version_newer(&info.version, APP_VERSION) {
        logging::info(&format!("Already up to date (latest release v{})", info.version));
        return false;
    }
    logging::info(&format!(
        "Silent update: v{APP_VERSION} -> v{} ({})",
        info.version,
        info.html_url
    ));
    if info.asset_url.is_none() {
        logging::warn("Latest release has no .exe asset; skipping update");
        return false;
    }
    let downloaded = match download_update(&info, |_p| {}) {
        Ok(p) => p,
        Err(e) => {
            logging::error(&format!("Silent update download failed: {e}"));
            return false;
        }
    };
    match apply_update(&downloaded) {
        Ok(pid) => {
            logging::info(&format!("Started updated version (pid {pid}); exiting old version"));
            true
        }
        Err(e) => {
            logging::error(&format!("Silent update failed: {e}"));
            false
        }
    }
}

// ---------------------------------------------------------------------------
// Background updater thread (used by the UI while running)
// ---------------------------------------------------------------------------

pub fn spawn_updater() -> UpdaterHandle {
    let (tx_cmd, rx_cmd) = crossbeam_channel::unbounded::<UpdateCmd>();
    let (tx_event, rx_event) = crossbeam_channel::unbounded::<UpdateEvent>();
    std::thread::Builder::new()
        .name("mam-updater".into())
        .spawn(move || {
            let mut installed: Option<String> = None;
            while let Ok(cmd) = rx_cmd.recv() {
                match cmd {
                    UpdateCmd::Check => {
                        let _ = tx_event.send(UpdateEvent::Checking);
                        match check_latest(5000) {
                            Ok(Some(info)) => {
                                if version_newer(&info.version, APP_VERSION) {
                                    logging::info(&format!("Update available: v{}", info.version));
                                    let _ = tx_event.send(UpdateEvent::Available(info));
                                } else {
                                    logging::info(&format!("Up to date (v{APP_VERSION})"));
                                    let _ = tx_event.send(UpdateEvent::UpToDate(APP_VERSION.to_string()));
                                }
                            }
                            Ok(None) => {
                                let _ = tx_event.send(UpdateEvent::UpToDate(APP_VERSION.to_string()));
                            }
                            Err(e) => {
                                logging::warn(&format!("Update check failed: {e}"));
                                let _ = tx_event.send(UpdateEvent::Error(e));
                            }
                        }
                    }
                    UpdateCmd::DownloadAndInstall(info) => {
                        let version = info.version.clone();
                        if installed.as_deref() == Some(version.as_str()) {
                            // Already downloaded earlier: just restart into it.
                            if let Ok(pid) = apply_update(&update_dir().join("MAM-update.exe")) {
                                let _ = tx_event.send(UpdateEvent::Downloaded(info));
                                logging::info(&format!("Restarting into update (pid {pid})"));
                            }
                            continue;
                        }
                        let res = download_update(&info, |p| {
                            let _ = tx_event.send(UpdateEvent::Progress(p));
                        });
                        match res {
                            Ok(path) => {
                                installed = Some(version.clone());
                                logging::info(&format!("Update v{version} ready at {}", path.display()));
                                let _ = tx_event.send(UpdateEvent::Downloaded(info));
                            }
                            Err(e) => {
                                logging::error(&format!("Update download failed: {e}"));
                                let _ = tx_event.send(UpdateEvent::Error(e));
                            }
                        }
                    }
                }
            }
        })
        .expect("failed to spawn updater thread");
    UpdaterHandle { tx_cmd, rx_event }
}

/// Start the downloaded update (called by the UI when the user presses
/// "Update now" after the download finished). The app should quit afterwards.
pub fn start_downloaded_update() -> Result<u32, String> {
    let path = update_dir().join("MAM-update.exe");
    if !path.exists() {
        return Err("No downloaded update found".into());
    }
    apply_update(&path)
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_comparison() {
        assert!(version_newer("1.3.1", "1.3.0"));
        assert!(version_newer("v1.4.0", "1.3.9"));
        assert!(version_newer("2.0.0", "1.9.9"));
        assert!(!version_newer("1.3.0", "1.3.0"));
        assert!(!version_newer("1.2.9", "1.3.0"));
        assert!(version_newer("1.10.0", "1.9.0"));
    }

    #[test]
    fn tag_parsing() {
        assert_eq!(clean_tag("v1.2.3"), "1.2.3");
        assert_eq!(parse_version("1.2.3-beta.1"), (1, 2, 3));
        assert_eq!(parse_version("v2.5"), (2, 5, 0));
    }

    #[test]
    fn release_json_parsing() {
        let json = r#"{
          "tag_name": "v9.9.9",
          "name": "MAM 9.9.9",
          "body": "Big update",
          "html_url": "https://github.com/justfarissss/mixer-application-midi/releases/tag/v9.9.9",
          "draft": false,
          "prerelease": false,
          "assets": [
            {"name": "SHA256SUMS.txt", "browser_download_url": "https://example.com/sums", "size": 10},
            {"name": "MAM.exe", "browser_download_url": "https://example.com/MAM.exe", "size": 1234, "digest": "sha256:abcd"}
          ]
        }"#;
        let info = parse_release(json).unwrap().unwrap();
        assert_eq!(info.version, "9.9.9");
        assert_eq!(info.asset_name.as_deref(), Some("MAM.exe"));
        assert_eq!(info.asset_url.as_deref(), Some("https://example.com/MAM.exe"));
        assert_eq!(info.sha256.as_deref(), Some("abcd"));
        assert_eq!(info.asset_size, 1234);
    }

    #[test]
    fn draft_and_prerelease_are_ignored() {
        let json = r#"{"tag_name":"v9.9.9","draft":true,"assets":[]}"#;
        assert!(parse_release(json).unwrap().is_none());
        let json = r#"{"tag_name":"v9.9.9","prerelease":true,"assets":[]}"#;
        assert!(parse_release(json).unwrap().is_none());
    }

    #[test]
    fn url_splitting() {
        assert_eq!(
            split_url("https://api.github.com/repos/a/b/releases/latest").unwrap(),
            ("api.github.com".to_string(), 443, "/repos/a/b/releases/latest".to_string(), true)
        );
        assert_eq!(
            split_url("http://example.com:8080/x/y").unwrap(),
            ("example.com".to_string(), 8080, "/x/y".to_string(), false)
        );
    }

    #[test]
    fn sha256_known_value() {
        assert_eq!(
            sha256_bytes(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}