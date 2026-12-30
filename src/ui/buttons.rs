//! Buttons page: assign actions to input-button controls that are not used by
//! a group (media keys, run file, default device, key combination).

use eframe::egui::{self, RichText, Ui};
use serde_json::{Map, Value};

use super::profiles::BUTTON_TYPES;
use super::theme::*;
use super::UiState;
use crate::audio::DeviceFlow;
use crate::config::ButtonConfig;
use crate::engine::{EngineCmd, EngineHandle, Snapshot};
use crate::keys::combo_label;

fn default_data(kind: &str) -> Value {
    match kind {
        "Run file" => serde_json::json!({ "path": "" }),
        "Set default output device" | "Set default input device" => {
            serde_json::json!({ "deviceIds": [] })
        }
        "Send key combination" => serde_json::json!({ "keyCode": 0, "ctrlKey": false, "shiftKey": false, "altKey": false }),
        _ => serde_json::json!({}),
    }
}

fn data_map(btn: &mut ButtonConfig) -> &mut Map<String, Value> {
    if !btn.data.is_object() {
        btn.data = Value::Object(Map::new());
    }
    btn.data.as_object_mut().unwrap()
}

pub fn show(ui: &mut Ui, st: &mut UiState, snap: &Snapshot, eng: &EngineHandle) {
    let profile_id = match st
        .selected_profile
        .clone()
        .or_else(|| snap.config.active_profile_ids().first().cloned())
    {
        Some(id) => id,
        None => {
            ui.add_space(60.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("No profile selected").size(16.0).strong());
                muted(ui, "Create or select a profile on the Profiles page first.");
            });
            return;
        }
    };
    let Some(profile) = snap.config.profile(&profile_id).cloned() else {
        muted(ui, "Profile not found.");
        return;
    };
    let is_active = snap.config.is_active(&profile_id);
    let buttons_cfg = snap.config.device_config(&profile_id).buttons;

    ui.horizontal(|ui| {
        ui.label(RichText::new("Buttons").size(20.0).strong().color(TEXT));
        status(ui, &profile.name, MUTED);
        if is_active {
            status(ui, "· LOADED", OK);
        }
    });
    muted(
        ui,
        "Buttons that are not used by a group can trigger a system action (media keys, run a file, switch default device, send a key combination).",
    );
    if !is_active {
        ui.label(
            RichText::new("This profile is not loaded. Load it on the Profiles page to make its buttons work.")
                .size(11.5)
                .color(ACCENT),
        );
    }
    ui.add_space(4.0);

    egui::ScrollArea::vertical()
        .id_salt("buttons-page")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let mut free: Vec<(String, crate::config::ControlConfig)> = profile
                .controls
                .iter()
                .filter(|(id, c)| c.is_button() && !profile.control_in_use(id))
                .map(|(id, c)| (id.clone(), c.clone()))
                .collect();
            free.sort_by(|a, b| a.1.name.to_lowercase().cmp(&b.1.name.to_lowercase()));

            let mut used: Vec<(String, String, String)> = Vec::new();
            for (id, c) in profile.controls.iter() {
                if !c.is_button() {
                    continue;
                }
                if let Some((_gid, g)) = profile.group_containing(id) {
                    let mut roles = Vec::new();
                    if g.mute.contains(id) {
                        roles.push("Mute");
                    }
                    if g.assign.contains(id) {
                        roles.push("Assign");
                    }
                    if g.run.contains(id) {
                        roles.push("Run");
                    }
                    used.push((
                        id.clone(),
                        c.name.clone(),
                        format!("{} ({})", g.name, if roles.is_empty() { "group".to_string() } else { roles.join(", ") }),
                    ));
                }
            }

            panel(ui, |ui| {
                section_title(ui, "Action buttons");
                ui.add_space(3.0);
                if free.is_empty() {
                    muted_wrapped(
                        ui,
                        "No free input-button controls in this profile. Add one in Profiles → Controls.",
                    );
                }
                for (cid, control) in &free {
                    let current = buttons_cfg.get(cid).cloned().unwrap_or(ButtonConfig {
                        kind: String::new(),
                        data: Value::Object(Map::new()),
                        extra: Default::default(),
                    });
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&control.name).strong().size(13.5).color(TEXT));
                        ui.label(
                            RichText::new(format!(
                                "{} · ch {} · #{}",
                                control.command_str(),
                                control.channel_0() + 1,
                                control.control.unwrap_or(0)
                            ))
                            .size(11.0)
                            .color(FAINT),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let current_label = if current.kind.is_empty() {
                                "Unassigned".to_string()
                            } else {
                                current.kind.clone()
                            };
                            let mut chosen: Option<String> = None;
                            egui::ComboBox::from_id_salt(("btn-type", &profile_id, cid))
                                .width(230.0)
                                .selected_text(current_label)
                                .show_ui(ui, |ui| {
                                    if ui.selectable_label(current.kind.is_empty(), "Unassigned").clicked() {
                                        chosen = Some(String::new());
                                    }
                                    for t in BUTTON_TYPES {
                                        if ui.selectable_label(current.kind == *t, *t).clicked() {
                                            chosen = Some((*t).to_string());
                                        }
                                    }
                                });
                            if let Some(t) = chosen {
                                if t.is_empty() {
                                    let _ = eng.tx_cmd.send(EngineCmd::AssignButton {
                                        profile_id: profile_id.clone(),
                                        control_id: cid.clone(),
                                        button: None,
                                    });
                                } else {
                                    let mut b = ButtonConfig {
                                        kind: t.clone(),
                                        data: default_data(&t),
                                        extra: Default::default(),
                                    };
                                    if current.kind == t {
                                        b.data = current.data.clone();
                                    }
                                    let _ = eng.tx_cmd.send(EngineCmd::AssignButton {
                                        profile_id: profile_id.clone(),
                                        control_id: cid.clone(),
                                        button: Some(b),
                                    });
                                }
                            }
                        });
                    });
                    if !current.kind.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            ui.add_space(10.0);
                            button_config_ui(ui, st, snap, eng, &profile_id, cid, &current);
                        });
                    }
                    ui.add(egui::Separator::default().spacing(4.0));
                }
            });

            if !used.is_empty() {
                ui.add_space(6.0);
                panel(ui, |ui| {
                    section_title(ui, "Buttons used by groups");
                    muted_wrapped(ui, "These buttons are wired to a group in Profiles → Groups.");
                    for (_, name, usage) in &used {
                        ui.horizontal(|ui| {
                            dot(ui, BUTTON);
                            ui.label(RichText::new(name).size(13.0).color(TEXT));
                            ui.label(RichText::new(format!("· {usage}")).size(11.5).color(MUTED));
                        });
                    }
                });
            }
        });
}

