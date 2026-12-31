//! Installer and uninstaller for Mixer Application MIDI (MAM).
//!
//! * `mam.exe --install` (or an exe named `*Setup*.exe` / `*Installer*.exe`)
//!   opens the installer window.
//! * `mam.exe --uninstall` opens the uninstaller window.
//! * `--install --silent --dir <folder> [--no-shortcuts] [--run]` and
//!   `--uninstall --silent [--remove-config]` do the same without UI.
//!
//! The installer copies the running executable to the chosen folder, registers
//! an "Apps & features" entry under
//! `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\MixerApplicationMIDI`,
//! creates Start Menu / Desktop shortcuts and registers auto-start for the
//! installed copy.

use std::ffi::c_void;
use std::path::{Path, PathBuf};

use eframe::egui::{self, RichText};
use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

use crate::autostart;
use crate::config::{APP_NAME, APP_SHORT, APP_VERSION};
use crate::file_dialog::ComApt;
use crate::icon;
use crate::logging;
use crate::ui::theme;

pub const UNINSTALL_SUBKEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Uninstall\MixerApplicationMIDI";
pub const SHORTCUT_FILE_NAME: &str = "Mixer Application MIDI.lnk";
pub const INSTALLED_EXE_NAME: &str = "mam.exe";
pub const REPO_URL: &str = "https://github.com/justfarissss/mixer-application-midi";

/// Default install folder: `%LOCALAPPDATA%\Programs\MixerApplicationMIDI`
/// (no administrator rights needed).
pub fn default_install_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("Programs").join("MixerApplicationMIDI")
}

/// True when an executable file name looks like a setup program
/// (`MAM-Setup.exe`, `Mixer Application MIDI Installer.exe`, …).
pub fn is_setup_name(name: &str) -> bool {
    let n = name.to_lowercase();
    n.contains("setup") || n.contains("installer")
}

// ---------------------------------------------------------------------------
// Registry (Apps & features entry)
// ---------------------------------------------------------------------------

pub fn write_uninstall_entry(dir: &Path, exe: &Path, size_kb: u32) -> Result<(), String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu
        .create_subkey(UNINSTALL_SUBKEY)
        .map_err(|e| format!("Cannot write uninstall registry key: {e}"))?;
    let set = |name: &str, value: &str| -> Result<(), String> {
        key.set_value(name, &value.to_string())
            .map_err(|e| format!("Cannot write registry value {name}: {e}"))
    };
    set("DisplayName", APP_NAME)?;
    set("DisplayVersion", APP_VERSION)?;
    set("Publisher", "F4R1S")?;
    set("DisplayIcon", &exe.display().to_string())?;
    set("InstallLocation", &dir.display().to_string())?;
    set("UninstallString", &format!("\"{}\" --uninstall", exe.display()))?;
    set("QuietUninstallString", &format!("\"{}\" --uninstall --silent", exe.display()))?;
    set("InstallDate", &chrono::Local::now().format("%Y%m%d").to_string())?;
    set("URLInfoAbout", REPO_URL)?;
    let _ = key.set_value("NoModify", &1u32);
    let _ = key.set_value("NoRepair", &1u32);
    let _ = key.set_value("EstimatedSize", &size_kb);
    Ok(())
}

pub fn read_uninstall_entry() -> Option<(PathBuf, String)> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let key = hkcu.open_subkey(UNINSTALL_SUBKEY).ok()?;
    let loc: String = key.get_value("InstallLocation").ok()?;
    let ver: String = key.get_value("DisplayVersion").unwrap_or_default();
    Some((PathBuf::from(loc), ver))
}

pub fn remove_uninstall_entry() -> bool {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    hkcu.delete_subkey_all(UNINSTALL_SUBKEY).is_ok()
}

// ---------------------------------------------------------------------------
// Shortcuts
// ---------------------------------------------------------------------------

pub fn start_menu_shortcut_path() -> Option<PathBuf> {
    known_folder(&windows::Win32::UI::Shell::FOLDERID_Programs).map(|p| p.join(SHORTCUT_FILE_NAME))
}

