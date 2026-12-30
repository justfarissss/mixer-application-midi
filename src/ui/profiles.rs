//! Profiles page: profile list, assignments, group mapping, control editor.
//! Compact "MIDI Mixer RS" layout: flat lists, hairline separators, no nested
//! cards.

use std::collections::BTreeMap;

use eframe::egui::{self, Color32, RichText, Ui};

use super::theme::*;
use super::{EditProfile, ProfileTab, UiState};
use crate::config::{
    path_key, ControlConfig, DeltaConfig, GroupAssignment, GroupConfig, Profile, KIND_BUTTON,
    KIND_FADER, KIND_INDICATOR,
};
use crate::engine::{EngineCmd, EngineHandle, LearnTarget, Snapshot};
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

const ROLES: &[(&str, &str)] = &[
    ("faders", "Volume"),
    ("indicators", "Volume LEDs"),
    ("meters", "Peak meters"),
    ("mute", "Mute"),
    ("muteIndicators", "Mute LEDs"),
    ("assign", "Assign"),
    ("assignIndicators", "Assign LEDs"),
    ("run", "Run"),
    ("runIndicators", "Run LEDs"),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum RoleKind {
    Fader,
    Indicator,
    Button,
}

fn role_kind(role: &str) -> RoleKind {
    match role {
        "faders" => RoleKind::Fader,
        "indicators" | "meters" | "assignIndicators" | "runIndicators" | "muteIndicators" => {
            RoleKind::Indicator
        }
        _ => RoleKind::Button,
    }
}

fn role_list<'a>(g: &'a GroupConfig, role: &str) -> &'a Vec<String> {
    match role {
        "faders" => &g.faders,
        "indicators" => &g.indicators,
        "meters" => &g.meters,
        "mute" => &g.mute,
        "muteIndicators" => &g.mute_indicators,
        "assign" => &g.assign,
        "assignIndicators" => &g.assign_indicators,
        "run" => &g.run,
        "runIndicators" => &g.run_indicators,
        _ => &g.faders,
    }
}

fn role_list_mut<'a>(g: &'a mut GroupConfig, role: &str) -> &'a mut Vec<String> {
    match role {
        "faders" => &mut g.faders,
        "indicators" => &mut g.indicators,
        "meters" => &mut g.meters,
        "mute" => &mut g.mute,
        "muteIndicators" => &mut g.mute_indicators,
        "assign" => &mut g.assign,
        "assignIndicators" => &mut g.assign_indicators,
        "run" => &mut g.run,
        "runIndicators" => &mut g.run_indicators,
        _ => &mut g.faders,
    }
}

fn eligible_controls(
    controls: &BTreeMap<String, ControlConfig>,
    role: &str,
) -> Vec<(String, String)> {
    let kind = role_kind(role);
    let wants_auto_indicator = matches!(
        role,
        "indicators" | "meters" | "muteIndicators" | "assignIndicators" | "runIndicators"
    );
    controls
        .iter()
        .filter(|(_, c)| match kind {
            RoleKind::Fader => c.is_fader(),
            RoleKind::Button => c.is_button(),
            RoleKind::Indicator => {
                c.is_indicator()
                    || (wants_auto_indicator && c.is_button() && c.automatic_indicator == Some(true))
            }
        })
        .map(|(id, c)| {
            let suffix = if kind == RoleKind::Indicator && c.is_button() {
                " (auto)"
            } else {
                ""
            };
            (id.clone(), format!("{}{}", c.name, suffix))
        })
        .collect()
}

fn save_profile(eng: &EngineHandle, profile_id: &str, profile: &Profile) {
    let _ = eng.tx_cmd.send(EngineCmd::SaveProfile {
        id: profile_id.to_string(),
        profile: profile.clone(),
    });
}

/// Short controller name derived from a MIDI input port name.
pub fn controller_name(input: &str) -> String {
    crate::config::controller_name(input)
}

