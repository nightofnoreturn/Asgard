//! Download options, progress snapshots, filename helpers, and atomic resume state.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::catalog::BinaryFileInfo;
use crate::download::planner::{DEFAULT_MIN_SPLIT, SegmentPlanner, SegmentProgress, SegmentState};
use crate::error::Result;
use crate::meta::{STATE_FILE_SUFFIX, STATE_TMP_SUFFIX};

/// Pipeline stage for a firmware download and decryption job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum JobStage {
    Preparing,
    Downloading,
    Verifying,
    Decrypting,
    Extracting,
    Completed,
}

/// Real-time status and byte count for a single HTTP worker connection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerProgress {
    pub id: usize,
    pub downloaded: u64,
    pub status: String,
}

/// Progress snapshot emitted during download, verification, decryption, and extraction.
#[derive(Debug, Clone)]
pub struct ProgressSnapshot {
    pub stage: JobStage,
    pub current_bytes: u64,
    pub total_bytes: u64,
    pub bytes_per_sec: u64,
    pub active_connections: usize,
    pub segments: Vec<SegmentProgress>,
    pub workers: Vec<WorkerProgress>,
}

/// Configuration for downloading and optionally decrypting/extracting a firmware archive.
#[derive(Debug, Clone)]
pub struct DownloadOptions {
    pub output_dir: PathBuf,
    pub connections: usize,
    /// Optional speed cap in bytes per second (`None` = unlimited).
    pub speed_limit_bps: Option<u64>,
    pub verify_checksums: bool,
    pub decrypt_after_download: bool,
    pub delete_encrypted_after_decrypt: bool,
    /// Stream-extract directly to a folder instead of writing an intermediate `.zip`.
    pub extract_to_folder: bool,
}

impl Default for DownloadOptions {
    fn default() -> Self {
        Self {
            output_dir: PathBuf::from("."),
            connections: 8,
            speed_limit_bps: None,
            verify_checksums: true,
            decrypt_after_download: true,
            delete_encrypted_after_decrypt: false,
            extract_to_folder: true,
        }
    }
}

/// Firmware target metadata passed into the download engine.
#[derive(Debug, Clone)]
pub struct DownloadTarget {
    pub info: BinaryFileInfo,
    pub model: String,
    pub region: String,
    pub fw: String,
}

/// Persisted checkpoint metadata enabling resume across disconnects or crashes.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadStateFile {
    pub model: String,
    pub region: String,
    pub fw: String,
    pub legacy: bool,
    pub remote_path: String,
    pub remote_file_name: String,
    pub total_size: u64,
    pub crc32: Option<u32>,
    pub content_md5: Option<String>,
    pub v4_key_str: Option<String>,
    pub supports_range: bool,
    pub stage: JobStage,
    pub segments: Vec<SegmentState>,
}

/// Final output summary returned once the download pipeline finishes.
#[derive(Debug, Clone)]
pub struct DownloadOutcome {
    pub encrypted_path: PathBuf,
    pub decrypted_path: Option<PathBuf>,
    pub extracted_dir: Option<PathBuf>,
    pub resumed_from_bytes: u64,
    pub total_bytes: u64,
}

pub(crate) struct ResumeInitParams<'a> {
    pub(crate) enc_path: &'a Path,
    pub(crate) part_path: &'a Path,
    pub(crate) state_path: &'a Path,
    pub(crate) target: &'a DownloadTarget,
    pub(crate) legacy: bool,
    pub(crate) content_md5: Option<String>,
    pub(crate) supports_range: bool,
}

/// Derives local encrypted and decrypted archive filenames from the remote filename.
pub fn derive_output_filenames(remote_file_name: &str, fw: &str, region: &str) -> (String, String) {
    let base = remote_file_name
        .rsplit('/')
        .next()
        .unwrap_or(remote_file_name);
    let suffix = format!("_{}_{}.zip", fw.replace('/', "_"), region);
    let enc_name = if base.contains(".zip") {
        base.replacen(".zip", &suffix, 1)
    } else {
        format!("{base}{suffix}")
    };
    let dec_name = enc_name.replace(".enc2", "").replace(".enc4", "");
    (enc_name, dec_name)
}

