//! Settings page: appearance (theme + language), volume curve, OSD, MIDI,
//! startup, updates and the log viewer.

use eframe::egui::{self, RichText, Ui};

use super::theme::*;
use super::UiState;
use crate::config::{APP_NAME, APP_SHORT, APP_VERSION, UPSTREAM_VERSION};
use crate::engine::{EngineCmd, EngineHandle, Snapshot};
use crate::i18n::{tr, tr_fmt, Lang};
use crate::monitors::MonitorInfo;
use crate::{autostart, logging, updater};

const OSD_POSITIONS: &[(&str, &str)] = &[
    ("topLeft", "Top left"),
    ("topRight", "Top right"),
    ("bottomLeft", "Bottom left"),
    ("bottomRight", "Bottom right"),
];

#[derive(Default, Clone, Debug)]
pub struct UpdateView {
    pub checking: bool,
    pub available: Option<updater::UpdateInfo>,
    pub up_to_date: bool,
    pub latest_version: Option<String>,
    pub downloading: Option<(updater::UpdateInfo, f32)>,
    pub error: Option<String>,
    pub postponed_version: Option<String>,
}

impl UpdateView {
    pub fn show_banner(&self) -> Option<&updater::UpdateInfo> {
        let info = self.available.as_ref()?;
        if self.postponed_version.as_deref() == Some(info.version.as_str()) {
            return None;
        }
        Some(info)
    }
}

#[derive(Default, Clone, Copy)]
pub struct SettingsActions {
    pub check_updates: bool,
    pub install_update: bool,
    pub open_release: bool,
}

