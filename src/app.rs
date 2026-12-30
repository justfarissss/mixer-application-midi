//! The eframe application: navigation, tray icon, window management, OSD
//! viewport and toasts.

use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, RichText};
use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::config::APP_NAME;
use crate::engine::{EngineCmd, EngineEvent, EngineHandle};
use crate::icon::{icon_rgba, ICON_SIZE};
use crate::logging;
use crate::monitors::{list_monitors, MonitorInfo};
use crate::ui::{self, osd, theme, EditProfile, Page, ProfileTab, UiState};

pub struct MamApp {
    pub engine: EngineHandle,
    pub st: UiState,
    tray: Option<TrayIcon>,
    menu_open: Option<MenuItem>,
    menu_restart: Option<MenuItem>,
    menu_quit: Option<MenuItem>,
    quitting: bool,
    osd_open: bool,
    monitors: Vec<MonitorInfo>,
    last_monitor_refresh: Instant,
    shown_once: bool,
    live_ui_sent: bool,
    /// Hide the root window on the first frame (eframe shows the window after
    /// the first painted frame even when created hidden).
    hide_at_start: bool,
    /// True while the main window is hidden in the tray.
    hidden: bool,
}

impl MamApp {
    pub fn new(cc: &eframe::CreationContext<'_>, engine: EngineHandle, start_minimised: bool) -> Self {
        logging::info(&format!(
            "UI thread started (os thread id {})",
            crate::engine::current_thread_id()
        ));
        theme::apply_style(&cc.egui_ctx);
        let mut st = UiState::default();
        // Optional debug overrides (useful for screenshots / tests).
        if let Ok(page) = std::env::var("MM_RS_DEBUG_PAGE") {
            st.page = match page.to_lowercase().as_str() {
                "control" | "buttons" => Page::Control,
                "live" => Page::Live,
                "settings" => Page::Settings,
                "about" => Page::About,
                _ => Page::Profiles,
            };
        }
        if let Ok(profile) = std::env::var("MM_RS_DEBUG_PROFILE") {
            if !profile.is_empty() {
                st.selected_profile = Some(profile);
            }
        }
        if let Ok(tab) = std::env::var("MM_RS_DEBUG_TAB") {
            st.profile_tab = match tab.to_lowercase().as_str() {
                "groups" => ProfileTab::Groups,
                _ => ProfileTab::Assignments,
            };
        }
        let mut app = Self {
            engine,
            st,
            tray: None,
            menu_open: None,
            menu_restart: None,
            menu_quit: None,
            quitting: false,
            osd_open: false,
            monitors: list_monitors(),
            last_monitor_refresh: Instant::now(),
            shown_once: false,
            live_ui_sent: false,
            hide_at_start: start_minimised,
            hidden: start_minimised,
        };
        app.setup_tray();
        app
    }

    fn setup_tray(&mut self) {
        let menu = Menu::new();
        let open_item = MenuItem::new("Open Mixer Application MIDI", true, None);
        let restart_item = MenuItem::new("Restart", true, None);
        let quit_item = MenuItem::new("Quit", true, None);
        let sep1 = tray_icon::menu::PredefinedMenuItem::separator();
        let _ = menu.append(&open_item);
        let _ = menu.append(&sep1);
        let _ = menu.append(&restart_item);
        let _ = menu.append(&quit_item);
        let icon = tray_icon::Icon::from_rgba(icon_rgba(), ICON_SIZE, ICON_SIZE).ok();
        let mut builder = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip(format!(
                "{} ({}) v{}",
                APP_NAME,
                crate::config::APP_SHORT,
                crate::config::APP_VERSION
            ));
        if let Some(icon) = icon {
            builder = builder.with_icon(icon);
        }
        match builder.build() {
            Ok(tray) => {
                self.tray = Some(tray);
                self.menu_open = Some(open_item);
                self.menu_restart = Some(restart_item);
                self.menu_quit = Some(quit_item);
            }
            Err(e) => {
                logging::error(&format!("Failed to create tray icon: {e}"));
            }
        }
    }

    fn show_window(&mut self, ctx: &egui::Context) {
        self.hidden = false;
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    }

