//! Persistent application configuration, navigation enums, and shared UI state.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use asgard_core::{
    AdbMdnsService, BinaryFileInfo, ChangelogLang, ConnectedSamsungDevice, DeviceCatalog,
    DownloadHandle, DownloadModeSnapshot, FlashFailureReport, FlashSlotKind, FlashStage,
    GalaxyCategory, GalaxyDevice, GalaxyTabSubCategory, HistoryItem, HistoryResult, JobStage,
    SegmentProgress, WorkerProgress,
};
use egui_twoui::prelude::TwoUiIcon;
use serde::{Deserialize, Serialize};

/// Base drawer entry ID reserved for dynamically connected devices.
pub const CONNECTED_DEVICE_PAGE_BASE: usize = 100;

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
    pub onboarding_completed: bool,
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
            onboarding_completed: false,
        }
    }
}

impl AppConfig {
    pub fn is_korean(&self) -> bool {
        self.history_lang_idx == 1
    }

    pub fn locale(&self) -> crate::i18n::Locale {
        crate::i18n::Locale::from_lang_idx(self.history_lang_idx)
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
    #[cfg(target_os = "windows")]
    if let Some(profile) = std::env::var_os("USERPROFILE") {
        let dir = PathBuf::from(profile).join("Downloads").join("Asgard");
        return dir.to_string_lossy().into_owned();
    }
    #[cfg(not(target_os = "windows"))]
    if let Some(home) = std::env::var_os("HOME") {
        let dir = PathBuf::from(home).join("Downloads").join("Asgard");
        return dir.to_string_lossy().into_owned();
    }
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
    Unavailable,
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

/// Background state for GitHub release update checks.
#[derive(Debug, Clone, Default)]
pub struct AppUpdateCheckState {
    pub checking: bool,
    pub checked: bool,
    pub update_available: bool,
    pub latest_version: Option<String>,
    pub release_url: Option<String>,
    pub error: Option<String>,
}

/// Action attached to a dismissible snackbar prompt.
#[derive(Debug, Clone)]
pub enum SnackAction {
    RestoreConfig(Box<AppConfig>),
    ShowConnectedDevice(String),
}

/// Active wireless ADB pairing mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PairAttemptMode {
    #[default]
    None,
    Qr,
    Otp,
}

/// Shared state tracking mDNS discovery and active wireless pairing attempts.
#[derive(Debug, Clone, Default)]
pub struct WirelessPairState {
    pub mdns_scanning: bool,
    pub mdns_services: Vec<AdbMdnsService>,
    pub pairing: bool,
    pub active_mode: PairAttemptMode,
    pub qr_paired: bool,
    pub pair_gen: u64,
}

/// Per-device update lookup result and cached firmware history.
#[derive(Debug, Clone, Default)]
pub struct DeviceUpdateState {
    pub loading: bool,
    pub checked: bool,
    pub update_available: bool,
    pub latest_build: Option<String>,
    pub latest_item: Option<HistoryItem>,
    pub region_used: Option<String>,
    pub history: Option<HistoryResult>,
    pub error: Option<String>,
}

/// Async decode state for an official device render PNG.
#[derive(Debug, Clone)]
pub enum DeviceRenderState {
    Loading,
    Ready {
        width: u32,
        height: u32,
        rgba: Vec<u8>,
    },
    Uploaded,
    Unavailable,
}

/// Completed per-slot MD5 verification payload delivered back to the UI thread.
pub type PendingMd5Result = (FlashSlotKind, PathBuf, std::result::Result<(), String>);

/// Modal dialog payload describing a firmware flashing failure.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FlashErrorDialogState {
    pub title: String,
    pub body: String,
}

impl FlashErrorDialogState {
    pub fn from_plain(msg: String) -> Self {
        Self {
            title: "Flash failed".to_owned(),
            body: msg,
        }
    }
}

impl From<FlashFailureReport> for FlashErrorDialogState {
    fn from(r: FlashFailureReport) -> Self {
        let body = r.dialog_body();
        Self {
            title: r.title,
            body,
        }
    }
}

/// Shared state for Download Mode probing, MD5 checks, and active flashing.
#[derive(Debug, Clone, Default)]
pub struct FlashUiState {
    pub session_gen: u64,
    pub probing: bool,
    pub device_connected: bool,
    pub device_info: Option<DownloadModeSnapshot>,
    pub rebooting_to_dl: bool,
    pub verifying_md5_slots: HashSet<FlashSlotKind>,
    pub verified_md5_paths: HashSet<PathBuf>,
    pub pending_md5_results: Vec<PendingMd5Result>,
    pub flashing: bool,
    pub stage: FlashStage,
    pub active_log_line: Option<String>,
    pub current_bytes: u64,
    pub total_bytes: u64,
    pub logs: Vec<String>,
    pub pending_error_dialog: Option<FlashErrorDialogState>,
    pub pending_complete_dialog: Option<String>,
}

impl FlashUiState {
    pub fn is_verifying_md5(&self) -> bool {
        !self.verifying_md5_slots.is_empty()
    }
}

/// Thread-safe UI state shared between background Tokio tasks and the render loop.
#[derive(Debug, Default)]
pub struct SharedUiState {
    pub usb_scanning: bool,
    pub connected_devices: Vec<ConnectedSamsungDevice>,
    pub device_renders: HashMap<String, DeviceRenderState>,
    pub device_updates: HashMap<String, DeviceUpdateState>,
    pub wireless_pair: WirelessPairState,
    pub device_db_syncing: bool,
    pub device_db_error: Option<String>,
    pub device_catalog: DeviceCatalog,
    pub device_catalog_revision: u64,
    pub my_device_builds_loading: bool,
    pub pending_builds_result: Option<(u64, std::result::Result<HistoryResult, String>)>,
    pub my_device_builds: Option<HistoryResult>,
    pub firmware_binary_info: HashMap<String, FirmwareBinaryInfoState>,
    pub next_download_id: u64,
    pub active_downloads: Vec<ActiveDownloadJob>,
    pub completed_downloads: Vec<DownloadJobRecord>,
    pub newly_completed_count: usize,
    pub flash: FlashUiState,
    pub app_update: AppUpdateCheckState,
    pub active_locale: crate::i18n::Locale,
    pub pending_toast: Option<String>,
}

impl SharedUiState {
    pub fn is_busy(&self) -> bool {
        self.my_device_builds_loading || self.flash.flashing || self.flash.is_verifying_md5()
    }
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
