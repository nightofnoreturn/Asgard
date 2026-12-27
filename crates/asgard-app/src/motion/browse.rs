//! Browse background and firmware tile ambient controllers plus diagonal gradient text.

use std::sync::Arc;

use asgard_core::FirmwareUpdateType;
use egui::epaint::TextShape;
use egui::{Color32, CornerRadius, Galley, Painter, Pos2, Rect, Ui, vec2};
use egui_twoui::prelude::{
    AmbientPalette, AmbientPlayer, TextGradient, TwoUiFontWeight, TwoUiIcon, TwoUiMode,
    TwoUiPalette, font_id, paint_gradient_galley,
};
use egui_twoui::tokens::colors;

use super::clips::{MotionClipId, load_clip};
use crate::theme::accent_for_mode;

const LOCK_ICON_SIZE: f32 = 28.0;

/// Ambient preset role assigned to a Browse firmware tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowseTileAmbientKind {
    Current,
    Latest,
    LatestCurrent,
}

/// Foreground styling parameters for a Browse firmware build tile.
pub struct BuildTileForeground<'a> {
    pub type_label: &'a str,
    pub update_type: Option<FirmwareUpdateType>,
    pub is_locked: bool,
    pub dark_mode: bool,
}

/// Ambient playback controllers shared by the Browse page background and status tiles.
pub struct BrowseAmbientController {
    bg: AmbientPlayer,
    tile_current: AmbientPlayer,
    tile_latest: AmbientPlayer,
    tile_latest_current: AmbientPlayer,
}

impl Default for BrowseAmbientController {
    fn default() -> Self {
        let start = |id| {
            let mut player = AmbientPlayer::new(load_clip(id));
            player.restart();
            player
        };
        Self {
            bg: start(MotionClipId::BrowseIdle),
            tile_current: start(MotionClipId::TileCurrent),
            tile_latest: start(MotionClipId::TileLatest),
            tile_latest_current: start(MotionClipId::TileLatestCurrent),
        }
    }
}

impl BrowseAmbientController {
    /// Paints the calm Browse idle ambient backdrop across `rect` with zero border outline.
    pub fn paint_page_background(
        &mut self,
        ui: &Ui,
        rect: Rect,
        palette: &AmbientPalette,
        dark: bool,
    ) {
        self.bg
            .paint_background(ui, rect, CornerRadius::ZERO, palette, dark);
    }

    /// Paints the clipped status ambient glow inside a firmware build tile with zero outline.
    pub fn paint_tile_ambient(
        &mut self,
        ui: &Ui,
        kind: BrowseTileAmbientKind,
        rect: Rect,
        radius: CornerRadius,
        palette: &AmbientPalette,
        dark: bool,
    ) {
        let player = match kind {
            BrowseTileAmbientKind::Current => &mut self.tile_current,
            BrowseTileAmbientKind::Latest => &mut self.tile_latest,
            BrowseTileAmbientKind::LatestCurrent => &mut self.tile_latest_current,
        };
        player.paint_background(ui, rect, radius, palette, dark);
    }
}

/// Returns the diagonal `45deg` semantic gradient for Security or Feature labels.
pub fn update_type_gradient(
    kind: Option<FirmwareUpdateType>,
    dark_mode: bool,
) -> Option<TextGradient> {
    match (kind, dark_mode) {
        (Some(FirmwareUpdateType::Security), true) => Some(TextGradient::linear(
            45.0,
            &[
                colors::PRIMARY_BLUE_HIGH_DARK.lerp_to_gamma(Color32::WHITE, 0.25),
                accent_for_mode(TwoUiMode::Dark),
                colors::PRIMARY_BLUE,
            ],
        )),
        (Some(FirmwareUpdateType::Security), false) => Some(TextGradient::linear(
            45.0,
            &[
                colors::PRIMARY_BLUE,
                accent_for_mode(TwoUiMode::Light),
                colors::PRIMARY_BLUE_HIGH_LIGHT,
            ],
        )),
        (Some(FirmwareUpdateType::Feature), true) => Some(TextGradient::diagonal(
            colors::GREEN_DARK_TEXT,
            colors::PROGRESS_TEAL,
        )),
        (Some(FirmwareUpdateType::Feature), false) => Some(TextGradient::diagonal(
            colors::PROGRESS_TEAL,
            colors::GREEN_LIGHT,
        )),
        _ => None,
    }
}

