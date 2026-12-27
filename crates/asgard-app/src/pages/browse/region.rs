//! Inline A-Z CSC region picker and default-region confirmation dialog.

use asgard_core::{CscItem, GalaxyDevice};
use egui::{Margin, Ui};
use egui_twoui::prelude::*;

use crate::i18n::{t, tf};
use crate::motion::ambient_card_fill;
use crate::pages::browse::browse_back_header;
use crate::pages::browse::steps::render_empty_card;
use crate::shell::AsgardApp;
use crate::state::BrowseStep;

impl AsgardApp {
    pub(super) fn render_inline_region_picker(
        &mut self,
        ui: &mut Ui,
        dev: GalaxyDevice,
        return_to_builds: bool,
    ) {
        let locale = self.config.locale();
        let subtitle = dev.display_label();
        if browse_back_header(
            ui,
            locale,
            t(locale, "browse.select_region"),
            Some(&subtitle),
        ) {
            self.browse.region_picker_query.clear();
            self.browse.step = if matches!(
                self.browse.last_catalog_step,
                BrowseStep::RegionPicker { .. }
            ) {
                BrowseStep::Categories
            } else {
                self.browse.last_catalog_step.clone()
            };
            if !return_to_builds && self.browse.selected_region.is_none() {
                self.browse.selected_device = None;
            }
            return;
        }
        ui.add_space(10.0);

        let ordered = self.csc_db.search(&self.browse.region_picker_query);
        if ordered.is_empty() {
            render_empty_card(ui, t(locale, "common.no_results"));
            return;
        }

        let mut chosen_region: Option<CscItem> = None;
        CardSection::new()
            .fill(ambient_card_fill(theme_from_ui(ui).palette.surface))
            .inner_margin(Margin::symmetric(0, 6))
            .show(ui, |ui| {
                for (idx, item) in ordered.iter().enumerate() {
                    let mut row = CardItem::new(item.region_label())
                        .chevron()
                        .top_divider(idx > 0);
                    if let Some(carriers) = item.carrier_summary() {
                        row = row.summary(carriers);
                    }
                    if ui.add(row).clicked() {
                        chosen_region = Some((*item).clone());
                    }
                }
            });

        if let Some(region) = chosen_region {
            if self.config.default_region_csc.is_none() && !self.config.dont_ask_default_region {
                self.browse.default_region_pending = Some((dev, region));
                self.browse.default_region_dont_ask_draft = false;
                self.browse.default_region_dialog_open = true;
            } else {
                self.request_builds_for_selection(dev, region, ui.ctx());
            }
        }
    }

    pub fn render_default_region_dialog(&mut self, ctx: &egui::Context) {
        let Some((_dev, region)) = self.browse.default_region_pending.clone() else {
            self.browse.default_region_dialog_open = false;
            return;
        };

        let locale = self.config.locale();
        let body = tf(
            locale,
            "browse.default_region.body",
            &[("region", &region.region_label())],
        );
        if let Some(idx) = TwoUiDialog::new(
            "asgard_default_region_dialog",
            t(locale, "browse.default_region.title"),
        )
        .body(&body)
        .width(400.0)
        .single_choice_option(
            &mut self.browse.default_region_dont_ask_draft,
            t(locale, "common.dont_ask_again"),
        )
        .action(DialogAction::cancel(t(locale, "common.cancel")))
        .action(DialogAction::cancel(t(locale, "common.no")))
        .action(DialogAction::primary(t(locale, "common.yes")))
        .show(ctx, &mut self.browse.default_region_dialog_open, |_| {})
        {
            if let Some((dev, region)) = self.browse.default_region_pending.take() {
                match idx {
                    1 => {
                        if self.browse.default_region_dont_ask_draft {
                            self.config.dont_ask_default_region = true;
                        }
                        self.request_builds_for_selection(dev, region, ctx);
                    }
                    2 => {
                        self.config.default_region_csc = Some(region.code.clone());
                        if self.browse.default_region_dont_ask_draft {
                            self.config.dont_ask_default_region = true;
                        }
                        self.request_builds_for_selection(dev, region, ctx);
                    }
                    _ => {}
                }
            }
        } else if !self.browse.default_region_dialog_open {
            self.browse.default_region_pending = None;
        }
    }
}
