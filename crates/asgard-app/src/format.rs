//! Formatting helpers, date labels, OS folder opening, and download history persistence.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use asgard_core::HistoryItem;

use crate::state::DownloadJobRecord;

/// Extracts the first contiguous decimal version token from an OS version string.
pub fn extract_android_number(text: &str) -> Option<&str> {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            return Some(&text[start..i]);
        }
        i += 1;
    }
    None
}

/// Normalizes OS version strings such as `"15"` or `"U(Android 14)"` into `"Android XX"`.
pub fn format_android_label(raw: Option<&str>) -> String {
    let Some(text) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return "Android".to_owned();
    };
    match extract_android_number(text) {
        Some(num) => format!("Android {num}"),
        None => text.to_owned(),
    }
}

/// Formats firmware tile titles combining UI skin version and Android major version.
pub fn format_firmware_tile_title(one_ui: Option<&str>, android: Option<&str>) -> String {
    if let Some(oui) = one_ui.map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(num) = android.and_then(extract_android_number) {
            return format!("{oui} (A{num})");
        }
        return oui.to_owned();
    }
    format_android_label(android)
}

/// Formats a build release date, falling back to the decoded year-month label.
pub fn format_tile_date(item: &HistoryItem) -> String {
    if let Some(d) = item
        .date
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return d.split_whitespace().next().unwrap_or(d).replace('/', "-");
    }
    if let Some(decoded) = item.decoded_build()
        && let Some(fallback) = decoded.fallback_date_label()
    {
        return fallback;
    }
    "—".to_owned()
}

/// Formats a Unix timestamp as a concise relative sync age label.
pub fn format_sync_age(synced_at_unix: u64) -> String {
    if synced_at_unix == 0 {
        return "—".to_owned();
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let diff = now.saturating_sub(synced_at_unix);
    if diff < 60 {
        "Just now".to_owned()
    } else if diff < 3600 {
        format!("{}m ago", diff / 60)
    } else if diff < 86_400 {
        format!("{}h ago", diff / 3600)
    } else {
        format!("{}d ago", diff / 86_400)
    }
}

/// Formats a byte count using binary IEC units.
pub fn format_bytes(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = KIB * 1024.0;
    const GIB: f64 = MIB * 1024.0;
    let b = bytes as f64;
    if b >= GIB {
        format!("{:.2} GiB", b / GIB)
    } else if b >= MIB {
        format!("{:.2} MiB", b / MIB)
    } else if b >= KIB {
        format!("{:.1} KiB", b / KIB)
    } else {
        format!("{bytes} B")
    }
}

/// Estimates remaining transfer time given remaining bytes and current throughput.
pub fn format_duration_remaining(remaining_bytes: u64, bps: u64) -> Option<String> {
    if bps == 0 {
        return None;
    }
    let secs = remaining_bytes / bps;
    let days = secs / 86_400;
    let hours = (secs % 86_400) / 3600;
    let mins = (secs % 3600) / 60;
    let rem_secs = secs % 60;
    if days > 0 {
        Some(format!("{days}d {hours}h remaining"))
    } else if hours > 0 {
        Some(format!("{hours}h {mins}m remaining"))
    } else if mins > 0 {
        Some(format!("{mins}m {rem_secs}s remaining"))
    } else {
        Some(format!("{rem_secs}s remaining"))
    }
}

/// Opens a folder (or the parent directory of a file) in the OS file manager.
pub fn open_folder_in_os(path: &Path) -> std::io::Result<()> {
    let target = if path.is_file() {
        path.parent().unwrap_or(path)
    } else {
        path
    };

    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer").arg(target).spawn()?;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open").arg(target).spawn()?;
        Ok(())
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open").arg(target).spawn()?;
        Ok(())
    }
}

/// Path storing persisted completed download history JSON.
pub fn downloads_history_path() -> PathBuf {
    let cache_path = asgard_core::default_device_cache_path();
    cache_path
        .parent()
        .map(|dir| dir.join("downloads_history.json"))
        .unwrap_or_else(|| PathBuf::from("downloads_history.json"))
}

