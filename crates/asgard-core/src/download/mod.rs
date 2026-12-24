//! Multi-connection resumable download, verification, decryption, and extraction engine.

pub mod disk;
pub mod planner;
mod stages;
pub mod state;
pub mod throttle;
pub mod worker;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use reqwest::StatusCode;
use reqwest::header::{ACCEPT_RANGES, CONTENT_LENGTH};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tokio::sync::{Mutex, RwLock};
use tokio::task::{JoinHandle, JoinSet};

use crate::catalog::BinaryFileInfo;
use crate::error::{AsgardError, Result};
use crate::fus::{FusClient, PreparedDownload};
use stages::{DecryptContext, run_decrypt_stage, run_verify_stage};
use state::{ResumeInitParams, load_or_init_state, state_path_for};
use throttle::TokenBucket;
use worker::{SharedState, run_dynamic_worker};

pub use planner::{
    ClaimResult, DEFAULT_MIN_SPLIT, SegmentAssignment, SegmentPlanner, SegmentProgress,
    SegmentState,
};
pub use state::{
    DownloadOptions, DownloadOutcome, DownloadStateFile, DownloadTarget, JobStage,
    ProgressSnapshot, WorkerProgress, derive_output_filenames, part_path_for,
};
pub use throttle::DownloadHandle;

const STATE_FLUSH_INTERVAL: Duration = Duration::from_secs(1);

struct HeadInfo {
    prepared: PreparedDownload,
    content_md5: Option<String>,
    supports_range: bool,
}

struct DownloadPoolContext {
    fus: FusClient,
    target: DownloadTarget,
    enc_path: PathBuf,
    part_path: PathBuf,
    state_path: PathBuf,
    prepared: PreparedDownload,
    supports_range: bool,
    connections: usize,
    state_file: DownloadStateFile,
    planner: SegmentPlanner,
    handle: DownloadHandle,
}

/// Downloads, optionally verifies (single-pass CRC32 + MD5), and decrypts or extracts firmware.
///
/// Partial `.part` and `.asgard-state.json` files remain intact on pause, cancel, or transient
/// network failures so jobs can resume safely.
pub async fn download_and_decrypt<F>(
    mut fus: FusClient,
    target: DownloadTarget,
    options: DownloadOptions,
    handle: DownloadHandle,
    mut on_progress: F,
) -> Result<DownloadOutcome>
where
    F: FnMut(ProgressSnapshot) + Send + 'static,
{
    tokio::fs::create_dir_all(&options.output_dir).await?;
    if options.speed_limit_bps.is_some() {
        handle.set_speed_limit_bps(options.speed_limit_bps);
    }

    let (enc_name, dec_name) =
        derive_output_filenames(&target.info.file_name, &target.fw, &target.region);
    let enc_path = options.output_dir.join(&enc_name);
    let part_path = part_path_for(&enc_path);
    let state_path = state_path_for(&enc_path);
    let total_size = target.info.size;
    on_progress(empty_snapshot(JobStage::Preparing, 0, total_size));

    let head = prepare_cdn_head(&mut fus, &target.info, &target.region).await?;
    let init = ResumeInitParams {
        enc_path: &enc_path,
        part_path: &part_path,
        state_path: &state_path,
        target: &target,
        legacy: fus.mode().is_legacy(),
        content_md5: head.content_md5,
        supports_range: head.supports_range,
    };
    let (mut state_file, planner) = load_or_init_state(&init).await?;
    let resumed_from_bytes = planner.downloaded_bytes();
    let remaining = total_size.saturating_sub(resumed_from_bytes);

    if state_file.stage == JobStage::Downloading && !planner.is_complete() {
        disk::check_disk_space(&options.output_dir, total_size, remaining)?;
        disk::prepare_part_file(&part_path, total_size).await?;
        let ctx = DownloadPoolContext {
            fus,
            target: target.clone(),
            enc_path: enc_path.clone(),
            part_path,
            state_path: state_path.clone(),
            prepared: head.prepared,
            supports_range: head.supports_range,
            connections: options.connections,
            state_file,
            planner,
            handle,
        };
        state_file = run_download_pool(ctx, &mut on_progress).await?;
    } else if !tokio::fs::try_exists(&enc_path).await.unwrap_or(false)
        && tokio::fs::try_exists(&part_path).await.unwrap_or(false)
    {
        tokio::fs::rename(&part_path, &enc_path).await?;
    }

    let dec_ctx = DecryptContext {
        target: &target,
        enc_path: &enc_path,
        enc_name: &enc_name,
        dec_name: &dec_name,
        options: &options,
        state_path: &state_path,
        state_file: &mut state_file,
    };
    let (decrypted_path, extracted_dir) = finalize_download(dec_ctx, &mut on_progress).await?;
    Ok(DownloadOutcome {
        encrypted_path: enc_path,
        decrypted_path,
        extracted_dir,
        resumed_from_bytes,
        total_bytes: total_size,
    })
}

