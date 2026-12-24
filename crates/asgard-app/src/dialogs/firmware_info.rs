//! Firmware Information modal showing software details, binary metadata, and update notes.

use std::sync::Arc;

use asgard_core::{BinaryFileInfo, HistoryItem};
use egui::{
    Align, Align2, Area, CornerRadius, Direction, Frame, Id, Layout, Margin, Modal, Order,
    RichText, ScrollArea, Stroke, Ui, vec2,
};
use egui_twoui::prelude::*;
use egui_twoui::tokens::dimens;

use crate::format::{extract_android_number, format_bytes, format_tile_date};
use crate::i18n::{Locale, t, update_type_label};
use crate::shell::AsgardApp;
use crate::state::FirmwareBinaryInfoState;
use crate::tasks::{BinaryInfoRequest, spawn_fetch_firmware_binary_info};

/// UI state backing the Firmware Information modal dialog.
#[derive(Debug, Default)]
pub struct FirmwareInfoState {
    pub open: bool,
    pub selected_build: Option<HistoryItem>,
    pub model: String,
    pub region: String,
    pub imei: Option<String>,
}

fn normalize_one_ui(raw: &str) -> &str {
    let trimmed = raw.trim();
    trimmed
        .strip_prefix("One UI ")
        .or_else(|| trimmed.strip_prefix("one ui "))
        .unwrap_or(trimmed)
}

fn detect_encryption_label(info: &BinaryFileInfo, locale: Locale) -> &'static str {
    let lower = info.file_name.to_ascii_lowercase();
    if lower.ends_with(".enc4") || info.v4_key.is_some() {
        t(locale, "fw_info.enc.enc4")
    } else if lower.ends_with(".enc2") {
        t(locale, "fw_info.enc.enc2")
    } else {
        t(locale, "common.none")
    }
}

fn append_software_row(ui: &mut Ui, has_rows: &mut bool, label: &str, value: &str) {
    ui.add(CardItem::new(label).summary(value).top_divider(*has_rows));
    *has_rows = true;
}

fn render_software_info_box(
    ui: &mut Ui,
    locale: Locale,
    item: &HistoryItem,
    region_code: &str,
    bin_state: &FirmwareBinaryInfoState,
    box_h: f32,
) {
    let inner_h = (box_h - 16.0).max(160.0);
    CardSection::new()
        .inner_margin(Margin::symmetric(0, 8))
        .show(ui, |ui| {
            ui.set_min_height(inner_h);
            ui.set_max_height(inner_h);
            ScrollArea::vertical()
                .id_salt("asgard_fw_info_left_scroll")
                .max_height(inner_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(ui.available_width().max(120.0));
                    render_software_rows(ui, locale, item, region_code, bin_state);
                });
        });
}

fn render_software_rows(
    ui: &mut Ui,
    locale: Locale,
    item: &HistoryItem,
    region_code: &str,
    bin_state: &FirmwareBinaryInfoState,
) {
    let decoded = item.decoded_build();
    let mut parts = item
        .firmware
        .split('/')
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let ap_build = parts.next().unwrap_or(item.build.trim());
    let csc_build = parts.next();
    let cp_baseband = parts.next();
    let mut has_rows = false;

    if let Some(oui) = item
        .one_ui_version
        .as_deref()
        .map(normalize_one_ui)
        .filter(|s| !s.is_empty())
    {
        append_software_row(ui, &mut has_rows, t(locale, "fw_info.row.one_ui"), oui);
    }
    if let Some(android) = item
        .android_version
        .as_deref()
        .and_then(extract_android_number)
    {
        append_software_row(ui, &mut has_rows, t(locale, "fw_info.row.android"), android);
    }
    if let Some(patch) = item
        .changelog
        .as_ref()
        .and_then(|c| c.sec_patch.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let label = t(locale, "fw_info.row.security_patch");
        append_software_row(ui, &mut has_rows, label, patch);
    }
    let rel_date = format_tile_date(item);
    if rel_date != "—" {
        let label = t(locale, "fw_info.row.release_date");
        append_software_row(ui, &mut has_rows, label, &rel_date);
    }
    if !ap_build.is_empty() {
        append_software_row(ui, &mut has_rows, t(locale, "fw_info.row.ap"), ap_build);
    }
    if let Some(csc_part) = csc_build {
        append_software_row(ui, &mut has_rows, t(locale, "fw_info.row.csc"), csc_part);
    }
    if let Some(cp_part) = cp_baseband {
        let label = t(locale, "fw_info.row.baseband");
        append_software_row(ui, &mut has_rows, label, cp_part);
    }
    if !region_code.is_empty() {
        let label = t(locale, "fw_info.row.region");
        append_software_row(ui, &mut has_rows, label, region_code);
    }
    if let Some(ref dec) = decoded {
        let bin = dec.bootloader_level.to_string();
        append_software_row(ui, &mut has_rows, t(locale, "fw_info.row.binary"), &bin);
        let rev = dec
            .revision
            .map(|r| r.to_string())
            .unwrap_or_else(|| dec.revision_code.to_string());
        append_software_row(ui, &mut has_rows, t(locale, "fw_info.row.revision"), &rev);
        let kind = update_type_label(dec.update_type, locale);
        let label = t(locale, "fw_info.row.update_type");
        append_software_row(ui, &mut has_rows, label, &kind);
    }
    match bin_state {
        FirmwareBinaryInfoState::Ready(info) => {
            let size = format_bytes(info.size);
            append_software_row(ui, &mut has_rows, t(locale, "fw_info.row.size"), &size);
            let enc = detect_encryption_label(info, locale);
            let label = t(locale, "fw_info.row.encryption");
            append_software_row(ui, &mut has_rows, label, enc);
        }
        FirmwareBinaryInfoState::Unavailable => {
            let na = t(locale, "common.unavailable");
            append_software_row(ui, &mut has_rows, t(locale, "fw_info.row.size"), na);
        }
        FirmwareBinaryInfoState::Loading => {}
    }
}