fn paint_soft_text_shadow(painter: &Painter, pos: Pos2, galley: &Arc<Galley>, dark_mode: bool) {
    let base = pos + vec2(0.0, 1.5);
    let (core_a, inner_a, outer_a) = if dark_mode {
        (28u8, 22u8, 9u8)
    } else {
        (12u8, 9u8, 4u8)
    };
    let layers: [(f32, f32, u8); 13] = [
        (3.4, 0.0, outer_a),
        (-3.4, 0.0, outer_a),
        (0.0, 3.4, outer_a),
        (0.0, -3.4, outer_a),
        (2.4, 2.4, outer_a),
        (-2.4, 2.4, outer_a),
        (2.4, -2.4, outer_a),
        (-2.4, -2.4, outer_a),
        (1.15, 1.15, inner_a),
        (-1.15, 1.15, inner_a),
        (1.15, -1.15, inner_a),
        (-1.15, -1.15, inner_a),
        (0.0, 0.0, core_a),
    ];
    for (dx, dy, alpha) in layers {
        let col = Color32::from_rgba_premultiplied(0, 0, 0, alpha);
        let mut sh = TextShape::new(base + vec2(dx, dy), Arc::clone(galley), col);
        sh.override_text_color = Some(col);
        painter.add(sh);
    }
}

/// Paints the firmware tile foreground: diagonal gradient text or dimmed lock overlay.
pub fn paint_build_tile_foreground(
    ui: &Ui,
    vis_rect: Rect,
    radius: CornerRadius,
    fg: BuildTileForeground<'_>,
    p: &TwoUiPalette,
) {
    let base_col = if fg.is_locked {
        p.text_disabled
    } else if fg.update_type.is_some() {
        Color32::WHITE
    } else {
        p.text_primary
    };
    let galley = ui.painter().layout_no_wrap(
        fg.type_label.to_owned(),
        font_id(ui, 15.0, TwoUiFontWeight::SemiBold),
        base_col,
    );
    let text_pos = vis_rect.center() - galley.size() * 0.5;

    if fg.is_locked {
        ui.painter().galley(text_pos, galley, p.text_disabled);
        let scrim = if fg.dark_mode {
            Color32::from_rgba_unmultiplied(10, 10, 14, 125)
        } else {
            Color32::from_rgba_unmultiplied(235, 235, 240, 150)
        };
        ui.painter().rect_filled(vis_rect, radius, scrim);
        let lock_rect =
            Rect::from_center_size(vis_rect.center(), vec2(LOCK_ICON_SIZE, LOCK_ICON_SIZE));
        TwoUiIcon::Lock.paint(ui, lock_rect, p.text_secondary);
        return;
    }

    paint_soft_text_shadow(ui.painter(), text_pos, &galley, fg.dark_mode);
    if let Some(grad) = update_type_gradient(fg.update_type, fg.dark_mode) {
        paint_gradient_galley(ui.painter(), text_pos, &galley, &grad, None);
    } else {
        let mut txt_shape = TextShape::new(text_pos, galley, p.text_primary);
        txt_shape.override_text_color = Some(p.text_primary);
        ui.painter().add(txt_shape);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gradients_cover_security_and_feature_in_both_modes() {
        for dark in [false, true] {
            let sec = update_type_gradient(Some(FirmwareUpdateType::Security), dark)
                .expect("security gradient");
            assert_eq!(sec.angle_deg, 45.0);
            assert!(sec.stops.len() >= 2);

            let feat = update_type_gradient(Some(FirmwareUpdateType::Feature), dark)
                .expect("feature gradient");
            assert_eq!(feat.angle_deg, 45.0);
            assert!(feat.stops.len() >= 2);

            assert!(update_type_gradient(None, dark).is_none());
        }
    }
}