async fn finalize_download<F>(
    ctx: DecryptContext<'_>,
    on_progress: &mut F,
) -> Result<(Option<PathBuf>, Option<PathBuf>)>
where
    F: FnMut(ProgressSnapshot),
{
    if ctx.options.verify_checksums
        && matches!(
            ctx.state_file.stage,
            JobStage::Downloading | JobStage::Verifying
        )
    {
        run_verify_stage(ctx.enc_path, ctx.state_path, ctx.state_file, on_progress).await?;
    }

    let state_path = ctx.state_path.to_path_buf();
    let total = ctx.target.info.size;
    let out = if ctx.options.decrypt_after_download {
        run_decrypt_stage(ctx, on_progress).await?
    } else {
        (None, None)
    };

    let _ = tokio::fs::remove_file(&state_path).await;
    on_progress(empty_snapshot(JobStage::Completed, total, total));
    Ok(out)
}

async fn prepare_cdn_head(
    fus: &mut FusClient,
    info: &BinaryFileInfo,
    region: &str,
) -> Result<HeadInfo> {
    let mut prepared = fus.prepare_download(info, region, false).await?;
    let mut head_resp = fus
        .http()
        .head(&prepared.url)
        .headers(FusClient::cdn_headers(&prepared)?)
        .send()
        .await?;

    if head_resp.status() == StatusCode::UNAUTHORIZED || head_resp.status() == StatusCode::FORBIDDEN
    {
        prepared = fus.prepare_download(info, region, true).await?;
        head_resp = fus
            .http()
            .head(&prepared.url)
            .headers(FusClient::cdn_headers(&prepared)?)
            .send()
            .await?;
    }

    let headers = head_resp.headers();
    let content_md5 = headers
        .get("content-md5")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let supports_range = headers
        .get(ACCEPT_RANGES)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.eq_ignore_ascii_case("bytes"))
        || headers.get(CONTENT_LENGTH).is_some();

    Ok(HeadInfo {
        prepared,
        content_md5,
        supports_range,
    })
}

async fn run_download_pool<F>(
    mut ctx: DownloadPoolContext,
    on_progress: &mut F,
) -> Result<DownloadStateFile>
where
    F: FnMut(ProgressSnapshot),
{
    let total_size = ctx.target.info.size;
    let resumed_bytes = ctx.planner.downloaded_bytes();
    let worker_count = if ctx.supports_range && total_size >= DEFAULT_MIN_SPLIT {
        ctx.connections.clamp(1, 32)
    } else {
        1
    };

    let shared = Arc::new(SharedState {
        target: ctx.target,
        part_path: ctx.part_path.clone(),
        state_path: ctx.state_path,
        supports_range: ctx.supports_range,
        fus: Mutex::new(ctx.fus),
        prepared: RwLock::new(ctx.prepared),
        auth_epoch: AtomicU64::new(0),
        auth_refresh_lock: Mutex::new(()),
        planner: Mutex::new(ctx.planner),
        state_meta: ctx.state_file.clone(),
        downloaded_bytes: AtomicU64::new(resumed_bytes),
        active_connections: AtomicUsize::new(0),
        worker_downloaded: (0..worker_count).map(|_| AtomicU64::new(0)).collect(),
        worker_status: (0..worker_count)
            .map(|_| std::sync::Mutex::new("Connecting...".to_owned()))
            .collect(),
        handle: ctx.handle.clone(),
        limiter: Arc::new(TokenBucket::new(ctx.handle.speed_limit_atomic())),
    });

    let done = Arc::new(AtomicBool::new(false));
    let flusher = spawn_state_flusher(Arc::clone(&shared), Arc::clone(&done));
    let (reporter, mut prog_rx) =
        spawn_progress_reporter(Arc::clone(&shared), total_size, Arc::clone(&done));

    let first_error =
        drive_workers(Arc::clone(&shared), worker_count, &mut prog_rx, on_progress).await;

    done.store(true, Ordering::Relaxed);
    let _ = flusher.await;
    let _ = reporter.await;
    while let Ok(snap) = prog_rx.try_recv() {
        on_progress(snap);
    }

    let _ = shared.persist_state().await;
    ctx.state_file.segments = shared.planner.lock().await.to_saved();

    if ctx.handle.is_canceled() {
        return Err(AsgardError::Canceled);
    }
    if let Some(err) = first_error {
        return Err(err);
    }
    if ctx.handle.is_paused() {
        return Err(AsgardError::Paused);
    }

    if tokio::fs::try_exists(&ctx.enc_path).await.unwrap_or(false) {
        let _ = tokio::fs::remove_file(&ctx.enc_path).await;
    }
    tokio::fs::rename(&ctx.part_path, &ctx.enc_path).await?;
    Ok(ctx.state_file)
}

