//! Mixer Application MIDI (MAM) – lightweight native Rust reimplementation of
//! MIDI Mixer 2.7.3. Created by F4R1S (https://github.com/justfarissss).
//!
//! Updates are delivered through GitHub Releases (online), there is no
//! telemetry and no connection to the original MIDI Mixer servers.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![allow(non_snake_case)]

mod actions;
mod app;
mod audio;
mod autostart;
mod config;
mod engine;
mod file_dialog;
mod i18n;
mod icon;
mod installer;
mod keys;
mod logging;
mod midi;
mod midi_msg;
mod monitors;
mod selftest;
mod ulid;
mod ui;
mod updater;

use eframe::egui;
use crate::config::{APP_NAME, APP_VERSION};

fn print_help() {
    println!(
        "{APP_NAME} ({}) {APP_VERSION}
Lightweight native Rust reimplementation of MIDI Mixer 2.7.3 (auto-updates from GitHub Releases, no telemetry).
Created by F4R1S (https://github.com/justfarissss).

USAGE:
  mam.exe [OPTIONS]

OPTIONS:
  --minimised         Start hidden in the system tray
  --show               Force the main window to be visible (ignore Start minimised)
  --install            Open the installer window (also automatic for MAM-Setup.exe)
  --install --silent --dir <folder> [--no-shortcuts] [--run]
                       Install without UI
  --uninstall          Open the uninstaller window
  --uninstall --silent [--remove-config]
                       Uninstall without UI
  --dump-config       Print the loaded configuration and exit
  --dump-audio        Print the current audio sessions / devices and exit
  --dump-midi         Print the available MIDI ports and exit
  --dump-monitors     Print the monitors (with real EDID names) and exit
  --check-update      Check GitHub Releases for the latest version and exit
  --selftest          Run the live WASAPI self-test and exit
  --version            Print the version and exit
  --help               Show this help

CONFIG:
  %APPDATA%\\midi-mixer-app\\user-settings.json
  %APPDATA%\\midi-mixer-app\\profiles\\<profile id>\\spec.json
  %APPDATA%\\midi-mixer-app\\logs\\mam.log
",
        crate::config::APP_SHORT
    );
}

fn dump_audio() {
    let _com = audio::ComGuard::new();
    match audio::AudioSystem::new() {
        Ok(mut sys) => {
            sys.refresh_devices();
            sys.refresh_sessions();
            println!("== Devices ==");
            for d in sys.devices() {
                println!(
                    "{:?} {} | {} | vol {:.3} mute {} default {}/{}/{}",
                    d.flow,
                    d.id,
                    d.name,
                    d.volume,
                    d.mute,
                    d.is_default,
                    d.is_default_multimedia,
                    d.is_default_comms
                );
            }
            println!("== Sessions ==");
            for s in sys.sessions() {
                println!(
                    "{} | {} | {} | pid {} | vol {:.3} mute {} active {}",
                    s.name,
                    s.exe.clone().unwrap_or_else(|| "<none>".into()),
                    s.instance_id,
                    s.pid,
                    s.volume,
                    s.mute,
                    s.is_active
                );
            }
        }
        Err(e) => eprintln!("audio error: {e}"),
    }
}

fn dump_config() {
    let store = config::ConfigStore::load(None);
    println!("config dir: {}", store.dir.display());
    println!("errors: {:?}", store.load_errors);
    println!(
        "user settings: {}",
        serde_json::to_string_pretty(&store.user).unwrap()
    );
    for (id, p) in store.sorted_profiles() {
        println!(
            "profile {} preset={} name={:?} input={:?} groups={} controls={}",
            id,
            p.preset,
            p.name,
            p.input,
            p.groups.len(),
            p.controls.len()
        );
    }
}

fn dump_midi() {
    let ports = midi::list_ports();
    println!("inputs: {:?}", ports.inputs);
    println!("outputs: {:?}", ports.outputs);
}

/// Handle of the auto-reset "show window" event, opened by the primary instance.
static SHOW_EVENT: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

/// Whether another instance asked us to show the main window.
pub fn take_show_request() -> bool {
    use windows::Win32::Foundation::WAIT_OBJECT_0;
    use windows::Win32::System::Threading::WaitForSingleObject;
    let raw = SHOW_EVENT.load(std::sync::atomic::Ordering::SeqCst);
    if raw == 0 {
        return false;
    }
    unsafe {
        let handle = windows::Win32::Foundation::HANDLE(raw as *mut core::ffi::c_void);
        WaitForSingleObject(handle, 0) == WAIT_OBJECT_0
    }
}

/// Handle of the single-instance mutex (0 when this process is not the primary
/// instance).
static INSTANCE_MUTEX: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

/// Release the single-instance mutex before restarting so the new process can
/// become the primary instance immediately.
pub fn release_single_instance() {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    let raw = INSTANCE_MUTEX.swap(0, std::sync::atomic::Ordering::SeqCst);
    if raw != 0 {
        unsafe {
            let _ = CloseHandle(HANDLE(raw as *mut core::ffi::c_void));
        }
    }
}

/// Optional suffix for the single-instance names (`MM_RS_INSTANCE_SUFFIX`),
/// used to run an isolated test instance next to the real one.
fn instance_suffix() -> String {
    std::env::var("MM_RS_INSTANCE_SUFFIX").unwrap_or_default()
}

fn mutex_name() -> windows::core::HSTRING {
    windows::core::HSTRING::from(format!(
        "Local\\Mixer Application MIDI Single Instance{}",
        instance_suffix()
    ))
}

fn show_event_name() -> windows::core::HSTRING {
    windows::core::HSTRING::from(format!("Local\\Mixer Application MIDI Show{}", instance_suffix()))
}

/// Returns true if this is a secondary instance (another one is running).
/// The named mutex and the show event are kept alive for the process lifetime.
fn is_second_instance() -> bool {
    use std::sync::atomic::Ordering;
    use std::time::Duration;
    use windows::core::HSTRING;
    use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
    use windows::Win32::System::Threading::{
        CreateEventW, CreateMutexW, OpenEventW, SetEvent, EVENT_MODIFY_STATE,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE,
    };
    unsafe {
        let name = mutex_name();
        let event_name = show_event_name();
        let handle: HANDLE = match CreateMutexW(None, false, &name) {
            Ok(h) => h,
            Err(_) => return false,
        };
        if GetLastError() != ERROR_ALREADY_EXISTS {
            INSTANCE_MUTEX.store(handle.0 as isize, Ordering::SeqCst);
            if let Ok(ev) = CreateEventW(None, false, false, &event_name) {
                SHOW_EVENT.store(ev.0 as isize, Ordering::SeqCst);
                let _ = Box::leak(Box::new(ev));
            }
            return false;
        }
        // Another instance exists: ask it to show its window.
        if let Ok(ev) = OpenEventW(EVENT_MODIFY_STATE, false, &event_name) {
            let _ = SetEvent(ev);
        }
        // Fallback: show the window directly.
        if let Ok(hwnd) = FindWindowW(None, &HSTRING::from(APP_NAME)) {
            if !hwnd.0.is_null() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
                let _ = SetForegroundWindow(hwnd);
            }
        }
        let _ = CloseHandle(handle);
        // The other instance might be in the middle of quitting (tray → Restart).
        // Wait briefly for the mutex to be released; if it is, take over as primary.
        for _ in 0..14 {
            std::thread::sleep(Duration::from_millis(50));
            if let Ok(h2) = CreateMutexW(None, false, &name) {
                if GetLastError() != ERROR_ALREADY_EXISTS {
                    INSTANCE_MUTEX.store(h2.0 as isize, Ordering::SeqCst);
                    if let Ok(ev) = CreateEventW(None, false, false, &event_name) {
                        SHOW_EVENT.store(ev.0 as isize, Ordering::SeqCst);
                        let _ = Box::leak(Box::new(ev));
                    }
                    return false;
                }
                let _ = CloseHandle(h2);
            }
        }
        true
    }
}