pub fn load_downloads_history() -> Vec<DownloadJobRecord> {
    let Ok(raw) = std::fs::read(downloads_history_path()) else {
        return Vec::new();
    };
    serde_json::from_slice(&raw).unwrap_or_default()
}

pub fn save_downloads_history(records: &[DownloadJobRecord]) {
    let path = downloads_history_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_vec_pretty(records) {
        let _ = std::fs::write(&path, json);
    }
}

fn days_from_civil(y: i32, m: u8, d: u8) -> i64 {
    let y = i64::from(y) - i64::from(m <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m_adj = i64::from(m) + if m > 2 { -3 } else { 9 };
    let doy = (153 * m_adj + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(not(windows))]
fn civil_from_days(z: i64) -> (i32, u8, u8) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let year = y + i64::from(m <= 2);
    (year as i32, m as u8, d as u8)
}

#[cfg(windows)]
pub fn current_local_ymd() -> (i32, u8, u8) {
    #[repr(C)]
    struct SystemTimeWin {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        milliseconds: u16,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetLocalTime(system_time: *mut SystemTimeWin);
    }
    let mut st = SystemTimeWin {
        year: 0,
        month: 0,
        day_of_week: 0,
        day: 0,
        hour: 0,
        minute: 0,
        second: 0,
        milliseconds: 0,
    };
    unsafe { GetLocalTime(&mut st) };
    (i32::from(st.year), st.month as u8, st.day as u8)
}

#[cfg(not(windows))]
pub fn current_local_ymd() -> (i32, u8, u8) {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    civil_from_days(secs.div_euclid(86_400))
}

pub fn is_today_ymd(ymd: (i32, u8, u8)) -> bool {
    ymd == current_local_ymd()
}

pub fn format_ymd_label(ymd: (i32, u8, u8), today: (i32, u8, u8)) -> String {
    if ymd == today {
        return "Today".to_owned();
    }
    const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let days = days_from_civil(ymd.0, ymd.1, ymd.2);
    let dow_idx = (days + 4).rem_euclid(7) as usize;
    let mon_idx = ymd.1.saturating_sub(1).min(11) as usize;
    format!(
        "{}, {} {} {}",
        WEEKDAYS[dow_idx], ymd.2, MONTHS[mon_idx], ymd.0
    )
}

pub fn format_download_day_header(ymd: (i32, u8, u8)) -> String {
    format_ymd_label(ymd, current_local_ymd())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_firmware_tile_labels() {
        assert_eq!(
            format_firmware_tile_title(Some("One UI 9"), Some("C(Android 17)")),
            "One UI 9 (A17)"
        );
        assert_eq!(
            format_firmware_tile_title(Some("One UI 8.5"), Some("16")),
            "One UI 8.5 (A16)"
        );
        assert_eq!(
            format_firmware_tile_title(None, Some("U(Android 14)")),
            "Android 14"
        );
        assert_eq!(format_bytes(1536), "1.5 KiB");
        assert_eq!(format_sync_age(0), "—");
    }

    #[test]
    fn formats_remaining_duration_and_download_dates() {
        assert_eq!(format_duration_remaining(1000, 0), None);
        assert_eq!(
            format_duration_remaining(45, 1).as_deref(),
            Some("45s remaining")
        );
        assert_eq!(
            format_duration_remaining(125, 1).as_deref(),
            Some("2m 5s remaining")
        );
        assert_eq!(
            format_duration_remaining(3665, 1).as_deref(),
            Some("1h 1m remaining")
        );
        assert_eq!(
            format_duration_remaining(90_000, 1).as_deref(),
            Some("1d 1h remaining")
        );
        assert_eq!(format_ymd_label((2026, 11, 22), (2026, 11, 22)), "Today");
        assert_eq!(
            format_ymd_label((2026, 11, 22), (2026, 11, 23)),
            "Sun, 22 Nov 2026"
        );
    }
}