fn spawn_state_flusher(shared: Arc<SharedState>, done: Arc<AtomicBool>) -> JoinHandle<()> {
    tokio::spawn(async move {
        while !done.load(Ordering::Relaxed) {
            tokio::time::sleep(STATE_FLUSH_INTERVAL).await;
            let _ = shared.persist_state().await;
        }
    })
}

fn spawn_progress_reporter(
    shared: Arc<SharedState>,
    total_size: u64,
    done: Arc<AtomicBool>,
) -> (JoinHandle<()>, UnboundedReceiver<ProgressSnapshot>) {
    let (tx, rx) = unbounded_channel();
    let task = tokio::spawn(async move {
        let mut last_bytes = shared.downloaded_bytes.load(Ordering::Relaxed);
        let mut last_tick = Instant::now();
        while !done.load(Ordering::Relaxed) {
            tokio::time::sleep(Duration::from_millis(250)).await;
            let (committed, segments) = shared.snapshot_progress().await;
            let cur = committed.min(total_size);
            let now = Instant::now();
            let elapsed = now.duration_since(last_tick).as_secs_f64();
            let bps = if elapsed > 0.0 {
                ((cur.saturating_sub(last_bytes)) as f64 / elapsed) as u64
            } else {
                0
            };
            last_bytes = cur;
            last_tick = now;
            let _ = tx.send(ProgressSnapshot {
                stage: JobStage::Downloading,
                current_bytes: cur,
                total_bytes: total_size,
                bytes_per_sec: bps,
                active_connections: shared.active_connections.load(Ordering::Relaxed),
                segments,
                workers: shared.snapshot_workers(),
            });
        }
    });
    (task, rx)
}

async fn drive_workers<F>(
    shared: Arc<SharedState>,
    worker_count: usize,
    prog_rx: &mut UnboundedReceiver<ProgressSnapshot>,
    on_progress: &mut F,
) -> Option<AsgardError>
where
    F: FnMut(ProgressSnapshot),
{
    let mut join_set = JoinSet::new();
    for worker_id in 0..worker_count {
        let ws = Arc::clone(&shared);
        join_set.spawn(async move { run_dynamic_worker(ws, worker_id as u32).await });
    }

    let mut first_error = None;
    while !join_set.is_empty() {
        tokio::select! {
            Some(snap) = prog_rx.recv() => on_progress(snap),
            Some(res) = join_set.join_next() => {
                let err = match res {
                    Ok(Ok(())) => None,
                    Ok(Err(e)) => Some(e),
                    Err(je) => Some(AsgardError::Crypto(format!("worker panicked: {je}"))),
                };
                if let Some(e) = err
                    && first_error.is_none()
                {
                    first_error = Some(e);
                    shared.handle.abort_others();
                }
            }
        }
    }
    first_error
}

fn empty_snapshot(stage: JobStage, current_bytes: u64, total_bytes: u64) -> ProgressSnapshot {
    ProgressSnapshot {
        stage,
        current_bytes,
        total_bytes,
        bytes_per_sec: 0,
        active_connections: 0,
        segments: Vec::new(),
        workers: Vec::new(),
    }
}
