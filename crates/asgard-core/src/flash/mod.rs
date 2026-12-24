//! Download Mode firmware flashing, preflight safety checks, and error classification.

pub mod config;
pub mod errors;
pub mod executor;
pub mod preflight;
pub mod reporter;
pub mod slots;
mod wake_lock;

pub use config::{
    FlashOptions, default_flash_options_ini_path, delete_flash_options_ini, load_flash_options_ini,
    save_flash_options_ini,
};
pub use executor::{
    execute_safe_flash, probe_download_mode_device, reboot_connected_to_download_mode,
    verify_package_md5,
};
pub use preflight::{FlashSafetyIssue, validate_flash_preflight};
pub use reporter::{FlashProgressEvent, FlashStage};
pub use samloader_odin::DownloadModeReboot;
pub use slots::{FlashCscMode, FlashFirmwareSlots, FlashSlotKind};
