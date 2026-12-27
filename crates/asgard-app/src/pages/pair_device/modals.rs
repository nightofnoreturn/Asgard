//! Device picker, 6-digit OTP entry modal, and pairing progress overlay.

use std::sync::Arc;
use std::time::{Duration, Instant};

use asgard_core::ConnectedSamsungDevice;
use egui::{
    Align, Align2, Area, CornerRadius, FontFamily, FontId, Frame, Id, Key, Layout, Margin, Modal,
    Order, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};
use egui_twoui::prelude::*;
use egui_twoui::tokens::dimens;

use super::resolve_service_device_name;
use crate::i18n::{Locale, t};
use crate::shell::AsgardApp;
use crate::state::{PairAttemptMode, WirelessPairState};
use crate::tasks::{WirelessPairRequest, spawn_pair_wireless_device, spawn_scan_mdns_services};
use crate::widgets::{RADIUS_CONTROL, TwoUiScrollArea};

struct PairableDeviceRow {
    name: String,
    address: String,
}

fn fill_otp_digits_from(digits: &mut [Option<char>; 6], start_idx: usize, text: &str) -> usize {
    let mut idx = start_idx.min(5);
    for ch in text.chars() {
        if !ch.is_ascii_digit() {
            continue;
        }
        digits[idx] = Some(ch);
        if idx < 5 {
            idx += 1;
        } else {
            break;
        }
    }
    idx
}

fn handle_otp_input(
    ctx: &egui::Context,
    digits: &mut [Option<char>; 6],
    focus_idx: &mut usize,
) -> (bool, bool) {
    let mut submit_now = false;
    let mut cancel_now = false;
    let events = ctx.input(|i| i.events.clone());

    for ev in events {
        match ev {
            egui::Event::Paste(text) => {
                let only_digits: String = text.chars().filter(|c| c.is_ascii_digit()).collect();
                let start = if only_digits.chars().count() >= 6 {
                    0
                } else {
                    *focus_idx
                };
                *focus_idx = fill_otp_digits_from(digits, start, &only_digits);
            }
            egui::Event::Text(text) => {
                if text.chars().any(|c| c.is_ascii_digit()) {
                    *focus_idx = fill_otp_digits_from(digits, *focus_idx, &text);
                }
            }
            egui::Event::Key {
                key, pressed: true, ..
            } => match key {
                Key::Backspace => {
                    if digits[*focus_idx].is_some() {
                        digits[*focus_idx] = None;
                    } else if *focus_idx > 0 {
                        *focus_idx -= 1;
                        digits[*focus_idx] = None;
                    }
                }
                Key::Delete => digits[*focus_idx] = None,
                Key::ArrowLeft => *focus_idx = focus_idx.saturating_sub(1),
                Key::ArrowRight => *focus_idx = (*focus_idx + 1).min(5),
                Key::Enter if digits.iter().all(Option::is_some) => submit_now = true,
                Key::Escape => cancel_now = true,
                _ => {}
            },
            _ => {}
        }
    }
    (submit_now, cancel_now)
}

fn render_otp_cells(
    ui: &mut Ui,
    digits: &[Option<char>; 6],
    focus_idx: &mut usize,
    cursor_on: bool,
    p: &TwoUiPalette,
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        for (idx, digit) in digits.iter().enumerate() {
            let (box_rect, box_resp) = ui.allocate_exact_size(vec2(44.0, 56.0), Sense::click());
            if box_resp.clicked() {
                *focus_idx = idx;
            }
            let is_focused = *focus_idx == idx;
            if !ui.is_rect_visible(box_rect) {
                continue;
            }
            let fill = if is_focused {
                p.primary.gamma_multiply(0.16)
            } else {
                p.tone_on_tone
            };
            ui.painter()
                .rect_filled(box_rect, CornerRadius::same(RADIUS_CONTROL), fill);
            if is_focused {
                ui.painter().rect_stroke(
                    box_rect,
                    CornerRadius::same(RADIUS_CONTROL),
                    Stroke::new(1.5, p.primary),
                    StrokeKind::Inside,
                );
            }
            if let Some(ch) = digit {
                ui.painter().text(
                    box_rect.center(),
                    Align2::CENTER_CENTER,
                    ch.to_string(),
                    FontId::new(25.0, FontFamily::Proportional),
                    p.text_primary,
                );
            } else if is_focused && cursor_on {
                let cy = box_rect.center().y;
                ui.painter().line_segment(
                    [
                        pos2(box_rect.center().x, cy - 10.0),
                        pos2(box_rect.center().x, cy + 10.0),
                    ],
                    Stroke::new(1.8, p.primary),
                );
            }
        }
    });
}

