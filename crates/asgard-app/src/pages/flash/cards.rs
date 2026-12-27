//! Split terminal log card and BL/AP/CP/CSC firmware slot picker card.

use std::sync::Arc;

use asgard_core::{FlashSlotKind, FlashStage};
use egui::{
    Align, Align2, Color32, CornerRadius, FontFamily, FontId, Frame, Layout, Margin, Rect,
    RichText, Sense, Stroke, StrokeKind, TextEdit, Ui, UiBuilder, pos2, vec2,
};
use egui_twoui::prelude::*;
use egui_twoui::tokens::dimens;

use super::format_slot_added_log;
use crate::i18n::{t, tf};
use crate::motion::ambient_card_fill;
use crate::shell::AsgardApp;
use crate::state::FlashUiState;
use crate::tasks::{push_flash_log, spawn_verify_flash_slot_md5};
use crate::widgets::TwoUiScrollArea;

const CLEAR_PILL_HEIGHT: f32 = 44.0;
const HEADER_ROW_HEIGHT: f32 = 28.0;
const HEADER_GAP: f32 = 12.0;
const SLOT_BTN_WIDTH: f32 = 92.0;
const SLOT_ROW_HEIGHT: f32 = 48.0;
const SLOT_ROW_GAP: f32 = 12.0;
const SPLIT_CONTENT_HEIGHT: f32 =
    HEADER_ROW_HEIGHT + HEADER_GAP + 4.0 * SLOT_ROW_HEIGHT + 3.0 * SLOT_ROW_GAP;