pub fn show(ui: &mut Ui, st: &mut UiState, snap: &Snapshot, eng: &EngineHandle) {
    ui.horizontal_top(|ui| {
        // ---------------- left: profile list ----------------
        ui.allocate_ui_with_layout(
            egui::vec2(210.0, ui.available_height()),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Profiles").size(14.0).strong().color(TEXT));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ghost_button(ui, "+ New").clicked() {
                            let _ = eng.tx_cmd.send(EngineCmd::CreateProfile);
                        }
                    });
                });
                ui.add_space(2.0);
                egui::ScrollArea::vertical()
                    .id_salt("profiles-list")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if snap.config.custom_profiles.is_empty() {
                            muted_wrapped(ui, "No profiles yet. Press “+ New” to create one.");
                        }
                        for (id, profile) in snap.config.sorted_profiles() {
                            let selected = st.selected_profile.as_deref() == Some(id.as_str());
                            let active = snap.config.is_active(&id);
                            let loaded = snap.active.contains_key(&id);
                            let resp = list_row(ui, selected, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(&profile.name).strong().size(13.5).color(TEXT));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if loaded {
                                            dot(ui, OK);
                                        } else if active {
                                            dot(ui, ACCENT);
                                        }
                                    });
                                });
                                let inputs = profile.all_inputs();
                                let input_text = if inputs.is_empty() {
                                    "No MIDI input".to_string()
                                } else {
                                    inputs.join(" + ")
                                };
                                ui.label(RichText::new(input_text).size(11.0).color(MUTED));
                            });
                            let rect = resp.response.rect;
                            let click = ui.interact(rect, ui.scope_id().with(("profile-item", &id)), egui::Sense::click());
                            if click.hovered() && !selected {
                                ui.painter().rect_filled(rect, egui::CornerRadius::same(6), SURFACE_2.gamma_multiply(0.5));
                            }
                            if click.clicked() && !selected {
                                st.selected_profile = Some(id.clone());
                                st.profile_tab = ProfileTab::Assignments;
                                st.selected_group = None;
                                st.selected_control = None;
                                st.edit_profile = Some(EditProfile {
                                    id: id.clone(),
                                    profile: profile.clone(),
                                });
                                st.last_snapshot_profile = Some((id.clone(), profile.clone()));
                            }
                            ui.add_space(1.0);
                        }
                    });
            },
        );

        ui.add_space(8.0);

        // ---------------- right: detail ----------------
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), ui.available_height()),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                if st.edit_profile.is_none() {
                    ui.add_space(60.0);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new("Select a profile").size(16.0).strong());
                        muted(ui, "Pick a profile on the left, or create a new one with “+ New”.");
                    });
                    return;
                }
                let profile_id = st.edit_profile.as_ref().unwrap().id.clone();
                let is_active = snap.config.is_active(&profile_id);
                let is_loaded = snap.active.contains_key(&profile_id);

                let mut load_toggle = false;
                let mut duplicate = false;
                let mut delete = false;

                // ---- header: name + input/output + actions ----
                panel(ui, |ui| {
                    let ep = st.edit_profile.as_mut().unwrap();
                    let name_before = ep.profile.name.clone();
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut ep.profile.name)
                                .font(egui::FontId::proportional(20.0))
                                .desired_width(300.0)
                                .frame(egui::Frame::NONE),
                        );
                        if ep.profile.name != name_before {
                            save_profile(eng, &profile_id, &ep.profile);
                        }
                        if is_loaded {
                            status(ui, "LOADED", OK);
                        } else if is_active {
                            status(ui, "WAITING FOR MIDI", ACCENT);
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if is_active {
                                if ghost_button(ui, "Unload").clicked() {
                                    load_toggle = true;
                                }
                            } else {
                                let label = if ep.profile.input.trim().is_empty() {
                                    "Load (choose input)"
                                } else {
                                    "Load profile"
                                };
                                if ok_button(ui, label).clicked() {
                                    load_toggle = true;
                                }
                            }
                            if ghost_button(ui, "Duplicate").clicked() {
                                duplicate = true;
                            }
                            if quiet_danger_button(ui, "Delete").clicked() {
                                delete = true;
                            }
                        });
                    });

                    ui.add_space(4.0);
                    let mut changed = false;
                    ui.horizontal_wrapped(|ui| {
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                        ui.label(RichText::new("Input").size(11.5).color(MUTED));
                        let cur_in = ep.profile.input.clone();
                        egui::ComboBox::from_id_salt(("profile-input", &profile_id))
                            .width(200.0)
                            .selected_text(if cur_in.is_empty() {
                                "None".to_string()
                            } else {
                                cur_in.clone()
                            })
                            .show_ui(ui, |ui| {
                                if ui.selectable_label(cur_in.is_empty(), "None").clicked() {
                                    ep.profile.input = String::new();
                                    let extras = ep.profile.extra_inputs();
                                    ep.profile.set_extra_inputs(extras);
                                    changed = true;
                                }
                                for p in &snap.midi_ports.inputs {
                                    if ui.selectable_label(&cur_in == p, p).clicked() {
                                        ep.profile.input = p.clone();
                                        // A brand new profile is named after its controller.
                                        if ep.profile.name.trim().is_empty() || ep.profile.name == "New profile" {
                                            ep.profile.name = controller_name(p);
                                        }
                                        changed = true;
                                    }
                                }
                                if !cur_in.is_empty() && !snap.midi_ports.inputs.contains(&cur_in) {
                                    ui.separator();
                                    ui.label(RichText::new(format!("{cur_in} (not connected)")).color(MUTED));
                                }
                            });
                        ui.add_space(6.0);
                        ui.label(RichText::new("Output").size(11.5).color(MUTED));
                        let cur_out = ep.profile.output.clone();
                        egui::ComboBox::from_id_salt(("profile-output", &profile_id))
                            .width(200.0)
                            .selected_text(if cur_out.is_empty() {
                                "None".to_string()
                            } else {
                                cur_out.clone()
                            })
                            .show_ui(ui, |ui| {
                                if ui.selectable_label(cur_out.is_empty(), "None").clicked() {
                                    ep.profile.output = String::new();
                                    changed = true;
                                }
                                for p in &snap.midi_ports.outputs {
                                    if ui.selectable_label(cur_out == *p, p).clicked() {
                                        ep.profile.output = p.clone();
                                        changed = true;
                                    }
                                }
                                if !cur_out.is_empty() && !snap.midi_ports.outputs.contains(&cur_out) {
                                    ui.separator();
                                    ui.label(RichText::new(format!("{cur_out} (not connected)")).color(MUTED));
                                }
                            });
                        // Extra MIDI inputs (multi-controller support)
                        let extras = ep.profile.extra_inputs();
                        for ex in &extras {
                            if chip(ui, &format!("+ {} ×", ex), BUTTON).clicked() {
                                let mut new_extras = extras.clone();
                                new_extras.retain(|x| x != ex);
                                ep.profile.set_extra_inputs(new_extras);
                                changed = true;
                            }
                        }
                        egui::ComboBox::from_id_salt(("profile-extra-input", &profile_id))
                            .width(130.0)
                            .selected_text("+ Extra input")
                            .show_ui(ui, |ui| {
                                let mut any = false;
                                for p in &snap.midi_ports.inputs {
                                    if *p == ep.profile.input || extras.contains(p) {
                                        continue;
                                    }
                                    any = true;
                                    if ui.selectable_label(false, p).clicked() {
                                        let mut new_extras = extras.clone();
                                        new_extras.push(p.clone());
                                        ep.profile.set_extra_inputs(new_extras);
                                        changed = true;
                                    }
                                }
                                if !any {
                                    ui.label(RichText::new("No other MIDI inputs connected").color(MUTED));
                                }
                            });
                    });
                    if changed {
                        save_profile(eng, &profile_id, &ep.profile);
                    }
                    if is_active && !is_loaded && !ep.profile.input.is_empty() {
                        ui.label(
                            RichText::new(format!(
                                "Waiting for MIDI input “{}” – it connects automatically when the device is available.",
                                ep.profile.input
                            ))
                            .size(11.5)
                            .color(ACCENT),
                        );
                    }
                });

                if load_toggle {
                    if is_active {
                        let _ = eng.tx_cmd.send(EngineCmd::UnloadProfile(profile_id.clone()));
                    } else {
                        let _ = eng.tx_cmd.send(EngineCmd::LoadProfile(profile_id.clone()));
                    }
                }
                if duplicate {
                    let _ = eng.tx_cmd.send(EngineCmd::DuplicateProfile(profile_id.clone()));
                }
                if delete {
                    st.confirm_delete_profile = Some(profile_id.clone());
                }
                if let Some(cid) = st.confirm_delete_profile.clone() {
                    let mut do_delete = false;
                    let mut cancel = false;
                    panel(ui, |ui| {
                        ui.label(RichText::new("Delete this profile?").strong().color(DANGER));
                        muted(ui, "The profile and its assignments are removed from disk. This cannot be undone.");
                        ui.horizontal(|ui| {
                            if danger_button(ui, "Delete").clicked() {
                                do_delete = true;
                            }
                            if ghost_button(ui, "Cancel").clicked() {
                                cancel = true;
                            }
                        });
                    });
                    if do_delete {
                        let _ = eng.tx_cmd.send(EngineCmd::DeleteProfile(cid));
                        st.confirm_delete_profile = None;
                    }
                    if cancel {
                        st.confirm_delete_profile = None;
                    }
                }

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if tab(ui, "Assignments", st.profile_tab == ProfileTab::Assignments, ACCENT).clicked() {
                        st.profile_tab = ProfileTab::Assignments;
                    }
                    if tab(ui, "Groups", st.profile_tab == ProfileTab::Groups, ACCENT).clicked() {
                        st.profile_tab = ProfileTab::Groups;
                    }
                    if tab(ui, "Controls", st.profile_tab == ProfileTab::Controls, ACCENT).clicked() {
                        st.profile_tab = ProfileTab::Controls;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let ep = st.edit_profile.as_ref().unwrap();
                        muted(
                            ui,
                            &format!("{} groups · {} controls", ep.profile.groups.len(), ep.profile.controls.len()),
                        );
                    });
                });
                ui.add_space(2.0);
                match st.profile_tab {
                    ProfileTab::Assignments => assignments_tab(ui, st, snap, eng, &profile_id),
                    ProfileTab::Groups => groups_tab(ui, st, eng, &profile_id),
                    ProfileTab::Controls => controls_tab(ui, st, snap, eng, &profile_id),
                }
            },
        );
    });
}

