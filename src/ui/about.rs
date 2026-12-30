//! About page: identity, credits, plus/minus compared to MIDI Mixer 2.7.3
//! and diagnostics.

use eframe::egui::{self, RichText, Ui};

use super::theme::*;
use super::UiState;
use crate::config::{APP_NAME, APP_SHORT, APP_VERSION, UPSTREAM_VERSION};
use crate::engine::{EngineHandle, Snapshot};
use crate::i18n::{tr, tr_fmt};
use crate::logging;
use crate::updater;

pub const GITHUB_USER_URL: &str = "https://github.com/justfarissss";
pub const GITHUB_REPO_URL: &str = "https://github.com/justfarissss/mixer-application-midi";

pub fn show(ui: &mut Ui, _st: &mut UiState, snap: &Snapshot, eng: &EngineHandle) {
    egui::ScrollArea::vertical()
        .id_salt("about-page")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            panel(ui, |ui| {
                ui.horizontal(|ui| {
                    app_icon(ui, 34.0);
                    ui.label(RichText::new(APP_NAME).size(22.0).strong().color(c_text()));
                    status(ui, APP_SHORT, c_accent());
                    status(ui, &format!("v{}", APP_VERSION), c_accent());
                    status(ui, "RUST", c_muted());
                });
                ui.add_space(3.0);
                ui.label(
                    RichText::new(tr_fmt(
                        "Lightweight native Rust reimplementation of MIDI Mixer v{}: one small executable, no Electron, no .NET helper, no telemetry.",
                        &[UPSTREAM_VERSION],
                    ))
                    .size(13.0)
                    .color(c_text()),
                );
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(tr("Created by")).size(11.5).color(c_muted()));
                    ui.label(RichText::new("F4R1S").strong().color(c_accent()));
                    ui.hyperlink_to(
                        RichText::new("github.com/justfarissss").size(11.5),
                        GITHUB_USER_URL,
                    );
                    ui.label(RichText::new("·").size(11.5).color(c_muted()));
                    ui.hyperlink_to(
                        RichText::new("mixer-application-midi").size(11.5),
                        GITHUB_REPO_URL,
                    );
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(tr("Built with")).size(11.5).color(c_muted()));
                    ui.label(RichText::new("OpenCode").strong().color(c_text()));
                    ui.label(
                        RichText::new(tr(
                            "(AI coding agent) – reverse engineered from MIDI Mixer 2.7.3 by Jack Williams (midi-mixer.com), rebuilt in Rust with egui + WASAPI + midir.",
                        ))
                        .size(11.5)
                        .color(c_muted()),
                    );
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("MIT License").size(11.5).color(c_muted()));
                    ui.label(RichText::new("· Copyright (c) 2026 F4R1S").size(11.5).color(c_muted()));
                });
            });
            ui.add_space(6.0);

            ui.columns(2, |cols| {
                panel(&mut cols[0], |ui| {
                    section_title(ui, tr("Plus (advantages)"));
                    for key in PLUS_KEYS {
                        ui.horizontal_top(|ui| {
                            ui.label(RichText::new("+").color(c_ok()).strong());
                            ui.add(egui::Label::new(RichText::new(tr(key)).size(12.0).color(c_text())).wrap());
                        });
                    }
                });
                panel(&mut cols[1], |ui| {
                    section_title(ui, tr("Minus (limitations)"));
                    for key in MINUS_KEYS {
                        ui.horizontal_top(|ui| {
                            ui.label(RichText::new("−").color(c_accent()).strong());
                            ui.add(egui::Label::new(RichText::new(tr(key)).size(12.0).color(c_text())).wrap());
                        });
                    }
                });
            });
            ui.add_space(6.0);

            panel(ui, |ui| {
                section_title(ui, tr("Data & configuration"));
                for line in [
                    format!("{} {}", tr("Config:"), snap.config.dir.join("user-settings.json").display()),
                    format!("{} {}", tr("Profiles:"), snap.config.dir.join("profiles").display()),
                    format!(
                        "{} {}",
                        tr("Log:"),
                        logging::log_path()
                            .map(|p| p.display().to_string())
                            .unwrap_or_else(|| "-".into())
                    ),
                ] {
                    ui.label(RichText::new(line).monospace().size(11.5).color(c_muted()));
                }
            });
            ui.add_space(6.0);

            panel(ui, |ui| {
                section_title(ui, tr("Diagnostics"));
                match &snap.audio_error {
                    Some(e) => {
                        ui.colored_label(c_danger(), format!("Audio error: {e}"));
                    }
                    None => {
                        status(ui, tr("Audio: OK (WASAPI direct, no helper process)"), c_ok());
                    }
                }
                muted(
                    ui,
                    &tr_fmt(
                        "MIDI inputs: {} · MIDI outputs: {} · Active profiles: {} · Config revision: {}",
                        &[
                            &snap.midi_ports.inputs.len().to_string(),
                            &snap.midi_ports.outputs.len().to_string(),
                            &snap.active.len().to_string(),
                            &snap.config_rev.to_string(),
                        ],
                    ),
                );
                muted(
                    ui,
                    &format!(
                        "{} {} · {} {}",
                        tr("Update channel:"),
                        updater::REPO,
                        tr("Auto-update:"),
                        tr("ON")
                    ),
                );
                if ghost_button(ui, tr("Refresh MIDI ports")).clicked() {
                    let _ = eng.tx_cmd.send(crate::engine::EngineCmd::RefreshMidiPorts);
                }
            });
        });
}

