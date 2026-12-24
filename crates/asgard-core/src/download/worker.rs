//! Concurrent HTTP range workers with retry backoff and auth refresh.

use std::io::SeekFrom;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use reqwest::header::RANGE;
use reqwest::{Client, Response, StatusCode};
use tokio::io::{AsyncSeekExt, AsyncWriteExt};
use tokio::sync::{Mutex, RwLock};

use crate::download::planner::{
    ClaimResult, DEFAULT_MIN_SPLIT, SegmentAssignment, SegmentPlanner, SegmentProgress,
};
use crate::download::state::{
    DownloadStateFile, DownloadTarget, WorkerProgress, write_state_atomic,
};
use crate::download::throttle::{DownloadHandle, TokenBucket, retry_backoff};
use crate::error::{AsgardError, Result};
use crate::fus::{FusClient, PreparedDownload};

const STREAM_CHUNK_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_SEGMENT_RETRIES: usize = 60;

struct ActiveConnGuard<'a>(&'a AtomicUsize);

impl Drop for ActiveConnGuard<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

enum FetchOutcome {
    Ready(Response, SegmentAssignment),
    Retry,
    Abort(AsgardError),
}

pub(crate) struct SharedState {
    pub(crate) target: DownloadTarget,
    pub(crate) part_path: PathBuf,
    pub(crate) state_path: PathBuf,
    pub(crate) supports_range: bool,
    pub(crate) fus: Mutex<FusClient>,
    pub(crate) prepared: RwLock<PreparedDownload>,
    pub(crate) auth_epoch: AtomicU64,
    pub(crate) auth_refresh_lock: Mutex<()>,
    pub(crate) planner: Mutex<SegmentPlanner>,
    pub(crate) state_meta: DownloadStateFile,
    pub(crate) downloaded_bytes: AtomicU64,
    pub(crate) active_connections: AtomicUsize,
    pub(crate) worker_downloaded: Vec<AtomicU64>,
    pub(crate) worker_status: Vec<std::sync::Mutex<String>>,
    pub(crate) handle: DownloadHandle,
    pub(crate) limiter: Arc<TokenBucket>,
}

impl SharedState {
    pub(crate) fn set_worker_status(&self, worker_id: usize, status: &str) {
        if let Some(cell) = self.worker_status.get(worker_id)
            && let Ok(mut guard) = cell.lock()
            && *guard != status
        {
            guard.clear();
            guard.push_str(status);
        }
    }

    pub(crate) fn snapshot_workers(&self) -> Vec<WorkerProgress> {
        self.worker_downloaded
            .iter()
            .enumerate()
            .map(|(idx, bytes)| {
                let status = self
                    .worker_status
                    .get(idx)
                    .and_then(|m| m.lock().ok())
                    .map(|s| s.clone())
                    .unwrap_or_else(|| "Disconnected".to_owned());
                WorkerProgress {
                    id: idx + 1,
                    downloaded: bytes.load(Ordering::Relaxed),
                    status,
                }
            })
            .collect()
    }

    pub(crate) async fn snapshot_progress(&self) -> (u64, Vec<SegmentProgress>) {
        let guard = self.planner.lock().await;
        (guard.downloaded_bytes(), guard.snapshot())
    }

    pub(crate) async fn persist_state(&self) -> Result<()> {
        let segments = {
            let guard = self.planner.lock().await;
            guard.to_saved()
        };
        let mut snapshot = self.state_meta.clone();
        snapshot.segments = segments;
        write_state_atomic(&self.state_path, &snapshot).await
    }

    async fn refresh_auth_if_needed(&self, seen_epoch: u64) -> Result<(u64, PreparedDownload)> {
        let _guard = self.auth_refresh_lock.lock().await;
        let current_epoch = self.auth_epoch.load(Ordering::SeqCst);
        if current_epoch != seen_epoch {
            let prep = self.prepared.read().await.clone();
            return Ok((current_epoch, prep));
        }

        let new_prep = {
            let mut fus = self.fus.lock().await;
            fus.prepare_download(&self.target.info, &self.target.region, true)
                .await?
        };
        *self.prepared.write().await = new_prep.clone();
        let next_epoch = current_epoch + 1;
        self.auth_epoch.store(next_epoch, Ordering::SeqCst);
        Ok((next_epoch, new_prep))
    }
}

