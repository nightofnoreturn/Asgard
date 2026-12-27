//! Per-frame state snapshot draining, drawer entry building, polling, and lock overlays.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use asgard_core::{
    ConnectedSamsungDevice, DeviceCatalog, DownloadModeSnapshot, FlashStage,
    default_device_cache_path, load_galaxy_cache,
};
use egui::{CornerRadius, Id, Rect, Sense, pos2, vec2};
use egui_twoui::prelude::*;
use egui_twoui::tokens::dimens;

use super::AsgardApp;
use crate::format::load_downloads_history;
use crate::i18n::{Locale, page_title, t, tf, tp};
use crate::state::{
    AppPage, CONNECTED_DEVICE_PAGE_BASE, FlashErrorDialogState, PendingMd5Result, SettingsSubPage,
    SharedUiState, SnackAction,
};
use crate::tasks::{spawn_probe_download_mode_device, spawn_scan_adb_devices};
use crate::theme::sync_theme;

/// Point-in-time snapshot extracted once per frame from `SharedUiState`.
pub(super) struct FrameSharedSnap {
    pub is_busy: bool,
    pub db_syncing: bool,
    pub app_update_checking: bool,
    pub update_checking: bool,
    pub pairing_busy: bool,
    pub connected_devices: Vec<ConnectedSamsungDevice>,
    pub device_has_update: Vec<bool>,
    pub active_download_count: usize,
    pub newly_completed: usize,
    pub pending_toast: Option<String>,
    pub flash_error_pending: Option<FlashErrorDialogState>,
    pub flash_complete_pending: Option<String>,
    pub flash_verifying_md5: bool,
    pub flash_flashing: bool,
    pub flash_stage: FlashStage,
    pub flash_device_info: Option<DownloadModeSnapshot>,
    pub pending_md5: Vec<PendingMd5Result>,
}

impl FrameSharedSnap {
    pub fn has_active_work(&self) -> bool {
        self.is_busy
            || self.db_syncing
            || self.app_update_checking
            || self.update_checking
            || self.pairing_busy
            || self.active_download_count > 0
    }
}

pub(super) fn init_shared_state(initial_locale: Locale) -> (Arc<Mutex<SharedUiState>>, bool) {
    let mut initial = SharedUiState {
        completed_downloads: load_downloads_history(),
        active_locale: initial_locale,
        ..SharedUiState::default()
    };
    initial.next_download_id = initial
        .completed_downloads
        .iter()
        .map(|r| r.id)
        .max()
        .unwrap_or(0);
    let cache_path = default_device_cache_path();
    let needs_sync = match load_galaxy_cache(&cache_path) {
        Some(cache) => {
            initial.device_catalog = DeviceCatalog::from_cache(&cache);
            initial.device_catalog_revision = 1;
            false
        }
        None => true,
    };
    (Arc::new(Mutex::new(initial)), needs_sync)
}

pub(super) fn take_frame_snapshot(shared: &Arc<Mutex<SharedUiState>>) -> FrameSharedSnap {
    match shared.lock() {
        Ok(mut g) => FrameSharedSnap {
            is_busy: g.is_busy(),
            db_syncing: g.device_db_syncing,
            app_update_checking: g.app_update.checking,
            update_checking: g.device_updates.values().any(|u| u.loading),
            pairing_busy: g.wireless_pair.pairing,
            connected_devices: g.connected_devices.clone(),
            device_has_update: g
                .connected_devices
                .iter()
                .map(|d| {
                    g.device_updates
                        .get(&d.device_id)
                        .is_some_and(|u| u.checked && u.update_available)
                })
                .collect(),
            active_download_count: g
                .active_downloads
                .iter()
                .filter(|j| !j.is_completed() && !j.canceled)
                .count(),
            newly_completed: std::mem::take(&mut g.newly_completed_count),
            pending_toast: g.pending_toast.take(),
            flash_error_pending: g.flash.pending_error_dialog.take(),
            flash_complete_pending: g.flash.pending_complete_dialog.take(),
            flash_verifying_md5: g.flash.is_verifying_md5(),
            flash_flashing: g.flash.flashing,
            flash_stage: g.flash.stage,
            flash_device_info: g.flash.device_info.clone(),
            pending_md5: std::mem::take(&mut g.flash.pending_md5_results),
        },
        Err(_) => FrameSharedSnap {
            is_busy: false,
            db_syncing: false,
            app_update_checking: false,
            update_checking: false,
            pairing_busy: false,
            connected_devices: Vec::new(),
            device_has_update: Vec::new(),
            active_download_count: 0,
            newly_completed: 0,
            pending_toast: None,
            flash_error_pending: None,
            flash_complete_pending: None,
            flash_verifying_md5: false,
            flash_flashing: false,
            flash_stage: FlashStage::Idle,
            flash_device_info: None,
            pending_md5: Vec::new(),
        },
    }
}