/// Returns the `.part` staging path associated with an encrypted archive path.
pub fn part_path_for(enc_path: &Path) -> PathBuf {
    let mut os = enc_path.as_os_str().to_os_string();
    os.push(".part");
    PathBuf::from(os)
}

pub(crate) fn state_path_for(enc_path: &Path) -> PathBuf {
    let mut os = enc_path.as_os_str().to_os_string();
    os.push(STATE_FILE_SUFFIX);
    PathBuf::from(os)
}

pub(crate) fn state_tmp_path_for(state_path: &Path) -> PathBuf {
    if let Some(s) = state_path.to_str()
        && let Some(stem) = s.strip_suffix(STATE_FILE_SUFFIX)
    {
        return PathBuf::from(format!("{stem}{STATE_TMP_SUFFIX}"));
    }
    let mut os = state_path.as_os_str().to_os_string();
    os.push(STATE_TMP_SUFFIX);
    PathBuf::from(os)
}

pub(crate) async fn write_state_atomic(state_path: &Path, state: &DownloadStateFile) -> Result<()> {
    let tmp_path = state_tmp_path_for(state_path);
    let json = serde_json::to_vec_pretty(state)?;
    tokio::fs::write(&tmp_path, json).await?;
    if tokio::fs::try_exists(state_path).await.unwrap_or(false) {
        let _ = tokio::fs::remove_file(state_path).await;
    }
    tokio::fs::rename(&tmp_path, state_path).await?;
    Ok(())
}

pub(crate) async fn load_or_init_state(
    params: &ResumeInitParams<'_>,
) -> Result<(DownloadStateFile, SegmentPlanner)> {
    if let Some(resumed) = try_load_existing_state(params).await {
        return Ok(resumed);
    }

    let info = &params.target.info;
    let planner = SegmentPlanner::new(info.size, DEFAULT_MIN_SPLIT);
    let state = DownloadStateFile {
        model: params.target.model.clone(),
        region: params.target.region.clone(),
        fw: params.target.fw.clone(),
        legacy: params.legacy,
        remote_path: info.path.clone(),
        remote_file_name: info.file_name.clone(),
        total_size: info.size,
        crc32: info.crc32,
        content_md5: params.content_md5.clone(),
        v4_key_str: info.v4_key.as_ref().map(|(_, s)| s.clone()),
        supports_range: params.supports_range,
        stage: JobStage::Downloading,
        segments: planner.to_saved(),
    };

    write_state_atomic(params.state_path, &state).await?;
    Ok((state, planner))
}

async fn try_load_existing_state(
    params: &ResumeInitParams<'_>,
) -> Option<(DownloadStateFile, SegmentPlanner)> {
    if !tokio::fs::try_exists(params.state_path)
        .await
        .unwrap_or(false)
    {
        return None;
    }
    let part_exists = tokio::fs::try_exists(params.part_path)
        .await
        .unwrap_or(false);
    let enc_exists = tokio::fs::try_exists(params.enc_path)
        .await
        .unwrap_or(false);
    if !part_exists && !enc_exists {
        return None;
    }

    let raw = tokio::fs::read(params.state_path).await.ok()?;
    let mut existing = serde_json::from_slice::<DownloadStateFile>(&raw).ok()?;
    let info = &params.target.info;
    if existing.total_size != info.size || existing.remote_file_name != info.file_name {
        return None;
    }

    if !part_exists && enc_exists && existing.stage == JobStage::Downloading {
        let _ = tokio::fs::rename(params.enc_path, params.part_path).await;
    }

    let active_backing = if tokio::fs::try_exists(params.part_path)
        .await
        .unwrap_or(false)
    {
        params.part_path
    } else {
        params.enc_path
    };
    let disk_len = tokio::fs::metadata(active_backing)
        .await
        .map(|m| m.len())
        .unwrap_or(0);

    for seg in &mut existing.segments {
        if seg.start + seg.downloaded > disk_len {
            seg.downloaded = disk_len.saturating_sub(seg.start);
        }
    }
    if existing.content_md5.is_none() {
        existing.content_md5 = params.content_md5.clone();
    }

    let planner = SegmentPlanner::from_saved(info.size, DEFAULT_MIN_SPLIT, &existing.segments)?;
    existing.segments = planner.to_saved();
    Some((existing, planner))
}

