//! Connected device inspection page and USB debugging prompt dialog.

mod hero;
mod info;

use std::collections::HashMap;

use asgard_core::{
    ConnectedSamsungDevice, CscItem, DecodedBuildCode, DeviceConnectionMode,
    fallback_csc_for_model,
};
use egui::Ui;
use egui_twoui::prelude::*;

use crate::shell::AsgardApp;
use crate::state::DeviceUpdateState;

/// UI state owned by the connected device pages and dialogs.
#[derive(Default)]
pub struct ConnectedDeviceUiState {
    pub last_device_id: Option<String>,
    pub known_connected_states: HashMap<String, bool>,
    pub non_adb_dialog_open: bool,
    pub non_adb_dialog_device: Option<ConnectedSamsungDevice>,
    pub whats_new_dialog_open: bool,
    pub render_textures: HashMap<String, egui::TextureHandle>,
}

impl AsgardApp {
    pub(super) fn effective_device_csc(&self, dev: &ConnectedSamsungDevice) -> String {
        dev.csc
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_ascii_uppercase)
            .or_else(|| {
                let saved = self.config.csc.trim();
                (!saved.is_empty()).then(|| saved.to_ascii_uppercase())
            })
            .unwrap_or_else(|| fallback_csc_for_model(&dev.model).to_owned())
    }

    pub(super) fn resolve_device_csc_item(&self, dev: &ConnectedSamsungDevice) -> CscItem {
        let code = self.effective_device_csc(dev);
        self.csc_db
            .find_exact(&code)
            .cloned()
            .unwrap_or_else(|| CscItem {
                code,
                countries: Vec::new(),
                carriers: Vec::new(),
            })
    }

    /// Renders the responsive connected device overview page (splash hero + telemetry panes).
    pub fn render_connected_device_page(&mut self, ui: &mut Ui, dev: &ConnectedSamsungDevice) {
        if self.connected.last_device_id.as_deref() != Some(dev.device_id.as_str()) {
            self.connected.last_device_id = Some(dev.device_id.clone());
            self.connected.whats_new_dialog_open = false;
        }

        let (catalog_dev, update_state) = self
            .shared
            .lock()
            .ok()
            .map(|g| {
                (
                    g.device_catalog.find_by_model(&dev.model).cloned(),
                    g.device_updates
                        .get(&dev.device_id)
                        .cloned()
                        .unwrap_or_default(),
                )
            })
            .unwrap_or_else(|| (None, DeviceUpdateState::default()));

        if update_state.loading {
            ui.ctx().request_repaint();
        }
        let decoded = dev
            .firmware_build
            .as_deref()
            .and_then(DecodedBuildCode::decode);

        let avail_w = ui.available_width().max(260.0);
        if avail_w >= 640.0 {
            let gap = 20.0;
            let left_w = (avail_w * 0.36).clamp(230.0, 290.0);
            let right_w = (avail_w - left_w - gap).max(260.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                ui.vertical(|ui| {
                    ui.set_width(left_w);
                    self.render_device_splash_pane(ui, dev, catalog_dev.as_ref(), &update_state);
                });
                ui.vertical(|ui| {
                    ui.set_width(right_w);
                    self.render_connected_info_pane(ui, dev, decoded.as_ref(), &update_state);
                });
            });
        } else {
            self.render_device_splash_pane(ui, dev, catalog_dev.as_ref(), &update_state);
            ui.add_space(16.0);
            self.render_connected_info_pane(ui, dev, decoded.as_ref(), &update_state);
        }
    }

    /// Renders the modal explaining why a non-ADB device cannot open its overview page.
    pub fn render_non_adb_dialog(&mut self, ctx: &egui::Context) {
        let non_adb_body = self
            .connected
            .non_adb_dialog_device
            .as_ref()
            .map(|dev| match dev.connection_mode {
                DeviceConnectionMode::AdbUnauthorized => format!(
                    "{} is waiting for USB debugging authorization.\n\n\
                     Tap Allow on your phone's prompt, or turn on USB debugging \
                     in Developer options.",
                    dev.display_title()
                ),
                _ => format!(
                    "{} is connected using standard USB instead of USB debugging mode.\n\n\
                     Turn on USB debugging in Developer options on your phone to continue.",
                    dev.display_title()
                ),
            })
            .unwrap_or_default();
        let _ = TwoUiDialog::new("asgard_non_adb_dialog", "USB debugging required")
            .body(&non_adb_body)
            .action(DialogAction::cancel("Close"))
            .action(DialogAction::primary("OK"))
            .show(ctx, &mut self.connected.non_adb_dialog_open, |_| {});
        if !self.connected.non_adb_dialog_open {
            self.connected.non_adb_dialog_device = None;
        }
    }
}
