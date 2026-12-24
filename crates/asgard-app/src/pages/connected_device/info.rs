//! Connected device telemetry cards, Download Mode info, and What's New dialog.

use std::sync::Arc;

use asgard_core::{BatteryStatus, ConnectedSamsungDevice, DecodedBuildCode, FirmwareUpdateType};
use egui::{FontFamily, FontId, Frame, Margin, RichText, TextWrapMode, Ui};
use egui_twoui::prelude::*;
use egui_twoui::tokens::dimens;

use crate::format::extract_android_number;
use crate::shell::AsgardApp;
use crate::state::DeviceUpdateState;
use crate::tasks::{DeviceUpdateRequest, spawn_check_device_update};

fn normalize_ui_version(raw: &str) -> &str {
    let trimmed = raw.trim();
    trimmed
        .strip_prefix("One UI ")
        .or_else(|| trimmed.strip_prefix("one ui "))
        .unwrap_or(trimmed)
}

fn format_storage_vendor(raw: &str) -> String {
    let trimmed = raw.trim();
    match trimmed.to_ascii_uppercase().as_str() {
        "SAMSUNG" => "Samsung".to_owned(),
        "MICRON" => "Micron".to_owned(),
        "SKHYNIX" | "SK HYNIX" | "HYNIX" => "SK Hynix".to_owned(),
        "KIOXIA" => "Kioxia".to_owned(),
        "TOSHIBA" => "Toshiba".to_owned(),
        "WDC" | "SANDISK" => "Western Digital".to_owned(),
        _ if trimmed.chars().all(|c| !c.is_ascii_lowercase()) && trimmed.len() > 1 => {
            let mut chars = trimmed.chars();
            match chars.next() {
                Some(first) => format!(
                    "{}{}",
                    first.to_ascii_uppercase(),
                    chars.as_str().to_ascii_lowercase()
                ),
                None => String::new(),
            }
        }
        _ => trimmed.to_owned(),
    }
}

