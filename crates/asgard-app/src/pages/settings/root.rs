//! Root Settings screen with theme, language, download, and update summary cards.

use std::path::Path;

use asgard_core::APP_VERSION;
use egui::{Margin, Ui};
use egui_twoui::prelude::*;

use super::SettingsChoiceDialog;
use crate::i18n::{Locale, t, tf};
use crate::shell::AsgardApp;
use crate::state::SettingsSubPage;
use crate::tasks::spawn_check_app_update;

fn output_preview_text(
    output_dir: &str,
    decrypt_after_download: bool,
    extract_to_folder: bool,
) -> String {
    let trimmed = output_dir.trim().trim_end_matches(['/', '\\']);
    let base = if trimmed.is_empty() {
        "./downloads"
    } else {
        trimmed
    };
    if !decrypt_after_download {
        format!("{base}/SM-S928B_XID.zip.enc4")
    } else if extract_to_folder {
        format!("{base}/SM-S928B_XID/ -> BL, AP, CP, CSC (.tar.md5)")
    } else {
        format!("{base}/SM-S928B_XID.zip")
    }
}

pub(super) fn connection_preset_index(connections: usize) -> usize {
    if connections <= 5 {
        0
    } else if connections <= 12 {
        1
    } else {
        2
    }
}

impl AsgardApp {
    pub(super) fn render_settings_root_page(&mut self, ui: &mut Ui) {
        let (is_busy, update_available, update_checking, latest_version) = match self.shared.lock()
        {
            Ok(g) => (
                g.is_busy(),
                g.app_update.update_available,
                g.app_update.checking,
                g.app_update.latest_version.clone(),
            ),
            Err(_) => (false, false, false, None),
        };
        let locale = self.config.locale();

        self.render_appearance_card(ui, locale);
        ui.add_space(12.0);
        self.render_download_prefs_card(ui, locale, is_busy);
        self.render_integrity_card(ui, locale, is_busy);
        ui.add_space(12.0);
        self.render_subpages_card(
            ui,
            locale,
            update_available,
            update_checking,
            latest_version.as_deref(),
        );
        ui.add_space(12.0);

        CardSection::new()
            .inner_margin(Margin::symmetric(0, 6))
            .show(ui, |ui| {
                let label = t(locale, "settings.reset");
                if ui.add(CardItem::new(label).enabled(!is_busy)).clicked() {
                    self.settings.reset_dialog_open = true;
                }
            });
    }

    fn render_appearance_card(&mut self, ui: &mut Ui, locale: Locale) {
        let theme_label = if self.config.follow_system {
            t(locale, "settings.theme.system")
        } else if self.config.dark_mode {
            t(locale, "settings.theme.dark")
        } else {
            t(locale, "settings.theme.light")
        };
        let lang_label = match locale {
            Locale::Ko => "한국어",
            Locale::En => "English",
        };
        let has_region = self.config.default_region_csc.is_some();
        let region_label = match self.config.default_region_csc.as_deref() {
            Some(code) => self
                .csc_db
                .find_exact(code)
                .map(|item| item.region_label())
                .unwrap_or_else(|| code.to_owned()),
            None => t(locale, "settings.not_set").to_owned(),
        };

        CardSection::new()
            .inner_margin(Margin::symmetric(0, 6))
            .show(ui, |ui| {
                let theme_item = CardItem::new(t(locale, "settings.theme"))
                    .summary(theme_label)
                    .summary_highlight(true);
                if ui.add(theme_item).clicked() {
                    self.settings.choice_dialog = Some(SettingsChoiceDialog::Theme);
                }
                let lang_item = CardItem::new(t(locale, "settings.language"))
                    .summary(lang_label)
                    .summary_highlight(true)
                    .top_divider(true);
                if ui.add(lang_item).clicked() {
                    self.settings.choice_dialog = Some(SettingsChoiceDialog::Language);
                }
                let region_item = CardItem::new(t(locale, "settings.default_region"))
                    .summary(region_label)
                    .summary_highlight(has_region)
                    .top_divider(true);
                if ui.add(region_item).clicked() {
                    self.settings.region_query.clear();
                    self.settings.region_dialog_open = true;
                }
            });
    }