impl AsgardApp {
    pub(super) fn render_flash_split_cards(&mut self, ui: &mut Ui, flash_snap: &FlashUiState) {
        let avail_w = ui.available_width().max(260.0);
        if avail_w >= 640.0 {
            let gap = 16.0;
            let left_w = ((avail_w - gap) * 0.42).clamp(240.0, 380.0);
            let right_w = (avail_w - left_w - gap).max(280.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                ui.vertical(|ui| {
                    ui.set_width(left_w);
                    self.render_flash_log_card(ui, flash_snap);
                });
                ui.vertical(|ui| {
                    ui.set_width(right_w);
                    self.render_flash_binary_card(ui, flash_snap);
                });
            });
        } else {
            self.render_flash_binary_card(ui, flash_snap);
            ui.add_space(14.0);
            self.render_flash_log_card(ui, flash_snap);
        }
    }

    fn render_flash_log_card(&mut self, ui: &mut Ui, flash_snap: &FlashUiState) {
        let theme = theme_from_ui(ui);
        let p = &theme.palette;
        let can_clear =
            !flash_snap.logs.is_empty() && !flash_snap.flashing && !flash_snap.is_verifying_md5();

        CardSection::new()
            .fill(ambient_card_fill(p.surface))
            .inner_margin(Margin::symmetric(16, 14))
            .show(ui, |ui| {
                let card_w = ui.available_width();
                let (content_rect, _) =
                    ui.allocate_exact_size(vec2(card_w, SPLIT_CONTENT_HEIGHT), Sense::hover());
                let mut child = ui.new_child(
                    UiBuilder::new()
                        .max_rect(content_rect)
                        .layout(Layout::top_down(Align::LEFT)),
                );
                child.set_clip_rect(content_rect.intersect(ui.clip_rect()));

                let header_rect =
                    Rect::from_min_size(content_rect.min, vec2(card_w, HEADER_ROW_HEIGHT));
                let mut hdr = child.new_child(
                    UiBuilder::new()
                        .max_rect(header_rect)
                        .layout(Layout::left_to_right(Align::Center)),
                );
                let locale = self.config.locale();
                hdr.label(
                    RichText::new(t(locale, "flash.card.log"))
                        .font(font_id(&hdr, 15.0, TwoUiFontWeight::SemiBold))
                        .color(p.text_primary),
                );

                let term_rect = Rect::from_min_max(
                    pos2(
                        content_rect.left(),
                        content_rect.top() + HEADER_ROW_HEIGHT + HEADER_GAP,
                    ),
                    content_rect.max,
                );
                child.painter().rect(
                    term_rect,
                    CornerRadius::ZERO,
                    p.round_and_bg,
                    Stroke::new(1.0, p.divider),
                    StrokeKind::Inside,
                );

                let inner = term_rect.shrink2(vec2(10.0, 8.0));
                let mut scroll_ui = child.new_child(
                    UiBuilder::new()
                        .max_rect(inner)
                        .layout(Layout::top_down(Align::LEFT)),
                );
                scroll_ui.set_clip_rect(inner.intersect(child.clip_rect()));
                TwoUiScrollArea::vertical("asgard_flash_log_scroll")
                    .max_height(inner.height())
                    .auto_shrink([false, false])
                    .stick_to_bottom(true)
                    .fade_color(p.round_and_bg)
                    .show(&mut scroll_ui, |ui| {
                        let log_text = flash_snap.logs.join("\n");
                        let mut view: &str = &log_text;
                        ui.add(
                            TextEdit::multiline(&mut view)
                                .frame(Frame::NONE)
                                .margin(Margin::ZERO)
                                .desired_width(ui.available_width())
                                .font(FontId::new(12.0, FontFamily::Monospace))
                                .text_color(p.text_secondary),
                        );
                    });

                let clear_rect = Rect::from_min_size(
                    pos2(
                        term_rect.right() - 10.0 - CLEAR_PILL_HEIGHT,
                        term_rect.bottom() - 10.0 - CLEAR_PILL_HEIGHT,
                    ),
                    vec2(CLEAR_PILL_HEIGHT, CLEAR_PILL_HEIGHT),
                );
                if child.is_rect_visible(clear_rect) {
                    paint_frosted_surface(
                        &child,
                        clear_rect,
                        CornerRadius::same(dimens::CAPSULE_CORNER_RADIUS),
                        p.floating_projection,
                        Color32::TRANSPARENT,
                        ElevationTier::Sm,
                        theme.mode.is_dark(),
                    );
                }
                let mut clear_ui = child.new_child(
                    UiBuilder::new()
                        .max_rect(clear_rect)
                        .layout(Layout::left_to_right(Align::Center)),
                );
                let btn = TwoUiIconButton::new(TwoUiIcon::Delete)
                    .size(CLEAR_PILL_HEIGHT)
                    .icon_size(20.0)
                    .tint(p.text_primary)
                    .tooltip(t(locale, "flash.tooltip.clear_log"));
                if clear_ui.add_enabled(can_clear, btn).clicked()
                    && let Ok(mut guard) = self.shared.lock()
                {
                    guard.flash.logs.clear();
                    guard.flash.active_log_line = None;
                    if matches!(
                        guard.flash.stage,
                        FlashStage::Completed | FlashStage::Failed
                    ) {
                        guard.flash.stage = FlashStage::Idle;
                    }
                }
            });
    }

    fn render_flash_binary_card(&mut self, ui: &mut Ui, flash_snap: &FlashUiState) {
        let p = &theme_from_ui(ui).palette;
        let is_flashing = flash_snap.flashing;

        CardSection::new()
            .fill(ambient_card_fill(p.surface))
            .inner_margin(Margin::symmetric(16, 14))
            .show(ui, |ui| {
                let card_w = ui.available_width();
                let (content_rect, _) =
                    ui.allocate_exact_size(vec2(card_w, SPLIT_CONTENT_HEIGHT), Sense::hover());
                let mut child = ui.new_child(
                    UiBuilder::new()
                        .max_rect(content_rect)
                        .layout(Layout::top_down(Align::LEFT)),
                );
                child.set_clip_rect(content_rect.intersect(ui.clip_rect()));

                let header_rect =
                    Rect::from_min_size(content_rect.min, vec2(card_w, HEADER_ROW_HEIGHT));
                let mut hdr = child.new_child(
                    UiBuilder::new()
                        .max_rect(header_rect)
                        .layout(Layout::left_to_right(Align::Center)),
                );
                hdr.label(
                    RichText::new(t(self.config.locale(), "flash.card.binary"))
                        .font(font_id(&hdr, 15.0, TwoUiFontWeight::SemiBold))
                        .color(p.text_primary),
                );

                let slots = [
                    FlashSlotKind::Bl,
                    FlashSlotKind::Ap,
                    FlashSlotKind::Cp,
                    FlashSlotKind::Csc,
                ];
                for (idx, slot) in slots.into_iter().enumerate() {
                    let row_top = content_rect.top()
                        + HEADER_ROW_HEIGHT
                        + HEADER_GAP
                        + idx as f32 * (SLOT_ROW_HEIGHT + SLOT_ROW_GAP);
                    let row_rect = Rect::from_min_size(
                        pos2(content_rect.left(), row_top),
                        vec2(card_w, SLOT_ROW_HEIGHT),
                    );
                    self.render_flash_slot_row(&mut child, row_rect, slot, flash_snap, is_flashing);
                }
            });
    }

    fn render_flash_slot_row(
        &mut self,
        parent: &mut Ui,
        row_rect: Rect,
        slot: FlashSlotKind,
        flash_snap: &FlashUiState,
        is_flashing: bool,
    ) {
        let p = &theme_from_ui(parent).palette;
        let verifying = flash_snap.verifying_md5_slots.contains(&slot);
        let slot_path = self.flash.slots.slot(slot).cloned();

        let btn_rect = Rect::from_min_size(row_rect.min, vec2(SLOT_BTN_WIDTH, SLOT_ROW_HEIGHT));
        let mut btn_ui = parent.new_child(
            UiBuilder::new()
                .max_rect(btn_rect)
                .layout(Layout::left_to_right(Align::Center)),
        );
        let locale = self.config.locale();
        let pick_btn = TwoUiButton::contained_primary(slot.label())
            .min_size(vec2(SLOT_BTN_WIDTH, SLOT_ROW_HEIGHT))
            .loading(verifying)
            .enabled(!is_flashing);
        if btn_ui.add(pick_btn).clicked()
            && !is_flashing
            && !verifying
            && let Some(file) = rfd::FileDialog::new()
                .add_filter(t(locale, "flash.filter.archive"), &["md5", "tar"])
                .pick_file()
        {
            if self.flash.options.verify_md5 {
                spawn_verify_flash_slot_md5(
                    &self.rt,
                    Arc::clone(&self.shared),
                    btn_ui.ctx().clone(),
                    slot,
                    file,
                );
            } else {
                if let Ok(mut guard) = self.shared.lock() {
                    push_flash_log(&mut guard.flash.logs, format_slot_added_log(slot, &file));
                }
                self.flash.slots.set_slot(slot, Some(file));
            }
        }

        let path_rect =
            Rect::from_min_max(pos2(btn_rect.right() + 10.0, row_rect.top()), row_rect.max);
        if parent.is_rect_visible(path_rect) {
            parent.painter().rect_filled(
                path_rect,
                CornerRadius::same(dimens::CAPSULE_CORNER_RADIUS),
                p.surface_container,
            );
        }
        let path_str = slot_path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        let text_left = path_rect.left() + 16.0;
        let close_reserve = if slot_path.is_some() { 32.0 } else { 0.0 };
        let text_right = (path_rect.right() - 12.0 - close_reserve).max(text_left + 40.0);
        let text_rect = Rect::from_min_max(
            pos2(text_left, path_rect.top()),
            pos2(text_right, path_rect.bottom()),
        );
        let mut edit_ui = parent.new_child(
            UiBuilder::new()
                .max_rect(text_rect)
                .layout(Layout::left_to_right(Align::Center)),
        );
        edit_ui.spacing_mut().interact_size.y = path_rect.height();
        edit_ui.set_clip_rect(text_rect.intersect(parent.clip_rect()));
        let mut view: &str = &path_str;
        edit_ui.add(
            TextEdit::singleline(&mut view)
                .frame(Frame::NONE)
                .margin(Margin::ZERO)
                .align(Align2::LEFT_CENTER)
                .desired_width(text_right - text_left)
                .font(font_id(&edit_ui, 13.5, TwoUiFontWeight::Regular))
                .text_color(p.text_primary)
                .hint_text(
                    RichText::new(tf(
                        locale,
                        "flash.hint.select_binary",
                        &[("slot", slot.label())],
                    ))
                    .font(font_id(&edit_ui, 13.0, TwoUiFontWeight::Regular))
                    .color(p.text_muted),
                ),
        );

        if slot_path.is_some() {
            let clear_rect = Rect::from_center_size(
                pos2(path_rect.right() - 22.0, path_rect.center().y),
                vec2(24.0, 24.0),
            );
            let mut close_ui = parent.new_child(
                UiBuilder::new()
                    .max_rect(clear_rect)
                    .layout(Layout::left_to_right(Align::Center)),
            );
            let close_btn = TwoUiIconButton::new(TwoUiIcon::Close)
                .size(24.0)
                .icon_size(12.0)
                .tint(p.text_muted)
                .tooltip(t(locale, "common.clear"));
            if close_ui
                .add_enabled(!is_flashing && !verifying, close_btn)
                .clicked()
            {
                self.flash.slots.set_slot(slot, None);
            }
        }
    }
}
