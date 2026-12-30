//! Profiles page: profile dropdown, collapsible group assignments and the
//! group → control mapping.

use eframe::egui::{self, RichText, Ui};

use super::theme::*;
use super::{ProfileTab, UiState};
use crate::config::{path_key, GroupAssignment, GroupConfig, Profile};
use crate::engine::{EngineCmd, EngineHandle, Snapshot};
use crate::i18n::{tr, tr_fmt};
use crate::ulid::new_ulid;

/// (config field, English label)
pub(crate) const ROLES: &[(&str, &str)] = &[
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
pub(crate) enum RoleKind {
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

pub(crate) fn role_list<'a>(g: &'a GroupConfig, role: &str) -> &'a Vec<String> {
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
    controls: &std::collections::BTreeMap<String, crate::config::ControlConfig>,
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

pub fn save_profile(eng: &EngineHandle, profile_id: &str, profile: &Profile) {
    let _ = eng.tx_cmd.send(EngineCmd::SaveProfile {
        id: profile_id.to_string(),
        profile: profile.clone(),
    });
}

/// Short controller name derived from a MIDI input port name.
pub fn controller_name(input: &str) -> String {
    crate::config::controller_name(input)
}

/// Profile dropdown used on the Profiles and Control pages.
/// Returns true when the selection changed.
pub fn profile_selector(ui: &mut Ui, st: &mut UiState, snap: &Snapshot, width: f32) -> bool {
    let cur_id = st.selected_profile.clone();
    let cur_label = cur_id
        .as_deref()
        .and_then(|id| snap.config.profile(id))
        .map(|p| {
            let inputs = p.all_inputs();
            if inputs.is_empty() {
                p.name.clone()
            } else {
                format!("{}  ·  {}", p.name, inputs.join(" + "))
            }
        })
        .unwrap_or_else(|| tr("Select a profile…").to_string());
    let mut selected: Option<String> = None;
    egui::ComboBox::from_id_salt("profile-select")
        .width(width)
        .selected_text(RichText::new(cur_label).strong().size(13.5))
        .show_ui(ui, |ui| {
            if snap.config.custom_profiles.is_empty() {
                ui.label(RichText::new(tr("No profiles yet")).color(c_muted()));
            }
            for (id, p) in snap.config.sorted_profiles() {
                let inputs = p.all_inputs();
                let label = if inputs.is_empty() {
                    p.name.clone()
                } else {
                    format!("{}  ·  {}", p.name, inputs.join(" + "))
                };
                if ui
                    .selectable_label(cur_id.as_deref() == Some(id.as_str()), label)
                    .clicked()
                {
                    selected = Some(id);
                }
            }
        });
    if let Some(id) = selected {
        if cur_id.as_deref() != Some(id.as_str()) {
            st.selected_profile = Some(id);
            st.selected_group = None;
            st.selected_control = None;
            st.edit_profile = None;
            st.last_snapshot_profile = None;
            return true;
        }
    }
    false
}

pub fn show(ui: &mut Ui, st: &mut UiState, snap: &Snapshot, eng: &EngineHandle) {
    // ---- top bar: profile dropdown + new profile ----
    ui.horizontal(|ui| {
        ui.label(RichText::new(tr("Profile")).size(11.5).color(c_muted()));
        profile_selector(ui, st, snap, 330.0);
        if ghost_button(ui, tr("+ New profile")).clicked() {
            let _ = eng.tx_cmd.send(EngineCmd::CreateProfile);
        }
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
    ui.add_space(6.0);

    if st.edit_profile.is_none() {
        ui.add_space(50.0);
        ui.vertical_centered(|ui| {
            if snap.config.custom_profiles.is_empty() {
                ui.label(RichText::new(tr("No profiles yet")).size(16.0).strong().color(c_text()));
                muted(ui, tr("Press “+ New profile” to create your first controller preset."));
            } else {
                ui.label(RichText::new(tr("Select a profile")).size(16.0).strong().color(c_text()));
                muted(ui, tr("Pick a profile from the dropdown above, or create a new one."));
            }
        });
        return;
    }

    let profile_id = st.edit_profile.as_ref().unwrap().id.clone();
    let is_active = snap.config.is_active(&profile_id);
    let is_loaded = snap.active.contains_key(&profile_id);
    let mut load_toggle = false;
    let mut duplicate = false;
    let mut delete = false;

    // ---- header panel ----
    panel(ui, |ui| {
        let ep = st.edit_profile.as_mut().unwrap();
        let name_before = ep.profile.name.clone();
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut ep.profile.name)
                    .font(egui::FontId::proportional(19.0))
                    .desired_width(280.0)
                    .frame(egui::Frame::NONE),
            );
            if ep.profile.name != name_before {
                save_profile(eng, &profile_id, &ep.profile);
            }
            if is_loaded {
                status(ui, tr("LOADED"), c_ok());
            } else if is_active {
                status(ui, tr("WAITING FOR MIDI"), c_accent());
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if is_active {
                    if ghost_button(ui, tr("Unload")).clicked() {
                        load_toggle = true;
                    }
                } else {
                    let label = if ep.profile.input.trim().is_empty() {
                        tr("Load (choose input)")
                    } else {
                        tr("Load profile")
                    };
                    if ok_button(ui, label).clicked() {
                        load_toggle = true;
                    }
                }
                if ghost_button(ui, tr("Duplicate")).clicked() {
                    duplicate = true;
                }
                if quiet_danger_button(ui, tr("Delete")).clicked() {
                    delete = true;
                }
            });
        });

        ui.add_space(4.0);
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
            ui.label(RichText::new(tr("Input")).size(11.5).color(c_muted()));
            let cur_in = ep.profile.input.clone();
            egui::ComboBox::from_id_salt(("profile-input", &profile_id))
                .width(195.0)
                .selected_text(if cur_in.is_empty() {
                    tr("None").to_string()
                } else {
                    cur_in.clone()
                })
                .show_ui(ui, |ui| {
                    if ui.selectable_label(cur_in.is_empty(), tr("None")).clicked() {
                        ep.profile.input = String::new();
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
                        ui.label(RichText::new(format!("{cur_in} (not connected)")).color(c_muted()));
                    }
                });
            ui.add_space(4.0);
            ui.label(RichText::new(tr("Output")).size(11.5).color(c_muted()));
            let cur_out = ep.profile.output.clone();
            egui::ComboBox::from_id_salt(("profile-output", &profile_id))
                .width(195.0)
                .selected_text(if cur_out.is_empty() {
                    tr("None").to_string()
                } else {
                    cur_out.clone()
                })
                .show_ui(ui, |ui| {
                    if ui.selectable_label(cur_out.is_empty(), tr("None")).clicked() {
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
                        ui.label(RichText::new(format!("{cur_out} (not connected)")).color(c_muted()));
                    }
                });
            // Extra MIDI inputs (multi-controller support)
            let extras = ep.profile.extra_inputs();
            for ex in &extras {
                if chip(ui, &format!("+ {} ×", ex), c_button()).clicked() {
                    let mut new_extras = extras.clone();
                    new_extras.retain(|x| x != ex);
                    ep.profile.set_extra_inputs(new_extras);
                    changed = true;
                }
            }
            egui::ComboBox::from_id_salt(("profile-extra-input", &profile_id))
                .width(130.0)
                .selected_text(tr("+ Extra input"))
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
                        ui.label(RichText::new(tr("No other MIDI inputs connected")).color(c_muted()));
                    }
                });
        });
        if changed {
            save_profile(eng, &profile_id, &ep.profile);
        }
        if is_active && !is_loaded && !ep.profile.input.is_empty() {
            ui.label(
                RichText::new(tr_fmt(
                    "Waiting for MIDI input “{}” – the profile connects automatically when the device is available.",
                    &[&ep.profile.input],
                ))
                .size(11.5)
                .color(c_accent()),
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
            ui.label(RichText::new(tr("Delete this profile?")).strong().color(c_danger()));
            muted(ui, tr("The profile and its assignments are removed from disk. This cannot be undone."));
            ui.horizontal(|ui| {
                if danger_button(ui, tr("Delete")).clicked() {
                    do_delete = true;
                }
                if ghost_button(ui, tr("Cancel")).clicked() {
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
        if tab(ui, tr("Assignments"), st.profile_tab == ProfileTab::Assignments, c_accent()).clicked() {
            st.profile_tab = ProfileTab::Assignments;
        }
        if tab(ui, tr("Groups"), st.profile_tab == ProfileTab::Groups, c_accent()).clicked() {
            st.profile_tab = ProfileTab::Groups;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let ep = st.edit_profile.as_ref().unwrap();
            muted(
                ui,
                &tr_fmt(
                    "{} groups · {} controls",
                    &[&ep.profile.groups.len().to_string(), &ep.profile.controls.len().to_string()],
                ),
            );
        });
    });
    ui.add_space(2.0);
    match st.profile_tab {
        ProfileTab::Assignments => assignments_tab(ui, st, snap, eng, &profile_id),
        ProfileTab::Groups => groups_tab(ui, st, eng, &profile_id),
    }
}

// ---------------------------------------------------------------------------
// Assignments tab (collapsible groups)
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

fn collapse_arrow(ui: &mut Ui, expanded: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
    let c = rect.center();
    let pts = if expanded {
        vec![
            c + egui::vec2(-4.0, -2.5),
            c + egui::vec2(4.0, -2.5),
            c + egui::vec2(0.0, 3.0),
        ]
    } else {
        vec![
            c + egui::vec2(-2.5, -4.0),
            c + egui::vec2(-2.5, 4.0),
            c + egui::vec2(3.0, 0.0),
        ]
    };
    ui.painter().add(egui::Shape::convex_polygon(pts, c_muted(), egui::Stroke::NONE));
    resp
}

fn assignments_tab(ui: &mut Ui, st: &mut UiState, snap: &Snapshot, eng: &EngineHandle, profile_id: &str) {
    let profile = st.edit_profile.as_ref().unwrap().profile.clone();
    if !snap.config.is_active(profile_id) {
        muted(
            ui,
            tr("This profile is not loaded. Load it to control apps; assignments can still be edited and saved."),
        );
    }
    let device_cfg = snap.config.device_config(profile_id);
    let all_groups: Vec<String> = profile.groups.keys().cloned().collect();
    let all_expanded = !all_groups.is_empty() && all_groups.iter().all(|g| st.expanded_groups.contains(g));

    egui::ScrollArea::vertical()
        .id_salt("assignments-tab")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if profile.groups.is_empty() {
                muted(ui, tr("This profile has no groups yet. Add groups in the Groups tab."));
                return;
            }
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr("Click a group to show or hide its assignments")).size(11.5).color(c_faint()));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let label = if all_expanded { tr("Collapse all") } else { tr("Expand all") };
                    if ghost_button(ui, label).clicked() {
                        if all_expanded {
                            st.expanded_groups.clear();
                        } else {
                            st.expanded_groups = all_groups.iter().cloned().collect();
                        }
                    }
                });
            });
            ui.add_space(2.0);

            for (gid, g) in &profile.groups {
                let live = snap
                    .active
                    .get(profile_id)
                    .and_then(|a| a.groups.iter().find(|x| x.id == *gid));
                let expanded = st.expanded_groups.contains(gid);
                let assignments = device_cfg.groups.get(gid).cloned().unwrap_or_default();
                let rows = build_assignment_rows(&assignments, snap);
                let live_apps = rows.iter().filter(|r| r.live).count();

                let header_resp = ui
                    .horizontal(|ui| {
                        collapse_arrow(ui, expanded);
                        ui.label(RichText::new(&g.name).size(14.0).strong().color(c_text()));
                        if let Some(l) = live {
                            if l.running {
                                status(ui, &pct(l.volume), c_ok());
                            }
                            if l.muted {
                                status(ui, tr("MUTED"), c_danger());
                            }
                            if !l.running && l.assigned {
                                status(ui, tr("NOT RUNNING"), c_muted());
                            }
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let summary = if rows.is_empty() {
                                tr("unassigned").to_string()
                            } else if live_apps > 0 {
                                tr_fmt(
                                    "{} active · {} assigned",
                                    &[&live_apps.to_string(), &rows.len().to_string()],
                                )
                            } else {
                                tr_fmt("{} assigned", &[&rows.len().to_string()])
                            };
                            muted(ui, &summary);
                        });
                    })
                    .response
                    .interact(egui::Sense::click());
                if header_resp.clicked() {
                    if expanded {
                        st.expanded_groups.remove(gid);
                    } else {
                        st.expanded_groups.insert(gid.clone());
                    }
                }
                ui.add(egui::Separator::default().spacing(2.0));

                if !expanded {
                    continue;
                }

                if assignments.is_empty() {
                    muted(ui, tr("No application or device assigned."));
                }
                for row in &rows {
                    ui.horizontal(|ui| {
                        let color = if row.live { c_ok() } else { c_faint() };
                        dot(ui, color);
                        ui.label(RichText::new(&row.label).strong().size(13.0).color(c_text()));
                        let status_text = if row.detail == "audio device" {
                            if row.live { tr("connected") } else { tr("not connected") }
                        } else if row.detail == "app in foreground" {
                            ""
                        } else if row.live {
                            tr("running")
                        } else {
                            tr("not running")
                        };
                        if !status_text.is_empty() {
                            ui.label(RichText::new(status_text).size(11.5).color(color));
                        }
                        if row.paths.len() > 1 {
                            ui.label(
                                RichText::new(tr_fmt("· {} paths", &[&row.paths.len().to_string()]))
                                    .size(11.5)
                                    .color(c_muted()),
                            )
                            .on_hover_text(row.paths.join("\n"));
                        }
                        if !row.sub.is_empty() {
                            ui.add(
                                egui::Label::new(RichText::new(short_path(&row.sub)).size(11.0).color(c_faint()))
                                    .truncate(),
                            )
                            .on_hover_text(row.paths.join("\n"));
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if quiet_danger_button(ui, tr("Remove")).clicked() {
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
                        .selected_text(tr("+ Assign application…"))
                        .show_ui(ui, |ui| {
                            if ui.selectable_label(false, tr("Focus (app in foreground)")).clicked() {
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
                                ui.label(RichText::new(tr("No audio applications found yet")).color(c_muted()));
                            }
                        });
                    egui::ComboBox::from_id_salt(("assign-device", profile_id, gid))
                        .width(240.0)
                        .selected_text(tr("+ Assign audio device…"))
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
                    if !assignments.is_empty() && quiet_danger_button(ui, tr("Clear")).clicked() {
                        let _ = eng.tx_cmd.send(EngineCmd::ClearGroupAssignments {
                            profile_id: profile_id.to_string(),
                            group_id: gid.clone(),
                        });
                    }
                });
                ui.add_space(8.0);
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
            egui::vec2(170.0, ui.available_height()),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                if ghost_button(ui, tr("+ New group")).clicked() {
                    let gid = new_ulid();
                    if let Some(ep) = st.edit_profile.as_mut() {
                        ep.profile.groups.insert(
                            gid.clone(),
                            GroupConfig {
                                name: tr("New group").to_string(),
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
                                ui.label(RichText::new(&g.name).size(13.5).color(c_text()));
                            });
                            let click = ui.interact(
                                resp.response.rect,
                                ui.scope_id().with(("group-item", gid)),
                                egui::Sense::click(),
                            );
                            if click.clicked() {
                                st.selected_group = Some(gid.clone());
                            }
                            ui.add_space(1.0);
                        }
                        if group_ids.is_empty() {
                            muted_wrapped(ui, tr("No groups yet."));
                        }
                    });
            },
        );
        ui.add_space(6.0);
        let Some(sel_gid) = st.selected_group.clone() else {
            muted(ui, tr("Create a group to map controls to it."));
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
                                ui.label(RichText::new(tr("Group name")).size(11.5).color(c_muted()));
                                if ui
                                    .add(egui::TextEdit::singleline(&mut g.name).desired_width(240.0))
                                    .changed()
                                {
                                    changed = true;
                                }
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if quiet_danger_button(ui, tr("Delete group")).clicked() {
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
                                ui.label(RichText::new(tr(label)).size(12.0).color(c_muted()));
                                if selected.is_empty() {
                                    ui.label(RichText::new(tr("None")).size(11.5).color(c_faint()));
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
                                        RoleKind::Fader => c_fader(),
                                        RoleKind::Button => c_button(),
                                        RoleKind::Indicator => c_indicator(),
                                    };
                                    if chip(ui, &format!("{} {} ×", name, suffix), color)
                                        .on_hover_text(tr("Click to remove"))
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
                                        .selected_text(tr("+ Add"))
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
            ..SessionInfo::default()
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
        assert_eq!(discord.paths.len(), 3);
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

    #[test]
    fn controller_name_from_port() {
        assert_eq!(controller_name("MIDIIN2 (SMC-PAD)"), "SMC-PAD");
        assert_eq!(controller_name("SMC-PAD-bt"), "SMC-PAD-bt");
    }
}
