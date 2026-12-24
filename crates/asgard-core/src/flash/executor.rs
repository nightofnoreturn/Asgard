//! High-level device probing, Download Mode reboot, MD5 checking, and safe flash runner.

use std::collections::HashSet;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use samloader_odin::futures::io::AllowStdIo;
use samloader_odin::samloader_pit::PitData;
use samloader_odin::usb::{UsbBackendOption, detect_device};
use samloader_odin::{
    DeviceInfo, DownloadModeReboot, FlashRequest, OdinConnection, RebootMode, reboot_download,
    verify_md5_footer, with_progress,
};

use crate::device::DownloadModeSnapshot;
use crate::error::{AsgardError, FlashErrorCategory, FlashFailureReport, Result};
use crate::flash::config::FlashOptions;
use crate::flash::errors::{
    classify_flash_error, classify_odin_error, classify_transport_error, md5_failure_report,
    preflight_failure_report,
};
use crate::flash::preflight::{
    FlashSafetyIssue, extract_binary_from_build, validate_flash_preflight,
};
use crate::flash::reporter::{AsgardFlashReporter, FlashProgressEvent, FlashStage};
use crate::flash::slots::{FlashFirmwareSlots, FlashSlotKind};
use crate::flash::wake_lock::SystemWakeLock;

static FLASH_RUN_LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();

/// Selects the default Download Mode transport backend for the host platform.
pub fn default_usb_backend() -> UsbBackendOption {
    #[cfg(target_os = "windows")]
    {
        UsbBackendOption::Vcom
    }
    #[cfg(not(target_os = "windows"))]
    {
        UsbBackendOption::Nusb
    }
}

fn snapshot_from_device_info(info: &DeviceInfo) -> DownloadModeSnapshot {
    let binary_version = info
        .bootloader_version
        .as_deref()
        .and_then(extract_binary_from_build);
    DownloadModeSnapshot {
        model: info.model.clone(),
        sales_code: info.sales_code.clone(),
        bootloader_version: info.bootloader_version.clone(),
        serial_number: info.serial_number.clone(),
        storage_capacity_gb: info.storage_capacity_gb,
        storage_vendor: info.storage_vendor.clone(),
        provisioning_status: info.provisioning_status.clone(),
        temperature: info.temperature,
        binary_version,
    }
}

/// Checks if a device is connected in Download Mode and reads `DVIF` metadata when available.
pub async fn probe_download_mode_device() -> Result<Option<DownloadModeSnapshot>> {
    match detect_device(default_usb_backend(), false).await {
        Ok(true) => {}
        Ok(false) | Err(_) => return Ok(None),
    }

    let Ok(mut conn) = OdinConnection::connect(default_usb_backend(), false).await else {
        return Ok(Some(DownloadModeSnapshot::default()));
    };
    let snapshot = match conn.query_device_info().await {
        Ok(info) => snapshot_from_device_info(&info),
        Err(_) => DownloadModeSnapshot::default(),
    };
    Ok(Some(snapshot))
}

/// Reboots a normal-mode USB device into Download Mode via modem AT command.
pub async fn reboot_connected_to_download_mode() -> Result<DownloadModeReboot> {
    reboot_download(default_usb_backend())
        .await
        .map_err(|e| AsgardError::FlashDetailed(Box::new(classify_transport_error(&e, false))))
}

/// Verifies a `.tar.md5` footer checksum; plain `.tar` files pass immediately.
pub async fn verify_package_md5(path: &Path) -> Result<()> {
    let fname = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("package")
        .to_owned();
    if !fname.to_ascii_lowercase().ends_with(".md5") {
        return Ok(());
    }
    let file = File::open(path)?;
    Box::pin(verify_md5_footer(AllowStdIo::new(file), &fname))
        .await
        .map_err(|e| {
            AsgardError::FlashDetailed(Box::new(md5_failure_report(&fname, &e.to_string())))
        })
}

