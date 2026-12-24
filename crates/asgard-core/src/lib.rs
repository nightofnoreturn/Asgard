//! Core domain, protocol, download, device bridge, and flashing library for Asgard.
//!
//! This crate contains no UI toolkit dependencies.

pub mod catalog;
pub mod device;
pub mod error;
pub mod meta;

pub use catalog::{BinaryFileInfo, CscDb, CscItem, ImeiDb};
pub use device::{
    AdbMdnsService, AdbTransport, BatteryStatus, ConnectedSamsungDevice, DeviceConnectionMode,
    DownloadModeSnapshot,
};
pub use error::{AsgardError, FlashErrorCategory, FlashFailureReport, Result};
pub use meta::{
    ACCENT_DARK_RGB, ACCENT_LIGHT_RGB, APP_NAME, APP_VERSION, GITHUB_RELEASES_URL, GITHUB_REPO_URL,
};
