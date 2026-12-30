//! Control page: every MIDI setting of the selected profile in one place –
//! faders, knobs, pads, buttons and LEDs, with the CC/note/channel they use,
//! the last value received and what they control (group role or system action).

use std::collections::BTreeMap;

use eframe::egui::{self, RichText, Ui};
use serde_json::{Map, Value};

use super::profiles::{profile_selector, role_list, save_profile, ROLES};
use super::theme::*;
use super::UiState;
use crate::audio::DeviceFlow;
use crate::config::{
    ButtonConfig, ControlConfig, DeltaConfig, Profile, KIND_BUTTON, KIND_FADER, KIND_INDICATOR,
};
use crate::engine::{EngineCmd, EngineHandle, LearnTarget, Snapshot};
use crate::i18n::{tr, tr_fmt};
use crate::keys::combo_label;
use crate::midi_msg::MidiCommand;
use crate::ulid::new_ulid;

pub const BUTTON_TYPES: &[&str] = &[
    "Media: Play",
    "Media: Pause",
    "Media: Stop",
    "Media: Next",
    "Media: Previous",
    "Run file",
    "Set default output device",
    "Set default input device",
    "Send key combination",
];

fn default_data(kind: &str) -> Value {
    match kind {
        "Run file" => serde_json::json!({ "path": "" }),
        "Set default output device" | "Set default input device" => {
            serde_json::json!({ "deviceIds": [] })
        }
        "Send key combination" => serde_json::json!({
            "keyCode": 0, "ctrlKey": false, "shiftKey": false, "altKey": false
        }),
        _ => serde_json::json!({}),
    }
}

fn data_map(btn: &mut ButtonConfig) -> &mut Map<String, Value> {
    if !btn.data.is_object() {
        btn.data = Value::Object(Map::new());
    }
    btn.data.as_object_mut().unwrap()
}

/// Short description of the MIDI message a control listens to, e.g.
/// `CC · 32 · Ch 1`, `NoteOn · 60 · Ch 10`, `Pitch · Ch 9`.
pub fn midi_summary(c: &ControlConfig) -> String {
    let cmd = MidiCommand::from_config_name(c.command_str()).unwrap_or(MidiCommand::Cc);
    let mut parts: Vec<String> = vec![tr(cmd.display_name()).to_string()];
    if cmd.uses_number() {
        parts.push(format!("{}", c.control.unwrap_or(0)));
    }
    if cmd.is_channel_message() {
        parts.push(format!("Ch {}", c.channel_0() + 1));
    }
    if c.kind == KIND_FADER && c.delta.is_some() {
        parts.push("rotary".to_string());
    }
    if c.kind == KIND_BUTTON {
        if let Some(push) = c.push_value {
            parts.push(format!("push {push}"));
        }
    }
    parts.join(" · ")
}

/// Where a control is used: group roles and/or the global button action.
pub fn usage_summary(
    profile: &Profile,
    buttons: &BTreeMap<String, ButtonConfig>,
    control_id: &str,
) -> String {
    let mut parts: Vec<String> = Vec::new();
    for g in profile.groups.values() {
        for (role, label) in ROLES {
            if role_list(g, role).iter().any(|x| x == control_id) {
                parts.push(format!("{} · {}", g.name, tr(label)));
            }
        }
    }
    if let Some(btn) = buttons.get(control_id) {
        if !btn.kind.is_empty() {
            parts.push(tr_fmt("Action · {}", &[&tr_static(&btn.kind)]));
        }
    }
    if parts.is_empty() {
        tr("Unassigned").to_string()
    } else {
        parts.join("; ")
    }
}

