//! Shared device types and pure identity/parsing helpers.
//!
//! Placing these types in Layer 1 prevents dependency cycles between the ADB,
//! Windows WPD, and Download Mode flashing modules.

use serde::{Deserialize, Serialize};

/// Transport medium used by an attached device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AdbTransport {
    #[default]
    Usb,
    Wifi,
}

impl AdbTransport {
    pub fn label(self) -> &'static str {
        match self {
            Self::Usb => "USB",
            Self::Wifi => "Wi-Fi",
        }
    }
}

/// Detection and debugging readiness state for a connected device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DeviceConnectionMode {
    #[default]
    AdbReady,
    AdbUnauthorized,
    UsbStandard,
    DownloadMode,
}

/// Battery charging state code reported by Android battery diagnostics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum BatteryStatus {
    #[default]
    Unknown,
    Charging,
    Discharging,
    NotCharging,
    Full,
}

impl BatteryStatus {
    pub fn from_code(code: u8) -> Self {
        match code {
            2 => Self::Charging,
            3 => Self::Discharging,
            4 => Self::NotCharging,
            5 => Self::Full,
            _ => Self::Unknown,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Charging => "Charging",
            Self::Discharging => "Discharging",
            Self::NotCharging => "Not charging",
            Self::Full => "Full",
            Self::Unknown => "Unknown",
        }
    }
}

/// Parsed entry from the ADB `host:devices-l` response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdbDeviceListEntry {
    pub serial: String,
    pub state: String,
    pub model_hint: Option<String>,
}

/// Discovered wireless ADB mDNS service from `host:mdns:services`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdbMdnsService {
    pub instance: String,
    pub service_type: String,
    pub address: String,
}

/// Hardware snapshot probed from a device in Download Mode.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DownloadModeSnapshot {
    pub model: Option<String>,
    pub sales_code: Option<String>,
    pub bootloader_version: Option<String>,
    pub serial_number: Option<String>,
    pub storage_capacity_gb: Option<u32>,
    pub storage_vendor: Option<String>,
    pub provisioning_status: Option<String>,
    pub temperature: Option<i32>,
    pub binary_version: Option<u8>,
}

/// Connected Samsung device surfaced across ADB, Windows WPD, and Download Mode.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectedSamsungDevice {
    pub device_id: String,
    pub connection_mode: DeviceConnectionMode,
    pub transport: AdbTransport,
    pub friendly_name: String,
    pub manufacturer: String,
    pub model: String,
    pub codename: Option<String>,
    pub product_code: Option<String>,
    pub color_code: Option<String>,
    pub serial: Option<String>,
    pub usb_serial: Option<String>,
    pub csc: Option<String>,
    pub country_code: Option<String>,
    pub country_iso: Option<String>,
    pub multi_csc: Option<String>,
    pub one_ui_version: Option<String>,
    pub android_version: Option<String>,
    pub sdk_version: Option<String>,
    pub security_patch: Option<String>,
    pub firmware_build: Option<String>,
    pub csc_build: Option<String>,
    pub cp_build: Option<String>,
    pub bootloader_build: Option<String>,
    pub build_display_id: Option<String>,
    pub changelist: Option<String>,
    pub knox_warranty_bit: Option<String>,
    pub bootloader_locked: Option<bool>,
    pub soc_model: Option<String>,
    pub battery_percent: Option<u8>,
    pub battery_status: BatteryStatus,
    pub battery_powered: bool,
    pub battery_temp_tenths_c: Option<i32>,
    pub battery_voltage_mv: Option<u32>,
    pub battery_health_percent: Option<u8>,
    pub battery_capacity_typical_mah: Option<u32>,
    pub battery_cycle_count: Option<u32>,
    pub battery_manufacture_date: Option<String>,
    pub battery_first_use_date: Option<String>,
    pub battery_current_ma: Option<i32>,
    pub in_maintenance_mode: bool,
    pub battery_peak_temp_tenths_c: Option<i32>,
    pub battery_capacity_rated_mah: Option<u32>,
    pub storage_capacity_gb: Option<u32>,
    pub storage_vendor: Option<String>,
    pub storage_provisioning: Option<String>,
}

fn non_empty_trimmed(raw: Option<&str>) -> Option<&str> {
    raw.map(str::trim).filter(|s| !s.is_empty())
}

fn non_empty_upper(raw: Option<&str>) -> Option<String> {
    non_empty_trimmed(raw).map(str::to_ascii_uppercase)
}

impl ConnectedSamsungDevice {
    pub fn is_adb_ready(&self) -> bool {
        self.connection_mode == DeviceConnectionMode::AdbReady
    }

    pub fn is_download_mode(&self) -> bool {
        self.connection_mode == DeviceConnectionMode::DownloadMode
    }

    pub fn can_open_device_page(&self) -> bool {
        matches!(
            self.connection_mode,
            DeviceConnectionMode::AdbReady | DeviceConnectionMode::DownloadMode
        )
    }

