//! Maps `samloader-odin` transport, LOKE, protocol, and flash errors into actionable reports.

use samloader_odin::usb::TransportError;
use samloader_odin::{FlashError, LokeError, OdinError};

use crate::error::{FlashErrorCategory, FlashFailureReport};

pub fn preflight_failure_report(msg: String) -> FlashFailureReport {
    FlashFailureReport::new(
        FlashErrorCategory::PreflightBlocked,
        "Flash blocked for safety",
        msg.clone(),
        "Verify the selected firmware files match your connected device's model \
         and bootloader binary level before flashing.",
        msg,
        false,
    )
}

pub fn md5_failure_report(fname: &str, detail: &str) -> FlashFailureReport {
    FlashFailureReport::new(
        FlashErrorCategory::Md5Mismatch,
        "Invalid firmware checksum",
        format!("{fname} failed MD5 integrity verification and may be corrupted or incomplete."),
        "Re-download or re-extract the firmware archive instead of disabling MD5 verification.",
        detail.to_owned(),
        false,
    )
}

pub fn classify_transport_error(err: &TransportError, data_written: bool) -> FlashFailureReport {
    let detail = err.to_string();
    match err {
        TransportError::DeviceNotFound => FlashFailureReport::new(
            FlashErrorCategory::DeviceNotFound,
            "Download Mode device not found",
            "No compatible device was detected in Download Mode.",
            "Boot the device into Download Mode (or trigger reboot via ADB), \
             ensure USB drivers are installed, and retry.",
            detail,
            false,
        ),
        TransportError::NormalModeDeviceNotFound => FlashFailureReport::new(
            FlashErrorCategory::DeviceNotFound,
            "Device not connected",
            "No compatible device was detected over USB.",
            "Connect the device with a reliable USB data cable, unlock the screen, and retry.",
            detail,
            false,
        ),
        TransportError::DeviceAccess(_)
        | TransportError::NoUsableInterface
        | TransportError::Setup(_, _) => FlashFailureReport::new(
            FlashErrorCategory::UsbBusyOrDriver,
            "USB port busy or blocked",
            "Asgard could not claim the Download Mode USB or serial interface.",
            "Close any other flashing or sync tools holding the COM/USB port, \
             then unplug and reconnect the cable in Download Mode.",
            detail,
            data_written,
        ),
        TransportError::Timeout | TransportError::ShortWrite { .. } => {
            transport_timeout_report(detail, data_written)
        }
        TransportError::UnknownBackend(_) => FlashFailureReport::new(
            FlashErrorCategory::UsbBusyOrDriver,
            "USB backend unavailable",
            "The configured USB transport backend is not enabled in this build.",
            "Check your installation and USB backend configuration, then retry.",
            detail,
            false,
        ),
        _ => FlashFailureReport::new(
            FlashErrorCategory::UsbDisconnectedOrTimeout,
            "USB transport error",
            "USB communication with the device failed.",
            "Check the USB cable and drivers, close conflicting tools, and retry.",
            detail,
            data_written,
        ),
    }
}

fn transport_timeout_report(detail: String, data_written: bool) -> FlashFailureReport {
    if data_written {
        FlashFailureReport::new(
            FlashErrorCategory::UsbDisconnectedOrTimeout,
            "USB connection lost mid-flash",
            "Data transfer timed out or disconnected while flashing.",
            "Leave the device in Download Mode, plug the cable directly into a host USB port \
             (avoid hubs), and flash the firmware again.",
            detail,
            true,
        )
    } else {
        FlashFailureReport::new(
            FlashErrorCategory::UsbDisconnectedOrTimeout,
            "USB communication timed out",
            "The device stopped responding before any partitions were written.",
            "Reconnect the USB cable or try another USB port in Download Mode, then retry.",
            detail,
            false,
        )
    }
}