fn render_update_info_box(ui: &mut Ui, locale: Locale, item: &HistoryItem, box_h: f32) {
    let p = theme_from_ui(ui).palette;
    let notes = item
        .changelog
        .as_ref()
        .and_then(|c| c.notes.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let inner_h = (box_h - 28.0).max(160.0);
    CardSection::new()
        .inner_margin(Margin::symmetric(18, 14))
        .show(ui, |ui| {
            ui.set_min_height(inner_h);
            ui.set_max_height(inner_h);
            ScrollArea::vertical()
                .id_salt("asgard_fw_info_right_scroll")
                .max_height(inner_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(ui.available_width().max(120.0));
                    ui.label(
                        RichText::new(t(locale, "fw_info.update_info"))
                            .font(font_id(ui, 15.0, TwoUiFontWeight::SemiBold))
                            .color(p.text_primary),
                    );
                    ui.add_space(10.0);
                    let (text, color) = match notes {
                        Some(t) => (t, p.text_secondary),
                        None => (t(locale, "fw_info.no_update_info"), p.text_muted),
                    };
                    ui.label(
                        RichText::new(text)
                            .font(font_id(ui, 13.5, TwoUiFontWeight::Regular))
                            .color(color),
                    );
                });
        });
}

impl AsgardApp {
    pub(crate) fn open_firmware_info(&mut self, item: HistoryItem, ctx: &egui::Context) {
        let model_code = self
            .browse
            .selected_device
            .as_ref()
            .map(|d| d.model.clone())
            .unwrap_or_else(|| self.config.model.clone());
        let region_code = self
            .browse
            .selected_region
            .as_ref()
            .map(|r| r.code.clone())
            .unwrap_or_else(|| self.config.csc.clone());
        let imei = {
            let trimmed = self.config.imei.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_owned())
        };
        self.open_firmware_info_for(item, model_code, region_code, imei, ctx);
    }

    pub(crate) fn open_firmware_info_for(
        &mut self,
        item: HistoryItem,
        model_code: String,
        region_code: String,
        imei_override: Option<String>,
        ctx: &egui::Context,
    ) {
        let model_upper = model_code.trim().to_ascii_uppercase();
        let region_upper = region_code.trim().to_ascii_uppercase();
        let imei_clean = imei_override
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty());

        self.firmware_info.selected_build = Some(item.clone());
        self.firmware_info.model = model_upper.clone();
        self.firmware_info.region = region_upper.clone();
        self.firmware_info.imei = imei_clean.clone();
        self.firmware_info.open = true;

        let cache_key = format!(
            "{model_upper}|{region_upper}|{}",
            item.firmware.trim().to_ascii_uppercase()
        );
        let needs_fetch = self
            .shared
            .lock()
            .map(|g| {
                !matches!(
                    g.firmware_binary_info.get(&cache_key),
                    Some(FirmwareBinaryInfoState::Ready(_) | FirmwareBinaryInfoState::Loading)
                )
            })
            .unwrap_or(false);

        if needs_fetch {
            spawn_fetch_firmware_binary_info(
                &self.rt,
                Arc::clone(&self.shared),
                Arc::clone(&self.imei_db),
                ctx.clone(),
                BinaryInfoRequest {
                    cache_key,
                    fw: item.firmware,
                    model: model_upper,
                    csc: region_upper,
                    custom_imei: imei_clean,
                    allow_mismatch: self.config.allow_mismatch,
                },
            );
        }
    }

    pub fn render_firmware_info_modal(&mut self, ctx: &egui::Context) {
        if !self.firmware_info.open {
            return;
        }
        let Some(item) = self.firmware_info.selected_build.clone() else {
            self.firmware_info.open = false;
            return;
        };
        let (model_code, region_code) = self.resolved_modal_target();
        let cache_key = format!(
            "{}|{}|{}",
            model_code.trim().to_ascii_uppercase(),
            region_code.trim().to_ascii_uppercase(),
            item.firmware.trim().to_ascii_uppercase()
        );
        let bin_state = self
            .shared
            .lock()
            .ok()
            .and_then(|g| g.firmware_binary_info.get(&cache_key).cloned())
            .unwrap_or(FirmwareBinaryInfoState::Loading);
        let is_loading = matches!(bin_state, FirmwareBinaryInfoState::Loading);
        if is_loading {
            ctx.request_repaint();
        }

        let theme = theme_from_ctx(ctx);
        let p = &theme.palette;
        let rect = ctx.content_rect();
        let modal_w = (rect.width() - 48.0).clamp(340.0, 820.0);
        let box_h = (rect.height() - 220.0).clamp(240.0, 440.0);
        let frame = Frame::NONE
            .fill(p.round_and_bg)
            .corner_radius(CornerRadius::same(dimens::DIALOG_CORNER_RADIUS))
            .stroke(Stroke::new(0.8, p.floating_stroke))
            .shadow(elevation_shadow(ElevationTier::Lg, theme.mode.is_dark()))
            .inner_margin(Margin::symmetric(22, 20));
        let area = Area::new(Id::unique(("asgard_firmware_info_modal", "area")))
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .order(Order::Foreground);

        let locale = self.config.locale();
        let mut close_clicked = false;
        let mut download_clicked = false;
        let modal_resp = Modal::new(Id::unique("asgard_firmware_info_modal"))
            .area(area)
            .backdrop_color(p.backdrop)
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width(modal_w);
                ui.spacing_mut().item_spacing.y = 14.0;
                close_clicked = render_modal_header(ui, locale, p);
                if is_loading {
                    render_modal_spinner(ui, modal_w, box_h + 52.0);
                } else {
                    render_modal_columns(ui, locale, &item, &region_code, &bin_state, box_h);
                    ui.add_space(2.0);
                    ui.vertical_centered(|ui| {
                        let dl_btn =
                            TwoUiButton::contained_primary(t(locale, "fw_info.download"));
                        if ui.add(dl_btn).clicked() {
                            download_clicked = true;
                        }
                    });
                }
            });

        if download_clicked {
            self.start_firmware_download(
                &item,
                &model_code,
                &region_code,
                self.firmware_info.imei.clone(),
                ctx,
            );
            self.firmware_info.open = false;
        } else if close_clicked
            || modal_resp.backdrop_response.clicked()
            || ctx.input(|i| i.key_pressed(egui::Key::Escape))
        {
            self.firmware_info.open = false;
        }
    }

    fn resolved_modal_target(&self) -> (String, String) {
        let model = if !self.firmware_info.model.trim().is_empty() {
            self.firmware_info.model.clone()
        } else {
            self.browse
                .selected_device
                .as_ref()
                .map(|d| d.model.clone())
                .unwrap_or_else(|| self.config.model.clone())
        };
        let region = if !self.firmware_info.region.trim().is_empty() {
            self.firmware_info.region.clone()
        } else {
            self.browse
                .selected_region
                .as_ref()
                .map(|r| r.code.clone())
                .unwrap_or_else(|| self.config.csc.clone())
        };
        (model, region)
    }
}

