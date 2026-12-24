//! Battery diagnostics accumulator and ADB telemetry parser.

pub mod props;

use std::collections::HashMap;

use crate::device::types::{AdbTransport, BatteryStatus, ConnectedSamsungDevice};
pub use props::{decode_samsung_battery_qr_date, parse_one_ui_prop, parse_sep_as_one_ui};
use props::{build_device_from_telemetry, parse_getprop_line};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    Header,
    Props,
    Battery,
    BattStats,
}

#[derive(Default)]
pub(crate) struct BatteryAcc {
    summary_done: bool,
    scale: u32,
    raw_level: Option<u32>,
    pub(crate) status: BatteryStatus,
    pub(crate) powered: bool,
    pub(crate) temp_tenths_c: Option<i32>,
    pub(crate) peak_temp_tenths_c: Option<i32>,
    pub(crate) voltage_mv: Option<u32>,
    pub(crate) current_ma: Option<i32>,
    pub(crate) asoc_health: Option<u8>,
    pub(crate) bsoh_health: Option<u8>,
    pub(crate) usage_cycles: Option<u32>,
    pub(crate) efs_cycles: Option<u32>,
    pub(crate) first_use_date: Option<String>,
    pub(crate) llb_man_date: Option<String>,
    pub(crate) llb_cal_date: Option<String>,
    pub(crate) qr_man_date: Option<String>,
    pub(crate) typical_mah: Option<u32>,
    pub(crate) est_mah: Option<u32>,
    pub(crate) rated_mah: Option<u32>,
}

impl BatteryAcc {
    fn new() -> Self {
        Self {
            scale: 100,
            ..Self::default()
        }
    }

    fn parse_battery_line(&mut self, trimmed: &str) {
        self.parse_efs_line(trimmed);
        if trimmed.starts_with('[')
            || trimmed.starts_with("mBatteryChangedConditionCounts")
            || trimmed.starts_with("EFS Factory")
            || trimmed.starts_with("BatteryInfoBackUp")
        {
            self.summary_done = true;
        }
        if !self.summary_done {
            self.parse_summary_kv(trimmed);
        }
    }

    fn parse_efs_line(&mut self, trimmed: &str) {
        if let Some(raw) = trimmed.strip_prefix("mSavedBatteryAsoc:") {
            self.asoc_health = parse_pct(raw).or(self.asoc_health);
        } else if let Some((_, raw)) = trimmed.split_once("AsocData efsValue:")
            && self.asoc_health.is_none()
        {
            self.asoc_health = parse_pct(raw);
        } else if let Some(raw) = trimmed.strip_prefix("mSavedBatteryBsoh:") {
            self.bsoh_health = parse_pct(raw).or(self.bsoh_health);
        } else if let Some(raw) = trimmed.strip_prefix("mSavedBatteryMaxTemp:") {
            self.peak_temp_tenths_c = parse_temp(raw).or(self.peak_temp_tenths_c);
        } else if let Some((_, raw)) = trimmed.split_once("MaxTempData efsValue:")
            && self.peak_temp_tenths_c.is_none()
        {
            self.peak_temp_tenths_c = parse_temp(raw);
        } else if let Some(raw) = trimmed.strip_prefix("mSavedBatteryUsage:") {
            self.usage_cycles = parse_bracketed_u32(raw)
                .map(|v| v / 100)
                .or(self.usage_cycles);
        } else if let Some((_, raw)) = trimmed.split_once("DischargeLevelData efsValue:") {
            self.efs_cycles = parse_bracketed_u32(raw)
                .map(|v| v / 100)
                .or(self.efs_cycles);
        } else if let Some(raw) = trimmed.strip_prefix("battery FirstUseDate:") {
            self.first_use_date = props::format_yyyymmdd(raw).or(self.first_use_date.take());
        } else if let Some((_, raw)) = trimmed.split_once("FirstUseDateData efsValue:")
            && self.first_use_date.is_none()
        {
            self.first_use_date = props::format_yyyymmdd(raw);
        } else if let Some(raw) = trimmed.strip_prefix("LLB MAN:") {
            self.llb_man_date = props::format_yyyymmdd(raw).or(self.llb_man_date.take());
        } else if let Some(raw) = trimmed.strip_prefix("LLB CAL:") {
            self.llb_cal_date = props::format_yyyymmdd(raw).or(self.llb_cal_date.take());
        } else if let Some((_, raw)) = trimmed.split_once("QrData efsValue:") {
            self.qr_man_date = decode_samsung_battery_qr_date(raw).or(self.qr_man_date.take());
        }
    }

