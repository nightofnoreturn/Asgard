//! Background Tokio tasks for Download Mode probing, rebooting, MD5 checks, and flashing.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use asgard_core::{
    AsgardError, DownloadModeReboot, FlashFirmwareSlots, FlashOptions, FlashProgressEvent,
    FlashSlotKind, FlashStage, adb_reboot_download, execute_safe_flash, probe_download_mode_device,
    reboot_connected_to_download_mode, verify_package_md5,
};

use crate::i18n::{flash_stage_label, t};
use crate::state::{FlashErrorDialogState, SharedUiState};

const MAX_FLASH_LOGS: usize = 250;

/// Appends a line to the ring-buffered flash log view.
pub(crate) fn push_flash_log(logs: &mut Vec<String>, msg: String) {
    if logs.len() >= MAX_FLASH_LOGS {
        logs.remove(0);
    }
    logs.push(msg);
}

/// Probes USB for a device currently in Download Mode.
pub fn spawn_probe_download_mode_device(
    rt: &tokio::runtime::Runtime,
    shared: Arc<Mutex<SharedUiState>>,
    ctx: egui::Context,
) {
    if let Ok(mut guard) = shared.lock() {
        if guard.flash.probing || guard.flash.flashing {
            return;
        }
        guard.flash.probing = true;
    }

    rt.spawn(async move {
        let res = probe_download_mode_device().await;
        if let Ok(mut guard) = shared.lock() {
            guard.flash.probing = false;
            match res {
                Ok(Some(snap)) => {
                    guard.flash.device_connected = true;
                    guard.flash.device_info = Some(snap);
                }
                Ok(None) | Err(_) => {
                    guard.flash.device_connected = false;
                    guard.flash.device_info = None;
                }
            }
        }
        ctx.request_repaint();
    });
}

/// Reboots an attached device to Download Mode via ADB when ready, else direct protocol.
pub fn spawn_reboot_to_download_mode(
    rt: &tokio::runtime::Runtime,
    shared: Arc<Mutex<SharedUiState>>,
    ctx: egui::Context,
) {
    let adb_serial = if let Ok(mut guard) = shared.lock() {
        if guard.flash.rebooting_to_dl || guard.flash.flashing {
            return;
        }
        guard.flash.rebooting_to_dl = true;
        guard
            .connected_devices
            .iter()
            .find(|d| d.is_adb_ready())
            .map(|d| d.device_id.clone())
    } else {
        return;
    };
    ctx.request_repaint();

    rt.spawn(async move {
        let res = if let Some(serial) = adb_serial {
            let adb_res = tokio::task::spawn_blocking(move || adb_reboot_download(Some(&serial)))
                .await
                .ok()
                .and_then(Result::ok);
            if adb_res.is_some() {
                Ok(DownloadModeReboot::Sent)
            } else {
                reboot_connected_to_download_mode().await
            }
        } else {
            reboot_connected_to_download_mode().await
        };

        match res {
            Ok(outcome) => {
                if let Ok(mut guard) = shared.lock() {
                    let (log_msg, toast_key) = match outcome {
                        DownloadModeReboot::AlreadyInDownloadMode => (
                            "Device is already in Download Mode.",
                            "flash.toast.already_dl_short",
                        ),
                        DownloadModeReboot::Sent => (
                            "Reboot command sent. Waiting for Download Mode...",
                            "flash.toast.rebooting_dl",
                        ),
                    };
                    push_flash_log(&mut guard.flash.logs, log_msg.to_owned());
                    guard.pending_toast = Some(t(guard.active_locale, toast_key).to_owned());
                }
                ctx.request_repaint();
                tokio::time::sleep(Duration::from_secs(3)).await;
                if let Ok(Some(snap)) = probe_download_mode_device().await
                    && let Ok(mut guard) = shared.lock()
                {
                    guard.flash.device_connected = true;
                    guard.flash.device_info = Some(snap);
                }
            }
            Err(err) => {
                if let Ok(mut guard) = shared.lock() {
                    let msg = err.to_string();
                    push_flash_log(&mut guard.flash.logs, msg.clone());
                    guard.pending_toast = Some(msg);
                }
            }
        }
        if let Ok(mut guard) = shared.lock() {
            guard.flash.rebooting_to_dl = false;
        }
        ctx.request_repaint();
    });
}