/// Executes a preflight-validated firmware flash workflow (or read-only DeviceInfo check).
pub async fn execute_safe_flash<F>(
    slots: FlashFirmwareSlots,
    options: FlashOptions,
    already_verified_md5: HashSet<PathBuf>,
    on_event: F,
) -> Result<()>
where
    F: FnMut(FlashProgressEvent) + Send + 'static,
{
    let run_lock = FLASH_RUN_LOCK.get_or_init(|| tokio::sync::Mutex::new(()));
    let _run_guard = run_lock.lock().await;
    let reporter = Arc::new(AsgardFlashReporter::new(on_event));

    let fut = async {
        if options.device_info_only {
            return execute_device_info_only(&reporter).await;
        }
        run_flash_workflow(&slots, options, &already_verified_md5, &reporter).await
    };

    Box::pin(with_progress(Arc::clone(&reporter), fut)).await
}

async fn run_flash_workflow(
    slots: &FlashFirmwareSlots,
    options: FlashOptions,
    already_verified_md5: &HashSet<PathBuf>,
    reporter: &AsgardFlashReporter,
) -> Result<()> {
    let _wake_lock = SystemWakeLock::acquire();
    let packages = slots.selected_packages();
    if packages.is_empty() {
        return Err(AsgardError::FlashDetailed(Box::new(
            preflight_failure_report("Select at least one binary package".to_owned()),
        )));
    }
    for issue in validate_flash_preflight(slots, None) {
        if let FlashSafetyIssue::Blocked(msg) = issue {
            return Err(AsgardError::FlashDetailed(Box::new(
                preflight_failure_report(msg),
            )));
        }
    }

    if options.verify_md5 {
        verify_pending_md5(&packages, already_verified_md5, reporter).await?;
    }

    reporter.emit(FlashProgressEvent::Stage(FlashStage::Preparing));
    reporter.emit(FlashProgressEvent::Log(
        "Indexing firmware packages...".into(),
    ));
    let opened = open_package_readers(&packages)?;
    let reboot_mode = if options.auto_reboot {
        RebootMode::Normal
    } else {
        RebootMode::None
    };
    let prepared = Box::pin(
        FlashRequest::new()
            .packages(opened)
            .reboot_mode(reboot_mode)
            .prepare(),
    )
    .await
    .map_err(|e| AsgardError::FlashDetailed(Box::new(classify_flash_error(&e, false))))?;

    reporter.emit(FlashProgressEvent::Stage(FlashStage::Connecting));
    reporter.emit(FlashProgressEvent::Log(
        "Connecting to Download Mode device...".into(),
    ));
    let mut connection = OdinConnection::connect(default_usb_backend(), false)
        .await
        .map_err(|e| AsgardError::FlashDetailed(Box::new(classify_transport_error(&e, false))))?;
    validate_connected_device(&mut connection, slots, reporter).await?;

    reporter.emit(FlashProgressEvent::Stage(FlashStage::Handshake));
    let session = Box::pin(connection.begin_session())
        .await
        .map_err(|e| AsgardError::FlashDetailed(Box::new(classify_odin_error(&e, false))))?;

    reporter.emit(FlashProgressEvent::Stage(FlashStage::Flashing));
    Box::pin(prepared.execute(session)).await.map_err(|e| {
        AsgardError::FlashDetailed(Box::new(classify_flash_error(
            &e,
            reporter.has_started_writing(),
        )))
    })?;

    reporter.emit(FlashProgressEvent::Stage(FlashStage::Completed));
    reporter.emit(FlashProgressEvent::Log("All threads completed".into()));
    Ok(())
}

async fn verify_pending_md5(
    packages: &[(FlashSlotKind, PathBuf)],
    already_verified_md5: &HashSet<PathBuf>,
    reporter: &AsgardFlashReporter,
) -> Result<()> {
    let needs_md5: Vec<&PathBuf> = packages
        .iter()
        .map(|(_, p)| p)
        .filter(|p| {
            !already_verified_md5.contains(*p)
                && p.file_name()
                    .and_then(|s| s.to_str())
                    .is_some_and(|n| n.to_ascii_lowercase().ends_with(".md5"))
        })
        .collect();
    if needs_md5.is_empty() {
        return Ok(());
    }
    reporter.emit(FlashProgressEvent::Stage(FlashStage::VerifyingMd5));
    for path in needs_md5 {
        Box::pin(verify_package_md5(path)).await?;
    }
    Ok(())
}

