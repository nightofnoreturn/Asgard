//! Async tasks for device catalog synchronization, build history, and binary lookup.

use std::sync::{Arc, Mutex};

use asgard_core::{
    ChangelogLang, DeviceCatalog, ImeiDb, clear_render_index_cache, default_device_cache_path,
    default_render_cache_dir, delete_galaxy_cache, fetch_and_cache_galaxy_devices,
    fetch_firmware_history, resolve_binary_with_fallback,
};

use crate::i18n::tp;
use crate::state::{FirmwareBinaryInfoState, SharedUiState};

/// Request parameters for fetching FUS binary metadata for a firmware build.
pub struct BinaryInfoRequest {
    pub cache_key: String,
    pub fw: String,
    pub model: String,
    pub csc: String,
    pub custom_imei: Option<String>,
    pub allow_mismatch: bool,
}

/// Downloads and caches the device catalog, refreshing `SharedUiState` on completion.
pub fn spawn_sync_galaxy_db(
    rt: &tokio::runtime::Runtime,
    shared: Arc<Mutex<SharedUiState>>,
    ctx: egui::Context,
    force_rebuild: bool,
) {
    if let Ok(mut guard) = shared.lock() {
        if guard.device_db_syncing {
            return;
        }
        guard.device_db_syncing = true;
        guard.device_db_error = None;
    }
    ctx.request_repaint();

    rt.spawn(async move {
        let cache_path = default_device_cache_path();
        if force_rebuild {
            let _ = delete_galaxy_cache(&cache_path);
            clear_render_index_cache(&default_render_cache_dir());
            if let Ok(mut guard) = shared.lock() {
                guard.device_renders.clear();
            }
        }

        match fetch_and_cache_galaxy_devices(&cache_path).await {
            Ok(cache) => {
                let count = cache.devices.len();
                let catalog = DeviceCatalog::from_cache(&cache);
                if let Ok(mut guard) = shared.lock() {
                    guard.device_catalog = catalog;
                    guard.device_catalog_revision = guard.device_catalog_revision.wrapping_add(1);
                    guard.device_db_syncing = false;
                    guard.device_db_error = None;
                    let locale = guard.active_locale;
                    guard.pending_toast =
                        Some(tp(locale, "browse.count.models", count as u64, &[]));
                }
            }
            Err(err) => {
                if let Ok(mut guard) = shared.lock() {
                    guard.device_db_syncing = false;
                    guard.device_db_error = Some(err.to_string());
                }
            }
        }
        ctx.request_repaint();
    });
}

/// Fetches firmware history and changelogs for the selected model and CSC region.
pub fn spawn_fetch_my_device_builds(
    rt: &tokio::runtime::Runtime,
    shared: Arc<Mutex<SharedUiState>>,
    ctx: egui::Context,
    model: String,
    region: String,
    lang: ChangelogLang,
) {
    let model = model.trim().to_ascii_uppercase();
    let region = region.trim().to_ascii_uppercase();
    if model.is_empty() || region.is_empty() {
        return;
    }

    if let Ok(mut guard) = shared.lock() {
        guard.my_device_builds_loading = true;
        guard.my_device_builds_error = None;
        guard.my_device_builds = None;
    }
    ctx.request_repaint();

    rt.spawn(async move {
        match fetch_firmware_history(&model, &region, lang).await {
            Ok(res) => {
                if let Ok(mut guard) = shared.lock() {
                    guard.my_device_builds_loading = false;
                    guard.my_device_builds_error = None;
                    guard.my_device_builds = Some(res);
                }
            }
            Err(err) => {
                if let Ok(mut guard) = shared.lock() {
                    guard.my_device_builds_loading = false;
                    guard.my_device_builds_error = Some(err.to_string());
                }
            }
        }
        ctx.request_repaint();
    });
}

/// Resolves FUS binary size and encryption metadata for the Firmware Information dialog.
pub fn spawn_fetch_firmware_binary_info(
    rt: &tokio::runtime::Runtime,
    shared: Arc<Mutex<SharedUiState>>,
    imei_db: Arc<ImeiDb>,
    ctx: egui::Context,
    req: BinaryInfoRequest,
) {
    if let Ok(mut guard) = shared.lock() {
        if matches!(
            guard.firmware_binary_info.get(&req.cache_key),
            Some(FirmwareBinaryInfoState::Loading)
        ) {
            return;
        }
        guard
            .firmware_binary_info
            .insert(req.cache_key.clone(), FirmwareBinaryInfoState::Loading);
    }
    ctx.request_repaint();

    rt.spawn(async move {
        let model_upper = req.model.trim().to_ascii_uppercase();
        let csc_upper = req.csc.trim().to_ascii_uppercase();
        let fw_upper = req.fw.trim().to_ascii_uppercase();
        let imei_opt = req
            .custom_imei
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());

        let result = resolve_binary_with_fallback(
            &fw_upper,
            &model_upper,
            &csc_upper,
            imei_opt,
            &imei_db,
            req.allow_mismatch,
        )
        .await;

        let next_state = match result {
            Ok((_, info)) => FirmwareBinaryInfoState::Ready(info),
            Err(_) => FirmwareBinaryInfoState::Unavailable,
        };

        if let Ok(mut guard) = shared.lock() {
            guard.firmware_binary_info.insert(req.cache_key, next_state);
        }
        ctx.request_repaint();
    });
}