// ---------------------------------------------------------------------------
// Assignments tab
// ---------------------------------------------------------------------------

/// One visual row in the assignments list: several config entries that refer
/// to the same application (same exe file name) or the same device are merged
/// into a single row.
#[derive(Clone, Default)]
pub struct AssignmentRow {
    pub group_key: String,
    pub label: String,
    /// "audio device", "app in foreground" or "" (application)
    pub detail: String,
    pub sub: String,
    pub live: bool,
    /// Assignment keys (`GroupAssignment::key()`) folded into this row.
    pub keys: Vec<String>,
    pub paths: Vec<String>,
}

pub fn build_assignment_rows(assignments: &[GroupAssignment], snap: &Snapshot) -> Vec<AssignmentRow> {
    let mut rows: Vec<AssignmentRow> = Vec::new();
    for a in assignments {
        let (group_key, label, detail, paths, live) = match a.kind.as_str() {
            "session" => {
                let paths = a.session_paths();
                let first = paths.first().cloned().unwrap_or_default();
                let fname = std::path::Path::new(&first)
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| {
                        if first.is_empty() {
                            "Application".into()
                        } else {
                            first.clone()
                        }
                    });
                let live = paths.iter().any(|p| {
                    snap.sessions.iter().any(|s| {
                        s.exe
                            .as_deref()
                            .map(|e| path_key(e) == path_key(p))
                            .unwrap_or(false)
                    })
                });
                (format!("session:{}", fname.to_lowercase()), fname, String::new(), paths, live)
            }
            "device" => {
                let id = a.id.clone().unwrap_or_default();
                let name = snap
                    .devices
                    .iter()
                    .find(|d| d.id == id)
                    .map(|d| d.name.clone())
                    .unwrap_or_else(|| format!("Device {}", &id[..id.len().min(24)]));
                let live = snap.devices.iter().any(|d| d.id == id);
                (format!("device:{id}"), name, "audio device".to_string(), vec![id], live)
            }
            "focus" => (
                "focus".to_string(),
                "Focus".to_string(),
                "app in foreground".to_string(),
                vec![],
                true,
            ),
            other => {
                let id = a.id.clone().unwrap_or_default();
                (
                    format!("{other}:{id}"),
                    format!("{other} {id}"),
                    String::new(),
                    vec![],
                    false,
                )
            }
        };
        if let Some(row) = rows.iter_mut().find(|r| r.group_key == group_key) {
            row.keys.push(a.key());
            row.live = row.live || live;
            row.paths.extend(paths);
        } else {
            rows.push(AssignmentRow {
                group_key,
                label,
                detail,
                sub: String::new(),
                live,
                keys: vec![a.key()],
                paths,
            });
        }
    }
    for r in rows.iter_mut() {
        r.paths.sort();
        r.paths.dedup();
        if r.sub.is_empty() {
            r.sub = r.paths.first().cloned().unwrap_or_default();
        }
    }
    rows
}

