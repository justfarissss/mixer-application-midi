//! Live mixer: current audio applications and devices with direct control,
//! plus the MIDI monitor. Compact single-line rows, 60 Hz meter updates.

use eframe::egui::{self, RichText, Ui};

use super::theme::*;
use super::UiState;
use crate::audio::{DeviceFlow, DeviceInfo, SessionInfo};
use crate::engine::{EngineCmd, EngineHandle, Snapshot};
use crate::i18n::{tr, tr_fmt};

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
        ui.label(RichText::new(tr("Live mixer")).size(20.0).strong().color(c_text()));
        status(
            ui,
            &tr_fmt("{} apps", &[&snap.sessions.iter().filter(|s| s.exe.is_some()).count().to_string()]),
            c_muted(),
        );
        status(
            ui,
            &tr_fmt(
                "{} outputs",
                &[&snap.devices.iter().filter(|d| d.flow == DeviceFlow::Render).count().to_string()],
            ),
            c_muted(),
        );
        status(
            ui,
            &tr_fmt(
                "{} inputs",
                &[&snap.devices.iter().filter(|d| d.flow == DeviceFlow::Capture).count().to_string()],
            ),
            c_muted(),
        );
    });
    muted(
        ui,
        tr("Direct control over every Windows audio session and endpoint. Changes are applied immediately."),
    );
    if let Some(err) = &snap.audio_error {
        ui.colored_label(c_danger(), tr_fmt("Audio error: {}", &[err]));
    }
    ui.add_space(4.0);

    egui::ScrollArea::vertical()
        .id_salt("live-page")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            panel(ui, |ui| {
                section_title(ui, tr("Applications"));
                let mut sessions: Vec<&SessionInfo> =
                    snap.sessions.iter().filter(|s| s.exe.is_some()).collect();
                sessions.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
                if sessions.is_empty() {
                    muted(ui, tr("No audio applications detected."));
                }
                for s in sessions {
                    session_row(ui, s, eng);
                }
            });
            ui.add_space(6.0);

            panel(ui, |ui| {
                section_title(ui, tr("Output devices"));
                let mut devs: Vec<&DeviceInfo> =
                    snap.devices.iter().filter(|d| d.flow == DeviceFlow::Render).collect();
                devs.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
                for d in devs {
                    device_row(ui, d, snap, eng);
                }
            });
            ui.add_space(6.0);

            panel(ui, |ui| {
                section_title(ui, tr("Input devices"));
                let mut devs: Vec<&DeviceInfo> =
                    snap.devices.iter().filter(|d| d.flow == DeviceFlow::Capture).collect();
                devs.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
                for d in devs {
                    device_row(ui, d, snap, eng);
                }
            });
            ui.add_space(6.0);

            super::control::midi_monitor_panel(ui, st, snap);
        });
}

fn session_row(ui: &mut Ui, s: &SessionInfo, eng: &EngineHandle) {
    let Some(exe) = &s.exe else { return };
    ui.horizontal(|ui| {
        cell(ui, 10.0, |ui| {
            dot(ui, if s.is_active { c_ok() } else { c_faint() });
        });
        cell(ui, 140.0, |ui| {
            ui.add(egui::Label::new(RichText::new(&s.name).strong().size(13.0).color(c_text())).truncate());
        });
        cell(ui, 250.0, |ui| {
            ui.add(egui::Label::new(RichText::new(short_path(exe)).size(11.0).color(c_faint())).truncate())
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
            ui.label(RichText::new(pct(s.volume)).monospace().strong().color(c_text()));
        });
        cell(ui, 58.0, |ui| {
            let label = if s.mute { tr("Unmute") } else { tr("Mute") };
            let btn = egui::Button::new(
                RichText::new(label).size(11.5).color(if s.mute { c_danger() } else { c_text() }),
            )
            .fill(if s.mute { c_danger().gamma_multiply(0.18) } else { c_surface2() })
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
                c_muted()
            } else if peak > 0.85 {
                c_danger()
            } else {
                c_fader()
            };
            meter_bar(ui, 80.0, peak, color, 6.0);
        });
    });
    ui.add(egui::Separator::default().spacing(2.0));
}

fn device_row(ui: &mut Ui, d: &DeviceInfo, snap: &Snapshot, eng: &EngineHandle) {
    ui.horizontal(|ui| {
        cell(ui, 240.0, |ui| {
            ui.add(egui::Label::new(RichText::new(&d.name).strong().size(13.0).color(c_text())).truncate())
                .on_hover_text(&d.id);
        });
        cell(ui, 120.0, |ui| {
            if d.is_default {
                status(ui, "DEFAULT", c_ok());
            }
            if d.is_default_comms {
                status(ui, "COMMS", c_info());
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
            ui.label(RichText::new(pct(d.volume)).monospace().strong().color(c_text()));
        });
        cell(ui, 58.0, |ui| {
            let label = if d.mute { tr("Unmute") } else { tr("Mute") };
            let btn = egui::Button::new(
                RichText::new(label).size(11.5).color(if d.mute { c_danger() } else { c_text() }),
            )
            .fill(if d.mute { c_danger().gamma_multiply(0.18) } else { c_surface2() })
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
                c_muted()
            } else if peak > 0.85 {
                c_danger()
            } else {
                c_fader()
            };
            meter_bar(ui, 80.0, peak, color, 6.0);
        });
        let is_default = match d.flow {
            DeviceFlow::Render => snap.default_render.as_deref() == Some(d.id.as_str()),
            DeviceFlow::Capture => snap.default_capture.as_deref() == Some(d.id.as_str()),
        };
        if !is_default {
            cell(ui, 92.0, |ui| {
                if ghost_button(ui, tr("Set default")).clicked() {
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
