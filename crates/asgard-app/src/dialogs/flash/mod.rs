//! Safety, confirmation, help, CSC choice, and status dialogs for firmware flashing.

mod countdown;

use std::sync::Arc;

use asgard_core::{
    ConnectedSamsungDevice, FlashCscMode, default_flash_options_ini_path, save_flash_options_ini,
};
use egui::RichText;
use egui_twoui::prelude::*;

use crate::i18n::{t, tf};
use crate::shell::AsgardApp;
use crate::state::AppPage;
use crate::tasks::{spawn_flash_execution, spawn_reboot_to_download_mode};
use crate::widgets::TwoUiScrollArea;
use countdown::show_wipe_flash_countdown_dialog;

const HELP_ITEM_KEYS: [(&str, &str); 5] = [
    ("flash.help.how.title", "flash.help.how.desc"),
    ("flash.help.bl.title", "flash.help.bl.desc"),
    ("flash.help.ap.title", "flash.help.ap.desc"),
    ("flash.help.cp.title", "flash.help.cp.desc"),
    ("flash.help.csc.title", "flash.help.csc.desc"),
];

impl AsgardApp {
    /// Renders all Flash safety prompts, help sheet, error dialogs, and completion dialogs.
    pub fn render_flash_dialogs(
        &mut self,
        ctx: &egui::Context,
        connected_devices: &[ConnectedSamsungDevice],
    ) {
        self.render_flash_entry_and_notice_dialogs(ctx, connected_devices);
        self.render_flash_confirm_and_action_dialogs(ctx);
        self.render_flash_help_and_result_dialogs(ctx);
    }

    fn render_flash_entry_and_notice_dialogs(
        &mut self,
        ctx: &egui::Context,
        connected_devices: &[ConnectedSamsungDevice],
    ) {
        let locale = self.config.locale();
        if let Some(idx) = TwoUiSuggestiveDialog::new(
            "asgard_flash_entry_dialog",
            t(locale, "flash.dialog.entry.title"),
            t(locale, "flash.dialog.entry.body"),
        )
        .icon(TwoUiIcon::Shield)
        .width(400.0)
        .action(DialogAction::cancel(t(locale, "common.back")))
        .action(DialogAction::primary(t(locale, "common.ok")))
        .show(ctx, &mut self.flash.entry_dialog_open)
        {
            if idx == 1 {
                self.flash.entry_accepted = true;
                self.page_id = AppPage::Flash.id();
                if !self.config.dont_remind_flash_lockscreen {
                    self.flash.lockscreen_dont_remind_draft = false;
                    self.flash.lockscreen_dialog_open = true;
                }
            } else {
                self.page_id = self.flash.entry_return_page;
            }
        }

        let dev_name = connected_devices
            .first()
            .map(ConnectedSamsungDevice::display_title)
            .unwrap_or_else(|| t(locale, "common.your_device"));
        let lock_body = tf(
            locale,
            "flash.dialog.lockscreen.body",
            &[("device", dev_name)],
        );
        if TwoUiDialog::new(
            "asgard_flash_lockscreen_dialog",
            t(locale, "flash.dialog.lockscreen.title"),
        )
        .body(&lock_body)
        .width(400.0)
        .single_choice_option(
            &mut self.flash.lockscreen_dont_remind_draft,
            t(locale, "common.dont_remind_again"),
        )
        .action(DialogAction::primary(t(locale, "common.i_understand")))
        .show(ctx, &mut self.flash.lockscreen_dialog_open, |_| {})
        .is_some()
            && self.flash.lockscreen_dont_remind_draft
        {
            self.config.dont_remind_flash_lockscreen = true;
        }

        if let Some(idx) = TwoUiSuggestiveDialog::new(
            "asgard_flash_options_unlock_dialog",
            t(locale, "flash.dialog.options_unlock.title"),
            t(locale, "flash.dialog.options_unlock.body"),
        )
        .icon(TwoUiIcon::ErrorFilled)
        .width(400.0)
        .action(DialogAction::cancel(t(locale, "common.cancel")))
        .action(DialogAction::primary(t(locale, "common.ok")))
        .show(ctx, &mut self.flash.options_unlock_dialog_open)
            && idx == 1
        {
            self.flash.options_unlocked = true;
            let _ = save_flash_options_ini(&default_flash_options_ini_path(), &self.flash.options);
            self.flash.tab_idx = 1;
        }
    }