pub fn desktop_shortcut_path() -> Option<PathBuf> {
    known_folder(&windows::Win32::UI::Shell::FOLDERID_Desktop).map(|p| p.join(SHORTCUT_FILE_NAME))
}

fn known_folder(id: &windows::core::GUID) -> Option<PathBuf> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{SHGetKnownFolderPath, KF_FLAG_DEFAULT};
    unsafe {
        let pw = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let s = pw.to_string().ok();
        CoTaskMemFree(Some(pw.0 as *const c_void));
        s.map(PathBuf::from)
    }
}

pub fn create_shortcut(
    lnk: &Path,
    target: &Path,
    working_dir: &Path,
    description: &str,
) -> Result<(), String> {
    use windows::core::{BSTR, Interface, PCWSTR};
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER, IPersistFile};
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};

    let _apt = ComApt::new();
    if let Some(parent) = lnk.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    unsafe {
        let link: IShellLinkW =
            CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(|e| e.to_string())?;
        link.SetPath(&BSTR::from(target.display().to_string()))
            .map_err(|e| format!("SetPath: {e}"))?;
        link.SetWorkingDirectory(&BSTR::from(working_dir.display().to_string()))
            .map_err(|e| format!("SetWorkingDirectory: {e}"))?;
        link.SetDescription(&BSTR::from(description.to_string()))
            .map_err(|e| format!("SetDescription: {e}"))?;
        link.SetIconLocation(&BSTR::from(target.display().to_string()), 0)
            .map_err(|e| format!("SetIconLocation: {e}"))?;
        let persist: IPersistFile = link.cast().map_err(|e| e.to_string())?;
        let wide: Vec<u16> = lnk
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        persist
            .Save(PCWSTR(wide.as_ptr()), true)
            .map_err(|e| format!("Save shortcut: {e}"))?;
    }
    Ok(())
}

use std::os::windows::ffi::OsStrExt;

// ---------------------------------------------------------------------------
// Install / uninstall
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct InstallOptions {
    pub dir: PathBuf,
    pub start_menu: bool,
    pub desktop: bool,
    pub run_after: bool,
}

impl Default for InstallOptions {
    fn default() -> Self {
        Self {
            dir: default_install_dir(),
            start_menu: true,
            desktop: true,
            run_after: true,
        }
    }
}

/// Install (or upgrade) Mixer Application MIDI into `opts.dir`.
/// Returns the path of the installed executable.
pub fn install(opts: &InstallOptions) -> Result<PathBuf, String> {
    if opts.dir.as_os_str().is_empty() {
        return Err("Installation folder is empty".into());
    }
    let dir = opts.dir.clone();
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("Cannot create folder \"{}\": {e}", dir.display()))?;
    // Check that the folder is writable before copying anything.
    let probe = dir.join(format!(".mam-write-test-{}", std::process::id()));
    match std::fs::write(&probe, b"ok") {
        Ok(()) => {
            let _ = std::fs::remove_file(&probe);
        }
        Err(e) => {
            return Err(format!(
                "Cannot write to \"{}\": {e}. Choose another folder (for example the default under your user profile).",
                dir.display()
            ));
        }
    }

    let target = dir.join(INSTALLED_EXE_NAME);
    let source = std::env::current_exe().map_err(|e| format!("Cannot find own executable: {e}"))?;
    let same = crate::config::path_key(&source.display().to_string())
        == crate::config::path_key(&target.display().to_string());
    if !same {
        if target.exists() {
            let killed = crate::actions::kill_process_by_exe(&target.display().to_string());
            if killed > 0 {
                logging::info(&format!(
                    "Installer: stopped {killed} running instance(s) of {}",
                    target.display()
                ));
                std::thread::sleep(std::time::Duration::from_millis(500));
            }
        }
        std::fs::copy(&source, &target)
            .map_err(|e| format!("Cannot copy to \"{}\": {e}", target.display()))?;
        logging::info(&format!("Installer: copied {} -> {}", source.display(), target.display()));
    }
    let size_kb = std::fs::metadata(&target).map(|m| (m.len() / 1024) as u32).unwrap_or(0);
    write_uninstall_entry(&dir, &target, size_kb)?;

    // Shortcuts
    if let Some(p) = start_menu_shortcut_path() {
        if opts.start_menu {
            create_shortcut(&p, &target, &dir, "Mixer Application MIDI (MAM)")?;
        } else {
            let _ = std::fs::remove_file(&p);
        }
    }
    if let Some(p) = desktop_shortcut_path() {
        if opts.desktop {
            create_shortcut(&p, &target, &dir, "Mixer Application MIDI (MAM)")?;
        } else {
            let _ = std::fs::remove_file(&p);
        }
    }

    // Auto-start points at the installed copy; old entries are removed.
    let _ = autostart::remove_legacy();
    if let Err(e) = autostart::set_enabled(true, &target) {
        logging::warn(&format!("Installer: could not set auto-start: {e}"));
    }

    logging::info(&format!("Installer: installed to {}", target.display()));

    if opts.run_after {
        use std::os::windows::process::CommandExt;
        let mut cmd = std::process::Command::new(&target);
        cmd.arg("--show");
        const DETACHED_PROCESS: u32 = 0x00000008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x00000200;
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
        cmd.spawn()
            .map_err(|e| format!("Installed, but could not start the application: {e}"))?;
        logging::info("Installer: started the installed application");
    }
    Ok(target)
}

