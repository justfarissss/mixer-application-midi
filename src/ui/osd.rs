//! On-screen display overlay (separate transparent, click-through egui
//! viewport) with smooth fade-in / fade-out and a smoothed volume bar.

use std::time::Instant;

use eframe::egui::{self, Color32, CornerRadius};

use super::theme::*;
use crate::engine::{OsdMessage, OSD_DURATION_SECS};
use crate::i18n::tr;
use crate::monitors::{resolve_monitor, MonitorInfo};

pub const OSD_W: f32 = 340.0;
pub const OSD_H: f32 = 84.0;
const MARGIN: i32 = 24;

pub fn viewport_id() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("mam-osd")
}

/// Compute the top-left position for the OSD window.
pub fn osd_position(monitors: &[MonitorInfo], screen: Option<&str>, position: &str) -> [f32; 2] {
    let m = resolve_monitor(monitors, screen);
    let w = OSD_W as i32;
    let h = OSD_H as i32;
    let (x, y) = match position {
        "topRight" => (m.right() - MARGIN - w, m.y + MARGIN),
        "bottomLeft" => (m.x + MARGIN, m.bottom() - MARGIN - h),
        "bottomRight" => (m.right() - MARGIN - w, m.bottom() - MARGIN - h),
        _ => (m.x + MARGIN, m.y + MARGIN),
    };
    [x as f32, y as f32]
}

/// Show the OSD viewport. Call every frame while the OSD should be visible.
pub fn show(
    ctx: &egui::Context,
    osd: &OsdMessage,
    monitors: &[MonitorInfo],
    screen: Option<&str>,
    position: &str,
) {
    let pos = osd_position(monitors, screen, position);
    let builder = egui::ViewportBuilder::default()
        .with_title("Mixer Application MIDI OSD")
        .with_inner_size([OSD_W, OSD_H])
        .with_position(pos)
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top()
        .with_mouse_passthrough(true)
        .with_resizable(false)
        .with_taskbar(false)
        .with_active(false)
        .with_visible(true);
    ctx.show_viewport_immediate(viewport_id(), builder, |ctx, _class| {
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(Color32::TRANSPARENT).inner_margin(0))
            .show(ctx, |ui| {
                draw(ui, osd);
            });
    });
}

fn with_alpha(c: Color32, alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        c.r(),
        c.g(),
        c.b(),
        ((c.a() as f32) * alpha.clamp(0.0, 1.0)).round() as u8,
    )
}

fn draw(ui: &mut egui::Ui, osd: &OsdMessage) {
    // Fade-in runs once per OSD session (since it first appeared); the fade-out
    // countdown starts when the last volume/mute change happened.
    let since_appear = osd.appeared_at.elapsed().as_secs_f32();
    let since_last_event = osd.last_event_at.elapsed().as_secs_f32();
    let fade_in = (since_appear / 0.10).clamp(0.0, 1.0);
    let fade_out = ((OSD_DURATION_SECS - since_last_event) / 0.35).clamp(0.0, 1.0);
    let alpha = fade_in.min(fade_out);
    // Smooth ease-out for the slide-in.
    let eased = 1.0 - (1.0 - fade_in) * (1.0 - fade_in);
    let slide = (1.0 - eased) * 6.0;

    let base_rect = ui.max_rect();
    let rect = base_rect.translate(egui::vec2(0.0, slide));

    // Target bar fraction: volume^(1/curve) so the bar follows the fader position.
    let target_fraction = if osd.curve > 0.0 {
        osd.volume.clamp(0.0, 1.0).powf(1.0 / osd.curve)
    } else {
        osd.volume.clamp(0.0, 1.0)
    };
    // Smooth the bar with a time-based low-pass filter (stored in egui temp data).
    let bar_id = egui::Id::unique("mam-osd-bar");
    let now = Instant::now();
    let smoothed: f32 = ui.ctx().data_mut(|d| {
        let state: &mut (u64, f32, Instant) =
            d.get_temp_mut_or_insert_with(bar_id, || (osd.seq, target_fraction, now));
        if state.0 != osd.seq {
            // New event: keep the current visual level as the starting point for the
            // lerp, but do NOT reset the clock (the bar must keep moving while
            // events arrive rapidly, e.g. while turning a knob).
            state.0 = osd.seq;
        }
        let dt = now.saturating_duration_since(state.2).as_secs_f32().clamp(0.0, 0.1);
        state.2 = now;
        let k = 1.0 - (-dt / 0.055).exp();
        state.1 += (target_fraction - state.1) * k;
        if (target_fraction - state.1).abs() < 0.001 {
            state.1 = target_fraction;
        }
        state.1
    });

    let painter = ui.painter();
    let light = is_light();
    let pal = pal();
    let bg_color = if light {
        Color32::from_rgb(255, 255, 255)
    } else {
        Color32::from_rgb(22, 18, 34)
    };
    let bg = with_alpha(bg_color, if light { 0.96 } else { 0.94 } * alpha);
    painter.rect_filled(rect, CornerRadius::same(12), bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(12),
        egui::Stroke::new(1.0, with_alpha(pal.border_light, alpha)),
        egui::StrokeKind::Inside,
    );

    let inner = rect.shrink2(egui::vec2(16.0, 12.0));
    let title_color = with_alpha(if light { pal.text } else { Color32::from_rgb(236, 232, 245) }, alpha);
    painter.text(
        inner.left_top() + egui::vec2(0.0, 10.0),
        egui::Align2::LEFT_CENTER,
        &osd.title,
        egui::FontId::proportional(17.0),
        title_color,
    );

    let pct_text = if osd.mute {
        tr("MUTED").to_string()
    } else {
        format!("{}%", (osd.volume.clamp(0.0, 1.0) * 100.0).round() as i32)
    };
    painter.text(
        inner.right_top() + egui::vec2(0.0, 10.0),
        egui::Align2::RIGHT_CENTER,
        pct_text,
        egui::FontId::proportional(14.0),
        if osd.mute {
            with_alpha(Color32::from_rgb(248, 113, 113), alpha)
        } else {
            title_color
        },
    );

    // Bar
    let bar_h = 8.0;
    let bar_rect = egui::Rect::from_min_size(
        egui::pos2(inner.left(), inner.bottom() - bar_h - 7.0),
        egui::vec2(inner.width(), bar_h),
    );
    let track = with_alpha(pal.surface_3, alpha);
    painter.rect_filled(bar_rect, CornerRadius::same(4), track);
    let fill_w = bar_rect.width() * smoothed.clamp(0.0, 1.0);
    if fill_w > 0.5 {
        let fill_rect = egui::Rect::from_min_size(bar_rect.min, egui::vec2(fill_w, bar_h));
        let col = if osd.mute { pal.muted } else { pal.accent };
        painter.rect_filled(fill_rect, CornerRadius::same(4), with_alpha(col, alpha));
    }
    // Knob
    let knob = egui::pos2(bar_rect.left() + fill_w, bar_rect.center().y);
    painter.circle_filled(
        knob,
        7.0,
        if osd.mute {
            with_alpha(Color32::from_gray(150), alpha)
        } else {
            with_alpha(Color32::WHITE, alpha)
        },
    );
    painter.circle_stroke(
        knob,
        7.0,
        egui::Stroke::new(
            2.0,
            with_alpha(if osd.mute { pal.danger } else { pal.accent }, alpha),
        ),
    );
}