    fn render_flash_confirm_and_action_dialogs(&mut self, ctx: &egui::Context) {
        let locale = self.config.locale();
        if let Some(idx) = TwoUiSuggestiveDialog::new(
            "asgard_flash_reboot_dl_dialog",
            t(locale, "flash.dialog.reboot_dl.title"),
            t(locale, "flash.dialog.reboot_dl.body"),
        )
        .icon(TwoUiIcon::DownloadCircleOutline)
        .width(380.0)
        .action(DialogAction::cancel(t(locale, "common.cancel")))
        .action(DialogAction::primary(t(locale, "common.ok")))
        .show(ctx, &mut self.flash.reboot_dl_confirm_open)
            && idx == 1
        {
            spawn_reboot_to_download_mode(&self.rt, Arc::clone(&self.shared), ctx.clone());
        }

        if self.flash.confirm_dialog_open {
            let launch = if self.flash.confirm_is_wipe {
                show_wipe_flash_countdown_dialog(
                    ctx,
                    locale,
                    &mut self.flash.confirm_dialog_open,
                    self.flash.confirm_opened_at,
                )
            } else {
                TwoUiSuggestiveDialog::new(
                    "asgard_flash_confirm_dialog",
                    t(locale, "flash.dialog.confirm.title"),
                    t(locale, "flash.dialog.confirm.body"),
                )
                .icon(TwoUiIcon::Lightning)
                .width(400.0)
                .action(DialogAction::cancel(t(locale, "common.cancel")))
                .action(DialogAction::primary(t(locale, "common.ok")))
                .show(ctx, &mut self.flash.confirm_dialog_open)
                    == Some(1)
            };
            if launch {
                spawn_flash_execution(
                    &self.rt,
                    Arc::clone(&self.shared),
                    ctx.clone(),
                    self.flash.slots.clone(),
                    self.flash.options,
                );
            }
        }

        if let Some(idx) = TwoUiSuggestiveDialog::new(
            "asgard_flash_csc_choice_dialog",
            t(locale, "flash.dialog.csc_choice.title"),
            t(locale, "flash.dialog.csc_choice.body"),
        )
        .icon(TwoUiIcon::FolderOutline)
        .width(420.0)
        .action(DialogAction::primary(t(
            locale,
            "flash.dialog.csc_choice.keep",
        )))
        .action(DialogAction::destructive(t(
            locale,
            "flash.dialog.csc_choice.wipe",
        )))
        .show(ctx, &mut self.flash.csc_choice_dialog_open)
            && let Some(mut scanned) = self.flash.pending_folder_slots.take()
        {
            let mode = if idx == 0 {
                FlashCscMode::KeepData
            } else {
                FlashCscMode::CleanInstall
            };
            scanned.set_csc_mode(mode);
            self.apply_scanned_flash_slots(ctx, scanned);
        }
        if !self.flash.csc_choice_dialog_open {
            self.flash.pending_folder_slots = None;
        }

        if let Some(idx) = TwoUiSuggestiveDialog::new(
            "asgard_flash_reset_dialog",
            t(locale, "flash.dialog.reset.title"),
            t(locale, "flash.dialog.reset.body"),
        )
        .icon(TwoUiIcon::Refresh)
        .width(400.0)
        .action(DialogAction::cancel(t(locale, "common.cancel")))
        .action(DialogAction::destructive(t(locale, "common.reset")))
        .show(ctx, &mut self.flash.reset_confirm_open)
            && idx == 1
        {
            self.reset_flash_session();
            self.toast
                .show_message(ctx, t(locale, "flash.toast.reset"), 2.0);
        }
    }

    fn render_flash_help_and_result_dialogs(&mut self, ctx: &egui::Context) {
        let locale = self.config.locale();
        if self.flash.help_dialog_open {
            let p = theme_from_ctx(ctx).palette;
            let _ = TwoUiDialog::new("asgard_flash_help_dialog", t(locale, "common.help"))
                .width(460.0)
                .action(DialogAction::primary(t(locale, "common.ok")))
                .show(ctx, &mut self.flash.help_dialog_open, |ui| {
                    TwoUiScrollArea::vertical("asgard_flash_help_scroll")
                        .max_height(340.0)
                        .fade_color(p.floating_surface)
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 8.0;
                            for (title_key, desc_key) in HELP_ITEM_KEYS {
                                ui.label(
                                    RichText::new(t(locale, title_key))
                                        .font(font_id(ui, 14.0, TwoUiFontWeight::SemiBold))
                                        .color(p.text_primary),
                                );
                                ui.label(
                                    RichText::new(t(locale, desc_key))
                                        .font(font_id(ui, 13.0, TwoUiFontWeight::Regular))
                                        .color(p.text_secondary),
                                );
                                ui.add_space(2.0);
                            }
                        });
                });
        }

        let ok_lbl = t(locale, "common.ok");
        let preflight_body = self.flash.preflight_dialog_msg.clone();
        let _ = TwoUiDialog::new(
            "asgard_flash_preflight_dialog",
            t(locale, "flash.dialog.preflight.title"),
        )
        .body(&preflight_body)
        .action(DialogAction::primary(ok_lbl))
        .show(ctx, &mut self.flash.preflight_dialog_open, |_| {});

        let md5_body = self.flash.md5_error_dialog_msg.clone();
        let _ = TwoUiDialog::new(
            "asgard_flash_md5_error_dialog",
            t(locale, "flash.dialog.md5_error.title"),
        )
        .body(&md5_body)
        .action(DialogAction::primary(ok_lbl))
        .show(ctx, &mut self.flash.md5_error_dialog_open, |_| {});

        let err_title = if self.flash.error_dialog.title.trim().is_empty() {
            t(locale, "flash.dialog.error.title").to_owned()
        } else {
            self.flash.error_dialog.title.clone()
        };
        let err_body = self.flash.error_dialog.body.clone();
        let _ = TwoUiDialog::new("asgard_flash_error_dialog", &err_title)
            .body(&err_body)
            .action(DialogAction::primary(ok_lbl))
            .show(ctx, &mut self.flash.error_dialog_open, |_| {});

        let complete_body = self.flash.complete_dialog_msg.clone();
        let _ = TwoUiSuggestiveDialog::new(
            "asgard_flash_complete_dialog",
            t(locale, "flash.dialog.complete.title"),
            &complete_body,
        )
        .icon(TwoUiIcon::CheckboxChecked)
        .width(380.0)
        .action(DialogAction::primary(ok_lbl))
        .show(ctx, &mut self.flash.complete_dialog_open);
    }
}
