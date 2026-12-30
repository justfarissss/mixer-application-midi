//! Design tokens and reusable widgets for Mixer Application MIDI (MAM).
//!
//! Two themes are supported:
//! - **Dark** (default): deep purple surfaces with the MIDI Mixer "bright sun" yellow accent.
//! - **Light**: the look of the original MIDI Mixer – dark "martinique" sidebar, near-white
//!   content area, white panels and dark text.
//!
//! The palette is selected at runtime (`set_mode`), all colour accessors below
//! read the current palette.

use std::sync::atomic::{AtomicU8, Ordering};

use eframe::egui::{
    self, Color32, CornerRadius, FontFamily, FontId, Margin, RichText, Stroke, TextStyle, Ui,
};

// ---------------------------------------------------------------------------
// Theme mode & palettes
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
}

impl ThemeMode {
    pub fn code(self) -> &'static str {
        match self {
            ThemeMode::Dark => "dark",
            ThemeMode::Light => "light",
        }
    }
    pub fn from_code(s: &str) -> Option<ThemeMode> {
        match s.trim().to_lowercase().as_str() {
            "dark" => Some(ThemeMode::Dark),
            "light" => Some(ThemeMode::Light),
            _ => None,
        }
    }
}

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Color32,
    pub sidebar: Color32,
    pub sidebar_text: Color32,
    pub sidebar_muted: Color32,
    pub sidebar_active_bg: Color32,
    pub sidebar_hover_bg: Color32,
    pub surface: Color32,
    pub surface_2: Color32,
    pub surface_3: Color32,
    pub border: Color32,
    pub border_light: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub faint: Color32,
    pub accent: Color32,
    pub accent_on: Color32,
    pub purple: Color32,
    pub ok: Color32,
    pub fader: Color32,
    pub button: Color32,
    pub indicator: Color32,
    pub danger: Color32,
    pub info: Color32,
    pub toast_ok_bg: Color32,
    pub toast_err_bg: Color32,
}

pub static DARK: Palette = Palette {
    bg: Color32::from_rgb(18, 16, 26),
    sidebar: Color32::from_rgb(25, 21, 36),
    sidebar_text: Color32::from_rgb(236, 232, 245),
    sidebar_muted: Color32::from_rgb(143, 135, 166),
    sidebar_active_bg: Color32::from_rgb(38, 32, 53),
    sidebar_hover_bg: Color32::from_rgb(31, 26, 44),
    surface: Color32::from_rgb(29, 24, 41),
    surface_2: Color32::from_rgb(38, 32, 53),
    surface_3: Color32::from_rgb(50, 43, 68),
    border: Color32::from_rgb(48, 42, 66),
    border_light: Color32::from_rgb(66, 58, 90),
    text: Color32::from_rgb(236, 232, 245),
    muted: Color32::from_rgb(143, 135, 166),
    faint: Color32::from_rgb(104, 97, 126),
    accent: Color32::from_rgb(251, 191, 36),
    accent_on: Color32::from_rgb(20, 15, 5),
    purple: Color32::from_rgb(139, 111, 232),
    ok: Color32::from_rgb(74, 222, 128),
    fader: Color32::from_rgb(52, 211, 153),
    button: Color32::from_rgb(96, 165, 250),
    indicator: Color32::from_rgb(251, 191, 36),
    danger: Color32::from_rgb(248, 113, 113),
    info: Color32::from_rgb(96, 165, 250),
    toast_ok_bg: Color32::from_rgb(20, 50, 42),
    toast_err_bg: Color32::from_rgb(58, 24, 32),
};

pub static LIGHT: Palette = Palette {
    bg: Color32::from_rgb(244, 242, 248),
    sidebar: Color32::from_rgb(59, 42, 80), // MIDI Mixer "martinique"
    sidebar_text: Color32::from_rgb(243, 238, 251),
    sidebar_muted: Color32::from_rgb(195, 182, 218),
    sidebar_active_bg: Color32::from_rgba_premultiplied(42, 30, 57, 255),
    sidebar_hover_bg: Color32::from_rgb(68, 50, 92),
    surface: Color32::from_rgb(255, 255, 255),
    surface_2: Color32::from_rgb(236, 232, 243),
    surface_3: Color32::from_rgb(223, 217, 234),
    border: Color32::from_rgb(216, 210, 228),
    border_light: Color32::from_rgb(182, 173, 201),
    text: Color32::from_rgb(31, 26, 43),
    muted: Color32::from_rgb(98, 90, 118),
    faint: Color32::from_rgb(145, 138, 164),
    accent: Color32::from_rgb(180, 83, 9),
    accent_on: Color32::from_rgb(255, 255, 255),
    purple: Color32::from_rgb(109, 79, 196),
    ok: Color32::from_rgb(21, 128, 61),
    fader: Color32::from_rgb(22, 163, 74),
    button: Color32::from_rgb(37, 99, 235),
    indicator: Color32::from_rgb(180, 83, 9),
    danger: Color32::from_rgb(220, 38, 38),
    info: Color32::from_rgb(37, 99, 235),
    toast_ok_bg: Color32::from_rgb(220, 252, 231),
    toast_err_bg: Color32::from_rgb(254, 226, 226),
};

