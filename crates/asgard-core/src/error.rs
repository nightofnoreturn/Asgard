//! Base error types shared across `asgard-core`.

use std::fmt;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::catalog::BinaryFileInfo;

/// High-level category for a structured firmware flashing failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FlashErrorCategory {
    DeviceNotFound,
    UsbBusyOrDriver,
    UsbDisconnectedOrTimeout,
    PreflightBlocked,
    FirmwareCorrupted,
    Md5Mismatch,
    AuthOrAntiRollback,
    SuperPartitionFull,
    StorageWriteFailure,
    PartitionTableMismatch,
    HandshakeOrProtocol,
    Unknown,
}

/// Structured failure report carrying recovery guidance for UI dialogs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlashFailureReport {
    pub category: FlashErrorCategory,
    pub title: String,
    pub summary: String,
    pub recovery: String,
    pub technical_detail: String,
    pub data_written: bool,
}

impl FlashFailureReport {
    pub fn new(
        category: FlashErrorCategory,
        title: impl Into<String>,
        summary: impl Into<String>,
        recovery: impl Into<String>,
        technical_detail: impl Into<String>,
        data_written: bool,
    ) -> Self {
        Self {
            category,
            title: title.into(),
            summary: summary.into(),
            recovery: recovery.into(),
            technical_detail: technical_detail.into(),
            data_written,
        }
    }

    /// Formats the summary, recovery guidance, and optional technical details for display.
    pub fn dialog_body(&self) -> String {
        let mut out = format!("{}\n\nWhat to do next:\n{}", self.summary, self.recovery);
        if !self.technical_detail.is_empty() {
            out.push_str(&format!("\n\nDetails: {}", self.technical_detail));
        }
        out
    }
}

impl fmt::Display for FlashFailureReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.title, self.summary)
    }
}

/// Errors returned by `asgard-core` operations.
#[derive(Debug, Error)]
pub enum AsgardError {
    #[error("HTTP request failed: {0}")]
    Http(#[from] reqwest::Error),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("XML parse error: {0}")]
    XmlParse(#[from] roxmltree::Error),

    #[error("FUS server rejected authorization (HTTP 401)")]
    Unauthorized,

    #[error("Unexpected HTTP status {status}: {body}")]
    HttpStatus { status: u16, body: String },

    #[error("FUS server returned error status '{status}'")]
    FusStatus { status: String, raw: String },

    #[error("Invalid firmware string or firmware not found for this device/region (F01)")]
    InvalidFirmware,

    #[error("Invalid or rejected IMEI/serial number (408)")]
    InvalidImeiOrSerial,

    #[error("No binary file available for model {model} and region {region}")]
    NoBinaryFile { model: String, region: String },

    #[error("Firmware version mismatch: requested '{requested}', server returned '{served}'")]
    VersionMismatch {
        requested: String,
        served: String,
        info: Box<BinaryFileInfo>,
    },

    #[error("Version check failed: {0}")]
    VersionCheck(String),

    #[error("Cryptographic error: {0}")]
    Crypto(String),

    #[error("{kind} checksum mismatch: expected {expected}, got {actual}")]
    ChecksumMismatch {
        kind: &'static str,
        expected: String,
        actual: String,
    },

    #[error("Download paused by user")]
    Paused,

    #[error("Operation canceled by user")]
    Canceled,

    #[error("Flash error: {0}")]
    Flash(String),

    #[error("{0}")]
    FlashDetailed(Box<FlashFailureReport>),
}

/// Convenience result alias for `asgard-core`.
pub type Result<T> = std::result::Result<T, AsgardError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failure_report_formats_display_and_dialog_body() {
        let plain = FlashFailureReport::new(
            FlashErrorCategory::DeviceNotFound,
            "No device",
            "Device was not detected.",
            "Reconnect the USB cable.",
            "",
            false,
        );
        assert_eq!(plain.to_string(), "No device: Device was not detected.");
        assert_eq!(
            plain.dialog_body(),
            "Device was not detected.\n\nWhat to do next:\nReconnect the USB cable."
        );

        let detailed = FlashFailureReport::new(
            FlashErrorCategory::Md5Mismatch,
            "Checksum failed",
            "Package MD5 mismatch.",
            "Re-download the firmware package.",
            "expected abc, got def",
            false,
        );
        assert!(
            detailed
                .dialog_body()
                .contains("Details: expected abc, got def")
        );
    }
}
