//! Selected device firmware build grid, floating region pill, and lower-binary dialog.

use asgard_core::{
    ConnectedSamsungDevice, CscItem, DecodedBuildCode, FirmwareUpdateType, GalaxyDevice,
    HistoryItem, HistoryResult,
};
use egui::{
    Align2, Area, CornerRadius, CursorIcon, Id, Order, Rect, RichText, Sense, Stroke, StrokeKind,
    Ui, pos2, vec2,
};
use egui_twoui::feedback::{interaction_factors, paint_state_overlay, recoil_rect};
use egui_twoui::prelude::*;
use egui_twoui::tokens::dimens;

use crate::format::{format_firmware_tile_title, format_tile_date};
use crate::i18n::{Locale, t, tf};
use crate::pages::browse::browse_back_header;
use crate::shell::AsgardApp;
use crate::widgets::RADIUS_SUBSURFACE;

pub(super) struct BuildsViewData<'a> {
    pub(super) dev: &'a GalaxyDevice,
    pub(super) region: &'a CscItem,
    pub(super) builds_opt: Option<&'a HistoryResult>,
    pub(super) connected_devices: &'a [ConnectedSamsungDevice],
}

enum ClickedCard {
    OpenInfo(HistoryItem),
    ConfirmLocked(HistoryItem),
}

struct TileStyleContext<'a> {
    tile_w: f32,
    global_idx: usize,
    installed_build: Option<&'a str>,
    installed_bit: Option<u8>,
    allow_lower_binary: bool,
}

fn installed_build_for_model(connected: &[ConnectedSamsungDevice], model: &str) -> Option<String> {
    connected
        .iter()
        .find(|d| d.model.eq_ignore_ascii_case(model))
        .and_then(|d| d.firmware_build.as_ref())
        .map(|fw| {
            fw.split('/')
                .next()
                .unwrap_or(fw)
                .trim()
                .to_ascii_uppercase()
        })
        .filter(|s| !s.is_empty())
}

impl AsgardApp {
    pub(super) fn render_selected_device_grid(&mut self, ui: &mut Ui, data: BuildsViewData<'_>) {
        let locale = self.config.locale();
        let connected_match = data
            .connected_devices
            .iter()
            .find(|c| c.model.eq_ignore_ascii_case(&data.dev.model));
        let installed_build = installed_build_for_model(data.connected_devices, &data.dev.model);
        let installed_bit = installed_build
            .as_deref()
            .and_then(DecodedBuildCode::decode)
            .map(|d| d.bootloader_level);

        let title = data.dev.display_label();
        let region_sub = data.region.region_label();
        if browse_back_header(ui, locale, &title, Some(&region_sub)) {
            self.browse.selected_device = None;
            self.browse.selected_region = None;
            self.firmware_info.selected_build = None;
            self.firmware_info.open = false;
            return;
        }

        ui.add_space(16.0);
        if let Some(res) = data.builds_opt {
            let clicked = render_builds_matrix(
                ui,
                locale,
                &res.items,
                installed_build.as_deref(),
                installed_bit,
                self.config.allow_lower_binary,
            );
            if let Some(action) = clicked {
                self.handle_build_card_click(action, data.dev, connected_match, ui.ctx());
            }
        }
        ui.add_space(76.0);
    }

    /// Renders the floating bottom-right globe pill button for switching regions.
    pub fn render_browse_region_fab(&mut self, ui: &mut Ui) {
        let theme = theme_from_ui(ui);
        let locale = self.config.locale();
        let size = 52.0_f32;
        let tip = t(locale, "browse.select_region");
        let mut clicked = false;

        Area::new(Id::unique("asgard_browse_region_fab"))
            .order(Order::Foreground)
            .anchor(Align2::RIGHT_BOTTOM, vec2(-32.0, -20.0))
            .pivot(Align2::RIGHT_BOTTOM)
            .show(ui.ctx(), |ui| {
                let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
                if ui.is_rect_visible(rect) {
                    let (press_t, hover_t) = interaction_factors(ui, &resp);
                    let vis_rect = recoil_rect(rect, press_t, 1.0);
                    paint_floating_capsule(
                        ui,
                        vis_rect,
                        CornerRadius::same(dimens::CAPSULE_CORNER_RADIUS),
                        theme.mode.is_dark(),
                        &theme.palette,
                    );
                    let inner = vis_rect.shrink(4.0);
                    if press_t > 0.01 {
                        ui.painter().circle_filled(
                            inner.center(),
                            inner.width() * 0.5,
                            theme.palette.press_overlay.gamma_multiply(press_t),
                        );
                    } else if hover_t > 0.01 {
                        ui.painter().circle_filled(
                            inner.center(),
                            inner.width() * 0.5,
                            theme.palette.hover_overlay.gamma_multiply(hover_t),
                        );
                    }
                    let tint = if resp.hovered() {
                        theme.palette.primary_high
                    } else {
                        theme.palette.text_primary
                    };
                    TwoUiIcon::InternetWebsite.paint(
                        ui,
                        Rect::from_center_size(inner.center(), vec2(22.0, 22.0)),
                        tint,
                    );
                }
                clicked = resp
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(tip)
                    .clicked();
            });

        if clicked && let Some(dev) = self.browse.selected_device.clone() {
            self.open_region_picker_for(dev, true);
        }
    }

