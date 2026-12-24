//! Device scanning and deduplication across USB ADB, Wi-Fi ADB, and Windows WPD.

use std::collections::HashSet;

use crate::device::adb::{TELEMETRY_SHELL_CMD, query_adb_devices_entries, query_adb_shell};
use crate::device::telemetry::parse_adb_telemetry_output;
use crate::device::types::{
    AdbDeviceListEntry, AdbTransport, ConnectedSamsungDevice, DeviceConnectionMode,
    extract_serial_from_mdns_instance, infer_transport_from_serial, is_samsung_device,
};
use crate::device::wpd::scan_wpd_samsung_devices;

fn serial_matches_entry(serial: &str, candidates: &HashSet<String>) -> bool {
    let upper = serial.trim().to_ascii_uppercase();
    candidates.contains(&upper)
        || extract_serial_from_mdns_instance(&upper).is_some_and(|mid| candidates.contains(&mid))
}

fn device_serial_candidates(dev: &ConnectedSamsungDevice) -> Vec<String> {
    let mut keys = Vec::with_capacity(4);
    for raw in [dev.serial.as_deref(), dev.usb_serial.as_deref()]
        .into_iter()
        .flatten()
    {
        let u = raw.trim().to_ascii_uppercase();
        if !u.is_empty() && !keys.contains(&u) {
            keys.push(u);
        }
    }
    if dev.transport == AdbTransport::Usb
        && dev.connection_mode != DeviceConnectionMode::UsbStandard
    {
        let u = dev.device_id.trim().to_ascii_uppercase();
        if !u.is_empty() && !keys.contains(&u) {
            keys.push(u);
        }
    }
    if let Some(mid) = extract_serial_from_mdns_instance(&dev.device_id)
        && !keys.contains(&mid)
    {
        keys.push(mid);
    }
    keys
}

fn build_unauthorized_device(
    entry: AdbDeviceListEntry,
) -> (Option<String>, ConnectedSamsungDevice) {
    let transport = infer_transport_from_serial(&entry.serial);
    let model = entry
        .model_hint
        .clone()
        .unwrap_or_else(|| "Samsung Device".to_owned());
    let serial = if transport == AdbTransport::Usb {
        Some(entry.serial.to_ascii_uppercase())
    } else {
        extract_serial_from_mdns_instance(&entry.serial)
    };
    let friendly_name = entry.model_hint.unwrap_or_else(|| entry.serial.clone());
    let dev = ConnectedSamsungDevice {
        device_id: entry.serial,
        connection_mode: DeviceConnectionMode::AdbUnauthorized,
        transport,
        friendly_name,
        manufacturer: "samsung".to_owned(),
        model,
        serial: serial.clone(),
        usb_serial: serial.clone(),
        ..ConnectedSamsungDevice::default()
    };
    (serial, dev)
}

/// Merges ready ADB, unauthorized ADB, and WPD entries with precedence
/// USB ADB > Wi-Fi ADB > unauthorized ADB > standard USB (WPD).
pub fn merge_and_deduplicate_devices(
    mut adb_ready: Vec<ConnectedSamsungDevice>,
    adb_unauth: Vec<AdbDeviceListEntry>,
    wpd_devices: Vec<ConnectedSamsungDevice>,
) -> Vec<ConnectedSamsungDevice> {
    adb_ready.sort_by_key(|d| match d.transport {
        AdbTransport::Usb => 0u8,
        AdbTransport::Wifi => 1u8,
    });

    let mut out = Vec::with_capacity(adb_ready.len() + wpd_devices.len());
    let mut seen_serials = HashSet::new();
    for dev in adb_ready {
        let cands = device_serial_candidates(&dev);
        if cands.iter().any(|k| seen_serials.contains(k)) {
            continue;
        }
        seen_serials.extend(cands);
        out.push(dev);
    }

    let mut used_unauth = HashSet::new();
    for mut wpd in wpd_devices {
        let cands = device_serial_candidates(&wpd);
        if cands.iter().any(|k| seen_serials.contains(k)) {
            continue;
        }
        if cands.is_empty()
            && out
                .iter()
                .any(|d| d.is_adb_ready() && d.model.eq_ignore_ascii_case(&wpd.model))
        {
            continue;
        }
        let cand_set: HashSet<String> = cands.iter().cloned().collect();
        if let Some(entry) = adb_unauth.iter().find(|e| {
            !used_unauth.contains(&e.serial) && serial_matches_entry(&e.serial, &cand_set)
        }) {
            used_unauth.insert(entry.serial.clone());
            wpd.connection_mode = DeviceConnectionMode::AdbUnauthorized;
        } else {
            wpd.connection_mode = DeviceConnectionMode::UsbStandard;
        }
        seen_serials.extend(cands);
        out.push(wpd);
    }

    for entry in adb_unauth {
        if used_unauth.contains(&entry.serial) || serial_matches_entry(&entry.serial, &seen_serials)
        {
            continue;
        }
        if let Some(ref hint) = entry.model_hint
            && !is_samsung_device("", hint, "")
        {
            continue;
        }
        let (serial, dev) = build_unauthorized_device(entry);
        if let Some(sn) = serial {
            seen_serials.insert(sn);
        }
        out.push(dev);
    }
    out
}