fn format_storage_provisioning(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.eq_ignore_ascii_case("PASS") {
        "Passed".to_owned()
    } else if trimmed.eq_ignore_ascii_case("FAIL") {
        "Failed".to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn truncate_dialog_notes(notes: &str, max_chars: usize) -> String {
    if notes.chars().count() <= max_chars {
        return notes.to_owned();
    }
    let truncated: String = notes.chars().take(max_chars).collect();
    format!("{truncated}...")
}

fn add_optional_row(ui: &mut Ui, has_rows: &mut bool, label: &str, value: Option<&str>) {
    if let Some(val) = value {
        ui.add(CardItem::new(label).summary(val).top_divider(*has_rows));
        *has_rows = true;
    }
}

impl AsgardApp {
    pub(super) fn render_connected_info_pane(
        &mut self,
        ui: &mut Ui,
        dev: &ConnectedSamsungDevice,
        decoded: Option<&DecodedBuildCode>,
        update_state: &DeviceUpdateState,
    ) {
        SectionHeader::new("Device information")
            .top_space(0.0)
            .show(ui);
        CardSection::new()
            .inner_margin(Margin::symmetric(0, 6))
            .show(ui, |ui| {
                ui.add(CardItem::new("Device name").summary(dev.display_title()));
                ui.add(
                    CardItem::new("Connection")
                        .summary(dev.connection_label())
                        .top_divider(true),
                );
            });

        if dev.is_download_mode() {
            self.render_download_mode_info(ui, dev, decoded);
            return;
        }

        if self.render_software_section(ui, dev, decoded, update_state) {
            self.connected.whats_new_dialog_open = true;
            if update_state.history.is_none() && !update_state.loading {
                spawn_check_device_update(
                    &self.rt,
                    Arc::clone(&self.shared),
                    ui.ctx().clone(),
                    DeviceUpdateRequest {
                        device_id: dev.device_id.clone(),
                        model: dev.model.clone(),
                        region: self.effective_device_csc(dev),
                        installed_build: dev.firmware_build.clone(),
                        lang: self.config.changelog_lang(),
                        mark_checked: false,
                    },
                );
            }
        }
        render_battery_section(ui, dev);
        render_hardware_security_section(ui, dev);
    }

    fn render_software_section(
        &self,
        ui: &mut Ui,
        dev: &ConnectedSamsungDevice,
        decoded: Option<&DecodedBuildCode>,
        update_state: &DeviceUpdateState,
    ) -> bool {
        let matched = dev.firmware_build.as_deref().and_then(|fw| {
            update_state
                .history
                .as_ref()
                .and_then(|h| h.items.iter().find(|i| i.build.eq_ignore_ascii_case(fw)))
        });
        let ui_ver = dev
            .one_ui_version
            .as_deref()
            .or_else(|| matched.and_then(|i| i.one_ui_version.as_deref()))
            .map(normalize_ui_version);
        let android_ver = dev.android_version.clone().or_else(|| {
            matched
                .and_then(|i| i.android_version.as_deref())
                .and_then(extract_android_number)
                .map(str::to_owned)
        });
        let build = dev
            .firmware_build
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let csc = dev.csc.as_deref().map(|code| {
            self.csc_db
                .find_exact(code)
                .map(|i| i.region_label())
                .unwrap_or_else(|| code.to_owned())
        });
        let binary = decoded.map(|d| d.bootloader_level.to_string());
        let revision = decoded.and_then(|d| d.revision.map(|r| r.to_string()));
        let update_type = decoded.map(|d| match d.update_type {
            FirmwareUpdateType::Feature => "Feature".to_owned(),
            FirmwareUpdateType::Security => "Security".to_owned(),
            FirmwareUpdateType::Other(ch) => ch.to_string(),
        });
        let release_date = matched
            .and_then(|i| i.date.clone())
            .or_else(|| decoded.and_then(DecodedBuildCode::month_year_label));

        let mut open_whats_new = false;
        SectionHeader::new("Software information").show(ui);
        CardSection::new()
            .inner_margin(Margin::symmetric(0, 6))
            .show(ui, |ui| {
                let mut has = false;
                add_optional_row(ui, &mut has, "One UI version", ui_ver);
                add_optional_row(ui, &mut has, "Android version", android_ver.as_deref());
                add_optional_row(
                    ui,
                    &mut has,
                    "Security patch",
                    dev.security_patch.as_deref(),
                );
                add_optional_row(ui, &mut has, "Build", build);
                if ui
                    .add(CardItem::new("What's new").chevron().top_divider(has))
                    .clicked()
                {
                    open_whats_new = true;
                }
                let mut tail = true;
                add_optional_row(ui, &mut tail, "CSC", csc.as_deref());
                add_optional_row(ui, &mut tail, "Binary", binary.as_deref());
                add_optional_row(ui, &mut tail, "Revision", revision.as_deref());
                add_optional_row(ui, &mut tail, "Service provider", dev.csc_build.as_deref());
                add_optional_row(ui, &mut tail, "Baseband", dev.cp_build.as_deref());
                add_optional_row(ui, &mut tail, "Update type", update_type.as_deref());
                add_optional_row(ui, &mut tail, "Release date", release_date.as_deref());
            });
        open_whats_new
    }

    fn render_download_mode_info(
        &self,
        ui: &mut Ui,
        dev: &ConnectedSamsungDevice,
        decoded: Option<&DecodedBuildCode>,
    ) {
        let csc = dev.csc.as_deref().map(|code| {
            self.csc_db
                .find_exact(code)
                .map(|i| i.region_label())
                .unwrap_or_else(|| code.to_owned())
        });
        let binary = decoded.map(|d| d.bootloader_level.to_string());
        if !dev.model.is_empty()
            || csc.is_some()
            || dev.bootloader_build.is_some()
            || binary.is_some()
        {
            SectionHeader::new("Software information").show(ui);
            CardSection::new()
                .inner_margin(Margin::symmetric(0, 6))
                .show(ui, |ui| {
                    let mut has = false;
                    let mdl = (!dev.model.is_empty()).then_some(dev.model.as_str());
                    add_optional_row(ui, &mut has, "Model", mdl);
                    add_optional_row(ui, &mut has, "CSC", csc.as_deref());
                    add_optional_row(ui, &mut has, "Bootloader", dev.bootloader_build.as_deref());
                    add_optional_row(ui, &mut has, "Binary", binary.as_deref());
                });
        }
        if dev.storage_capacity_gb.is_some()
            || dev.storage_vendor.is_some()
            || dev.storage_provisioning.is_some()
            || dev.battery_temp_tenths_c.is_some()
        {
            SectionHeader::new("Hardware information").show(ui);
            CardSection::new()
                .inner_margin(Margin::symmetric(0, 6))
                .show(ui, |ui| {
                    let mut has = false;
                    let storage = dev.storage_capacity_gb.map(|gb| format!("{gb} GB"));
                    let vendor = dev.storage_vendor.as_deref().map(format_storage_vendor);
                    let prov = dev
                        .storage_provisioning
                        .as_deref()
                        .map(format_storage_provisioning);
                    let temp = dev.battery_temp_tenths_c.map(|t| format!("{} °C", t / 10));
                    add_optional_row(ui, &mut has, "Storage", storage.as_deref());
                    add_optional_row(ui, &mut has, "Storage vendor", vendor.as_deref());
                    add_optional_row(ui, &mut has, "Storage check", prov.as_deref());
                    add_optional_row(ui, &mut has, "Temperature", temp.as_deref());
                });
        }
    }

    /// Renders the What's New changelog modal for the active connected device build.
    pub fn render_whats_new_dialog(
        &mut self,
        ctx: &egui::Context,
        dev: Option<&ConnectedSamsungDevice>,
    ) {
        if !self.connected.whats_new_dialog_open {
            return;
        }
        let Some(dev) = dev else {
            self.connected.whats_new_dialog_open = false;
            return;
        };
        let update_state = self
            .shared
            .lock()
            .ok()
            .and_then(|g| g.device_updates.get(&dev.device_id).cloned())
            .unwrap_or_default();
        if update_state.loading {
            ctx.request_repaint();
        }
        let matched_cl = dev.firmware_build.as_deref().and_then(|fw| {
            update_state.history.as_ref().and_then(|h| {
                h.changelogs
                    .iter()
                    .find(|cl| cl.firmware.eq_ignore_ascii_case(fw))
                    .or_else(|| {
                        h.items
                            .iter()
                            .find(|i| i.build.eq_ignore_ascii_case(fw))
                            .and_then(|i| i.changelog.as_ref())
                    })
            })
        });
        let label = dev.firmware_build.as_deref().unwrap_or("This build");
        let body = if update_state.loading {
            "Loading changelog...".to_owned()
        } else if let Some(ref err) = update_state.error {
            format!("Unable to load changelog.\n\n{err}")
        } else if let Some(notes) = matched_cl
            .and_then(|cl| cl.notes.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            format!("{label}\n\n{}", truncate_dialog_notes(notes, 1100))
        } else {
            format!("No changelog notes published for {label}.")
        };

        let _ = TwoUiSuggestiveDialog::new("asgard_whats_new_dialog", "What's new", &body)
            .icon(TwoUiIcon::NewsOutline)
            .width(420.0)
            .action(DialogAction::primary("OK"))
            .show(ctx, &mut self.connected.whats_new_dialog_open);
    }
}

fn render_battery_section(ui: &mut Ui, dev: &ConnectedSamsungDevice) {
    let has_battery = dev.battery_percent.is_some()
        || dev.battery_capacity_typical_mah.is_some()
        || dev.battery_health_percent.is_some()
        || dev.battery_cycle_count.is_some()
        || dev.battery_manufacture_date.is_some()
        || dev.battery_first_use_date.is_some()
        || dev.battery_temp_tenths_c.is_some()
        || dev.battery_peak_temp_tenths_c.is_some()
        || dev.battery_current_ma.is_some();
    if !has_battery {
        return;
    }

    let p = &theme_from_ui(ui).palette;
    SectionHeader::new("Battery information").show(ui);
    CardSection::new()
        .inner_margin(Margin::symmetric(0, 6))
        .show(ui, |ui| {
            let mut has = false;
            if let Some(pct) = dev.battery_percent {
                let status_val = match dev.battery_status {
                    BatteryStatus::Unknown => format!("{pct}%"),
                    other => format!("{} • {pct}%", other.label()),
                };
                Frame::NONE
                    .inner_margin(Margin::symmetric(20, 12))
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 6.0;
                        ui.label(
                            RichText::new("Battery status")
                                .font(FontId::new(
                                    dimens::TEXT_LIST_PRIMARY,
                                    FontFamily::Proportional,
                                ))
                                .color(p.text_primary),
                        );
                        ui.label(
                            RichText::new(status_val)
                                .font(FontId::new(
                                    dimens::TEXT_LIST_SECONDARY,
                                    FontFamily::Proportional,
                                ))
                                .color(p.text_muted),
                        );
                        ui.add_space(2.0);
                        let frac = (f32::from(pct.min(100)) / 100.0).clamp(0.0, 1.0);
                        ui.add(
                            TwoUiProgressBar::determinate(frac)
                                .height(8.0)
                                .gradient(dev.should_animate_battery_gradient()),
                        );
                    });
                has = true;
            }
            let cap = dev.battery_capacity_typical_mah.map(|m| format!("{m} mAh"));
            let health = dev
                .battery_health_percent
                .map_or_else(|| "Not available".to_owned(), |h| format!("{h}%"));
            let cycles = dev.battery_cycle_count.map(|c| c.to_string());
            let temp = dev
                .battery_temp_tenths_c
                .map(|t| format!("{:.1} °C", f64::from(t) / 10.0));
            let peak = dev
                .battery_peak_temp_tenths_c
                .map(|t| format!("{:.1} °C", f64::from(t) / 10.0));
            let cur = dev.battery_current_ma.map(|ma| {
                if ma > 0 {
                    format!("+{ma} mA")
                } else {
                    format!("{ma} mA")
                }
            });
            add_optional_row(ui, &mut has, "Battery capacity (typical)", cap.as_deref());
            add_optional_row(ui, &mut has, "Battery health", Some(&health));
            add_optional_row(ui, &mut has, "Battery cycle count", cycles.as_deref());
            add_optional_row(
                ui,
                &mut has,
                "Manufacture date",
                dev.battery_manufacture_date.as_deref(),
            );
            add_optional_row(
                ui,
                &mut has,
                "First use date",
                dev.battery_first_use_date.as_deref(),
            );
            add_optional_row(ui, &mut has, "Temperature", temp.as_deref());
            add_optional_row(ui, &mut has, "Peak temperature", peak.as_deref());
            add_optional_row(ui, &mut has, "Current", cur.as_deref());
        });

    let rated_clause = dev
        .battery_capacity_rated_mah
        .map(|r| format!(" The rated capacity is {r} mAh."))
        .unwrap_or_default();
    let disclaimer = format!(
        "The typical capacity has been tested under third-party laboratory conditions. \
         The typical capacity is the estimated average capacity considering the deviation \
         in battery capacity among the battery samples tested under the IEC 61960 \
         standard.{rated_clause} Actual battery life may vary depending on network \
         environment, usage pattern, and other factors."
    );
    Frame::NONE
        .inner_margin(Margin::symmetric(20, 8))
        .show(ui, |ui| {
            ui.add(
                egui::Label::new(
                    RichText::new(disclaimer)
                        .font(font_id(ui, 12.0, TwoUiFontWeight::Regular))
                        .color(p.text_muted),
                )
                .wrap_mode(TextWrapMode::Wrap),
            );
        });
}