    fn handle_tray(&mut self, ctx: &egui::Context) {
        loop {
            match MenuEvent::receiver().try_recv() {
                Ok(ev) => {
                    if let Some(item) = &self.menu_open {
                        if ev.id == *item.id() {
                            self.show_window(ctx);
                        }
                    }
                    if let Some(item) = &self.menu_restart {
                        if ev.id == *item.id() {
                            // Release the single-instance mutex first so the new
                            // process can start as the primary instance immediately.
                            crate::release_single_instance();
                            if let Ok(exe) = std::env::current_exe() {
                                if let Err(e) = std::process::Command::new(exe).spawn() {
                                    logging::error(&format!("Failed to restart: {e}"));
                                }
                            }
                            self.quitting = true;
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    }
                    if let Some(item) = &self.menu_quit {
                        if ev.id == *item.id() {
                            self.quitting = true;
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    }
                }
                Err(_) => break,
            }
        }
        loop {
            match TrayIconEvent::receiver().try_recv() {
                Ok(TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                })
                | Ok(TrayIconEvent::DoubleClick {
                    button: MouseButton::Left,
                    ..
                }) => {
                    self.show_window(ctx);
                }
                Ok(_) => {}
                Err(_) => break,
            }
        }
    }

    fn handle_engine_events(&mut self) {
        loop {
            match self.engine.rx_event.try_recv() {
                Ok(EngineEvent::ProfileCreated(id)) => {
                    self.st.page = Page::Profiles;
                    self.st.selected_profile = Some(id.clone());
                    self.st.edit_profile = None;
                    self.st.last_snapshot_profile = None;
                    self.st.toast(false, "Profile created");
                }
                Ok(EngineEvent::Toast { error, message }) => {
                    self.st.toast(error, message);
                }
                Ok(EngineEvent::QuitRequested) => {}
                Err(_) => break,
            }
        }
    }

    fn sync_edit_profile(&mut self, snap: &crate::engine::Snapshot) {
        let Some(sel) = self.st.selected_profile.clone() else {
            return;
        };
        let Some(p) = snap.config.profile(&sel).cloned() else {
            self.st.edit_profile = None;
            self.st.selected_profile = None;
            self.st.last_snapshot_profile = None;
            return;
        };
        match &mut self.st.edit_profile {
            Some(ep) if ep.id == sel => {
                let last = self.st.last_snapshot_profile.clone();
                let external = match &last {
                    Some((lid, lp)) => lid == &sel && lp != &p,
                    None => true,
                };
                if external {
                    let no_local_edits = last.as_ref().map(|(_, lp)| *lp == ep.profile).unwrap_or(true);
                    if no_local_edits {
                        ep.profile = p.clone();
                    }
                    self.st.last_snapshot_profile = Some((sel, p));
                }
            }
            _ => {
                self.st.edit_profile = Some(EditProfile {
                    id: sel.clone(),
                    profile: p.clone(),
                });
                self.st.last_snapshot_profile = Some((sel, p));
            }
        }
    }

    fn handle_key_capture(&mut self, ctx: &egui::Context) {
        let Some(cid) = self.st.capturing_key.clone() else {
            return;
        };
        let mut captured: Option<(u16, bool, bool, bool)> = None;
        let mut cancel = false;
        ctx.input(|i| {
            for ev in &i.events {
                if let egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } = ev
                {
                    if *key == egui::Key::Escape && !modifiers.ctrl && !modifiers.shift && !modifiers.alt {
                        cancel = true;
                        continue;
                    }
                    if let Some(vk) = crate::keys::egui_key_to_vk(*key) {
                        captured = Some((vk, modifiers.ctrl, modifiers.shift, modifiers.alt));
                    }
                }
            }
        });
        if cancel {
            self.st.capturing_key = None;
            return;
        }
        if let Some((vk, ctrl, shift, alt)) = captured {
            if let Some(pid) = self.st.selected_profile.clone() {
                let btn = crate::config::ButtonConfig {
                    kind: "Send key combination".into(),
                    data: serde_json::json!({
                        "keyCode": vk,
                        "ctrlKey": ctrl,
                        "shiftKey": shift,
                        "altKey": alt
                    }),
                    extra: Default::default(),
                };
                let _ = self.engine.tx_cmd.send(EngineCmd::AssignButton {
                    profile_id: pid,
                    control_id: cid,
                    button: Some(btn),
                });
            }
            self.st.capturing_key = None;
        }
    }

    fn osd_active(&self) -> bool {
        let snap = self.engine.snapshot.read();
        snap.osd.as_ref().map(|o| o.is_active()).unwrap_or(false)
    }

