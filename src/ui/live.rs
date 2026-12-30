//! Live mixer: current audio applications and devices with direct control,
//! plus the MIDI monitor. Compact single-line rows, 60 Hz meter updates.

use eframe::egui::{self, RichText, Ui};

use super::theme::*;
use super::UiState;
use crate::audio::{DeviceFlow, DeviceInfo, SessionInfo};
use crate::engine::{EngineCmd, EngineHandle, Snapshot};

fn cell(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(
        egui::vec2(width, 22.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_width(width);
            ui.set_max_width(width);
            add(ui);
        },
    );
}

pub fn show(ui: &mut Ui, st: &mut UiState, snap: &Snapshot, eng: &EngineHandle) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Live mixer").size(20.0).strong().color(TEXT));
        status(
            ui,
            &format!("{} apps", snap.sessions.iter().filter(|s| s.exe.is_some()).count()),
            MUTED,
        );
        status(
            ui,
            &format!("{} outputs", snap.devices.iter().filter(|d| d.flow == DeviceFlow::Render).count()),
            MUTED,
        );
        status(
            ui,
            &format!("{} inputs", snap.devices.iter().filter(|d| d.flow == DeviceFlow::Capture).count()),
            MUTED,
        );
    });
    muted(ui, "Direct control over every Windows audio session and endpoint. Changes are applied immediately.");
    if let Some(err) = &snap.audio_error {
        ui.colored_label(DANGER, format!("Audio error: {err}"));
    }
    ui.add_space(4.0);

    egui::ScrollArea::vertical()
        .id_salt("live-page")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            panel(ui, |ui| {
                section_title(ui, "Applications");
                let mut sessions: Vec<&SessionInfo> = snap.sessions.iter().filter(|s| s.exe.is_some()).collect();
                sessions.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
                if sessions.is_empty() {
                    muted(ui, "No audio applications detected.");
                }
                for s in sessions {
                    session_row(ui, s, eng);
                }
            });
            ui.add_space(6.0);

            panel(ui, |ui| {
                section_title(ui, "Output devices");
                let mut devs: Vec<&DeviceInfo> = snap.devices.iter().filter(|d| d.flow == DeviceFlow::Render).collect();
                devs.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
                for d in devs {
                    device_row(ui, d, snap, eng);
                }
            });
            ui.add_space(6.0);

            panel(ui, |ui| {
                section_title(ui, "Input devices");
                let mut devs: Vec<&DeviceInfo> = snap.devices.iter().filter(|d| d.flow == DeviceFlow::Capture).collect();
                devs.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
                for d in devs {
                    device_row(ui, d, snap, eng);
                }
            });
            ui.add_space(6.0);

            panel(ui, |ui| {
                ui.horizontal(|ui| {
                    section_title(ui, "MIDI monitor");
                    let mut v = st.show_midi_log;
                    if ui.checkbox(&mut v, "Show").changed() {
                        st.show_midi_log = v;
                    }
                });
                if st.show_midi_log {
                    egui::ScrollArea::vertical()
                        .id_salt("midi-log")
                        .max_height(190.0)
                        .stick_to_bottom(true)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            if snap.midi_log.is_empty() {
                                muted(ui, "No MIDI messages yet.");
                            }
                            for e in &snap.midi_log {
                                let color = match e.direction {
                                    "IN" => BUTTON,
                                    "OUT" => FADER,
                                    _ => MUTED,
                                };
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(&e.time).monospace().color(FAINT).size(11.5));
                                    ui.label(RichText::new(e.direction).monospace().color(color).size(11.5).strong());
                                    ui.label(RichText::new(&e.text).monospace().color(TEXT).size(12.0));
                                });
                            }
                        });
                }
            });
        });
}

