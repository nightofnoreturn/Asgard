//! Wireless ADB mDNS service discovery, QR pairing sessions, and pairing/connect helpers.

use std::io::Read;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::device::adb::{
    ADB_IO_TIMEOUT, ADB_PAIR_TIMEOUT, ensure_adb_stream, query_adb_devices_entries,
    read_exact_hex_len_payload, read_length_prefixed_payload, send_adb_packet,
};
use crate::device::types::AdbMdnsService;
use crate::meta::APP_ID;

static QR_NONCE_COUNTER: AtomicU64 = AtomicU64::new(1);

/// Parses `host:mdns:services` lines (`instance\tservice_type\tip:port`).
pub fn parse_mdns_services_output(raw: &str) -> Vec<AdbMdnsService> {
    raw.lines()
        .filter_map(|line| {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with("List of discovered") {
                return None;
            }
            let mut cols = trimmed.split('\t').map(str::trim);
            let instance = cols.next().filter(|s| !s.is_empty())?;
            let service_type = cols.next().filter(|s| !s.is_empty())?;
            let address = cols.next().filter(|s| !s.is_empty())?;
            Some(AdbMdnsService {
                instance: instance.to_owned(),
                service_type: service_type.to_owned(),
                address: address.to_owned(),
            })
        })
        .collect()
}

/// Generates a `(service_name, password, qr_payload)` tuple for wireless ADB QR pairing.
pub fn generate_adb_qr_session() -> (String, String, String) {
    const ALNUM: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnpqrstuvwxyz23456789";

    fn next_u64(state: &mut u64) -> u64 {
        *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = *state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn gen_token(state: &mut u64, len: usize) -> String {
        (0..len)
            .map(|_| ALNUM[(next_u64(state) as usize) % ALNUM.len()] as char)
            .collect()
    }

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x517C_C1B7_2722_0A95);
    let nonce = QR_NONCE_COUNTER.fetch_add(1, Ordering::Relaxed);
    let mut seed = nanos ^ nonce.rotate_left(17);

    let service_name = format!("{APP_ID}-{}", gen_token(&mut seed, 8));
    let password = gen_token(&mut seed, 10);
    let payload = format!("WIFI:T:ADB;S:{service_name};P:{password};;");
    (service_name, password, payload)
}

/// Queries the local ADB server for discovered `_adb-tls-*._tcp` mDNS services.
pub fn list_adb_mdns_services() -> Vec<AdbMdnsService> {
    let Some(mut stream) = ensure_adb_stream(ADB_IO_TIMEOUT) else {
        return Vec::new();
    };
    if send_adb_packet(&mut stream, "host:mdns:services").is_err() {
        return Vec::new();
    }
    read_length_prefixed_payload(&mut stream)
        .map(|payload| parse_mdns_services_output(&payload))
        .unwrap_or_default()
}

/// Pairs with a wireless ADB endpoint using its `ip:port` and pairing code.
pub fn adb_pair_wireless(address: &str, code: &str) -> std::result::Result<String, String> {
    let (addr, pwd) = (address.trim(), code.trim());
    if addr.is_empty() || !addr.contains(':') {
        return Err("Enter IP:port".to_owned());
    }
    if pwd.is_empty() {
        return Err("Enter pairing code".to_owned());
    }
    let mut stream = ensure_adb_stream(ADB_PAIR_TIMEOUT)
        .ok_or_else(|| "ADB server is not running".to_owned())?;
    send_adb_packet(&mut stream, &format!("host:pair:{pwd}:{addr}")).map_err(|e| e.to_string())?;

    let mut next = [0u8; 4];
    stream.read_exact(&mut next).map_err(|e| e.to_string())?;
    match &next {
        b"OKAY" => {
            let clean = read_length_prefixed_payload(&mut stream)
                .map_err(|e| e.to_string())?
                .trim()
                .to_owned();
            if clean.to_ascii_lowercase().starts_with("failed") {
                Err(clean)
            } else {
                Ok(clean)
            }
        }
        b"FAIL" => Err(read_length_prefixed_payload(&mut stream)
            .map_err(|e| e.to_string())?
            .trim()
            .to_owned()),
        _ => {
            let clean = read_exact_hex_len_payload(&mut stream, next)
                .map_err(|e| e.to_string())?
                .trim()
                .to_owned();
            if clean.to_ascii_lowercase().contains("successfully paired") {
                Ok(clean)
            } else {
                Err(clean)
            }
        }
    }
}

