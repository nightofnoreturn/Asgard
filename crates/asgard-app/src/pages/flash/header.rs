//! Top frosted status/action pills and naked flash progress bar row.

use asgard_core::{ConnectedSamsungDevice, DeviceCatalog, FlashFirmwareSlots, FlashStage};
use egui::{
    Align, Color32, CornerRadius, Layout, Rect, RichText, Sense, Ui, UiBuilder, pos2, vec2,
};
use egui_twoui::prelude::*;
use egui_twoui::tokens::dimens;

use crate::i18n::{Locale, connected_device_mode_label, flash_stage_label, t, tf};
use crate::shell::AsgardApp;
use crate::state::FlashUiState;

const TOP_PILL_HEIGHT: f32 = 44.0;

fn format_non_download_mode_status(dev: &ConnectedSamsungDevice, locale: Locale) -> String {
    let label = connected_device_mode_label(dev, locale);
    let en_label = dev.connection_label();
    if en_label.to_ascii_lowercase().ends_with("mode") {
        tf(locale, "flash.device_still_in_mode", &[("mode", label)])
    } else {
        tf(
            locale,
            "flash.device_still_in_mode_suffix",
            &[("mode", label)],
        )
    }
}

fn resolve_flash_device_pill(
    flash_snap: &FlashUiState,
    connected_devices: &[ConnectedSamsungDevice],
    catalog: &DeviceCatalog,
    locale: Locale,
) -> (TwoUiIcon, String) {
    if flash_snap.device_connected {
        let dl_name = connected_devices
            .iter()
            .find(|d| d.is_download_mode())
            .and_then(|d| {
                catalog
                    .find_by_model(&d.model)
                    .map(|c| c.marketing_name.clone())
            })
            .or_else(|| {
                flash_snap
                    .device_info
                    .as_ref()
                    .and_then(|i| i.model.as_deref())
                    .and_then(|m| catalog.find_by_model(m).map(|c| c.marketing_name.clone()))
            })
            .or_else(|| {
                flash_snap
                    .device_info
                    .as_ref()
                    .and_then(|i| i.model.clone())
            })
            .unwrap_or_else(|| t(locale, "common.samsung_device").to_owned());
        (TwoUiIcon::Device, dl_name)
    } else if let Some(dev) = connected_devices.first() {
        (TwoUiIcon::DeviceOutline, dev.display_title().to_owned())
    } else {
        (
            TwoUiIcon::DeviceMobileDisconnect,
            t(locale, "flash.no_device").to_owned(),
        )
    }
}

