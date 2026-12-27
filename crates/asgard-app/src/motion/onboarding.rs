//! Ambient choreography controller managing Onboarding intro->idle and theme handoffs.

use egui::Context;
use egui_twoui::prelude::{AmbientPalette, AmbientPlayer};

use super::clips::{MotionClipId, load_clip};

/// Sequential screens in the first-run Onboarding experience.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OnboardingStep {
    #[default]
    Welcome,
    TermsOfService,
    Appearance,
    Workspace,
    Ready,
}

impl OnboardingStep {
    pub fn index(self) -> usize {
        self as usize
    }

    pub fn from_index(idx: usize) -> Self {
        match idx {
            1 => Self::TermsOfService,
            2 => Self::Appearance,
            3 => Self::Workspace,
            4 => Self::Ready,
            _ => Self::Welcome,
        }
    }
}

fn welcome_intro_clip(dark_mode: bool) -> MotionClipId {
    if dark_mode {
        MotionClipId::WelcomeDarkIntro
    } else {
        MotionClipId::WelcomeLightIntro
    }
}

fn welcome_idle_clip(dark_mode: bool) -> MotionClipId {
    if dark_mode {
        MotionClipId::WelcomeDarkIdle
    } else {
        MotionClipId::WelcomeLightIdle
    }
}

fn tos_enter_clip(dark_mode: bool) -> MotionClipId {
    if dark_mode {
        MotionClipId::TosDarkEnter
    } else {
        MotionClipId::TosLightEnter
    }
}

fn tos_idle_clip(dark_mode: bool) -> MotionClipId {
    if dark_mode {
        MotionClipId::TosDarkIdle
    } else {
        MotionClipId::TosLightIdle
    }
}

/// Stateful ambient controller synchronizing onboarding clips across steps and polarity.
pub struct OnboardingAmbientController {
    player: AmbientPlayer,
    initialized: bool,
    step: OnboardingStep,
    dark_mode: bool,
    in_intro_phase: bool,
    welcome_intro_done: bool,
    welcome_elapsed_s: f32,
}

impl Default for OnboardingAmbientController {
    fn default() -> Self {
        Self {
            player: AmbientPlayer::new(load_clip(MotionClipId::WelcomeDarkIntro)),
            initialized: false,
            step: OnboardingStep::Welcome,
            dark_mode: true,
            in_intro_phase: true,
            welcome_intro_done: false,
            welcome_elapsed_s: 0.0,
        }
    }
}

impl OnboardingAmbientController {
    /// Returns the Welcome reveal timeline position in seconds (`6.4` once completed).
    pub fn welcome_timeline_s(&self) -> f32 {
        if self.welcome_intro_done {
            6.4
        } else {
            self.welcome_elapsed_s
        }
    }

    /// Synchronizes clip state with `step`/`dark_mode` and paints the fullscreen backdrop.
    pub fn sync_and_paint(
        &mut self,
        ctx: &Context,
        step: OnboardingStep,
        dark_mode: bool,
        palette: &AmbientPalette,
    ) {
        self.sync(step, dark_mode);
        self.player.paint_fullscreen(ctx, palette, dark_mode);
        self.advance_handoffs();
    }

    fn sync(&mut self, step: OnboardingStep, dark_mode: bool) {
        if !self.initialized {
            self.initialized = true;
            self.step = step;
            self.dark_mode = dark_mode;
            self.in_intro_phase = step == OnboardingStep::Welcome;
            self.welcome_elapsed_s = 0.0;
            let clip = if step == OnboardingStep::Welcome {
                welcome_intro_clip(dark_mode)
            } else {
                welcome_idle_clip(dark_mode)
            };
            self.player.set_clip(load_clip(clip));
            self.player.restart();
            return;
        }

        if step != self.step {
            self.handle_step_change(step, dark_mode);
            self.step = step;
            self.dark_mode = dark_mode;
            return;
        }

        if dark_mode != self.dark_mode {
            self.dark_mode = dark_mode;
            let clip = match self.step {
                OnboardingStep::Welcome if self.in_intro_phase => welcome_intro_clip(dark_mode),
                OnboardingStep::Welcome | OnboardingStep::Appearance | OnboardingStep::Ready => {
                    welcome_idle_clip(dark_mode)
                }
                OnboardingStep::TermsOfService if self.in_intro_phase => tos_enter_clip(dark_mode),
                OnboardingStep::TermsOfService => tos_idle_clip(dark_mode),
                OnboardingStep::Workspace => MotionClipId::BrowseIdle,
            };
            self.player.crossfade_to(load_clip(clip), 0.45);
        }
    }