fn button_config_ui(
    ui: &mut Ui,
    st: &mut UiState,
    snap: &Snapshot,
    eng: &EngineHandle,
    profile_id: &str,
    cid: &str,
    current: &ButtonConfig,
) {
    match current.kind.as_str() {
        "Run file" => {
            let mut btn = current.clone();
            let mut changed = false;
            ui.label(RichText::new("File").size(11.5).color(MUTED));
            let path = btn.data_str("path").unwrap_or("").to_string();
            let mut edited = path.clone();
            if ui
                .add(
                    egui::TextEdit::singleline(&mut edited)
                        .desired_width(380.0)
                        .hint_text("C:\\Path\\to\\program.exe"),
                )
                .changed()
            {
                data_map(&mut btn).insert("path".into(), Value::String(edited));
                changed = true;
            }
            if ghost_button(ui, "Browse…").clicked() {
                if let Some(p) = crate::file_dialog::pick_file("Choose a file to run") {
                    data_map(&mut btn).insert("path".into(), Value::String(p));
                    changed = true;
                }
            }
            if ghost_button(ui, "Test").clicked() {
                if let Some(p) = btn.data_str("path") {
                    if let Err(e) = crate::actions::run_file(p) {
                        st.toast(true, format!("Failed to run: {e}"));
                    }
                }
            }
            if changed {
                let _ = eng.tx_cmd.send(EngineCmd::AssignButton {
                    profile_id: profile_id.to_string(),
                    control_id: cid.to_string(),
                    button: Some(btn),
                });
            }
        }
        "Set default output device" | "Set default input device" => {
            let flow = if current.kind.contains("output") {
                DeviceFlow::Render
            } else {
                DeviceFlow::Capture
            };
            let mut btn = current.clone();
            let mut changed = false;
            let selected: Vec<String> = btn
                .data
                .get("deviceIds")
                .and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                .unwrap_or_default();
            let hint = if selected.len() > 1 {
                "Selected devices (each press switches to the next connected one):"
            } else {
                "Select the device to set as the Windows default:"
            };
            ui.label(RichText::new(hint).size(11.5).color(MUTED));
            ui.horizontal_wrapped(|ui| {
                let mut any = false;
                for d in snap.devices.iter().filter(|d| d.flow == flow) {
                    any = true;
                    let is_sel = selected.contains(&d.id);
                    let color = if is_sel { OK } else { MUTED };
                    let label = if is_sel { format!("{} ×", d.name) } else { d.name.clone() };
                    if chip(ui, &label, color).clicked() {
                        let mut ids = selected.clone();
                        if is_sel {
                            ids.retain(|x| x != &d.id);
                        } else {
                            ids.push(d.id.clone());
                        }
                        data_map(&mut btn).insert(
                            "deviceIds".into(),
                            Value::Array(ids.into_iter().map(Value::String).collect()),
                        );
                        changed = true;
                    }
                }
                if !any {
                    muted(ui, "No matching audio devices connected.");
                }
            });
            if changed {
                let _ = eng.tx_cmd.send(EngineCmd::AssignButton {
                    profile_id: profile_id.to_string(),
                    control_id: cid.to_string(),
                    button: Some(btn),
                });
            }
        }
        "Send key combination" => {
            let mut btn = current.clone();
            let mut changed = false;
            let code = btn.data.get("keyCode").and_then(|v| v.as_u64()).unwrap_or(0) as u16;
            let ctrl = btn.data.get("ctrlKey").and_then(|v| v.as_bool()).unwrap_or(false);
            let shift = btn.data.get("shiftKey").and_then(|v| v.as_bool()).unwrap_or(false);
            let alt = btn.data.get("altKey").and_then(|v| v.as_bool()).unwrap_or(false);
            let capturing = st.capturing_key.as_deref() == Some(cid);
            ui.label(RichText::new("Combination").size(11.5).color(MUTED));
            if capturing {
                ui.label(RichText::new("Press the key combination now…").color(ACCENT).strong());
            } else if code == 0 {
                ui.label(RichText::new("Not set").size(12.0).color(MUTED));
            } else {
                ui.label(RichText::new(combo_label(code, ctrl, shift, alt)).strong().color(ACCENT));
            }
            if ghost_button(ui, if capturing { "Cancel capture" } else { "Set key combination…" }).clicked() {
                st.capturing_key = if capturing { None } else { Some(cid.to_string()) };
            }
            if code != 0 && ghost_button(ui, "Test").clicked() {
                let _ = eng.tx_cmd.send(EngineCmd::SendKeyCombination {
                    key_code: code,
                    ctrl,
                    shift,
                    alt,
                });
            }
            if code != 0 && quiet_danger_button(ui, "Clear").clicked() {
                btn.data = default_data("Send key combination");
                changed = true;
                st.capturing_key = None;
            }
            if changed {
                let _ = eng.tx_cmd.send(EngineCmd::AssignButton {
                    profile_id: profile_id.to_string(),
                    control_id: cid.to_string(),
                    button: Some(btn),
                });
            }
        }
        "Media: Play" | "Media: Pause" | "Media: Stop" | "Media: Next" | "Media: Previous" => {
            muted(ui, "Sends the Windows media key when pressed. No further configuration needed.");
        }
        other => {
            muted(ui, &format!("No configuration needed for \"{other}\"."));
        }
    }
}
