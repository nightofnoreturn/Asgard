//! Device catalog browse flow, navigation transitions, and build-history entry.

mod builds;
mod region;
mod search;
mod steps;

use std::sync::Arc;

use asgard_core::{CscItem, GalaxyDevice, HistoryItem};
use egui::{Area, CornerRadius, Id, Order, Rect, RichText, Sense, Ui, Vec2};
use egui_twoui::prelude::*;

use crate::i18n::{Locale, page_title, t, tp};
use crate::shell::AsgardApp;
use crate::state::{AppPage, BrowseStep};
use crate::tasks::{spawn_fetch_my_device_builds, spawn_sync_galaxy_db};
use crate::widgets::status_banner;
use builds::BuildsViewData;

/// Cached results for the live global device search bar.
#[derive(Debug, Default)]
pub struct DeviceSearchCache {
    pub query: String,
    pub rev: u64,
    pub indices: Vec<usize>,
    pub total: usize,
}

/// UI state owned by the Browse catalog and region-selection workflow.
#[derive(Debug, Default)]
pub struct BrowseState {
    pub step: BrowseStep,
    pub last_catalog_step: BrowseStep,
    pub col_anchor: Option<(f32, f32)>,
    pub device_search_query: String,
    pub search_cache: DeviceSearchCache,
    pub selected_device: Option<GalaxyDevice>,
    pub selected_region: Option<CscItem>,
    pub region_picker_query: String,
    pub default_region_dialog_open: bool,
    pub default_region_pending: Option<(GalaxyDevice, CscItem)>,
    pub default_region_dont_ask_draft: bool,
    pub lower_binary_dialog_open: bool,
    pub lower_binary_device_name: String,
    pub lower_binary_target: Option<HistoryItem>,
    pub lower_binary_ack_draft: bool,
    pub pending_builds_target: Option<(GalaxyDevice, CscItem)>,
    pub pending_builds_request_id: u64,
    pub builds_not_found_dialog_open: bool,
    pub builds_not_found_device: Option<GalaxyDevice>,
}

pub(super) fn browse_back_header(
    ui: &mut Ui,
    locale: Locale,
    title: &str,
    subtitle: Option<&str>,
) -> bool {
    let theme = theme_from_ui(ui);
    let p = &theme.palette;
    let mut back_clicked = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        if ui
            .add(TwoUiIconButton::new(TwoUiIcon::Back).tooltip(t(locale, "common.back")))
            .clicked()
        {
            back_clicked = true;
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(
                RichText::new(title)
                    .font(font_id(ui, 17.5, TwoUiFontWeight::SemiBold))
                    .color(p.text_primary),
            );
            if let Some(sub) = subtitle.filter(|s| !s.trim().is_empty()) {
                ui.label(
                    RichText::new(sub)
                        .font(font_id(ui, 13.0, TwoUiFontWeight::Regular))
                        .color(p.text_muted),
                );
            }
        });
    });
    back_clicked
}

impl AsgardApp {
    pub fn browse_header_info(&self) -> (String, Option<String>) {
        let locale = self.config.locale();
        let (count, syncing) = self
            .shared
            .lock()
            .map(|g| (g.device_catalog.len(), g.device_db_syncing))
            .unwrap_or((0, false));
        let subtitle = if count > 0 {
            Some(tp(locale, "browse.header.total_models", count as u64, &[]))
        } else if syncing {
            Some(t(locale, "common.syncing").to_owned())
        } else {
            None
        };
        (page_title(AppPage::Browse, locale).to_owned(), subtitle)
    }

    pub fn show_browse_bottom_search(&self) -> bool {
        matches!(self.browse.step, BrowseStep::RegionPicker { .. })
            || self.browse.selected_device.is_none()
            || self.browse.selected_region.is_none()
    }

    pub fn show_browse_region_fab(&self) -> bool {
        self.browse.selected_device.is_some()
            && self.browse.selected_region.is_some()
            && !matches!(self.browse.step, BrowseStep::RegionPicker { .. })
    }