/// Builds a dedicated HTTP/1.1 keep-alive client reused across dynamically assigned segments.
fn build_worker_http_client() -> Result<Client> {
    Ok(Client::builder()
        .http1_only()
        .connect_timeout(Duration::from_secs(20))
        .tcp_keepalive(Duration::from_secs(30))
        .pool_max_idle_per_host(1)
        .redirect(reqwest::redirect::Policy::limited(10))
        .build()?)
}

pub(crate) async fn run_dynamic_worker(shared: Arc<SharedState>, worker_id: u32) -> Result<()> {
    let wid = worker_id as usize;
    shared.set_worker_status(wid, "Connecting...");
    let client = build_worker_http_client()
        .inspect_err(|_| shared.set_worker_status(wid, "Disconnected"))?;
    let mut file = tokio::fs::OpenOptions::new()
        .write(true)
        .open(&shared.part_path)
        .await
        .inspect_err(|_| shared.set_worker_status(wid, "Disconnected"))?;

    let mut retries = 0usize;
    loop {
        if shared.handle.should_stop() {
            shared.set_worker_status(wid, "Disconnected");
            let _ = file.flush().await;
            return Ok(());
        }
        let Some(assign) = next_assignment(&shared, worker_id).await else {
            if shared.planner.lock().await.is_complete() {
                shared.set_worker_status(wid, "Complete");
                let _ = file.flush().await;
                return Ok(());
            }
            shared.set_worker_status(wid, "Waiting...");
            shared
                .handle
                .sleep_interruptible(Duration::from_millis(250))
                .await;
            continue;
        };
        let (resp, active_assign) =
            match send_range_request(&shared, &client, worker_id, assign, &mut retries).await? {
                FetchOutcome::Ready(r, a) => (r, a),
                FetchOutcome::Retry => continue,
                FetchOutcome::Abort(err) => return Err(err),
            };
        let (made_progress, stream_err) =
            stream_segment_to_disk(&shared, worker_id, &mut file, resp, active_assign).await?;
        if made_progress {
            retries = 0;
        }
        let _ = file.flush().await;
        shared.planner.lock().await.release(worker_id);
        if shared.handle.should_stop() {
            shared.set_worker_status(wid, "Disconnected");
            return Ok(());
        }
        if let Some(err) = stream_err
            && let FetchOutcome::Abort(e) = handle_retryable(&shared, wid, &mut retries, err).await
        {
            return Err(e);
        }
    }
}

async fn next_assignment(shared: &SharedState, worker_id: u32) -> Option<SegmentAssignment> {
    let mut guard = shared.planner.lock().await;
    if guard.is_complete() {
        return None;
    }
    guard.assign(worker_id, Instant::now())
}

async fn send_range_request(
    shared: &SharedState,
    client: &Client,
    worker_id: u32,
    mut assign: SegmentAssignment,
    retries: &mut usize,
) -> Result<FetchOutcome> {
    let wid = worker_id as usize;
    let seen_epoch = shared.auth_epoch.load(Ordering::SeqCst);
    let prepared = shared.prepared.read().await.clone();
    let mut headers = FusClient::cdn_headers(&prepared)?;

    if shared.supports_range {
        let range_val = format!("bytes={}-{}", assign.from, assign.to.saturating_sub(1));
        headers.insert(
            RANGE,
            range_val
                .parse()
                .map_err(|e| AsgardError::Crypto(format!("invalid range header: {e}")))?,
        );
    } else if assign.from > 0 {
        let total = shared.target.info.size;
        let mut guard = shared.planner.lock().await;
        *guard = SegmentPlanner::new(total, DEFAULT_MIN_SPLIT);
        assign = guard
            .assign(worker_id, Instant::now())
            .unwrap_or(SegmentAssignment { from: 0, to: total });
        shared.downloaded_bytes.store(0, Ordering::Relaxed);
    }

    shared.set_worker_status(wid, "Sending GET...");
    let response = match client.get(&prepared.url).headers(headers).send().await {
        Ok(resp) => resp,
        Err(err) => {
            shared.planner.lock().await.release(worker_id);
            return Ok(handle_retryable(shared, wid, retries, AsgardError::Http(err)).await);
        }
    };

    classify_cdn_response(shared, worker_id, response, assign, seen_epoch, retries).await
}