fn render_device_list_rows(
    ui: &mut Ui,
    locale: Locale,
    rows: &[PairableDeviceRow],
    p: &TwoUiPalette,
) -> Option<(String, String)> {
    let mut chosen = None;
    CardSection::new()
        .inner_margin(Margin::symmetric(0, 12))
        .show(ui, |ui| {
            TwoUiScrollArea::vertical("asgard_pair_device_list_scroll")
                .max_height(260.0)
                .auto_shrink([false, true])
                .fade_inset_x(14.0)
                .show(ui, |ui| {
                    for (idx, row) in rows.iter().enumerate() {
                        if idx > 0 {
                            paint_divider(ui, DividerInset::FullWidth);
                        }
                        Frame::NONE
                            .inner_margin(Margin::symmetric(16, 10))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 2.0;
                                        ui.label(
                                            RichText::new(&row.name)
                                                .font(font_id(ui, 15.0, TwoUiFontWeight::SemiBold))
                                                .color(p.text_primary),
                                        );
                                        ui.label(
                                            RichText::new(&row.address)
                                                .font(font_id(ui, 12.5, TwoUiFontWeight::Regular))
                                                .color(p.text_muted),
                                        );
                                    });
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if ui
                                            .add(
                                                TwoUiButton::primary(t(locale, "common.pair"))
                                                    .min_size(vec2(76.0, 36.0)),
                                            )
                                            .clicked()
                                        {
                                            chosen = Some((row.name.clone(), row.address.clone()));
                                        }
                                    });
                                });
                            });
                    }
                });
        });
    chosen
}

fn render_pair_list_header(ui: &mut Ui, locale: Locale, p: &TwoUiPalette) -> bool {
    let mut close_clicked = false;
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), 34.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.label(
                RichText::new(t(locale, "pair.with_code"))
                    .font(font_id(ui, 18.0, TwoUiFontWeight::SemiBold))
                    .color(p.text_primary),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let btn = TwoUiIconButton::new(TwoUiIcon::Close)
                    .size(32.0)
                    .icon_size(15.0)
                    .tint(p.text_primary)
                    .tooltip(t(locale, "common.close"));
                close_clicked = ui.add(btn).clicked();
            });
        },
    );
    close_clicked
}

fn render_pair_list_empty(ui: &mut Ui, locale: Locale, p: &TwoUiPalette) {
    CardSection::new()
        .inner_margin(Margin::symmetric(20, 24))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.vertical_centered(|ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                ui.add(TwoUiSpinner::indeterminate(SpinnerSize::Small));
                ui.label(
                    RichText::new(t(locale, "pair.searching"))
                        .font(font_id(ui, 14.0, TwoUiFontWeight::Medium))
                        .color(p.text_secondary),
                );
                let hint = t(locale, "pair.searching_hint");
                ui.label(
                    RichText::new(hint)
                        .font(font_id(ui, 12.0, TwoUiFontWeight::Regular))
                        .color(p.text_muted),
                );
            });
        });
}

fn render_fullscreen_pair_loading(ctx: &egui::Context) {
    let p = &theme_from_ctx(ctx).palette;
    let full = ctx.content_rect();
    ctx.request_repaint();

    Area::new(Id::unique("asgard_pair_fullscreen_loading"))
        .fixed_pos(full.min)
        .movable(false)
        .constrain(false)
        .order(Order::Foreground)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(full.size(), Sense::click_and_drag());
            ui.painter()
                .rect_filled(rect, CornerRadius::ZERO, p.backdrop);
            let spin_rect = Rect::from_center_size(rect.center(), Vec2::splat(64.0));
            TwoUiSpinner::paint_indeterminate_at(ui, spin_rect, 8.8, p);
        });
}

