//! Background Tokio task launchers bridging `asgard-core` operations to shared UI state.

pub mod catalog;
pub mod device;
pub mod download;
pub mod flash;
pub mod updater;

pub use catalog::{
    BinaryInfoRequest, spawn_fetch_firmware_binary_info, spawn_fetch_my_device_builds,
    spawn_sync_galaxy_db,
};
pub use device::{
    DeviceUpdateRequest, WirelessPairRequest, spawn_check_device_update, spawn_fetch_device_render,
    spawn_pair_wireless_device, spawn_scan_adb_devices, spawn_scan_mdns_services,
};
pub use download::{DownloadLaunchParams, spawn_firmware_download};
pub(crate) use flash::push_flash_log;
pub use flash::{
    spawn_flash_execution, spawn_probe_download_mode_device, spawn_reboot_to_download_mode,
    spawn_verify_flash_slot_md5,
};
pub use updater::spawn_check_app_update;
