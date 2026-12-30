//! Settings page: general app settings, OSD, MIDI passthru, startup,
//! privacy/update status and the log viewer.

use eframe::egui::{self, RichText, Ui};

use super::theme::*;
use super::UiState;
use crate::config::{APP_NAME, APP_VERSION, UPSTREAM_VERSION};
use crate::engine::{EngineCmd, EngineHandle, Snapshot};
use crate::monitors::MonitorInfo;
use super::theme::monitor_label;
use crate::{autostart, logging};

const OSD_POSITIONS: &[(&str, &str)] = &[
    ("topLeft", "Top left"),
    ("topRight", "Top right"),
    ("bottomLeft", "Bottom left"),
    ("bottomRight", "Bottom right"),
];

pub fn show(
    ui: &mut Ui,
    _st: &mut UiState,
    snap: &Snapshot,
    eng: &EngineHandle,
    monitors: &[MonitorInfo],
) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Settings").size(20.0).strong().color(TEXT));
        status(ui, "AUTO-UPDATE OFF", OK);
        status(ui, "NO TELEMETRY", OK);
        status(ui, "NO NETWORK ACCESS", OK);
    });
    ui.add_space(4.0);

    let mut settings = snap.config.user.settings.clone();
    let mut changed = false;

    egui::ScrollArea::vertical()
        .id_salt("settings-page")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.columns(2, |cols| {
                // ================= LEFT COLUMN =================
                let left = &mut cols[0];
                panel(left, |ui| {
                    section_title(ui, "Volume");
                    if toggle(ui, settings.logarithmic, "Logarithmic volume curve") {
                        settings.logarithmic = !settings.logarithmic;
                        changed = true;
                    }
                    muted_wrapped(
                        ui,
                        "More resolution at the low end. Fader position v maps to volume = v ^ steepness.",
                    );
                    ui.horizontal(|ui| {
                        ui.add_enabled_ui(settings.logarithmic, |ui| {
                            ui.label(RichText::new("Steepness").size(12.0).color(MUTED));
                            if ui
                                .add(
                                    egui::Slider::new(&mut settings.logarithmic_curve, 2.0..=10.0)
                                        .step_by(1.0)
                                        .max_decimals(0),
                                )
                                .changed()
                            {
                                changed = true;
                            }
                        });
                    });
                });
                left.add_space(6.0);

                panel(left, |ui| {
                    section_title(ui, "OSD");
                    if toggle(ui, settings.osd.enabled, "Show on-screen display on volume change") {
                        settings.osd.enabled = !settings.osd.enabled;
                        changed = true;
                    }
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Position").size(12.0).color(MUTED));
                        let cur = OSD_POSITIONS
                            .iter()
                            .find(|(id, _)| *id == settings.osd.position)
                            .map(|(_, t)| *t)
                            .unwrap_or("Top left");
                        egui::ComboBox::from_id_salt("osd-position")
                            .selected_text(cur)
                            .width(150.0)
                            .show_ui(ui, |ui| {
                                for (id, title) in OSD_POSITIONS {
                                    if ui.selectable_label(settings.osd.position == *id, *title).clicked() {
                                        settings.osd.position = (*id).to_string();
                                        changed = true;
                                    }
                                }
                            });
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Monitor").size(12.0).color(MUTED));
                        let cur = settings.osd.screen.clone();
                        let cur_label = match &cur {
                            None => "Main display".to_string(),
                            Some(id) => monitors
                                .iter()
                                .find(|m| m.name.eq_ignore_ascii_case(id))
                                .map(monitor_label)
                                .unwrap_or_else(|| "Main display (saved monitor not found)".to_string()),
                        };
                        egui::ComboBox::from_id_salt("osd-screen")
                            .selected_text(cur_label)
                            .width(280.0)
                            .show_ui(ui, |ui| {
                                if ui.selectable_label(cur.is_none(), "Main display").clicked() {
                                    settings.osd.screen = None;
                                    changed = true;
                                }
                                for m in monitors {
                                    let label = monitor_label(m);
                                    if ui.selectable_label(cur.as_deref() == Some(m.name.as_str()), label).clicked() {
                                        settings.osd.screen = Some(m.name.clone());
                                        changed = true;
                                    }
                                }
                            });
                    });
                });
                left.add_space(6.0);

                panel(left, |ui| {
                    section_title(ui, "MIDI");
                    if toggle(ui, settings.auto_load_controllers, "Auto-load controller presets when connected") {
                        settings.auto_load_controllers = !settings.auto_load_controllers;
                        changed = true;
                    }
                    muted_wrapped(
                        ui,
                        "Every profile is a preset for the MIDI controller selected as its input. When the controller is connected, its profile is loaded automatically – plug in two controllers and both profiles work at the same time.",
                    );
                    ui.add_space(3.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Passthru").size(12.0).color(MUTED));
                        let cur = snap.config.user.active_passthru_device.clone().unwrap_or_default();
                        let cur_label = if cur.is_empty() {
                            "No passthrough".to_string()
                        } else {
                            cur.clone()
                        };
                        let mut chosen: Option<String> = None;
                        egui::ComboBox::from_id_salt("passthru-device")
                            .selected_text(cur_label)
                            .width(280.0)
                            .show_ui(ui, |ui| {
                                if ui.selectable_label(cur.is_empty(), "No passthrough").clicked() {
                                    chosen = Some(String::new());
                                }
                                for p in &snap.midi_ports.outputs {
                                    if ui.selectable_label(&cur == p, p).clicked() {
                                        chosen = Some(p.clone());
                                    }
                                }
                            });
                        if let Some(c) = chosen {
                            let dev = if c.is_empty() { None } else { Some(c) };
                            let _ = eng.tx_cmd.send(EngineCmd::SetPassthru(dev));
                        }
                    });
                    muted_wrapped(
                        ui,
                        "Forwards every MIDI message received on an active input to the selected output port.",
                    );
                });

                // ================= RIGHT COLUMN =================
                let right = &mut cols[1];
                panel(right, |ui| {
                    section_title(ui, "Startup");
                    if toggle(ui, settings.start_on_boot, "Start automatically with Windows") {
                        settings.start_on_boot = !settings.start_on_boot;
                        changed = true;
                    }
                    muted_wrapped(
                        ui,
                        "Mixer Application MIDI (MAM) registers itself in HKCU\\…\\Run as “Mixer Application MIDI” with --minimised, replacing the original MIDI Mixer entry. After a Windows boot it is already running in the system tray.",
                    );
                    ui.horizontal(|ui| {
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                        muted(ui, "Run entry:");
                        match autostart::current() {
                            Some(v) => {
                                ui.add(
                                    egui::Label::new(RichText::new(&v).monospace().size(11.5).color(MUTED))
                                        .truncate(),
                                )
                                .on_hover_text(&v);
                            }
                            None => {
                                muted(ui, "not registered");
                            }
                        };
                    });
                    if toggle(ui, settings.start_minimised, "Start minimised to the system tray") {
                        settings.start_minimised = !settings.start_minimised;
                        changed = true;
                    }
                    if toggle(ui, settings.update_heartbeat, "LED heartbeat (150 ms LED refresh + SysEx keep-alive)") {
                        settings.update_heartbeat = !settings.update_heartbeat;
                        changed = true;
                    }
                    if toggle(ui, settings.path_follow, "Follow app paths automatically") {
                        settings.path_follow = !settings.path_follow;
                        changed = true;
                    }
                    muted_wrapped(
                        ui,
                        "Re-binds assignments when an app updates to a new version folder (Discord, Roblox, WebView2, …).",
                    );
                });
                right.add_space(6.0);

                panel(right, |ui| {
                    section_title(ui, "Updates & privacy");
                    ui.horizontal(|ui| {
                        status(ui, "AUTO-UPDATE", OK);
                        status(ui, "TELEMETRY", OK);
                        status(ui, "NETWORK", OK);
                    });
                    ui.label(
                        RichText::new(
                            "Mixer Application MIDI has no updater, no crash reporter and no analytics. It never contacts midi-mixer.com, the original update servers, Sentry, Firebase or Google Analytics. Updates only happen when you replace the executable yourself.",
                        )
                        .size(12.5)
                        .color(TEXT),
                    );
                    ui.add_space(2.0);
                    muted_wrapped(
                        ui,
                        &format!(
                            "{} v{} – Rust reimplementation of MIDI Mixer v{} by Jack Williams (midi-mixer.com).",
                            APP_NAME, APP_VERSION, UPSTREAM_VERSION
                        ),
                    );
                    ui.horizontal(|ui| {
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                        muted(ui, "Config:");
                        let cfg_path = snap.config.dir.display().to_string();
                        ui.add(
                            egui::Label::new(RichText::new(&cfg_path).size(11.5).color(MUTED)).truncate(),
                        )
                        .on_hover_text(&cfg_path);
                        if ghost_button(ui, "Open").clicked() {
                            let _ = crate::actions::run_file(&cfg_path);
                        }
                    });
                    if let Some(log) = logging::log_path() {
                        ui.horizontal(|ui| {
                            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                            muted(ui, "Log:");
                            let log_s = log.display().to_string();
                            ui.add(
                                egui::Label::new(RichText::new(&log_s).size(11.5).color(MUTED)).truncate(),
                            )
                            .on_hover_text(&log_s);
                        });
                    }
                });
                right.add_space(6.0);

                panel(right, |ui| {
                    section_title(ui, "Log");
                    egui::ScrollArea::vertical()
                        .id_salt("log-viewer")
                        .max_height(200.0)
                        .stick_to_bottom(true)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let lines = logging::recent();
                            if lines.is_empty() {
                                muted(ui, "No log entries yet.");
                            }
                            for l in lines.iter().rev().take(120) {
                                let color = if l.contains("[error]") {
                                    DANGER
                                } else if l.contains("[warn]") {
                                    ACCENT
                                } else {
                                    MUTED
                                };
                                ui.add(
                                    egui::Label::new(RichText::new(l).monospace().size(11.0).color(color))
                                        .wrap(),
                                );
                            }
                        });
                });
            });

            if changed {
                let _ = eng.tx_cmd.send(EngineCmd::UpdateSettings(Box::new(settings)));
            }
        });
}
