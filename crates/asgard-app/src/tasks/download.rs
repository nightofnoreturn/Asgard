//! Async download launcher bridging `asgard_core::download_and_decrypt` to UI state.

use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use asgard_core::{
    AsgardError, DownloadHandle, DownloadOptions, DownloadOutcome, DownloadTarget, ImeiDb,
    JobStage, ProgressSnapshot, derive_output_filenames, download_and_decrypt,
    resolve_binary_with_fallback,
};

use crate::format::{current_local_ymd, save_downloads_history};
use crate::state::{DownloadJobRecord, SharedUiState};

/// Launch parameters for starting or resuming a firmware download job.
pub struct DownloadLaunchParams {
    pub job_id: u64,
    pub fw: String,
    pub model: String,
    pub region: String,
    pub custom_imei: Option<String>,
    pub allow_mismatch: bool,
    pub options: DownloadOptions,
    pub handle: DownloadHandle,
}

/// Resolves FUS binary info and runs download, verification, decryption, and extraction.
pub fn spawn_firmware_download(
    rt: &tokio::runtime::Runtime,
    shared: Arc<Mutex<SharedUiState>>,
    imei_db: Arc<ImeiDb>,
    ctx: egui::Context,
    params: DownloadLaunchParams,
) {
    rt.spawn(async move {
        run_download_task(shared, imei_db, ctx, params).await;
    });
}

async fn run_download_task(
    shared: Arc<Mutex<SharedUiState>>,
    imei_db: Arc<ImeiDb>,
    ctx: egui::Context,
    params: DownloadLaunchParams,
) {
    let model = params.model.trim().to_ascii_uppercase();
    let region = params.region.trim().to_ascii_uppercase();
    let fw = params.fw.trim().to_ascii_uppercase();
    let imei_opt = params
        .custom_imei
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let resolved = resolve_binary_with_fallback(
        &fw,
        &model,
        &region,
        imei_opt,
        &imei_db,
        params.allow_mismatch,
    )
    .await;

    if params.handle.is_canceled() {
        remove_job(&shared, params.job_id);
        ctx.request_repaint();
        return;
    }
    if params.handle.is_paused() {
        mark_job_paused(&shared, params.job_id);
        ctx.request_repaint();
        return;
    }

    let (fus, info) = match resolved {
        Ok(pair) => pair,
        Err(err) => {
            mark_job_failed(&shared, params.job_id, err.to_string());
            ctx.request_repaint();
            return;
        }
    };

    let (_, dec_name) = derive_output_filenames(&info.file_name, &fw, &region);
    let clean_name = if params.options.extract_to_folder {
        dec_name
            .strip_suffix(".zip")
            .unwrap_or(&dec_name)
            .to_owned()
    } else {
        dec_name
    };
    let package_total = info.size;
    update_job_metadata(&shared, params.job_id, &clean_name, package_total);
    ctx.request_repaint();

    let prog_shared = Arc::clone(&shared);
    let prog_ctx = ctx.clone();
    let job_id = params.job_id;
    let target = DownloadTarget {
        info,
        model: model.clone(),
        region: region.clone(),
        fw: fw.clone(),
    };

    let result = download_and_decrypt(fus, target, params.options, params.handle, move |snap| {
        apply_progress_snapshot(&prog_shared, job_id, snap);
        prog_ctx.request_repaint();
    })
    .await;

    match result {
        Ok(outcome) => {
            let meta = (params.job_id, clean_name, model, region, fw, package_total);
            record_download_completion(&shared, meta, outcome);
        }
        Err(AsgardError::Paused) => mark_job_paused(&shared, params.job_id),
        Err(AsgardError::Canceled) => remove_job(&shared, params.job_id),
        Err(err) => mark_job_failed(&shared, params.job_id, err.to_string()),
    }
    ctx.request_repaint();
}