fn assignments_tab(ui: &mut Ui, st: &mut UiState, snap: &Snapshot, eng: &EngineHandle, profile_id: &str) {
    let profile = st.edit_profile.as_ref().unwrap().profile.clone();
    if !snap.config.is_active(profile_id) {
        muted(
            ui,
            "This profile is not loaded. Load it to control apps; assignments can still be edited and saved.",
        );
    }
    let device_cfg = snap.config.device_config(profile_id);
    egui::ScrollArea::vertical()
        .id_salt("assignments-tab")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if profile.groups.is_empty() {
                muted(ui, "This profile has no groups yet. Add groups in the Groups tab.");
            }
            for (gid, g) in &profile.groups {
                let live = snap
                    .active
                    .get(profile_id)
                    .and_then(|a| a.groups.iter().find(|x| x.id == *gid));
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&g.name).size(14.0).strong().color(TEXT));
                    if let Some(l) = live {
                        if l.running {
                            status(ui, &pct(l.volume), OK);
                        }
                        if l.muted {
                            status(ui, "MUTED", DANGER);
                        }
                        if !l.running && l.assigned {
                            status(ui, "NOT RUNNING", MUTED);
                        }
                    }
                    if let Some(l) = live {
                        if !l.targets.is_empty() {
                            ui.label(RichText::new(l.targets.join(", ")).size(11.0).color(FAINT));
                        }
                    }
                });
                let assignments = device_cfg.groups.get(gid).cloned().unwrap_or_default();
                ui.add(egui::Separator::default().spacing(2.0));
                if assignments.is_empty() {
                    muted(ui, "No application or device assigned.");
                }
                let rows = build_assignment_rows(&assignments, snap);
                for row in &rows {
                    ui.horizontal(|ui| {
                        let color = if row.live { OK } else { FAINT };
                        dot(ui, color);
                        ui.label(RichText::new(&row.label).strong().size(13.0).color(TEXT));
                        let status_text = if row.detail == "audio device" {
                            if row.live { "connected" } else { "not connected" }
                        } else if row.detail == "app in foreground" {
                            ""
                        } else if row.live {
                            "running"
                        } else {
                            "not running"
                        };
                        if !status_text.is_empty() {
                            ui.label(RichText::new(status_text).size(11.5).color(color));
                        }
                        if row.paths.len() > 1 {
                            ui.label(RichText::new(format!("· {} paths", row.paths.len())).size(11.5).color(MUTED));
                        }
                        if !row.sub.is_empty() {
                            ui.label(RichText::new(short_path(&row.sub)).size(11.0).color(FAINT))
                                .on_hover_text(&row.sub);
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if quiet_danger_button(ui, "Remove").clicked() {
                                for key in &row.keys {
                                    let _ = eng.tx_cmd.send(EngineCmd::UnassignGroup {
                                        profile_id: profile_id.to_string(),
                                        group_id: gid.clone(),
                                        key: key.clone(),
                                    });
                                }
                            }
                        });
                    });
                }
                ui.add_space(3.0);
                ui.horizontal(|ui| {
                    let mut selected: Option<GroupAssignment> = None;
                    egui::ComboBox::from_id_salt(("assign-session", profile_id, gid))
                        .width(270.0)
                        .selected_text("+ Assign application…")
                        .show_ui(ui, |ui| {
                            if ui.selectable_label(false, "Focus (app in foreground)").clicked() {
                                selected = Some(GroupAssignment::focus());
                            }
                            ui.separator();
                            let mut shown = 0;
                            for s in &snap.sessions {
                                if let Some(exe) = &s.exe {
                                    shown += 1;
                                    let label = format!("{}  —  {}", s.name, short_path(exe));
                                    if ui.selectable_label(false, label).on_hover_text(exe).clicked() {
                                        selected = Some(GroupAssignment::session(vec![exe.clone()]));
                                    }
                                }
                            }
                            if shown == 0 {
                                ui.label(RichText::new("No audio applications found yet").color(MUTED));
                            }
                        });
                    egui::ComboBox::from_id_salt(("assign-device", profile_id, gid))
                        .width(240.0)
                        .selected_text("+ Assign audio device…")
                        .show_ui(ui, |ui| {
                            for d in &snap.devices {
                                let label = format!(
                                    "{}  ({})",
                                    d.name,
                                    match d.flow {
                                        crate::audio::DeviceFlow::Render => "output",
                                        crate::audio::DeviceFlow::Capture => "input",
                                    }
                                );
                                if ui.selectable_label(false, label).on_hover_text(&d.id).clicked() {
                                    selected = Some(GroupAssignment::device(d.id.clone()));
                                }
                            }
                        });
                    if let Some(a) = selected {
                        let _ = eng.tx_cmd.send(EngineCmd::AssignGroup {
                            profile_id: profile_id.to_string(),
                            group_id: gid.clone(),
                            assignment: a,
                        });
                    }
                    if !assignments.is_empty() && quiet_danger_button(ui, "Clear").clicked() {
                        let _ = eng.tx_cmd.send(EngineCmd::ClearGroupAssignments {
                            profile_id: profile_id.to_string(),
                            group_id: gid.clone(),
                        });
                    }
                });
            }
        });
}

