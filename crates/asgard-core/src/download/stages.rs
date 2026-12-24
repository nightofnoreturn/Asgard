//! Verification, parallel decryption, streaming extraction, and stage progress reporting.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

use crate::crypto::{
    decrypt_file_parallel, extract_encrypted_to_folder, get_v2_key, verify_file_single_pass,
};
use crate::download::state::{
    DownloadOptions, DownloadStateFile, DownloadTarget, JobStage, ProgressSnapshot,
    write_state_atomic,
};
use crate::error::{AsgardError, Result};

pub(crate) struct DecryptContext<'a> {
    pub(crate) target: &'a DownloadTarget,
    pub(crate) enc_path: &'a Path,
    pub(crate) enc_name: &'a str,
    pub(crate) dec_name: &'a str,
    pub(crate) options: &'a DownloadOptions,
    pub(crate) state_path: &'a Path,
    pub(crate) state_file: &'a mut DownloadStateFile,
}

pub(crate) async fn run_verify_stage<F>(
    enc_path: &Path,
    state_path: &Path,
    state_file: &mut DownloadStateFile,
    on_progress: &mut F,
) -> Result<()>
where
    F: FnMut(ProgressSnapshot),
{
    state_file.stage = JobStage::Verifying;
    write_state_atomic(state_path, state_file).await?;

    let verify_path = enc_path.to_path_buf();
    let expected_crc = state_file.crc32;
    let expected_md5 = state_file.content_md5.clone();
    let (tx, mut rx) = unbounded_channel();

    let task = tokio::task::spawn_blocking(move || {
        let mut last_emit = Instant::now();
        verify_file_single_pass(
            &verify_path,
            expected_crc,
            expected_md5.as_deref(),
            |cur, max| {
                if cur == max || last_emit.elapsed() >= Duration::from_millis(200) {
                    last_emit = Instant::now();
                    let _ = tx.send((cur, max));
                }
            },
        )
    });

    pump_stage_progress(JobStage::Verifying, &mut rx, on_progress).await;
    task.await
        .map_err(|e| AsgardError::Crypto(format!("verify task join error: {e}")))?
}

pub(crate) async fn run_decrypt_stage<F>(
    ctx: DecryptContext<'_>,
    on_progress: &mut F,
) -> Result<(Option<PathBuf>, Option<PathBuf>)>
where
    F: FnMut(ProgressSnapshot),
{
    let key = resolve_decryption_key(ctx.target, ctx.enc_name)?;
    let (tx, mut rx) = unbounded_channel();

    let out = if ctx.options.extract_to_folder {
        ctx.state_file.stage = JobStage::Extracting;
        write_state_atomic(ctx.state_path, ctx.state_file).await?;
        let stem = ctx.dec_name.strip_suffix(".zip").unwrap_or(ctx.dec_name);
        let out_dir = ctx.options.output_dir.join(stem);
        let in_path = ctx.enc_path.to_path_buf();
        let dir_clone = out_dir.clone();
        let task = tokio::task::spawn_blocking(move || {
            let mut last_emit = Instant::now();
            extract_encrypted_to_folder(&in_path, &dir_clone, &key, |cur, max| {
                if cur == max || last_emit.elapsed() >= Duration::from_millis(200) {
                    last_emit = Instant::now();
                    let _ = tx.send((cur, max));
                }
            })
        });
        pump_stage_progress(JobStage::Extracting, &mut rx, on_progress).await;
        task.await
            .map_err(|e| AsgardError::Crypto(format!("extract task join error: {e}")))??;
        (None, Some(out_dir))
    } else {
        ctx.state_file.stage = JobStage::Decrypting;
        write_state_atomic(ctx.state_path, ctx.state_file).await?;
        let dec_path = ctx.options.output_dir.join(ctx.dec_name);
        let in_path = ctx.enc_path.to_path_buf();
        let out_path = dec_path.clone();
        let task = tokio::task::spawn_blocking(move || {
            let mut last_emit = Instant::now();
            decrypt_file_parallel(&in_path, &out_path, &key, |cur, max| {
                if cur == max || last_emit.elapsed() >= Duration::from_millis(200) {
                    last_emit = Instant::now();
                    let _ = tx.send((cur, max));
                }
            })
        });
        pump_stage_progress(JobStage::Decrypting, &mut rx, on_progress).await;
        task.await
            .map_err(|e| AsgardError::Crypto(format!("decrypt task join error: {e}")))??;
        (Some(dec_path), None)
    };

    if ctx.options.delete_encrypted_after_decrypt {
        let _ = tokio::fs::remove_file(ctx.enc_path).await;
    }
    Ok(out)
}

fn resolve_decryption_key(target: &DownloadTarget, enc_name: &str) -> Result<[u8; 16]> {
    if enc_name.ends_with(".enc2") {
        return Ok(get_v2_key(&target.fw, &target.model, &target.region).0);
    }
    target
        .info
        .v4_key
        .as_ref()
        .map(|(k, _)| *k)
        .ok_or_else(|| AsgardError::Crypto("missing v4 decryption key from server".into()))
}

async fn pump_stage_progress<F>(
    stage: JobStage,
    rx: &mut UnboundedReceiver<(u64, u64)>,
    on_progress: &mut F,
) where
    F: FnMut(ProgressSnapshot),
{
    let mut last_bytes = 0u64;
    let mut last_tick = Instant::now();
    while let Some((cur, max)) = rx.recv().await {
        let now = Instant::now();
        let elapsed = now.duration_since(last_tick).as_secs_f64();
        let bps = if elapsed > 0.0 {
            ((cur.saturating_sub(last_bytes)) as f64 / elapsed) as u64
        } else {
            0
        };
        last_bytes = cur;
        last_tick = now;
        on_progress(ProgressSnapshot {
            stage,
            current_bytes: cur,
            total_bytes: max,
            bytes_per_sec: bps,
            active_connections: 0,
            segments: Vec::new(),
            workers: Vec::new(),
        });
    }
}