fn update_job_metadata(
    shared: &Arc<Mutex<SharedUiState>>,
    job_id: u64,
    clean_name: &str,
    package_total: u64,
) {
    if let Ok(mut guard) = shared.lock()
        && let Some(job) = guard.active_downloads.iter_mut().find(|j| j.id == job_id)
    {
        job.file_name = clean_name.to_owned();
        job.package_size = package_total;
        if job.total_bytes == 0 {
            job.total_bytes = package_total;
        }
    }
}

fn apply_progress_snapshot(
    shared: &Arc<Mutex<SharedUiState>>,
    job_id: u64,
    snap: ProgressSnapshot,
) {
    if let Ok(mut guard) = shared.lock()
        && let Some(job) = guard.active_downloads.iter_mut().find(|j| j.id == job_id)
    {
        job.stage = snap.stage;
        job.current_bytes = snap.current_bytes;
        job.total_bytes = snap.total_bytes;
        job.bytes_per_sec = snap.bytes_per_sec;
        job.active_connections = snap.active_connections;
        if !snap.segments.is_empty() {
            job.segments = snap.segments;
        } else if snap.stage != JobStage::Downloading {
            job.segments.clear();
        }
        if !snap.workers.is_empty() {
            job.workers = snap.workers;
        } else if snap.stage != JobStage::Downloading {
            job.workers.clear();
        }
    }
}

fn record_download_completion(
    shared: &Arc<Mutex<SharedUiState>>,
    meta: (u64, String, String, String, String, u64),
    outcome: DownloadOutcome,
) {
    let (job_id, file_name, model, region, fw_string, package_total) = meta;
    let out_path = outcome
        .extracted_dir
        .or(outcome.decrypted_path)
        .unwrap_or(outcome.encrypted_path);
    let completed_unix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let completed_ymd = current_local_ymd();
    let final_size = outcome.total_bytes.max(package_total);

    if let Ok(mut guard) = shared.lock() {
        let mut should_remove = false;
        if let Some(job) = guard.active_downloads.iter_mut().find(|j| j.id == job_id) {
            job.stage = JobStage::Completed;
            job.paused = false;
            job.failed_error = None;
            job.package_size = final_size;
            job.current_bytes = final_size;
            job.total_bytes = final_size;
            job.bytes_per_sec = 0;
            job.active_connections = 0;
            job.segments.clear();
            job.workers.clear();
            job.completed_output = Some(out_path.clone());
            should_remove = !job.window_open;
        }
        guard.completed_downloads.insert(
            0,
            DownloadJobRecord {
                id: job_id,
                file_name,
                model,
                region,
                fw_string,
                total_bytes: final_size,
                output_path: out_path,
                completed_unix,
                completed_ymd,
            },
        );
        save_downloads_history(&guard.completed_downloads);
        guard.newly_completed_count = guard.newly_completed_count.saturating_add(1);
        if should_remove {
            guard.active_downloads.retain(|j| j.id != job_id);
        }
    }
}

fn mark_job_paused(shared: &Arc<Mutex<SharedUiState>>, job_id: u64) {
    if let Ok(mut guard) = shared.lock()
        && let Some(job) = guard.active_downloads.iter_mut().find(|j| j.id == job_id)
    {
        job.paused = true;
        job.bytes_per_sec = 0;
        job.active_connections = 0;
        for w in &mut job.workers {
            w.status = "Disconnected".to_owned();
        }
    }
}

fn mark_job_failed(shared: &Arc<Mutex<SharedUiState>>, job_id: u64, err: String) {
    if let Ok(mut guard) = shared.lock()
        && let Some(job) = guard.active_downloads.iter_mut().find(|j| j.id == job_id)
    {
        job.failed_error = Some(err);
        job.bytes_per_sec = 0;
        job.active_connections = 0;
        for w in &mut job.workers {
            w.status = "Disconnected".to_owned();
        }
    }
}

fn remove_job(shared: &Arc<Mutex<SharedUiState>>, job_id: u64) {
    if let Ok(mut guard) = shared.lock() {
        guard.active_downloads.retain(|j| j.id != job_id);
    }
}