/// Connects to an already-paired wireless ADB endpoint (`ip:port`).
pub fn adb_connect_wireless(address: &str) -> std::result::Result<String, String> {
    let addr = address.trim();
    if addr.is_empty() || !addr.contains(':') {
        return Err("Enter IP:port".to_owned());
    }
    let mut stream = ensure_adb_stream(ADB_PAIR_TIMEOUT)
        .ok_or_else(|| "ADB server is not running".to_owned())?;
    send_adb_packet(&mut stream, &format!("host:connect:{addr}")).map_err(|e| e.to_string())?;
    let clean = read_length_prefixed_payload(&mut stream)
        .map_err(|e| e.to_string())?
        .trim()
        .to_owned();
    if clean.to_ascii_lowercase().contains("connected to") {
        Ok(clean)
    } else {
        Err(clean)
    }
}

fn extract_guid_from_pair_message(msg: &str) -> Option<&str> {
    let start = msg.find("[guid=")? + "[guid=".len();
    let end = msg[start..].find(']')?;
    let guid = msg[start..start + end].trim();
    (!guid.is_empty()).then_some(guid)
}

/// Pairs with a wireless endpoint and ensures its `_adb-tls-connect._tcp` service is connected.
pub fn adb_pair_and_connect_wireless(
    address: &str,
    code: &str,
) -> std::result::Result<String, String> {
    let pair_msg = adb_pair_wireless(address, code)?;
    let guid = extract_guid_from_pair_message(&pair_msg);
    let host_ip = address.trim().rsplit_once(':').map(|(h, _)| h);
    std::thread::sleep(Duration::from_millis(650));

    let already_attached = query_adb_devices_entries()
        .iter()
        .any(|entry| entry.state == "device" && guid.is_some_and(|g| entry.serial.contains(g)));
    if already_attached {
        return Ok(pair_msg);
    }

    let services = list_adb_mdns_services();
    let target = services
        .iter()
        .find(|svc| {
            svc.service_type == "_adb-tls-connect._tcp"
                && guid.is_some_and(|g| svc.instance.eq_ignore_ascii_case(g))
        })
        .or_else(|| {
            services.iter().find(|svc| {
                svc.service_type == "_adb-tls-connect._tcp"
                    && host_ip.is_some_and(|ip| svc.address.starts_with(&format!("{ip}:")))
            })
        });
    if let Some(svc) = target {
        let _ = adb_connect_wireless(&svc.address);
    }
    Ok(pair_msg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_mdns_services_and_generates_unique_qr_sessions() {
        let mdns_raw = concat!(
            "adb-RRGYC063QZR-kjkCXG\t_adb-tls-pairing._tcp\t192.168.1.4:45699\n",
            "adb-RRGYC063QZR-kjkCXG\t_adb-tls-connect._tcp\t192.168.1.4:46553\n",
        );
        let list = parse_mdns_services_output(mdns_raw);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].address, "192.168.1.4:45699");
        assert_eq!(list[1].service_type, "_adb-tls-connect._tcp");

        let (svc1, pw1, qr1) = generate_adb_qr_session();
        let (svc2, _, _) = generate_adb_qr_session();
        assert!(svc1.starts_with("asgard-"));
        assert_eq!(pw1.len(), 10);
        assert_eq!(qr1, format!("WIFI:T:ADB;S:{svc1};P:{pw1};;"));
        assert_ne!(svc1, svc2);
    }
}
