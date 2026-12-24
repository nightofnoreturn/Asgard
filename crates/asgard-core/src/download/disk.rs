//! Disk capacity preflight and sparse staging file initialization.

use std::path::Path;

use crate::error::{AsgardError, Result};

#[cfg(windows)]
const DISK_SPACE_MARGIN: u64 = 128 * 1024 * 1024;
#[cfg(windows)]
const FAT32_MAX_FILE_SIZE: u64 = (4 << 30) - 1;

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use std::path::Path;

    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    const FSCTL_SET_SPARSE: u32 = 0x0009_00C4;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetDiskFreeSpaceExW(
            lp_directory_name: *const u16,
            lp_free_bytes_available: *mut u64,
            lp_total_number_of_bytes: *mut u64,
            lp_total_number_of_free_bytes: *mut u64,
        ) -> i32;
        fn GetVolumeInformationByHandleW(
            h_file: *mut c_void,
            lp_volume_name_buffer: *mut u16,
            n_volume_name_size: u32,
            lp_volume_serial_number: *mut u32,
            lp_maximum_component_length: *mut u32,
            lp_file_system_flags: *mut u32,
            lp_file_system_name_buffer: *mut u16,
            n_file_system_name_size: u32,
        ) -> i32;
        fn DeviceIoControl(
            h_device: *mut c_void,
            dw_io_control_code: u32,
            lp_in_buffer: *const c_void,
            n_in_buffer_size: u32,
            lp_out_buffer: *mut c_void,
            n_out_buffer_size: u32,
            lp_bytes_returned: *mut u32,
            lp_overlapped: *mut c_void,
        ) -> i32;
    }

    pub(super) fn free_bytes_available(dir: &Path) -> Option<u64> {
        let mut wide: Vec<u16> = dir.as_os_str().encode_wide().collect();
        if !matches!(wide.last(), Some(&c) if c == u16::from(b'\\') || c == u16::from(b'/')) {
            wide.push(u16::from(b'\\'));
        }
        wide.push(0);

        let mut free: u64 = 0;
        let ok = unsafe {
            GetDiskFreeSpaceExW(
                wide.as_ptr(),
                &mut free,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        (ok != 0).then_some(free)
    }

    pub(super) fn volume_filesystem(dir: &Path) -> Option<String> {
        let handle = std::fs::OpenOptions::new()
            .access_mode(0)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .open(dir)
            .ok()?;

        let mut fs_name = [0u16; 261];
        let ok = unsafe {
            GetVolumeInformationByHandleW(
                handle.as_raw_handle(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                fs_name.as_mut_ptr(),
                fs_name.len() as u32,
            )
        };
        if ok == 0 {
            return None;
        }
        let len = fs_name
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(fs_name.len());
        Some(String::from_utf16_lossy(&fs_name[..len]))
    }

    pub(super) fn try_mark_sparse(file: &std::fs::File) {
        let mut returned: u32 = 0;
        let _ = unsafe {
            DeviceIoControl(
                file.as_raw_handle(),
                FSCTL_SET_SPARSE,
                std::ptr::null(),
                0,
                std::ptr::null_mut(),
                0,
                &mut returned,
                std::ptr::null_mut(),
            )
        };
    }
}

/// Checks destination volume capacity and FAT32 4 GiB limit before allocating space.
pub fn check_disk_space(dir: &Path, total_size: u64, remaining_bytes: u64) -> Result<()> {
    #[cfg(windows)]
    {
        if let Some(fs_name) = win::volume_filesystem(dir)
            && fs_name.eq_ignore_ascii_case("FAT32")
            && total_size > FAT32_MAX_FILE_SIZE
        {
            return Err(AsgardError::Io(std::io::Error::other(
                "FAT32 volumes cannot store firmware files larger than 4 GiB",
            )));
        }
        if let Some(free) = win::free_bytes_available(dir) {
            let needed = remaining_bytes.saturating_add(DISK_SPACE_MARGIN);
            if free < needed {
                return Err(AsgardError::Io(std::io::Error::other(format!(
                    "Insufficient disk space in {} (need {} MiB free)",
                    dir.display(),
                    needed / (1024 * 1024)
                ))));
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (dir, total_size, remaining_bytes);
    }
    Ok(())
}

/// Creates or resizes the backing `<enc_path>.part` file, enabling sparse allocation on NTFS
/// so multi-gigabyte images initialize without blocking zero-fill.
pub async fn prepare_part_file(part_path: &Path, total_size: u64) -> Result<()> {
    let path = part_path.to_path_buf();
    tokio::task::spawn_blocking(move || -> std::io::Result<()> {
        let file = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&path)?;

        #[cfg(windows)]
        win::try_mark_sparse(&file);

        if file.metadata()?.len() != total_size {
            file.set_len(total_size)?;
        }
        Ok(())
    })
    .await
    .map_err(|e| AsgardError::Io(std::io::Error::other(format!("part init task failed: {e}"))))??;
    Ok(())
}

#[cfg(test)]
mod tests {
    use tempfile::tempdir;

    use super::*;

    #[tokio::test]
    async fn disk_preflight_and_sparse_part_allocation_work() {
        let dir = tempdir().expect("tempdir");
        check_disk_space(dir.path(), 4096, 4096).expect("temp dir should have space");

        let part = dir.path().join("sample.zip.enc4.part");
        prepare_part_file(&part, 65_536).await.expect("prepare");
        let meta = tokio::fs::metadata(&part).await.expect("metadata");
        assert_eq!(meta.len(), 65_536);
    }
}