fn render_modal_header(ui: &mut Ui, locale: Locale, p: &TwoUiPalette) -> bool {
    let mut close_clicked = false;
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), 36.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.label(
                RichText::new(t(locale, "fw_info.title"))
                    .font(font_id(ui, 19.0, TwoUiFontWeight::SemiBold))
                    .color(p.text_primary),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add(
                        TwoUiIconButton::new(TwoUiIcon::Close)
                            .size(34.0)
                            .icon_size(16.0)
                            .tint(p.text_primary)
                            .tooltip(t(locale, "common.close")),
                    )
                    .clicked()
                {
                    close_clicked = true;
                }
            });
        },
    );
    close_clicked
}

fn render_modal_spinner(ui: &mut Ui, width: f32, height: f32) {
    ui.allocate_ui_with_layout(
        vec2(width, height),
        Layout::centered_and_justified(Direction::TopDown),
        |ui| {
            ui.add(TwoUiSpinner::indeterminate(SpinnerSize::Large));
        },
    );
}

fn render_modal_columns(
    ui: &mut Ui,
    locale: Locale,
    item: &HistoryItem,
    region_code: &str,
    bin_state: &FirmwareBinaryInfoState,
    box_h: f32,
) {
    let avail_w = ui.available_width().max(260.0);
    if avail_w >= 540.0 {
        let gap = 14.0;
        let left_w = ((avail_w - gap) * 0.46).floor();
        let right_w = (avail_w - gap - left_w).max(200.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            ui.allocate_ui_with_layout(vec2(left_w, box_h), Layout::top_down(Align::LEFT), |ui| {
                ui.set_width(left_w);
                render_software_info_box(ui, locale, item, region_code, bin_state, box_h);
            });
            ui.allocate_ui_with_layout(vec2(right_w, box_h), Layout::top_down(Align::LEFT), |ui| {
                ui.set_width(right_w);
                render_update_info_box(ui, locale, item, box_h);
            });
        });
    } else {
        let half_h = (box_h * 0.65).max(180.0);
        render_software_info_box(ui, locale, item, region_code, bin_state, half_h);
        render_update_info_box(ui, locale, item, half_h);
    }
}
