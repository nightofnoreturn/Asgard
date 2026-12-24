//! Fetching, decoding, parsing, and atomic disk caching for the Galaxy device catalog.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use reqwest::Client;
use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::meta::user_agent;

/// Public Google Play CSV feed of supported Android devices.
pub const SUPPORTED_DEVICES_CSV_URL: &str =
    "https://storage.googleapis.com/play_public/supported_devices.csv";

/// Single Samsung Galaxy device entry extracted from `supported_devices.csv`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct GalaxyDevice {
    pub marketing_name: String,
    pub device: String,
    pub model: String,
}

impl GalaxyDevice {
    /// Formats the device label as `Marketing Name (MODEL)`.
    pub fn display_label(&self) -> String {
        format!("{} ({})", self.marketing_name, self.model)
    }
}

/// On-disk JSON cache holding the filtered Galaxy device list.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct GalaxyDeviceCache {
    pub synced_at_unix: u64,
    pub devices: Vec<GalaxyDevice>,
}

/// Decodes raw `supported_devices.csv` bytes supporting UTF-16LE, UTF-16BE, and UTF-8.
pub fn decode_supported_devices_bytes(bytes: &[u8]) -> String {
    if let Some(payload) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let units: Vec<u16> = payload
            .as_chunks::<2>()
            .0
            .iter()
            .map(|chunk| u16::from_le_bytes(*chunk))
            .collect();
        String::from_utf16_lossy(&units)
    } else if let Some(payload) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let units: Vec<u16> = payload
            .as_chunks::<2>()
            .0
            .iter()
            .map(|chunk| u16::from_be_bytes(*chunk))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(bytes)
            .trim_start_matches('\u{FEFF}')
            .to_owned()
    }
}

fn parse_csv_record(line: &str) -> Vec<String> {
    let mut fields = Vec::with_capacity(4);
    let mut current = String::new();
    let mut chars = line.chars().peekable();
    let mut in_quotes = false;
    let mut at_field_start = true;

    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    current.push('"');
                    chars.next();
                } else {
                    in_quotes = false;
                }
            } else {
                current.push(ch);
            }
        } else if ch == '"' && at_field_start {
            in_quotes = true;
            at_field_start = false;
        } else if ch == ',' {
            fields.push(std::mem::take(&mut current));
            at_field_start = true;
        } else {
            current.push(ch);
            at_field_start = false;
        }
    }
    fields.push(current);
    fields
}

/// Parses decoded CSV text and returns sorted unique Samsung Galaxy device records.
pub fn parse_galaxy_devices_csv(csv_text: &str) -> Vec<GalaxyDevice> {
    let mut seen: HashSet<(String, String)> = HashSet::new();
    let mut out = Vec::new();

    for (idx, raw_line) in csv_text.lines().enumerate() {
        let line = raw_line.trim_end_matches('\r');
        if line.trim().is_empty() || (idx == 0 && line.starts_with("Retail Branding,")) {
            continue;
        }
        let cols = parse_csv_record(line);
        if cols.len() < 4 {
            continue;
        }
        let (brand, marketing, codename, model) = (
            cols[0].trim(),
            cols[1].trim(),
            cols[2].trim(),
            cols[3].trim(),
        );
        if !brand.eq_ignore_ascii_case("samsung")
            || marketing.is_empty()
            || model.is_empty()
            || !marketing.to_ascii_lowercase().contains("galaxy")
        {
            continue;
        }

        let model_upper = model.to_ascii_uppercase();
        if seen.insert((marketing.to_ascii_lowercase(), model_upper.clone())) {
            out.push(GalaxyDevice {
                marketing_name: marketing.to_owned(),
                device: codename.to_owned(),
                model: model_upper,
            });
        }
    }

    out.sort_by(|a, b| {
        a.marketing_name
            .to_ascii_lowercase()
            .cmp(&b.marketing_name.to_ascii_lowercase())
            .then_with(|| a.model.cmp(&b.model))
    });
    out
}

