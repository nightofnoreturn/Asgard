//! Fullscreen first-run Onboarding flow coordinating ambient choreography and 5 steps.

mod appearance;
mod steps;
mod tos;
mod welcome;
mod widgets;

use asgard_core::ConnectedSamsungDevice;
use egui::{Align2, Area, CornerRadius, Frame, Id, LayerId, Order, Ui, vec2};
use egui_twoui::prelude::*;

use crate::motion::{OnboardingStep, ambient_palette};
use crate::shell::AsgardApp;
use widgets::paint_onboarding_window_bar;

/// Transient UI state owned by the first-run Onboarding screens.
#[derive(Debug, Default)]
pub struct OnboardingUiState {
    pub step: OnboardingStep,
    pub tos_accepted: bool,
    pub region_picker_open: bool,
    pub region_query: String,
}

impl AsgardApp {
    /// Renders the fullscreen Onboarding overlay over the live ambient canvas.
    pub fn render_onboarding_screen(
        &mut self,
        ui: &mut Ui,
        connected_devices: &[ConnectedSamsungDevice],
    ) {
        let theme = theme_from_ui(ui);
        let dark = theme.mode.is_dark();
        let palette = ambient_palette(dark);
        let bg_rect = ui.ctx().content_rect();
        ui.ctx().layer_painter(LayerId::background()).rect_filled(
            bg_rect,
            CornerRadius::ZERO,
            theme.palette.round_and_bg,
        );
        self.motion
            .onboarding
            .sync_and_paint(ui.ctx(), self.onboarding.step, dark, &palette);

        let step = self.onboarding.step;
        egui::CentralPanel::default()
            .frame(Frame::NONE)
            .show(ui, |ui| {
                paint_onboarding_window_bar(ui);
                if step == OnboardingStep::Welcome {
                    self.render_onboarding_welcome(ui, dark);
                    return;
                }
                let avail = ui.available_rect_before_wrap();
                let max_w = (avail.width() - 48.0).clamp(320.0, 620.0);
                let top_pad = ((avail.height() - 520.0) * 0.42).max(60.0);
                ui.add_space(top_pad);
                ui.vertical_centered(|ui| {
                    ui.set_width(max_w);
                    match step {
                        OnboardingStep::Welcome => {}
                        OnboardingStep::TermsOfService => self.render_onboarding_tos(ui, dark),
                        OnboardingStep::Appearance => self.render_onboarding_appearance(ui, dark),
                        OnboardingStep::Workspace => self.render_onboarding_workspace(ui, dark),
                        OnboardingStep::Ready => {
                            self.render_onboarding_ready(ui, connected_devices, dark);
                        }
                    }
                });
            });

        if step != OnboardingStep::Welcome {
            let mut idx = step.index();
            Area::new(Id::unique("asgard_onboarding_dots"))
                .order(Order::Foreground)
                .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -24.0))
                .pivot(Align2::CENTER_BOTTOM)
                .show(ui.ctx(), |ui| {
                    TwoUiPageIndicator::new("asgard_onb_page_dots", 5, &mut idx)
                        .capsule_active(true)
                        .show(ui);
                });
            if idx != step.index() {
                let target = OnboardingStep::from_index(idx);
                if target == OnboardingStep::Welcome || self.onboarding.tos_accepted || idx <= 1 {
                    self.onboarding.step = target;
                }
            }
        }
    }
}