/// Translate a runtime string (not a `&'static str` literal) by matching it
/// against the known button types; other strings are returned unchanged.
pub fn tr_static(s: &str) -> &str {
    for t in BUTTON_TYPES {
        if *t == s {
            return tr(t);
        }
    }
    s
}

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
    // ---- header ----
    ui.horizontal(|ui| {
        ui.label(RichText::new(tr("Control")).size(20.0).strong().color(c_text()));
        ui.add_space(8.0);
        profile_selector(ui, st, snap, 330.0);
        if let Some(id) = st.selected_profile.as_deref() {
            if snap.config.is_active(id) {
                if snap.active.contains_key(id) {
                    status(ui, tr("LOADED"), c_ok());
                } else {
                    status(ui, tr("WAITING FOR MIDI"), c_accent());
                }
            }
        }
    });
    muted(
        ui,
        tr("Every MIDI control of this profile in one place: the CC / note / channel it uses, its last value, and where it is used (group role or button action)."),
    );
    ui.add_space(4.0);

    let Some(profile_id) = st.selected_profile.clone() else {
        muted(ui, tr("Select a profile first (Profiles page)."));
        return;
    };
    let Some(profile) = snap.config.profile(&profile_id).cloned() else {
        muted(ui, tr("Profile not found."));
        return;
    };
    // `edit_profile` is synchronised by the app on the next frame after a profile is selected.
    if st.edit_profile.is_none() {
        muted(ui, tr("Loading profile…"));
        return;
    }
    let buttons_cfg = snap.config.device_config(&profile_id).buttons;
    let is_active = snap.config.is_active(&profile_id);
    let live_values = snap.active.get(&profile_id).map(|a| a.values.clone());

    let mut control_ids: Vec<String> = profile.controls.keys().cloned().collect();
    control_ids.sort_by(|a, b| {
        let ta = profile.controls[a].kind.clone();
        let tb = profile.controls[b].kind.clone();
        ta.cmp(&tb).then_with(|| {
            profile.controls[a]
                .name
                .to_lowercase()
                .cmp(&profile.controls[b].name.to_lowercase())
        })
    });
    if st
        .selected_control
        .as_ref()
        .map(|c| !profile.controls.contains_key(c))
        .unwrap_or(true)
    {
        st.selected_control = control_ids.first().cloned();
    }

    egui::ScrollArea::vertical()
        .id_salt("control-page")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // ---- add buttons + count ----
            ui.horizontal(|ui| {
                if ghost_button(ui, tr("+ Fader")).clicked() {
                    add_control(st, eng, &profile_id, KIND_FADER);
                }
                if ghost_button(ui, tr("+ Button")).clicked() {
                    add_control(st, eng, &profile_id, KIND_BUTTON);
                }
                if ghost_button(ui, tr("+ Indicator")).clicked() {
                    add_control(st, eng, &profile_id, KIND_INDICATOR);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    muted(
                        ui,
                        &tr_fmt(
                            "Controls: {} · inputs: {}",
                            &[&profile.controls.len().to_string(), &profile.all_inputs().join(" + ")],
                        ),
                    );
                });
            });
            ui.add_space(2.0);

            // ---- controls table ----
            panel(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(tr("Name")).size(11.0).strong().color(c_faint()));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        muted(ui, tr("Click a row to edit it below"));
                    });
                });
                ui.add(egui::Separator::default().spacing(2.0));
                if control_ids.is_empty() {
                    muted_wrapped(
                        ui,
                        tr("No controls yet. Press “+ Fader”, “+ Button” or “+ Indicator”, then use “Learn” while moving the control on your MIDI device."),
                    );
                }
                for cid in &control_ids {
                    let c = &profile.controls[cid];
                    let selected = st.selected_control.as_deref() == Some(cid.as_str());
                    let (color, tag) = match c.kind.as_str() {
                        KIND_FADER => (c_fader(), "FADER"),
                        KIND_BUTTON => (c_button(), "BUTTON"),
                        _ => (c_indicator(), "LED"),
                    };
                    let usage = usage_summary(&profile, &buttons_cfg, cid);
                    let last_val = live_values.as_ref().and_then(|m| m.get(cid).copied());
                    let row_resp = ui
                        .horizontal(|ui| {
                            cell(ui, 175.0, |ui| {
                                dot(ui, color);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&c.name).size(13.0).strong().color(c_text()),
                                    )
                                    .truncate(),
                                );
                            });
                            cell(ui, 62.0, |ui| {
                                ui.label(RichText::new(tag).size(10.0).strong().color(color));
                            });
                            cell(ui, 150.0, |ui| {
                                ui.label(RichText::new(midi_summary(c)).size(12.5).color(c_text()));
                            });
                            cell(ui, 70.0, |ui| match last_val {
                                Some(v) if is_active => {
                                    ui.label(
                                        RichText::new(tr_fmt("last {}", &[&v.to_string()]))
                                            .size(11.5)
                                            .color(c_muted()),
                                    );
                                }
                                _ => {
                                    ui.label(RichText::new("—").size(11.5).color(c_faint()));
                                }
                            });
                            cell(ui, 330.0, |ui| {
                                ui.add(
                                    egui::Label::new(RichText::new(&usage).size(12.0).color(
                                        if usage == tr("Unassigned") { c_faint() } else { c_muted() },
                                    ))
                                    .truncate(),
                                )
                                .on_hover_text(&usage);
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if !c.is_indicator() {
                                    if ghost_button(ui, tr("Learn")).clicked() {
                                        let _ = eng.tx_cmd.send(EngineCmd::StartLearn {
                                            profile_id: profile_id.clone(),
                                            control_id: cid.clone(),
                                            target: LearnTarget::All,
                                        });
                                    }
                                }
                            });
                        })
                        .response;
                    // Clicking anywhere on the row except the "Learn" button selects the control.
                    let r = row_resp.rect;
                    let select_rect = egui::Rect::from_min_max(
                        r.min,
                        egui::pos2((r.right() - 84.0).max(r.left()), r.bottom()),
                    );
                    let click = ui.interact(
                        select_rect,
                        ui.scope_id().with(("control-row", cid)),
                        egui::Sense::click(),
                    );
                    if click.clicked() && !selected {
                        st.selected_control = Some(cid.clone());
                    }
                    if selected {
                        ui.painter().rect_stroke(
                            r,
                            egui::CornerRadius::same(4),
                            egui::Stroke::new(1.0, c_purple()),
                            egui::StrokeKind::Inside,
                        );
                    }
                    ui.add(egui::Separator::default().spacing(2.0));
                }
            });

            ui.add_space(6.0);

            // ---- editor for the selected control ----
            let Some(sel_cid) = st.selected_control.clone() else {
                return;
            };
            let mut changed = false;
            let mut delete = false;
            let mut start_learn: Option<LearnTarget> = None;
            let mut cancel_learn = false;
            let learn_active = snap
                .learn
                .as_ref()
                .map(|l| l.profile_id == profile_id && l.control_id == sel_cid)
                .unwrap_or(false);

            let mut edited: Option<ControlConfig> = None;
            {
                let ep = st.edit_profile.as_mut().unwrap();
                if let Some(c) = ep.profile.controls.get_mut(&sel_cid) {
                    panel(ui, |ui| {
                        ui.horizontal(|ui| {
                            section_title(ui, tr("Selected control"));
                            ui.label(
                                RichText::new(tr_fmt(
                                    "used by: {}",
                                    &[&usage_summary(&profile, &buttons_cfg, &sel_cid)],
                                ))
                                .size(11.5)
                                .color(c_muted()),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if quiet_danger_button(ui, tr("Delete control")).clicked() {
                                    delete = true;
                                }
                            });
                        });
                        ui.add_space(2.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                            ui.label(RichText::new(tr("Name")).size(11.5).color(c_muted()));
                            if ui
                                .add(egui::TextEdit::singleline(&mut c.name).desired_width(190.0))
                                .changed()
                            {
                                changed = true;
                            }
                            ui.label(RichText::new(tr("Type")).size(11.5).color(c_muted()));
                            for (kind, label, color) in [
                                (KIND_FADER, "Fader", c_fader()),
                                (KIND_BUTTON, "Button", c_button()),
                                (KIND_INDICATOR, "Indicator", c_indicator()),
                            ] {
                                let is_sel = c.kind == kind;
                                let fill = if is_sel { color.gamma_multiply(0.25) } else { c_surface2() };
                                let stroke = if is_sel {
                                    egui::Stroke::new(1.0, color)
                                } else {
                                    egui::Stroke::new(1.0, c_border())
                                };
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(tr(label)).size(12.0).color(if is_sel { color } else { c_text() }),
                                        )
                                        .fill(fill)
                                        .stroke(stroke)
                                        .corner_radius(egui::CornerRadius::same(5)),
                                    )
                                    .clicked()
                                {
                                    if c.kind != kind {
                                        c.kind = kind.to_string();
                                        changed = true;
                                    }
                                }
                            }
                        });

                        ui.horizontal_wrapped(|ui| {
                            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                            ui.label(RichText::new(tr("Command")).size(11.5).color(c_muted()));
                            let cur_cmd = MidiCommand::from_config_name(c.command_str()).unwrap_or(MidiCommand::Cc);
                            egui::ComboBox::from_id_salt(("control-cmd", &sel_cid))
                                .width(150.0)
                                .selected_text(tr(cur_cmd.display_name()))
                                .show_ui(ui, |ui| {
                                    for cmd in MidiCommand::ALL {
                                        if ui
                                            .selectable_label(
                                                cmd == cur_cmd,
                                                format!("{} ({})", tr(cmd.display_name()), cmd.config_name()),
                                            )
                                            .clicked()
                                        {
                                            c.command = Some(cmd.config_name().to_string());
                                            if !cmd.uses_number() {
                                                c.control = None;
                                            }
                                            if !cmd.is_channel_message() {
                                                c.channel = None;
                                            }
                                            changed = true;
                                        }
                                    }
                                });
                            if cur_cmd.is_channel_message() {
                                ui.label(RichText::new(tr("Channel")).size(11.5).color(c_muted()));
                                let mut ch = c.channel.unwrap_or(0) as i32 + 1;
                                if ui.add(egui::DragValue::new(&mut ch).range(1..=16)).changed() {
                                    c.channel = Some((ch - 1).clamp(0, 15) as u8);
                                    changed = true;
                                }
                            }
                            if cur_cmd.uses_number() {
                                let num_label = match cur_cmd {
                                    MidiCommand::NoteOn | MidiCommand::NoteOff => tr("Note"),
                                    MidiCommand::Cc => tr("CC #"),
                                    MidiCommand::PolyAftertouch => tr("Note"),
                                    MidiCommand::Program => tr("Program"),
                                    MidiCommand::ChannelAftertouch => tr("Pressure"),
                                    _ => tr("Number"),
                                };
                                ui.label(RichText::new(num_label).size(11.5).color(c_muted()));
                                let mut ctl = c.control.unwrap_or(0) as i32;
                                if ui.add(egui::DragValue::new(&mut ctl).range(0..=127)).changed() {
                                    c.control = Some(ctl.clamp(0, 127) as u8);
                                    changed = true;
                                }
                            }
                        });

                        ui.add_space(2.0);
                        ui.horizontal(|ui| {
                            if !c.is_indicator() {
                                let label = if learn_active {
                                    tr("Listening for MIDI…")
                                } else {
                                    tr("Learn control")
                                };
                                if ok_button(ui, label).clicked() {
                                    start_learn = Some(LearnTarget::All);
                                }
                                if learn_active && ghost_button(ui, tr("Cancel")).clicked() {
                                    cancel_learn = true;
                                }
                            }
                            if learn_active {
                                muted(ui, tr("Move the fader / press the button on your MIDI device now."));
                            }
                        });

                        // ---- type specific options ----
                        if c.is_fader() {
                            ui.add_space(4.0);
                            ui.add(egui::Separator::default().spacing(3.0));
                            section_title(ui, tr("Fader options"));
                            let is_delta = c.delta.is_some();
                            if toggle(ui, is_delta, tr("Infinite rotary (relative encoder)")) {
                                if is_delta {
                                    c.delta = Some(DeltaConfig {
                                        up: Some(1),
                                        down: Some(65),
                                        ..Default::default()
                                    });
                                } else {
                                    c.delta = None;
                                }
                                changed = true;
                            }
                            if let Some(d) = c.delta.as_mut() {
                                ui.horizontal_wrapped(|ui| {
                                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                                    let is_absolute = d.mode.as_deref() == Some("absolute");
                                    ui.label(RichText::new(tr("Encoder")).size(11.5).color(c_muted()));
                                    if tab(ui, tr("Relative"), !is_absolute, c_accent()).clicked()
                                        && is_absolute
                                    {
                                        d.mode = None;
                                        changed = true;
                                    }
                                    if tab(ui, tr("Absolute endless"), is_absolute, c_accent()).clicked()
                                        && !is_absolute
                                    {
                                        d.mode = Some("absolute".into());
                                        changed = true;
                                    }
                                });
                                if d.mode.as_deref() == Some("absolute") {
                                    muted_wrapped(
                                        ui,
                                        tr("Absolute endless: the encoder sends an absolute 0–127 position; the movement between messages changes the volume."),
                                    );
                                } else {
                                    muted_wrapped(
                                        ui,
                                        tr("Relative: the encoder sends up/down marker values (use Learn up / Learn down to capture them)."),
                                    );
                                }
                                ui.horizontal_wrapped(|ui| {
                                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                                    ui.label(RichText::new(tr("Up")).size(11.5).color(c_muted()));
                                    let mut v = d.up.unwrap_or(1) as i32;
                                    if ui.add(egui::DragValue::new(&mut v).range(0..=127)).changed() {
                                        d.up = Some(v.clamp(0, 127) as u16);
                                        changed = true;
                                    }
                                    if muted_link(ui, tr("Learn up")) {
                                        start_learn = Some(LearnTarget::DeltaUp);
                                    }
                                    ui.label(RichText::new(tr("Down")).size(11.5).color(c_muted()));
                                    let mut v = d.down.unwrap_or(65) as i32;
                                    if ui.add(egui::DragValue::new(&mut v).range(0..=127)).changed() {
                                        d.down = Some(v.clamp(0, 127) as u16);
                                        changed = true;
                                    }
                                    if muted_link(ui, tr("Learn down")) {
                                        start_learn = Some(LearnTarget::DeltaDown);
                                    }
                                    ui.label(RichText::new(tr("Steps")).size(11.5).color(c_muted()));
                                    let mut v = d.steps.unwrap_or(127) as i32;
                                    if ui.add(egui::DragValue::new(&mut v).range(1..=127)).changed() {
                                        d.steps = Some(v.clamp(1, 127) as u16);
                                        changed = true;
                                    }
                                });
                                ui.horizontal_wrapped(|ui| {
                                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                                    let up_inverted = d.up_direction.as_deref() == Some("down");
                                    if ghost_button(ui, if up_inverted { tr("Up value = down") } else { tr("Up value = up") }).clicked() {
                                        d.up_direction = if up_inverted { None } else { Some("down".into()) };
                                        changed = true;
                                    }
                                    let down_inverted = d.down_direction.as_deref() == Some("up");
                                    if ghost_button(ui, if down_inverted { tr("Down value = up") } else { tr("Down value = down") }).clicked() {
                                        d.down_direction = if down_inverted { None } else { Some("up".into()) };
                                        changed = true;
                                    }
                                });
                            } else {
                                muted_wrapped(ui, tr("Absolute fader: MIDI value 0–127 maps to 0–100% volume, with the logarithmic curve from Settings."));
                            }
                        }

                        if c.is_button() {
                            ui.add_space(4.0);
                            ui.add(egui::Separator::default().spacing(3.0));
                            section_title(ui, tr("Button input options"));
                            ui.horizontal_wrapped(|ui| {
                                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                                ui.label(RichText::new(tr("Push value")).size(11.5).color(c_muted()));
                                let mut v = c.push_value.unwrap_or(1) as i32;
                                if ui.add(egui::DragValue::new(&mut v).range(0..=127)).changed() {
                                    c.push_value = Some(v.clamp(0, 127) as u16);
                                    changed = true;
                                }
                                let vs = c.velocity_sensitive.unwrap_or(false);
                                if toggle(ui, vs, tr("Velocity sensitive")) {
                                    c.velocity_sensitive = if !vs { Some(true) } else { None };
                                    changed = true;
                                }
                            });
                            let auto = c.automatic_indicator.unwrap_or(false);
                            if toggle(ui, auto, tr("Automatic indicator (button LED usable as an indicator)")) {
                                c.automatic_indicator = if !auto { Some(true) } else { None };
                                changed = true;
                            }
                        }

                        if c.is_indicator() {
                            ui.add_space(4.0);
                            ui.add(egui::Separator::default().spacing(3.0));
                            section_title(ui, tr("Indicator options"));
                            ui.horizontal_wrapped(|ui| {
                                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                                ui.label(RichText::new(tr("Min")).size(11.5).color(c_muted()));
                                let mut v = c.min_value.unwrap_or(0) as i32;
                                if ui.add(egui::DragValue::new(&mut v).range(0..=16383)).changed() {
                                    c.min_value = Some(v.clamp(0, 16383) as u16);
                                    changed = true;
                                }
                                ui.label(RichText::new(tr("Max")).size(11.5).color(c_muted()));
                                let mut v = c.max_value_or_default() as i32;
                                if ui.add(egui::DragValue::new(&mut v).range(0..=16383)).changed() {
                                    c.max_value = Some(v.clamp(0, 16383) as u16);
                                    changed = true;
                                }
                                ui.label(RichText::new(tr("Test")).size(11.5).color(c_muted()));
                                let mut tv = c.max_value_or_default() as i32;
                                ui.add(egui::DragValue::new(&mut tv).range(0..=16383));
                                if ghost_button(ui, tr("Send test value")).clicked() {
                                    let _ = eng.tx_cmd.send(EngineCmd::SendTestOutput {
                                        profile_id: profile_id.clone(),
                                        control: c.clone(),
                                        value: tv.clamp(0, 16383) as u16,
                                    });
                                }
                            });
                            muted_wrapped(ui, tr("The indicator receives values from Min to Max, mapped from the group's volume (or mute state)."));
                        }
                    });
                    edited = Some(c.clone());
                }
            }

            if delete {
                if let Some(ep) = st.edit_profile.as_mut() {
                    ep.profile.controls.remove(&sel_cid);
                    for g in ep.profile.groups.values_mut() {
                        for role in [
                            &mut g.faders,
                            &mut g.indicators,
                            &mut g.meters,
                            &mut g.mute,
                            &mut g.mute_indicators,
                            &mut g.assign,
                            &mut g.assign_indicators,
                            &mut g.run,
                            &mut g.run_indicators,
                        ] {
                            role.retain(|x| x != &sel_cid);
                        }
                    }
                }
                st.selected_control = None;
                changed = true;
            }
            if cancel_learn {
                let _ = eng.tx_cmd.send(EngineCmd::CancelLearn);
            }
            if let Some(target) = start_learn {
                let _ = eng.tx_cmd.send(EngineCmd::StartLearn {
                    profile_id: profile_id.clone(),
                    control_id: sel_cid.clone(),
                    target,
                });
            }

            // ---- button action (system action for this button) ----
            if let Some(control) = &edited {
                if control.is_button() {
                    ui.add_space(6.0);
                    panel(ui, |ui| {
                        section_title(ui, tr("Button action"));
                        muted_wrapped(
                            ui,
                            tr("What this button does when pressed (in addition to any group role)."),
                        );
                        let current = buttons_cfg.get(&sel_cid).cloned().unwrap_or(ButtonConfig {
                            kind: String::new(),
                            data: Value::Object(Map::new()),
                            extra: Default::default(),
                        });
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(tr("Action")).size(11.5).color(c_muted()));
                            let current_label = if current.kind.is_empty() {
                                tr("None (no action)").to_string()
                            } else {
                                tr_static(&current.kind).to_string()
                            };
                            let mut chosen: Option<String> = None;
                            egui::ComboBox::from_id_salt(("btn-type", &profile_id, &sel_cid))
                                .width(240.0)
                                .selected_text(current_label)
                                .show_ui(ui, |ui| {
                                    if ui.selectable_label(current.kind.is_empty(), tr("None (no action)")).clicked() {
                                        chosen = Some(String::new());
                                    }
                                    for t in BUTTON_TYPES {
                                        if ui.selectable_label(current.kind == *t, tr(t)).clicked() {
                                            chosen = Some((*t).to_string());
                                        }
                                    }
                                });
                            if let Some(t) = chosen {
                                if t.is_empty() {
                                    let _ = eng.tx_cmd.send(EngineCmd::AssignButton {
                                        profile_id: profile_id.clone(),
                                        control_id: sel_cid.clone(),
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
                                        control_id: sel_cid.clone(),
                                        button: Some(b),
                                    });
                                }
                            }
                        });
                        if !current.kind.is_empty() {
                            ui.add_space(2.0);
                            ui.horizontal_wrapped(|ui| {
                                button_config_ui(ui, st, snap, eng, &profile_id, &sel_cid, &current);
                            });
                        }
                    });
                }
            }

            if changed {
                if let Some(ep) = st.edit_profile.as_ref() {
                    save_profile(eng, &profile_id, &ep.profile);
                }
            }

            ui.add_space(8.0);
            midi_monitor_panel(ui, st, snap);
        });
}