impl AsgardApp {
    pub(super) fn render_flash_top_pills(
        &mut self,
        ui: &mut Ui,
        flash_snap: &FlashUiState,
        connected_devices: &[ConnectedSamsungDevice],
        catalog: &DeviceCatalog,
    ) {
        let theme = theme_from_ui(ui);
        let dark = theme.mode.is_dark();
        let p = &theme.palette;
        let busy = flash_snap.flashing || flash_snap.is_verifying_md5();
        let locale = self.config.locale();
        let (status_icon, dev_name) =
            resolve_flash_device_pill(flash_snap, connected_devices, catalog, locale);

        ui.horizontal(|ui| {
            ui.spacing_mut().interact_size.y = TOP_PILL_HEIGHT;
            let ic_tint = if flash_snap.device_connected || !connected_devices.is_empty() {
                p.text_primary
            } else {
                p.text_muted
            };
            let dev_font = font_id(ui, 14.0, TwoUiFontWeight::SemiBold);
            let dev_galley = ui
                .painter()
                .layout_no_wrap(dev_name.clone(), dev_font, ic_tint);
            let max_dev_w = (ui.available_width() - 132.0).max(96.0);
            let pill_w = (40.0 + dev_galley.size().x + 14.0).clamp(96.0, max_dev_w);
            let (dev_rect, _) =
                ui.allocate_exact_size(vec2(pill_w, TOP_PILL_HEIGHT), Sense::hover());

            if ui.is_rect_visible(dev_rect) {
                paint_frosted_surface(
                    ui,
                    dev_rect,
                    CornerRadius::same(dimens::CAPSULE_CORNER_RADIUS),
                    p.floating_projection,
                    Color32::TRANSPARENT,
                    ElevationTier::Sm,
                    dark,
                );
                let icon_rect = Rect::from_center_size(
                    pos2(dev_rect.left() + 23.0, dev_rect.center().y),
                    vec2(18.0, 18.0),
                );
                status_icon.paint(ui, icon_rect, ic_tint);
                let clip = Rect::from_min_max(
                    pos2(dev_rect.left() + 40.0, dev_rect.top()),
                    pos2(dev_rect.right() - 14.0, dev_rect.bottom()),
                );
                let pos = pos2(clip.left(), dev_rect.center().y - dev_galley.size().y * 0.5);
                ui.painter()
                    .with_clip_rect(clip)
                    .galley(pos, dev_galley, ic_tint);
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.render_flash_action_pill(ui, flash_snap, &dev_name, busy);
            });
        });
    }

    fn render_flash_action_pill(
        &mut self,
        ui: &mut Ui,
        flash_snap: &FlashUiState,
        dev_name: &str,
        busy: bool,
    ) {
        let theme = theme_from_ui(ui);
        let p = &theme.palette;
        let (act_rect, _) = ui.allocate_exact_size(vec2(120.0, TOP_PILL_HEIGHT), Sense::hover());
        if ui.is_rect_visible(act_rect) {
            paint_frosted_surface(
                ui,
                act_rect,
                CornerRadius::same(dimens::CAPSULE_CORNER_RADIUS),
                p.floating_projection,
                Color32::TRANSPARENT,
                ElevationTier::Sm,
                theme.mode.is_dark(),
            );
        }
        let mut act_ui = ui.new_child(
            UiBuilder::new()
                .max_rect(act_rect.shrink2(vec2(4.0, 4.0)))
                .layout(Layout::left_to_right(Align::Center)),
        );
        act_ui.spacing_mut().item_spacing.x = 2.0;

        let locale = self.config.locale();
        let dl_btn = TwoUiIconButton::new(TwoUiIcon::Download)
            .size(36.0)
            .icon_size(18.0)
            .tint(p.text_primary)
            .tooltip(t(locale, "flash.tooltip.reboot_dl"));
        if act_ui
            .add_enabled(!flash_snap.rebooting_to_dl && !busy, dl_btn)
            .clicked()
        {
            if flash_snap.device_connected {
                self.toast.show_message(
                    act_ui.ctx(),
                    tf(locale, "flash.toast.already_dl", &[("device", dev_name)]),
                    2.4,
                );
            } else {
                self.flash.reboot_dl_confirm_open = true;
            }
        }

        let dir_btn = TwoUiIconButton::new(TwoUiIcon::FolderOutline)
            .size(36.0)
            .icon_size(18.0)
            .tint(p.text_primary)
            .tooltip(t(locale, "flash.tooltip.select_folder"));
        if act_ui.add_enabled(!busy, dir_btn).clicked()
            && let Some(dir) = rfd::FileDialog::new().pick_folder()
        {
            match FlashFirmwareSlots::scan_firmware_folder(&dir) {
                Ok(scanned) if scanned.can_toggle_csc_mode() => {
                    self.flash.pending_folder_slots = Some(scanned);
                    self.flash.csc_choice_dialog_open = true;
                }
                Ok(scanned) => self.apply_scanned_flash_slots(act_ui.ctx(), scanned),
                Err(err) => self.toast.show_message(act_ui.ctx(), format!("{err}"), 2.4),
            }
        }

        let reset_btn = TwoUiIconButton::new(TwoUiIcon::Refresh)
            .size(36.0)
            .icon_size(18.0)
            .tint(p.text_primary)
            .tooltip(t(locale, "common.reset"));
        if act_ui.add_enabled(!busy, reset_btn).clicked() {
            self.flash.reset_confirm_open = true;
        }
    }

    pub(super) fn render_flash_progress_row(
        &self,
        ui: &mut Ui,
        flash_snap: &FlashUiState,
        connected_devices: &[ConnectedSamsungDevice],
    ) {
        let p = &theme_from_ui(ui).palette;
        let is_flashing = flash_snap.flashing;
        ui.add_space(12.0);
        let frac = if flash_snap.stage == FlashStage::Completed {
            1.0
        } else if is_flashing && flash_snap.total_bytes > 0 {
            (flash_snap.current_bytes as f32 / flash_snap.total_bytes as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        ui.add(
            TwoUiProgressBar::determinate(frac)
                .height(7.0)
                .gradient(is_flashing),
        );
        ui.add_space(4.0);
        let locale = self.config.locale();
        ui.horizontal(|ui| {
            let status_label = if is_flashing || flash_snap.stage != FlashStage::Idle {
                flash_snap
                    .active_log_line
                    .as_deref()
                    .unwrap_or_else(|| flash_stage_label(flash_snap.stage, locale))
            } else {
                ""
            };
            ui.label(
                RichText::new(status_label)
                    .font(font_id(ui, 13.0, TwoUiFontWeight::Medium))
                    .color(p.text_primary),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let right = if flash_snap.stage == FlashStage::Completed {
                    "100%".to_owned()
                } else if is_flashing || flash_snap.stage == FlashStage::Failed {
                    format!("{:.0}%", frac * 100.0)
                } else if flash_snap.device_connected {
                    t(locale, "common.ready").to_owned()
                } else if let Some(dev) = connected_devices.iter().find(|d| !d.is_download_mode()) {
                    format_non_download_mode_status(dev, locale)
                } else if !connected_devices.is_empty() {
                    t(locale, "common.ready").to_owned()
                } else {
                    t(locale, "flash.no_device").to_owned()
                };
                ui.label(
                    RichText::new(right)
                        .font(font_id(ui, 13.0, TwoUiFontWeight::Medium))
                        .color(p.text_muted),
                );
            });
        });
        ui.add_space(14.0);
    }
}
