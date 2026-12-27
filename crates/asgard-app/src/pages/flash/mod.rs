//! Safe firmware flashing page state, session reset, and advanced options tab.

mod bottom_bar;
mod cards;
mod header;

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use asgard_core::{
    FlashFirmwareSlots, FlashOptions, FlashSlotKind, FlashStage, default_flash_options_ini_path,
    delete_flash_options_ini, load_flash_options_ini, save_flash_options_ini,
};
use egui::{Margin, Ui};
use egui_twoui::prelude::*;

use crate::i18n::t;
use crate::motion::ambient_card_fill;
use crate::shell::AsgardApp;
use crate::state::{AppPage, FlashErrorDialogState, FlashUiState};
use crate::tasks::{push_flash_log, spawn_verify_flash_slot_md5};

/// UI state backing the Flash page, loaded firmware slots, and safety dialogs.
pub struct FlashPageState {
    pub slots: FlashFirmwareSlots,
    pub options: FlashOptions,
    pub options_unlocked: bool,
    pub tab_idx: usize,
    pub options_tap_count: u8,
    pub entry_accepted: bool,
    pub entry_dialog_open: bool,
    pub entry_return_page: usize,
    pub lockscreen_dialog_open: bool,
    pub lockscreen_dont_remind_draft: bool,
    pub options_unlock_dialog_open: bool,
    pub help_dialog_open: bool,
    pub reboot_dl_confirm_open: bool,
    pub confirm_dialog_open: bool,
    pub confirm_is_wipe: bool,
    pub confirm_opened_at: Instant,
    pub preflight_dialog_open: bool,
    pub preflight_dialog_msg: String,
    pub md5_error_dialog_open: bool,
    pub md5_error_dialog_msg: String,
    pub error_dialog_open: bool,
    pub error_dialog: FlashErrorDialogState,
    pub complete_dialog_open: bool,
    pub complete_dialog_msg: String,
    pub pending_folder_slots: Option<FlashFirmwareSlots>,
    pub csc_choice_dialog_open: bool,
    pub reset_confirm_open: bool,
    pub last_probe: Instant,
}

impl FlashPageState {
    /// Loads persisted advanced flash options if the options `.ini` file exists.
    pub fn load_initial() -> Self {
        let loaded = load_flash_options_ini(&default_flash_options_ini_path());
        let initial_probe = Instant::now()
            .checked_sub(Duration::from_secs(2))
            .unwrap_or_else(Instant::now);
        Self {
            slots: FlashFirmwareSlots::default(),
            options: loaded.unwrap_or_default(),
            options_unlocked: loaded.is_some(),
            tab_idx: 0,
            options_tap_count: 0,
            entry_accepted: false,
            entry_dialog_open: false,
            entry_return_page: AppPage::Browse.id(),
            lockscreen_dialog_open: false,
            lockscreen_dont_remind_draft: false,
            options_unlock_dialog_open: false,
            help_dialog_open: false,
            reboot_dl_confirm_open: false,
            confirm_dialog_open: false,
            confirm_is_wipe: false,
            confirm_opened_at: Instant::now(),
            preflight_dialog_open: false,
            preflight_dialog_msg: String::new(),
            md5_error_dialog_open: false,
            md5_error_dialog_msg: String::new(),
            error_dialog_open: false,
            error_dialog: FlashErrorDialogState::default(),
            complete_dialog_open: false,
            complete_dialog_msg: String::new(),
            pending_folder_slots: None,
            csc_choice_dialog_open: false,
            reset_confirm_open: false,
            last_probe: initial_probe,
        }
    }
}

pub(super) fn format_slot_added_log(slot: FlashSlotKind, path: &Path) -> String {
    let fname = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("package");
    format!("Added {}: {fname}", slot.label())
}

impl AsgardApp {
    /// Applies scanned folder slots, dispatching MD5 checks when verification is enabled.
    pub fn apply_scanned_flash_slots(&mut self, ctx: &egui::Context, scanned: FlashFirmwareSlots) {
        let pkgs = scanned.selected_packages();
        if self.flash.options.verify_md5 {
            self.flash.slots = FlashFirmwareSlots {
                folder: scanned.folder,
                home_csc_available: scanned.home_csc_available,
                csc_wipe_available: scanned.csc_wipe_available,
                csc_mode: scanned.csc_mode,
                ..Default::default()
            };
            for (slot, path) in pkgs {
                spawn_verify_flash_slot_md5(
                    &self.rt,
                    Arc::clone(&self.shared),
                    ctx.clone(),
                    slot,
                    path,
                );
            }
        } else {
            if let Ok(mut guard) = self.shared.lock() {
                for (slot, path) in &pkgs {
                    push_flash_log(&mut guard.flash.logs, format_slot_added_log(*slot, path));
                }
            }
            self.flash.slots = scanned;
        }
    }