// ---------------------------------------------------------------------------
// Groups tab
// ---------------------------------------------------------------------------

fn groups_tab(ui: &mut Ui, st: &mut UiState, eng: &EngineHandle, profile_id: &str) {
    let profile = st.edit_profile.as_ref().unwrap().profile.clone();
    let group_ids: Vec<String> = profile.groups.keys().cloned().collect();
    if st
        .selected_group
        .as_ref()
        .map(|g| !group_ids.contains(g))
        .unwrap_or(true)
    {
        st.selected_group = group_ids.first().cloned();
    }
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(180.0, ui.available_height()),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                if ghost_button(ui, "+ New group").clicked() {
                    let gid = new_ulid();
                    if let Some(ep) = st.edit_profile.as_mut() {
                        ep.profile.groups.insert(
                            gid.clone(),
                            GroupConfig {
                                name: "New group".into(),
                                ..Default::default()
                            },
                        );
                        save_profile(eng, profile_id, &ep.profile);
                    }
                    st.selected_group = Some(gid);
                }
                ui.add_space(2.0);
                egui::ScrollArea::vertical()
                    .id_salt("groups-list")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for gid in &group_ids {
                            let g = &profile.groups[gid];
                            let sel = st.selected_group.as_deref() == Some(gid.as_str());
                            let resp = list_row(ui, sel, |ui| {
                                ui.label(RichText::new(&g.name).size(13.5).color(if sel { TEXT } else { TEXT }));
                            });
                            let click = ui.interact(resp.response.rect, ui.scope_id().with(("group-item", gid)), egui::Sense::click());
                            if click.clicked() {
                                st.selected_group = Some(gid.clone());
                            }
                            ui.add_space(1.0);
                        }
                        if group_ids.is_empty() {
                            muted_wrapped(ui, "No groups yet.");
                        }
                    });
            },
        );
        ui.add_space(6.0);
        let Some(sel_gid) = st.selected_group.clone() else {
            muted(ui, "Create a group to map controls to it.");
            return;
        };
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), ui.available_height()),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("group-editor")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let mut changed = false;
                        let mut delete_group = false;
                        let ep = st.edit_profile.as_mut().unwrap();
                        let controls_snapshot = ep.profile.controls.clone();
                        let Some(g) = ep.profile.groups.get_mut(&sel_gid) else { return };
                        panel(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Group name").size(11.5).color(MUTED));
                                if ui
                                    .add(egui::TextEdit::singleline(&mut g.name).desired_width(240.0))
                                    .changed()
                                {
                                    changed = true;
                                }
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if quiet_danger_button(ui, "Delete group").clicked() {
                                        delete_group = true;
                                    }
                                });
                            });
                        });
                        ui.add_space(2.0);
                        for (role, label) in ROLES {
                            let selected = role_list(g, role).clone();
                            let eligible = eligible_controls(&controls_snapshot, role);
                            ui.horizontal_wrapped(|ui| {
                                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                                ui.label(RichText::new(*label).size(12.0).color(MUTED));
                                if selected.is_empty() {
                                    ui.label(RichText::new("· none").size(11.5).color(FAINT));
                                }
                                let mut remove: Option<String> = None;
                                for cid in &selected {
                                    let c = controls_snapshot.get(cid);
                                    let name = c.map(|c| c.name.clone()).unwrap_or_else(|| cid.clone());
                                    let suffix = if role_kind(role) == RoleKind::Indicator
                                        && c.map(|c| c.is_button()).unwrap_or(false)
                                    {
                                        " (auto)"
                                    } else {
                                        ""
                                    };
                                    let color = match role_kind(role) {
                                        RoleKind::Fader => FADER,
                                        RoleKind::Button => BUTTON,
                                        RoleKind::Indicator => INDICATOR,
                                    };
                                    if chip(ui, &format!("{} {} ×", name, suffix), color)
                                        .on_hover_text("Click to remove")
                                        .clicked()
                                    {
                                        remove = Some(cid.clone());
                                    }
                                }
                                if let Some(cid) = remove {
                                    role_list_mut(g, role).retain(|x| x != &cid);
                                    changed = true;
                                }
                                let options: Vec<(String, String)> = eligible
                                    .iter()
                                    .filter(|(id, _)| !selected.contains(id))
                                    .cloned()
                                    .collect();
                                if !options.is_empty() {
                                    egui::ComboBox::from_id_salt(("add-role", &sel_gid, role))
                                        .selected_text("+ Add")
                                        .width(72.0)
                                        .show_ui(ui, |ui| {
                                            for (cid, name) in options {
                                                if ui.selectable_label(false, name).clicked() {
                                                    role_list_mut(g, role).push(cid.clone());
                                                    changed = true;
                                                }
                                            }
                                        });
                                }
                            });
                            ui.add(egui::Separator::default().spacing(3.0));
                        }
                        if delete_group {
                            ep.profile.groups.remove(&sel_gid);
                            st.selected_group = None;
                            changed = true;
                        }
                        if changed {
                            save_profile(eng, profile_id, &ep.profile);
                        }
                    });
            },
        );
    });
}