impl AsgardApp {
    /// Renders active wireless pairing modals and loading overlay when visible.
    pub fn render_pair_device_modals(&mut self, ctx: &egui::Context) {
        let (wireless_pair, connected_devices) = self
            .shared
            .lock()
            .map(|g| (g.wireless_pair.clone(), g.connected_devices.clone()))
            .unwrap_or_default();

        if self.pair.device_list_open {
            self.render_pair_device_list_modal(ctx, &wireless_pair, &connected_devices);
        }
        if self.pair.otp_modal_open {
            self.render_pair_otp_modal(ctx);
        }
        if wireless_pair.pairing && wireless_pair.active_mode == PairAttemptMode::Otp {
            render_fullscreen_pair_loading(ctx);
        }
    }

    fn render_pair_device_list_modal(
        &mut self,
        ctx: &egui::Context,
        wireless_pair: &WirelessPairState,
        connected_devices: &[ConnectedSamsungDevice],
    ) {
        if self.pair.last_mdns_scan.elapsed() >= Duration::from_millis(1500) {
            self.pair.last_mdns_scan = Instant::now();
            spawn_scan_mdns_services(&self.rt, Arc::clone(&self.shared), ctx.clone());
        }
        ctx.request_repaint_after(Duration::from_millis(1500));

        let rows: Vec<PairableDeviceRow> = wireless_pair
            .mdns_services
            .iter()
            .filter(|svc| {
                svc.service_type == "_adb-tls-pairing._tcp"
                    && !svc.instance.eq_ignore_ascii_case(&self.pair.qr_service)
            })
            .map(|svc| PairableDeviceRow {
                name: resolve_service_device_name(svc, connected_devices),
                address: svc.address.clone(),
            })
            .collect();

        let theme = theme_from_ctx(ctx);
        let dark = theme.mode.is_dark();
        let p = &theme.palette;
        let slide_id = Id::unique(("asgard_pair_device_list_modal", "y"));
        let alpha_id = Id::unique(("asgard_pair_device_list_modal", "a"));
        let slide_t = animate_toggle_ctx(ctx, slide_id, true, 0.25, ease_sine_out_80);
        let alpha_t = animate_toggle_ctx(ctx, alpha_id, true, 0.15, ease_sine_out_80);
        let tier = if alpha_t > 0.3 {
            ElevationTier::Lg
        } else {
            ElevationTier::Zero
        };
        let area = Area::new(Id::unique(("asgard_pair_device_list_modal", "area")))
            .anchor(Align2::CENTER_CENTER, vec2(0.0, (1.0 - slide_t) * 14.0))
            .order(Order::Foreground);
        let modal_w = (ctx.content_rect().width() - 48.0).clamp(300.0, 420.0);
        let mut close_clicked = false;
        let mut chosen_target = None;

        let locale = self.config.locale();
        let modal_resp = Modal::new(Id::unique("asgard_pair_device_list_modal"))
            .area(area)
            .backdrop_color(p.backdrop.gamma_multiply(alpha_t))
            .frame(Frame::NONE)
            .show(ctx, |ui| {
                show_frosted_frame(
                    ui,
                    CornerRadius::same(dimens::DIALOG_CORNER_RADIUS),
                    p.floating_surface.gamma_multiply(alpha_t),
                    Margin::symmetric(20, 20),
                    tier,
                    dark,
                    |ui| {
                        ui.multiply_opacity(alpha_t);
                        ui.set_width(modal_w);
                        ui.spacing_mut().item_spacing.y = 12.0;
                        close_clicked = render_pair_list_header(ui, locale, p);
                        if rows.is_empty() {
                            render_pair_list_empty(ui, locale, p);
                        } else {
                            chosen_target = render_device_list_rows(ui, locale, &rows, p);
                        }
                    },
                );
            });

        if let Some(target) = chosen_target {
            self.pair.device_list_open = false;
            self.pair.otp_target = Some(target);
            self.pair.otp_digits = [None; 6];
            self.pair.otp_focus_idx = 0;
            self.pair.otp_modal_open = true;
        } else if close_clicked
            || modal_resp.backdrop_response.clicked()
            || ctx.input(|i| i.key_pressed(Key::Escape))
        {
            self.pair.device_list_open = false;
        }
        if !self.pair.device_list_open {
            ctx.animate_bool_with_time(slide_id, false, 0.0);
            ctx.animate_bool_with_time(alpha_id, false, 0.0);
        }
    }