    fn handle_build_card_click(
        &mut self,
        action: ClickedCard,
        dev: &GalaxyDevice,
        connected_match: Option<&ConnectedSamsungDevice>,
        ctx: &egui::Context,
    ) {
        match action {
            ClickedCard::OpenInfo(build) => self.open_firmware_info(build, ctx),
            ClickedCard::ConfirmLocked(build) => {
                self.browse.lower_binary_device_name = connected_match
                    .map(|c| c.display_title().to_owned())
                    .unwrap_or_else(|| dev.display_label());
                self.browse.lower_binary_target = Some(build);
                self.browse.lower_binary_ack_draft = false;
                self.browse.lower_binary_dialog_open = true;
            }
        }
    }

    pub fn render_lower_binary_dialog(&mut self, ctx: &egui::Context) {
        if !self.browse.lower_binary_dialog_open {
            return;
        }
        let locale = self.config.locale();
        let body = tf(
            locale,
            "browse.lower_binary.body",
            &[("device", &self.browse.lower_binary_device_name)],
        );

        if let Some(idx) = TwoUiDialog::new(
            "asgard_lower_binary_dialog",
            t(locale, "browse.lower_binary.title"),
        )
        .body(&body)
        .width(400.0)
        .single_choice_option(
            &mut self.browse.lower_binary_ack_draft,
            t(locale, "browse.lower_binary.ack"),
        )
        .action(DialogAction::cancel(t(locale, "common.cancel")))
        .action(DialogAction::primary(t(locale, "common.ok")))
        .show(ctx, &mut self.browse.lower_binary_dialog_open, |_| {})
        {
            if idx == 1 {
                if self.browse.lower_binary_ack_draft {
                    self.config.allow_lower_binary = true;
                    if let Some(build) = self.browse.lower_binary_target.take() {
                        self.open_firmware_info(build, ctx);
                    }
                } else {
                    self.browse.lower_binary_dialog_open = true;
                }
            } else {
                self.browse.lower_binary_target = None;
            }
        } else if !self.browse.lower_binary_dialog_open {
            self.browse.lower_binary_target = None;
        }
    }
}

fn render_builds_matrix(
    ui: &mut Ui,
    locale: Locale,
    items: &[HistoryItem],
    installed_build: Option<&str>,
    installed_bit: Option<u8>,
    allow_lower_binary: bool,
) -> Option<ClickedCard> {
    let avail_w = ui.available_width().max(240.0);
    let gap = 14.0;
    let cols = (((avail_w + gap) / (148.0 + gap)).floor() as usize).clamp(2, 4);
    let tile_w = ((avail_w - gap * (cols as f32 - 1.0)) / cols as f32)
        .floor()
        .max(100.0);
    let mut clicked = None;

    for (chunk_idx, row_items) in items.chunks(cols).enumerate() {
        if chunk_idx > 0 {
            ui.add_space(16.0);
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (col_idx, item) in row_items.iter().enumerate() {
                let ctx = TileStyleContext {
                    tile_w,
                    global_idx: chunk_idx * cols + col_idx,
                    installed_build,
                    installed_bit,
                    allow_lower_binary,
                };
                if let Some(hit) = render_build_tile(ui, locale, item, &ctx) {
                    clicked = Some(hit);
                }
            }
        });
    }
    clicked
}