fn muted_link(ui: &mut Ui, text: &str) -> bool {
    ui.add(
        egui::Button::new(RichText::new(text).size(11.5).color(c_button()))
            .fill(egui::Color32::TRANSPARENT)
            .stroke(egui::Stroke::new(0.0, egui::Color32::TRANSPARENT)),
    )
    .clicked()
}

fn add_control(st: &mut UiState, eng: &EngineHandle, profile_id: &str, kind: &str) {
    let cid = new_ulid();
    let Some(ep) = st.edit_profile.as_mut() else { return };
    let (name, command) = match kind {
        KIND_FADER => ("New fader", "cc"),
        KIND_BUTTON => ("New button", "cc"),
        _ => ("New indicator", "noteon"),
    };
    ep.profile.controls.insert(
        cid.clone(),
        ControlConfig {
            name: name.to_string(),
            kind: kind.to_string(),
            command: Some(command.to_string()),
            channel: Some(0),
            control: Some(0),
            ..Default::default()
        },
    );
    st.selected_control = Some(cid);
    save_profile(eng, profile_id, &ep.profile);
}

/// MIDI monitor, shared by the Control page and the Live mixer.
pub fn midi_monitor_panel(ui: &mut Ui, st: &mut UiState, snap: &Snapshot) {
    panel(ui, |ui| {
        ui.horizontal(|ui| {
            section_title(ui, tr("MIDI monitor"));
            let mut v = st.show_midi_log;
            if ui.checkbox(&mut v, tr("Show")).changed() {
                st.show_midi_log = v;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                muted(ui, &tr_fmt("last {} messages", &[&snap.midi_log.len().to_string()]));
            });
        });
        if st.show_midi_log {
            egui::ScrollArea::vertical()
                .id_salt("midi-log")
                .max_height(170.0)
                .stick_to_bottom(true)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if snap.midi_log.is_empty() {
                        muted(ui, tr("No MIDI messages yet. Move a fader or press a pad on your controller."));
                    }
                    for e in &snap.midi_log {
                        let color = match e.direction {
                            "IN" => c_button(),
                            "OUT" => c_fader(),
                            _ => c_muted(),
                        };
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&e.time).monospace().color(c_faint()).size(11.5));
                            ui.label(RichText::new(e.direction).monospace().color(color).size(11.5).strong());
                            ui.label(RichText::new(&e.text).monospace().color(c_text()).size(12.0));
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
            ui.label(RichText::new(tr("File")).size(11.5).color(c_muted()));
            let path = btn.data_str("path").unwrap_or("").to_string();
            let mut edited = path.clone();
            if ui
                .add(
                    egui::TextEdit::singleline(&mut edited)
                        .desired_width(360.0)
                        .hint_text("C:\\Path\\to\\program.exe"),
                )
                .changed()
            {
                data_map(&mut btn).insert("path".into(), Value::String(edited));
                changed = true;
            }
            if ghost_button(ui, tr("Browse…")).clicked() {
                if let Some(p) = crate::file_dialog::pick_file("Choose a file to run") {
                    data_map(&mut btn).insert("path".into(), Value::String(p));
                    changed = true;
                }
            }
            if ghost_button(ui, tr("Test")).clicked() {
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
                tr("Selected devices (each press switches to the next connected one):")
            } else {
                tr("Select the device to set as the Windows default:")
            };
            ui.label(RichText::new(hint).size(11.5).color(c_muted()));
            ui.horizontal_wrapped(|ui| {
                let mut any = false;
                for d in snap.devices.iter().filter(|d| d.flow == flow) {
                    any = true;
                    let is_sel = selected.contains(&d.id);
                    let color = if is_sel { c_ok() } else { c_muted() };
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
                    muted(ui, tr("No matching audio devices connected."));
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
            if capturing {
                ui.label(RichText::new(tr("Press the key combination now…")).color(c_accent()).strong());
            } else if code == 0 {
                ui.label(RichText::new(tr("Not set")).size(12.0).color(c_muted()));
            } else {
                ui.label(RichText::new(combo_label(code, ctrl, shift, alt)).strong().color(c_accent()));
            }
            if ghost_button(ui, if capturing { tr("Cancel capture") } else { tr("Set key combination…") }).clicked() {
                st.capturing_key = if capturing { None } else { Some(cid.to_string()) };
            }
            if code != 0 && ghost_button(ui, tr("Test")).clicked() {
                let _ = eng.tx_cmd.send(EngineCmd::SendKeyCombination {
                    key_code: code,
                    ctrl,
                    shift,
                    alt,
                });
            }
            if code != 0 && quiet_danger_button(ui, tr("Clear")).clicked() {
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
            muted(ui, tr("Sends the Windows media key when pressed. No further configuration needed."));
        }
        other => {
            muted(ui, &tr_fmt("No configuration needed for \"{}\".", &[&tr_static(other)]));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn control(kind: &str, command: &str, channel: u8, num: u8) -> ControlConfig {
        ControlConfig {
            name: "X".into(),
            kind: kind.into(),
            command: Some(command.into()),
            channel: Some(channel),
            control: Some(num),
            ..Default::default()
        }
    }

    #[test]
    fn midi_summary_formats() {
        assert_eq!(midi_summary(&control(KIND_FADER, "cc", 0, 32)), "CC · 32 · Ch 1");
        assert_eq!(midi_summary(&control(KIND_BUTTON, "noteon", 9, 60)), "NoteOn · 60 · Ch 10");
        assert_eq!(midi_summary(&control(KIND_FADER, "pitch", 8, 0)), "Pitch · Ch 9");
    }

    #[test]
    fn usage_summary_merges_group_roles_and_action() {
        let mut profile = Profile::new_custom();
        profile.groups.insert(
            "G1".into(),
            crate::config::GroupConfig {
                name: "BROWSER".into(),
                faders: vec!["F1".into()],
                mute: vec!["B1".into()],
                ..Default::default()
            },
        );
        let mut buttons = BTreeMap::new();
        buttons.insert(
            "B1".to_string(),
            ButtonConfig {
                kind: "Media: Play".into(),
                data: serde_json::json!({}),
                ..Default::default()
            },
        );
        assert_eq!(usage_summary(&profile, &buttons, "F1"), "BROWSER · Volume");
        assert_eq!(usage_summary(&profile, &buttons, "B1"), "BROWSER · Mute; Action · Media: Play");
        assert_eq!(usage_summary(&profile, &buttons, "NOPE"), "Unassigned");
    }
}

/// Re-export used by live.rs tests / other modules.
#[allow(dead_code)]
pub fn _role_list_len(g: &crate::config::GroupConfig, role: &str) -> usize {
    role_list(g, role).len()
}
