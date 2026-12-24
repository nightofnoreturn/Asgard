//! Settings modal dialogs: radio choices, custom IMEI, default region, and reset.

use egui::{Margin, RichText, ScrollArea};
use egui_twoui::prelude::*;

use super::SettingsChoiceDialog;
use super::root::connection_preset_index;
use crate::i18n::tr;
use crate::shell::AsgardApp;
use crate::state::{AppConfig, SnackAction};
use crate::theme::sync_theme;

impl AsgardApp {
    /// Renders all active Settings modal dialogs.
    pub fn render_settings_dialogs(&mut self, ctx: &egui::Context) {
        self.render_settings_choice_dialog(ctx);
        self.render_settings_imei_dialog(ctx);
        self.render_settings_region_dialog(ctx);
        self.render_settings_reset_dialog(ctx);
    }

    fn render_settings_choice_dialog(&mut self, ctx: &egui::Context) {
        let Some(kind) = self.settings.choice_dialog else {
            return;
        };
        let korean = self.config.is_korean();
        let (title, options, current_idx) = match kind {
            SettingsChoiceDialog::Theme => (
                tr(korean, "Theme", "테마"),
                vec![
                    tr(korean, "System", "시스템"),
                    tr(korean, "Light", "라이트"),
                    tr(korean, "Dark", "다크"),
                ],
                if self.config.follow_system {
                    0
                } else if self.config.dark_mode {
                    2
                } else {
                    1
                },
            ),
            SettingsChoiceDialog::Language => (
                tr(korean, "Language", "언어"),
                vec!["English", "한국어"],
                usize::from(korean),
            ),
            SettingsChoiceDialog::AfterDownload => (
                tr(korean, "After download", "다운로드 후"),
                vec![
                    tr(korean, "Extract to folder", "폴더에 압축 해제"),
                    tr(korean, "Decrypt to .zip", ".zip으로 복호화"),
                    tr(korean, "Keep encrypted (.enc4)", "암호화 유지 (.enc4)"),
                ],
                if !self.config.decrypt_after_download {
                    2
                } else if self.config.extract_to_folder {
                    0
                } else {
                    1
                },
            ),
            SettingsChoiceDialog::Connections => (
                tr(korean, "Connections", "연결 수"),
                vec!["4", "8", "16"],
                connection_preset_index(self.config.connections),
            ),
        };

        let mut open = true;
        let mut picked = None;
        TwoUiDialog::new("asgard_settings_choice_dialog", title)
            .width(360.0)
            .action(DialogAction::cancel(tr(korean, "Cancel", "취소")))
            .show(ctx, &mut open, |ui| {
                for (idx, opt) in options.iter().enumerate() {
                    let radio = RadioItem::new(current_idx == idx, *opt).top_divider(idx > 0);
                    if ui.add(radio).clicked() {
                        picked = Some(idx);
                    }
                }
            });

        if let Some(idx) = picked {
            self.apply_settings_choice(ctx, kind, idx);
            open = false;
        }
        if !open {
            self.settings.choice_dialog = None;
        }
    }

    fn apply_settings_choice(
        &mut self,
        ctx: &egui::Context,
        kind: SettingsChoiceDialog,
        idx: usize,
    ) {
        match kind {
            SettingsChoiceDialog::Theme => {
                match idx {
                    0 => {
                        self.config.follow_system = true;
                        if let Some(os_mode) = detect_system_mode(ctx, true) {
                            self.config.dark_mode = os_mode.is_dark();
                        } else if let Some(sys_t) = ctx.system_theme() {
                            self.config.dark_mode = matches!(sys_t, egui::Theme::Dark);
                        }
                    }
                    1 => {
                        self.config.follow_system = false;
                        self.config.dark_mode = false;
                    }
                    _ => {
                        self.config.follow_system = false;
                        self.config.dark_mode = true;
                    }
                }
                sync_theme(ctx, &self.config);
            }
            SettingsChoiceDialog::Language => self.config.history_lang_idx = idx,
            SettingsChoiceDialog::AfterDownload => match idx {
                0 => {
                    self.config.decrypt_after_download = true;
                    self.config.extract_to_folder = true;
                }
                1 => {
                    self.config.decrypt_after_download = true;
                    self.config.extract_to_folder = false;
                }
                _ => {
                    self.config.decrypt_after_download = false;
                    self.config.extract_to_folder = false;
                }
            },
            SettingsChoiceDialog::Connections => self.config.connections = [4, 8, 16][idx],
        }
    }

