//! Centralized application metadata, URLs, filenames, and theme accent constants.

/// Display name of the application.
pub const APP_NAME: &str = "Asgard";

/// Lowercase identifier used for directory names and internal keys.
pub const APP_ID: &str = "asgard";

/// Semantic version sourced from the workspace package manifest.
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Canonical source repository URL.
pub const GITHUB_REPO_URL: &str = "https://github.com/nightofnoreturn/Asgard";

/// Releases listing URL opened from the UI.
pub const GITHUB_RELEASES_URL: &str = "https://github.com/nightofnoreturn/Asgard/releases";

/// GitHub REST endpoint returning the latest published release metadata.
pub const GITHUB_LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/nightofnoreturn/Asgard/releases/latest";

/// Persistence key used by the desktop shell for user configuration.
pub const CONFIG_STORAGE_KEY: &str = "asgard_config";

/// Subdirectory name under platform cache/config roots.
pub const CACHE_DIR_NAME: &str = "asgard";

/// Suffix appended to partial download resume state files.
pub const STATE_FILE_SUFFIX: &str = ".asgard-state.json";

/// Temporary suffix used during atomic resume state writes.
pub const STATE_TMP_SUFFIX: &str = ".asgard-state.tmp";

/// Adaptive accent RGB color for Light mode (`#0072DE`).
pub const ACCENT_LIGHT_RGB: (u8, u8, u8) = (0x00, 0x72, 0xDE);

/// Adaptive accent RGB color for Dark mode (`#3E91FF`).
pub const ACCENT_DARK_RGB: (u8, u8, u8) = (0x3E, 0x91, 0xFF);

/// Returns the HTTP `User-Agent` header value for outbound requests.
pub fn user_agent() -> String {
    format!("{APP_NAME}/{APP_VERSION}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata_constants_are_valid() {
        assert_eq!(APP_NAME, "Asgard");
        assert!(!APP_VERSION.is_empty());
        assert!(GITHUB_REPO_URL.starts_with("https://github.com/"));
        assert!(GITHUB_RELEASES_URL.starts_with(GITHUB_REPO_URL));
        assert!(GITHUB_LATEST_RELEASE_API.contains("/repos/nightofnoreturn/Asgard/"));
        assert_eq!(ACCENT_LIGHT_RGB, (0x00, 0x72, 0xDE));
        assert_eq!(ACCENT_DARK_RGB, (0x3E, 0x91, 0xFF));
        assert_eq!(user_agent(), format!("Asgard/{APP_VERSION}"));
    }
}