    pub fn render_browse_page(&mut self, ui: &mut Ui) {
        let col_rect = ui.max_rect();
        self.browse.col_anchor = Some((col_rect.center().x, col_rect.width().max(200.0)));

        let snap = match self.shared.lock() {
            Ok(g) => (
                g.device_db_syncing,
                g.device_db_error.clone(),
                g.device_catalog.len(),
                g.device_catalog_revision,
                g.my_device_builds.clone(),
                g.connected_devices.clone(),
            ),
            Err(_) => return,
        };
        let (db_syncing, db_err, cat_len, cat_rev, builds, connected) = snap;

        if db_syncing {
            ui.ctx().request_repaint();
        }
        let locale = self.config.locale();
        if db_syncing && cat_len > 0 {
            render_syncing_row(ui, locale);
        }

        if let BrowseStep::RegionPicker {
            device,
            return_to_builds,
        } = self.browse.step.clone()
        {
            self.render_inline_region_picker(ui, device, return_to_builds);
            ui.add_space(76.0);
            return;
        }

        if let (Some(dev), Some(region)) = (
            self.browse.selected_device.clone(),
            self.browse.selected_region.clone(),
        ) {
            let data = BuildsViewData {
                dev: &dev,
                region: &region,
                builds_opt: builds.as_ref(),
                connected_devices: &connected,
            };
            self.render_selected_device_grid(ui, data);
            return;
        }

        let query_trimmed = self.browse.device_search_query.trim().to_owned();
        if !query_trimmed.is_empty() {
            self.render_global_search_results(
                ui,
                &query_trimmed,
                db_syncing,
                db_err.as_deref(),
                (cat_len, cat_rev),
            );
            ui.add_space(76.0);
            return;
        }

        if cat_len == 0 && self.render_empty_catalog_state(ui, db_syncing, db_err.as_deref()) {
            ui.add_space(76.0);
            return;
        }

        self.render_active_catalog_step(ui);
        ui.add_space(76.0);
    }

    fn render_empty_catalog_state(
        &mut self,
        ui: &mut Ui,
        db_syncing: bool,
        db_error: Option<&str>,
    ) -> bool {
        let p = theme_from_ui(ui).palette;
        let locale = self.config.locale();
        if db_syncing {
            ui.add_space(44.0);
            ui.vertical_centered(|ui| {
                ui.add(TwoUiSpinner::indeterminate(SpinnerSize::Large));
                ui.add_space(12.0);
                ui.label(
                    RichText::new(t(locale, "common.loading"))
                        .font(font_id(ui, 14.5, TwoUiFontWeight::Medium))
                        .color(p.text_muted),
                );
            });
            return true;
        }
        if let Some(err) = db_error {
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
            return true;
        }
        false
    }

    pub(super) fn select_device_variant(&mut self, dev: GalaxyDevice, ctx: &egui::Context) {
        if let Some(default_code) = self.config.default_region_csc.as_deref()
            && let Some(region) = self.csc_db.find_exact(default_code).cloned()
        {
            self.request_builds_for_selection(dev, region, ctx);
            return;
        }
        self.open_region_picker_for(dev, false);
    }

    pub(super) fn open_region_picker_for(&mut self, dev: GalaxyDevice, return_to_builds: bool) {
        if !matches!(self.browse.step, BrowseStep::RegionPicker { .. }) {
            self.browse.last_catalog_step = self.browse.step.clone();
        }
        self.browse.region_picker_query.clear();
        self.browse.step = BrowseStep::RegionPicker {
            device: dev,
            return_to_builds,
        };
    }

    pub(crate) fn request_builds_for_selection(
        &mut self,
        dev: GalaxyDevice,
        region: CscItem,
        ctx: &egui::Context,
    ) {
        let req_id = self.browse.pending_builds_request_id.wrapping_add(1).max(1);
        self.browse.pending_builds_request_id = req_id;
        self.browse.pending_builds_target = Some((dev.clone(), region.clone()));
        let lang = self.config.changelog_lang();
        spawn_fetch_my_device_builds(
            &self.rt,
            Arc::clone(&self.shared),
            ctx.clone(),
            dev.model,
            region.code,
            lang,
            req_id,
        );
    }