    /// Clears selected slots, logs, dialogs, and persisted advanced options back to defaults.
    pub fn reset_flash_session(&mut self) {
        self.flash.slots = FlashFirmwareSlots::default();
        let _ = delete_flash_options_ini(&default_flash_options_ini_path());
        self.flash.options = FlashOptions::default();
        self.flash.options_unlocked = false;
        self.flash.tab_idx = 0;
        self.flash.options_tap_count = 0;
        self.flash.pending_folder_slots = None;
        self.flash.csc_choice_dialog_open = false;
        self.flash.reset_confirm_open = false;
        self.flash.confirm_dialog_open = false;
        self.flash.reboot_dl_confirm_open = false;
        self.flash.options_unlock_dialog_open = false;
        self.flash.preflight_dialog_open = false;
        self.flash.help_dialog_open = false;
        self.flash.complete_dialog_open = false;

        if let Ok(mut guard) = self.shared.lock() {
            guard.flash.session_gen = guard.flash.session_gen.wrapping_add(1);
            guard.flash.verifying_md5_slots.clear();
            guard.flash.verified_md5_paths.clear();
            guard.flash.pending_md5_results.clear();
            guard.flash.logs.clear();
            guard.flash.active_log_line = None;
            guard.flash.stage = FlashStage::Idle;
            guard.flash.current_bytes = 0;
            guard.flash.total_bytes = 0;
            guard.flash.pending_error_dialog = None;
            guard.flash.pending_complete_dialog = None;
        }
    }

    /// Renders either the main Flash tab or unlocked Options tab.
    pub fn render_flash_page(&mut self, ui: &mut Ui) {
        let (flash_snap, connected_devices, catalog) = self
            .shared
            .lock()
            .map(|g| {
                (
                    g.flash.clone(),
                    g.connected_devices.clone(),
                    g.device_catalog.clone(),
                )
            })
            .unwrap_or_default();

        if self.flash.tab_idx == 1 && self.flash.options_unlocked {
            self.render_flash_options_tab(ui, &flash_snap);
        } else {
            self.render_flash_top_pills(ui, &flash_snap, &connected_devices, &catalog);
            self.render_flash_progress_row(ui, &flash_snap, &connected_devices);
            self.render_flash_split_cards(ui, &flash_snap);
        }
        ui.add_space(76.0);
    }

    fn render_flash_options_tab(&mut self, ui: &mut Ui, flash_snap: &FlashUiState) {
        let locale = self.config.locale();
        let is_flashing = flash_snap.flashing;
        let mut master_on = self.flash.options_unlocked;
        ui.add_enabled(
            !is_flashing,
            TwoUiSwitchBar::new(&mut master_on)
                .labels(t(locale, "common.on"), t(locale, "common.off")),
        );

        if !master_on {
            let _ = delete_flash_options_ini(&default_flash_options_ini_path());
            self.flash.options = FlashOptions::default();
            self.flash.options_unlocked = false;
            self.flash.tab_idx = 0;
            self.flash.options_tap_count = 0;
            self.toast
                .show_message(ui.ctx(), t(locale, "flash.toast.defaults_restored"), 2.2);
            return;
        }

        let prev_opts = self.flash.options;
        SectionHeader::new(t(locale, "flash.options.section")).show(ui);
        CardSection::new()
            .fill(ambient_card_fill(theme_from_ui(ui).palette.surface))
            .inner_margin(Margin::symmetric(0, 4))
            .show(ui, |ui| {
                SwitchItem::new(
                    &mut self.flash.options.auto_reboot,
                    t(locale, "flash.options.auto_reboot"),
                )
                .summary(t(locale, "flash.options.auto_reboot_summary"))
                .enabled(!is_flashing)
                .show(ui);
                SwitchItem::new(
                    &mut self.flash.options.verify_md5,
                    t(locale, "flash.options.verify_md5"),
                )
                .summary(t(locale, "flash.options.verify_md5_summary"))
                .top_divider(true)
                .enabled(!is_flashing)
                .show(ui);
                SwitchItem::new(
                    &mut self.flash.options.device_info_only,
                    t(locale, "flash.options.device_info_only"),
                )
                .summary(t(locale, "flash.options.device_info_only_summary"))
                .top_divider(true)
                .enabled(!is_flashing)
                .show(ui);
            });
        if self.flash.options != prev_opts {
            let _ = save_flash_options_ini(&default_flash_options_ini_path(), &self.flash.options);
        }
    }
}