/// Uninstall: remove shortcuts, auto-start entries, the "Apps & features"
/// entry and the installed files.
pub fn uninstall(remove_config: bool) -> Result<(), String> {
    let cur_exe = std::env::current_exe().ok();
    let dir = read_uninstall_entry()
        .map(|(d, _)| d)
        .or_else(|| {
            cur_exe
                .as_ref()
                .and_then(|p| p.parent())
                .map(|p| p.to_path_buf())
        })
        .unwrap_or_else(default_install_dir);

    if let Some(p) = start_menu_shortcut_path() {
        let _ = std::fs::remove_file(p);
    }
    if let Some(p) = desktop_shortcut_path() {
        let _ = std::fs::remove_file(p);
    }
    let _ = autostart::remove_legacy();
    let _ = autostart::set_enabled(false, Path::new(""));
    remove_uninstall_entry();

    if remove_config {
        let cfg = crate::config::config_dir();
        let _ = std::fs::remove_dir_all(&cfg);
        logging::info(&format!("Uninstaller: removed config folder {}", cfg.display()));
    }

    let cur_in_dir = match (&cur_exe, cur_exe.as_ref().and_then(|p| p.parent())) {
        (Some(_), Some(parent)) => {
            crate::config::path_key(&parent.display().to_string())
                == crate::config::path_key(&dir.display().to_string())
        }
        _ => false,
    };
    if dir.exists() {
        if cur_in_dir {
            // Delete all other files now, and let cmd.exe remove the folder
            // (including the running exe) a moment after this process exits.
            if let Ok(entries) = std::fs::read_dir(&dir) {
                let self_name = cur_exe
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                for e in entries.flatten() {
                    if e.file_name().to_string_lossy() == self_name {
                        continue;
                    }
                    let p = e.path();
                    if p.is_dir() {
                        let _ = std::fs::remove_dir_all(&p);
                    } else {
                        let _ = std::fs::remove_file(&p);
                    }
                }
            }
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x08000000;
            // Separate arguments on purpose: Rust quotes each argument itself, so
            // cmd.exe sees: ping -n 3 127.0.0.1 > nul & rmdir /s /q "<dir>"
            let mut cmd = std::process::Command::new("cmd.exe");
            cmd.arg("/C")
                .arg("ping")
                .arg("-n")
                .arg("3")
                .arg("127.0.0.1")
                .arg(">")
                .arg("nul")
                .arg("&")
                .arg("rmdir")
                .arg("/s")
                .arg("/q")
                .arg(&dir);
            cmd.creation_flags(CREATE_NO_WINDOW);
            cmd.spawn()
                .map_err(|e| format!("Cannot schedule folder removal: {e}"))?;
        } else {
            std::fs::remove_dir_all(&dir)
                .map_err(|e| format!("Cannot remove \"{}\": {e}", dir.display()))?;
        }
    }
    logging::info("Uninstaller: removed Mixer Application MIDI");
    Ok(())
}