static MODE: AtomicU8 = AtomicU8::new(0);

pub fn set_mode(mode: ThemeMode) {
    MODE.store(
        match mode {
            ThemeMode::Dark => 0,
            ThemeMode::Light => 1,
        },
        Ordering::SeqCst,
    );
}

pub fn mode() -> ThemeMode {
    match MODE.load(Ordering::SeqCst) {
        1 => ThemeMode::Light,
        _ => ThemeMode::Dark,
    }
}

pub fn is_light() -> bool {
    mode() == ThemeMode::Light
}

pub fn pal() -> &'static Palette {
    match mode() {
        ThemeMode::Dark => &DARK,
        ThemeMode::Light => &LIGHT,
    }
}

// Colour accessors (current palette)
pub fn c_bg() -> Color32 { pal().bg }
pub fn c_sidebar() -> Color32 { pal().sidebar }
pub fn c_sidebar_text() -> Color32 { pal().sidebar_text }
pub fn c_sidebar_muted() -> Color32 { pal().sidebar_muted }
pub fn c_sidebar_active() -> Color32 { pal().sidebar_active_bg }
pub fn c_sidebar_hover() -> Color32 { pal().sidebar_hover_bg }
pub fn c_surface() -> Color32 { pal().surface }
pub fn c_surface2() -> Color32 { pal().surface_2 }
pub fn c_surface3() -> Color32 { pal().surface_3 }
pub fn c_border() -> Color32 { pal().border }
pub fn c_text() -> Color32 { pal().text }
pub fn c_muted() -> Color32 { pal().muted }
pub fn c_faint() -> Color32 { pal().faint }
pub fn c_accent() -> Color32 { pal().accent }
pub fn c_purple() -> Color32 { pal().purple }
pub fn c_ok() -> Color32 { pal().ok }
pub fn c_fader() -> Color32 { pal().fader }
pub fn c_button() -> Color32 { pal().button }
pub fn c_indicator() -> Color32 { pal().indicator }
pub fn c_danger() -> Color32 { pal().danger }
pub fn c_info() -> Color32 { pal().info }

pub fn apply_style(ctx: &egui::Context) {
    let p = pal();
    let mut visuals = if is_light() {
        egui::Visuals::light()
    } else {
        egui::Visuals::dark()
    };
    visuals.panel_fill = p.bg;
    visuals.window_fill = p.surface;
    visuals.extreme_bg_color = if is_light() {
        Color32::from_rgb(255, 255, 255)
    } else {
        Color32::from_rgb(14, 12, 20)
    };
    visuals.faint_bg_color = p.surface;
    visuals.override_text_color = Some(p.text);
    visuals.hyperlink_color = p.info;
    visuals.selection.bg_fill = p.purple;
    visuals.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.window_corner_radius = CornerRadius::same(8);
    visuals.menu_corner_radius = CornerRadius::same(6);
    visuals.window_stroke = Stroke::new(1.0, p.border);
    visuals.widgets.noninteractive.bg_fill = p.surface;
    visuals.widgets.noninteractive.weak_bg_fill = p.surface;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(6);
    visuals.widgets.inactive.bg_fill = p.surface_2;
    visuals.widgets.inactive.weak_bg_fill = p.surface_2;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, p.border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, p.text);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(6);
    visuals.widgets.hovered.bg_fill = p.surface_3;
    visuals.widgets.hovered.weak_bg_fill = p.surface_3;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, p.border_light);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, if is_light() { Color32::BLACK } else { Color32::WHITE });
    visuals.widgets.hovered.corner_radius = CornerRadius::same(6);
    visuals.widgets.active.bg_fill = p.accent;
    visuals.widgets.active.weak_bg_fill = p.accent;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, p.accent);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, p.accent_on);
    visuals.widgets.active.corner_radius = CornerRadius::same(6);
    visuals.widgets.open.bg_fill = p.surface_3;
    visuals.widgets.open.weak_bg_fill = p.surface_3;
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

// ---------------------------------------------------------------------------
// Reusable widgets
// ---------------------------------------------------------------------------

pub fn section_title(ui: &mut Ui, title: &str) {
    ui.label(RichText::new(title).size(14.0).strong().color(c_text()));
}

/// Two equal-width columns with a normal (non-justified) vertical layout.
/// (`Ui::columns` uses `Layout::top_down_justified`, which stretches wrapped
/// text; this helper keeps text left-aligned.)
pub fn two_columns(ui: &mut Ui, add: impl FnOnce(&mut Ui, &mut Ui)) {
    let spacing = ui.spacing().item_spacing.x.max(8.0);
    let w = ((ui.available_width() - spacing) / 2.0).max(120.0);
    let h = ui.available_height();
    let start = ui.cursor().min;
    let left_rect = egui::Rect::from_min_size(start, egui::vec2(w, h));
    let right_rect = egui::Rect::from_min_size(start + egui::vec2(w + spacing, 0.0), egui::vec2(w, h));
    let mut left = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(left_rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    let mut right = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(right_rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    left.set_width(w);
    right.set_width(w);
    add(&mut left, &mut right);
    let used_h = left.min_rect().height().max(right.min_rect().height());
    ui.allocate_rect(
        egui::Rect::from_min_size(start, egui::vec2(w * 2.0 + spacing, used_h)),
        egui::Sense::hover(),
    );
}

/// A flat panel: one light surface with a thin border (no nested cards).
pub fn panel<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let w = ui.available_width();
    egui::Frame::new()
        .fill(c_surface())
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(12))
        .stroke(Stroke::new(1.0, c_border()))
        .show(ui, |ui| {
            ui.set_width((w - 24.0).max(0.0));
            add(ui)
        })
        .inner
}

