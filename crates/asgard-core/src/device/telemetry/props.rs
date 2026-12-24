//! Property parsing and device record assembly for ADB telemetry output.

use std::collections::HashMap;

use crate::device::telemetry::BatteryAcc;
use crate::device::types::{
    AdbTransport, ConnectedSamsungDevice, DeviceConnectionMode,
    extract_color_code_from_product_code, is_samsung_device,
};

/// Parses `ro.build.version.oneui` integer encoding (e.g. `90000` -> `"9.0"`).
pub fn parse_one_ui_prop(raw: &str) -> Option<String> {
    let val: u32 = raw.trim().parse().ok()?;
    if val < 10_000 {
        return None;
    }
    format_version_triplet(val / 10_000, (val % 10_000) / 100, val % 100)
}

/// Maps `ro.build.version.sep` fallback encoding (e.g. `180000` -> `"9.0"`).
pub fn parse_sep_as_one_ui(raw: &str) -> Option<String> {
    let val: u32 = raw.trim().parse().ok()?;
    if val < 100_000 {
        return None;
    }
    let major = (val / 10_000).saturating_sub(9);
    if major == 0 {
        return None;
    }
    format_version_triplet(major, (val % 10_000) / 100, val % 100)
}

fn format_version_triplet(major: u32, minor: u32, patch: u32) -> Option<String> {
    if patch > 0 {
        Some(format!("{major}.{minor}.{patch}"))
    } else {
        Some(format!("{major}.{minor}"))
    }
}

/// Decodes a battery QR manufacturing date string (e.g. `...+DL1YA22AS+...` -> `2025-10-22`).
pub fn decode_samsung_battery_qr_date(qr: &str) -> Option<String> {
    let part = qr.trim().split('+').nth(1)?.trim();
    let bytes = part.as_bytes();
    if bytes.len() < 7 || !part.is_ascii() {
        return None;
    }
    let year = match bytes[3] {
        b'H' => 2016,
        b'J' => 2017,
        b'K' => 2018,
        b'M' => 2019,
        b'N' => 2020,
        b'R' => 2021,
        b'T' => 2022,
        b'W' => 2023,
        b'X' => 2024,
        b'Y' => 2025,
        b'Z' => 2026,
        _ => return None,
    };
    let month: u8 = match bytes[4] {
        b'1'..=b'9' => bytes[4] - b'0',
        b'A' => 10,
        b'B' => 11,
        b'C' => 12,
        _ => return None,
    };
    let day: u8 = std::str::from_utf8(&bytes[5..7]).ok()?.parse().ok()?;
    (1..=31)
        .contains(&day)
        .then(|| format!("{year:04}-{month:02}-{day:02}"))
}

pub(crate) fn strip_brackets(raw: &str) -> &str {
    raw.trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .trim()
}

pub(crate) fn format_yyyymmdd(raw: &str) -> Option<String> {
    let clean = strip_brackets(raw);
    (clean.len() == 8 && clean.bytes().all(|b| b.is_ascii_digit()))
        .then(|| format!("{}-{}-{}", &clean[..4], &clean[4..6], &clean[6..8]))
}

pub(crate) fn parse_getprop_line(line: &str) -> Option<(String, String)> {
    let (left, right) = line.trim().strip_prefix('[')?.split_once("]: [")?;
    let key = left.trim();
    let val = right.strip_suffix(']')?.trim();
    (!key.is_empty()).then(|| (key.to_owned(), val.to_owned()))
}

fn first_prop(props: &HashMap<String, String>, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|k| {
        props
            .get(*k)
            .map(String::as_str)
            .map(str::trim)
            .filter(|v| !v.is_empty() && !v.eq_ignore_ascii_case("unknown") && *v != "null")
            .map(ToOwned::to_owned)
    })
}

fn extract_bootloader_locked(props: &HashMap<String, String>) -> Option<bool> {
    match first_prop(props, &["ro.boot.vbmeta.device_state"]).as_deref() {
        Some(s) if s.eq_ignore_ascii_case("locked") => Some(true),
        Some(s) if s.eq_ignore_ascii_case("unlocked") => Some(false),
        _ => match first_prop(props, &["ro.boot.flash.locked"]).as_deref() {
            Some("1") => Some(true),
            Some("0") => Some(false),
            _ => None,
        },
    }
}

fn extract_soc_model(props: &HashMap<String, String>) -> Option<String> {
    let mfg = first_prop(props, &["ro.soc.manufacturer"]);
    let chip = first_prop(
        props,
        &["ro.soc.model", "ro.hardware.chipname", "ro.board.platform"],
    );
    match (mfg, chip) {
        (Some(m), Some(c)) if !c.to_ascii_lowercase().contains(&m.to_ascii_lowercase()) => {
            Some(format!("{m} {c}"))
        }
        (_, Some(c)) => Some(c),
        _ => None,
    }
}

fn extract_cp_build(props: &HashMap<String, String>) -> Option<String> {
    first_prop(props, &["ril.sw_ver"])
        .or_else(|| {
            first_prop(props, &["gsm.version.baseband"]).and_then(|raw_bb| {
                raw_bb
                    .split(',')
                    .map(str::trim)
                    .find(|s| !s.is_empty() && !s.eq_ignore_ascii_case("unknown"))
                    .map(ToOwned::to_owned)
            })
        })
        .map(|s| s.to_ascii_uppercase())
}