// ---------------------------------------------------------------------------
// Installer / uninstaller UI (egui)
// ---------------------------------------------------------------------------

#[derive(Clone, PartialEq, Eq)]
enum Stage {
    Options,
    Working,
    Done,
    Failed,
}

struct InstallerApp {
    dir: String,
    start_menu: bool,
    desktop: bool,
    run_after: bool,
    stage: Stage,
    message: String,
    installed_exe: Option<PathBuf>,
    launched: bool,
}

impl InstallerApp {
    fn new() -> Self {
        Self {
            dir: default_install_dir().display().to_string(),
            start_menu: true,
            desktop: true,
            run_after: true,
            stage: Stage::Options,
            message: String::new(),
            installed_exe: None,
            launched: false,
        }
    }

    fn do_install(&mut self) {
        self.stage = Stage::Working;
        let opts = InstallOptions {
            dir: PathBuf::from(self.dir.trim()),
            start_menu: self.start_menu,
            desktop: self.desktop,
            run_after: self.run_after,
        };
        match install(&opts) {
            Ok(exe) => {
                self.installed_exe = Some(exe);
                self.launched = opts.run_after;
                self.message = String::new();
                self.stage = Stage::Done;
            }
            Err(e) => {
                self.message = e;
                self.stage = Stage::Failed;
            }
        }
    }

    fn launch_installed(&mut self) {
        if let Some(exe) = &self.installed_exe {
            use std::os::windows::process::CommandExt;
            const DETACHED_PROCESS: u32 = 0x00000008;
            const CREATE_NEW_PROCESS_GROUP: u32 = 0x00000200;
            let mut cmd = std::process::Command::new(exe);
            cmd.arg("--show");
            cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
            match cmd.spawn() {
                Ok(_) => self.launched = true,
                Err(e) => {
                    self.message = format!("Could not start the application: {e}");
                    self.stage = Stage::Failed;
                }
            }
        }
    }
}

