//! Advanced Settings sub-page for catalog refresh, FUS overrides, and custom IMEI.

use egui::{Margin, Ui};
use egui_twoui::prelude::*;

use crate::format::format_sync_age;
use crate::i18n::{t, tf, tp};
use crate::shell::AsgardApp;

impl AsgardApp {
    pub(super) fn render_settings_advanced_page(&mut self, ui: &mut Ui) {
        let (is_busy, db_syncing, db_count, synced_at, db_error) = match self.shared.lock() {
            Ok(g) => (
                g.is_busy(),
                g.device_db_syncing,
                g.device_catalog.len(),
                g.device_catalog.synced_at_unix,
                g.device_db_error.clone(),
            ),
            Err(_) => (false, false, 0, 0, None),
        };
        let locale = self.config.locale();

        let catalog_summary = if db_syncing {
            t(locale, "settings.adv.syncing").to_owned()
        } else if db_error.is_some() {
            t(locale, "settings.adv.sync_failed").to_owned()
        } else if db_count > 0 {
            let models = tp(locale, "browse.count.models", db_count as u64, &[]);
            let age = format_sync_age(synced_at, locale);
            tf(
                locale,
                "browse.count.pair",
                &[("first", &models), ("second", &age)],
            )
        } else {
            t(locale, "settings.adv.empty_sync").to_owned()
        };

        CardSection::new()
            .inner_margin(Margin::symmetric(0, 6))
            .show(ui, |ui| {
                let item = CardItem::new(t(locale, "settings.adv.catalog"))
                    .summary(catalog_summary)
                    .enabled(!db_syncing);
                if ui.add(item).clicked() {
                    self.trigger_sync_galaxy_db(ui.ctx(), true);
                }
            });

        if let Some(ref err) = db_error {
            TwoUiPreferenceCaption::new(err).show(ui);
        } else {
            ui.add_space(12.0);
        }

        CardSection::new()
            .inner_margin(Margin::symmetric(0, 6))
            .show(ui, |ui| {
                SwitchItem::new(
                    &mut self.config.allow_mismatch,
                    t(locale, "settings.adv.allow_mismatch"),
                )
                .enabled(!is_busy)
                .show(ui);
                let lower_lbl = t(locale, "settings.adv.allow_lower_binary");
                SwitchItem::new(&mut self.config.allow_lower_binary, lower_lbl)
                    .top_divider(true)
                    .enabled(!is_busy)
                    .show(ui);
            });

        let override_note = t(locale, "settings.adv.override_note");
        TwoUiPreferenceCaption::new(override_note).show(ui);

        let imei_empty = self.config.imei.trim().is_empty();
        let imei_display = if imei_empty {
            t(locale, "common.auto").to_owned()
        } else {
            self.config.imei.trim().to_owned()
        };
        CardSection::new()
            .inner_margin(Margin::symmetric(0, 6))
            .show(ui, |ui| {
                let item = CardItem::new(t(locale, "settings.override.imei"))
                    .summary(imei_display)
                    .summary_highlight(!imei_empty)
                    .enabled(!is_busy);
                if ui.add(item).clicked() {
                    self.settings.imei_draft = self.config.imei.clone();
                    self.settings.imei_dialog_open = true;
                }
            });
        let imei_note = t(locale, "settings.adv.imei_note");
        TwoUiPreferenceCaption::new(imei_note).show(ui);
    }
}