// ---------------------------------------------------------------------------
// Controls tab
// ---------------------------------------------------------------------------

fn controls_tab(
    ui: &mut Ui,
    st: &mut UiState,
    snap: &Snapshot,
    eng: &EngineHandle,
    profile_id: &str,
) {
    let profile = st.edit_profile.as_ref().unwrap().profile.clone();
    let mut control_ids: Vec<String> = profile.controls.keys().cloned().collect();
    control_ids.sort_by(|a, b| {
        profile.controls[a]
            .name
            .to_lowercase()
            .cmp(&profile.controls[b].name.to_lowercase())
    });
    if st
        .selected_control
        .as_ref()
        .map(|c| !control_ids.contains(c))
        .unwrap_or(true)
    {
        st.selected_control = control_ids.first().cloned();
    }
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(185.0, ui.available_height()),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    if ghost_button(ui, "+ Fader").clicked() {
                        add_control(st, eng, profile_id, KIND_FADER);
                    }
                    if ghost_button(ui, "+ Button").clicked() {
                        add_control(st, eng, profile_id, KIND_BUTTON);
                    }
                    if ghost_button(ui, "+ Indicator").clicked() {
                        add_control(st, eng, profile_id, KIND_INDICATOR);
                    }
                });
                ui.add_space(2.0);
                egui::ScrollArea::vertical()
                    .id_salt("controls-list")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for cid in &control_ids {
                            let c = &profile.controls[cid];
                            let (color, tag) = match c.kind.as_str() {
                                KIND_FADER => (FADER, "FADER"),
                                KIND_BUTTON => (BUTTON, "BUTTON"),
                                _ => (INDICATOR, "LED"),
                            };
                            let sel = st.selected_control.as_deref() == Some(cid.as_str());
                            let resp = list_row(ui, sel, |ui| {
                                ui.horizontal(|ui| {
                                    dot(ui, color);
                                    ui.label(RichText::new(&c.name).size(13.0).color(TEXT));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        ui.label(RichText::new(tag).size(10.0).color(FAINT));
                                    });
                                });
                            });
                            let click = ui.interact(resp.response.rect, ui.scope_id().with(("control-item", cid)), egui::Sense::click());
                            if click.clicked() {
                                st.selected_control = Some(cid.clone());
                            }
                            ui.add_space(1.0);
                        }
                        if control_ids.is_empty() {
                            muted_wrapped(ui, "No controls yet. Add a fader, button or indicator.");
                        }
                    });
            },
        );
        ui.add_space(6.0);
        let Some(sel_cid) = st.selected_control.clone() else {
            muted(ui, "Create a control to map your MIDI controller.");
            return;
        };
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), ui.available_height()),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("control-editor")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let mut changed = false;
                        let mut delete = false;
                        let mut start_learn: Option<LearnTarget> = None;
                        let mut cancel_learn = false;
                        let learn_active = snap
                            .learn
                            .as_ref()
                            .map(|l| l.profile_id == profile_id && l.control_id == sel_cid)
                            .unwrap_or(false);
                        {
                            let ep = st.edit_profile.as_mut().unwrap();
                            let Some(c) = ep.profile.controls.get_mut(&sel_cid) else { return };
                            panel(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("Name").size(11.5).color(MUTED));
                                    if ui
                                        .add(egui::TextEdit::singleline(&mut c.name).desired_width(200.0))
                                        .changed()
                                    {
                                        changed = true;
                                    }
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if quiet_danger_button(ui, "Delete control").clicked() {
                                            delete = true;
                                        }
                                    });
                                });
                                ui.horizontal_wrapped(|ui| {
                                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                                    ui.label(RichText::new("Type").size(11.5).color(MUTED));
                                    for (kind, label, color) in [
                                        (KIND_FADER, "Fader", FADER),
                                        (KIND_BUTTON, "Button", BUTTON),
                                        (KIND_INDICATOR, "Indicator", INDICATOR),
                                    ] {
                                        let selected = c.kind == kind;
                                        let fill = if selected { color.gamma_multiply(0.25) } else { SURFACE_2 };
                                        let stroke = if selected {
                                            egui::Stroke::new(1.0, color)
                                        } else {
                                            egui::Stroke::new(1.0, BORDER)
                                        };
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new(label).size(12.5).color(if selected { color } else { TEXT }),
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
                                    ui.label(RichText::new("Cmd").size(11.5).color(MUTED));
                                    let cur_cmd = MidiCommand::from_config_name(c.command_str())
                                        .unwrap_or(MidiCommand::Cc);
                                    egui::ComboBox::from_id_salt(("cmd", &sel_cid))
                                        .width(150.0)
                                        .selected_text(cur_cmd.display_name())
                                        .show_ui(ui, |ui| {
                                            for cmd in MidiCommand::ALL {
                                                if ui
                                                    .selectable_label(
                                                        cmd == cur_cmd,
                                                        format!("{} ({})", cmd.display_name(), cmd.config_name()),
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
                                        ui.label(RichText::new("Ch").size(11.5).color(MUTED));
                                        let mut ch = c.channel.unwrap_or(0) as i32 + 1;
                                        if ui.add(egui::DragValue::new(&mut ch).range(1..=16)).changed() {
                                            c.channel = Some((ch - 1).clamp(0, 15) as u8);
                                            changed = true;
                                        }
                                    }
                                    if cur_cmd.uses_number() {
                                        ui.label(RichText::new("#").size(11.5).color(MUTED));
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
                                            "Listening for MIDI…"
                                        } else {
                                            "Learn control"
                                        };
                                        if ok_button(ui, label).clicked() {
                                            start_learn = Some(LearnTarget::All);
                                        }
                                        if learn_active && ghost_button(ui, "Cancel").clicked() {
                                            cancel_learn = true;
                                        }
                                    }
                                    if learn_active {
                                        muted(ui, "Move the fader / press the button on your MIDI device now.");
                                    }
                                });
                            });

                            if c.is_fader() {
                                ui.add_space(4.0);
                                section_title(ui, "Fader options");
                                let is_delta = c.delta.is_some();
                                if toggle(ui, is_delta, "Infinite rotary (relative encoder)") {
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
                                        ui.label(RichText::new("Up").size(11.5).color(MUTED));
                                        let mut v = d.up.unwrap_or(1) as i32;
                                        if ui.add(egui::DragValue::new(&mut v).range(0..=127)).changed() {
                                            d.up = Some(v.clamp(0, 127) as u16);
                                            changed = true;
                                        }
                                        if muted_link(ui, "Learn up") {
                                            start_learn = Some(LearnTarget::DeltaUp);
                                        }
                                        ui.label(RichText::new("Down").size(11.5).color(MUTED));
                                        let mut v = d.down.unwrap_or(65) as i32;
                                        if ui.add(egui::DragValue::new(&mut v).range(0..=127)).changed() {
                                            d.down = Some(v.clamp(0, 127) as u16);
                                            changed = true;
                                        }
                                        if muted_link(ui, "Learn down") {
                                            start_learn = Some(LearnTarget::DeltaDown);
                                        }
                                        ui.label(RichText::new("Steps").size(11.5).color(MUTED));
                                        let mut v = d.steps.unwrap_or(1) as i32;
                                        if ui.add(egui::DragValue::new(&mut v).range(1..=127)).changed() {
                                            d.steps = Some(v.clamp(1, 127) as u16);
                                            changed = true;
                                        }
                                    });
                                    ui.horizontal_wrapped(|ui| {
                                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                                        let up_inverted = d.up_direction.as_deref() == Some("down");
                                        if ghost_button(ui, if up_inverted { "Up value = down" } else { "Up value = up" }).clicked() {
                                            d.up_direction = if up_inverted { None } else { Some("down".into()) };
                                            changed = true;
                                        }
                                        let down_inverted = d.down_direction.as_deref() == Some("up");
                                        if ghost_button(ui, if down_inverted { "Down value = up" } else { "Down value = down" }).clicked() {
                                            d.down_direction = if down_inverted { None } else { Some("up".into()) };
                                            changed = true;
                                        }
                                    });
                                } else {
                                    muted_wrapped(ui, "Absolute fader: MIDI value 0–127 maps to 0–100% volume, with the logarithmic curve from Settings.");
                                }
                            }
                            if c.is_button() {
                                ui.add_space(4.0);
                                section_title(ui, "Button options");
                                ui.horizontal_wrapped(|ui| {
                                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                                    ui.label(RichText::new("Push value").size(11.5).color(MUTED));
                                    let mut v = c.push_value.unwrap_or(1) as i32;
                                    if ui.add(egui::DragValue::new(&mut v).range(0..=127)).changed() {
                                        c.push_value = Some(v.clamp(0, 127) as u16);
                                        changed = true;
                                    }
                                    let vs = c.velocity_sensitive.unwrap_or(false);
                                    if toggle(ui, vs, "Velocity sensitive") {
                                        c.velocity_sensitive = if !vs { Some(true) } else { None };
                                        changed = true;
                                    }
                                });
                                let auto = c.automatic_indicator.unwrap_or(false);
                                if toggle(ui, auto, "Automatic indicator (button LED usable as an indicator)") {
                                    c.automatic_indicator = if !auto { Some(true) } else { None };
                                    changed = true;
                                }
                                muted_wrapped(ui, "Use this button in a group's Mute / Assign / Run rows in the Groups tab.");
                            }
                            if c.is_indicator() {
                                ui.add_space(4.0);
                                section_title(ui, "Indicator options");
                                ui.horizontal_wrapped(|ui| {
                                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                                    ui.label(RichText::new("Min").size(11.5).color(MUTED));
                                    let mut v = c.min_value.unwrap_or(0) as i32;
                                    if ui.add(egui::DragValue::new(&mut v).range(0..=16383)).changed() {
                                        c.min_value = Some(v.clamp(0, 16383) as u16);
                                        changed = true;
                                    }
                                    ui.label(RichText::new("Max").size(11.5).color(MUTED));
                                    let mut v = c.max_value_or_default() as i32;
                                    if ui.add(egui::DragValue::new(&mut v).range(0..=16383)).changed() {
                                        c.max_value = Some(v.clamp(0, 16383) as u16);
                                        changed = true;
                                    }
                                    ui.label(RichText::new("Test").size(11.5).color(MUTED));
                                    let mut tv = c.max_value_or_default() as i32;
                                    ui.add(egui::DragValue::new(&mut tv).range(0..=16383));
                                    if ghost_button(ui, "Send test value").clicked() {
                                        let _ = eng.tx_cmd.send(EngineCmd::SendTestOutput {
                                            profile_id: profile_id.to_string(),
                                            control: c.clone(),
                                            value: tv.clamp(0, 16383) as u16,
                                        });
                                    }
                                });
                                muted_wrapped(ui, "The indicator receives values from Min to Max, mapped from the group's volume (or mute state).");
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
                                profile_id: profile_id.to_string(),
                                control_id: sel_cid.clone(),
                                target,
                            });
                        }
                        if changed {
                            if let Some(ep) = st.edit_profile.as_ref() {
                                save_profile(eng, profile_id, &ep.profile);
                            }
                        }
                    });
            },
        );
    });
}

