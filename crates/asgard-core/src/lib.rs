//! Core domain, protocol, download, device bridge, and flashing library for Asgard.
//!
//! This crate contains no UI toolkit dependencies.

pub mod catalog;
pub mod crypto;
pub mod device;
pub mod download;
pub mod error;
pub mod flash;
pub mod fus;
pub mod history;
pub mod meta;
pub mod renders;
pub mod updater;
pub mod xml;

pub use catalog::{
    BinaryFileInfo, CscDb, CscItem, DeviceCatalog, GalaxyCategory, GalaxyDevice,
    GalaxyTabSubCategory, ImeiDb, default_device_cache_path, delete_galaxy_cache,
    fetch_and_cache_galaxy_devices, load_galaxy_cache,
};
pub use crypto::extract_encrypted_to_folder;
pub use device::{
    AdbMdnsService, AdbTransport, BatteryStatus, ConnectedSamsungDevice, DeviceConnectionMode,
    DownloadModeSnapshot, adb_pair_and_connect_wireless, adb_reboot_download,
    extract_serial_from_mdns_instance, generate_adb_qr_session, list_adb_mdns_services,
    scan_connected_samsung_devices,
};
pub use download::{
    DownloadHandle, DownloadOptions, DownloadOutcome, DownloadTarget, JobStage, ProgressSnapshot,
    SegmentProgress, WorkerProgress, derive_output_filenames, download_and_decrypt,
};
pub use error::{AsgardError, FlashErrorCategory, FlashFailureReport, Result};
pub use flash::{
    DownloadModeReboot, FlashCscMode, FlashFirmwareSlots, FlashOptions, FlashProgressEvent,
    FlashSafetyIssue, FlashSlotKind, FlashStage, default_flash_options_ini_path,
    delete_flash_options_ini, execute_safe_flash, load_flash_options_ini,
    probe_download_mode_device, reboot_connected_to_download_mode, save_flash_options_ini,
    validate_flash_preflight, verify_package_md5,
};
pub use fus::resolve_binary_with_fallback;
pub use history::{
    Changelog, ChangelogLang, DecodedBuildCode, FirmwareUpdateType, HistoryItem, HistoryResult,
    fallback_csc_for_model, fetch_firmware_history, has_newer_build_in_history,
};
pub use meta::{
    ACCENT_DARK_RGB, ACCENT_LIGHT_RGB, APP_NAME, APP_VERSION, GITHUB_RELEASES_URL, GITHUB_REPO_URL,
};
pub use renders::{
    clear_render_index_cache, default_render_cache_dir, fetch_or_load_device_render_png,
    render_cache_key,
};
pub use updater::{AppUpdateInfo, check_app_update};
