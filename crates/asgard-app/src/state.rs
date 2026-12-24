//! Persistent application configuration, navigation enums, and shared UI state.

use std::collections::HashMap;
use std::path::PathBuf;

use asgard_core::{
    BinaryFileInfo, ChangelogLang, ConnectedSamsungDevice, DeviceCatalog, DownloadHandle,
    GalaxyCategory, GalaxyDevice, GalaxyTabSubCategory, HistoryResult, JobStage, SegmentProgress,
    WorkerProgress,
};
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

    pub fn changelog_lang(&self) -> ChangelogLang {
        if self.is_korean() {
            ChangelogLang::Korean
        } else {
            ChangelogLang::English
        }
    }
}

/// Default local folder used to store downloaded firmware packages.
pub fn default_output_dir() -> String {
    std::env::current_dir()
        .map(|p| p.join("downloads").to_string_lossy().into_owned())
        .unwrap_or_else(|_| "./downloads".to_owned())
}

/// Active navigation step inside the Browse catalog flow.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum BrowseStep {
    #[default]
    Categories,
    TabSubCategories,
    Lineups {
        category: GalaxyCategory,
        tab_sub: Option<GalaxyTabSubCategory>,
    },
    Models {
        category: GalaxyCategory,
        tab_sub: Option<GalaxyTabSubCategory>,
        lineup_key: String,
        lineup_title: String,
    },
    Variants {
        category: GalaxyCategory,
        tab_sub: Option<GalaxyTabSubCategory>,
        lineup_key: Option<String>,
        lineup_title: Option<String>,
        marketing_name: String,
    },
    RegionPicker {
        device: GalaxyDevice,
        return_to_builds: bool,
    },
}

/// Async lookup state for firmware binary metadata displayed in Firmware Information.
#[derive(Debug, Clone)]
pub enum FirmwareBinaryInfoState {
    Loading,
    Ready(BinaryFileInfo),
    Unavailable(String),
}

/// Persisted record representing a completed firmware download.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadJobRecord {
    pub id: u64,
    pub file_name: String,
    pub model: String,
    pub region: String,
    pub fw_string: String,
    pub total_bytes: u64,
    pub output_path: PathBuf,
    pub completed_unix: u64,
    pub completed_ymd: (i32, u8, u8),
}

/// Live state for an active, paused, failed, or open completed download window.
#[derive(Debug, Clone)]
pub struct ActiveDownloadJob {
    pub id: u64,
    pub model: String,
    pub region: String,
    pub fw_string: String,
    pub file_name: String,
    pub output_dir: PathBuf,
    pub handle: DownloadHandle,
    pub stage: JobStage,
    pub paused: bool,
    pub canceled: bool,
    pub failed_error: Option<String>,
    pub package_size: u64,
    pub current_bytes: u64,
    pub total_bytes: u64,
    pub bytes_per_sec: u64,
    pub active_connections: usize,
    pub segments: Vec<SegmentProgress>,
    pub workers: Vec<WorkerProgress>,
    pub completed_output: Option<PathBuf>,
    pub window_open: bool,
    pub drawer_open: bool,
    pub selected_tab: usize,
    pub more_details_open: bool,
    pub delete_dialog_open: bool,
    pub speed_limit_enabled: bool,
    pub speed_limit_mbps: f32,
    pub speed_limit_input: String,
}

impl ActiveDownloadJob {
    pub fn new_job(
        id: u64,
        ids: (&str, &str, &str, &str),
        output_dir: PathBuf,
        handle: DownloadHandle,
        progress: (JobStage, u64, u64, Option<PathBuf>),
        speed_cfg: (bool, f32, String, Option<u64>),
    ) -> Self {
        let (model, region, fw_string, file_name) = ids;
        let (stage, package_size, current_bytes, completed_output) = progress;
        let (speed_limit_enabled, speed_limit_mbps, speed_limit_input, _) = speed_cfg;
        Self {
            id,
            model: model.to_owned(),
            region: region.to_owned(),
            fw_string: fw_string.to_owned(),
            file_name: file_name.to_owned(),
            output_dir,
            handle,
            stage,
            paused: false,
            canceled: false,
            failed_error: None,
            package_size,
            current_bytes,
            total_bytes: package_size,
            bytes_per_sec: 0,
            active_connections: 0,
            segments: Vec::new(),
            workers: Vec::new(),
            completed_output,
            window_open: true,
            drawer_open: false,
            selected_tab: 0,
            more_details_open: false,
            delete_dialog_open: false,
            speed_limit_enabled,
            speed_limit_mbps,
            speed_limit_input,
        }
    }

    pub fn is_completed(&self) -> bool {
        self.stage == JobStage::Completed && self.failed_error.is_none() && !self.canceled
    }

    pub fn is_running(&self) -> bool {
        !self.paused
            && !self.canceled
            && self.failed_error.is_none()
            && self.stage != JobStage::Completed
    }
}

/// Thread-safe UI state shared between background Tokio tasks and the render loop.
#[derive(Debug, Default)]
pub struct SharedUiState {
    pub connected_devices: Vec<ConnectedSamsungDevice>,
    pub device_db_syncing: bool,
    pub device_db_error: Option<String>,
    pub device_catalog: DeviceCatalog,
    pub device_catalog_revision: u64,
    pub my_device_builds_loading: bool,
    pub my_device_builds_error: Option<String>,
    pub my_device_builds: Option<HistoryResult>,
    pub firmware_binary_info: HashMap<String, FirmwareBinaryInfoState>,
    pub next_download_id: u64,
    pub active_downloads: Vec<ActiveDownloadJob>,
    pub completed_downloads: Vec<DownloadJobRecord>,
    pub newly_completed_count: usize,
    pub pending_toast: Option<String>,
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
        assert_eq!(cfg.changelog_lang(), ChangelogLang::Korean);
        let json = serde_json::to_string(&cfg).expect("serialize");
        let parsed: AppConfig = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(parsed, cfg);
    }
}