/// Verifies a firmware slot archive's embedded MD5 trailer without blocking rendering.
pub fn spawn_verify_flash_slot_md5(
    rt: &tokio::runtime::Runtime,
    shared: Arc<Mutex<SharedUiState>>,
    ctx: egui::Context,
    slot: FlashSlotKind,
    path: PathBuf,
) {
    let session_gen = if let Ok(mut guard) = shared.lock() {
        if guard.flash.flashing || !guard.flash.verifying_md5_slots.insert(slot) {
            return;
        }
        guard.flash.session_gen
    } else {
        return;
    };

    let fname = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("package")
        .to_owned();
    let is_md5 = fname.to_ascii_lowercase().ends_with(".md5");
    if is_md5 && let Ok(mut guard) = shared.lock() {
        push_flash_log(
            &mut guard.flash.logs,
            format!("Checking MD5 ({}): {fname}...", slot.label()),
        );
    }
    ctx.request_repaint();

    rt.spawn(async move {
        let res = if is_md5 {
            verify_package_md5(&path).await
        } else {
            Ok(())
        };
        if let Ok(mut guard) = shared.lock() {
            if guard.flash.session_gen != session_gen {
                return;
            }
            guard.flash.verifying_md5_slots.remove(&slot);
            match res {
                Ok(()) => {
                    let line = if is_md5 {
                        guard.flash.verified_md5_paths.insert(path.clone());
                        format!("MD5 OK: {fname}")
                    } else {
                        format!("Added {}: {fname}", slot.label())
                    };
                    push_flash_log(&mut guard.flash.logs, line);
                    guard.flash.pending_md5_results.push((slot, path, Ok(())));
                }
                Err(err) => {
                    push_flash_log(
                        &mut guard.flash.logs,
                        format!("MD5 error: {fname} is invalid"),
                    );
                    guard
                        .flash
                        .pending_md5_results
                        .push((slot, path, Err(err.to_string())));
                }
            }
        }
        ctx.request_repaint();
    });
}

fn apply_flash_event(shared: &Arc<Mutex<SharedUiState>>, ev: FlashProgressEvent) {
    let Ok(mut guard) = shared.lock() else {
        return;
    };
    match ev {
        FlashProgressEvent::Stage(st) => guard.flash.stage = st,
        FlashProgressEvent::Log(msg) => {
            guard.flash.active_log_line = Some(msg.clone());
            push_flash_log(&mut guard.flash.logs, msg);
        }
        FlashProgressEvent::DeviceInfo(snap) => {
            guard.flash.device_connected = true;
            guard.flash.device_info = Some(snap);
        }
        FlashProgressEvent::FlashTotal { total_bytes, .. } => {
            guard.flash.total_bytes = total_bytes;
            guard.flash.current_bytes = 0;
        }
        FlashProgressEvent::Md5Start { size, .. } => {
            guard.flash.current_bytes = 0;
            guard.flash.total_bytes = size;
        }
        FlashProgressEvent::BytesProgress { current, total } => {
            guard.flash.current_bytes = current;
            guard.flash.total_bytes = total;
        }
        FlashProgressEvent::PartitionStart { .. }
        | FlashProgressEvent::PartitionDone(_)
        | FlashProgressEvent::Md5Done(_) => {}
    }
}

/// Runs the safe flashing pipeline and streams progress events into shared UI state.
pub fn spawn_flash_execution(
    rt: &tokio::runtime::Runtime,
    shared: Arc<Mutex<SharedUiState>>,
    ctx: egui::Context,
    slots: FlashFirmwareSlots,
    options: FlashOptions,
) {
    let verified_paths = if let Ok(mut guard) = shared.lock() {
        if guard.flash.flashing || guard.flash.is_verifying_md5() {
            return;
        }
        guard.flash.flashing = true;
        guard.flash.stage = FlashStage::Preparing;
        guard.flash.active_log_line = None;
        guard.flash.current_bytes = 0;
        guard.flash.total_bytes = 0;
        guard.flash.logs.clear();
        guard.flash.pending_error_dialog = None;
        guard.flash.pending_complete_dialog = None;
        guard.flash.verified_md5_paths.clone()
    } else {
        return;
    };
    ctx.request_repaint();

    rt.spawn(async move {
        let ev_shared = Arc::clone(&shared);
        let ev_ctx = ctx.clone();
        let result = execute_safe_flash(slots, options, verified_paths, move |ev| {
            apply_flash_event(&ev_shared, ev);
            ev_ctx.request_repaint();
        })
        .await;

        if let Ok(mut guard) = shared.lock() {
            guard.flash.flashing = false;
            match result {
                Ok(()) => {
                    let locale = guard.active_locale;
                    guard.flash.stage = FlashStage::Completed;
                    guard.flash.active_log_line =
                        Some(flash_stage_label(FlashStage::Completed, locale).to_owned());
                    if options.device_info_only {
                        guard.pending_toast =
                            Some(t(locale, "flash.toast.device_info_done").to_owned());
                    } else {
                        let key = if options.auto_reboot {
                            "flash.dialog.complete.auto_reboot"
                        } else {
                            "flash.dialog.complete.manual_reboot"
                        };
                        guard.flash.pending_complete_dialog = Some(t(locale, key).to_owned());
                    }
                }
                Err(err) => {
                    let dlg = match err {
                        AsgardError::FlashDetailed(report) => FlashErrorDialogState::from(*report),
                        other => FlashErrorDialogState::from_plain(other.to_string()),
                    };
                    guard.flash.stage = FlashStage::Failed;
                    guard.flash.active_log_line = None;
                    push_flash_log(
                        &mut guard.flash.logs,
                        format!("Error: {} — {}", dlg.title, dlg.body),
                    );
                    guard.flash.pending_error_dialog = Some(dlg);
                }
            }
        }
        ctx.request_repaint();
    });
}