    fn handle_step_change(&mut self, step: OnboardingStep, dark_mode: bool) {
        match step {
            OnboardingStep::Welcome => {
                if self.welcome_intro_done {
                    self.in_intro_phase = false;
                    self.player
                        .crossfade_to(load_clip(welcome_idle_clip(dark_mode)), 0.35);
                } else {
                    self.in_intro_phase = true;
                    self.welcome_elapsed_s = 0.0;
                    self.player
                        .set_clip(load_clip(welcome_intro_clip(dark_mode)));
                    self.player.restart();
                }
            }
            OnboardingStep::TermsOfService => {
                self.welcome_intro_done = true;
                self.in_intro_phase = true;
                self.player
                    .crossfade_to(load_clip(tos_enter_clip(dark_mode)), 0.22);
            }
            OnboardingStep::Appearance | OnboardingStep::Ready => {
                self.welcome_intro_done = true;
                self.in_intro_phase = false;
                self.player
                    .crossfade_to(load_clip(welcome_idle_clip(dark_mode)), 0.45);
            }
            OnboardingStep::Workspace => {
                self.welcome_intro_done = true;
                self.in_intro_phase = false;
                self.player
                    .crossfade_to(load_clip(MotionClipId::BrowseIdle), 0.45);
            }
        }
    }

    fn advance_handoffs(&mut self) {
        if !self.in_intro_phase {
            return;
        }
        if self.step == OnboardingStep::Welcome {
            self.welcome_elapsed_s = self.player.elapsed_s;
        }
        if !self.player.is_animating() {
            match self.step {
                OnboardingStep::Welcome => {
                    self.welcome_intro_done = true;
                    self.welcome_elapsed_s = 6.4;
                    self.in_intro_phase = false;
                    self.player
                        .set_clip(load_clip(welcome_idle_clip(self.dark_mode)));
                    self.player.restart();
                }
                OnboardingStep::TermsOfService => {
                    self.in_intro_phase = false;
                    self.player
                        .set_clip(load_clip(tos_idle_clip(self.dark_mode)));
                    self.player.restart();
                }
                _ => self.in_intro_phase = false,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn welcome_intro_hands_off_to_idle_and_back_skips_replay() {
        let mut ctrl = OnboardingAmbientController::default();
        ctrl.sync(OnboardingStep::Welcome, true);
        assert!(ctrl.in_intro_phase);
        assert!(!ctrl.welcome_intro_done);
        for _ in 0..80 {
            ctrl.player.step_dt(0.1);
            ctrl.advance_handoffs();
        }
        assert!(ctrl.welcome_intro_done);
        assert!(!ctrl.in_intro_phase);
        assert_eq!(ctrl.welcome_timeline_s(), 6.4);

        ctrl.sync(OnboardingStep::TermsOfService, true);
        assert!(ctrl.in_intro_phase);
        for _ in 0..40 {
            ctrl.player.step_dt(0.1);
            ctrl.advance_handoffs();
        }
        assert!(!ctrl.in_intro_phase);

        ctrl.sync(OnboardingStep::Welcome, true);
        assert!(!ctrl.in_intro_phase);
        assert!(ctrl.welcome_intro_done);
    }

    #[test]
    fn theme_flip_updates_dark_mode_and_crossfades() {
        let mut ctrl = OnboardingAmbientController::default();
        ctrl.sync(OnboardingStep::Appearance, true);
        assert!(ctrl.dark_mode);
        ctrl.sync(OnboardingStep::Appearance, false);
        assert!(!ctrl.dark_mode);
        assert!(ctrl.player.is_animating());
    }
}
