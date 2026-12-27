//! Shared Onboarding UI components: shimmer title, hover-sweep primary pill, and window bar.

use std::sync::Arc;

use egui::{
    Align, Color32, CornerRadius, Galley, Id, Layout, Painter, Pos2, Rect, Sense, Stroke,
    StrokeKind, Ui, UiBuilder, Vec2, pos2, vec2,
};
use egui_twoui::feedback::{interaction_factors, paint_pill_press_ripple, recoil_rect};
use egui_twoui::prelude::*;
use egui_twoui::tokens::dimens;

const SWEEP_DURATION_S: f64 = 0.65;

#[derive(Clone, Copy, Default)]
struct HoverSweepMem {
    prev_hovered: bool,
    started_at: Option<f64>,
}

/// Paints `"Asgard"` with a soft sliding gradient shimmer that returns cleanly to `base_col`.
pub fn paint_shimmer_title(
    ui: &Ui,
    pos: Pos2,
    galley: &Arc<Galley>,
    shimmer_t: f32,
    dark: bool,
    base_col: Color32,
) {
    if shimmer_t <= 0.001 || shimmer_t >= 0.999 {
        let mut shape = egui::epaint::TextShape::new(pos, Arc::clone(galley), base_col);
        shape.override_text_color = Some(base_col);
        ui.painter().add(shape);
        return;
    }

    let c1 = if dark {
        Color32::from_rgb(0x3E, 0x91, 0xFF)
    } else {
        Color32::from_rgb(0x00, 0x72, 0xDE)
    };
    let c2 = Color32::from_rgb(0x83, 0x59, 0xFF);
    let c3 = Color32::from_rgb(0xB3, 0x2B, 0xED);
    let center = -0.35 + shimmer_t * 1.70;
    let stop =
        |offset: f32, color: Color32| GradientStop::new((center + offset).clamp(0.0, 1.0), color);
    let stops = vec![
        GradientStop::new(0.0, base_col),
        stop(-0.30, base_col),
        stop(-0.14, c1),
        stop(0.0, c2),
        stop(0.14, c3),
        stop(0.30, base_col),
        GradientStop::new(1.0, base_col),
    ];
    let grad = TextGradient::from_stops(18.0, stops);
    paint_gradient_galley(ui.painter(), pos, galley, &grad, None);
}

fn poll_hover_sweep(ui: &Ui, id_salt: &str, hovered: bool) -> Option<f32> {
    let now = ui.input(|i| i.time);
    let sweep_id = Id::unique((id_salt, "hover_sweep"));
    let sweep_t = ui.ctx().data_mut(|d| {
        let mem = d.get_temp_mut_or_insert_with(sweep_id, HoverSweepMem::default);
        if hovered && !mem.prev_hovered {
            mem.started_at = Some(now);
        }
        mem.prev_hovered = hovered;
        let start = mem.started_at?;
        let raw = ((now - start) / SWEEP_DURATION_S).clamp(0.0, 1.0) as f32;
        if raw >= 1.0 {
            mem.started_at = None;
            None
        } else {
            Some(raw)
        }
    });
    if sweep_t.is_some() {
        ui.ctx().request_repaint();
    }
    sweep_t
}

fn paint_button_sweep_orbs(ui: &Ui, vis_rect: Rect, rounding: CornerRadius, raw_t: f32) {
    let ease_t = ease_sine_in_out_80(raw_t);
    let env = (std::f32::consts::PI * raw_t).sin().clamp(0.0, 1.0);
    let x_a = -0.25 + ease_t * 1.50;
    let orbs = vec![
        AmbientOrb::new(
            pos2(x_a, 0.50),
            0.56,
            Color32::from_rgb(0x83, 0x59, 0xFF),
            0.95 * env,
        ),
        AmbientOrb::new(
            pos2(x_a + 0.16, 0.45),
            0.46,
            Color32::from_rgb(0xB3, 0x2B, 0xED),
            0.85 * env,
        ),
    ];
    AmbientBackdrop::from_orbs(orbs).paint_background(ui, vis_rect, rounding);
}

fn paint_button_label(
    ui: &Ui,
    text_pos: Pos2,
    galley: Arc<Galley>,
    fg: Color32,
    sweep_t: Option<f32>,
    dark: bool,
) {
    if let Some(raw_t) = sweep_t {
        let ease_t = ease_sine_in_out_80(raw_t);
        let tint = if dark {
            Color32::from_rgb(0xE8, 0xD8, 0xFF)
        } else {
            Color32::from_rgb(0xD8, 0xEC, 0xFF)
        };
        let c = -0.25 + ease_t * 1.50;
        let grad = TextGradient::from_stops(
            12.0,
            vec![
                GradientStop::new(0.0, fg),
                GradientStop::new((c - 0.25).clamp(0.0, 1.0), fg),
                GradientStop::new(c.clamp(0.0, 1.0), tint),
                GradientStop::new((c + 0.25).clamp(0.0, 1.0), fg),
                GradientStop::new(1.0, fg),
            ],
        );
        paint_gradient_galley(ui.painter(), text_pos, &galley, &grad, None);
    } else {
        let mut shape = egui::epaint::TextShape::new(text_pos, galley, fg);
        shape.override_text_color = Some(fg);
        ui.painter().add(shape);
    }
}

