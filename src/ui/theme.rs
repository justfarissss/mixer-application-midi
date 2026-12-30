//! Design tokens and reusable widgets for MIDI Mixer RS.
//!
//! The palette follows the original MIDI Mixer identity – deep "martinique"
//! purple surfaces with the "bright sun" yellow accent – but with restraint:
//! one accent, one selection colour, semantic colours only for real states.
//! Radii, borders and spacing are kept small and consistent instead of wrapping
//! every element in its own pill-shaped card.

use eframe::egui::{
    self, Color32, CornerRadius, FontFamily, FontId, Margin, RichText, Stroke, TextStyle, Ui,
};

// Surfaces
pub const BG: Color32 = Color32::from_rgb(18, 16, 26);
pub const SIDEBAR: Color32 = Color32::from_rgb(25, 21, 36);
pub const SURFACE: Color32 = Color32::from_rgb(29, 24, 41);
pub const SURFACE_2: Color32 = Color32::from_rgb(38, 32, 53);
pub const SURFACE_3: Color32 = Color32::from_rgb(50, 43, 68);
pub const BORDER: Color32 = Color32::from_rgb(48, 42, 66);
pub const BORDER_LIGHT: Color32 = Color32::from_rgb(66, 58, 90);

// Text
pub const TEXT: Color32 = Color32::from_rgb(236, 232, 245);
pub const MUTED: Color32 = Color32::from_rgb(143, 135, 166);
pub const FAINT: Color32 = Color32::from_rgb(104, 97, 126);

// Accent / semantic colours
pub const ACCENT: Color32 = Color32::from_rgb(251, 191, 36); // MIDI Mixer "bright sun" yellow
pub const PURPLE: Color32 = Color32::from_rgb(139, 111, 232);
pub const OK: Color32 = Color32::from_rgb(74, 222, 128);
pub const FADER: Color32 = Color32::from_rgb(52, 211, 153);
pub const BUTTON: Color32 = Color32::from_rgb(96, 165, 250);
pub const INDICATOR: Color32 = Color32::from_rgb(251, 191, 36);
pub const DANGER: Color32 = Color32::from_rgb(248, 113, 113);
pub const INFO: Color32 = Color32::from_rgb(96, 165, 250);

pub fn apply_style(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = BG;
    visuals.window_fill = SURFACE;
    visuals.extreme_bg_color = Color32::from_rgb(14, 12, 20);
    visuals.faint_bg_color = SURFACE;
    visuals.override_text_color = Some(TEXT);
    visuals.hyperlink_color = INFO;
    visuals.selection.bg_fill = PURPLE;
    visuals.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.window_corner_radius = CornerRadius::same(8);
    visuals.menu_corner_radius = CornerRadius::same(6);
    visuals.window_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.noninteractive.bg_fill = SURFACE;
    visuals.widgets.noninteractive.weak_bg_fill = SURFACE;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(6);
    visuals.widgets.inactive.bg_fill = SURFACE_2;
    visuals.widgets.inactive.weak_bg_fill = SURFACE_2;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(6);
    visuals.widgets.hovered.bg_fill = SURFACE_3;
    visuals.widgets.hovered.weak_bg_fill = SURFACE_3;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, BORDER_LIGHT);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(6);
    visuals.widgets.active.bg_fill = ACCENT;
    visuals.widgets.active.weak_bg_fill = ACCENT;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, Color32::from_rgb(20, 16, 8));
    visuals.widgets.active.corner_radius = CornerRadius::same(6);
    visuals.widgets.open.bg_fill = SURFACE_3;
    visuals.widgets.open.weak_bg_fill = SURFACE_3;
    visuals.widgets.open.corner_radius = CornerRadius::same(6);
    ctx.set_visuals(visuals);

    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = egui::vec2(6.0, 5.0);
        s.spacing.button_padding = egui::vec2(9.0, 4.0);
        s.spacing.interact_size.y = 24.0;
        s.spacing.window_margin = Margin::same(8);
        s.spacing.slider_width = 180.0;
        s.spacing.menu_margin = Margin::same(6);
        s.wrap_mode = Some(egui::TextWrapMode::Wrap);
        s.text_styles.insert(TextStyle::Body, FontId::new(13.5, FontFamily::Proportional));
        s.text_styles.insert(TextStyle::Button, FontId::new(13.0, FontFamily::Proportional));
        s.text_styles.insert(TextStyle::Small, FontId::new(11.5, FontFamily::Proportional));
        s.text_styles.insert(TextStyle::Heading, FontId::new(20.0, FontFamily::Proportional));
        s.text_styles.insert(TextStyle::Monospace, FontId::new(12.0, FontFamily::Monospace));
    });
}

