//! Persisted `.ini` configuration for unlocked advanced flashing options.

use std::path::{Path, PathBuf};

/// Flash workflow options persisted when advanced options are enabled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlashOptions {
    pub auto_reboot: bool,
    pub verify_md5: bool,
    pub device_info_only: bool,
}

impl Default for FlashOptions {
    fn default() -> Self {
        Self {
            auto_reboot: true,
            verify_md5: true,
            device_info_only: false,
        }
    }
}

/// Default application-data `.ini` path storing persisted flash options.
pub fn default_flash_options_ini_path() -> PathBuf {
    crate::catalog::default_device_cache_path().with_file_name("flash_options.ini")
}

fn parse_ini_bool(raw: &str) -> Option<bool> {
    let clean = raw.trim();
    if clean.eq_ignore_ascii_case("true") || clean == "1" {
        Some(true)
    } else if clean.eq_ignore_ascii_case("false") || clean == "0" {
        Some(false)
    } else {
        None
    }
}

/// Loads `flash_options.ini`, returning `None` when the file is absent.
pub fn load_flash_options_ini(path: &Path) -> Option<FlashOptions> {
    let text = std::fs::read_to_string(path).ok()?;
    let mut opts = FlashOptions::default();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with('[')
            || trimmed.starts_with('#')
            || trimmed.starts_with(';')
        {
            continue;
        }
        let Some((key, val)) = trimmed.split_once('=') else {
            continue;
        };
        let Some(flag) = parse_ini_bool(val) else {
            continue;
        };
        match key.trim() {
            "AutoReboot" => opts.auto_reboot = flag,
            "VerifyMd5" => opts.verify_md5 = flag,
            "DeviceInfoOnly" => opts.device_info_only = flag,
            _ => {}
        }
    }
    Some(opts)
}

/// Saves flash options to `flash_options.ini`, creating parent directories as needed.
pub fn save_flash_options_ini(path: &Path, opts: &FlashOptions) -> std::io::Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    let body = format!(
        "[FlashOptions]\n\
         AutoReboot={}\n\
         VerifyMd5={}\n\
         DeviceInfoOnly={}\n",
        opts.auto_reboot, opts.verify_md5, opts.device_info_only,
    );
    std::fs::write(path, body)
}

/// Removes `flash_options.ini` to restore safe defaults; ignores missing files.
pub fn delete_flash_options_ini(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err),
    }
}

#[cfg(test)]
mod tests {
    use tempfile::tempdir;

    use super::*;

    #[test]
    fn roundtrips_and_deletes_flash_options_ini() {
        let dir = tempdir().expect("tempdir");
        let ini = dir.path().join("nested").join("flash_options.ini");
        assert_eq!(load_flash_options_ini(&ini), None);

        let custom = FlashOptions {
            auto_reboot: false,
            verify_md5: false,
            device_info_only: true,
        };
        save_flash_options_ini(&ini, &custom).expect("save");
        assert_eq!(load_flash_options_ini(&ini), Some(custom));

        delete_flash_options_ini(&ini).expect("delete");
        delete_flash_options_ini(&ini).expect("delete missing");
        assert_eq!(load_flash_options_ini(&ini), None);
    }
}
