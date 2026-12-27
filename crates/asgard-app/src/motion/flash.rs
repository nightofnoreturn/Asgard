//! Ambient state machine governing all Flash workflow transitions and two-phase ignition.

use asgard_core::FlashStage;
use egui::{CornerRadius, Rect, Ui};
use egui_twoui::prelude::{AmbientPalette, AmbientPlayer};

use super::clips::{MotionClipId, load_clip};

/// Pointer interaction snapshot captured from the floating Flash launch button.
#[derive(Debug, Clone, Copy, Default)]
pub struct FlashLaunchSignal {
    pub hovered: bool,
    pub pressed: bool,
}

/// Frame input driving Flash ambient transitions.
#[derive(Debug, Clone, Copy)]
pub struct FlashAmbientInput {
    pub slot_count: usize,
    pub can_start: bool,
    pub launch_hovered: bool,
    pub launch_pressed: bool,
    pub confirm_open: bool,
    pub flashing: bool,
    pub stage: FlashStage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FlashAmbientMode {
    Slot(usize),
    IgnitionPhase1,
    IgnitionPhase2,
    IgnitionReversing,
    Flashing,
    Complete,
    Failed,
}

/// Stateful ambient playback controller for the Flash page background.
pub struct FlashAmbientController {
    player: AmbientPlayer,
    mode: FlashAmbientMode,
}

impl Default for FlashAmbientController {
    fn default() -> Self {
        let mut player = AmbientPlayer::new(load_clip(MotionClipId::FlashIdle));
        player.restart();
        Self {
            player,
            mode: FlashAmbientMode::Slot(0),
        }
    }
}

impl FlashAmbientController {
    /// Synchronizes playback state with current Flash slots, button interaction, and stage.
    pub fn sync(&mut self, input: FlashAmbientInput) {
        if input.flashing {
            self.enter_flashing();
            return;
        }
        if input.stage == FlashStage::Completed {
            if self.mode != FlashAmbientMode::Complete {
                self.player
                    .crossfade_to(load_clip(MotionClipId::FlashComplete), 0.35);
                self.mode = FlashAmbientMode::Complete;
            }
            return;
        }
        if input.stage == FlashStage::Failed {
            if self.mode != FlashAmbientMode::Failed {
                self.player
                    .crossfade_to(load_clip(MotionClipId::FlashFailed), 0.35);
                self.mode = FlashAmbientMode::Failed;
            }
            return;
        }
        if input.confirm_open || (input.can_start && input.launch_pressed) {
            self.enter_ignition(FlashAmbientMode::IgnitionPhase2, 2, 0.22);
            return;
        }
        if input.can_start && input.launch_hovered {
            self.enter_ignition(FlashAmbientMode::IgnitionPhase1, 1, 0.24);
            return;
        }
        self.sync_slot_idle(input.slot_count.min(4));
    }

    fn enter_flashing(&mut self) {
        if self.mode == FlashAmbientMode::Flashing {
            return;
        }
        let at_ignition_peak = self.mode == FlashAmbientMode::IgnitionPhase2
            && (self.player.elapsed_s - self.player.clip.duration_s).abs() <= 0.05;
        let fade_s = if at_ignition_peak { 0.12 } else { 0.25 };
        self.player
            .crossfade_to(load_clip(MotionClipId::FlashFlashing), fade_s);
        self.mode = FlashAmbientMode::Flashing;
    }

    fn enter_ignition(&mut self, target_mode: FlashAmbientMode, keyframe: usize, fade_s: f32) {
        let in_ignition = matches!(
            self.mode,
            FlashAmbientMode::IgnitionPhase1
                | FlashAmbientMode::IgnitionPhase2
                | FlashAmbientMode::IgnitionReversing
        );
        if in_ignition {
            if self.mode != target_mode {
                self.player.play_to_keyframe(keyframe);
                self.mode = target_mode;
            }
        } else {
            self.player
                .crossfade_to(load_clip(MotionClipId::FlashIgnition), fade_s);
            self.player.play_to_keyframe(keyframe);
            self.mode = target_mode;
        }
    }