pub fn show(
    ui: &mut Ui,
    _st: &mut UiState,
    snap: &Snapshot,
    eng: &EngineHandle,
    monitors: &[MonitorInfo],
    upd: &mut UpdateView,
) -> SettingsActions {
    let mut actions = SettingsActions::default();
    ui.horizontal(|ui| {
        ui.label(RichText::new(tr("Settings")).size(20.0).strong().color(c_text()));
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
                    section_title(ui, tr("Appearance"));
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(tr("Theme")).size(12.0).color(c_muted()));
                        for (code, label) in [("dark", tr("Dark")), ("light", tr("Light"))] {
                            let selected = settings.theme.eq_ignore_ascii_case(code);
                            if tab(ui, label, selected, c_accent()).clicked() && !selected {
                                settings.theme = code.to_string();
                                changed = true;
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(tr("Language")).size(12.0).color(c_muted()));
                        for lang in crate::i18n::ALL_LANGUAGES {
                            let selected = Lang::from_code(&settings.language) == Some(lang);
                            if tab(ui, lang.native_name(), selected, c_accent()).clicked() && !selected {
                                settings.language = lang.code().to_string();
                                changed = true;
                            }
                        }
                    });
                    muted_wrapped(ui, tr("Dark theme (default) or the light look of the original MIDI Mixer."));
                });
                left.add_space(6.0);

                panel(left, |ui| {
                    section_title(ui, tr("Volume"));
                    if toggle(ui, settings.logarithmic, tr("Logarithmic volume curve")) {
                        settings.logarithmic = !settings.logarithmic;
                        changed = true;
                    }
                    muted_wrapped(
                        ui,
                        tr("More resolution at the low end. Fader position v maps to volume = v ^ steepness."),
                    );
                    ui.horizontal(|ui| {
                        ui.add_enabled_ui(settings.logarithmic, |ui| {
                            ui.label(RichText::new(tr("Steepness")).size(12.0).color(c_muted()));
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
                    section_title(ui, tr("OSD"));
                    if toggle(ui, settings.osd.enabled, tr("Show on-screen display on volume change")) {
                        settings.osd.enabled = !settings.osd.enabled;
                        changed = true;
                    }
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(tr("OSD position")).size(12.0).color(c_muted()));
                        let cur = OSD_POSITIONS
                            .iter()
                            .find(|(id, _)| *id == settings.osd.position)
                            .map(|(_, t)| tr(t))
                            .unwrap_or(tr("Top left"));
                        egui::ComboBox::from_id_salt("osd-position")
                            .selected_text(cur)
                            .width(150.0)
                            .show_ui(ui, |ui| {
                                for (id, title) in OSD_POSITIONS {
                                    if ui.selectable_label(settings.osd.position == *id, tr(title)).clicked() {
                                        settings.osd.position = (*id).to_string();
                                        changed = true;
                                    }
                                }
                            });
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(tr("Monitor")).size(12.0).color(c_muted()));
                        let cur = settings.osd.screen.clone();
                        let cur_label = match &cur {
                            None => tr("Main display").to_string(),
                            Some(id) => monitors
                                .iter()
                                .find(|m| m.name.eq_ignore_ascii_case(id))
                                .map(monitor_label)
                                .unwrap_or_else(|| tr("Main display (saved monitor not found)").to_string()),
                        };
                        egui::ComboBox::from_id_salt("osd-screen")
                            .selected_text(cur_label)
                            .width(280.0)
                            .show_ui(ui, |ui| {
                                if ui.selectable_label(cur.is_none(), tr("Main display")).clicked() {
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
                    section_title(ui, tr("MIDI"));
                    if toggle(ui, settings.auto_load_controllers, tr("Auto-load controller presets when connected")) {
                        settings.auto_load_controllers = !settings.auto_load_controllers;
                        changed = true;
                    }
                    muted_wrapped(
                        ui,
                        tr("Every profile is a preset for the MIDI controller selected as its input. When the controller is connected, its profile is loaded automatically – plug in two controllers and both profiles work at the same time."),
                    );
                    ui.add_space(3.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(tr("Passthru")).size(12.0).color(c_muted()));
                        let cur = snap.config.user.active_passthru_device.clone().unwrap_or_default();
                        let cur_label = if cur.is_empty() {
                            tr("No passthrough").to_string()
                        } else {
                            cur.clone()
                        };
                        let mut chosen: Option<String> = None;
                        egui::ComboBox::from_id_salt("passthru-device")
                            .selected_text(cur_label)
                            .width(280.0)
                            .show_ui(ui, |ui| {
                                if ui.selectable_label(cur.is_empty(), tr("No passthrough")).clicked() {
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
                        tr("Forwards every MIDI message received on an active input to the selected output port."),
                    );
                });

                // ================= RIGHT COLUMN =================
                let right = &mut cols[1];
                panel(right, |ui| {
                    section_title(ui, tr("Startup"));
                    if toggle(ui, settings.start_on_boot, tr("Start automatically with Windows")) {
                        settings.start_on_boot = !settings.start_on_boot;
                        changed = true;
                    }
                    muted_wrapped(
                        ui,
                        tr("Mixer Application MIDI (MAM) registers itself in HKCU\\…\\Run as “Mixer Application MIDI” with --minimised, replacing the old MIDI Mixer entries. After a Windows boot it is already running in the system tray."),
                    );
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(tr("Run entry:")).size(11.5).color(c_muted()));
                        match autostart::current() {
                            Some(v) => {
                                ui.add(
                                    egui::Label::new(RichText::new(&v).monospace().size(11.5).color(c_muted()))
                                        .truncate(),
                                )
                                .on_hover_text(&v);
                            }
                            None => {
                                ui.label(RichText::new(tr("not registered")).size(11.5).color(c_muted()));
                            }
                        };
                    });
                    if toggle(ui, settings.start_minimised, tr("Start minimised to the system tray")) {
                        settings.start_minimised = !settings.start_minimised;
                        changed = true;
                    }
                    if toggle(ui, settings.update_heartbeat, tr("LED heartbeat (150 ms LED refresh + SysEx keep-alive)")) {
                        settings.update_heartbeat = !settings.update_heartbeat;
                        changed = true;
                    }
                    if toggle(ui, settings.path_follow, tr("Follow app paths automatically")) {
                        settings.path_follow = !settings.path_follow;
                        changed = true;
                    }
                    muted_wrapped(
                        ui,
                        tr("Re-binds assignments when an app updates to a new version folder (Discord, Roblox, WebView2, …)."),
                    );
                });
                right.add_space(6.0);

                panel(right, |ui| {
                    section_title(ui, tr("Updates"));
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{} ({}) v{}", APP_NAME, APP_SHORT, APP_VERSION))
                                .size(12.0)
                                .strong()
                                .color(c_text()),
                        );
                    });
                    ui.label(
                        RichText::new(tr("Auto-update from GitHub Releases: ON (cannot be disabled)"))
                            .size(12.0)
                            .color(c_ok()),
                    );
                    muted_wrapped(
                        ui,
                        tr("Updates are checked at startup and periodically in the background. When a new GitHub release exists, the app downloads it silently at startup, or offers “Update now / Later” while running."),
                    );
                    ui.add_space(3.0);
                    if let Some((info, progress)) = &upd.downloading {
                        ui.label(
                            RichText::new(tr_fmt(
                                "Downloading update… {}%",
                                &[&((progress * 100.0).round() as i32).to_string()],
                            ))
                            .size(12.0)
                            .color(c_text()),
                        );
                        meter_bar(ui, 320.0, *progress, c_accent(), 8.0);
                        muted(ui, &format!("v{}", info.version));
                    } else if upd.checking {
                        ui.label(RichText::new(tr("Checking for updates…")).size(12.0).color(c_muted()));
                    } else if let Some(info) = &upd.available {
                        ui.label(
                            RichText::new(tr_fmt(
                                "Update available: v{} (you have v{})",
                                &[&info.version, APP_VERSION],
                            ))
                            .size(12.5)
                            .strong()
                            .color(c_accent()),
                        );
                        if !info.notes.is_empty() {
                            ui.add(
                                egui::Label::new(RichText::new(first_lines(&info.notes, 4)).size(11.5).color(c_muted()))
                                    .wrap(),
                            );
                        }
                        ui.horizontal(|ui| {
                            if ok_button(ui, tr("Update now")).clicked() {
                                actions.install_update = true;
                            }
                            if ghost_button(ui, tr("Later")).clicked() {
                                postpone(upd);
                            }
                        });
                    } else if upd.up_to_date {
                        ui.label(
                            RichText::new(tr_fmt(
                                "You are running the latest version (v{}).",
                                &[&upd.latest_version.clone().unwrap_or_else(|| APP_VERSION.to_string())],
                            ))
                            .size(12.0)
                            .color(c_ok()),
                        );
                    } else if let Some(err) = &upd.error {
                        ui.label(
                            RichText::new(tr_fmt("Update check failed: {}", &[err]))
                                .size(12.0)
                                .color(c_danger()),
                        );
                    }
                    ui.horizontal(|ui| {
                        if ghost_button(ui, tr("Check for updates")).clicked() {
                            actions.check_updates = true;
                        }
                        if ghost_button(ui, "GitHub Releases").clicked() {
                            actions.open_release = true;
                        }
                    });
                    ui.add_space(3.0);
                    muted_wrapped(
                        ui,
                        tr(
                            "Mixer Application MIDI has no crash reporter and no analytics. It never contacts midi-mixer.com, the original update servers, Sentry, Firebase or Google Analytics. Updates are downloaded only from the official GitHub Releases.",
                        ),
                    );
                    muted_wrapped(
                        ui,
                        &format!(
                            "{}",
                            tr_fmt(
                                "{} v{} – Rust reimplementation of MIDI Mixer v{} by Jack Williams (midi-mixer.com).",
                                &[APP_NAME, APP_VERSION, UPSTREAM_VERSION],
                            )
                        ),
                    );
                    ui.horizontal(|ui| {
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                        ui.label(RichText::new(tr("Config:")).size(11.5).color(c_muted()));
                        let cfg_path = snap.config.dir.display().to_string();
                        let path_w = (ui.available_width() - 72.0).max(60.0);
                        ui.allocate_ui_with_layout(
                            egui::vec2(path_w, 20.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.add(
                                    egui::Label::new(RichText::new(&cfg_path).size(11.5).color(c_muted()))
                                        .truncate(),
                                )
                                .on_hover_text(&cfg_path);
                            },
                        );
                        if ghost_button(ui, tr("Open")).clicked() {
                            let _ = crate::actions::run_file(&cfg_path);
                        }
                    });
                    if let Some(log) = logging::log_path() {
                        ui.horizontal(|ui| {
                            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                            ui.label(RichText::new(tr("Log:")).size(11.5).color(c_muted()));
                            let log_s = log.display().to_string();
                            ui.add(
                                egui::Label::new(RichText::new(&log_s).size(11.5).color(c_muted())).truncate(),
                            )
                            .on_hover_text(&log_s);
                        });
                    }
                });
                right.add_space(6.0);

                panel(right, |ui| {
                    section_title(ui, tr("Log"));
                    egui::ScrollArea::vertical()
                        .id_salt("log-viewer")
                        .max_height(200.0)
                        .stick_to_bottom(true)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let lines = logging::recent();
                            if lines.is_empty() {
                                muted(ui, tr("No log entries yet."));
                            }
                            for l in lines.iter().rev().take(120) {
                                let color = if l.contains("[error]") {
                                    c_danger()
                                } else if l.contains("[warn]") {
                                    c_accent()
                                } else {
                                    c_muted()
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
    actions
}

fn first_lines(s: &str, n: usize) -> String {
    s.lines().take(n).collect::<Vec<_>>().join("\n")
}

/// Dismiss the "Update available" banner for the current version (it comes back
/// on the next check or restart).
pub fn postpone(view: &mut UpdateView) {
    if let Some(info) = &view.available {
        view.postponed_version = Some(info.version.clone());
    }
}