fn open_package_readers(
    packages: &[(FlashSlotKind, PathBuf)],
) -> Result<Vec<(String, AllowStdIo<File>)>> {
    let mut opened = Vec::with_capacity(packages.len());
    for (_, path) in packages {
        let fname = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("package.tar")
            .to_owned();
        let file = File::open(path).map_err(|e| {
            AsgardError::FlashDetailed(Box::new(FlashFailureReport::new(
                FlashErrorCategory::FirmwareCorrupted,
                "Cannot open firmware file",
                format!("Failed to open \"{fname}\"."),
                "Verify the file still exists and is readable, then load it again.",
                e.to_string(),
                false,
            )))
        })?;
        opened.push((fname, AllowStdIo::new(file)));
    }
    Ok(opened)
}

async fn validate_connected_device(
    connection: &mut OdinConnection,
    slots: &FlashFirmwareSlots,
    reporter: &AsgardFlashReporter,
) -> Result<()> {
    let Ok(dev_info) = connection.query_device_info().await else {
        return Ok(());
    };
    let snap = snapshot_from_device_info(&dev_info);
    reporter.emit(FlashProgressEvent::DeviceInfo(snap.clone()));
    for issue in validate_flash_preflight(slots, Some(&snap)) {
        match issue {
            FlashSafetyIssue::Warning(msg) => {
                reporter.emit(FlashProgressEvent::Log(format!("Warning: {msg}")));
            }
            FlashSafetyIssue::Blocked(msg) => {
                return Err(AsgardError::FlashDetailed(Box::new(
                    preflight_failure_report(msg),
                )));
            }
        }
    }
    Ok(())
}

async fn execute_device_info_only(reporter: &AsgardFlashReporter) -> Result<()> {
    reporter.emit(FlashProgressEvent::Stage(FlashStage::Connecting));
    reporter.emit(FlashProgressEvent::Log(
        "DeviceInfo only: reading device details (no flash)...".into(),
    ));

    let mut connection = OdinConnection::connect(default_usb_backend(), false)
        .await
        .map_err(|e| AsgardError::FlashDetailed(Box::new(classify_transport_error(&e, false))))?;
    if let Ok(dev_info) = connection.query_device_info().await {
        reporter.emit(FlashProgressEvent::DeviceInfo(snapshot_from_device_info(
            &dev_info,
        )));
        for (label, val) in dev_info.fields() {
            reporter.emit(FlashProgressEvent::Log(format!("{label}: {val}")));
        }
    }

    reporter.emit(FlashProgressEvent::Stage(FlashStage::Handshake));
    let mut session = Box::pin(connection.begin_session())
        .await
        .map_err(|e| AsgardError::FlashDetailed(Box::new(classify_odin_error(&e, false))))?;

    reporter.emit(FlashProgressEvent::Log(format!(
        "Bootloader protocol v{} (LZ4: {})",
        session.bootloader_protocol_version(),
        session.is_lz4_supported()
    )));
    if let Ok(sinfo) = session.dump_device_info().await {
        for (label, val) in [
            ("Session Model", sinfo.model),
            ("Session CSC", sinfo.sales_code),
            ("Session Carrier", sinfo.carrier),
        ] {
            if let Some(v) = val {
                reporter.emit(FlashProgressEvent::Log(format!("{label}: {v}")));
            }
        }
    }
    if let Ok(pit_bytes) = session.receive_pit_info().await
        && let Ok(pit) = PitData::from_bytes(&pit_bytes)
    {
        reporter.emit(FlashProgressEvent::Log(format!(
            "PIT: {} ({} partitions)",
            pit.project_name,
            pit.entries.len()
        )));
    }

    let _ = session.finish(RebootMode::None).await;
    reporter.emit(FlashProgressEvent::Stage(FlashStage::Completed));
    reporter.emit(FlashProgressEvent::Log(
        "DeviceInfo check completed (no data written)".into(),
    ));
    Ok(())
}
