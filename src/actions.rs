//! Button actions: media keys, key combinations, running files and switching
//! the foreground window. Replaces the original Core's `Actions` class and
//! `rust-keys.exe`.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;

use windows::core::PCWSTR;
use windows::core::BOOL;
use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC, VIRTUAL_KEY, VK_CONTROL, VK_MEDIA_NEXT_TRACK,
    VK_MEDIA_PLAY_PAUSE, VK_MEDIA_PREV_TRACK, VK_MEDIA_STOP, VK_MENU, VK_SHIFT,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowTextLengthW, GetWindowThreadProcessId, IsWindowVisible, SetForegroundWindow,
    ShowWindow, SW_RESTORE, SW_SHOWNORMAL,
};

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

/// Media keys, matching the original `Actions` class (0xB3/0xB2/0xB0/0xB1).
pub fn media_play_pause() {
    send_media_key(VK_MEDIA_PLAY_PAUSE);
}
pub fn media_stop() {
    send_media_key(VK_MEDIA_STOP);
}
pub fn media_next() {
    send_media_key(VK_MEDIA_NEXT_TRACK);
}
pub fn media_previous() {
    send_media_key(VK_MEDIA_PREV_TRACK);
}

fn send_media_key(vk: VIRTUAL_KEY) {
    use windows::Win32::UI::Input::KeyboardAndMouse::keybd_event;
    unsafe {
        keybd_event(vk.0 as u8, 0, KEYBD_EVENT_FLAGS(0), 0);
        keybd_event(vk.0 as u8, 0, KEYEVENTF_KEYUP, 0);
    }
}

fn key_input(vk: VIRTUAL_KEY, key_up: bool) -> INPUT {
    let scan = unsafe { MapVirtualKeyW(vk.0 as u32, MAPVK_VK_TO_VSC) } as u16;
    let mut flags = KEYBD_EVENT_FLAGS(0);
    if key_up {
        flags |= KEYEVENTF_KEYUP;
    }
    if is_extended_key(vk.0) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn is_extended_key(vk: u16) -> bool {
    matches!(
        vk,
        0x21..=0x28 // page up/down, end, home, arrows
            | 0x2D | 0x2E // insert, delete
            | 0x5B | 0x5C | 0x5D // windows keys, apps
            | 0x6F | 0x90 // num lock, scroll lock
            | 0xA3 | 0xA5 // right ctrl / right alt
            | 0xB0..=0xB3 // media keys
            | 0xAD | 0xAE // mute, volume
            | 0xAF | 0xB4..=0xB7
    )
}

/// Send a key combination (same data the original sends to `rust-keys.exe`:
/// `keyCode`, `ctrlKey`, `shiftKey`, `altKey`). `key_code` is a Windows
/// virtual-key code (browser `KeyboardEvent.keyCode`).
pub fn send_key_combination(key_code: u16, ctrl: bool, shift: bool, alt: bool) -> Result<(), String> {
    if key_code == 0 {
        return Err("No key code".into());
    }
    let mut down: Vec<INPUT> = Vec::new();
    let mut up: Vec<INPUT> = Vec::new();
    let modifiers: [(bool, VIRTUAL_KEY); 3] = [(ctrl, VK_CONTROL), (shift, VK_SHIFT), (alt, VK_MENU)];
    for (on, vk) in modifiers {
        if on {
            down.push(key_input(vk, false));
            up.push(key_input(vk, true));
        }
    }
    let key = VIRTUAL_KEY(key_code);
    down.push(key_input(key, false));
    up.push(key_input(key, true));
    // Release in reverse order.
    up.reverse();
    let mut sequence = down;
    sequence.extend(up);
    let sent = unsafe { SendInput(&sequence, std::mem::size_of::<INPUT>() as i32) };
    if sent == 0 {
        return Err("SendInput failed".into());
    }
    Ok(())
}

/// Launch a file/executable/URL through the Windows shell.
pub fn run_file(path: &str) -> Result<(), String> {
    let op = wide("open");
    let file = wide(path);
    let res = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(op.as_ptr()),
            PCWSTR(file.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if (res.0 as isize) <= 32 {
        Err(format!("ShellExecute failed ({})", res.0 as isize))
    } else {
        Ok(())
    }
}

/// Launch a packaged (Microsoft Store / UWP) app by its AppUserModelID.
#[allow(dead_code)]
pub fn run_store_app(app_user_model_id: &str) -> Result<(), String> {
    run_file(&format!("shell:AppsFolder\\{app_user_model_id}"))
}

fn process_exe(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let res = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_FORMAT(0),
            windows::core::PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = windows::Win32::Foundation::CloseHandle(handle);
        res.ok()?;
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }
}

/// Find a visible top-level window belonging to `pid`.
fn find_main_window(pid: u32) -> Option<HWND> {
    struct Ctx {
        pid: u32,
        found: Option<HWND>,
    }
    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = &mut *(lparam.0 as *mut Ctx);
        if !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1);
        }
        let mut wpid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut wpid));
        if wpid == ctx.pid && GetWindowTextLengthW(hwnd) > 0 {
            ctx.found = Some(hwnd);
            return BOOL(0);
        }
        BOOL(1)
    }
    let mut ctx = Ctx { pid, found: None };
    unsafe {
        let _ = EnumWindows(Some(enum_proc), LPARAM(&mut ctx as *mut Ctx as isize));
    }
    ctx.found
}