pub fn section_title(ui: &mut Ui, title: &str) {
    ui.label(RichText::new(title).size(14.0).strong().color(TEXT));
}

/// A flat panel: one light surface with a thin border (no nested cards).
pub fn panel<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let w = ui.available_width();
    egui::Frame::new()
        .fill(SURFACE)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(12))
        .stroke(Stroke::new(1.0, BORDER))
        .show(ui, |ui| {
            ui.set_width((w - 24.0).max(0.0));
            add(ui)
        })
        .inner
}

pub fn muted(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(11.5).color(MUTED));
}

pub fn muted_wrapped(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).size(11.5).color(MUTED)).wrap());
}

/// Small coloured status text (replaces decorative pills).
pub fn status(ui: &mut Ui, text: &str, color: Color32) {
    ui.label(RichText::new(text).size(11.5).strong().color(color));
}

/// A small painted status dot (only for real states).
pub fn dot(ui: &mut Ui, color: Color32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(9.0, 9.0), egui::Sense::hover());
    ui.painter().circle_filled(rect.center(), 4.0, color);
    resp
}

pub fn ok_button(ui: &mut Ui, text: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(text).color(Color32::from_rgb(8, 24, 16)).strong())
            .fill(FADER)
            .corner_radius(CornerRadius::same(6)),
    )
}

pub fn ghost_button(ui: &mut Ui, text: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(text).color(TEXT))
            .fill(SURFACE_2)
            .stroke(Stroke::new(1.0, BORDER))
            .corner_radius(CornerRadius::same(6)),
    )
}

pub fn danger_button(ui: &mut Ui, text: &str) -> egui::Response {
    let btn = egui::Button::new(RichText::new(text).color(DANGER))
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::new(1.0, DANGER.gamma_multiply(0.55)))
        .corner_radius(CornerRadius::same(6));
    ui.add(btn)
}

/// Quiet text-only button that turns red when hovered (for destructive actions).
pub fn quiet_danger_button(ui: &mut Ui, text: &str) -> egui::Response {
    let btn = egui::Button::new(RichText::new(text).color(MUTED))
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::new(0.0, Color32::TRANSPARENT));
    let resp = ui.add(btn);
    if resp.hovered() {
        ui.painter().text(
            resp.rect.center(),
            egui::Align2::CENTER_CENTER,
            text,
            FontId::proportional(13.0),
            DANGER,
        );
    }
    resp
}

/// Pill switch. Returns true when clicked.
pub fn toggle(ui: &mut Ui, value: bool, label: &str) -> bool {
    let mut clicked = false;
    ui.horizontal(|ui| {
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(36.0, 20.0), egui::Sense::click());
        let painter = ui.painter();
        let bg = if value { ACCENT } else { SURFACE_3 };
        painter.rect_filled(rect, CornerRadius::same(10), bg);
        let knob_x = if value { rect.right() - 10.0 } else { rect.left() + 10.0 };
        painter.circle_filled(egui::pos2(knob_x, rect.center().y), 7.0, Color32::WHITE);
        ui.add_space(3.0);
        let text = ui.add(
            egui::Label::new(RichText::new(label).size(13.0).color(TEXT)).sense(egui::Sense::click()),
        );
        clicked = resp.clicked() || text.clicked();
    });
    clicked
}

