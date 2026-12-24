//! Background Tokio tasks for device scanning, renders, update checks, and wireless pairing.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use asgard_core::{
    AdbTransport, ChangelogLang, ConnectedSamsungDevice, adb_pair_and_connect_wireless,
    default_render_cache_dir, fetch_firmware_history, fetch_or_load_device_render_png,
    has_newer_build_in_history, list_adb_mdns_services, probe_download_mode_device,
    render_cache_key, scan_connected_samsung_devices,
};

use crate::i18n::{t, tf};
use crate::state::{DeviceRenderState, PairAttemptMode, SharedUiState};

/// Request parameters for checking firmware updates on a connected device.
#[derive(Debug, Clone)]
pub struct DeviceUpdateRequest {
    pub device_id: String,
    pub model: String,
    pub region: String,
    pub installed_build: Option<String>,
    pub lang: ChangelogLang,
    pub mark_checked: bool,
}

/// Request parameters for pairing with a wireless ADB endpoint.
#[derive(Debug, Clone)]
pub struct WirelessPairRequest {
    pub address: String,
    pub code: String,
    pub mode: PairAttemptMode,
    pub device_name_hint: Option<String>,
}

async fn fetch_and_decode_render(model: String, color_code: Option<String>) -> DeviceRenderState {
    let cache_dir = default_render_cache_dir();
    let Some(png_bytes) =
        fetch_or_load_device_render_png(&model, color_code.as_deref(), &cache_dir).await
    else {
        return DeviceRenderState::Unavailable;
    };

    let decoded = tokio::task::spawn_blocking(move || {
        image::load_from_memory_with_format(&png_bytes, image::ImageFormat::Png)
            .ok()
            .map(|img| {
                let rgba = img.to_rgba8();
                (rgba.width(), rgba.height(), rgba.into_raw())
            })
    })
    .await
    .ok()
    .flatten();

    match decoded {
        Some((width, height, rgba)) => DeviceRenderState::Ready {
            width,
            height,
            rgba,
        },
        None => DeviceRenderState::Unavailable,
    }
}

/// Downloads and decodes the official render PNG for a device model and optional color SKU.
pub fn spawn_fetch_device_render(
    rt: &tokio::runtime::Runtime,
    shared: Arc<Mutex<SharedUiState>>,
    ctx: egui::Context,
    model: String,
    color_code: Option<String>,
) {
    let key = render_cache_key(&model, color_code.as_deref());
    if key.is_empty() {
        return;
    }
    if let Ok(mut guard) = shared.lock() {
        if guard.device_renders.contains_key(&key) {
            return;
        }
        guard
            .device_renders
            .insert(key.clone(), DeviceRenderState::Loading);
    }
    ctx.request_repaint();

    rt.spawn(async move {
        let next_state = fetch_and_decode_render(model, color_code).await;
        if let Ok(mut guard) = shared.lock() {
            guard.device_renders.insert(key, next_state);
        }
        ctx.request_repaint();
    });
}

/// Checks firmware history for a connected device and flags whether a newer build exists.
pub fn spawn_check_device_update(
    rt: &tokio::runtime::Runtime,
    shared: Arc<Mutex<SharedUiState>>,
    ctx: egui::Context,
    req: DeviceUpdateRequest,
) {
    let model = req.model.trim().to_ascii_uppercase();
    let region = req.region.trim().to_ascii_uppercase();
    if req.device_id.is_empty() || model.is_empty() || region.is_empty() {
        return;
    }
    if let Ok(mut guard) = shared.lock() {
        let entry = guard
            .device_updates
            .entry(req.device_id.clone())
            .or_default();
        if entry.loading {
            return;
        }
        entry.loading = true;
        entry.error = None;
    }
    ctx.request_repaint();

    rt.spawn(async move {
        let result = fetch_firmware_history(&model, &region, req.lang).await;
        if let Ok(mut guard) = shared.lock() {
            let entry = guard.device_updates.entry(req.device_id).or_default();
            entry.loading = false;
            entry.checked = entry.checked || req.mark_checked;
            match result {
                Ok(res) => {
                    let newer = req
                        .installed_build
                        .as_deref()
                        .and_then(|cur| has_newer_build_in_history(&res, cur));
                    entry.update_available = newer.is_some();
                    let latest = newer.cloned().or_else(|| res.items.first().cloned());
                    entry.latest_build = latest.as_ref().map(|i| i.build.clone());
                    entry.latest_item = latest;
                    entry.region_used = Some(region);
                    entry.history = Some(res);
                    entry.error = None;
                }
                Err(err) => {
                    entry.error = Some(err.to_string());
                }
            }
        }
        ctx.request_repaint();
    });
}