    fn render_settings_imei_dialog(&mut self, ctx: &egui::Context) {
        if !self.settings.imei_dialog_open {
            return;
        }
        let korean = self.config.is_korean();
        let mut submitted = false;
        let draft = &mut self.settings.imei_draft;
        let title = tr(korean, "Custom IMEI", "사용자 지정 IMEI");
        let action = TwoUiDialog::new("asgard_settings_imei_dialog", title)
            .width(380.0)
            .action(DialogAction::cancel(tr(korean, "Cancel", "취소")))
            .action(DialogAction::primary(tr(korean, "Save", "저장")))
            .show(ctx, &mut self.settings.imei_dialog_open, |ui| {
                let placeholder = tr(korean, "Auto (leave empty)", "자동 (비워 두기)");
                let resp = TwoUiTextField::new("asgard_settings_imei_tf", draft)
                    .placeholder(placeholder)
                    .clearable(true)
                    .show(ui);
                if resp.submitted {
                    submitted = true;
                }
            });

        if action == Some(1) || submitted {
            self.config.imei = self.settings.imei_draft.trim().to_owned();
            self.settings.imei_dialog_open = false;
        }
    }

    fn render_settings_region_dialog(&mut self, ctx: &egui::Context) {
        if !self.settings.region_dialog_open {
            return;
        }
        let p = &theme_from_ctx(ctx).palette;
        let has_default = self.config.default_region_csc.is_some();
        let korean = self.config.is_korean();
        let mut picked_code = None;

        let title = tr(korean, "Default region", "기본 지역");
        let mut dlg = TwoUiDialog::new("asgard_settings_default_region_dialog", title).width(440.0);
        if has_default {
            dlg = dlg
                .action(DialogAction::destructive(tr(korean, "Clear", "지우기")))
                .action(DialogAction::cancel(tr(korean, "Close", "닫기")));
        } else {
            dlg = dlg.action(DialogAction::cancel(tr(korean, "Close", "닫기")));
        }

        let query = &mut self.settings.region_query;
        let csc_db = &self.csc_db;
        let action = dlg.show(ctx, &mut self.settings.region_dialog_open, |ui| {
            let _ = TwoUiSearchBar::new(query)
                .hint(tr(korean, "Search", "검색"))
                .show(ui);
            ui.add_space(8.0);
            let ordered = csc_db.search(query);
            ScrollArea::vertical()
                .id_salt("asgard_settings_region_scroll")
                .max_height(300.0)
                .show(ui, |ui| {
                    if ordered.is_empty() {
                        let empty = tr(korean, "No results", "검색 결과 없음");
                        ui.label(
                            RichText::new(empty)
                                .font(font_id(ui, 14.0, TwoUiFontWeight::Medium))
                                .color(p.text_muted),
                        );
                        return;
                    }
                    CardSection::new()
                        .fill(p.surface_container)
                        .inner_margin(Margin::symmetric(0, 4))
                        .show(ui, |ui| {
                            for (idx, item) in ordered.iter().enumerate() {
                                let mut row =
                                    CardItem::new(item.region_label()).top_divider(idx > 0);
                                if let Some(carriers) = item.carrier_summary() {
                                    row = row.summary(carriers);
                                }
                                if ui.add(row).clicked() {
                                    picked_code = Some(item.code.clone());
                                }
                            }
                        });
                });
        });

        if has_default && action == Some(0) {
            self.config.default_region_csc = None;
            self.config.dont_ask_default_region = false;
        } else if let Some(code) = picked_code {
            self.config.default_region_csc = Some(code);
            self.settings.region_dialog_open = false;
        }
    }

    fn render_settings_reset_dialog(&mut self, ctx: &egui::Context) {
        let korean = self.config.is_korean();
        let title = tr(korean, "Reset settings?", "설정 초기화?");
        let body = tr(
            korean,
            "Restore theme, language, download folder, and FUS defaults?",
            "테마, 언어, 다운로드 폴더 및 FUS 기본값을 복원합니다.",
        );
        if TwoUiDialog::new("asgard_reset_dialog", title)
            .body(body)
            .action(DialogAction::cancel(tr(korean, "Cancel", "취소")))
            .action(DialogAction::destructive(tr(korean, "Reset", "초기화")))
            .show(ctx, &mut self.settings.reset_dialog_open, |_| {})
            == Some(1)
        {
            let prev = self.config.clone();
            self.config = AppConfig::default();
            sync_theme(ctx, &self.config);
            let done = tr(korean, "Settings reset", "설정이 초기화됨");
            let undo = tr(korean, "Undo", "실행 취소");
            self.show_snackbar_with_action(
                ctx,
                done,
                Some(undo),
                SnackAction::RestoreConfig(Box::new(prev)),
            );
        }
    }
}
