//! Modular ambient motion engine coordinating embedded clips for Flash and Browse.

mod browse;
mod clips;
mod flash;
mod onboarding;
mod optical_blur;

use egui::Color32;
use egui_twoui::prelude::{AmbientPalette, TwoUiMode};

use crate::theme::accent_for_mode;

pub use browse::{
    BrowseAmbientController, BrowseTileAmbientKind, BuildTileForeground,
    paint_build_tile_foreground,
};
pub use flash::{FlashAmbientController, FlashAmbientInput, FlashLaunchSignal};
pub use onboarding::{OnboardingAmbientController, OnboardingStep};
pub use optical_blur::paint_optical_blur;

/// Persistent runtime state holding all ambient playback controllers.
#[derive(Default)]
pub struct MotionEngineState {
    pub flash: FlashAmbientController,
    pub browse: BrowseAmbientController,
    pub onboarding: OnboardingAmbientController,
    pub flash_launch_signal: FlashLaunchSignal,
}

/// Builds the semantic ambient palette anchored to Asgard's active polarity accent.
pub fn ambient_palette(dark_mode: bool) -> AmbientPalette {
    let mode = if dark_mode {
        TwoUiMode::Dark
    } else {
        TwoUiMode::Light
    };
    AmbientPalette::from_seed(accent_for_mode(mode))
}

/// Returns a surface card fill at 80% opacity so ambient backdrops softly blend through.
pub fn ambient_card_fill(surface: Color32) -> Color32 {
    Color32::from_rgba_unmultiplied(surface.r(), surface.g(), surface.b(), 204)
}