fn store_detected_devices(
    guard: &mut SharedUiState,
    mut detected: Vec<ConnectedSamsungDevice>,
) -> (bool, Vec<(String, String, Option<String>)>) {
    if guard.flash.device_connected
        && !detected
            .iter()
            .any(ConnectedSamsungDevice::is_download_mode)
        && let Some(ref snap) = guard.flash.device_info
    {
        detected.push(ConnectedSamsungDevice::from_download_mode_snapshot(snap));
    }

    let changed = guard.connected_devices != detected;
    if changed {
        guard.connected_devices = detected.clone();
    }

    let mut pending_renders = Vec::new();
    for dev in &detected {
        if !dev.can_open_device_page() {
            continue;
        }
        let key = render_cache_key(&dev.model, dev.color_code.as_deref());
        if !key.is_empty() && !guard.device_renders.contains_key(&key) {
            guard
                .device_renders
                .insert(key.clone(), DeviceRenderState::Loading);
            pending_renders.push((key, dev.model.clone(), dev.color_code.clone()));
        }
    }
    (changed, pending_renders)
}

/// Scans connected USB/Wi-Fi devices and probes Download Mode hardware when idle.
pub fn spawn_scan_adb_devices(
    rt: &tokio::runtime::Runtime,
    shared: Arc<Mutex<SharedUiState>>,
    ctx: egui::Context,
) {
    if let Ok(mut guard) = shared.lock() {
        if guard.usb_scanning {
            return;
        }
        guard.usb_scanning = true;
    }

    rt.spawn(async move {
        let mut detected = tokio::task::spawn_blocking(scan_connected_samsung_devices)
            .await
            .unwrap_or_default();

        let (should_probe, cached_snap) = if let Ok(mut guard) = shared.lock() {
            if guard.flash.flashing || guard.flash.probing {
                (false, guard.flash.device_info.clone())
            } else {
                guard.flash.probing = true;
                (true, None)
            }
        } else {
            (false, None)
        };

        let dl_snap = if should_probe {
            probe_download_mode_device().await.ok().flatten()
        } else {
            cached_snap
        };
        if let Some(ref snap) = dl_snap {
            detected.push(ConnectedSamsungDevice::from_download_mode_snapshot(snap));
        }

        let (changed, pending_renders) = if let Ok(mut guard) = shared.lock() {
            guard.usb_scanning = false;
            if should_probe {
                guard.flash.probing = false;
                guard.flash.device_connected = dl_snap.is_some();
                guard.flash.device_info = dl_snap;
            }
            store_detected_devices(&mut guard, detected)
        } else {
            (false, Vec::new())
        };
        if changed {
            ctx.request_repaint();
        }
        for (key, model, color_code) in pending_renders {
            let next_state = fetch_and_decode_render(model, color_code).await;
            if let Ok(mut guard) = shared.lock() {
                guard.device_renders.insert(key, next_state);
            }
            ctx.request_repaint();
        }
    });
}

/// Queries the local ADB server for wireless TLS pairing and connect mDNS services.
pub fn spawn_scan_mdns_services(
    rt: &tokio::runtime::Runtime,
    shared: Arc<Mutex<SharedUiState>>,
    ctx: egui::Context,
) {
    if let Ok(mut guard) = shared.lock() {
        if guard.wireless_pair.mdns_scanning {
            return;
        }
        guard.wireless_pair.mdns_scanning = true;
    }

    rt.spawn(async move {
        let services = tokio::task::spawn_blocking(list_adb_mdns_services)
            .await
            .unwrap_or_default();
        let mut changed = false;
        if let Ok(mut guard) = shared.lock() {
            guard.wireless_pair.mdns_scanning = false;
            if guard.wireless_pair.mdns_services != services {
                guard.wireless_pair.mdns_services = services;
                changed = true;
            }
        }
        if changed {
            ctx.request_repaint();
        }
    });
}

