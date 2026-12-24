//! Persistent application configuration and top-level navigation page enums.

use egui_twoui::prelude::TwoUiIcon;
use serde::{Deserialize, Serialize};

/// Top-level pages routed from the navigation drawer with contiguous IDs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppPage {
    Browse,
    PairDevice,
    Downloads,
    Flash,
    Settings,
}

impl AppPage {
    pub fn from_id(id: usize) -> Self {
        match id {
            1 => Self::PairDevice,
            2 => Self::Downloads,
            3 => Self::Flash,
            4 => Self::Settings,
            _ => Self::Browse,
        }
    }

    pub fn id(self) -> usize {
        match self {
            Self::Browse => 0,
            Self::PairDevice => 1,
            Self::Downloads => 2,
            Self::Flash => 3,
            Self::Settings => 4,
        }
    }

    pub fn icon(self) -> TwoUiIcon {
        match self {
            Self::Browse => TwoUiIcon::Search,
            Self::PairDevice => TwoUiIcon::QrCode,
            Self::Downloads => TwoUiIcon::Download,
            Self::Flash => TwoUiIcon::LightningOutline,
            Self::Settings => TwoUiIcon::SettingsOutline,
        }
    }
}

/// Nested sub-pages inside the Settings section.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsSubPage {
    #[default]
    Root,
    Advanced,
    About,
    OpenSourceLicenses,
}

/// Persisted desktop user configuration stored via `eframe::Storage`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub model: String,
    pub csc: String,
    pub imei: String,
    pub output_dir: String,
    pub connections: usize,
    pub speed_limit_mbps: f32,
    pub verify_checksums: bool,
    pub decrypt_after_download: bool,
    pub delete_encrypted: bool,
    pub extract_to_folder: bool,
    pub allow_mismatch: bool,
    pub allow_lower_binary: bool,
    pub dark_mode: bool,
    pub follow_system: bool,
    pub history_lang_idx: usize,
    pub default_region_csc: Option<String>,
    pub dont_ask_default_region: bool,
    pub dont_remind_flash_lockscreen: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            model: String::new(),
            csc: String::new(),
            imei: String::new(),
            output_dir: default_output_dir(),
            connections: 8,
            speed_limit_mbps: 0.0,
            verify_checksums: true,
            decrypt_after_download: true,
            delete_encrypted: false,
            extract_to_folder: true,
            allow_mismatch: false,
            allow_lower_binary: false,
            dark_mode: true,
            follow_system: true,
            history_lang_idx: 0,
            default_region_csc: None,
            dont_ask_default_region: false,
            dont_remind_flash_lockscreen: false,
        }
    }
}

impl AppConfig {
    pub fn is_korean(&self) -> bool {
        self.history_lang_idx == 1
    }
}

/// Default local folder used to store downloaded firmware packages.
pub fn default_output_dir() -> String {
    std::env::current_dir()
        .map(|p| p.join("downloads").to_string_lossy().into_owned())
        .unwrap_or_else(|_| "./downloads".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_page_ids_are_contiguous() {
        let pages = [
            AppPage::Browse,
            AppPage::PairDevice,
            AppPage::Downloads,
            AppPage::Flash,
            AppPage::Settings,
        ];
        for (expected, page) in pages.iter().enumerate() {
            assert_eq!(page.id(), expected);
            assert_eq!(AppPage::from_id(expected), *page);
        }
        assert_eq!(AppPage::from_id(99), AppPage::Browse);
    }

    #[test]
    fn app_config_defaults_and_serde_roundtrip() {
        let cfg = AppConfig {
            model: "SM-S928B".to_owned(),
            history_lang_idx: 1,
            dark_mode: false,
            follow_system: false,
            ..AppConfig::default()
        };
        assert!(cfg.is_korean());
        let json = serde_json::to_string(&cfg).expect("serialize");
        let parsed: AppConfig = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(parsed, cfg);
    }
}
