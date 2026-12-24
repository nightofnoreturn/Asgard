//! Safety, confirmation, help, CSC choice, and status dialogs for firmware flashing.

mod countdown;

use std::sync::Arc;

use asgard_core::{
    ConnectedSamsungDevice, FlashCscMode, default_flash_options_ini_path, save_flash_options_ini,
};
use egui::{RichText, ScrollArea};
use egui_twoui::prelude::*;

use crate::shell::AsgardApp;
use crate::state::AppPage;
use crate::tasks::{spawn_flash_execution, spawn_reboot_to_download_mode};
use countdown::show_wipe_flash_countdown_dialog;

const HELP_ITEMS: [(&str, &str); 5] = [
    (
        "How to flash",
        "1. Download official firmware for your exact model and CSC \
         (an unbranded region CSC is recommended).\n\
         2. Use the Download button to reboot into Download mode.\n\
         3. Load BL, AP, CP, and CSC packages (or select the extracted folder).\n\
         4. Press the Flash icon button at the bottom right and keep USB connected until done.",
    ),
    (
        "BL — Bootloader",
        "Responsible for initializing hardware and loading system partitions.",
    ),
    (
        "AP — Application Processor",
        "Contains the main Android system and core OS partition images.",
    ),
    (
        "CP — Core Processor",
        "Contains modem and baseband firmware for cellular connectivity.",
    ),
    (
        "CSC — Consumer Software Customization",
        "Applies region, carrier configuration, and country settings. \
         Choose HOME_CSC to keep user data, or regular CSC to wipe and clean install.",
    ),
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
        let entry_body = "Make sure you have downloaded the correct firmware binary for your \
                          device. Any risk from misusing this tool is your responsibility. \
                          Don't forget to back up your data.";
        if let Some(idx) =
            TwoUiSuggestiveDialog::new("asgard_flash_entry_dialog", "Before you flash", entry_body)
                .icon(TwoUiIcon::Shield)
                .width(400.0)
                .action(DialogAction::cancel("Back"))
                .action(DialogAction::primary("OK"))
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
            .unwrap_or("your device");
        let lock_body = format!(
            "Security policies on newer software versions may prevent {dev_name} \
             from entering Download mode.\n\n\
             Turn off your screen lock or switch to Maintenance mode before \
             entering Download mode."
        );
        if TwoUiDialog::new("asgard_flash_lockscreen_dialog", "Entering Download mode")
            .body(&lock_body)
            .width(400.0)
            .single_choice_option(
                &mut self.flash.lockscreen_dont_remind_draft,
                "Don't remind me again",
            )
            .action(DialogAction::primary("I understand"))
            .show(ctx, &mut self.flash.lockscreen_dialog_open, |_| {})
            .is_some()
            && self.flash.lockscreen_dont_remind_draft
        {
            self.config.dont_remind_flash_lockscreen = true;
        }

        let unlock_body = "Make sure you understand what each setting does. We are not \
                           responsible for any risk caused by the options you change. \
                           When you are done, turn the master switch off to restore safe defaults.";
        if let Some(idx) = TwoUiSuggestiveDialog::new(
            "asgard_flash_options_unlock_dialog",
            "Advanced flash options",
            unlock_body,
        )
        .icon(TwoUiIcon::ErrorFilled)
        .width(400.0)
        .action(DialogAction::cancel("Cancel"))
        .action(DialogAction::primary("OK"))
        .show(ctx, &mut self.flash.options_unlock_dialog_open)
            && idx == 1
        {
            self.flash.options_unlocked = true;
            let _ = save_flash_options_ini(&default_flash_options_ini_path(), &self.flash.options);
            self.flash.tab_idx = 1;
        }
    }

    fn render_flash_confirm_and_action_dialogs(&mut self, ctx: &egui::Context) {
        if let Some(idx) = TwoUiSuggestiveDialog::new(
            "asgard_flash_reboot_dl_dialog",
            "Reboot to Download mode?",
            "This will reboot your device into Download mode. Continue?",
        )
        .icon(TwoUiIcon::DownloadCircleOutline)
        .width(380.0)
        .action(DialogAction::cancel("Cancel"))
        .action(DialogAction::primary("OK"))
        .show(ctx, &mut self.flash.reboot_dl_confirm_open)
            && idx == 1
        {
            spawn_reboot_to_download_mode(&self.rt, Arc::clone(&self.shared), ctx.clone());
        }

        if self.flash.confirm_dialog_open {
            let launch = if self.flash.confirm_is_wipe {
                show_wipe_flash_countdown_dialog(
                    ctx,
                    &mut self.flash.confirm_dialog_open,
                    self.flash.confirm_opened_at,
                )
            } else {
                let body = "Do you want to flash now? This action cannot be canceled once \
                            started. Make sure the binaries are correct and keep the \
                            device connected.";
                TwoUiSuggestiveDialog::new("asgard_flash_confirm_dialog", "Start flashing?", body)
                    .icon(TwoUiIcon::Lightning)
                    .width(400.0)
                    .action(DialogAction::cancel("Cancel"))
                    .action(DialogAction::primary("OK"))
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

        let csc_body = "Both HOME_CSC and CSC were found in this folder.\n\n\
                        Keep data uses HOME_CSC and keeps your data intact. \
                        Clean install uses CSC and will erase all data on your device.";
        if let Some(idx) = TwoUiSuggestiveDialog::new(
            "asgard_flash_csc_choice_dialog",
            "Choose CSC package",
            csc_body,
        )
        .icon(TwoUiIcon::FolderOutline)
        .width(420.0)
        .action(DialogAction::primary("Keep data"))
        .action(DialogAction::destructive("Clean install"))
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

        let reset_body = "This will clear all loaded binaries, logs, and current flashing \
                          configuration, returning the Flash page to an empty default state.";
        if let Some(idx) =
            TwoUiSuggestiveDialog::new("asgard_flash_reset_dialog", "Reset Flash?", reset_body)
                .icon(TwoUiIcon::Refresh)
                .width(400.0)
                .action(DialogAction::cancel("Cancel"))
                .action(DialogAction::destructive("Reset"))
                .show(ctx, &mut self.flash.reset_confirm_open)
            && idx == 1
        {
            self.reset_flash_session();
            self.toast.show_message(ctx, "Flash reset", 2.0);
        }
    }

    fn render_flash_help_and_result_dialogs(&mut self, ctx: &egui::Context) {
        if self.flash.help_dialog_open {
            let p = theme_from_ctx(ctx).palette;
            let _ = TwoUiDialog::new("asgard_flash_help_dialog", "Help")
                .width(460.0)
                .action(DialogAction::primary("OK"))
                .show(ctx, &mut self.flash.help_dialog_open, |ui| {
                    ScrollArea::vertical()
                        .id_salt("asgard_flash_help_scroll")
                        .max_height(340.0)
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 8.0;
                            for (title, desc) in HELP_ITEMS {
                                ui.label(
                                    RichText::new(title)
                                        .font(font_id(ui, 14.0, TwoUiFontWeight::SemiBold))
                                        .color(p.text_primary),
                                );
                                ui.label(
                                    RichText::new(desc)
                                        .font(font_id(ui, 13.0, TwoUiFontWeight::Regular))
                                        .color(p.text_secondary),
                                );
                                ui.add_space(2.0);
                            }
                        });
                });
        }

        let preflight_body = self.flash.preflight_dialog_msg.clone();
        let _ = TwoUiDialog::new("asgard_flash_preflight_dialog", "Cannot start flash")
            .body(&preflight_body)
            .action(DialogAction::primary("OK"))
            .show(ctx, &mut self.flash.preflight_dialog_open, |_| {});

        let md5_body = self.flash.md5_error_dialog_msg.clone();
        let _ = TwoUiDialog::new("asgard_flash_md5_error_dialog", "Invalid firmware file")
            .body(&md5_body)
            .action(DialogAction::primary("OK"))
            .show(ctx, &mut self.flash.md5_error_dialog_open, |_| {});

        let err_title = if self.flash.error_dialog.title.trim().is_empty() {
            "Flash failed".to_owned()
        } else {
            self.flash.error_dialog.title.clone()
        };
        let err_body = self.flash.error_dialog.body.clone();
        let _ = TwoUiDialog::new("asgard_flash_error_dialog", &err_title)
            .body(&err_body)
            .action(DialogAction::primary("OK"))
            .show(ctx, &mut self.flash.error_dialog_open, |_| {});

        let complete_body = self.flash.complete_dialog_msg.clone();
        let _ = TwoUiSuggestiveDialog::new(
            "asgard_flash_complete_dialog",
            "Flash completed",
            &complete_body,
        )
        .icon(TwoUiIcon::CheckboxChecked)
        .width(380.0)
        .action(DialogAction::primary("OK"))
        .show(ctx, &mut self.flash.complete_dialog_open);
    }
}
