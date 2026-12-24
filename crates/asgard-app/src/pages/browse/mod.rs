//! Device catalog browse flow, navigation transitions, and build-history entry.

mod builds;
mod region;
mod search;
mod steps;

use asgard_core::{CscItem, GalaxyDevice, HistoryItem};
use egui::{RichText, Ui};
use egui_twoui::prelude::*;

use crate::i18n::{Locale, t};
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
    pub fn show_browse_bottom_search(&self) -> bool {
        matches!(self.browse.step, BrowseStep::RegionPicker { .. })
            || self.browse.selected_device.is_none()
            || self.browse.selected_region.is_none()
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
                g.my_device_builds_loading,
                g.my_device_builds_error.clone(),
                g.my_device_builds.clone(),
                g.connected_devices.clone(),
            ),
            Err(_) => return,
        };
        let (db_syncing, db_err, cat_len, cat_rev, builds_loading, builds_err, builds, connected) =
            snap;

        if db_syncing || builds_loading {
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
                loading: builds_loading,
                error: builds_err.as_deref(),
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
            self.browse.selected_device = Some(dev.clone());
            self.browse.selected_region = Some(region.clone());
            self.config.model = dev.model.clone();
            self.config.csc = region.code.clone();
            self.page_id = AppPage::Browse.id();
            self.fetch_builds_for_selection(&dev, &region, ctx);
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

    pub(super) fn apply_selected_device_and_region(
        &mut self,
        dev: GalaxyDevice,
        region: CscItem,
        ctx: &egui::Context,
    ) {
        self.browse.region_picker_query.clear();
        ctx.data_mut(|d| {
            d.insert_temp(egui::Id::unique("asgard_browse_region_search_focus"), false);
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
        self.config.model = dev.model.clone();
        self.config.csc = region.code.clone();
        self.page_id = AppPage::Browse.id();
        self.fetch_builds_for_selection(&dev, &region, ctx);
    }

    pub(crate) fn trigger_sync_galaxy_db(&mut self, ctx: &egui::Context, force_rebuild: bool) {
        spawn_sync_galaxy_db(&self.rt, self.shared.clone(), ctx.clone(), force_rebuild);
    }

    pub(crate) fn fetch_builds_for_selection(
        &self,
        dev: &GalaxyDevice,
        region: &CscItem,
        ctx: &egui::Context,
    ) {
        let lang = self.config.changelog_lang();
        spawn_fetch_my_device_builds(
            &self.rt,
            self.shared.clone(),
            ctx.clone(),
            dev.model.clone(),
            region.code.clone(),
            lang,
        );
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
