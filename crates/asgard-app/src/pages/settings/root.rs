//! Root Settings screen with theme, language, download, and update summary cards.

use std::path::Path;

use asgard_core::{APP_NAME, APP_VERSION};
use egui::{Margin, Ui};
use egui_twoui::prelude::*;

use super::SettingsChoiceDialog;
use crate::i18n::tr;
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
        let (is_busy, update_available, update_checking, latest_version) =
            match self.shared.lock() {
                Ok(g) => (
                    g.is_busy(),
                    g.app_update.update_available,
                    g.app_update.checking,
                    g.app_update.latest_version.clone(),
                ),
                Err(_) => (false, false, false, None),
            };
        let korean = self.config.is_korean();

        self.render_appearance_card(ui, korean);
        ui.add_space(12.0);
        self.render_download_prefs_card(ui, korean, is_busy);
        self.render_integrity_card(ui, korean, is_busy);
        ui.add_space(12.0);
        self.render_subpages_card(
            ui,
            korean,
            update_available,
            update_checking,
            latest_version.as_deref(),
        );
        ui.add_space(12.0);

        CardSection::new()
            .inner_margin(Margin::symmetric(0, 6))
            .show(ui, |ui| {
                let label = tr(korean, "Reset settings", "설정 초기화");
                if ui.add(CardItem::new(label).enabled(!is_busy)).clicked() {
                    self.settings.reset_dialog_open = true;
                }
            });
    }

    fn render_appearance_card(&mut self, ui: &mut Ui, korean: bool) {
        let theme_label = if self.config.follow_system {
            tr(korean, "System", "시스템")
        } else if self.config.dark_mode {
            tr(korean, "Dark", "다크")
        } else {
            tr(korean, "Light", "라이트")
        };
        let lang_label = if korean { "한국어" } else { "English" };
        let has_region = self.config.default_region_csc.is_some();
        let region_label = match self.config.default_region_csc.as_deref() {
            Some(code) => self
                .csc_db
                .find_exact(code)
                .map(|item| item.region_label())
                .unwrap_or_else(|| code.to_owned()),
            None => tr(korean, "Not set", "설정 안 됨").to_owned(),
        };

        CardSection::new()
            .inner_margin(Margin::symmetric(0, 6))
            .show(ui, |ui| {
                let theme_item = CardItem::new(tr(korean, "Theme", "테마"))
                    .summary(theme_label)
                    .summary_highlight(true);
                if ui.add(theme_item).clicked() {
                    self.settings.choice_dialog = Some(SettingsChoiceDialog::Theme);
                }
                let lang_item = CardItem::new(tr(korean, "Language", "언어"))
                    .summary(lang_label)
                    .summary_highlight(true)
                    .top_divider(true);
                if ui.add(lang_item).clicked() {
                    self.settings.choice_dialog = Some(SettingsChoiceDialog::Language);
                }
                let region_item = CardItem::new(tr(korean, "Default region", "기본 지역"))
                    .summary(region_label)
                    .summary_highlight(has_region)
                    .top_divider(true);
                if ui.add(region_item).clicked() {
                    self.settings.region_query.clear();
                    self.settings.region_dialog_open = true;
                }
            });
    }

    fn render_download_prefs_card(&mut self, ui: &mut Ui, korean: bool, is_busy: bool) {
        let output_dir_display = {
            let trimmed = self.config.output_dir.trim();
            if trimmed.is_empty() {
                "./downloads".to_owned()
            } else {
                trimmed.to_owned()
            }
        };
        let post_dl_label = if !self.config.decrypt_after_download {
            tr(korean, "Keep encrypted (.enc4)", "암호화 유지 (.enc4)")
        } else if self.config.extract_to_folder {
            tr(korean, "Extract to folder", "폴더에 압축 해제")
        } else {
            tr(korean, "Decrypt to .zip", ".zip으로 복호화")
        };
        let connections_label = format!("{}", self.config.connections.clamp(1, 32));

        CardSection::new()
            .inner_margin(Margin::symmetric(0, 6))
            .show(ui, |ui| {
                let dir_item = CardItem::new(tr(korean, "Output folder", "저장 폴더"))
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
                let after_item = CardItem::new(tr(korean, "After download", "다운로드 후"))
                    .summary(post_dl_label)
                    .summary_highlight(true)
                    .top_divider(true)
                    .enabled(!is_busy);
                if ui.add(after_item).clicked() {
                    self.settings.choice_dialog = Some(SettingsChoiceDialog::AfterDownload);
                }
                let conn_item = CardItem::new(tr(korean, "Connections", "연결 수"))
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

    fn render_integrity_card(&mut self, ui: &mut Ui, korean: bool, is_busy: bool) {
        let busy_hint = tr(
            korean,
            "Unavailable while a task is running",
            "작업 중에는 변경 불가",
        );
        CardSection::new()
            .inner_margin(Margin::symmetric(0, 6))
            .show(ui, |ui| {
                let mut verify_sw = SwitchItem::new(
                    &mut self.config.verify_checksums,
                    tr(korean, "Verify checksum", "체크섬 검증"),
                )
                .enabled(!is_busy);
                if is_busy {
                    verify_sw = verify_sw.summary(busy_hint);
                }
                verify_sw.show(ui);

                let del_enabled = !is_busy && self.config.decrypt_after_download;
                let mut del_sw = SwitchItem::new(
                    &mut self.config.delete_encrypted,
                    tr(korean, "Delete .enc4 / .enc2", ".enc4 / .enc2 삭제"),
                )
                .top_divider(true)
                .enabled(del_enabled);
                if is_busy {
                    del_sw = del_sw.summary(busy_hint);
                } else if !self.config.decrypt_after_download {
                    let hint = tr(korean, "Requires decryption", "복호화 시 활성화");
                    del_sw = del_sw.summary(hint);
                }
                del_sw.show(ui);
            });
    }

    fn render_subpages_card(
        &mut self,
        ui: &mut Ui,
        korean: bool,
        update_available: bool,
        update_checking: bool,
        latest_version: Option<&str>,
    ) {
        let mut overrides = Vec::new();
        if !self.config.imei.trim().is_empty() {
            overrides.push(tr(korean, "Custom IMEI", "IMEI 지정"));
        }
        if self.config.allow_mismatch {
            overrides.push(tr(korean, "Mismatch", "불일치 허용"));
        }
        if self.config.allow_lower_binary {
            overrides.push(tr(korean, "Lower binary", "하위 바이너리"));
        }
        let has_overrides = !overrides.is_empty();
        let adv_summary = if has_overrides {
            overrides.join(" · ")
        } else {
            tr(korean, "Device catalog, FUS, IMEI", "기기 목록, FUS, IMEI").to_owned()
        };
        let about_summary = if update_available {
            match latest_version {
                Some(v) if korean => format!("새 버전 가능 (v{v})"),
                Some(v) => format!("Update available (v{v})"),
                None => tr(korean, "Update available", "업데이트 가능").to_owned(),
            }
        } else if update_checking {
            tr(korean, "Checking for updates", "업데이트 확인 중").to_owned()
        } else {
            format!("v{APP_VERSION}")
        };

        CardSection::new()
            .inner_margin(Margin::symmetric(0, 6))
            .show(ui, |ui| {
                let adv_item = CardItem::new(tr(korean, "Advanced", "고급"))
                    .summary(adv_summary)
                    .summary_highlight(has_overrides);
                if ui.add(adv_item).clicked() {
                    self.settings_sub_page = SettingsSubPage::Advanced;
                }
                let about_label = tr(korean, "About Asgard", "Asgard 정보");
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