    fn nav_ui(&mut self, ui: &mut egui::Ui, snap: &crate::engine::Snapshot) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            theme::app_icon(ui, 30.0);
            ui.add_space(2.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.label(RichText::new("Mixer Application").size(14.0).strong().color(theme::TEXT));
                ui.label(RichText::new("MIDI · MAM").size(11.0).strong().color(theme::ACCENT));
            });
        });
        ui.label(
            RichText::new(format!("v{} · native Rust build", crate::config::APP_VERSION))
                .size(10.5)
                .color(theme::FAINT),
        );
        ui.add_space(12.0);

        let items = [
            (Page::Profiles, "Profiles"),
            (Page::Control, "Control"),
            (Page::Live, "Live mixer"),
            (Page::Settings, "Settings"),
            (Page::About, "About"),
        ];
        for (page, label) in items {
            let selected = self.st.page == page;
            let (rect, resp) = ui.allocate_exact_size(
                egui::vec2(ui.available_width(), 32.0),
                egui::Sense::click(),
            );
            let hovered = resp.hovered();
            if selected {
                ui.painter().rect_filled(rect, egui::CornerRadius::same(6), theme::SURFACE_2);
                let bar = egui::Rect::from_min_size(rect.min + egui::vec2(0.0, 6.0), egui::vec2(2.5, rect.height() - 12.0));
                ui.painter().rect_filled(bar, egui::CornerRadius::same(1), theme::ACCENT);
            } else if hovered {
                ui.painter().rect_filled(rect, egui::CornerRadius::same(6), theme::SURFACE.gamma_multiply(0.8));
            }
            let text_color = if selected { theme::ACCENT } else { theme::TEXT };
            ui.painter().text(
                rect.left_center() + egui::vec2(14.0, 0.0),
                egui::Align2::LEFT_CENTER,
                label,
                egui::FontId::proportional(14.0),
                text_color,
            );
            if resp.clicked() {
                self.st.page = page;
            }
            ui.add_space(2.0);
        }

        // Footer: active profiles
        let avail = ui.available_height();
        if avail > 130.0 {
            ui.add_space(avail - 130.0);
        }
        ui.add(egui::Separator::default().spacing(4.0));
        ui.label(RichText::new("ACTIVE CONTROLLERS").size(10.0).strong().color(theme::FAINT));
        ui.add_space(2.0);
        if snap.active.is_empty() {
            ui.label(RichText::new("None loaded").size(11.5).color(theme::MUTED));
        }
        for (_id, a) in &snap.active {
            ui.label(RichText::new(&a.name).size(12.5).strong().color(theme::TEXT));
            let inputs = if a.inputs.is_empty() {
                a.input.clone()
            } else {
                a.inputs.join(" + ")
            };
            ui.add(
                egui::Label::new(RichText::new(inputs).size(10.5).color(theme::MUTED)).truncate(),
            );
            if let Some(last) = &a.last_midi {
                ui.label(RichText::new(format!("last: {last}")).size(10.0).color(theme::FAINT));
            }
        }
        // Profiles marked active but waiting for their controller.
        for id in snap.config.active_profile_ids() {
            if !snap.active.contains_key(&id) {
                if let Some(p) = snap.config.profile(&id) {
                    ui.label(RichText::new(format!("{} – waiting for MIDI", p.name)).size(11.0).color(theme::ACCENT));
                }
            }
        }
    }
}