    fn parse_summary_kv(&mut self, trimmed: &str) {
        let Some((k, v)) = trimmed.split_once(':') else {
            return;
        };
        let (key, val) = (k.trim(), v.trim());
        match key {
            "AC powered" | "USB powered" | "Wireless powered" | "Dock powered" => {
                if val.eq_ignore_ascii_case("true") {
                    self.powered = true;
                }
            }
            "status" => {
                if let Ok(code) = val.parse::<u8>() {
                    self.status = BatteryStatus::from_code(code);
                }
            }
            "level" => self.raw_level = val.parse::<u32>().ok().or(self.raw_level),
            "scale" => {
                if let Ok(sc) = val.parse::<u32>()
                    && sc > 0
                {
                    self.scale = sc;
                }
            }
            "temperature" => self.temp_tenths_c = val.parse::<i32>().ok().or(self.temp_tenths_c),
            "voltage" => {
                if let Ok(mv) = val.parse::<u32>()
                    && mv > 0
                {
                    self.voltage_mv = Some(mv);
                }
            }
            "current now" => self.current_ma = val.parse::<i32>().ok().or(self.current_ma),
            _ => {}
        }
    }

    fn parse_battstats_line(&mut self, trimmed: &str) {
        if let Some(mah) = parse_digits_after(trimmed, "Typical:")
            && self.typical_mah.is_none()
        {
            self.typical_mah = Some(mah);
        } else if let Some(mah) = parse_digits_after(trimmed, "Estimated battery capacity:")
            && self.est_mah.is_none()
        {
            self.est_mah = Some(mah);
        }
        if self.rated_mah.is_none() {
            self.rated_mah = parse_digits_after(trimmed, "Rated:");
        }
    }

    pub(crate) fn percent(&self) -> Option<u8> {
        self.raw_level
            .map(|lvl| ((lvl * 100) / self.scale.max(1)).min(100) as u8)
    }
}

fn parse_bracketed_u32(raw: &str) -> Option<u32> {
    props::strip_brackets(raw).parse::<u32>().ok()
}

fn parse_pct(raw: &str) -> Option<u8> {
    parse_bracketed_u32(raw)
        .filter(|v| (1..=100).contains(v))
        .map(|v| v as u8)
}

fn parse_temp(raw: &str) -> Option<i32> {
    props::strip_brackets(raw)
        .parse::<i32>()
        .ok()
        .filter(|t| (1..1500).contains(t))
}

fn parse_digits_after(line: &str, marker: &str) -> Option<u32> {
    let (_, rest) = line.split_once(marker)?;
    let digits: String = rest
        .trim()
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits.parse::<u32>().ok().filter(|&v| v > 0)
}

fn clean_setting(val: &str) -> Option<String> {
    let clean = val.trim();
    (!clean.is_empty() && clean != "null").then(|| clean.to_owned())
}