    pub(crate) fn resolve_pending_builds(&mut self, ctx: &egui::Context) {
        let result = self
            .shared
            .lock()
            .ok()
            .and_then(|mut g| g.pending_builds_result.take());
        let Some((res_id, outcome)) = result else {
            return;
        };
        if res_id != self.browse.pending_builds_request_id {
            return;
        }
        let Some((dev, region)) = self.browse.pending_builds_target.take() else {
            return;
        };
        match outcome {
            Ok(res) if !res.items.is_empty() => {
                if let Ok(mut guard) = self.shared.lock() {
                    guard.my_device_builds = Some(res);
                }
                self.browse.region_picker_query.clear();
                ctx.data_mut(|d| {
                    d.insert_temp(Id::unique("asgard_browse_region_search_focus"), false);
                });
                self.browse.step = if matches!(
                    self.browse.last_catalog_step,
                    BrowseStep::RegionPicker { .. }
                ) {
                    BrowseStep::Categories
                } else {
                    self.browse.last_catalog_step.clone()
                };
                self.browse.selected_device = Some(dev.clone());
                self.browse.selected_region = Some(region.clone());
                self.config.model = dev.model;
                self.config.csc = region.code;
                self.page_id = AppPage::Browse.id();
            }
            _ => {
                self.browse.builds_not_found_device = Some(dev);
                self.browse.builds_not_found_dialog_open = true;
            }
        }
    }

    pub(crate) fn render_builds_loading_overlay(&self, ctx: &egui::Context) {
        if self.browse.pending_builds_target.is_none() {
            return;
        }
        let p = &theme_from_ctx(ctx).palette;
        let full = ctx.content_rect();
        ctx.request_repaint();

        Area::new(Id::unique("asgard_builds_fullscreen_loading"))
            .fixed_pos(full.min)
            .movable(false)
            .constrain(false)
            .order(Order::Foreground)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(full.size(), Sense::click_and_drag());
                ui.painter()
                    .rect_filled(rect, CornerRadius::ZERO, p.backdrop);
                let spin_rect = Rect::from_center_size(rect.center(), Vec2::splat(64.0));
                TwoUiSpinner::paint_indeterminate_at(ui, spin_rect, 8.8, p);
            });
    }

    pub(crate) fn render_builds_not_found_dialog(&mut self, ctx: &egui::Context) {
        if !self.browse.builds_not_found_dialog_open {
            return;
        }
        let locale = self.config.locale();
        let res = TwoUiDialog::new(
            "asgard_builds_not_found_dialog",
            t(locale, "browse.no_firmware.title"),
        )
        .body(t(locale, "browse.no_firmware.body"))
        .width(380.0)
        .action(DialogAction::cancel(t(locale, "common.cancel")))
        .action(DialogAction::primary(t(locale, "common.ok")))
        .show(ctx, &mut self.browse.builds_not_found_dialog_open, |_| {});
        if res == Some(1)
            && let Some(dev) = self.browse.builds_not_found_device.take()
        {
            self.page_id = AppPage::Browse.id();
            let return_to_builds = self.browse.selected_device.is_some();
            self.open_region_picker_for(dev, return_to_builds);
        } else if !self.browse.builds_not_found_dialog_open {
            self.browse.builds_not_found_device = None;
        }
    }

    pub(crate) fn trigger_sync_galaxy_db(&mut self, ctx: &egui::Context, force_rebuild: bool) {
        spawn_sync_galaxy_db(&self.rt, self.shared.clone(), ctx.clone(), force_rebuild);
    }
}

fn render_syncing_row(ui: &mut Ui, locale: Locale) {
    let p = theme_from_ui(ui).palette;
    ui.horizontal(|ui| {
        ui.add(TwoUiSpinner::indeterminate(SpinnerSize::Small));
        ui.add_space(8.0);
        ui.label(
            RichText::new(t(locale, "common.syncing"))
                .font(font_id(ui, 13.0, TwoUiFontWeight::Medium))
                .color(p.text_muted),
        );
    });
    ui.add_space(10.0);
}
