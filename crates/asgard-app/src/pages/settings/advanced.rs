//! Advanced Settings sub-page for catalog refresh, FUS overrides, and custom IMEI.

use egui::{Margin, Ui};
use egui_twoui::prelude::*;

use crate::format::format_sync_age;
use crate::i18n::tr;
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
        let korean = self.config.is_korean();

        let catalog_summary = if db_syncing {
            tr(korean, "Syncing...", "동기화 중...").to_owned()
        } else if db_error.is_some() {
            tr(
                korean,
                "Sync failed — tap to retry",
                "동기화 실패 — 재시도",
            )
            .to_owned()
        } else if db_count > 0 {
            if korean {
                format!("{db_count}개 모델 · {}", format_sync_age(synced_at))
            } else {
                format!("{db_count} models · {}", format_sync_age(synced_at))
            }
        } else {
            tr(korean, "Empty — tap to sync", "비어 있음 — 동기화").to_owned()
        };

        CardSection::new()
            .inner_margin(Margin::symmetric(0, 6))
            .show(ui, |ui| {
                let item = CardItem::new(tr(korean, "Device catalog", "기기 목록"))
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
                    tr(korean, "Allow firmware mismatch", "펌웨어 불일치 허용"),
                )
                .enabled(!is_busy)
                .show(ui);
                let lower_lbl = tr(
                    korean,
                    "Allow lower binary firmware",
                    "하위 바이너리 허용",
                );
                SwitchItem::new(&mut self.config.allow_lower_binary, lower_lbl)
                    .top_divider(true)
                    .enabled(!is_busy)
                    .show(ui);
            });

        let override_note = if korean {
            "불일치 또는 하위 바이너리를 켜면 이전 빌드를 선택할 수 있습니다.\n\
             하위 부트로더 바이너리 플래시는 기기에서 거부됩니다."
        } else {
            "Enabling mismatch or lower binary unlocks older or mismatched builds \
             from FUS. Flashing a lower bootloader binary will be rejected by \
             the device."
        };
        TwoUiPreferenceCaption::new(override_note).show(ui);

        let imei_empty = self.config.imei.trim().is_empty();
        let imei_display = if imei_empty {
            tr(korean, "Auto", "자동").to_owned()
        } else {
            self.config.imei.trim().to_owned()
        };
        CardSection::new()
            .inner_margin(Margin::symmetric(0, 6))
            .show(ui, |ui| {
                let item = CardItem::new(tr(korean, "Custom IMEI", "사용자 지정 IMEI"))
                    .summary(imei_display)
                    .summary_highlight(!imei_empty)
                    .enabled(!is_busy);
                if ui.add(item).clicked() {
                    self.settings.imei_draft = self.config.imei.clone();
                    self.settings.imei_dialog_open = true;
                }
            });
        let imei_note = tr(
            korean,
            "Leave empty to use built-in TAC lookup automatically.",
            "비워 두면 내장 TAC 조회를 자동으로 사용합니다.",
        );
        TwoUiPreferenceCaption::new(imei_note).show(ui);
    }
}