fn apply_identity_fields(
    dev: &mut ConnectedSamsungDevice,
    device_id: &str,
    transport: AdbTransport,
    name_setting: Option<String>,
    bt_setting: Option<String>,
    props: &HashMap<String, String>,
) {
    dev.friendly_name = name_setting
        .or(bt_setting)
        .or_else(|| {
            first_prop(
                props,
                &[
                    "ro.product.marketname",
                    "ro.product.vendor.marketname",
                    "ro.config.marketing_name",
                ],
            )
        })
        .unwrap_or_else(|| dev.model.clone());
    dev.codename = first_prop(props, &["ro.product.device", "ro.product.vendor.device"]);
    dev.product_code = first_prop(props, &["ril.product_code", "ril.product_code2"])
        .map(|s| s.to_ascii_uppercase());
    dev.color_code = dev
        .product_code
        .as_deref()
        .and_then(|pc| extract_color_code_from_product_code(&dev.model, pc));
    dev.serial =
        first_prop(props, &["ro.serialno", "ro.boot.serialno"]).map(|s| s.to_ascii_uppercase());
    dev.usb_serial = if transport == AdbTransport::Usb {
        Some(device_id.trim().to_ascii_uppercase())
    } else {
        dev.serial.clone()
    };
    dev.csc = first_prop(
        props,
        &[
            "ro.csc.sales_code",
            "ro.boot.carrierid",
            "ril.matchedcsc",
            "persist.omc.sales_code",
            "ro.boot.sales_code",
        ],
    )
    .map(|s| s.to_ascii_uppercase());
    dev.country_code = first_prop(props, &["ro.csc.country_code"]);
    dev.country_iso =
        first_prop(props, &["ro.csc.countryiso_code"]).map(|s| s.to_ascii_uppercase());
    dev.multi_csc = first_prop(props, &["ro.omc.multi_csc"]).map(|s| s.to_ascii_uppercase());
}

fn apply_firmware_fields(dev: &mut ConnectedSamsungDevice, props: &HashMap<String, String>) {
    dev.one_ui_version = first_prop(props, &["ro.build.version.oneui"])
        .and_then(|v| parse_one_ui_prop(&v))
        .or_else(|| {
            first_prop(props, &["ro.build.version.sep"]).and_then(|v| parse_sep_as_one_ui(&v))
        });
    dev.android_version = first_prop(props, &["ro.build.version.release"]);
    dev.sdk_version = first_prop(props, &["ro.build.version.sdk"]);
    dev.security_patch = first_prop(props, &["ro.build.version.security_patch"]);
    dev.firmware_build = first_prop(props, &["ro.build.PDA"]).map(|s| s.to_ascii_uppercase());
    dev.csc_build = first_prop(props, &["ril.official_cscver", "ro.omc.build.version"])
        .map(|s| s.to_ascii_uppercase());
    dev.cp_build = extract_cp_build(props);
    dev.bootloader_build =
        first_prop(props, &["ro.bootloader", "ro.boot.bootloader"]).map(|s| s.to_ascii_uppercase());
    dev.build_display_id = first_prop(props, &["ro.build.display.id"]);
    dev.changelist = first_prop(props, &["ro.build.changelist"]);
    dev.knox_warranty_bit = first_prop(props, &["ro.boot.warranty_bit"]).map(|raw| {
        if raw.starts_with("0x") || raw.starts_with("0X") {
            raw
        } else {
            format!("0x{raw}")
        }
    });
    dev.bootloader_locked = extract_bootloader_locked(props);
    dev.soc_model = extract_soc_model(props);
    dev.in_maintenance_mode = first_prop(props, &["persist.sys.is_in_maintenance_mode"])
        .is_some_and(|v| v.eq_ignore_ascii_case("true") || v == "1");
}

pub(crate) fn build_device_from_telemetry(
    device_id: &str,
    transport: AdbTransport,
    name_setting: Option<String>,
    bt_setting: Option<String>,
    props: &HashMap<String, String>,
    bat: BatteryAcc,
) -> Option<ConnectedSamsungDevice> {
    let manufacturer = first_prop(
        props,
        &["ro.product.manufacturer", "ro.product.vendor.manufacturer"],
    )
    .unwrap_or_default();
    let brand =
        first_prop(props, &["ro.product.brand", "ro.product.vendor.brand"]).unwrap_or_default();
    let model = first_prop(
        props,
        &[
            "ro.product.model",
            "ro.product.vendor.model",
            "ro.boot.em.model",
        ],
    )
    .map(|m| m.to_ascii_uppercase())?;
    if !is_samsung_device(&manufacturer, &model, &brand) {
        return None;
    }

    let mut dev = ConnectedSamsungDevice {
        device_id: device_id.to_owned(),
        connection_mode: DeviceConnectionMode::AdbReady,
        transport,
        manufacturer,
        model,
        battery_percent: bat.percent(),
        battery_status: bat.status,
        battery_powered: bat.powered,
        battery_temp_tenths_c: bat.temp_tenths_c,
        battery_voltage_mv: bat.voltage_mv,
        battery_health_percent: bat.bsoh_health.or(bat.asoc_health),
        battery_capacity_typical_mah: bat.typical_mah.or(bat.est_mah),
        battery_cycle_count: bat.usage_cycles.or(bat.efs_cycles),
        battery_manufacture_date: bat
            .llb_man_date
            .or(bat.qr_man_date)
            .or(bat.llb_cal_date)
            .or_else(|| {
                first_prop(props, &["ril.rfcal_date", "ril.rfcal_date2"])
                    .and_then(|s| format_yyyymmdd(&s))
            }),
        battery_first_use_date: bat.first_use_date,
        battery_current_ma: bat.current_ma,
        battery_peak_temp_tenths_c: bat.peak_temp_tenths_c,
        battery_capacity_rated_mah: bat.rated_mah,
        ..ConnectedSamsungDevice::default()
    };
    apply_identity_fields(
        &mut dev,
        device_id,
        transport,
        name_setting,
        bt_setting,
        props,
    );
    apply_firmware_fields(&mut dev, props);
    Some(dev)
}
