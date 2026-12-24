//! Five-second destructive wipe confirmation dialog for clean-install CSC flashes.

use std::time::{Duration, Instant};

use egui::{
    Align2, Area, Color32, CornerRadius, Frame, Id, Key, Margin, Modal, Order, Sense, pos2,
};
use egui_twoui::feedback::{interaction_factors, interactive_fill, recoil_rect};
use egui_twoui::prelude::*;
use egui_twoui::tokens::{colors, dimens, gray};

/// Shows a destructive confirmation dialog whose confirm button unlocks after 5 seconds.
pub(super) fn show_wipe_flash_countdown_dialog(
    ctx: &egui::Context,
    open: &mut bool,
    opened_at: Instant,
) -> bool {
    let slide_id = Id::unique(("asgard_flash_confirm_dialog", "y"));
    let alpha_id = Id::unique(("asgard_flash_confirm_dialog", "a"));
    if !*open {
        ctx.animate_bool_with_time(slide_id, false, 0.0);
        ctx.animate_bool_with_time(alpha_id, false, 0.0);
        return false;
    }

    let remaining = 5u64.saturating_sub(opened_at.elapsed().as_secs());
    if remaining > 0 {
        ctx.request_repaint_after(Duration::from_millis(200));
    }
    let slide_t = animate_toggle_ctx(ctx, slide_id, true, 0.30, ease_sine_out_80);
    let alpha_t = animate_toggle_ctx(ctx, alpha_id, true, 0.15, ease_sine_out_80);
    let p = &theme_from_ctx(ctx).palette;
    let tier = if alpha_t > 0.3 {
        ElevationTier::Lg
    } else {
        ElevationTier::Zero
    };
    let area = Area::new(Id::unique(("asgard_flash_confirm_dialog", "area")))
        .anchor(
            Align2::CENTER_CENTER,
            egui::vec2(0.0, (1.0 - slide_t) * 14.0),
        )
        .order(Order::Foreground);

    let mut cancel_clicked = false;
    let mut confirm_clicked = false;
    let modal_resp = Modal::new(Id::unique("asgard_flash_confirm_dialog"))
        .area(area)
        .backdrop_color(p.backdrop.gamma_multiply(alpha_t))
        .frame(Frame::NONE)
        .show(ctx, |ui| {
            show_frosted_frame(
                ui,
                CornerRadius::same(dimens::DIALOG_CORNER_RADIUS),
                colors::SUGGEST_DIALOG_BG.gamma_multiply(alpha_t),
                Margin::symmetric(20, 20),
                tier,
                true,
                |ui| {
                    ui.multiply_opacity(alpha_t);
                    ui.set_width(420.0);
                    ui.spacing_mut().item_spacing.y = 12.0;
                    render_wipe_body(ui);
                    ui.add_space(6.0);
                    let (cancel, ok) = render_wipe_buttons(ui, p, remaining);
                    cancel_clicked = cancel;
                    confirm_clicked = ok;
                },
            );
        });

    if cancel_clicked
        || confirm_clicked
        || modal_resp.backdrop_response.clicked()
        || ctx.input(|i| i.key_pressed(Key::Escape))
    {
        *open = false;
    }
    if !*open {
        ctx.animate_bool_with_time(slide_id, false, 0.0);
        ctx.animate_bool_with_time(alpha_id, false, 0.0);
    }
    confirm_clicked
}

fn render_wipe_body(ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        TwoUiIcon::ErrorFilled.show(ui, 28.0, colors::RED_DARK);
        ui.add_space(10.0);
        ui.label(
            egui::RichText::new("Erase all data and flash?")
                .font(font_id_for(ui.ctx(), 18.0, TwoUiFontWeight::SemiBold))
                .color(gray::GRAY_01),
        );
    });
    let body = "You selected CSC, which will erase all data on your device. \
                Make sure you have backed up all phone data before continuing. \
                This action cannot be canceled once started. Make sure the \
                binaries are correct and keep the device connected.";
    ui.label(egui::RichText::new(body).size(14.5).color(gray::GRAY_20));
}

fn render_wipe_buttons(ui: &mut egui::Ui, p: &TwoUiPalette, remaining: u64) -> (bool, bool) {
    let btn_w = (420.0 - 10.0) * 0.5;
    let btn_r = CornerRadius::same(dimens::CAPSULE_CORNER_RADIUS);
    let mut cancel_clicked = false;
    let mut ok_clicked = false;

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let (r_cancel, resp_cancel) =
            ui.allocate_exact_size(egui::vec2(btn_w, 42.0), Sense::click());
        if ui.is_rect_visible(r_cancel) {
            let (pt, ht) = interaction_factors(ui, &resp_cancel);
            let paint_r = recoil_rect(r_cancel, pt, 1.4);
            let base = Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 0x20);
            ui.painter()
                .rect_filled(paint_r, btn_r, interactive_fill(base, p, ht * 0.7, pt));
            paint_centered_label(ui, paint_r, "Cancel", gray::GRAY_01);
        }
        cancel_clicked = resp_cancel.clicked();

        let ready = remaining == 0;
        let sense = if ready {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (r_ok, resp_ok) = ui.allocate_exact_size(egui::vec2(btn_w, 42.0), sense);
        if ui.is_rect_visible(r_ok) {
            let (paint_r, fill, fg, label) = if ready {
                let (pt, ht) = interaction_factors(ui, &resp_ok);
                let pr = recoil_rect(r_ok, pt, 1.4);
                let f = interactive_fill(colors::RED_LIGHT, p, ht * 0.7, pt);
                (pr, f, gray::WHITE, "OK".to_owned())
            } else {
                let muted = Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 0x10);
                (r_ok, muted, gray::GRAY_40, remaining.to_string())
            };
            ui.painter().rect_filled(paint_r, btn_r, fill);
            paint_centered_label(ui, paint_r, &label, fg);
        }
        ok_clicked = ready && resp_ok.clicked();
    });
    (cancel_clicked, ok_clicked)
}

fn paint_centered_label(ui: &egui::Ui, rect: egui::Rect, label: &str, color: Color32) {
    let font = font_id_for(ui.ctx(), 15.0, TwoUiFontWeight::Medium);
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, color);
    let pos = pos2(
        rect.center().x - galley.size().x * 0.5,
        rect.center().y - galley.size().y * 0.5,
    );
    ui.painter().galley(pos, galley, color);
}
