//! Localized labels for domain enums and calendar tokens.
//!
//! Keeps `asgard-core` completely locale-agnostic while presenting localized UI copy.

use asgard_core::{
    AdbTransport, BatteryStatus, ConnectedSamsungDevice, DeviceConnectionMode, FirmwareUpdateType,
    FlashStage, GalaxyCategory, GalaxyTabSubCategory, JobStage,
};

use super::{Locale, t};
use crate::state::{AppPage, SettingsSubPage};

/// Returns the localized title shared by the navigation drawer and page header.
pub fn page_title(page: AppPage, locale: Locale) -> &'static str {
    match page {
        AppPage::Browse => t(locale, "nav.browse"),
        AppPage::PairDevice => t(locale, "nav.pair_device"),
        AppPage::Downloads => t(locale, "nav.downloads"),
        AppPage::Flash => t(locale, "nav.flash"),
        AppPage::Settings => t(locale, "nav.settings"),
    }
}

/// Returns the localized header title for a Settings sub-page.
pub fn settings_subpage_title(sub: SettingsSubPage, locale: Locale) -> &'static str {
    match sub {
        SettingsSubPage::Root => page_title(AppPage::Settings, locale),
        SettingsSubPage::Advanced => t(locale, "nav.settings_advanced"),
        SettingsSubPage::About => "",
        SettingsSubPage::OpenSourceLicenses => t(locale, "nav.settings_licenses"),
    }
}

/// Returns the display title for a top-level Galaxy catalog category.
pub fn category_title(category: GalaxyCategory, locale: Locale) -> &'static str {
    match category {
        GalaxyCategory::A => t(locale, "category.a"),
        GalaxyCategory::M => t(locale, "category.m"),
        GalaxyCategory::S => t(locale, "category.s"),
        GalaxyCategory::Z => t(locale, "category.z"),
        GalaxyCategory::Tab => t(locale, "category.tab"),
        GalaxyCategory::Other => t(locale, "category.other"),
    }
}

/// Returns the display title for a Galaxy Tab sub-category.
pub fn tab_subcategory_title(sub: GalaxyTabSubCategory, locale: Locale) -> &'static str {
    match sub {
        GalaxyTabSubCategory::TabS => t(locale, "category.tab_s"),
        GalaxyTabSubCategory::TabA => t(locale, "category.tab_a"),
        GalaxyTabSubCategory::TabM => t(locale, "category.tab_m"),
        GalaxyTabSubCategory::OtherTab => t(locale, "category.tab_other"),
    }
}

/// Returns the localized label for a firmware update classification.
pub fn update_type_label(kind: FirmwareUpdateType, locale: Locale) -> String {
    match kind {
        FirmwareUpdateType::Feature => t(locale, "update_type.feature").to_owned(),
        FirmwareUpdateType::Security => t(locale, "update_type.security").to_owned(),
        FirmwareUpdateType::Other(ch) => ch.to_string(),
    }
}

/// Returns the localized label for an Android battery charging status.
pub fn battery_status_label(status: BatteryStatus, locale: Locale) -> &'static str {
    match status {
        BatteryStatus::Charging => t(locale, "battery.status.charging"),
        BatteryStatus::Discharging => t(locale, "battery.status.discharging"),
        BatteryStatus::NotCharging => t(locale, "battery.status.not_charging"),
        BatteryStatus::Full => t(locale, "battery.status.full"),
        BatteryStatus::Unknown => t(locale, "common.unknown"),
    }
}