    fn render_download_prefs_card(&mut self, ui: &mut Ui, locale: Locale, is_busy: bool) {
        let output_dir_display = {
            let trimmed = self.config.output_dir.trim();
            if trimmed.is_empty() {
                "./downloads".to_owned()
            } else {
                trimmed.to_owned()
            }
        };
        let post_dl_label = if !self.config.decrypt_after_download {
            t(locale, "settings.after.keep_enc")
        } else if self.config.extract_to_folder {
            t(locale, "settings.after.extract")
        } else {
            t(locale, "settings.after.decrypt")
        };
        let connections_label = format!("{}", self.config.connections.clamp(1, 32));

        CardSection::new()
            .inner_margin(Margin::symmetric(0, 6))
            .show(ui, |ui| {
                let dir_item = CardItem::new(t(locale, "settings.output_folder"))
                    .summary(output_dir_display)
                    .summary_highlight(true)
                    .enabled(!is_busy);
                if ui.add(dir_item).clicked() {
                    let cur = Path::new(&self.config.output_dir);
                    let mut dlg = rfd::FileDialog::new();
                    if cur.is_dir() {
                        dlg = dlg.set_directory(cur);
                    }
                    if let Some(folder) = dlg.pick_folder() {
                        self.config.output_dir = folder.display().to_string();
                    }
                }
                let after_item = CardItem::new(t(locale, "settings.after_download"))
                    .summary(post_dl_label)
                    .summary_highlight(true)
                    .top_divider(true)
                    .enabled(!is_busy);
                if ui.add(after_item).clicked() {
                    self.settings.choice_dialog = Some(SettingsChoiceDialog::AfterDownload);
                }
                let conn_item = CardItem::new(t(locale, "settings.connections"))
                    .summary(connections_label)
                    .summary_highlight(true)
                    .top_divider(true)
                    .enabled(!is_busy);
                if ui.add(conn_item).clicked() {
                    self.settings.choice_dialog = Some(SettingsChoiceDialog::Connections);
                }
            });

        let preview = output_preview_text(
            &self.config.output_dir,
            self.config.decrypt_after_download,
            self.config.extract_to_folder,
        );
        TwoUiPreferenceCaption::new(&preview).show(ui);
    }

    fn render_integrity_card(&mut self, ui: &mut Ui, locale: Locale, is_busy: bool) {
        let busy_hint = t(locale, "settings.busy_hint");
        CardSection::new()
            .inner_margin(Margin::symmetric(0, 6))
            .show(ui, |ui| {
                let mut verify_sw = SwitchItem::new(
                    &mut self.config.verify_checksums,
                    t(locale, "settings.verify_checksum"),
                )
                .enabled(!is_busy);
                if is_busy {
                    verify_sw = verify_sw.summary(busy_hint);
                }
                verify_sw.show(ui);

                let del_enabled = !is_busy && self.config.decrypt_after_download;
                let mut del_sw = SwitchItem::new(
                    &mut self.config.delete_encrypted,
                    t(locale, "settings.delete_enc"),
                )
                .top_divider(true)
                .enabled(del_enabled);
                if is_busy {
                    del_sw = del_sw.summary(busy_hint);
                } else if !self.config.decrypt_after_download {
                    let hint = t(locale, "settings.requires_decryption");
                    del_sw = del_sw.summary(hint);
                }
                del_sw.show(ui);
            });
    }

    fn render_subpages_card(
        &mut self,
        ui: &mut Ui,
        locale: Locale,
        update_available: bool,
        update_checking: bool,
        latest_version: Option<&str>,
    ) {
        let mut overrides = Vec::new();
        if !self.config.imei.trim().is_empty() {
            overrides.push(t(locale, "settings.override.imei"));
        }
        if self.config.allow_mismatch {
            overrides.push(t(locale, "settings.override.mismatch"));
        }
        if self.config.allow_lower_binary {
            overrides.push(t(locale, "settings.override.lower_binary"));
        }
        let has_overrides = !overrides.is_empty();
        let adv_summary = if has_overrides {
            overrides.join(" · ")
        } else {
            t(locale, "settings.adv_default_summary").to_owned()
        };
        let about_summary = if update_available {
            match latest_version {
                Some(v) => tf(locale, "settings.update_available_ver", &[("version", v)]),
                None => t(locale, "device.update_available").to_owned(),
            }
        } else if update_checking {
            t(locale, "settings.update_checking").to_owned()
        } else {
            format!("v{APP_VERSION}")
        };

        CardSection::new()
            .inner_margin(Margin::symmetric(0, 6))
            .show(ui, |ui| {
                let adv_item = CardItem::new(t(locale, "nav.settings_advanced"))
                    .summary(adv_summary)
                    .summary_highlight(has_overrides);
                if ui.add(adv_item).clicked() {
                    self.settings_sub_page = SettingsSubPage::Advanced;
                }
                let about_label = t(locale, "settings.about_title");
                let mut about_item = CardItem::new(about_label)
                    .summary(about_summary)
                    .summary_highlight(update_available)
                    .top_divider(true);
                if update_available {
                    about_item = about_item.badge("N");
                }
                if ui.add(about_item).clicked() {
                    self.settings_sub_page = SettingsSubPage::About;
                    spawn_check_app_update(
                        &self.rt,
                        self.shared.clone(),
                        ui.ctx().clone(),
                        APP_VERSION.to_owned(),
                    );
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_output_preview_and_presets() {
        assert_eq!(
            output_preview_text("/tmp/out/", false, true),
            "/tmp/out/SM-S928B_XID.zip.enc4"
        );
        assert_eq!(
            output_preview_text("", true, false),
            "./downloads/SM-S928B_XID.zip"
        );
        assert_eq!(
            output_preview_text("/tmp/out", true, true),
            "/tmp/out/SM-S928B_XID/ -> BL, AP, CP, CSC (.tar.md5)"
        );
        assert_eq!(connection_preset_index(4), 0);
        assert_eq!(connection_preset_index(8), 1);
        assert_eq!(connection_preset_index(16), 2);
    }
}