/// Find a running process whose executable is `path` (case-insensitive).
pub fn find_pid_by_exe(path: &str) -> Option<u32> {
    // Toolhelp snapshot via CreateToolhelp32Snapshot.
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    let want = crate::config::path_key(path);
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut found = None;
        if Process32FirstW(snap, &mut entry).is_ok() {
            loop {
                let pid = entry.th32ProcessID;
                if pid != 0 {
                    if let Some(exe) = process_exe(pid) {
                        if crate::config::path_key(&exe) == want {
                            found = Some(pid);
                            break;
                        }
                    }
                }
                if Process32NextW(snap, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = windows::Win32::Foundation::CloseHandle(snap);
        found
    }
}

/// Terminate all processes running from `path` (case-insensitive), except the
/// current process. Returns the number of processes terminated.
pub fn kill_process_by_exe(path: &str) -> usize {
    use windows::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    let want = crate::config::path_key(path);
    let mut killed = 0usize;
    unsafe {
        let snap = match CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
            Ok(s) => s,
            Err(_) => return 0,
        };
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snap, &mut entry).is_ok() {
            loop {
                let pid = entry.th32ProcessID;
                if pid != 0 && pid != std::process::id() {
                    if let Some(exe) = process_exe(pid) {
                        if crate::config::path_key(&exe) == want {
                            if let Ok(h) = OpenProcess(PROCESS_TERMINATE, false, pid) {
                                if TerminateProcess(h, 0).is_ok() {
                                    killed += 1;
                                }
                                let _ = windows::Win32::Foundation::CloseHandle(h);
                            }
                        }
                    }
                }
                if Process32NextW(snap, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = windows::Win32::Foundation::CloseHandle(snap);
    }
    killed
}

/// If the app is running, bring its window to the foreground; otherwise start it.
pub fn focus_or_run(path: &str) -> Result<(), String> {
    if let Some(pid) = find_pid_by_exe(path) {
        if let Some(hwnd) = find_main_window(pid) {
            unsafe {
                let _ = ShowWindow(hwnd, SW_RESTORE);
                let _ = SetForegroundWindow(hwnd);
            }
            return Ok(());
        }
    }
    run_file(path)
}

/// Foreground window's process id.
pub fn foreground_pid() -> Option<u32> {
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            None
        } else {
            Some(pid)
        }
    }
}

/// Foreground window's executable path.
pub fn foreground_exe() -> Option<String> {
    foreground_pid().and_then(process_exe)
}
