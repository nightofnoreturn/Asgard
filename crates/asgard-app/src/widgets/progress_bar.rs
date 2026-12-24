//! Segmented pill progress bar with smooth Catmull-Rom gradient animation.

use asgard_core::SegmentProgress;
use egui::{Color32, CornerRadius, Mesh, Rect, Sense, Shape, Stroke, Ui, pos2, vec2};
use egui_twoui::prelude::TwoUiPalette;

/// Renders segmented download progress inside a pill-clipped bar with optional active shimmer.
pub fn render_segmented_progress_bar(
    ui: &mut Ui,
    segments: &[SegmentProgress],
    total_size: u64,
    is_running: bool,
    p: &TwoUiPalette,
) {
    let w = ui.available_width().max(120.0);
    let bar_h = 10.0;
    let r = bar_h * 0.5;
    let (bar_rect, _) = ui.allocate_exact_size(vec2(w, bar_h), Sense::hover());
    ui.painter().rect_filled(
        bar_rect,
        CornerRadius::same(r.ceil() as u8),
        p.progress_track,
    );

    if segments.is_empty() || total_size == 0 {
        return;
    }

    let phase = if is_running {
        ui.ctx().request_repaint();
        gradient_phase(ui.input(|i| i.time) as f32)
    } else {
        0.0
    };

    let total_f = total_size as f64;
    let total_segs = segments.len();

    for (idx, seg) in segments.iter().enumerate() {
        if seg.end.saturating_sub(seg.start) == 0 || seg.downloaded == 0 {
            continue;
        }
        let x0 = bar_rect.left() + (seg.start as f64 / total_f) as f32 * bar_rect.width();
        let x1 = bar_rect.left() + (seg.end as f64 / total_f) as f32 * bar_rect.width();
        let done = seg.start.saturating_add(seg.downloaded).min(seg.end);
        let x_done = (bar_rect.left() + (done as f64 / total_f) as f32 * bar_rect.width())
            .max((x0 + 2.0).min(x1));

        paint_pill_clipped_slice(ui, bar_rect, r, x0, x_done, |u| {
            if is_running {
                gradient_color_at(u - phase)
            } else {
                p.primary
            }
        });

        if idx + 1 < total_segs && x1 > bar_rect.left() + 1.0 && x1 < bar_rect.right() - 1.0 {
            let dy = pill_half_height(x1, bar_rect, r);
            let cy = bar_rect.center().y;
            ui.painter().line_segment(
                [pos2(x1, cy - dy), pos2(x1, cy + dy)],
                Stroke::new(1.5, p.surface),
            );
        }
    }
}

fn pill_half_height(x: f32, bar: Rect, r: f32) -> f32 {
    let cx_l = bar.left() + r;
    let cx_r = bar.right() - r;
    if x < cx_l {
        let dx = (cx_l - x).min(r);
        (r * r - dx * dx).max(0.0).sqrt()
    } else if x > cx_r {
        let dx = (x - cx_r).min(r);
        (r * r - dx * dx).max(0.0).sqrt()
    } else {
        r
    }
}

fn paint_pill_clipped_slice(
    ui: &Ui,
    bar: Rect,
    r: f32,
    slice_left: f32,
    slice_right: f32,
    color_fn: impl Fn(f32) -> Color32,
) {
    let x_start = slice_left.clamp(bar.left(), bar.right());
    let x_end = slice_right.clamp(bar.left(), bar.right());
    if x_end <= x_start + 0.25 {
        return;
    }

    let xs = sample_slice_xs(x_start, x_end, bar.left() + r, bar.right() - r);
    if xs.len() < 2 {
        return;
    }

    let cy = bar.center().y;
    let w = bar.width().max(1.0);
    let mut mesh = Mesh::default();
    for &x in &xs {
        let col = color_fn(((x - bar.left()) / w).clamp(0.0, 1.0));
        let dy = pill_half_height(x, bar, r);
        let y_in = (dy - 0.35).max(0.0);
        let y_out = dy + 0.45;
        mesh.colored_vertex(pos2(x, cy - y_out), Color32::TRANSPARENT);
        mesh.colored_vertex(pos2(x, cy - y_in), col);
        mesh.colored_vertex(pos2(x, cy + y_in), col);
        mesh.colored_vertex(pos2(x, cy + y_out), Color32::TRANSPARENT);
    }

    for i in 0..(xs.len() - 1) {
        let a = (i * 4) as u32;
        let b = ((i + 1) * 4) as u32;
        mesh.add_triangle(a, a + 1, b);
        mesh.add_triangle(a + 1, b + 1, b);
        mesh.add_triangle(a + 1, a + 2, b + 1);
        mesh.add_triangle(a + 2, b + 2, b + 1);
        mesh.add_triangle(a + 2, a + 3, b + 2);
        mesh.add_triangle(a + 3, b + 3, b + 2);
    }
    ui.painter().add(Shape::mesh(mesh));
}