pub fn classify_loke_error(err: &LokeError, data_written: bool) -> FlashFailureReport {
    let detail = err.to_string();
    let (cat, title, summary, recovery, written) = match err {
        LokeError::AuthFailure => (
            FlashErrorCategory::AuthOrAntiRollback,
            "Bootloader rejected signature (SW REV / Auth)",
            "The bootloader rejected the firmware signature or binary revision (FAIL! Auth).",
            "Ensure the firmware is official, matches your exact model, \
             and has an equal or newer bootloader binary level (B-number).",
            data_written,
        ),
        LokeError::WriteProtection => (
            FlashErrorCategory::StorageWriteFailure,
            "Partition is write-protected",
            "The bootloader refused to write to a protected partition (FAIL! WP).",
            "Verify lock status and confirm the archive does not target a locked partition.",
            data_written,
        ),
        LokeError::EraseFailure => (
            FlashErrorCategory::StorageWriteFailure,
            "Flash storage erase failed",
            "The bootloader failed to erase a storage block (FAIL! Erase).",
            "Keep the device in Download Mode, switch to a direct USB port, and retry.",
            true,
        ),
        LokeError::WriteFailure => (
            FlashErrorCategory::StorageWriteFailure,
            "Flash storage write failed",
            "The bootloader failed while writing internal storage (FAIL! Write).",
            "Keep the device in Download Mode and re-flash the complete official package set.",
            true,
        ),
        LokeError::SizeLimitExceeded | LokeError::PartitionSizeExceeded => (
            FlashErrorCategory::PartitionTableMismatch,
            "Image exceeds partition size",
            "A firmware image is larger than its target partition on the device.",
            "Verify the firmware matches your exact model variant and PIT layout.",
            data_written,
        ),
        LokeError::Ext4Error => (
            FlashErrorCategory::FirmwareCorrupted,
            "Corrupt filesystem or sparse image",
            "The bootloader rejected an invalid ext4 or sparse image (FAIL! Ext4).",
            "Re-download and re-extract the archive with MD5 verification enabled.",
            data_written,
        ),
        LokeError::PitGptMismatch | LokeError::PartitionNotFound | LokeError::InvalidBinary => (
            FlashErrorCategory::PartitionTableMismatch,
            "Partition layout mismatch",
            "The firmware archive does not match the device partition table (PIT/GPT).",
            "Confirm all BL/AP/CP/CSC files come from the same build for your exact model.",
            data_written,
        ),
        LokeError::UnsupportedDeviceType => (
            FlashErrorCategory::StorageWriteFailure,
            "Unsupported storage device type",
            "The bootloader reported an unsupported flash storage type.",
            "Use an official firmware package built for this hardware generation.",
            data_written,
        ),
        _ => (
            FlashErrorCategory::StorageWriteFailure,
            "Bootloader reported failure",
            "The LOKE bootloader aborted the operation.",
            "Check the device screen for a red bootloader error line and retry with \
             matching official firmware.",
            data_written,
        ),
    };
    FlashFailureReport::new(cat, title, summary, recovery, detail, written)
}

pub fn classify_odin_error(err: &OdinError, data_written: bool) -> FlashFailureReport {
    let detail = err.to_string();
    match err {
        OdinError::Loke(loke) => classify_loke_error(loke, data_written),
        OdinError::Transport(t) => classify_transport_error(t, data_written),
        OdinError::HandshakeMismatch { .. } | OdinError::InvalidResponse(_) => {
            FlashFailureReport::new(
                FlashErrorCategory::HandshakeOrProtocol,
                "Protocol handshake or response error",
                "The device did not return the expected Download Mode protocol message.",
                "Re-enter Download Mode cleanly, close other USB tools, reconnect, and retry.",
                detail,
                data_written,
            )
        }
        OdinError::SliceTooLarge { .. } => FlashFailureReport::new(
            FlashErrorCategory::FirmwareCorrupted,
            "Firmware slice exceeds bootloader buffer",
            "A partition slice exceeded the maximum staging memory allowed by the bootloader.",
            "Verify the firmware files are official and uncorrupted, then retry.",
            detail,
            data_written,
        ),
        OdinError::DeviceInfoUnavailable | OdinError::DeviceInfoParseFailed(_) => {
            FlashFailureReport::new(
                FlashErrorCategory::HandshakeOrProtocol,
                "Device diagnostics unavailable",
                "Could not read Download Mode diagnostics from the device.",
                "Some bootloaders omit full diagnostics. Reconnect in Download Mode and retry.",
                detail,
                false,
            )
        }
        OdinError::InvalidSalesCode(_) => FlashFailureReport::new(
            FlashErrorCategory::PreflightBlocked,
            "Invalid CSC / sales code",
            "The target CSC sales code must be 3 alphanumeric ASCII characters.",
            "Check the selected CSC package filename and try again.",
            detail,
            false,
        ),
        _ => FlashFailureReport::new(
            FlashErrorCategory::Unknown,
            "Download Mode protocol error",
            "An unexpected protocol error occurred.",
            "Keep the device in Download Mode, reconnect USB, and retry.",
            detail,
            data_written,
        ),
    }
}