    fn render_pair_otp_modal(&mut self, ctx: &egui::Context) {
        let Some((target_name, target_addr)) = self.pair.otp_target.clone() else {
            self.pair.otp_modal_open = false;
            return;
        };
        let (mut submit_now, mut cancel_now) =
            handle_otp_input(ctx, &mut self.pair.otp_digits, &mut self.pair.otp_focus_idx);
        let all_filled = self.pair.otp_digits.iter().all(Option::is_some);
        if self.pair.otp_digits[self.pair.otp_focus_idx].is_none() {
            ctx.request_repaint_after(Duration::from_millis(450));
        }

        let theme = theme_from_ctx(ctx);
        let dark = theme.mode.is_dark();
        let p = &theme.palette;
        let slide_id = Id::unique(("asgard_pair_otp_modal", "y"));
        let alpha_id = Id::unique(("asgard_pair_otp_modal", "a"));
        let slide_t = animate_toggle_ctx(ctx, slide_id, true, 0.25, ease_sine_out_80);
        let alpha_t = animate_toggle_ctx(ctx, alpha_id, true, 0.15, ease_sine_out_80);
        let tier = if alpha_t > 0.3 {
            ElevationTier::Lg
        } else {
            ElevationTier::Zero
        };
        let area = Area::new(Id::unique(("asgard_pair_otp_modal", "area")))
            .anchor(Align2::CENTER_CENTER, vec2(0.0, (1.0 - slide_t) * 14.0))
            .order(Order::Foreground);
        let cursor_on = ((ctx.input(|i| i.time) * 2.0) as u64).is_multiple_of(2);

        let locale = self.config.locale();
        let modal_resp = Modal::new(Id::unique("asgard_pair_otp_modal"))
            .area(area)
            .backdrop_color(p.backdrop.gamma_multiply(alpha_t))
            .frame(Frame::NONE)
            .show(ctx, |ui| {
                show_frosted_frame(
                    ui,
                    CornerRadius::same(dimens::DIALOG_CORNER_RADIUS),
                    p.floating_surface.gamma_multiply(alpha_t),
                    Margin::symmetric(24, 24),
                    tier,
                    dark,
                    |ui| {
                        ui.multiply_opacity(alpha_t);
                        ui.set_width(304.0);
                        ui.spacing_mut().item_spacing.y = 18.0;
                        render_otp_cells(
                            ui,
                            &self.pair.otp_digits,
                            &mut self.pair.otp_focus_idx,
                            cursor_on,
                            p,
                        );
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            let btn_w = (304.0 - 10.0) * 0.5;
                            let cancel_btn = TwoUiButton::contained(t(locale, "common.cancel"))
                                .min_size(vec2(btn_w, 44.0));
                            if ui.add(cancel_btn).clicked() {
                                cancel_now = true;
                            }
                            let pair_btn = TwoUiButton::contained_primary(t(locale, "common.pair"))
                                .min_size(vec2(btn_w, 44.0))
                                .enabled(all_filled);
                            if ui.add(pair_btn).clicked() && all_filled {
                                submit_now = true;
                            }
                        });
                    },
                );
            });

        if submit_now && all_filled {
            let code: String = self.pair.otp_digits.iter().flatten().collect();
            self.pair.otp_modal_open = false;
            self.pair.otp_digits = [None; 6];
            self.pair.otp_target = None;
            spawn_pair_wireless_device(
                &self.rt,
                Arc::clone(&self.shared),
                ctx.clone(),
                WirelessPairRequest {
                    address: target_addr,
                    code,
                    mode: PairAttemptMode::Otp,
                    device_name_hint: Some(target_name),
                },
            );
        } else if cancel_now || modal_resp.backdrop_response.clicked() {
            self.pair.otp_modal_open = false;
            self.pair.otp_digits = [None; 6];
        }
        if !self.pair.otp_modal_open {
            ctx.animate_bool_with_time(slide_id, false, 0.0);
            ctx.animate_bool_with_time(alpha_id, false, 0.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fill_otp_digits_skips_non_digits_and_clamps_focus() {
        let mut digits = [None; 6];
        let next = fill_otp_digits_from(&mut digits, 0, "12-34a5678");
        assert_eq!(next, 5);
        assert_eq!(
            digits,
            [
                Some('1'),
                Some('2'),
                Some('3'),
                Some('4'),
                Some('5'),
                Some('6')
            ]
        );
    }
}