fn sample_slice_xs(x_start: f32, x_end: f32, cx_l: f32, cx_r: f32) -> Vec<f32> {
    const CAP_STEPS: usize = 10;
    let mut xs: Vec<f32> = Vec::with_capacity(28);
    let mut push_x = |x: f32| {
        if xs.last().is_none_or(|&prev| (x - prev).abs() > 0.02) {
            xs.push(x);
        }
    };

    push_x(x_start);
    if x_start < cx_l {
        let cap_end = x_end.min(cx_l);
        for i in 1..=CAP_STEPS {
            push_x(x_start + (cap_end - x_start) * (i as f32 / CAP_STEPS as f32));
        }
    }
    let body_start = x_start.max(cx_l);
    let body_end = x_end.min(cx_r);
    if body_end > body_start + 0.5 {
        let steps = ((body_end - body_start) / 14.0).ceil().clamp(1.0, 32.0) as usize;
        for i in 1..=steps {
            push_x(body_start + (body_end - body_start) * (i as f32 / steps as f32));
        }
    }
    if x_end > cx_r {
        let cap_start = x_start.max(cx_r);
        for i in 1..=CAP_STEPS {
            push_x(cap_start + (x_end - cap_start) * (i as f32 / CAP_STEPS as f32));
        }
    }
    push_x(x_end);
    xs
}

fn gradient_phase(time: f32) -> f32 {
    let x = ((time % 2.0) / 2.0).clamp(0.0, 1.0);
    let (mut lo, mut hi) = (0.0_f32, 1.0_f32);
    for _ in 0..10 {
        let mid = 0.5 * (lo + hi);
        let u = 1.0 - mid;
        let bx = 3.0 * u * u * mid * 0.3 + 3.0 * u * mid * mid * 0.7 + mid * mid * mid;
        if bx < x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let t = 0.5 * (lo + hi);
    let u = 1.0 - t;
    3.0 * u * u * t * 0.2 + 3.0 * u * t * t * 0.8 + t * t * t
}

fn gradient_color_at(t: f32) -> Color32 {
    const STOPS: [(f32, [u8; 4]); 10] = [
        (0.00, [59, 163, 243, 210]),
        (0.03, [57, 140, 251, 215]),
        (0.07, [56, 122, 255, 220]),
        (0.20, [60, 185, 162, 240]),
        (0.38, [61, 204, 135, 245]),
        (0.58, [56, 122, 255, 245]),
        (0.85, [59, 163, 243, 215]),
        (0.96, [61, 204, 135, 215]),
        (0.98, [60, 180, 165, 215]),
        (1.00, [59, 163, 243, 210]),
    ];

    let t = t.rem_euclid(1.0);
    let mut seg = 0;
    while seg + 1 < STOPS.len() - 1 && t > STOPS[seg + 1].0 {
        seg += 1;
    }
    let (p1, c1) = STOPS[seg];
    let (p2, c2) = STOPS[seg + 1];
    let u = ((t - p1) / (p2 - p1).max(1e-5)).clamp(0.0, 1.0);
    let c0 = STOPS[seg.saturating_sub(1)].1;
    let c3 = STOPS[(seg + 2).min(STOPS.len() - 1)].1;

    let mut out = [0u8; 4];
    for ch in 0..4 {
        let v0 = f32::from(c0[ch]) / 255.0;
        let v1 = f32::from(c1[ch]) / 255.0;
        let v2 = f32::from(c2[ch]) / 255.0;
        let v3 = f32::from(c3[ch]) / 255.0;
        let u2 = u * u;
        let u3 = u2 * u;
        let crm = 0.5
            * ((2.0 * v1)
                + (-v0 + v2) * u
                + (2.0 * v0 - 5.0 * v1 + 4.0 * v2 - v3) * u2
                + (-v0 + 3.0 * v1 - 3.0 * v2 + v3) * u3);
        out[ch] = (crm.clamp(0.0, 1.0) * 255.0).round() as u8;
    }
    Color32::from_rgba_unmultiplied(out[0], out[1], out[2], out[3])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gradient_phase_stays_normalized() {
        for sample in [0.0, 0.25, 0.5, 1.0, 1.75, 2.0, 3.5] {
            let phase = gradient_phase(sample);
            assert!((0.0..=1.0).contains(&phase));
        }
    }

    #[test]
    fn gradient_color_wraps_smoothly() {
        let c0 = gradient_color_at(0.0);
        let c1 = gradient_color_at(1.0);
        assert_eq!(c0, c1);
        assert_eq!(gradient_color_at(-0.25), gradient_color_at(0.75));
    }

    #[test]
    fn pill_half_height_matches_geometry() {
        let bar = Rect::from_min_size(pos2(0.0, 0.0), vec2(100.0, 10.0));
        let r = 5.0;
        assert!((pill_half_height(0.0, bar, r) - 0.0).abs() < 1e-4);
        assert!((pill_half_height(50.0, bar, r) - r).abs() < 1e-4);
        assert!((pill_half_height(100.0, bar, r) - 0.0).abs() < 1e-4);
    }
}