pub(super) fn build_drawer_entries<'a>(
    snap: &'a FrameSharedSnap,
    locale: Locale,
    dl_badge: &'a str,
) -> Vec<DrawerEntry<'a>> {
    let item = |page: AppPage| DrawerEntry::item(page.id(), page_title(page, locale), page.icon());
    let mut entries = Vec::with_capacity(snap.connected_devices.len() + 8);
    for (idx, dev) in snap.connected_devices.iter().enumerate() {
        let id = CONNECTED_DEVICE_PAGE_BASE + idx;
        let has_update = snap.device_has_update.get(idx).copied().unwrap_or(false);
        let entry = if has_update {
            DrawerEntry::with_badge(
                id,
                dev.display_title(),
                TwoUiIcon::DeviceOutline,
                t(locale, "nav.update_badge"),
            )
        } else {
            DrawerEntry::item(id, dev.display_title(), TwoUiIcon::DeviceOutline)
        };
        entries.push(entry);
    }
    entries.push(item(AppPage::PairDevice));
    entries.push(DrawerEntry::DottedDivider);
    entries.push(item(AppPage::Browse));
    entries.push(if snap.active_download_count > 0 {
        DrawerEntry::with_badge(
            AppPage::Downloads.id(),
            page_title(AppPage::Downloads, locale),
            AppPage::Downloads.icon(),
            dl_badge,
        )
    } else {
        item(AppPage::Downloads)
    });
    entries.push(item(AppPage::Flash));
    entries.push(DrawerEntry::DottedDivider);
    entries.push(item(AppPage::Settings));
    entries
}

pub(super) fn paint_flash_lock_veils(
    ctx: &egui::Context,
    before_drawer: Rect,
    after_drawer: Rect,
    p: &TwoUiPalette,
) {
    let veil_col = p.round_and_bg.gamma_multiply(0.58);
    if after_drawer.left() > before_drawer.left() + 4.0 {
        let rect = Rect::from_min_max(
            before_drawer.min,
            pos2(after_drawer.left(), before_drawer.bottom()),
        );
        paint_locked_veil(
            ctx,
            Id::unique("asgard_flash_lock_drawer_panel"),
            rect,
            CornerRadius::ZERO,
            veil_col,
        );
    } else if let Some(pill_rect) =
        ctx.memory(|m| m.area_rect(Id::unique(("asgard_drawer", "twoui_compact_pill"))))
    {
        paint_locked_veil(
            ctx,
            Id::unique("asgard_flash_lock_compact_pill"),
            pill_rect,
            CornerRadius::same(dimens::CAPSULE_CORNER_RADIUS),
            veil_col,
        );
    }

    let nav_btn_rect = Rect::from_min_size(
        pos2(
            after_drawer.left() + 14.0,
            after_drawer.top() + dimens::TOOLBAR_TOP_INSET,
        ),
        vec2(44.0, dimens::TOOLBAR_ROW_HEIGHT),
    );
    paint_locked_veil(
        ctx,
        Id::unique("asgard_flash_lock_nav_btn"),
        nav_btn_rect,
        CornerRadius::same(dimens::CAPSULE_CORNER_RADIUS),
        veil_col,
    );
}