impl eframe::App for MamApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        // Transparent so the OSD viewport can draw a rounded translucent card.
        [0.0, 0.0, 0.0, 0.0]
    }

    /// Called while the main window is hidden (minimised to tray). The app
    /// must keep working – and the OSD must still be shown – so a full UI pass
    /// is requested only while the OSD is visible.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if crate::take_show_request() {
            self.show_window(ctx);
        }
        self.handle_tray(ctx);
        self.handle_engine_events();
        if self.hidden && self.osd_active() {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
            ctx.request_repaint_after(Duration::from_millis(16));
        } else {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }

    fn ui(&mut self, root_ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = root_ui.ctx().clone();
        let ctx = &ctx;
        // Optional frame-rate telemetry for the log (MM_RS_DEBUG_FPS=1).
        if std::env::var_os("MM_RS_DEBUG_FPS").is_some() {
            use std::sync::atomic::{AtomicU32, Ordering};
            static FRAMES: AtomicU32 = AtomicU32::new(0);
            static LAST: std::sync::OnceLock<parking_lot::Mutex<Instant>> = std::sync::OnceLock::new();
            let n = FRAMES.fetch_add(1, Ordering::Relaxed) + 1;
            let m = LAST.get_or_init(|| parking_lot::Mutex::new(Instant::now()));
            let mut last = m.lock();
            if last.elapsed().as_secs_f32() >= 1.0 {
                logging::info(&format!("UI fps: {}", n));
                FRAMES.store(0, Ordering::Relaxed);
                *last = Instant::now();
            }
        }
        if crate::take_show_request() {
            self.show_window(ctx);
        }
        if self.hide_at_start {
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            self.hide_at_start = false;
            logging::info("Started minimized to tray");
        }
        // Intercept window close -> hide to tray.
        if ctx.input(|i| i.viewport().close_requested()) && !self.quitting {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            self.hidden = true;
        }

        if self.last_monitor_refresh.elapsed() > Duration::from_secs(10) {
            self.monitors = list_monitors();
            self.last_monitor_refresh = Instant::now();
        }

        self.handle_tray(ctx);
        self.handle_engine_events();
        self.handle_key_capture(ctx);

        let snap = self.engine.snapshot.read().clone();
        self.sync_edit_profile(&snap);
        self.st.prune_toasts();
        // Debug helper for screenshots: MM_RS_DEBUG_EXPAND=all expands every group.
        if std::env::var("MM_RS_DEBUG_EXPAND").map(|v| v == "all").unwrap_or(false)
            && self.st.expanded_groups.is_empty()
        {
            if let Some(ep) = &self.st.edit_profile {
                for gid in ep.profile.groups.keys() {
                    self.st.expanded_groups.insert(gid.clone());
                }
            }
        }

        // Auto-select the active profile on startup (like the original UI).
        if !self.shown_once && self.st.selected_profile.is_none() {
            if let Some(first) = snap.config.active_profile_ids().first() {
                self.st.selected_profile = Some(first.clone());
            }
        }
        if self.st.selected_profile.is_none() && !self.shown_once {
            if let Some((id, _)) = snap.config.sorted_profiles().into_iter().next() {
                self.st.selected_profile = Some(id);
            }
        }

        if !self.hidden {
            // Sidebar
            egui::Panel::left("nav")
                .exact_size(196.0)
                .resizable(false)
                .show_separator_line(false)
                .frame(
                    egui::Frame::new()
                        .fill(theme::SIDEBAR)
                        .inner_margin(egui::Margin::symmetric(12, 8)),
                )
                .show(root_ui, |ui| {
                    self.nav_ui(ui, &snap);
                });

            // Main content
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::new()
                        .fill(theme::BG)
                        .inner_margin(egui::Margin::same(14)),
                )
                .show(root_ui, |ui| match self.st.page {
                    Page::Profiles => ui::profiles::show(ui, &mut self.st, &snap, &self.engine),
                    Page::Control => ui::control::show(ui, &mut self.st, &snap, &self.engine),
                    Page::Live => ui::live::show(ui, &mut self.st, &snap, &self.engine),
                    Page::Settings => {
                        ui::settings::show(ui, &mut self.st, &snap, &self.engine, &self.monitors)
                    }
                    Page::About => ui::about::show(ui, &mut self.st, &snap, &self.engine),
                });

            // Toasts (bottom right)
            if !self.st.toasts.is_empty() {
                let toast_ctx = root_ui.ctx().clone();
                egui::Area::new(egui::Id::unique("mm-toasts"))
                    .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-14.0, -14.0))
                    .order(egui::Order::Foreground)
                    .show(&toast_ctx, |ui| {
                        for t in self.st.toasts.iter().rev() {
                            let (bg, fg) = if t.error {
                                (Color32::from_rgb(58, 24, 32), theme::DANGER)
                            } else {
                                (Color32::from_rgb(20, 50, 42), theme::OK)
                            };
                            egui::Frame::new()
                                .fill(bg)
                                .stroke(egui::Stroke::new(1.0, fg))
                                .corner_radius(egui::CornerRadius::same(6))
                                .inner_margin(egui::Margin::symmetric(12, 7))
                                .show(ui, |ui| {
                                    ui.set_max_width(420.0);
                                    ui.label(RichText::new(&t.text).color(fg).size(12.5));
                                });
                            ui.add_space(3.0);
                        }
                    });
            }
        }

        // OSD viewport
        let osd_active = snap
            .osd
            .as_ref()
            .map(|o| o.is_active())
            .unwrap_or(false);
        if osd_active {
            if let Some(osd_msg) = &snap.osd {
                let settings = &snap.config.user.settings;
                osd::show(
                    ctx,
                    osd_msg,
                    &self.monitors,
                    settings.osd.screen.as_deref(),
                    &settings.osd.position,
                );
                self.osd_open = true;
            }
        } else if self.osd_open {
            ctx.send_viewport_cmd_to(osd::viewport_id(), egui::ViewportCommand::Close);
            self.osd_open = false;
        }

        // Keep UI live (audio meters, MIDI state, OSD timers).
        let live = !self.hidden && (self.st.page == Page::Live || self.st.page == Page::Profiles);
        if live != self.live_ui_sent {
            self.live_ui_sent = live;
            let _ = self.engine.tx_cmd.send(EngineCmd::SetLiveUi(live));
        }
        if osd_active || (!self.hidden && self.st.page == Page::Live) {
            // 60 fps for the OSD and the live mixer meters (smooth, GPU-friendly).
            ctx.request_repaint_after(Duration::from_millis(16));
        } else if live || (!self.hidden && self.st.page == Page::Control) {
            ctx.request_repaint_after(Duration::from_millis(33));
        } else {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        if !self.shown_once {
            self.shown_once = true;
            logging::info("UI started");
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        let _ = self.engine.tx_cmd.send(EngineCmd::Quit);
        logging::info("UI exited");
    }
}