/// Text tab with an underline for the selected one.
pub fn tab(ui: &mut Ui, text: &str, selected: bool, color: Color32) -> egui::Response {
    let resp = ui.add(
        egui::Button::new(
            RichText::new(text)
                .size(13.5)
                .color(if selected { color } else { MUTED })
                .strong(),
        )
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::new(0.0, Color32::TRANSPARENT))
        .corner_radius(CornerRadius::same(4)),
    );
    if selected {
        let r = resp.rect;
        ui.painter().rect_filled(
            egui::Rect::from_min_size(egui::pos2(r.left() + 2.0, r.bottom() - 1.0), egui::vec2(r.width() - 4.0, 2.0)),
            CornerRadius::same(1),
            color,
        );
    }
    resp
}

/// Small removable chip (used for controls assigned to a group role).
pub fn chip(ui: &mut Ui, text: &str, color: Color32) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(text).size(12.0).color(TEXT))
            .fill(color.gamma_multiply(0.18))
            .stroke(Stroke::new(1.0, color.gamma_multiply(0.6)))
            .corner_radius(CornerRadius::same(5)),
    )
}

/// Compact flat list row background used for list items. The returned
/// response covers the whole row (use `.response.rect` for click handling).
pub fn list_row<R>(ui: &mut Ui, selected: bool, add: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<R> {
    let fill = if selected { SURFACE_2 } else { Color32::TRANSPARENT };
    let w = ui.available_width();
    egui::Frame::new()
        .fill(fill)
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.set_width((w - 16.0).max(0.0));
            add(ui)
        })
}

pub fn meter_bar(ui: &mut Ui, width: f32, fraction: f32, color: Color32, height: f32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same((height / 2.0) as u8), SURFACE_3);
    let w = width * fraction.clamp(0.0, 1.0);
    if w > 0.5 {
        let fill = egui::Rect::from_min_size(rect.min, egui::vec2(w, height));
        painter.rect_filled(fill, CornerRadius::same((height / 2.0) as u8), color);
    }
    resp
}

pub fn pct(v: f32) -> String {
    format!("{}%", (v.clamp(0.0, 1.0) * 100.0).round() as i32)
}

/// Truncate a path for display in the middle, e.g. `C:\...\Discord.exe`.
pub fn short_path(path: &str) -> String {
    if path.chars().count() <= 52 {
        return path.to_string();
    }
    let p = std::path::Path::new(path);
    let file = p
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let parent = p
        .parent()
        .and_then(|pp| pp.file_name())
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    format!("…\\{}\\{}", parent, file)
}

/// Draw the MIDI Mixer RS mark (three faders in a rounded square).
pub fn logo(ui: &mut Ui) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(6), PURPLE);
    let faders = [
        (rect.left() + 7.0, rect.top() + 8.0, ACCENT),
        (rect.left() + 13.0, rect.top() + 15.0, Color32::WHITE),
        (rect.left() + 19.0, rect.top() + 10.0, FADER),
    ];
    for (x, y, c) in faders {
        painter.line_segment(
            [egui::pos2(x, rect.top() + 5.0), egui::pos2(x, rect.bottom() - 5.0)],
            Stroke::new(1.5, Color32::from_rgba_unmultiplied(255, 255, 255, 60)),
        );
        painter.rect_filled(
            egui::Rect::from_center_size(egui::pos2(x, y), egui::vec2(5.0, 3.0)),
            CornerRadius::same(1),
            c,
        );
    }
    resp
}

/// Human readable device label for monitors in dropdowns.
pub fn monitor_label(m: &crate::monitors::MonitorInfo) -> String {
    let mut label = format!("{} ({}×{})", m.display_name(), m.width, m.height);
    if m.primary {
        label.push_str(" · primary");
    }
    label
}