pub const PLUS_KEYS: &[&str] = &[
    "Tiny: a single ~7 MB .exe instead of ~320 MB installed (Electron + app.asar + .NET Core bundle).",
    "Light: ~74 MB RAM in the tray, ~85–89 MB with the UI open (Electron build: ~536 MB across 7 processes).",
    "Low CPU: direct WASAPI + WinMM in one process; no Electron main process / .NET helper ping-pong.",
    "Auto-update from GitHub Releases is always on: silent at startup, “Update now / Later” while running.",
    "No telemetry: no crash reporter, no analytics, no account, no ads. The network is only used for GitHub Releases.",
    "Same config files as MIDI Mixer 2.7.3 (user-settings.json + profiles/<id>/spec.json) – existing mappings are kept.",
    "Universal: no bundled device presets; add Fader / Button / Indicator controls for any MIDI controller, with MIDI learn.",
    "Multiple MIDI controllers at once: extra MIDI inputs per profile, and several profiles can be active together.",
    "Controller presets auto-load: each profile is saved per controller and loads when that controller is connected.",
    "Auto-start at Windows boot directly into the tray (replaces the original app's Run entry).",
    "Path following: Discord / Roblox / WebView2 assignment paths update themselves after app updates.",
    "Smooth 60 Hz peak meters and OSD, transparent click-through OSD, real monitor names from EDID.",
    "Dark and light theme (the light theme follows the original MIDI Mixer look) and English / Bahasa Indonesia UI.",
    "Full source code, licence and releases are public on GitHub.",
];

pub const MINUS_KEYS: &[&str] = &[
    "MIDI Mixer Node.js plugins (plugin-obs, plugin-hue, plugin-discord, …) are not supported.",
    "Account / MIDI Mixer Plus / share links / profile sharing are not available (online services of the original).",
    "Plugin-type assignments are read but do nothing.",
    "OSD monitor is stored as the Windows device name (e.g. \\\\.\\DISPLAY1); an old Electron numeric display id falls back to the main display until you pick a monitor in Settings.",
    "Windows 10/11 x64 only.",
    "Rebuilt UI (egui) – it follows the MIDI Mixer look (dark purple, yellow accent) but is not pixel-identical to the Electron/Vue interface.",
    "Device/app icons are not extracted from .exe files; apps are shown by name and colour.",
    "No bundled device presets – you map the controls of your controller yourself (MIDI learn makes it quick).",
];