    pub fn connection_label(&self) -> &'static str {
        match self.connection_mode {
            DeviceConnectionMode::DownloadMode => "Download mode",
            DeviceConnectionMode::AdbReady if self.in_maintenance_mode => "Maintenance mode",
            DeviceConnectionMode::AdbReady => match self.transport {
                AdbTransport::Wifi => "Wi-Fi",
                AdbTransport::Usb => "ADB",
            },
            DeviceConnectionMode::AdbUnauthorized => match self.transport {
                AdbTransport::Wifi => "Wi-Fi",
                AdbTransport::Usb => "Charging only",
            },
            DeviceConnectionMode::UsbStandard => "Charging only",
        }
    }

    /// Constructs a device record from a Download Mode probe snapshot.
    pub fn from_download_mode_snapshot(snap: &DownloadModeSnapshot) -> Self {
        let model =
            non_empty_upper(snap.model.as_deref()).unwrap_or_else(|| "Samsung Device".to_owned());
        let serial = non_empty_upper(snap.serial_number.as_deref());
        let bootloader_build = non_empty_upper(snap.bootloader_version.as_deref());
        let device_id = format!("dlmode:{}", serial.as_deref().unwrap_or(&model));

        Self {
            device_id,
            connection_mode: DeviceConnectionMode::DownloadMode,
            transport: AdbTransport::Usb,
            friendly_name: model.clone(),
            manufacturer: "samsung".to_owned(),
            model,
            serial: serial.clone(),
            usb_serial: serial,
            csc: non_empty_upper(snap.sales_code.as_deref()),
            firmware_build: bootloader_build.clone(),
            bootloader_build,
            battery_temp_tenths_c: snap.temperature.map(|t| t * 10),
            storage_capacity_gb: snap.storage_capacity_gb,
            storage_vendor: non_empty_trimmed(snap.storage_vendor.as_deref())
                .map(ToOwned::to_owned),
            storage_provisioning: non_empty_trimmed(snap.provisioning_status.as_deref())
                .map(ToOwned::to_owned),
            ..Self::default()
        }
    }

    pub fn display_title(&self) -> &str {
        if self.friendly_name.trim().is_empty() {
            &self.model
        } else {
            &self.friendly_name
        }
    }

    /// Formats a 4-part `AP/CSC/CP/BL` firmware string when component parts exist.
    pub fn full_firmware_string(&self) -> Option<String> {
        let ap = non_empty_trimmed(self.firmware_build.as_deref())?;
        if ap.contains('/') {
            return Some(ap.to_owned());
        }
        if let Some(csc_b) = non_empty_trimmed(self.csc_build.as_deref()) {
            let cp_b = non_empty_trimmed(self.cp_build.as_deref()).unwrap_or(ap);
            let bl_b = non_empty_trimmed(self.bootloader_build.as_deref()).unwrap_or(ap);
            return Some(format!("{ap}/{csc_b}/{cp_b}/{bl_b}"));
        }
        Some(ap.to_owned())
    }

    /// Returns `true` while charging below 100% so progress bars can animate active charge.
    pub fn should_animate_battery_gradient(&self) -> bool {
        let Some(pct) = self.battery_percent else {
            return false;
        };
        if pct >= 100 {
            return false;
        }
        match self.battery_status {
            BatteryStatus::Charging => true,
            BatteryStatus::Discharging | BatteryStatus::NotCharging => false,
            BatteryStatus::Full => self.battery_powered,
            BatteryStatus::Unknown => self.battery_powered || self.transport == AdbTransport::Usb,
        }
    }

    pub fn effective_serial(&self) -> Option<&str> {
        self.serial
            .as_deref()
            .or(self.usb_serial.as_deref())
            .or(
                (self.transport == AdbTransport::Usb && !self.is_download_mode())
                    .then_some(self.device_id.as_str()),
            )
            .map(str::trim)
            .filter(|s| !s.is_empty())
    }

    /// Canonical key matching the same physical device across WPD, USB ADB, and Wi-Fi ADB.
    pub fn stable_identity_key(&self) -> String {
        self.effective_serial()
            .map(str::to_ascii_uppercase)
            .or_else(|| extract_serial_from_mdns_instance(&self.device_id))
            .unwrap_or_else(|| self.device_id.trim().to_ascii_uppercase())
    }
}

/// Identifies Samsung mobile devices from manufacturer, brand, or model prefix.
pub fn is_samsung_device(manufacturer: &str, model: &str, brand: &str) -> bool {
    let mfg = manufacturer.trim().to_ascii_lowercase();
    let brd = brand.trim().to_ascii_lowercase();
    let mdl = model.trim().to_ascii_uppercase();
    mfg.contains("samsung")
        || brd.contains("samsung")
        || ["SM-", "GT-", "SCH-", "SGH-", "SPH-", "SC-"]
            .iter()
            .any(|prefix| mdl.starts_with(prefix))
}

/// Classifies an ADB target serial as `Wifi` (`host:port` or mDNS `._tcp`) or `Usb`.
pub fn infer_transport_from_serial(serial: &str) -> AdbTransport {
    if serial.contains(':') || serial.contains("._tcp") {
        AdbTransport::Wifi
    } else {
        AdbTransport::Usb
    }
}