impl eframe::App for InstallerApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        let bg = theme::c_bg();
        [bg.r() as f32 / 255.0, bg.g() as f32 / 255.0, bg.b() as f32 / 255.0, 1.0]
    }

    fn ui(&mut self, root_ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = root_ui.ctx().clone();
        theme::apply_style(&ctx);

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(theme::c_bg())
                    .inner_margin(egui::Margin::same(22)),
            )
            .show(root_ui, |ui| {
                // Header
                ui.horizontal(|ui| {
                    theme::app_icon(ui, 46.0);
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.label(
                            RichText::new(APP_NAME)
                                .size(22.0)
                                .strong()
                                .color(theme::c_text()),
                        );
                        ui.label(
                            RichText::new(format!(
                                "{} · Installer · v{}",
                                APP_SHORT, APP_VERSION
                            ))
                            .size(12.0)
                            .color(theme::c_accent()),
                        );
                    });
                });
                ui.add_space(10.0);

                match self.stage {
                    Stage::Options => {
                        ui.label(
                            RichText::new(
                                "Install Mixer Application MIDI on this computer. It controls app and device volume with any MIDI controller.",
                            )
                            .size(13.0)
                            .color(theme::c_muted()),
                        );
                        ui.add_space(12.0);

                        theme::section_title(ui, "Install location");
                        ui.add_space(2.0);
                        ui.horizontal(|ui| {
                            let w = ui.available_width();
                            ui.add_sized(
                                [w - 190.0, 28.0],
                                egui::TextEdit::singleline(&mut self.dir),
                            );
                            if theme::ghost_button(ui, "Browse…").clicked() {
                                if let Some(folder) =
                                    crate::file_dialog::pick_folder("Choose the installation folder")
                                {
                                    self.dir = folder;
                                }
                            }
                            if theme::ghost_button(ui, "Default").clicked() {
                                self.dir = default_install_dir().display().to_string();
                            }
                        });
                        ui.add_space(2.0);
                        theme::muted(
                            ui,
                            &format!("Default: {}", default_install_dir().display()),
                        );
                        ui.add_space(12.0);

                        theme::section_title(ui, "Options");
                        ui.add_space(2.0);
                        ui.checkbox(&mut self.start_menu, "Create a Start Menu shortcut");
                        ui.checkbox(&mut self.desktop, "Create a Desktop shortcut");
                        ui.checkbox(&mut self.run_after, "Run Mixer Application MIDI after installing");
                        ui.add_space(4.0);
                        theme::muted_wrapped(
                            ui,
                            "The installer also registers Mixer Application MIDI in Windows “Apps & features” (with an uninstaller) and sets it to start with Windows in the system tray.",
                        );

                        ui.add_space(18.0);
                        ui.horizontal(|ui| {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if theme::ok_button(ui, "Install").clicked() {
                                    self.do_install();
                                }
                                if theme::ghost_button(ui, "Cancel").clicked() {
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                }
                            });
                        });
                    }
                    Stage::Working => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label("Installing…");
                        });
                        ctx.request_repaint();
                    }
                    Stage::Done => {
                        ui.label(
                            RichText::new("Mixer Application MIDI has been installed.")
                                .size(16.0)
                                .strong()
                                .color(theme::c_ok()),
                        );
                        if let Some(exe) = &self.installed_exe {
                            ui.add_space(4.0);
                            theme::muted(ui, &format!("Installed to: {}", exe.display()));
                        }
                        ui.add_space(6.0);
                        if self.launched {
                            ui.label(
                                RichText::new("Mixer Application MIDI was started.")
                                    .size(13.0)
                                    .color(theme::c_text()),
                            );
                        }
                        ui.add_space(16.0);
                        ui.horizontal(|ui| {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if theme::ok_button(ui, "Finish").clicked() {
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                }
                                if !self.launched && theme::ghost_button(ui, "Launch now").clicked() {
                                    self.launch_installed();
                                }
                            });
                        });
                    }
                    Stage::Failed => {
                        ui.label(
                            RichText::new("Installation failed")
                                .size(16.0)
                                .strong()
                                .color(theme::c_danger()),
                        );
                        ui.add_space(4.0);
                        ui.label(RichText::new(&self.message).size(13.0).color(theme::c_text()));
                        ui.add_space(16.0);
                        ui.horizontal(|ui| {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if theme::ghost_button(ui, "Close").clicked() {
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                }
                                if theme::ok_button(ui, "Back").clicked() {
                                    self.stage = Stage::Options;
                                }
                            });
                        });
                    }
                }
            });
    }
}

pub fn run_installer_ui() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(format!("{} – Installer", APP_NAME))
            .with_inner_size([640.0, 470.0])
            .with_min_inner_size([560.0, 420.0])
            .with_icon(icon::icon_data())
            .with_resizable(false),
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        APP_NAME,
        options,
        Box::new(|cc| {
            theme::apply_style(&cc.egui_ctx);
            Ok(Box::new(InstallerApp::new()))
        }),
    )
}

// ---------------------------------------------------------------------------
// Uninstaller UI
// ---------------------------------------------------------------------------

struct UninstallerApp {
    dir: String,
    remove_config: bool,
    stage: Stage,
    message: String,
}

impl UninstallerApp {
    fn new() -> Self {
        let dir = read_uninstall_entry()
            .map(|(d, _)| d)
            .unwrap_or_else(default_install_dir);
        Self {
            dir: dir.display().to_string(),
            remove_config: false,
            stage: Stage::Options,
            message: String::new(),
        }
    }

    fn do_uninstall(&mut self) {
        self.stage = Stage::Working;
        match uninstall(self.remove_config) {
            Ok(()) => self.stage = Stage::Done,
            Err(e) => {
                self.message = e;
                self.stage = Stage::Failed;
            }
        }
    }
}