/// Returns the localized connection status label for a connected device.
pub fn connected_device_mode_label(dev: &ConnectedSamsungDevice, locale: Locale) -> &'static str {
    match dev.connection_mode {
        DeviceConnectionMode::DownloadMode => t(locale, "conn.download_mode"),
        DeviceConnectionMode::AdbReady if dev.in_maintenance_mode => {
            t(locale, "conn.maintenance_mode")
        }
        DeviceConnectionMode::AdbReady => match dev.transport {
            AdbTransport::Wifi => t(locale, "conn.wifi"),
            AdbTransport::Usb => t(locale, "conn.adb_ready"),
        },
        DeviceConnectionMode::AdbUnauthorized => match dev.transport {
            AdbTransport::Wifi => t(locale, "conn.wifi"),
            AdbTransport::Usb => t(locale, "conn.charging_only"),
        },
        DeviceConnectionMode::UsbStandard => t(locale, "conn.charging_only"),
    }
}

/// Returns the localized label for a firmware flashing stage.
pub fn flash_stage_label(stage: FlashStage, locale: Locale) -> &'static str {
    match stage {
        FlashStage::Idle => t(locale, "stage.flash.idle"),
        FlashStage::VerifyingMd5 => t(locale, "stage.flash.verifying_md5"),
        FlashStage::Preparing => t(locale, "stage.flash.preparing"),
        FlashStage::Connecting => t(locale, "stage.flash.connecting"),
        FlashStage::Handshake => t(locale, "stage.flash.handshake"),
        FlashStage::Flashing => t(locale, "stage.flash.flashing"),
        FlashStage::Rebooting => t(locale, "stage.flash.rebooting"),
        FlashStage::Completed => t(locale, "stage.flash.completed"),
        FlashStage::Failed => t(locale, "stage.flash.failed"),
    }
}

/// Returns the localized label for a download pipeline stage.
pub fn job_stage_label(stage: JobStage, locale: Locale) -> &'static str {
    match stage {
        JobStage::Preparing => t(locale, "stage.job.preparing"),
        JobStage::Downloading => t(locale, "stage.job.downloading"),
        JobStage::Verifying => t(locale, "stage.job.verifying"),
        JobStage::Decrypting => t(locale, "stage.job.decrypting"),
        JobStage::Extracting => t(locale, "stage.job.extracting"),
        JobStage::Completed => t(locale, "stage.job.completed"),
    }
}

/// Translates known HTTP worker status tokens emitted by the download engine.
pub fn worker_status_label(raw: &str, locale: Locale) -> &str {
    match raw {
        "Complete" => t(locale, "worker.complete"),
        "Receiving data..." => t(locale, "worker.receiving"),
        "Disconnected" => t(locale, "worker.disconnected"),
        "Waiting..." => t(locale, "worker.waiting"),
        other => other,
    }
}

/// Translates known storage provisioning test codes (`PASS` / `FAIL`).
pub fn storage_provisioning_label(raw: &str, locale: Locale) -> String {
    let trimmed = raw.trim();
    if trimmed.eq_ignore_ascii_case("PASS") {
        t(locale, "storage.pass").to_owned()
    } else if trimmed.eq_ignore_ascii_case("FAIL") {
        t(locale, "storage.fail").to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// Returns the localized short weekday name (`0` = Sunday .. `6` = Saturday).
pub fn weekday_short(weekday_idx: usize, locale: Locale) -> &'static str {
    let key = match weekday_idx % 7 {
        0 => "time.weekday.0",
        1 => "time.weekday.1",
        2 => "time.weekday.2",
        3 => "time.weekday.3",
        4 => "time.weekday.4",
        5 => "time.weekday.5",
        _ => "time.weekday.6",
    };
    t(locale, key)
}

/// Returns the localized short month name (`1` = January .. `12` = December).
pub fn month_short(month: u8, locale: Locale) -> &'static str {
    let key = match month {
        1 => "time.month.1",
        2 => "time.month.2",
        3 => "time.month.3",
        4 => "time.month.4",
        5 => "time.month.5",
        6 => "time.month.6",
        7 => "time.month.7",
        8 => "time.month.8",
        9 => "time.month.9",
        10 => "time.month.10",
        11 => "time.month.11",
        _ => "time.month.12",
    };
    t(locale, key)
}