/// Primary capsule button that plays a one-shot brand gradient sweep when hovered.
pub fn onboarding_primary_button(
    ui: &mut Ui,
    id_salt: &str,
    label: &str,
    enabled: bool,
    dark: bool,
) -> bool {
    let p = theme_from_ui(ui).palette;
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let galley = ui.painter().layout_no_wrap(
        label.to_owned(),
        font_id(ui, 15.5, TwoUiFontWeight::SemiBold),
        Color32::WHITE,
    );
    let btn_w = (galley.size().x + 56.0).max(148.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(btn_w, 48.0), sense);
    let resp = if enabled {
        apply_interactive_cursor(resp, true)
    } else {
        resp
    };
    let sweep_t = poll_hover_sweep(ui, id_salt, enabled && resp.hovered());

    if ui.is_rect_visible(rect) {
        let (press_t, _) = if enabled {
            interaction_factors(ui, &resp)
        } else {
            (0.0, 0.0)
        };
        let vis_rect = recoil_rect(rect, press_t, 1.0);
        let rounding = CornerRadius::same(dimens::CONTAINED_BUTTON_CORNER_RADIUS);
        let base_fill = if enabled {
            p.primary
        } else {
            p.surface_container
        };
        ui.painter().rect_filled(vis_rect, rounding, base_fill);
        if let Some(raw_t) = sweep_t {
            paint_button_sweep_orbs(ui, vis_rect, rounding, raw_t);
        }
        if enabled && press_t > 0.01 {
            paint_pill_press_ripple(ui, vis_rect, rounding, &p, press_t);
        }
        let fg = if enabled {
            p.on_primary
        } else {
            p.text_disabled
        };
        paint_button_label(
            ui,
            vis_rect.center() - galley.size() * 0.5,
            galley,
            fg,
            sweep_t,
            dark,
        );
    }
    enabled && resp.clicked()
}

/// Minimal transparent window chrome bar with drag area and top-right window controls.
pub fn paint_onboarding_window_bar(ui: &mut Ui) {
    let p = theme_from_ui(ui).palette;
    let bar_rect = Rect::from_min_size(
        ui.ctx().content_rect().min,
        vec2(ui.ctx().content_rect().width(), 48.0),
    );
    let drag_rect =
        Rect::from_min_max(bar_rect.min, pos2(bar_rect.right() - 128.0, bar_rect.bottom()));
    let drag_resp = ui.interact(
        drag_rect,
        Id::unique("asgard_onb_win_drag"),
        Sense::click_and_drag(),
    );
    if drag_resp.drag_started() {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    if drag_resp.double_clicked() {
        let is_max = ui
            .ctx()
            .input(|i| i.viewport().maximized.unwrap_or(false));
        ui.ctx()
            .send_viewport_cmd(egui::ViewportCommand::Maximized(!is_max));
    }

    let ctrl_rect = Rect::from_min_max(
        pos2(bar_rect.right() - 124.0, bar_rect.top() + 6.0),
        pos2(bar_rect.right() - 10.0, bar_rect.top() + 42.0),
    );
    let mut ctrl_ui = ui.new_child(
        UiBuilder::new()
            .max_rect(ctrl_rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    ctrl_ui.spacing_mut().item_spacing.x = 2.0;
    paint_win_btn(&mut ctrl_ui, false, &p, |pt, c, fg| {
        pt.line_segment(
            [pos2(c.x - 4.5, c.y + 0.5), pos2(c.x + 4.5, c.y + 0.5)],
            Stroke::new(1.5, fg),
        );
    })
    .then(|| {
        ui.ctx()
            .send_viewport_cmd(egui::ViewportCommand::Minimized(true));
    });
    let is_max = ui
        .ctx()
        .input(|i| i.viewport().maximized.unwrap_or(false));
    paint_win_btn(&mut ctrl_ui, false, &p, |pt, c, fg| {
        let s = Stroke::new(1.35, fg);
        if is_max {
            let back = Rect::from_center_size(c + vec2(1.5, -1.5), Vec2::splat(6.5));
            let front = Rect::from_center_size(c + vec2(-1.5, 1.5), Vec2::splat(6.5));
            pt.rect_stroke(back, CornerRadius::same(1), s, StrokeKind::Inside);
            pt.rect_filled(front, CornerRadius::same(1), p.round_and_bg);
            pt.rect_stroke(front, CornerRadius::same(1), s, StrokeKind::Inside);
        } else {
            pt.rect_stroke(
                Rect::from_center_size(c, Vec2::splat(8.0)),
                CornerRadius::same(1),
                s,
                StrokeKind::Inside,
            );
        }
    })
    .then(|| {
        ui.ctx()
            .send_viewport_cmd(egui::ViewportCommand::Maximized(!is_max));
    });
    paint_win_btn(&mut ctrl_ui, true, &p, |pt, c, fg| {
        let d = 4.0;
        let s = Stroke::new(1.5, fg);
        pt.line_segment([pos2(c.x - d, c.y - d), pos2(c.x + d, c.y + d)], s);
        pt.line_segment([pos2(c.x + d, c.y - d), pos2(c.x - d, c.y + d)], s);
    })
    .then(|| {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
    });
}

fn paint_win_btn(
    ui: &mut Ui,
    is_close: bool,
    p: &TwoUiPalette,
    glyph: impl FnOnce(&Painter, Pos2, Color32),
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let (pt, ht) = interaction_factors(ui, &resp);
        let r = CornerRadius::same(dimens::CAPSULE_CORNER_RADIUS);
        if is_close && (ht > 0.01 || pt > 0.01) {
            ui.painter().rect_filled(
                rect,
                r,
                p.functional_red
                    .gamma_multiply((ht * 0.85 + pt * 0.15).clamp(0.0, 1.0)),
            );
        } else if ht > 0.01 {
            ui.painter()
                .rect_filled(rect, r, p.hover_overlay.gamma_multiply(ht));
        }
        let fg = if is_close && ht > 0.3 {
            Color32::WHITE
        } else {
            p.text_primary
        };
        glyph(ui.painter(), recoil_rect(rect, pt, 0.7).center(), fg);
    }
    resp.clicked()
}
