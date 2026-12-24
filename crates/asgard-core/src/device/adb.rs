//! Local ADB daemon TCP client (`:5037`) and core host/shell commands.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::device::types::AdbDeviceListEntry;

const ADB_PORT: u16 = 5037;
const ADB_CONNECT_TIMEOUT: Duration = Duration::from_millis(350);
pub(crate) const ADB_IO_TIMEOUT: Duration = Duration::from_secs(3);
pub(crate) const ADB_PAIR_TIMEOUT: Duration = Duration::from_secs(15);
const ADB_START_COOLDOWN: Duration = Duration::from_secs(15);
const MAX_SHELL_OUTPUT_BYTES: usize = 512 * 1024;

pub(crate) const TELEMETRY_SHELL_CMD: &str = concat!(
    "echo \"ASGARD_NAME=$(settings get global device_name 2>/dev/null)\"; ",
    "echo \"ASGARD_BT=$(settings get secure bluetooth_name 2>/dev/null)\"; ",
    "echo \"ASGARD_PROPS_BEGIN\"; ",
    "getprop; ",
    "echo \"ASGARD_BATTERY_BEGIN\"; ",
    "dumpsys battery; ",
    "echo \"ASGARD_BATTSTATS_BEGIN\"; ",
    "dumpsys batterystats --charged 2>/dev/null | ",
    "grep -E 'Typical:|Rated:|Estimated battery capacity:' | head -n 4"
);

static LAST_ADB_START_ATTEMPT: Mutex<Option<Instant>> = Mutex::new(None);

/// Parses `host:devices-l` lines into structured entries including optional `model:` hints.
pub fn parse_adb_devices_entries(raw: &str) -> Vec<AdbDeviceListEntry> {
    raw.lines()
        .filter_map(|line| {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                return None;
            }
            let mut parts = trimmed.split_whitespace();
            let serial = parts.next()?.trim().to_owned();
            let state = parts.next()?.trim().to_owned();
            if serial.is_empty() || state.is_empty() {
                return None;
            }
            let model_hint = parts.find_map(|tok| {
                let raw_mdl = tok.strip_prefix("model:")?.trim();
                (!raw_mdl.is_empty()).then(|| raw_mdl.replace('_', "-").to_ascii_uppercase())
            });
            Some(AdbDeviceListEntry {
                serial,
                state,
                model_hint,
            })
        })
        .collect()
}

fn find_adb_binary() -> Option<PathBuf> {
    let exe_name = if cfg!(windows) { "adb.exe" } else { "adb" };
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let cand = dir.join(exe_name);
            if cand.is_file() {
                return Some(cand);
            }
        }
    }

    let mut candidates = Vec::new();
    for env_key in ["ANDROID_HOME", "ANDROID_SDK_ROOT"] {
        if let Ok(sdk) = std::env::var(env_key) {
            candidates.push(PathBuf::from(sdk).join("platform-tools").join(exe_name));
        }
    }
    push_platform_adb_paths(&mut candidates);
    candidates.into_iter().find(|p| p.is_file())
}

#[cfg(windows)]
fn push_platform_adb_paths(candidates: &mut Vec<PathBuf>) {
    if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
        candidates.push(
            PathBuf::from(local_app)
                .join("Android")
                .join("Sdk")
                .join("platform-tools")
                .join("adb.exe"),
        );
    }
    if let Ok(profile) = std::env::var("USERPROFILE") {
        candidates.push(
            PathBuf::from(profile)
                .join("platform-tools")
                .join("adb.exe"),
        );
    }
    candidates.push(PathBuf::from(r"D:\platform-tools\adb.exe"));
    candidates.push(PathBuf::from(r"C:\platform-tools\adb.exe"));
    candidates.push(PathBuf::from(r"C:\adb\adb.exe"));
    if let Ok(pf) = std::env::var("ProgramFiles") {
        candidates.push(
            PathBuf::from(pf)
                .join("Android")
                .join("Android Studio")
                .join("bin")
                .join("adb.exe"),
        );
    }
}

#[cfg(not(windows))]
fn push_platform_adb_paths(candidates: &mut Vec<PathBuf>) {
    if let Ok(home) = std::env::var("HOME") {
        candidates.push(
            PathBuf::from(&home)
                .join("Android")
                .join("Sdk")
                .join("platform-tools")
                .join("adb"),
        );
        candidates.push(
            PathBuf::from(&home)
                .join("Library")
                .join("Android")
                .join("sdk")
                .join("platform-tools")
                .join("adb"),
        );
        candidates.push(PathBuf::from(home).join("platform-tools").join("adb"));
    }
    candidates.push(PathBuf::from("/usr/bin/adb"));
    candidates.push(PathBuf::from("/usr/local/bin/adb"));
    candidates.push(PathBuf::from("/opt/homebrew/bin/adb"));
}