/// Returns the default per-user disk path for `galaxy_devices.json`.
pub fn default_device_cache_path() -> PathBuf {
    #[cfg(target_os = "windows")]
    if let Some(dir) = std::env::var_os("APPDATA").or_else(|| std::env::var_os("LOCALAPPDATA")) {
        return PathBuf::from(dir)
            .join(crate::meta::APP_NAME)
            .join("galaxy_devices.json");
    }
    #[cfg(target_os = "macos")]
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join(crate::meta::APP_NAME)
            .join("galaxy_devices.json");
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
            return PathBuf::from(xdg)
                .join(crate::meta::CACHE_DIR_NAME)
                .join("galaxy_devices.json");
        }
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home)
                .join(".local")
                .join("share")
                .join(crate::meta::CACHE_DIR_NAME)
                .join("galaxy_devices.json");
        }
    }
    PathBuf::from("galaxy_devices.json")
}

pub fn load_galaxy_cache(path: &Path) -> Option<GalaxyDeviceCache> {
    let raw = std::fs::read_to_string(path).ok()?;
    let cache: GalaxyDeviceCache = serde_json::from_str(&raw).ok()?;
    (!cache.devices.is_empty()).then_some(cache)
}

pub fn save_galaxy_cache(path: &Path, cache: &GalaxyDeviceCache) -> Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    let tmp_path = path.with_extension("json.tmp");
    std::fs::write(&tmp_path, serde_json::to_vec(cache)?)?;
    std::fs::rename(&tmp_path, path)?;
    Ok(())
}

pub fn delete_galaxy_cache(path: &Path) -> Result<()> {
    if path.exists() {
        std::fs::remove_file(path)?;
    }
    Ok(())
}

/// Fetches `supported_devices.csv`, filters Galaxy entries, and persists the JSON cache.
pub async fn fetch_and_cache_galaxy_devices(cache_path: &Path) -> Result<GalaxyDeviceCache> {
    let client = Client::builder()
        .timeout(Duration::from_secs(45))
        .user_agent(user_agent())
        .build()?;
    let bytes = client
        .get(SUPPORTED_DEVICES_CSV_URL)
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;

    let cache = GalaxyDeviceCache {
        synced_at_unix: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
        devices: parse_galaxy_devices_csv(&decode_supported_devices_bytes(&bytes)),
    };
    save_galaxy_cache(cache_path, &cache)?;
    Ok(cache)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_utf16le_and_filters_galaxy_entries() {
        let sample = concat!(
            "Retail Branding,Marketing Name,Device,Model\r\n",
            "\"Google\",\"Pixel 9\",\"tokay\",\"Pixel 9\"\r\n",
            "\"Samsung\",\"\",\"GT-I5510M\",\"GT-I5510M\"\r\n",
            "\"Samsung\",\"Galaxy S24 Ultra\",\"e3q\",\"SM-S928B\"\r\n",
            "\"Samsung\",\"Galaxy S24 Ultra\",\"e3q\",\"SM-S928B\"\r\n",
            "\"Samsung\",\"Galaxy A07\",\"a07\",\"SM-A075F\"\r\n",
        );
        let mut bytes = vec![0xFFu8, 0xFEu8];
        for unit in sample.encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        let parsed = parse_galaxy_devices_csv(&decode_supported_devices_bytes(&bytes));
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].display_label(), "Galaxy A07 (SM-A075F)");
        assert_eq!(parsed[1].display_label(), "Galaxy S24 Ultra (SM-S928B)");
    }

    #[test]
    fn roundtrips_galaxy_cache_on_disk() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("galaxy_devices.json");
        let cache = GalaxyDeviceCache {
            synced_at_unix: 123_456,
            devices: vec![GalaxyDevice {
                marketing_name: "Galaxy A07".to_owned(),
                device: "a07".to_owned(),
                model: "SM-A075F".to_owned(),
            }],
        };
        save_galaxy_cache(&path, &cache).expect("save");
        let loaded = load_galaxy_cache(&path).expect("load");
        assert_eq!(loaded.devices, cache.devices);
        delete_galaxy_cache(&path).expect("delete");
        assert!(load_galaxy_cache(&path).is_none());
    }
}