pub fn classify_flash_error(err: &FlashError, data_written: bool) -> FlashFailureReport {
    let detail = err.to_string();
    match err {
        FlashError::SuperSizeCheckFailed(_) => FlashFailureReport::new(
            FlashErrorCategory::SuperPartitionFull,
            "Super partition has insufficient free space",
            "The dynamic `super` partition cannot fit the new OS image while preserving data \
             with HOME_CSC.",
            "Keep the device in Download Mode (nothing was flashed yet). Back up your data, \
             then select the regular `CSC_` package instead of `HOME_CSC_` for a clean install.",
            detail,
            false,
        ),
        FlashError::ArchiveCorrupted(pkg, _)
        | FlashError::Lz4Header(pkg, _)
        | FlashError::FileReadFailed(pkg, _) => FlashFailureReport::new(
            FlashErrorCategory::FirmwareCorrupted,
            "Corrupted or unreadable firmware package",
            format!("Could not read valid firmware data from \"{pkg}\"."),
            "Re-download and re-extract the official archive with MD5 verification enabled.",
            detail,
            data_written,
        ),
        FlashError::CrossArchiveInconsistency => FlashFailureReport::new(
            FlashErrorCategory::FirmwareCorrupted,
            "Mismatched firmware packages",
            "The selected BL, AP, CP, and CSC archives do not match (download-list.txt mismatch).",
            "Load all slots from the same extracted firmware folder.",
            detail,
            false,
        ),
        FlashError::PitUnpackFailed(_)
        | FlashError::PartitionNotFound(_)
        | FlashError::PartitionIdNotFound(_)
        | FlashError::SkipTargetNotFound(_) => FlashFailureReport::new(
            FlashErrorCategory::PartitionTableMismatch,
            "Incompatible partition table (PIT)",
            "The firmware files could not be matched to the device's PIT partition table.",
            "Confirm the downloaded firmware matches your exact model number.",
            detail,
            false,
        ),
        FlashError::PartitionTooSmall(part) => FlashFailureReport::new(
            FlashErrorCategory::PartitionTableMismatch,
            "Partition too small for firmware image",
            format!("The \"{part}\" partition on the device is smaller than the image."),
            "Verify the firmware matches your exact device model and storage configuration.",
            detail,
            false,
        ),
        FlashError::VbmetaRewriteFailed(part, _) => FlashFailureReport::new(
            FlashErrorCategory::FirmwareCorrupted,
            "Failed to process vbmeta image",
            format!("Could not read or process \"{part}\" while preparing the flash."),
            "Re-extract the official firmware package and try again.",
            detail,
            false,
        ),
        FlashError::Odin(odin_err) => classify_odin_error(odin_err, data_written),
        _ => FlashFailureReport::new(
            FlashErrorCategory::Unknown,
            "Flash failed",
            "An unexpected error interrupted the flash workflow.",
            "Keep the device in Download Mode, check the Flash log for details, and retry.",
            detail,
            data_written,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_flash_loke_and_transport_errors() {
        let super_err = FlashError::SuperSizeCheckFailed(OdinError::Loke(LokeError::General(-1)));
        let super_rep = classify_flash_error(&super_err, true);
        assert_eq!(super_rep.category, FlashErrorCategory::SuperPartitionFull);
        assert!(!super_rep.data_written);
        assert!(super_rep.recovery.contains("CSC_"));

        let auth_rep = classify_loke_error(&LokeError::AuthFailure, true);
        assert_eq!(auth_rep.category, FlashErrorCategory::AuthOrAntiRollback);
        assert!(auth_rep.data_written);
        assert!(auth_rep.title.contains("Auth"));

        let timeout_before = classify_transport_error(&TransportError::Timeout, false);
        assert_eq!(
            timeout_before.category,
            FlashErrorCategory::UsbDisconnectedOrTimeout
        );
        assert!(!timeout_before.data_written);

        let timeout_mid = classify_odin_error(&OdinError::Transport(TransportError::Timeout), true);
        assert_eq!(
            timeout_mid.category,
            FlashErrorCategory::UsbDisconnectedOrTimeout
        );
        assert!(timeout_mid.data_written);
        assert!(timeout_mid.recovery.contains("Download Mode"));

        let no_iface = classify_transport_error(&TransportError::NoUsableInterface, false);
        assert_eq!(no_iface.category, FlashErrorCategory::UsbBusyOrDriver);

        let setup_err = TransportError::Setup(
            "claim failed".into(),
            Box::new(std::io::Error::other("busy")),
        );
        let setup_rep = classify_transport_error(&setup_err, false);
        assert_eq!(setup_rep.category, FlashErrorCategory::UsbBusyOrDriver);
    }
}