fn paint_locked_veil(
    ctx: &egui::Context,
    id: Id,
    rect: Rect,
    radius: CornerRadius,
    veil_color: egui::Color32,
) {
    if rect.width() <= 1.0 || rect.height() <= 1.0 {
        return;
    }
    egui::Area::new(id)
        .fixed_pos(rect.min)
        .movable(false)
        .constrain(false)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            let (r, _) = ui.allocate_exact_size(rect.size(), Sense::click_and_drag());
            ui.painter().rect_filled(r, radius, veil_color);
        });
}

impl AsgardApp {
    pub(super) fn apply_frame_events(&mut self, ctx: &egui::Context, snap: &FrameSharedSnap) {
        let locale = self.config.locale();
        if let Some(ref msg) = snap.pending_toast {
            self.toast.show_message(ctx, msg.clone(), 2.4);
        }
        if snap.flash_flashing {
            if ctx.input(|i| i.viewport().close_requested()) {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.toast
                    .show_message(ctx, t(locale, "shell.close_guard_flashing"), 2.4);
            }
            self.page_id = AppPage::Flash.id();
            self.flash.entry_accepted = true;
            self.flash.tab_idx = 0;
            self.flash.help_dialog_open = false;
            self.flash.reset_confirm_open = false;
            self.flash.reboot_dl_confirm_open = false;
            self.flash.csc_choice_dialog_open = false;
        }
        for (slot, path, res) in &snap.pending_md5 {
            match res {
                Ok(()) => self.flash.slots.set_slot(*slot, Some(path.clone())),
                Err(err) => {
                    self.flash.slots.set_slot(*slot, None);
                    self.flash.md5_error_dialog_msg = err.clone();
                    self.flash.md5_error_dialog_open = true;
                }
            }
        }
        if snap.newly_completed > 0 {
            let msg = tp(
                locale,
                "downloads.toast.completed",
                snap.newly_completed as u64,
                &[],
            );
            self.toast.show_message(ctx, msg, 2.8);
        }
        if let Some(ref err_dlg) = snap.flash_error_pending {
            self.flash.error_dialog = err_dlg.clone();
            self.flash.error_dialog_open = true;
        }
        if let Some(ref done_msg) = snap.flash_complete_pending {
            self.flash.complete_dialog_msg = done_msg.clone();
            self.flash.complete_dialog_open = true;
        }

        let newly_notifiable = if snap.flash_flashing {
            None
        } else {
            snap.connected_devices.iter().find(|d| {
                let key = d.stable_identity_key();
                match self.connected.known_connected_states.get(&key) {
                    None => true,
                    Some(&was_openable) => !was_openable && d.can_open_device_page(),
                }
            })
        };
        if let Some(dev) = newly_notifiable {
            self.show_snackbar_with_action(
                ctx,
                tf(
                    locale,
                    "shell.device_connected",
                    &[("device", dev.display_title())],
                ),
                Some(t(locale, "common.show")),
                SnackAction::ShowConnectedDevice(dev.stable_identity_key()),
            );
        }
        self.connected.known_connected_states = snap
            .connected_devices
            .iter()
            .map(|d| (d.stable_identity_key(), d.can_open_device_page()))
            .collect();
    }

    pub(super) fn poll_devices_and_flash(
        &mut self,
        ctx: &egui::Context,
        is_flash_page: bool,
        is_busy: bool,
    ) {
        if self.last_usb_scan.elapsed() >= Duration::from_secs(3) {
            self.last_usb_scan = Instant::now();
            spawn_scan_adb_devices(&self.rt, Arc::clone(&self.shared), ctx.clone());
        }
        ctx.request_repaint_after(Duration::from_secs(3));
        if is_flash_page && !is_busy && self.flash.last_probe.elapsed() >= Duration::from_secs(3) {
            self.flash.last_probe = Instant::now();
            spawn_probe_download_mode_device(&self.rt, Arc::clone(&self.shared), ctx.clone());
        }
    }