/// Parses the combined ADB telemetry output into a [`ConnectedSamsungDevice`].
pub fn parse_adb_telemetry_output(
    device_id: &str,
    transport: AdbTransport,
    raw: &str,
) -> Option<ConnectedSamsungDevice> {
    let mut section = Section::Header;
    let mut name_setting = None;
    let mut bt_setting = None;
    let mut props = HashMap::new();
    let mut bat = BatteryAcc::new();

    for line in raw.lines() {
        let trimmed = line.trim();
        match trimmed {
            "ASGARD_PROPS_BEGIN" => section = Section::Props,
            "ASGARD_BATTERY_BEGIN" => section = Section::Battery,
            "ASGARD_BATTSTATS_BEGIN" => section = Section::BattStats,
            _ => match section {
                Section::Header => {
                    if let Some(val) = trimmed.strip_prefix("ASGARD_NAME=") {
                        name_setting = clean_setting(val).or(name_setting);
                    } else if let Some(val) = trimmed.strip_prefix("ASGARD_BT=") {
                        bt_setting = clean_setting(val).or(bt_setting);
                    }
                }
                Section::Props => {
                    if let Some((k, v)) = parse_getprop_line(trimmed) {
                        props.insert(k, v);
                    }
                }
                Section::Battery => bat.parse_battery_line(trimmed),
                Section::BattStats => bat.parse_battstats_line(trimmed),
            },
        }
    }

    build_device_from_telemetry(device_id, transport, name_setting, bt_setting, &props, bat)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_one_ui_sep_and_battery_qr_dates() {
        assert_eq!(parse_one_ui_prop("90000").as_deref(), Some("9.0"));
        assert_eq!(parse_one_ui_prop("60101").as_deref(), Some("6.1.1"));
        assert_eq!(parse_sep_as_one_ui("180000").as_deref(), Some("9.0"));
        assert_eq!(
            decode_samsung_battery_qr_date("GH43-05193A+DL1YA22AS+01294N").as_deref(),
            Some("2025-10-22")
        );
    }

    #[test]
    fn parses_full_samsung_telemetry_and_filters_other_vendors() {
        let raw = concat!(
            "ASGARD_NAME=Galaxy Test\nASGARD_PROPS_BEGIN\n",
            "[ro.product.manufacturer]: [samsung]\n[ro.product.model]: [SM-S921B]\n",
            "[ro.product.device]: [e1s]\n[ro.serialno]: [RRGYC063QZR]\n",
            "[ro.csc.sales_code]: [XID]\n[ril.product_code]: [SM-S921BZKCXID]\n",
            "[ro.build.version.oneui]: [90000]\n[ro.build.PDA]: [S921BXXUIEZJD]\n",
            "[ro.boot.warranty_bit]: [0]\n[ro.boot.vbmeta.device_state]: [locked]\n",
            "[ro.soc.manufacturer]: [Samsung]\n[ro.soc.model]: [s5e9945]\n",
            "ASGARD_BATTERY_BEGIN\n  USB powered: true\n  status: 5\n  level: 99\n",
            "  scale: 100\n  temperature: 359\n  battery FirstUseDate: [20251225]\n",
            "  mSavedBatteryAsoc: [96]\n  mSavedBatteryUsage: [62798]\n",
            "  mSavedBatteryMaxTemp: [554]\n",
            "[SS][BattInfo]QrData efsValue:GH43-05193A+DL1YA22AS+01294N\n",
            "mSavedBatteryBsoh: 92\nASGARD_BATTSTATS_BEGIN\n",
            "  Capacity: 3900, Rated: 3880, Typical: 4000\n",
        );
        let dev = parse_adb_telemetry_output("RRGYC063QZR", AdbTransport::Usb, raw)
            .expect("valid samsung telemetry");
        assert_eq!(dev.friendly_name, "Galaxy Test");
        assert_eq!(dev.color_code.as_deref(), Some("ZK"));
        assert_eq!(dev.one_ui_version.as_deref(), Some("9.0"));
        assert_eq!(dev.knox_warranty_bit.as_deref(), Some("0x0"));
        assert_eq!(dev.bootloader_locked, Some(true));
        assert_eq!(dev.soc_model.as_deref(), Some("Samsung s5e9945"));
        assert_eq!(dev.battery_health_percent, Some(92));
        assert_eq!(dev.battery_cycle_count, Some(627));
        assert_eq!(dev.battery_capacity_rated_mah, Some(3880));
        assert_eq!(dev.battery_capacity_typical_mah, Some(4000));
        assert_eq!(dev.battery_manufacture_date.as_deref(), Some("2025-10-22"));
        assert_eq!(dev.battery_first_use_date.as_deref(), Some("2025-12-25"));

        let other = "ASGARD_PROPS_BEGIN\n[ro.product.manufacturer]: [Google]\n\
                     [ro.product.model]: [Pixel 9]\n";
        assert!(parse_adb_telemetry_output("ABC", AdbTransport::Usb, other).is_none());
    }

    #[test]
    fn resolves_maintenance_mode_and_asoc_fallback() {
        let raw = "ASGARD_PROPS_BEGIN\n[ro.product.manufacturer]: [samsung]\n\
                   [ro.product.model]: [SM-S921B]\n\
                   [persist.sys.is_in_maintenance_mode]: [true]\n\
                   ASGARD_BATTERY_BEGIN\nmSavedBatteryAsoc: [96]\n";
        let dev = parse_adb_telemetry_output("RRGYC063QZR", AdbTransport::Usb, raw)
            .expect("parsed");
        assert!(dev.in_maintenance_mode);
        assert_eq!(dev.battery_health_percent, Some(96));
        assert_eq!(dev.connection_label(), "Maintenance mode");
    }
}
