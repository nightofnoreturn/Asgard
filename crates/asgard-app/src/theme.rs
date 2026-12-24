//! Adaptive Light/Dark theme synchronization using Asgard's brand accent palette.

use asgard_core::{ACCENT_DARK_RGB, ACCENT_LIGHT_RGB};
use egui::{Color32, Context, Theme, ThemePreference};
use egui_twoui::prelude::{
    TwoUiMode, TwoUiTheme, detect_system_mode, install_themes_with_preference,
};

use crate::state::AppConfig;

/// Returns the brand accent color for the requested color polarity.
pub fn accent_for_mode(mode: TwoUiMode) -> Color32 {
    let (r, g, b) = match mode {
        TwoUiMode::Light => ACCENT_LIGHT_RGB,
        TwoUiMode::Dark => ACCENT_DARK_RGB,
    };
    Color32::from_rgb(r, g, b)
}

/// Resolves the initial Light/Dark mode from system preference or saved config.
pub fn resolve_initial_mode(ctx: &Context, config: &AppConfig) -> TwoUiMode {
    let fallback = if config.dark_mode {
        TwoUiMode::Dark
    } else {
        TwoUiMode::Light
    };
    if config.follow_system {
        detect_system_mode(ctx, true).unwrap_or(fallback)
    } else {
        fallback
    }
}

/// Installs Light (`#0072DE`) and Dark (`#3E91FF`) themes and applies the user preference.
pub fn sync_theme(ctx: &Context, config: &AppConfig) {
    let active_mode = if config.dark_mode {
        TwoUiMode::Dark
    } else {
        TwoUiMode::Light
    };
    let pref = if config.follow_system {
        ThemePreference::System
    } else if config.dark_mode {
        ThemePreference::Dark
    } else {
        ThemePreference::Light
    };

    install_themes_with_preference(ctx, Some(accent_for_mode(active_mode)), active_mode, pref);
    ctx.set_style_of(
        Theme::Light,
        TwoUiTheme::light()
            .with_accent(accent_for_mode(TwoUiMode::Light))
            .to_egui_style(),
    );
    ctx.set_style_of(
        Theme::Dark,
        TwoUiTheme::dark()
            .with_accent(accent_for_mode(TwoUiMode::Dark))
            .to_egui_style(),
    );
}

/// Updates the active theme if system polarity changed while `follow_system` is enabled.
pub fn sync_system_mode_if_needed(ctx: &Context, config: &mut AppConfig) -> bool {
    if !config.follow_system {
        return false;
    }
    if let Some(os_mode) = detect_system_mode(ctx, false)
        && os_mode.is_dark() != config.dark_mode
    {
        config.dark_mode = os_mode.is_dark();
        sync_theme(ctx, config);
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use egui_twoui::prelude::theme_from_ctx;

    use super::*;

    #[test]
    fn adaptive_accent_matches_light_and_dark_specs() {
        assert_eq!(
            accent_for_mode(TwoUiMode::Light),
            Color32::from_rgb(0x00, 0x72, 0xDE)
        );
        assert_eq!(
            accent_for_mode(TwoUiMode::Dark),
            Color32::from_rgb(0x3E, 0x91, 0xFF)
        );
    }

    #[test]
    fn sync_theme_installs_mode_specific_accent() {
        let ctx = Context::default();
        let mut cfg = AppConfig {
            follow_system: false,
            dark_mode: false,
            ..AppConfig::default()
        };
        sync_theme(&ctx, &cfg);
        assert_eq!(
            theme_from_ctx(&ctx).palette.primary,
            Color32::from_rgb(0x00, 0x72, 0xDE)
        );

        cfg.dark_mode = true;
        sync_theme(&ctx, &cfg);
        assert_eq!(
            theme_from_ctx(&ctx).palette.primary,
            Color32::from_rgb(0x3E, 0x91, 0xFF)
        );
    }
}
