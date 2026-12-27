//! Scrollable containers with pure-alpha top/bottom edge fades (no blur).

use egui::epaint::{Vertex, WHITE_UV};
use egui::scroll_area::ScrollBarVisibility;
use egui::{Color32, Id, Mesh, Painter, Rect, ScrollArea, Shape, Ui, pos2};
use egui_twoui::prelude::theme_from_ui;

const DEFAULT_FADE_HEIGHT: f32 = 28.0;
const SCAFFOLD_TOP_FADE_HEIGHT: f32 = 36.0;
const SCAFFOLD_BOTTOM_FADE_HEIGHT: f32 = 44.0;
const SCAFFOLD_FADE_RAMP: f32 = 32.0;

/// Computes normalized `(top_strength, bottom_strength)` in `0.0..=1.0` for vertical edge fades.
pub fn edge_fade_strengths(scroll_y: f32, max_scroll: f32, fade_h: f32) -> (f32, f32) {
    if max_scroll <= 1.0 || fade_h <= 0.5 {
        return (0.0, 0.0);
    }
    let top = (scroll_y / fade_h).clamp(0.0, 1.0);
    let bottom = ((max_scroll - scroll_y) / fade_h).clamp(0.0, 1.0);
    (top, bottom)
}

fn push_vertical_gradient(mesh: &mut Mesh, rect: Rect, top_col: Color32, bot_col: Color32) {
    let base = mesh.vertices.len() as u32;
    mesh.vertices.push(Vertex {
        pos: pos2(rect.left(), rect.top()),
        uv: WHITE_UV,
        color: top_col,
    });
    mesh.vertices.push(Vertex {
        pos: pos2(rect.right(), rect.top()),
        uv: WHITE_UV,
        color: top_col,
    });
    mesh.vertices.push(Vertex {
        pos: pos2(rect.right(), rect.bottom()),
        uv: WHITE_UV,
        color: bot_col,
    });
    mesh.vertices.push(Vertex {
        pos: pos2(rect.left(), rect.bottom()),
        uv: WHITE_UV,
        color: bot_col,
    });
    mesh.indices
        .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

/// Paints pure-alpha top and bottom fading edges over `rect` using GPU vertex gradients.
pub fn paint_scroll_edge_fades(
    painter: &Painter,
    rect: Rect,
    fade_color: Color32,
    top: (f32, f32),
    bottom: (f32, f32),
) {
    let (top_h, top_strength) = top;
    let (bot_h, bot_strength) = bottom;
    let mut mesh = Mesh::default();
    if top_h > 0.5 && top_strength > 0.005 {
        let top_rect = Rect::from_min_max(rect.min, pos2(rect.right(), rect.top() + top_h));
        let solid = fade_color.gamma_multiply(top_strength.clamp(0.0, 1.0));
        push_vertical_gradient(&mut mesh, top_rect, solid, Color32::TRANSPARENT);
    }
    if bot_h > 0.5 && bot_strength > 0.005 {
        let bot_rect = Rect::from_min_max(pos2(rect.left(), rect.bottom() - bot_h), rect.max);
        let solid = fade_color.gamma_multiply(bot_strength.clamp(0.0, 1.0));
        push_vertical_gradient(&mut mesh, bot_rect, Color32::TRANSPARENT, solid);
    }
    if !mesh.is_empty() {
        painter.add(Shape::mesh(mesh));
    }
}

/// Paints fading edges for a full-page `TwoUiScaffold` while keeping its native scrollbar intact.
pub fn paint_scaffold_edge_fades(
    ui: &Ui,
    id_salt: &str,
    rect: Rect,
    fade_color: Color32,
    hidden_below: f32,
) {
    let scroll_y: f32 = ui
        .ctx()
        .data(|d| d.get_temp(Id::unique((id_salt, "twoui_appbar_scroll"))))
        .unwrap_or(0.0);
    let top_s = (scroll_y / SCAFFOLD_FADE_RAMP).clamp(0.0, 1.0);
    let bot_s = (hidden_below / SCAFFOLD_FADE_RAMP).clamp(0.0, 1.0);
    paint_scroll_edge_fades(
        ui.painter(),
        rect,
        fade_color,
        (SCAFFOLD_TOP_FADE_HEIGHT, top_s),
        (SCAFFOLD_BOTTOM_FADE_HEIGHT, bot_s),
    );
}

/// Compact vertical scroll box with hidden scrollbar and top/bottom alpha fading edges.
pub struct TwoUiScrollArea<'a> {
    id_salt: &'a str,
    max_height: Option<f32>,
    auto_shrink: [bool; 2],
    stick_to_bottom: bool,
    fade_height: f32,
    fade_color: Option<Color32>,
}

impl<'a> TwoUiScrollArea<'a> {
    pub fn vertical(id_salt: &'a str) -> Self {
        Self {
            id_salt,
            max_height: None,
            auto_shrink: [true, true],
            stick_to_bottom: false,
            fade_height: DEFAULT_FADE_HEIGHT,
            fade_color: None,
        }
    }

    pub fn max_height(mut self, height: f32) -> Self {
        self.max_height = Some(height.max(1.0));
        self
    }

    pub fn auto_shrink(mut self, auto_shrink: [bool; 2]) -> Self {
        self.auto_shrink = auto_shrink;
        self
    }

    pub fn stick_to_bottom(mut self, stick: bool) -> Self {
        self.stick_to_bottom = stick;
        self
    }

    pub fn fade_color(mut self, color: Color32) -> Self {
        self.fade_color = Some(color);
        self
    }

    pub fn show(self, ui: &mut Ui, add_contents: impl FnOnce(&mut Ui)) {
        let fade_color = self
            .fade_color
            .unwrap_or_else(|| theme_from_ui(ui).palette.surface);
        let mut area = ScrollArea::vertical()
            .id_salt(self.id_salt)
            .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
            .auto_shrink(self.auto_shrink)
            .stick_to_bottom(self.stick_to_bottom);
        if let Some(mh) = self.max_height {
            area = area.max_height(mh);
        }

        let out = area.show(ui, add_contents);
        let view_rect = out.inner_rect;
        let scroll_y = out.state.clamped_offset().y;
        let max_scroll = (out.content_size.y - view_rect.height()).max(0.0);
        let fade_h = self.fade_height.min(view_rect.height() * 0.35);
        let (top_s, bot_s) = edge_fade_strengths(scroll_y, max_scroll, fade_h);
        paint_scroll_edge_fades(
            ui.painter(),
            view_rect,
            fade_color,
            (fade_h, top_s),
            (fade_h, bot_s),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edge_fade_strengths_track_scroll_bounds() {
        assert_eq!(edge_fade_strengths(0.0, 0.0, 28.0), (0.0, 0.0));
        assert_eq!(edge_fade_strengths(0.0, 100.0, 28.0), (0.0, 1.0));
        assert_eq!(edge_fade_strengths(100.0, 100.0, 28.0), (1.0, 0.0));
        assert_eq!(edge_fade_strengths(50.0, 100.0, 28.0), (1.0, 1.0));
        let (t_mid, b_mid) = edge_fade_strengths(14.0, 100.0, 28.0);
        assert!((t_mid - 0.5).abs() < 1e-4);
        assert!((b_mid - 1.0).abs() < 1e-4);
    }
}