fn connect_adb_socket(read_timeout: Duration) -> Option<TcpStream> {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, ADB_PORT));
    let stream = TcpStream::connect_timeout(&addr, ADB_CONNECT_TIMEOUT).ok()?;
    let _ = stream.set_read_timeout(Some(read_timeout));
    let _ = stream.set_write_timeout(Some(ADB_IO_TIMEOUT));
    Some(stream)
}

pub(crate) fn ensure_adb_stream(read_timeout: Duration) -> Option<TcpStream> {
    if let Some(stream) = connect_adb_socket(read_timeout) {
        return Some(stream);
    }
    let should_start = LAST_ADB_START_ATTEMPT.lock().ok().is_some_and(|mut guard| {
        let allow = guard.is_none_or(|t| t.elapsed() >= ADB_START_COOLDOWN);
        if allow {
            *guard = Some(Instant::now());
        }
        allow
    });
    if !should_start {
        return None;
    }

    let mut cmd = Command::new(find_adb_binary()?);
    cmd.arg("start-server")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let _ = cmd.status();
    connect_adb_socket(read_timeout)
}

pub(crate) fn send_adb_packet(stream: &mut TcpStream, cmd: &str) -> std::io::Result<()> {
    let header = format!("{:04x}{cmd}", cmd.len());
    stream.write_all(header.as_bytes())?;
    let mut status = [0u8; 4];
    stream.read_exact(&mut status)?;
    if &status == b"OKAY" {
        return Ok(());
    }
    if &status == b"FAIL" {
        let msg = read_length_prefixed_payload(stream).unwrap_or_default();
        let clean = msg.trim();
        let err = if clean.is_empty() {
            "ADB server rejected command".to_owned()
        } else {
            clean.to_owned()
        };
        return Err(std::io::Error::other(err));
    }
    Err(std::io::Error::other("ADB server rejected command"))
}

pub(crate) fn read_exact_hex_len_payload(
    stream: &mut TcpStream,
    len_buf: [u8; 4],
) -> std::io::Result<String> {
    let len_str = std::str::from_utf8(&len_buf)
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidData, "invalid ADB hex len"))?;
    let len = usize::from_str_radix(len_str, 16)
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidData, "invalid ADB len"))?;
    let mut body = vec![0u8; len.min(MAX_SHELL_OUTPUT_BYTES)];
    stream.read_exact(&mut body)?;
    Ok(String::from_utf8_lossy(&body).into_owned())
}

pub(crate) fn read_length_prefixed_payload(stream: &mut TcpStream) -> std::io::Result<String> {
    let mut len_buf = [0u8; 4];
    stream.read_exact(&mut len_buf)?;
    read_exact_hex_len_payload(stream, len_buf)
}

pub(crate) fn query_adb_devices_entries() -> Vec<AdbDeviceListEntry> {
    let Some(mut stream) = ensure_adb_stream(ADB_IO_TIMEOUT) else {
        return Vec::new();
    };
    if send_adb_packet(&mut stream, "host:devices-l").is_err() {
        return Vec::new();
    }
    read_length_prefixed_payload(&mut stream)
        .map(|payload| parse_adb_devices_entries(&payload))
        .unwrap_or_default()
}

pub(crate) fn query_adb_shell(serial: &str, shell_cmd: &str) -> Option<String> {
    let mut stream = connect_adb_socket(ADB_IO_TIMEOUT)?;
    send_adb_packet(&mut stream, &format!("host:transport:{serial}")).ok()?;
    send_adb_packet(&mut stream, &format!("shell:{shell_cmd}")).ok()?;

    let mut out = Vec::with_capacity(8192);
    let mut chunk = [0u8; 4096];
    while out.len() < MAX_SHELL_OUTPUT_BYTES {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                let take = n.min(MAX_SHELL_OUTPUT_BYTES - out.len());
                out.extend_from_slice(&chunk[..take]);
            }
        }
    }
    Some(String::from_utf8_lossy(&out).into_owned())
}

/// Reboots an ADB-connected device into Download Mode.
pub fn adb_reboot_download(serial: Option<&str>) -> std::result::Result<(), String> {
    let mut stream =
        ensure_adb_stream(ADB_IO_TIMEOUT).ok_or_else(|| "ADB server is not running".to_owned())?;
    let transport_cmd = match serial.map(str::trim).filter(|s| !s.is_empty()) {
        Some(s) => format!("host:transport:{s}"),
        None => "host:transport-any".to_owned(),
    };
    send_adb_packet(&mut stream, &transport_cmd).map_err(|e| e.to_string())?;
    send_adb_packet(&mut stream, "reboot:download").map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_adb_devices_entries_with_and_without_model_hint() {
        let raw = concat!(
            "RRGYC063QZR device product:e1sxxx model:SM_S921B device:e1s transport_id:1\n",
            "192.168.1.50:39421 offline product:e1s\n",
        );
        let entries = parse_adb_devices_entries(raw);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].serial, "RRGYC063QZR");
        assert_eq!(entries[0].state, "device");
        assert_eq!(entries[0].model_hint.as_deref(), Some("SM-S921B"));
        assert_eq!(entries[1].state, "offline");
        assert_eq!(entries[1].model_hint, None);
    }
}