fn render_hardware_security_section(ui: &mut Ui, dev: &ConnectedSamsungDevice) {
    if dev.knox_warranty_bit.is_none() && dev.bootloader_locked.is_none() {
        return;
    }
    SectionHeader::new("Hardware & security").show(ui);
    CardSection::new()
        .inner_margin(Margin::symmetric(0, 6))
        .show(ui, |ui| {
            let mut has = false;
            let knox = dev.knox_warranty_bit.as_deref().map(|bit| {
                if bit == "0x0" || bit == "0" {
                    "Official"
                } else {
                    "Tripped"
                }
            });
            let bl = dev
                .bootloader_locked
                .map(|locked| if locked { "Locked" } else { "Unlocked" });
            add_optional_row(ui, &mut has, "Knox", knox);
            add_optional_row(ui, &mut has, "Bootloader", bl);
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_storage_and_truncates_notes() {
        assert_eq!(format_storage_vendor("SKHYNIX"), "SK Hynix");
        assert_eq!(format_storage_vendor("SAMSUNG"), "Samsung");
        assert_eq!(format_storage_provisioning("PASS"), "Passed");
        assert_eq!(format_storage_provisioning("fail"), "Failed");
        assert_eq!(truncate_dialog_notes("abcdef", 4), "abcd...");
        assert_eq!(truncate_dialog_notes("abc", 4), "abc");
        assert_eq!(normalize_ui_version("One UI 7.0"), "7.0");
    }
}