async fn classify_cdn_response(
    shared: &SharedState,
    worker_id: u32,
    response: Response,
    assign: SegmentAssignment,
    seen_epoch: u64,
    retries: &mut usize,
) -> Result<FetchOutcome> {
    let wid = worker_id as usize;
    let status = response.status();
    if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
        shared.planner.lock().await.release(worker_id);
        if *retries >= MAX_SEGMENT_RETRIES {
            shared.set_worker_status(wid, "Disconnected");
            return Ok(FetchOutcome::Abort(AsgardError::Unauthorized));
        }
        *retries += 1;
        shared.set_worker_status(wid, "Refreshing auth...");
        if let Err(err) = shared.refresh_auth_if_needed(seen_epoch).await {
            shared.set_worker_status(wid, "Disconnected");
            return Ok(FetchOutcome::Abort(err));
        }
        return Ok(FetchOutcome::Retry);
    }

    if status == StatusCode::TOO_MANY_REQUESTS || status.is_server_error() {
        shared.planner.lock().await.release(worker_id);
        let err = AsgardError::HttpStatus {
            status: status.as_u16(),
            body: "CDN retry budget exhausted".into(),
        };
        return Ok(handle_retryable(shared, wid, retries, err).await);
    }

    if !(status == StatusCode::PARTIAL_CONTENT || (status == StatusCode::OK && assign.from == 0)) {
        shared.planner.lock().await.release(worker_id);
        shared.set_worker_status(wid, "Disconnected");
        return Ok(FetchOutcome::Abort(AsgardError::HttpStatus {
            status: status.as_u16(),
            body: format!("unexpected CDN status {status} for offset {}", assign.from),
        }));
    }

    Ok(FetchOutcome::Ready(response, assign))
}

async fn handle_retryable(
    shared: &SharedState,
    wid: usize,
    retries: &mut usize,
    err: AsgardError,
) -> FetchOutcome {
    if *retries >= MAX_SEGMENT_RETRIES {
        shared.set_worker_status(wid, "Disconnected");
        return FetchOutcome::Abort(err);
    }
    *retries += 1;
    shared.set_worker_status(wid, "Reconnecting...");
    shared
        .handle
        .sleep_interruptible(retry_backoff(*retries))
        .await;
    FetchOutcome::Retry
}

async fn stream_segment_to_disk(
    shared: &SharedState,
    worker_id: u32,
    file: &mut tokio::fs::File,
    response: Response,
    assign: SegmentAssignment,
) -> Result<(bool, Option<AsgardError>)> {
    let wid = worker_id as usize;
    shared.set_worker_status(wid, "Connected");
    file.seek(SeekFrom::Start(assign.from)).await?;
    let mut offset = assign.from;

    shared.active_connections.fetch_add(1, Ordering::Relaxed);
    let _conn_guard = ActiveConnGuard(&shared.active_connections);
    let mut stream = response.bytes_stream();
    let mut stream_err = None;
    let mut marked_receiving = false;

    loop {
        if shared.handle.should_stop() {
            break;
        }
        let next_chunk = match tokio::time::timeout(STREAM_CHUNK_TIMEOUT, stream.next()).await {
            Ok(Some(res)) => res,
            Ok(None) => break,
            Err(_) => {
                stream_err = Some(AsgardError::Io(std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    "CDN stream stalled",
                )));
                break;
            }
        };
        let chunk = match next_chunk {
            Ok(c) => c,
            Err(e) => {
                stream_err = Some(AsgardError::Http(e));
                break;
            }
        };
        if chunk.is_empty() {
            continue;
        }

        let claim = shared.planner.lock().await.claim(
            worker_id,
            offset,
            chunk.len() as u64,
            Instant::now(),
        );
        match claim {
            ClaimResult::Granted(granted) => {
                if !marked_receiving {
                    marked_receiving = true;
                    shared.set_worker_status(wid, "Receiving data...");
                }
                let n = granted as usize;
                shared.limiter.acquire(n).await;
                file.write_all(&chunk[..n]).await?;
                shared
                    .planner
                    .lock()
                    .await
                    .commit(worker_id, offset, granted);
                shared
                    .downloaded_bytes
                    .fetch_add(granted, Ordering::Relaxed);
                if let Some(slot) = shared.worker_downloaded.get(wid) {
                    slot.fetch_add(granted, Ordering::Relaxed);
                }
                offset += granted;
                if n < chunk.len() {
                    break;
                }
            }
            ClaimResult::Finished | ClaimResult::Lost => break,
        }
    }

    Ok((marked_receiving, stream_err))
}