/// Scans connected Samsung devices across ADB (USB + Wi-Fi) and Windows WPD.
pub fn scan_connected_samsung_devices() -> Vec<ConnectedSamsungDevice> {
    let mut adb_ready = Vec::new();
    let mut adb_unauth = Vec::new();
    for entry in query_adb_devices_entries() {
        if entry.state == "device" {
            let transport = infer_transport_from_serial(&entry.serial);
            if let Some(raw) = query_adb_shell(&entry.serial, TELEMETRY_SHELL_CMD)
                && let Some(dev) = parse_adb_telemetry_output(&entry.serial, transport, &raw)
            {
                adb_ready.push(dev);
            }
        } else if entry.state == "unauthorized" || entry.state == "authorizing" {
            adb_unauth.push(entry);
        }
    }
    merge_and_deduplicate_devices(adb_ready, adb_unauth, scan_wpd_samsung_devices())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stub_device(
        id: &str,
        mode: DeviceConnectionMode,
        transport: AdbTransport,
        serial: Option<&str>,
    ) -> ConnectedSamsungDevice {
        ConnectedSamsungDevice {
            device_id: id.into(),
            connection_mode: mode,
            transport,
            friendly_name: "My Galaxy".into(),
            manufacturer: "samsung".into(),
            model: "SM-S921B".into(),
            serial: serial.map(str::to_owned),
            usb_serial: serial.map(str::to_owned),
            ..ConnectedSamsungDevice::default()
        }
    }

    #[test]
    fn deduplicates_by_precedence_and_merges_unauth_with_wpd() {
        let usb = stub_device(
            "RRGYC063QZR",
            DeviceConnectionMode::AdbReady,
            AdbTransport::Usb,
            Some("RRGYC063QZR"),
        );
        let wifi = stub_device(
            "adb-RRGYC063QZR-kjkCXG._adb-tls-connect._tcp",
            DeviceConnectionMode::AdbReady,
            AdbTransport::Wifi,
            Some("RRGYC063QZR"),
        );
        let wpd = stub_device(
            r"\\?\usb#vid_04e8#...",
            DeviceConnectionMode::UsbStandard,
            AdbTransport::Usb,
            Some("RRGYC063QZR"),
        );

        let ready = merge_and_deduplicate_devices(vec![wifi, usb], Vec::new(), vec![wpd.clone()]);
        assert_eq!(ready.len(), 1);
        assert_eq!(ready[0].transport, AdbTransport::Usb);
        assert_eq!(ready[0].connection_mode, DeviceConnectionMode::AdbReady);

        let unauth = AdbDeviceListEntry {
            serial: "RRGYC063QZR".into(),
            state: "unauthorized".into(),
            model_hint: Some("SM-S921B".into()),
        };
        let merged = merge_and_deduplicate_devices(Vec::new(), vec![unauth], vec![wpd.clone()]);
        assert_eq!(merged.len(), 1);
        assert_eq!(
            merged[0].connection_mode,
            DeviceConnectionMode::AdbUnauthorized
        );
        assert_eq!(merged[0].friendly_name, "My Galaxy");

        let wpd_only = merge_and_deduplicate_devices(Vec::new(), Vec::new(), vec![wpd]);
        assert_eq!(wpd_only.len(), 1);
        assert_eq!(
            wpd_only[0].connection_mode,
            DeviceConnectionMode::UsbStandard
        );
    }
}
