//! Scrollable vertical container paired with `TwoUiFastScroller`.

use egui::scroll_area::ScrollBarVisibility;
use egui::{Id, ScrollArea, Ui};
use egui_twoui::prelude::TwoUiFastScroller;

const RAIL_RESERVE_WIDTH: f32 = 24.0;
const OVERFLOW_EPSILON: f32 = 2.0;

#[derive(Debug, Clone, Copy, Default)]
struct ScrollMetrics {
    content_h: f32,
    view_h: f32,
}

fn compute_scroll_metrics(content_h: f32, view_h: f32) -> (f32, f32) {
    let max_scroll = (content_h - view_h).max(0.0);
    let vis_ratio = if content_h > 0.0 {
        (view_h / content_h).clamp(0.05, 1.0)
    } else {
        1.0
    };
    (max_scroll, vis_ratio)
}

/// Vertical scroll container using TwoUI's interactive fast-scroller rail instead of egui's
/// default grey scrollbar.
pub struct TwoUiScrollArea<'a> {
    id_salt: &'a str,
    max_height: Option<f32>,
    auto_shrink: [bool; 2],
    stick_to_bottom: bool,
}

impl<'a> TwoUiScrollArea<'a> {
    pub fn vertical(id_salt: &'a str) -> Self {
        Self {
            id_salt,
            max_height: None,
            auto_shrink: [true, true],
            stick_to_bottom: false,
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

    pub fn show(self, ui: &mut Ui, add_contents: impl FnOnce(&mut Ui)) {
        let metrics_id = Id::unique((self.id_salt, "twoui_scroll_metrics"));
        let force_y_id = Id::unique((self.id_salt, "twoui_scroll_force_y"));

        let prev: ScrollMetrics = ui
            .ctx()
            .data(|d| d.get_temp(metrics_id))
            .unwrap_or_default();
        let forced_y: Option<f32> = ui
            .ctx()
            .data_mut(|d| d.get_temp::<Option<f32>>(force_y_id))
            .flatten();
        if forced_y.is_some() {
            ui.ctx()
                .data_mut(|d| d.insert_temp::<Option<f32>>(force_y_id, None));
        }

        let (prev_max, _) = compute_scroll_metrics(prev.content_h, prev.view_h);
        let had_overflow = prev_max > OVERFLOW_EPSILON;
        let full_w = ui.available_width();
        let content_w = if had_overflow {
            (full_w - RAIL_RESERVE_WIDTH).max(40.0)
        } else {
            full_w
        };

        let mut scroll_y = 0.0_f32;
        let mut content_h = 0.0_f32;
        let mut view_h = 0.0_f32;

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.vertical(|ui| {
                ui.set_width(content_w);
                ui.set_max_width(content_w);
                let mut area = ScrollArea::vertical()
                    .id_salt(self.id_salt)
                    .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
                    .auto_shrink(self.auto_shrink)
                    .stick_to_bottom(self.stick_to_bottom && forced_y.is_none());
                if let Some(mh) = self.max_height {
                    area = area.max_height(mh);
                }
                if let Some(y) = forced_y {
                    area = area.vertical_scroll_offset(y);
                }
                let out = area.show(ui, |ui| {
                    ui.set_width(content_w);
                    add_contents(ui);
                });
                scroll_y = out.state.clamped_offset().y;
                content_h = out.content_size.y;
                view_h = out.inner_rect.height();
            });

            let (max_scroll, vis_ratio) = compute_scroll_metrics(content_h, view_h);
            let has_overflow = max_scroll > OVERFLOW_EPSILON;
            ui.ctx()
                .data_mut(|d| d.insert_temp(metrics_id, ScrollMetrics { content_h, view_h }));

            if had_overflow && has_overflow {
                let mut frac = (scroll_y / max_scroll).clamp(0.0, 1.0);
                let rail_h = self
                    .max_height
                    .map_or(view_h, |mh| view_h.min(mh))
                    .max(80.0);
                let resp = TwoUiFastScroller::new(self.id_salt, &mut frac)
                    .visible_ratio(vis_ratio)
                    .height(rail_h)
                    .show(ui);
                if resp.changed() {
                    let target_y = (frac * max_scroll).clamp(0.0, max_scroll);
                    ui.ctx()
                        .data_mut(|d| d.insert_temp::<Option<f32>>(force_y_id, Some(target_y)));
                    ui.ctx().request_repaint();
                }
            } else if had_overflow != has_overflow {
                ui.ctx().request_repaint();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_bounded_scroll_metrics() {
        let (max_s, ratio) = compute_scroll_metrics(500.0, 200.0);
        assert!((max_s - 300.0).abs() < 1e-4);
        assert!((ratio - 0.4).abs() < 1e-4);

        let (no_scroll, full_ratio) = compute_scroll_metrics(120.0, 200.0);
        assert_eq!(no_scroll, 0.0);
        assert_eq!(full_ratio, 1.0);
    }
}