pub fn muted(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(11.5).color(c_muted()));
}

pub fn muted_wrapped(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).size(11.5).color(c_muted())).wrap());
}

/// Small coloured status text.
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
            .fill(c_fader())
            .corner_radius(CornerRadius::same(6)),
    )
}

pub fn ghost_button(ui: &mut Ui, text: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(text).color(c_text()))
            .fill(c_surface2())
            .stroke(Stroke::new(1.0, c_border()))
            .corner_radius(CornerRadius::same(6)),
    )
}

pub fn danger_button(ui: &mut Ui, text: &str) -> egui::Response {
    let btn = egui::Button::new(RichText::new(text).color(c_danger()))
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::new(1.0, c_danger().gamma_multiply(0.55)))
        .corner_radius(CornerRadius::same(6));
    ui.add(btn)
}

/// Quiet text button that turns red when hovered (for destructive actions).
pub fn quiet_danger_button(ui: &mut Ui, text: &str) -> egui::Response {
    let btn = egui::Button::new(RichText::new(text).color(c_muted()))
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::new(0.0, Color32::TRANSPARENT));
    let resp = ui.add(btn);
    if resp.hovered() {
        ui.painter().text(
            resp.rect.center(),
            egui::Align2::CENTER_CENTER,
            text,
            FontId::proportional(13.0),
            c_danger(),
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
        let bg = if value { c_accent() } else { c_surface3() };
        painter.rect_filled(rect, CornerRadius::same(10), bg);
        let knob_x = if value { rect.right() - 10.0 } else { rect.left() + 10.0 };
        painter.circle_filled(egui::pos2(knob_x, rect.center().y), 7.0, Color32::WHITE);
        ui.add_space(3.0);
        let text = ui.add(
            egui::Label::new(RichText::new(label).size(13.0).color(c_text())).sense(egui::Sense::click()),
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
                .color(if selected { color } else { c_muted() })
                .strong(),
        )
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::new(0.0, Color32::TRANSPARENT))
        .corner_radius(CornerRadius::same(4)),
    );
    if selected {
        let r = resp.rect;
        ui.painter().rect_filled(
            egui::Rect::from_min_size(
                egui::pos2(r.left() + 2.0, r.bottom() - 1.0),
                egui::vec2(r.width() - 4.0, 2.0),
            ),
            CornerRadius::same(1),
            color,
        );
    }
    resp
}

/// Small removable chip (used for controls assigned to a group role).
pub fn chip(ui: &mut Ui, text: &str, color: Color32) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(text).size(12.0).color(c_text()))
            .fill(color.gamma_multiply(0.18))
            .stroke(Stroke::new(1.0, color.gamma_multiply(0.6)))
            .corner_radius(CornerRadius::same(5)),
    )
}

/// Compact flat list row background used for list items.
pub fn list_row<R>(ui: &mut Ui, selected: bool, add: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<R> {
    let fill = if selected { c_surface2() } else { Color32::TRANSPARENT };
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
    painter.rect_filled(rect, CornerRadius::same((height / 2.0) as u8), c_surface3());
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

/// Truncate a path for display in the middle, e.g. `…\Discord\Discord.exe`.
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

/// Show the embedded application icon (assets/icon.png) at `size`×`size`.
pub fn app_icon(ui: &mut Ui, size: f32) -> egui::Response {
    let ctx = ui.ctx().clone();
    let id = egui::Id::unique("mam-app-icon-texture");
    let existing: Option<egui::TextureHandle> = ctx.data(|d| d.get_temp(id));
    let tex = match existing {
        Some(t) => t,
        None => {
            // Load outside of `data_mut` (load_texture locks the context itself).
            let t = ctx.load_texture(
                "mam-icon",
                crate::icon::color_image(64),
                egui::TextureOptions::LINEAR,
            );
            ctx.data_mut(|d| d.insert_temp(id, t.clone()));
            t
        }
    };
    ui.add(egui::Image::new(egui::load::SizedTexture::new(
        tex.id(),
        egui::vec2(size, size),
    )))
}

/// Human readable device label for monitors in dropdowns.
pub fn monitor_label(m: &crate::monitors::MonitorInfo) -> String {
    let mut label = format!("{} ({}×{})", m.display_name(), m.width, m.height);
    if m.primary {
        label.push_str(" · ");
        label.push_str(crate::i18n::tr("primary"));
    }
    label
}