/// Extracts the hardware serial segment from `adb-<SERIAL>-<suffix>._adb-tls-*._tcp`.
pub fn extract_serial_from_mdns_instance(serial_or_instance: &str) -> Option<String> {
    let trimmed = serial_or_instance.trim();
    let rest = trimmed
        .get(..4)
        .filter(|prefix| prefix.eq_ignore_ascii_case("adb-"))
        .map(|_| &trimmed[4..])?;
    let head = rest.split('.').next().unwrap_or(rest);
    let mid = head.split('-').next()?.trim();
    (!mid.is_empty()).then(|| mid.to_ascii_uppercase())
}

/// Extracts the 2-letter factory color code from a product code SKU.
///
/// Example: model `SM-S921B` and product code `SM-S921BZKCXID` yields `Some("ZK")`.
pub fn extract_color_code_from_product_code(model: &str, product_code: &str) -> Option<String> {
    let sku = product_code.trim().to_ascii_uppercase();
    let sku_norm = sku
        .strip_prefix("SM5")
        .map(|rest| format!("SM-{rest}"))
        .unwrap_or(sku);
    let clean_model = model
        .trim()
        .split('/')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_uppercase();

    if clean_model.len() < 7 || sku_norm.len() < clean_model.len() + 3 {
        return None;
    }

    let rem = if let Some(rest) = sku_norm.strip_prefix(&clean_model) {
        rest
    } else if clean_model.len() > 8 && clean_model.ends_with('1') {
        sku_norm.strip_prefix(&clean_model[..8])?
    } else {
        return None;
    };

    if rem.len() < 4 {
        return None;
    }
    let code = &rem[..2];
    code.bytes()
        .all(|b| b.is_ascii_uppercase())
        .then(|| code.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_status_maps_known_codes() {
        assert_eq!(BatteryStatus::from_code(2), BatteryStatus::Charging);
        assert_eq!(BatteryStatus::from_code(3), BatteryStatus::Discharging);
        assert_eq!(BatteryStatus::from_code(4), BatteryStatus::NotCharging);
        assert_eq!(BatteryStatus::from_code(5), BatteryStatus::Full);
        assert_eq!(BatteryStatus::from_code(99), BatteryStatus::Unknown);
    }

    #[test]
    fn transport_and_mdns_helpers_parse_serials() {
        assert_eq!(infer_transport_from_serial("R5CW100ABC"), AdbTransport::Usb);
        assert_eq!(
            infer_transport_from_serial("192.168.1.10:5555"),
            AdbTransport::Wifi
        );
        assert_eq!(
            extract_serial_from_mdns_instance("adb-r5cw100abc-xyz123._adb-tls-connect._tcp"),
            Some("R5CW100ABC".to_owned())
        );
        assert_eq!(extract_serial_from_mdns_instance("R5CW100ABC"), None);
    }

    #[test]
    fn extracts_color_code_from_sku() {
        assert_eq!(
            extract_color_code_from_product_code("SM-S921B", "SM-S921BZKCXID"),
            Some("ZK".to_owned())
        );
        assert_eq!(
            extract_color_code_from_product_code("SM-S921B", "SM5S921BLBEXID"),
            Some("LB".to_owned())
        );
        assert_eq!(
            extract_color_code_from_product_code("SM-S921B", "INVALID"),
            None
        );
    }

    #[test]
    fn builds_download_mode_device_and_formats_firmware() {
        let snap = DownloadModeSnapshot {
            model: Some("sm-s928b".to_owned()),
            sales_code: Some("xid".to_owned()),
            bootloader_version: Some("s928bxxu1axb5".to_owned()),
            serial_number: Some("r5cw999".to_owned()),
            temperature: Some(31),
            ..DownloadModeSnapshot::default()
        };
        let mut dev = ConnectedSamsungDevice::from_download_mode_snapshot(&snap);
        assert!(dev.is_download_mode());
        assert!(dev.can_open_device_page());
        assert_eq!(dev.connection_label(), "Download mode");
        assert_eq!(dev.battery_temp_tenths_c, Some(310));
        assert_eq!(dev.stable_identity_key(), "R5CW999");
        assert_eq!(dev.full_firmware_string().as_deref(), Some("S928BXXU1AXB5"));

        dev.csc_build = Some("S928BOJM1AXB5".to_owned());
        assert_eq!(
            dev.full_firmware_string().as_deref(),
            Some("S928BXXU1AXB5/S928BOJM1AXB5/S928BXXU1AXB5/S928BXXU1AXB5")
        );
    }

    #[test]
    fn battery_animation_stops_when_full_or_discharging() {
        let mut dev = ConnectedSamsungDevice {
            battery_percent: Some(72),
            battery_status: BatteryStatus::Charging,
            ..ConnectedSamsungDevice::default()
        };
        assert!(dev.should_animate_battery_gradient());
        dev.battery_percent = Some(100);
        assert!(!dev.should_animate_battery_gradient());
        dev.battery_percent = Some(50);
        dev.battery_status = BatteryStatus::Discharging;
        assert!(!dev.should_animate_battery_gradient());
    }
}
