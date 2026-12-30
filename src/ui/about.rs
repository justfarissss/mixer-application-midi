//! About page: identity, credits and plus/minus compared to MIDI Mixer 2.7.3.

use eframe::egui::{self, RichText, Ui};

use super::theme::*;
use super::UiState;
use crate::config::{APP_NAME, APP_VERSION, UPSTREAM_VERSION};
use crate::engine::{EngineHandle, Snapshot};
use crate::logging;

pub fn show(ui: &mut Ui, _st: &mut UiState, snap: &Snapshot, eng: &EngineHandle) {
    egui::ScrollArea::vertical()
        .id_salt("about-page")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            panel(ui, |ui| {
                ui.horizontal(|ui| {
                    app_icon(ui, 34.0);
                    ui.label(RichText::new(APP_NAME).size(22.0).strong().color(TEXT));
                    status(ui, crate::config::APP_SHORT, ACCENT);
                    status(ui, &format!("v{}", APP_VERSION), ACCENT);
                    status(ui, "RUST", MUTED);
                });
                ui.add_space(3.0);
                ui.label(
                    RichText::new(format!(
                        "Mixer Application MIDI (MAM) – lightweight native Rust reimplementation of MIDI Mixer v{}: one small executable, no Electron, no .NET helper, no auto-update, no telemetry.",
                        UPSTREAM_VERSION
                    ))
                    .size(13.0)
                    .color(TEXT),
                );
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Created by").size(11.5).color(MUTED));
                    ui.label(RichText::new("F4R1S").strong().color(ACCENT));
                    ui.label(RichText::new("· github.com/justfarissss").size(11.5).color(MUTED));
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Built with").size(11.5).color(MUTED));
                    ui.label(RichText::new("OpenCode").strong().color(TEXT));
                    ui.label(
                        RichText::new("(AI coding agent) – reverse engineered from MIDI Mixer 2.7.3 by Jack Williams (midi-mixer.com), rebuilt in Rust with egui + WASAPI + midir.")
                            .size(11.5)
                            .color(MUTED),
                    );
                });
            });
            ui.add_space(6.0);

            ui.columns(2, |cols| {
                panel(&mut cols[0], |ui| {
                    section_title(ui, "Plus (advantages)");
                    for line in [
                        "Tiny: a single ~7 MB .exe instead of ~320 MB installed (Electron + app.asar + .NET Core bundle).",
                        "Light: ~74 MB RAM in the tray, ~80–87 MB with the UI open (Electron build: ~536 MB across 7 processes).",
                        "Low CPU: direct WASAPI + WinMM in one process; no Electron main process / .NET helper ping-pong.",
                        "Zero network access: no auto-updater, no Sentry, no Google Analytics, no Firebase login, no share links, no Headway widget.",
                        "Updates only when you decide: there is no updater and no connection to the original release channels.",
                        "Same config files as MIDI Mixer 2.7.3 (user-settings.json + profiles/<id>/spec.json) – existing mappings are kept.",
                        "Universal: no bundled device presets; add Fader / Button / Indicator controls for any MIDI controller, with MIDI learn.",
                        "Multiple MIDI controllers at once: extra MIDI inputs per profile, and several profiles can be active together.",
                        "Controller presets auto-load: each profile is saved per controller and loads when that controller is connected.",
                        "Auto-start at Windows boot directly into the tray (replaces the original app's Run entry).",
                        "Path following: Discord / Roblox / WebView2 assignment paths update themselves after app updates.",
                        "Smooth 60 Hz peak meters and OSD with fade/slide animation, transparent click-through OSD, real monitor names from EDID.",
                    ] {
                        ui.horizontal_top(|ui| {
                            ui.label(RichText::new("+").color(OK).strong());
                            ui.add(egui::Label::new(RichText::new(line).size(12.0).color(TEXT)).wrap());
                        });
                    }
                });
                panel(&mut cols[1], |ui| {
                    section_title(ui, "Minus (limitations)");
                    for line in [
                        "MIDI Mixer Node.js plugins (plugin-obs, plugin-hue, plugin-discord, …) are not supported.",
                        "Account / MIDI Mixer Plus / share links / profile sharing are not available (online services of the original).",
                        "Plugin-type assignments are read but do nothing.",
                        "OSD monitor is stored as the Windows device name (e.g. \\\\.\\DISPLAY1); an old Electron numeric display id falls back to the main display until you pick a monitor in Settings.",
                        "Windows 10/11 x64 only.",
                        "Rebuilt UI (egui) – it follows the MIDI Mixer look (dark purple, yellow accent) but is not pixel-identical to the Electron/Vue interface.",
                        "Device/app icons are not extracted from .exe files; apps are shown by name and colour.",
                    ] {
                        ui.horizontal_top(|ui| {
                            ui.label(RichText::new("−").color(ACCENT).strong());
                            ui.add(egui::Label::new(RichText::new(line).size(12.0).color(TEXT)).wrap());
                        });
                    }
                });
            });
            ui.add_space(6.0);

            panel(ui, |ui| {
                section_title(ui, "Data & configuration");
                for line in [
                    format!("Config: {}", snap.config.dir.join("user-settings.json").display()),
                    format!("Profiles: {}", snap.config.dir.join("profiles").display()),
                    format!(
                        "Log: {}",
                        logging::log_path()
                            .map(|p| p.display().to_string())
                            .unwrap_or_else(|| "-".into())
                    ),
                ] {
                    ui.label(RichText::new(line).monospace().size(11.5).color(MUTED));
                }
            });
            ui.add_space(6.0);

            panel(ui, |ui| {
                section_title(ui, "Diagnostics");
                match &snap.audio_error {
                    Some(e) => {
                        ui.colored_label(DANGER, format!("Audio error: {e}"));
                    }
                    None => {
                        status(ui, "Audio: OK (WASAPI direct, no helper process)", OK);
                    }
                }
                muted(
                    ui,
                    &format!(
                        "MIDI inputs: {} · MIDI outputs: {} · Active profiles: {} · Config revision: {}",
                        snap.midi_ports.inputs.len(),
                        snap.midi_ports.outputs.len(),
                        snap.active.len(),
                        snap.config_rev
                    ),
                );
                if ghost_button(ui, "Refresh MIDI ports").clicked() {
                    let _ = eng.tx_cmd.send(crate::engine::EngineCmd::RefreshMidiPorts);
                }
            });
        });
}