/// Minimal text-link style button.
fn muted_link(ui: &mut Ui, text: &str) -> bool {
    let resp = ui.add(
        egui::Button::new(RichText::new(text).size(11.5).color(BUTTON))
            .fill(Color32::TRANSPARENT)
            .stroke(egui::Stroke::new(0.0, Color32::TRANSPARENT)),
    );
    resp.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::SessionInfo;
    use crate::config::ConfigStore;
    use crate::engine::Snapshot;
    use crate::midi::MidiPorts;
    use std::collections::BTreeMap;
    use std::sync::Arc;

    fn test_snapshot(sessions: Vec<SessionInfo>) -> Snapshot {
        let store = ConfigStore::load(Some(std::env::temp_dir().join("mm-rs-ui-test-nonexistent")));
        Snapshot {
            config: Arc::new(store),
            sessions,
            devices: vec![],
            default_render: None,
            default_capture: None,
            midi_ports: MidiPorts::default(),
            active: BTreeMap::new(),
            midi_log: vec![],
            learn: None,
            osd: None,
            audio_error: None,
            config_rev: 0,
        }
    }

    fn session(exe: &str) -> SessionInfo {
        SessionInfo {
            instance_id: format!("{exe}|1"),
            exe: Some(exe.to_string()),
            name: "App".into(),
            ..Default::default()
        }
    }

    #[test]
    fn assignment_rows_merge_duplicate_exe_paths() {
        let snap = test_snapshot(vec![session(r"C:\Users\X\AppData\Local\Discord\phoenix-2.0.102170\Discord.exe")]);
        let assignments = vec![
            GroupAssignment::session(vec![r"C:\Users\X\AppData\Local\Discord\app-1.0.9270\Discord.exe".into()]),
            GroupAssignment::session(vec![r"C:\Users\X\AppData\Local\Discord\app-1.0.9271\Discord.exe".into()]),
            GroupAssignment::session(vec![r"C:\Users\X\AppData\Local\Discord\phoenix-2.0.102170\Discord.exe".into()]),
            GroupAssignment::session(vec![r"C:\Program Files\Aeri\ytm-rs.exe".into()]),
            GroupAssignment::focus(),
        ];
        let rows = build_assignment_rows(&assignments, &snap);
        assert_eq!(rows.len(), 3, "rows: {:?}", rows.iter().map(|r| &r.label).collect::<Vec<_>>());
        let discord = rows.iter().find(|r| r.label == "Discord.exe").unwrap();
        assert_eq!(discord.keys.len(), 3);
        assert!(discord.live);
        let ytm = rows.iter().find(|r| r.label == "ytm-rs.exe").unwrap();
        assert_eq!(ytm.keys.len(), 1);
        assert!(!ytm.live);
        let focus = rows.iter().find(|r| r.label == "Focus").unwrap();
        assert_eq!(focus.detail, "app in foreground");
    }

    #[test]
    fn assignment_rows_merge_devices_by_id() {
        let snap = test_snapshot(vec![]);
        let id = "{0.0.0.00000000}.{19e8e38e-c409-4668-9862-89e6aa5c566a}";
        let assignments = vec![GroupAssignment::device(id), GroupAssignment::device(id)];
        let rows = build_assignment_rows(&assignments, &snap);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].keys.len(), 2);
        assert_eq!(rows[0].detail, "audio device");
    }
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