fn session_row(ui: &mut Ui, s: &SessionInfo, eng: &EngineHandle) {
    let Some(exe) = &s.exe else { return };
    ui.horizontal(|ui| {
        cell(ui, 10.0, |ui| {
            dot(ui, if s.is_active { OK } else { FAINT });
        });
        cell(ui, 140.0, |ui| {
            ui.add(egui::Label::new(RichText::new(&s.name).strong().size(13.0).color(TEXT)).truncate());
        });
        cell(ui, 250.0, |ui| {
            ui.add(egui::Label::new(RichText::new(short_path(exe)).size(11.0).color(FAINT)).truncate())
                .on_hover_text(exe);
        });
        cell(ui, 175.0, |ui| {
            let mut vol = s.volume;
            let resp = ui.add(
                egui::Slider::new(&mut vol, 0.0..=1.0)
                    .show_value(false)
                    .trailing_fill(true)
                    .handle_shape(egui::style::HandleShape::Rect { aspect_ratio: 0.45 }),
            );
            if resp.changed() {
                let _ = eng.tx_cmd.send(EngineCmd::SetSessionVolume {
                    path: exe.clone(),
                    volume: vol,
                });
            }
        });
        cell(ui, 44.0, |ui| {
            ui.label(RichText::new(pct(s.volume)).monospace().strong().color(TEXT));
        });
        cell(ui, 58.0, |ui| {
            let label = if s.mute { "Unmute" } else { "Mute" };
            let btn = egui::Button::new(RichText::new(label).size(11.5).color(if s.mute { DANGER } else { TEXT }))
                .fill(if s.mute { DANGER.gamma_multiply(0.18) } else { SURFACE_2 })
                .corner_radius(egui::CornerRadius::same(5));
            if ui.add(btn).clicked() {
                let _ = eng.tx_cmd.send(EngineCmd::SetSessionMute {
                    path: exe.clone(),
                    mute: !s.mute,
                });
            }
        });
        cell(ui, 90.0, |ui| {
            let peak = s.peak.clamp(0.0, 1.0);
            let color = if s.mute {
                MUTED
            } else if peak > 0.85 {
                DANGER
            } else {
                FADER
            };
            meter_bar(ui, 80.0, peak, color, 6.0);
        });
    });
    ui.add(egui::Separator::default().spacing(2.0));
}

fn device_row(ui: &mut Ui, d: &DeviceInfo, snap: &Snapshot, eng: &EngineHandle) {
    ui.horizontal(|ui| {
        cell(ui, 240.0, |ui| {
            ui.add(egui::Label::new(RichText::new(&d.name).strong().size(13.0).color(TEXT)).truncate())
                .on_hover_text(&d.id);
        });
        cell(ui, 120.0, |ui| {
            if d.is_default {
                status(ui, "DEFAULT", OK);
            }
            if d.is_default_comms {
                status(ui, "COMMS", INFO);
            }
        });
        cell(ui, 175.0, |ui| {
            let mut vol = d.volume;
            let resp = ui.add(
                egui::Slider::new(&mut vol, 0.0..=1.0)
                    .show_value(false)
                    .trailing_fill(true)
                    .handle_shape(egui::style::HandleShape::Rect { aspect_ratio: 0.45 }),
            );
            if resp.changed() {
                let _ = eng.tx_cmd.send(EngineCmd::SetDeviceVolume {
                    id: d.id.clone(),
                    volume: vol,
                });
            }
        });
        cell(ui, 44.0, |ui| {
            ui.label(RichText::new(pct(d.volume)).monospace().strong().color(TEXT));
        });
        cell(ui, 58.0, |ui| {
            let label = if d.mute { "Unmute" } else { "Mute" };
            let btn = egui::Button::new(RichText::new(label).size(11.5).color(if d.mute { DANGER } else { TEXT }))
                .fill(if d.mute { DANGER.gamma_multiply(0.18) } else { SURFACE_2 })
                .corner_radius(egui::CornerRadius::same(5));
            if ui.add(btn).clicked() {
                let _ = eng.tx_cmd.send(EngineCmd::SetDeviceMute {
                    id: d.id.clone(),
                    mute: !d.mute,
                });
            }
        });
        cell(ui, 90.0, |ui| {
            let peak = d.peak.clamp(0.0, 1.0);
            let color = if d.mute {
                MUTED
            } else if peak > 0.85 {
                DANGER
            } else {
                FADER
            };
            meter_bar(ui, 80.0, peak, color, 6.0);
        });
        let is_default = match d.flow {
            DeviceFlow::Render => snap.default_render.as_deref() == Some(d.id.as_str()),
            DeviceFlow::Capture => snap.default_capture.as_deref() == Some(d.id.as_str()),
        };
        if !is_default {
            cell(ui, 92.0, |ui| {
                if ghost_button(ui, "Set default").clicked() {
                    let _ = eng.tx_cmd.send(EngineCmd::SetDefaultDevice {
                        flow: d.flow,
                        id: d.id.clone(),
                    });
                }
            });
        }
    });
    ui.add(egui::Separator::default().spacing(2.0));
}