fn render_build_tile(
    ui: &mut Ui,
    locale: Locale,
    item: &HistoryItem,
    ctx: &TileStyleContext<'_>,
) -> Option<ClickedCard> {
    let p = theme_from_ui(ui).palette;
    let decoded = item.decoded_build();
    let is_now = ctx
        .installed_build
        .is_some_and(|cur| item.build.eq_ignore_ascii_case(cur));
    let is_lower = ctx.installed_bit.is_some_and(|cur_bit| {
        decoded
            .as_ref()
            .is_some_and(|d| d.is_downgrade_blocked(cur_bit))
    });
    let is_locked = is_lower && !ctx.allow_lower_binary;
    let is_latest = ctx.global_idx == 0;
    let type_label = match decoded.as_ref().map(|d| d.update_type) {
        Some(FirmwareUpdateType::Feature) => t(locale, "update_type.feature"),
        Some(FirmwareUpdateType::Security) => t(locale, "update_type.security"),
        _ => t(locale, "common.update"),
    };

    let mut hit = None;
    ui.vertical(|ui| {
        ui.set_width(ctx.tile_w);
        ui.spacing_mut().item_spacing.y = 0.0;

        let (tile_rect, tile_resp) =
            ui.allocate_exact_size(vec2(ctx.tile_w, ctx.tile_w), Sense::click());
        if ui.is_rect_visible(tile_rect) {
            let (press_t, hover_t) = if is_locked {
                (0.0, 0.0)
            } else {
                interaction_factors(ui, &tile_resp)
            };
            let vis_rect = recoil_rect(tile_rect, press_t, 1.0);
            let radius = CornerRadius::same(RADIUS_SUBSURFACE);
            let (fill, stroke) = if is_now {
                (p.selected_bg, Stroke::new(2.0, p.primary))
            } else if is_locked {
                (
                    p.surface.gamma_multiply(0.55),
                    Stroke::new(0.85, p.floating_stroke.gamma_multiply(0.55)),
                )
            } else if is_latest {
                (p.surface, Stroke::new(2.0, p.functional_green))
            } else {
                (p.surface, Stroke::new(0.85, p.floating_stroke))
            };
            ui.painter()
                .rect(vis_rect, radius, fill, stroke, StrokeKind::Inside);
            if !is_locked {
                paint_state_overlay(ui, vis_rect, radius, &p, hover_t, press_t);
            }
            paint_tile_center(ui, vis_rect, type_label, is_locked, &p);
        }

        if tile_resp.clicked() {
            hit = Some(if is_locked {
                ClickedCard::ConfirmLocked(item.clone())
            } else {
                ClickedCard::OpenInfo(item.clone())
            });
        }

        ui.add_space(7.0);
        let tile_title = format_firmware_tile_title(
            item.one_ui_version.as_deref(),
            item.android_version.as_deref(),
        );
        let title_col = if is_locked {
            p.text_disabled
        } else {
            p.text_primary
        };
        let date_col = if is_locked {
            p.text_disabled
        } else {
            p.text_muted
        };
        ui.horizontal(|ui| {
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(
                    RichText::new(tile_title)
                        .font(font_id(ui, 14.5, TwoUiFontWeight::SemiBold))
                        .color(title_col),
                );
                ui.label(
                    RichText::new(format_tile_date(item))
                        .font(font_id(ui, 12.5, TwoUiFontWeight::Regular))
                        .color(date_col),
                );
            });
        });
    });
    hit
}

fn paint_tile_center(ui: &Ui, vis_rect: Rect, type_label: &str, is_locked: bool, p: &TwoUiPalette) {
    let text_fg = if is_locked {
        p.text_disabled
    } else {
        p.text_primary
    };
    let type_g = ui.painter().layout_no_wrap(
        type_label.to_owned(),
        font_id(ui, 15.0, TwoUiFontWeight::SemiBold),
        text_fg,
    );
    if is_locked {
        let gap_y = 6.0;
        let icon_h = 20.0;
        let total_h = icon_h + gap_y + type_g.size().y;
        let top_y = vis_rect.center().y - total_h * 0.5;
        let lock_rect = Rect::from_center_size(
            pos2(vis_rect.center().x, top_y + icon_h * 0.5),
            vec2(icon_h, icon_h),
        );
        TwoUiIcon::Lock.paint(ui, lock_rect, p.text_disabled);
        let text_pos = pos2(
            vis_rect.center().x - type_g.size().x * 0.5,
            top_y + icon_h + gap_y,
        );
        ui.painter().galley(text_pos, type_g, text_fg);
    } else {
        ui.painter()
            .galley(vis_rect.center() - type_g.size() * 0.5, type_g, text_fg);
    }
}