impl eframe::App for UninstallerApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        let bg = theme::c_bg();
        [bg.r() as f32 / 255.0, bg.g() as f32 / 255.0, bg.b() as f32 / 255.0, 1.0]
    }

    fn ui(&mut self, root_ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = root_ui.ctx().clone();
        theme::apply_style(&ctx);
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(theme::c_bg())
                    .inner_margin(egui::Margin::same(22)),
            )
            .show(root_ui, |ui| {
                ui.horizontal(|ui| {
                    theme::app_icon(ui, 42.0);
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.label(RichText::new(APP_NAME).size(20.0).strong().color(theme::c_text()));
                        ui.label(
                            RichText::new(format!("{} · Uninstaller", APP_SHORT))
                                .size(12.0)
                                .color(theme::c_accent()),
                        );
                    });
                });
                ui.add_space(12.0);
                match self.stage {
                    Stage::Options => {
                        ui.label(
                            RichText::new("This will remove Mixer Application MIDI from this computer.")
                                .size(13.5)
                                .color(theme::c_text()),
                        );
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Installed at:").size(12.0).color(theme::c_muted()));
                            ui.label(RichText::new(&self.dir).size(12.0).color(theme::c_text()));
                        });
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new("It removes:")
                                .size(12.5)
                                .strong()
                                .color(theme::c_text()),
                        );
                        for item in [
                            "the installed program files",
                            "the Start Menu and Desktop shortcuts",
                            "the auto-start entry (Mixer Application MIDI)",
                            "the entry in Windows “Apps & features”",
                        ] {
                            ui.horizontal(|ui| {
                                theme::dot(ui, theme::c_muted());
                                ui.label(RichText::new(item).size(12.5).color(theme::c_muted()));
                            });
                        }
                        ui.add_space(8.0);
                        ui.checkbox(
                            &mut self.remove_config,
                            "Also delete settings and profiles (%APPDATA%\\midi-mixer-app)",
                        );
                        ui.add_space(18.0);
                        ui.horizontal(|ui| {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if theme::danger_button(ui, "Uninstall").clicked() {
                                    self.do_uninstall();
                                }
                                if theme::ghost_button(ui, "Cancel").clicked() {
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                }
                            });
                        });
                    }
                    Stage::Working => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label("Uninstalling…");
                        });
                        ctx.request_repaint();
                    }
                    Stage::Done => {
                        ui.label(
                            RichText::new("Mixer Application MIDI has been uninstalled.")
                                .size(16.0)
                                .strong()
                                .color(theme::c_ok()),
                        );
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if theme::ok_button(ui, "Close").clicked() {
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                }
                            });
                        });
                    }
                    Stage::Failed => {
                        ui.label(
                            RichText::new("Uninstall failed")
                                .size(16.0)
                                .strong()
                                .color(theme::c_danger()),
                        );
                        ui.add_space(4.0);
                        ui.label(RichText::new(&self.message).size(13.0).color(theme::c_text()));
                        ui.add_space(12.0);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if theme::ghost_button(ui, "Close").clicked() {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                        });
                    }
                }
            });
    }
}

pub fn run_uninstaller_ui() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(format!("{} – Uninstall", APP_NAME))
            .with_inner_size([620.0, 430.0])
            .with_min_inner_size([560.0, 400.0])
            .with_icon(icon::icon_data())
            .with_resizable(false),
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        APP_NAME,
        options,
        Box::new(|cc| {
            theme::apply_style(&cc.egui_ctx);
            Ok(Box::new(UninstallerApp::new()))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_dir_is_under_localappdata() {
        let d = default_install_dir();
        assert_eq!(d.file_name().unwrap().to_string_lossy(), "MixerApplicationMIDI");
        assert!(d
            .to_string_lossy()
            .to_lowercase()
            .ends_with("\\programs\\mixerapplicationmidi"));
    }

    #[test]
    fn setup_names() {
        assert!(is_setup_name("MAM-Setup.exe"));
        assert!(is_setup_name("Mixer Application MIDI Installer.exe"));
        assert!(!is_setup_name("mam.exe"));
    }
}