    pub(super) fn handle_drawer_page_change(
        &mut self,
        prev_page: usize,
        connected_devices: &[ConnectedSamsungDevice],
        flash_flashing: bool,
    ) {
        if self.page_id == AppPage::Flash.id()
            && prev_page != AppPage::Flash.id()
            && !self.flash.entry_accepted
        {
            self.flash.entry_return_page = prev_page;
            self.page_id = prev_page;
            self.flash.entry_dialog_open = true;
        } else if self.page_id != AppPage::Flash.id() && prev_page == AppPage::Flash.id() {
            self.flash.entry_accepted = false;
            if !flash_flashing {
                self.reset_flash_session();
            } else {
                self.flash.tab_idx = 0;
                self.flash.options_tap_count = 0;
            }
        }
        if self.page_id >= CONNECTED_DEVICE_PAGE_BASE
            && let Some(dev) = connected_devices.get(self.page_id - CONNECTED_DEVICE_PAGE_BASE)
            && !dev.can_open_device_page()
        {
            self.page_id = if prev_page >= CONNECTED_DEVICE_PAGE_BASE {
                AppPage::Browse.id()
            } else {
                prev_page
            };
            self.connected.non_adb_dialog_device = Some(dev.clone());
            self.connected.non_adb_dialog_open = true;
        }
    }

    pub(super) fn handle_snackbar_action(
        &mut self,
        ctx: &egui::Context,
        connected_devices: &[ConnectedSamsungDevice],
        flash_flashing: bool,
    ) {
        let Some(action) = self
            .snackbar
            .render(ctx, ctx.content_rect())
            .then(|| self.active_snack_action.take())
            .flatten()
        else {
            return;
        };
        match action {
            SnackAction::RestoreConfig(prev) => {
                self.config = *prev;
                sync_theme(ctx, &self.config);
                let msg = t(self.config.locale(), "common.restored");
                self.toast.show_message(ctx, msg, 1.8);
            }
            SnackAction::ShowConnectedDevice(target_key) if !flash_flashing => {
                if let Some((idx, dev)) = connected_devices.iter().enumerate().find(|(_, d)| {
                    d.stable_identity_key() == target_key || d.device_id == target_key
                }) {
                    if dev.can_open_device_page() {
                        self.page_id = CONNECTED_DEVICE_PAGE_BASE + idx;
                    } else {
                        self.connected.non_adb_dialog_device = Some(dev.clone());
                        self.connected.non_adb_dialog_open = true;
                    }
                    ctx.request_repaint();
                }
            }
            SnackAction::ShowConnectedDevice(_) => {}
        }
    }

    pub(super) fn finalize_page_transition(&mut self, _prev_page: usize, flash_flashing: bool) {
        if self.last_rendered_page_id == AppPage::Flash.id() && self.page_id != AppPage::Flash.id()
        {
            self.flash.entry_accepted = false;
            if !flash_flashing {
                self.reset_flash_session();
            } else {
                self.flash.tab_idx = 0;
                self.flash.options_tap_count = 0;
            }
        }
        if self.last_rendered_page_id == AppPage::PairDevice.id()
            && self.page_id != AppPage::PairDevice.id()
            && self
                .shared
                .lock()
                .map(|g| g.wireless_pair.qr_paired)
                .unwrap_or(false)
        {
            self.reset_pair_qr_session();
        }
        if self.last_rendered_page_id == AppPage::Settings.id()
            && self.page_id != AppPage::Settings.id()
        {
            self.settings_sub_page = SettingsSubPage::Root;
            self.settings.choice_dialog = None;
        }
        self.last_rendered_page_id = self.page_id;
    }
}