#[cfg(test)]
mod tests {
    use tempfile::tempdir;

    use super::*;

    fn test_segments(total_size: u64, count: usize) -> Vec<SegmentState> {
        let count = count.clamp(1, 32) as u64;
        let base = total_size / count;
        let rem = total_size % count;
        let mut cursor = 0u64;
        (0..count)
            .map(|id| {
                let len = base + u64::from(id < rem);
                let start = cursor;
                let end = start + len - 1;
                cursor = end + 1;
                SegmentState {
                    id: id as usize,
                    start,
                    end,
                    downloaded: 0,
                }
            })
            .collect()
    }

    #[test]
    fn derive_output_filenames_appends_firmware_and_region() {
        let (enc, dec) = derive_output_filenames(
            "SM-S928B_1_20240220120000_abcd1234_fac.zip.enc4",
            "A/B/C/D",
            "XID",
        );
        assert_eq!(
            enc,
            "SM-S928B_1_20240220120000_abcd1234_fac_A_B_C_D_XID.zip.enc4"
        );
        assert_eq!(
            dec,
            "SM-S928B_1_20240220120000_abcd1234_fac_A_B_C_D_XID.zip"
        );
    }

    #[test]
    fn state_paths_use_centralized_meta_suffixes() {
        let enc = PathBuf::from("fw.zip.enc4");
        let state = state_path_for(&enc);
        let tmp = state_tmp_path_for(&state);
        assert_eq!(
            state,
            PathBuf::from(format!("fw.zip.enc4{STATE_FILE_SUFFIX}"))
        );
        assert_eq!(tmp, PathBuf::from(format!("fw.zip.enc4{STATE_TMP_SUFFIX}")));
    }

    #[tokio::test]
    async fn state_file_atomic_write_and_resume_clamping() {
        let dir = tempdir().expect("tempdir");
        let enc_path = dir.path().join("fw.zip.enc4");
        let part_path = part_path_for(&enc_path);
        let state_path = state_path_for(&enc_path);

        let file = tokio::fs::File::create(&part_path).await.expect("create");
        file.set_len(1500).await.expect("set_len");

        let target = DownloadTarget {
            info: BinaryFileInfo {
                path: "SM-S928B/XID/".into(),
                file_name: "fw.zip.enc4".into(),
                size: 4_000_000,
                crc32: Some(12345),
                v4_key: None,
                fw_ver: None,
                model_type: None,
                logic_val: String::new(),
            },
            model: "SM-S928B".into(),
            region: "XID".into(),
            fw: "A/B/C/D".into(),
        };

        let mut segs = test_segments(4_000_000, 4);
        segs[0].downloaded = 1700;
        let state = DownloadStateFile {
            model: target.model.clone(),
            region: target.region.clone(),
            fw: target.fw.clone(),
            legacy: false,
            remote_path: target.info.path.clone(),
            remote_file_name: target.info.file_name.clone(),
            total_size: target.info.size,
            crc32: target.info.crc32,
            content_md5: None,
            v4_key_str: None,
            supports_range: true,
            stage: JobStage::Downloading,
            segments: segs,
        };
        write_state_atomic(&state_path, &state)
            .await
            .expect("write");

        let params = ResumeInitParams {
            enc_path: &enc_path,
            part_path: &part_path,
            state_path: &state_path,
            target: &target,
            legacy: false,
            content_md5: None,
            supports_range: true,
        };
        let (resumed, planner) = load_or_init_state(&params).await.expect("resume");
        assert_eq!(resumed.segments[0].downloaded, 1500);
        assert_eq!(planner.downloaded_bytes(), 1500);
    }
}