fn finish_pair_error(guard: &mut SharedUiState, my_gen: u64, raw: &str, fallback: &str) {
    if guard.wireless_pair.pair_gen == my_gen {
        guard.wireless_pair.pairing = false;
        guard.wireless_pair.active_mode = PairAttemptMode::None;
    }
    let clean = raw.trim();
    let msg = if !clean.is_empty() && clean.chars().count() <= 56 {
        clean.to_owned()
    } else {
        fallback.to_owned()
    };
    guard.pending_toast = Some(msg);
}

fn finish_pair_success(
    guard: &mut SharedUiState,
    my_gen: u64,
    mode: PairAttemptMode,
    hint: Option<&str>,
    detected: Option<Vec<ConnectedSamsungDevice>>,
) -> Vec<(String, String, Option<String>)> {
    if guard.wireless_pair.pair_gen == my_gen {
        guard.wireless_pair.pairing = false;
        guard.wireless_pair.active_mode = PairAttemptMode::None;
        if mode == PairAttemptMode::Qr {
            guard.wireless_pair.qr_paired = true;
        }
    }

    let wifi_name = detected.as_ref().and_then(|list| {
        list.iter()
            .find(|d| d.is_adb_ready() && d.transport == AdbTransport::Wifi)
            .map(|d| {
                guard
                    .device_catalog
                    .find_by_model(&d.model)
                    .map(|c| c.marketing_name.clone())
                    .unwrap_or_else(|| d.display_title().to_owned())
            })
    });
    let paired_name = wifi_name
        .or_else(|| {
            hint.map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        })
        .unwrap_or_else(|| t(guard.active_locale, "common.device").to_owned());
    guard.pending_toast = Some(tf(
        guard.active_locale,
        "pair.toast.paired",
        &[("device", &paired_name)],
    ));

    detected
        .map(|list| store_detected_devices(guard, list).1)
        .unwrap_or_default()
}

/// Pairs with a wireless ADB endpoint using a 6-digit code or QR session credentials.
pub fn spawn_pair_wireless_device(
    rt: &tokio::runtime::Runtime,
    shared: Arc<Mutex<SharedUiState>>,
    ctx: egui::Context,
    req: WirelessPairRequest,
) {
    let my_gen = if let Ok(mut guard) = shared.lock() {
        if guard.wireless_pair.pairing {
            return;
        }
        guard.wireless_pair.pair_gen = guard.wireless_pair.pair_gen.wrapping_add(1).max(1);
        guard.wireless_pair.pairing = true;
        guard.wireless_pair.active_mode = req.mode;
        if req.mode == PairAttemptMode::Qr {
            guard.wireless_pair.qr_paired = false;
        }
        guard.wireless_pair.pair_gen
    } else {
        return;
    };
    ctx.request_repaint();

    rt.spawn(async move {
        let addr = req.address;
        let code = req.code;
        let timed = tokio::time::timeout(
            Duration::from_secs(18),
            tokio::task::spawn_blocking(move || {
                let res = adb_pair_and_connect_wireless(&addr, &code);
                let detected = res.is_ok().then(scan_connected_samsung_devices);
                (res, detected)
            }),
        )
        .await;

        let pending_renders = if let Ok(mut guard) = shared.lock() {
            match timed {
                Ok(Ok((Ok(_), detected))) => finish_pair_success(
                    &mut guard,
                    my_gen,
                    req.mode,
                    req.device_name_hint.as_deref(),
                    detected,
                ),
                Ok(Ok((Err(err), _))) => {
                    let fb = t(guard.active_locale, "pair.toast.failed");
                    finish_pair_error(&mut guard, my_gen, &err, fb);
                    Vec::new()
                }
                Ok(Err(err)) => {
                    let fb = t(guard.active_locale, "pair.toast.failed");
                    finish_pair_error(&mut guard, my_gen, &err.to_string(), fb);
                    Vec::new()
                }
                Err(_) => {
                    let fb = t(guard.active_locale, "pair.toast.timeout");
                    finish_pair_error(&mut guard, my_gen, fb, fb);
                    Vec::new()
                }
            }
        } else {
            Vec::new()
        };
        ctx.request_repaint();

        for (key, model, color_code) in pending_renders {
            let next_state = fetch_and_decode_render(model, color_code).await;
            if let Ok(mut guard) = shared.lock() {
                guard.device_renders.insert(key, next_state);
            }
            ctx.request_repaint();
        }
    });
}