/// In release builds the executable uses the Windows GUI subsystem (no console
/// window). CLI flags (`--version`, `--dump-*`, `--selftest`, `--help`) still
/// print to the parent terminal by attaching to its console.
fn attach_console_for_cli() {
    #[cfg(not(debug_assertions))]
    unsafe {
        let _ = windows::Win32::System::Console::AttachConsole(
            windows::Win32::System::Console::ATTACH_PARENT_PROCESS,
        );
    }
}

/// True when the executable itself is named like a setup program
/// (`MAM-Setup.exe`, `Mixer Application MIDI Setup.exe`, `…installer….exe`).
fn is_setup_exe() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()))
        .map(|n| installer::is_setup_name(&n))
        .unwrap_or(false)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let is_cli = args.iter().skip(1).any(|a| {
        matches!(
            a.as_str(),
            "--help"
                | "-h"
                | "--version"
                | "-V"
                | "--dump-audio"
                | "--dump-config"
                | "--dump-midi"
                | "--dump-monitors"
                | "--check-update"
                | "--selftest"
                | "--install"
                | "--uninstall"
                | "--silent"
        )
    });
    if is_cli {
        attach_console_for_cli();
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print_help();
        return;
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("{APP_NAME} {APP_VERSION}");
        return;
    }
    if args.iter().any(|a| a == "--dump-audio") {
        dump_audio();
        return;
    }
    if args.iter().any(|a| a == "--dump-config") {
        dump_config();
        return;
    }
    if args.iter().any(|a| a == "--dump-midi") {
        dump_midi();
        return;
    }
    if args.iter().any(|a| a == "--check-update") {
        match updater::check_latest(5000) {
            Ok(Some(info)) => {
                println!("latest release: {}", info.tag);
                println!("name: {}", info.name);
                println!("url: {}", info.html_url);
                println!("asset: {:?} ({:?} bytes)", info.asset_name, info.asset_size);
                println!("download: {:?}", info.asset_url);
                println!("sha256: {:?}", info.sha256);
                println!(
                    "update available: {}",
                    updater::version_newer(&info.version, APP_VERSION)
                );
            }
            Ok(None) => println!("no release found"),
            Err(e) => println!("update check failed: {e}"),
        }
        return;
    }
    if args.iter().any(|a| a == "--dump-monitors") {
        for m in monitors::list_monitors() {
            println!(
                "{:?} | name={:?} | {}x{} at {},{} | primary={}",
                m.name,
                m.display_name(),
                m.width,
                m.height,
                m.x,
                m.y,
                m.primary
            );
        }
        return;
    }
    if args.iter().any(|a| a == "--selftest") {
        std::process::exit(selftest::run());
    }

    // Installer / uninstaller modes (no single-instance guard: they may run
    // while the app is running; the installer stops the installed copy).
    let want_install = args.iter().any(|a| a == "--install") || is_setup_exe();
    let want_uninstall = args.iter().any(|a| a == "--uninstall");
    if want_install && !want_uninstall {
        let silent = args.iter().any(|a| a == "--silent");
        if silent {
            let dir = args
                .iter()
                .position(|a| a == "--dir")
                .and_then(|i| args.get(i + 1))
                .map(std::path::PathBuf::from)
                .unwrap_or_else(installer::default_install_dir);
            let no_shortcuts = args.iter().any(|a| a == "--no-shortcuts");
            let opts = installer::InstallOptions {
                dir,
                start_menu: !no_shortcuts,
                desktop: !no_shortcuts,
                run_after: args.iter().any(|a| a == "--run"),
            };
            match installer::install(&opts) {
                Ok(exe) => println!("Installed: {}", exe.display()),
                Err(e) => {
                    eprintln!("Install failed: {e}");
                    std::process::exit(1);
                }
            }
        } else if let Err(e) = installer::run_installer_ui() {
            eprintln!("Installer error: {e}");
            std::process::exit(1);
        }
        return;
    }
    if want_uninstall {
        let silent = args.iter().any(|a| a == "--silent");
        let remove_config = args.iter().any(|a| a == "--remove-config");
        if silent {
            match installer::uninstall(remove_config) {
                Ok(()) => println!("Uninstalled Mixer Application MIDI"),
                Err(e) => {
                    eprintln!("Uninstall failed: {e}");
                    std::process::exit(1);
                }
            }
        } else if let Err(e) = installer::run_uninstaller_ui() {
            eprintln!("Uninstaller error: {e}");
            std::process::exit(1);
        }
        return;
    }

    // Single instance guard.
    if is_second_instance() {
        return;
    }

    let cfg_dir = config::config_dir();
    logging::init(&cfg_dir);
    // Log panics to the log file (release builds use panic = "abort").
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        logging::error(&format!("PANIC: {info}"));
        default_hook(info);
    }));
    logging::info(&format!(
        "{APP_NAME} ({}) v{APP_VERSION} starting (pid {})",
        config::APP_SHORT,
        std::process::id()
    ));
    logging::info(&format!("Config directory: {}", cfg_dir.display()));

    let store = config::ConfigStore::load(Some(cfg_dir.clone()));
    for e in &store.load_errors {
        logging::error(e);
    }
    if !cfg_dir.join("user-settings.json").exists() {
        if let Err(e) = store.save_user() {
            logging::error(&format!("Failed to write initial user-settings.json: {e}"));
        } else {
            logging::info("Created a new user-settings.json with defaults");
        }
    }

    // Apply the saved language and theme (English + dark by default).
    i18n::set_lang(
        i18n::Lang::from_code(&store.user.settings.language).unwrap_or(i18n::Lang::En),
    );
    ui::theme::set_mode(
        ui::theme::ThemeMode::from_code(&store.user.settings.theme).unwrap_or_default(),
    );
    logging::info(&format!(
        "Language: {}, theme: {}",
        i18n::lang().code(),
        ui::theme::mode().code()
    ));

    // Silent online update from GitHub Releases before the UI starts. When a
    // newer release exists it is downloaded, installed and started right away
    // (no prompt) so that the running version is always the latest one.
    if updater::silent_update_at_startup() {
        return;
    }

    // Startup handling: Mixer Application MIDI replaces the original MIDI Mixer
    // (and the previous MIDI Mixer RS) auto-start entries with its own entry
    // (`"<exe>" --minimised`), so after a Windows boot it is already running in
    // the system tray.
    if !std::env::var("MM_RS_NO_AUTOSTART").map(|v| v == "1").unwrap_or(false) {
        let removed = autostart::remove_legacy();
        if !removed.is_empty() {
            logging::info(&format!(
                "Removed old auto-start entries: {} (replaced by {})",
                removed.join(", "),
                autostart::VALUE_NAME
            ));
        }
        if let Ok(exe) = std::env::current_exe() {
            let res = if store.user.settings.start_on_boot {
                autostart::set_enabled(true, &exe)
            } else {
                autostart::set_enabled(false, &exe)
            };
            match res {
                Ok(()) => logging::info(&format!(
                    "Auto-start entry {}: {}",
                    if store.user.settings.start_on_boot { "set" } else { "removed" },
                    autostart::current().unwrap_or_else(|| "-".into())
                )),
                Err(e) => logging::error(&format!("Could not update auto-start entry: {e}")),
            }
        }
    }

    let force_show = args.iter().any(|a| a == "--show");
    let start_minimised =
        !force_show && (args.iter().any(|a| a == "--minimised") || store.user.settings.start_minimised);
    logging::info(&format!("Start minimised: {start_minimised}"));

    let engine = engine::spawn_engine(store);

    let icon = icon::icon_data();
    let viewport = egui::ViewportBuilder::default()
        .with_title(APP_NAME)
        .with_inner_size([1180.0, 760.0])
        .with_min_inner_size([980.0, 620.0])
        .with_icon(icon)
        .with_visible(!start_minimised);
    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        ..Default::default()
    };
    let result = eframe::run_native(
        APP_NAME,
        options,
        Box::new(move |cc| Ok(Box::new(app::MamApp::new(cc, engine, start_minimised)))),
    );
    if let Err(e) = result {
        logging::error(&format!("UI error: {e}"));
    }
    logging::info("Shutting down");
}
