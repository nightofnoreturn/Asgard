//! Onboarding Terms of Service screen backed by editable `assets/tos/{en,ko}.txt`.

use egui::{Align, CornerRadius, Frame, Layout, Margin, RichText, Stroke, StrokeKind, Ui, vec2};
use egui_twoui::prelude::*;

use super::widgets::onboarding_primary_button;
use crate::i18n::{Locale, t};
use crate::motion::{OnboardingStep, ambient_card_fill};
use crate::shell::AsgardApp;
use crate::widgets::TwoUiScrollArea;

const TOS_EN: &str = include_str!("../../../../../assets/tos/en.txt");
const TOS_KO: &str = include_str!("../../../../../assets/tos/ko.txt");

fn tos_body_for_locale(locale: Locale) -> &'static str {
    match locale {
        Locale::Ko => TOS_KO,
        Locale::En => TOS_EN,
    }
}

impl AsgardApp {
    pub(super) fn render_onboarding_tos(&mut self, ui: &mut Ui, dark: bool) {
        let locale = self.config.locale();
        let p = theme_from_ui(ui).palette;

        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new(t(locale, "onboarding.tos.title"))
                    .font(font_id(ui, 30.0, TwoUiFontWeight::Display))
                    .color(p.text_primary),
            );
            ui.add_space(6.0);
            ui.label(
                RichText::new(t(locale, "onboarding.tos.subtitle"))
                    .font(font_id(ui, 14.5, TwoUiFontWeight::Regular))
                    .color(p.text_muted),
            );
        });
        ui.add_space(20.0);

        CardSection::new()
            .fill(ambient_card_fill(p.surface))
            .inner_margin(Margin::symmetric(16, 16))
            .show(ui, |ui| {
                Frame::NONE
                    .fill(p.round_and_bg)
                    .corner_radius(CornerRadius::same(14))
                    .stroke(Stroke::new(1.0, p.divider))
                    .inner_margin(Margin::symmetric(16, 14))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        TwoUiScrollArea::vertical("asgard_onb_tos_scroll")
                            .max_height(280.0)
                            .auto_shrink([false, false])
                            .fade_color(p.round_and_bg)
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width().max(180.0));
                                ui.label(
                                    RichText::new(tos_body_for_locale(locale).trim())
                                        .font(font_id(ui, 13.5, TwoUiFontWeight::Regular))
                                        .color(p.text_secondary),
                                );
                            });
                    });
                ui.add_space(14.0);
                ui.add(
                    TwoUiCheckBox::new(&mut self.onboarding.tos_accepted)
                        .label(t(locale, "onboarding.tos.agree")),
                );
            });

        let _ = StrokeKind::Inside;
        ui.add_space(22.0);
        let mut back = false;
        let mut next = false;
        ui.horizontal(|ui| {
            if ui
                .add(TwoUiButton::outline(t(locale, "common.back")).min_size(vec2(116.0, 48.0)))
                .clicked()
            {
                back = true;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                next = onboarding_primary_button(
                    ui,
                    "asgard_onb_tos_next",
                    t(locale, "onboarding.next"),
                    self.onboarding.tos_accepted,
                    dark,
                );
            });
        });

        if back {
            self.onboarding.step = OnboardingStep::Welcome;
        } else if next {
            self.onboarding.step = OnboardingStep::Appearance;
        }
    }
}
