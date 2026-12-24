//! Shared reusable UI components and layout radius tokens.

pub mod progress_bar;

use egui::{Align, Color32, CornerRadius, Frame, Layout, Margin, RichText, Stroke, Ui};
use egui_twoui::prelude::{TwoUiFontWeight, TwoUiIcon, font_id, theme_from_ui};
use egui_twoui::tokens::dimens;

pub const RADIUS_SURFACE: u8 = dimens::ROUNDED_CORNER_RADIUS;
pub const RADIUS_SUBSURFACE: u8 = dimens::DRAWER_CORNER_RADIUS;
pub const RADIUS_CONTROL: u8 = 16;
pub const RADIUS_CAPSULE: u8 = dimens::CAPSULE_CORNER_RADIUS;

/// Renders a tinted rounded status or notice banner with an icon and optional subtitle.
pub fn status_banner(
    ui: &mut Ui,
    icon: TwoUiIcon,
    accent: Color32,
    title: &str,
    subtitle: Option<&str>,
) {
    let theme = theme_from_ui(ui);
    let p = &theme.palette;

    Frame::NONE
        .fill(accent.gamma_multiply(if theme.mode.is_dark() { 0.16 } else { 0.10 }))
        .corner_radius(CornerRadius::same(RADIUS_SUBSURFACE))
        .stroke(Stroke::new(0.8, accent.gamma_multiply(0.35)))
        .inner_margin(Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width().max(120.0));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                icon.show(ui, 22.0, accent);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(
                        RichText::new(title)
                            .font(font_id(ui, 14.5, TwoUiFontWeight::SemiBold))
                            .color(p.text_primary),
                    );
                    if let Some(sub) = subtitle {
                        ui.label(
                            RichText::new(sub)
                                .font(font_id(ui, 13.0, TwoUiFontWeight::Regular))
                                .color(p.text_secondary),
                        );
                    }
                });
            });
        });
}

/// Renders a compact capsule badge with custom background and foreground colors.
pub fn pill_tag(ui: &mut Ui, text: &str, bg: Color32, fg: Color32) {
    Frame::NONE
        .fill(bg)
        .corner_radius(CornerRadius::same(RADIUS_CAPSULE))
        .inner_margin(Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.label(
                RichText::new(text)
                    .font(font_id(ui, 11.5, TwoUiFontWeight::SemiBold))
                    .color(fg),
            );
        });
}

/// Renders a two-column key/value row suitable for `CardSection` details.
pub fn key_value_row(ui: &mut Ui, key: &str, value: &str, accent_value: bool) {
    let theme = theme_from_ui(ui);
    let p = &theme.palette;

    Frame::NONE
        .inner_margin(Margin::symmetric(20, 10))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(key)
                        .font(font_id(ui, 13.5, TwoUiFontWeight::Regular))
                        .color(p.text_muted),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let weight = if accent_value {
                        TwoUiFontWeight::SemiBold
                    } else {
                        TwoUiFontWeight::Medium
                    };
                    let color = if accent_value {
                        p.primary_high
                    } else {
                        p.text_primary
                    };
                    ui.label(
                        RichText::new(value)
                            .font(font_id(ui, 13.5, weight))
                            .color(color),
                    );
                });
            });
        });
}