    fn sync_slot_idle(&mut self, slot_count: usize) {
        if matches!(
            self.mode,
            FlashAmbientMode::IgnitionPhase1 | FlashAmbientMode::IgnitionPhase2
        ) {
            self.player.reverse_to_keyframe(0);
            self.mode = FlashAmbientMode::IgnitionReversing;
            return;
        }
        if self.mode == FlashAmbientMode::IgnitionReversing {
            if !self.player.is_animating() {
                self.player
                    .crossfade_to(load_clip(MotionClipId::for_slot_count(slot_count)), 0.28);
                self.mode = FlashAmbientMode::Slot(slot_count);
            }
            return;
        }
        let target = FlashAmbientMode::Slot(slot_count);
        if self.mode != target {
            let fade_s = if matches!(
                self.mode,
                FlashAmbientMode::Complete | FlashAmbientMode::Failed
            ) {
                0.45
            } else {
                0.35
            };
            self.player
                .crossfade_to(load_clip(MotionClipId::for_slot_count(slot_count)), fade_s);
            self.mode = target;
        }
    }

    /// Paints the active Flash ambient backdrop across `rect` with zero border outline.
    pub fn paint_background(
        &mut self,
        ui: &Ui,
        rect: Rect,
        palette: &AmbientPalette,
        dark: bool,
    ) {
        self.player
            .paint_background(ui, rect, CornerRadius::ZERO, palette, dark);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_input(slot_count: usize) -> FlashAmbientInput {
        FlashAmbientInput {
            slot_count,
            can_start: slot_count > 0,
            launch_hovered: false,
            launch_pressed: false,
            confirm_open: false,
            flashing: false,
            stage: FlashStage::Idle,
        }
    }

    #[test]
    fn transitions_across_complete_flash_lifecycle() {
        let mut ctrl = FlashAmbientController::default();
        assert_eq!(ctrl.mode, FlashAmbientMode::Slot(0));

        for count in 1..=4 {
            ctrl.sync(base_input(count));
            assert_eq!(ctrl.mode, FlashAmbientMode::Slot(count));
        }

        let mut hover = base_input(4);
        hover.launch_hovered = true;
        ctrl.sync(hover);
        assert_eq!(ctrl.mode, FlashAmbientMode::IgnitionPhase1);

        ctrl.sync(base_input(4));
        assert_eq!(ctrl.mode, FlashAmbientMode::IgnitionReversing);
        for _ in 0..40 {
            ctrl.player.step_dt(0.05);
        }
        ctrl.sync(base_input(4));
        assert_eq!(ctrl.mode, FlashAmbientMode::Slot(4));

        let mut confirm = base_input(4);
        confirm.confirm_open = true;
        ctrl.sync(confirm);
        assert_eq!(ctrl.mode, FlashAmbientMode::IgnitionPhase2);

        let mut flashing = base_input(4);
        flashing.flashing = true;
        flashing.stage = FlashStage::Flashing;
        ctrl.sync(flashing);
        assert_eq!(ctrl.mode, FlashAmbientMode::Flashing);

        let mut complete = base_input(4);
        complete.stage = FlashStage::Completed;
        ctrl.sync(complete);
        assert_eq!(ctrl.mode, FlashAmbientMode::Complete);

        ctrl.sync(base_input(0));
        assert_eq!(ctrl.mode, FlashAmbientMode::Slot(0));
    }

    #[test]
    fn transitions_from_failed_back_to_idle_on_reset() {
        let mut ctrl = FlashAmbientController::default();
        let mut flashing = base_input(2);
        flashing.flashing = true;
        flashing.stage = FlashStage::Flashing;
        ctrl.sync(flashing);
        assert_eq!(ctrl.mode, FlashAmbientMode::Flashing);

        let mut failed = base_input(2);
        failed.stage = FlashStage::Failed;
        ctrl.sync(failed);
        assert_eq!(ctrl.mode, FlashAmbientMode::Failed);

        ctrl.sync(base_input(0));
        assert_eq!(ctrl.mode, FlashAmbientMode::Slot(0));
    }
}
