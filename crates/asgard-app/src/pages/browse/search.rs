//! Floating bottom search bar and cached global device search results.

use asgard_core::GalaxyDevice;
use egui::{Align, Align2, Area, Id, Layout, Margin, Order, Ui, vec2};
use egui_twoui::prelude::*;

use crate::i18n::t;
use crate::motion::ambient_card_fill;
use crate::pages::browse::steps::render_empty_card;
use crate::shell::AsgardApp;
use crate::state::BrowseStep;
use crate::widgets::status_banner;

const MAX_DEVICE_LIST_ROWS: usize = 120;

fn ease_cubic_directional(linear: f32, forward: bool) -> f32 {
    if forward {
        let u = 1.0 - linear;
        1.0 - u * u * u
    } else {
        linear * linear * linear
    }
}

impl AsgardApp {
    pub fn render_browse_bottom_search_bar(&mut self, ui: &mut Ui) {
        let locale = self.config.locale();
        let in_region_picker = matches!(self.browse.step, BrowseStep::RegionPicker { .. });
        let (query, hint, focus_id) = if in_region_picker {
            (
                &mut self.browse.region_picker_query,
                t(locale, "browse.search_region"),
                Id::unique("asgard_browse_region_search_focus"),
            )
        } else {
            (
                &mut self.browse.device_search_query,
                t(locale, "common.search"),
                Id::unique("asgard_browse_catalog_search_focus"),
            )
        };

        let (col_center_x, col_w) = self.browse.col_anchor.unwrap_or_else(|| {
            let r = ui.max_rect();
            (r.center().x, (r.width() - 32.0).clamp(200.0, 840.0))
        });

        let prev_focused: bool = ui.ctx().data(|d| d.get_temp(focus_id).unwrap_or(false));
        let is_expanded = prev_focused || !query.trim().is_empty();
        let linear_t = ui.ctx().animate_bool_with_time(
            Id::unique("asgard_browse_search_width_anim"),
            is_expanded,
            0.24,
        );
        let ease_t = ease_cubic_directional(linear_t, is_expanded);
        let collapsed_w = (if in_region_picker { 200.0_f32 } else { 172.0 }).min(col_w);
        let current_w = collapsed_w + (col_w - collapsed_w) * ease_t;
        let offset_x = col_center_x - ui.ctx().content_rect().center().x;

        let area_resp = Area::new(Id::unique("asgard_browse_bottom_search_area"))
            .order(Order::Foreground)
            .anchor(Align2::CENTER_BOTTOM, vec2(offset_x, -16.0))
            .pivot(Align2::CENTER_BOTTOM)
            .show(ui.ctx(), |ui| {
                ui.allocate_ui_with_layout(
                    vec2(current_w, 52.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.set_width(current_w);
                        TwoUiSearchBar::new(query)
                            .hint(hint)
                            .floating(true)
                            .show(ui)
                    },
                )
                .inner
            });

        let (edit_resp, _) = area_resp.inner;
        let pill_rect = area_resp.response.rect;
        // Read `has_focus()` before `ctx.data_mut` to avoid re-entrant `Memory` locking.
        let mut now_focused = edit_resp.has_focus();
        if !now_focused
            && ui.input(|i| {
                i.pointer.primary_clicked()
                    && i.pointer
                        .interact_pos()
                        .is_some_and(|pt| pill_rect.contains(pt))
            })
        {
            edit_resp.request_focus();
            now_focused = true;
        }
        ui.ctx().data_mut(|d| d.insert_temp(focus_id, now_focused));
    }

    pub(super) fn render_global_search_results(
        &mut self,
        ui: &mut Ui,
        query_trimmed: &str,
        db_syncing: bool,
        db_error: Option<&str>,
        catalog_meta: (usize, u64),
    ) {
        let (catalog_len, catalog_rev) = catalog_meta;
        let p = theme_from_ui(ui).palette;
        let locale = self.config.locale();

        if catalog_len == 0
            && !db_syncing
            && let Some(err) = db_error
        {
            status_banner(
                ui,
                TwoUiIcon::Info,
                p.functional_red,
                t(locale, "common.sync_failed"),
                Some(err),
            );
            ui.add_space(10.0);
            if ui
                .add(TwoUiButton::primary(t(locale, "common.retry")))
                .clicked()
            {
                self.trigger_sync_galaxy_db(ui.ctx(), false);
            }
            ui.add_space(12.0);
        }

        self.refresh_search_cache(query_trimmed, catalog_rev);
        let catalog_rows = self.collect_cached_rows();
        let total_matches = self.browse.search_cache.total;
        let query_upper = query_trimmed.to_ascii_uppercase();
        let show_manual_fallback = query_upper.len() >= 4
            && !catalog_rows
                .iter()
                .any(|(_, d)| d.model.eq_ignore_ascii_case(&query_upper));

        if catalog_rows.is_empty() && !show_manual_fallback {
            if !db_syncing {
                render_empty_card(ui, t(locale, "common.no_results"));
            }
            return;
        }

        let mut picked_device = None;
        CardSection::new()
            .fill(ambient_card_fill(p.surface))
            .inner_margin(Margin::symmetric(0, 6))
            .show(ui, |ui| {
                let mut row_num = 0usize;
                if show_manual_fallback {
                    let manual = GalaxyDevice {
                        marketing_name: "Galaxy".to_owned(),
                        device: String::new(),
                        model: query_upper.clone(),
                    };
                    if ui
                        .add(CardItem::new(&query_upper).chevron().top_divider(false))
                        .clicked()
                    {
                        picked_device = Some(manual);
                    }
                    row_num += 1;
                }
                for (label, dev) in catalog_rows {
                    if ui
                        .add(CardItem::new(label).chevron().top_divider(row_num > 0))
                        .clicked()
                    {
                        picked_device = Some(dev);
                    }
                    row_num += 1;
                }
            });

        if total_matches > MAX_DEVICE_LIST_ROWS {
            let cap = format!("{MAX_DEVICE_LIST_ROWS} / {total_matches}");
            TwoUiPreferenceCaption::new(&cap).show(ui);
        }

        if let Some(dev) = picked_device {
            self.select_device_variant(dev, ui.ctx());
        }
    }

    fn refresh_search_cache(&mut self, query: &str, catalog_rev: u64) {
        if self.browse.search_cache.query == query && self.browse.search_cache.rev == catalog_rev {
            return;
        }
        if let Ok(guard) = self.shared.lock() {
            let (indices, total) = guard
                .device_catalog
                .search_indices(query, MAX_DEVICE_LIST_ROWS);
            self.browse.search_cache.indices = indices;
            self.browse.search_cache.total = total;
            self.browse.search_cache.query = query.to_owned();
            self.browse.search_cache.rev = catalog_rev;
        }
    }

    fn collect_cached_rows(&self) -> Vec<(String, GalaxyDevice)> {
        let Ok(guard) = self.shared.lock() else {
            return Vec::new();
        };
        let entries = guard.device_catalog.entries();
        self.browse
            .search_cache
            .indices
            .iter()
            .filter_map(|&idx| {
                entries
                    .get(idx)
                    .map(|e| (e.display_label.clone(), e.device.clone()))
            })
            .collect()
    }
}
