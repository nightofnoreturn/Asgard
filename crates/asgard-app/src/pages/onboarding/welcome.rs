//! Onboarding Welcome screen with keyframe-5 blur reveal, title shimmer, and auto locale.

use egui::{Align, CornerRadius, Layout, Pos2, Rect, Sense, Ui, pos2, vec2};
use egui_twoui::prelude::*;

use super::widgets::{onboarding_primary_button, paint_shimmer_title};
use crate::i18n::t;
use crate::motion::{OnboardingStep, paint_optical_blur};
use crate::shell::AsgardApp;

const TITLE_REVEAL_START: f32 = 4.4;
const TITLE_REVEAL_DUR: f32 = 1.1;
const SHIMMER_START: f32 = 5.05;
const SHIMMER_DUR: f32 = 1.15;
const MENU_REVEAL_START: f32 = 5.45;
const MENU_REVEAL_DUR: f32 = 0.85;

impl AsgardApp {
    pub(super) fn render_onboarding_welcome(&mut self, ui: &mut Ui, dark: bool) {
        let locale = self.config.locale();
        let p = theme_from_ui(ui).palette;
        let timeline = self.motion.onboarding.welcome_timeline_s();
        if timeline < 6.5 {
            ui.ctx().request_repaint();
        }

        let title_t =
            ease_sine_out_80(((timeline - TITLE_REVEAL_START) / TITLE_REVEAL_DUR).clamp(0.0, 1.0));
        let shimmer_t =
            ease_sine_in_out_80(((timeline - SHIMMER_START) / SHIMMER_DUR).clamp(0.0, 1.0));
        let menu_t =
            ease_sine_out_80(((timeline - MENU_REVEAL_START) / MENU_REVEAL_DUR).clamp(0.0, 1.0));

        let avail = ui.available_rect_before_wrap();
        let center_x = avail.center().x;
        let base_y = avail.center().y - 108.0;

        let title_galley = ui.painter().layout_no_wrap(
            "Asgard".to_owned(),
            font_id(ui, 48.0, TwoUiFontWeight::Display),
            p.text_primary,
        );
        let ver_galley = ui.painter().layout_no_wrap(
            "1.0".to_owned(),
            font_id(ui, 16.0, TwoUiFontWeight::Medium),
            p.text_muted,
        );
        let title_pos = pos2(
            center_x - title_galley.size().x * 0.5,
            base_y + (1.0 - title_t) * 14.0,
        );
        let ver_pos = pos2(
            center_x - ver_galley.size().x * 0.5,
            title_pos.y + title_galley.size().y + 6.0,
        );
        let title_block = Rect::from_min_max(
            pos2(
                title_pos.x.min(ver_pos.x),
                title_pos.y,
            ),
            pos2(
                (title_pos.x + title_galley.size().x).max(ver_pos.x + ver_galley.size().x),
                ver_pos.y + ver_galley.size().y,
            ),
        );

        if title_t > 0.01 {
            let t_col = p.text_primary.gamma_multiply(title_t);
            let v_col = p.text_muted.gamma_multiply(title_t);
            paint_shimmer_title(ui, title_pos, &title_galley, shimmer_t, dark, t_col);
            ui.painter().galley(ver_pos, ver_galley, v_col);
            if title_t < 0.99 {
                paint_optical_blur(ui, title_block.expand(24.0), 1.0 - title_t);
            }
        }

        if menu_t <= 0.01 {
            return;
        }

        let menu_top = base_y + 114.0 + (1.0 - menu_t) * 14.0;
        let menu_w = 240.0_f32;
        let menu_rect =
            Rect::from_min_size(pos2(center_x - menu_w * 0.5, menu_top), vec2(menu_w, 128.0));
        let mut next_clicked = false;
        let mut menu_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(menu_rect)
                .layout(Layout::top_down(Align::Center)),
        );
        menu_ui.set_opacity(menu_t);
        menu_ui.spacing_mut().item_spacing.y = 18.0;
        let prev_lang = self.config.history_lang_idx;
        TwoUiDropdown::new(
            "asgard_onb_lang",
            &["English", "한국어"],
            &mut self.config.history_lang_idx,
        )
        .min_width(210.0)
        .show(&mut menu_ui);
        if self.config.history_lang_idx != prev_lang
            && let Ok(mut guard) = self.shared.lock()
        {
            guard.active_locale = self.config.locale();
        }
        next_clicked = onboarding_primary_button(
            &mut menu_ui,
            "asgard_onb_welcome_next",
            t(locale, "onboarding.next"),
            menu_t > 0.65,
            dark,
        );
        if menu_t < 0.99 {
            paint_optical_blur(ui, menu_rect.expand(24.0), 1.0 - menu_t);
        }
        // Keep layout bounds clean for centered overlay spacing.
        let _ = (CornerRadius::ZERO, Pos2::ZERO, Sense::hover());

        if next_clicked {
            self.onboarding.step = OnboardingStep::TermsOfService;
        }
    }
}
