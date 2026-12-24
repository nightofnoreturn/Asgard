//! Connected device telemetry cards, Download Mode info, and What's New dialog.

use std::sync::Arc;

use asgard_core::{BatteryStatus, ConnectedSamsungDevice, DecodedBuildCode};
use egui::{FontFamily, FontId, Frame, Margin, RichText, TextWrapMode, Ui};
use egui_twoui::prelude::*;
use egui_twoui::tokens::dimens;

use crate::format::extract_android_number;
use crate::i18n::{
    Locale, battery_status_label, connected_device_mode_label, storage_provisioning_label, t, tf,
    update_type_label,
};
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

fn format_storage_provisioning(raw: &str, locale: Locale) -> String {
    storage_provisioning_label(raw, locale)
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
        let locale = self.config.locale();
        SectionHeader::new(t(locale, "device.section.info"))
            .top_space(0.0)
            .show(ui);
        CardSection::new()
            .inner_margin(Margin::symmetric(0, 6))
            .show(ui, |ui| {
                ui.add(CardItem::new(t(locale, "device.row.name")).summary(dev.display_title()));
                ui.add(
                    CardItem::new(t(locale, "device.row.connection"))
                        .summary(connected_device_mode_label(dev, locale))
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
        render_battery_section(ui, locale, dev);
        render_hardware_security_section(ui, locale, dev);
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
        let locale = self.config.locale();
        let binary = decoded.map(|d| d.bootloader_level.to_string());
        let revision = decoded.and_then(|d| d.revision.map(|r| r.to_string()));
        let update_type = decoded.map(|d| update_type_label(d.update_type, locale));
        let release_date = matched
            .and_then(|i| i.date.clone())
            .or_else(|| decoded.and_then(DecodedBuildCode::month_year_label));

        let mut open_whats_new = false;
        SectionHeader::new(t(locale, "device.section.software")).show(ui);
        CardSection::new()
            .inner_margin(Margin::symmetric(0, 6))
            .show(ui, |ui| {
                let row = |ui: &mut Ui, has: &mut bool, key: &str, val: Option<&str>| {
                    add_optional_row(ui, has, t(locale, key), val);
                };
                let mut has = false;
                row(ui, &mut has, "fw_info.row.one_ui", ui_ver);
                row(ui, &mut has, "fw_info.row.android", android_ver.as_deref());
                let patch = dev.security_patch.as_deref();
                row(ui, &mut has, "fw_info.row.security_patch", patch);
                row(ui, &mut has, "device.row.build", build);
                let wn = CardItem::new(t(locale, "device.row.whats_new"))
                    .chevron()
                    .top_divider(has);
                if ui.add(wn).clicked() {
                    open_whats_new = true;
                }
                let mut tail = true;
                row(ui, &mut tail, "fw_info.row.csc", csc.as_deref());
                row(ui, &mut tail, "fw_info.row.binary", binary.as_deref());
                row(ui, &mut tail, "fw_info.row.revision", revision.as_deref());
                let sp = dev.csc_build.as_deref();
                row(ui, &mut tail, "device.row.service_provider", sp);
                row(
                    ui,
                    &mut tail,
                    "fw_info.row.baseband",
                    dev.cp_build.as_deref(),
                );
                row(
                    ui,
                    &mut tail,
                    "fw_info.row.update_type",
                    update_type.as_deref(),
                );
                row(
                    ui,
                    &mut tail,
                    "fw_info.row.release_date",
                    release_date.as_deref(),
                );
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
        let locale = self.config.locale();
        let binary = decoded.map(|d| d.bootloader_level.to_string());
        if !dev.model.is_empty()
            || csc.is_some()
            || dev.bootloader_build.is_some()
            || binary.is_some()
        {
            SectionHeader::new(t(locale, "device.section.software")).show(ui);
            CardSection::new()
                .inner_margin(Margin::symmetric(0, 6))
                .show(ui, |ui| {
                    let row = |ui: &mut Ui, has: &mut bool, key: &str, val: Option<&str>| {
                        add_optional_row(ui, has, t(locale, key), val);
                    };
                    let mut has = false;
                    let mdl = (!dev.model.is_empty()).then_some(dev.model.as_str());
                    row(ui, &mut has, "device.row.model", mdl);
                    row(ui, &mut has, "fw_info.row.csc", csc.as_deref());
                    row(
                        ui,
                        &mut has,
                        "device.row.bootloader",
                        dev.bootloader_build.as_deref(),
                    );
                    row(ui, &mut has, "fw_info.row.binary", binary.as_deref());
                });
        }
        if dev.storage_capacity_gb.is_some()
            || dev.storage_vendor.is_some()
            || dev.storage_provisioning.is_some()
            || dev.battery_temp_tenths_c.is_some()
        {
            SectionHeader::new(t(locale, "device.section.hardware")).show(ui);
            CardSection::new()
                .inner_margin(Margin::symmetric(0, 6))
                .show(ui, |ui| {
                    let row = |ui: &mut Ui, has: &mut bool, key: &str, val: Option<&str>| {
                        add_optional_row(ui, has, t(locale, key), val);
                    };
                    let mut has = false;
                    let storage = dev.storage_capacity_gb.map(|gb| format!("{gb} GB"));
                    let vendor = dev.storage_vendor.as_deref().map(format_storage_vendor);
                    let prov = dev
                        .storage_provisioning
                        .as_deref()
                        .map(|s| format_storage_provisioning(s, locale));
                    let temp = dev.battery_temp_tenths_c.map(|t| format!("{} °C", t / 10));
                    row(ui, &mut has, "device.row.storage", storage.as_deref());
                    row(ui, &mut has, "device.row.storage_vendor", vendor.as_deref());
                    row(ui, &mut has, "device.row.storage_check", prov.as_deref());
                    row(ui, &mut has, "device.row.temperature", temp.as_deref());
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
        let locale = self.config.locale();
        let label = dev
            .firmware_build
            .as_deref()
            .unwrap_or_else(|| t(locale, "common.this_build"));
        let body = if update_state.loading {
            t(locale, "device.whats_new.loading").to_owned()
        } else if let Some(ref err) = update_state.error {
            tf(locale, "device.whats_new.error", &[("err", err)])
        } else if let Some(notes) = matched_cl
            .and_then(|cl| cl.notes.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            format!("{label}\n\n{}", truncate_dialog_notes(notes, 1100))
        } else {
            tf(locale, "device.whats_new.empty", &[("build", label)])
        };

        let _ = TwoUiSuggestiveDialog::new(
            "asgard_whats_new_dialog",
            t(locale, "device.row.whats_new"),
            &body,
        )
        .icon(TwoUiIcon::NewsOutline)
        .width(420.0)
        .action(DialogAction::primary(t(locale, "common.ok")))
        .show(ctx, &mut self.connected.whats_new_dialog_open);
    }
}

fn render_battery_disclaimer(
    ui: &mut Ui,
    locale: Locale,
    rated_mah: Option<u32>,
    p: &TwoUiPalette,
) {
    let rated = rated_mah
        .map(|r| {
            let s = r.to_string();
            tf(locale, "device.battery.rated_clause", &[("mah", &s)])
        })
        .unwrap_or_default();
    let disclaimer = tf(locale, "device.battery.disclaimer", &[("rated", &rated)]);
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

fn render_battery_section(ui: &mut Ui, locale: Locale, dev: &ConnectedSamsungDevice) {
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
    SectionHeader::new(t(locale, "device.section.battery")).show(ui);
    CardSection::new()
        .inner_margin(Margin::symmetric(0, 6))
        .show(ui, |ui| {
            let mut has = false;
            if let Some(pct) = dev.battery_percent {
                let status_val = match dev.battery_status {
                    BatteryStatus::Unknown => format!("{pct}%"),
                    other => format!("{} • {pct}%", battery_status_label(other, locale)),
                };
                Frame::NONE
                    .inner_margin(Margin::symmetric(20, 12))
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 6.0;
                        ui.label(
                            RichText::new(t(locale, "device.row.battery_status"))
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
            let health = dev.battery_health_percent.map_or_else(
                || t(locale, "common.not_available").to_owned(),
                |h| format!("{h}%"),
            );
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
            let row = |ui: &mut Ui, has: &mut bool, key: &str, val: Option<&str>| {
                add_optional_row(ui, has, t(locale, key), val);
            };
            row(ui, &mut has, "device.row.battery_capacity", cap.as_deref());
            row(ui, &mut has, "device.row.battery_health", Some(&health));
            row(ui, &mut has, "device.row.battery_cycles", cycles.as_deref());
            let mfg = dev.battery_manufacture_date.as_deref();
            row(ui, &mut has, "device.row.manufacture_date", mfg);
            let first = dev.battery_first_use_date.as_deref();
            row(ui, &mut has, "device.row.first_use_date", first);
            row(ui, &mut has, "device.row.temperature", temp.as_deref());
            row(ui, &mut has, "device.row.peak_temperature", peak.as_deref());
            row(ui, &mut has, "device.row.current", cur.as_deref());
        });
    render_battery_disclaimer(ui, locale, dev.battery_capacity_rated_mah, p);
}

fn render_hardware_security_section(ui: &mut Ui, locale: Locale, dev: &ConnectedSamsungDevice) {
    if dev.knox_warranty_bit.is_none() && dev.bootloader_locked.is_none() {
        return;
    }
    SectionHeader::new(t(locale, "device.section.security")).show(ui);
    CardSection::new()
        .inner_margin(Margin::symmetric(0, 6))
        .show(ui, |ui| {
            let mut has = false;
            let knox = dev.knox_warranty_bit.as_deref().map(|bit| {
                if bit == "0x0" || bit == "0" {
                    t(locale, "device.knox.official")
                } else {
                    t(locale, "device.knox.tripped")
                }
            });
            let bl = dev.bootloader_locked.map(|locked| {
                if locked {
                    t(locale, "device.bootloader.locked")
                } else {
                    t(locale, "device.bootloader.unlocked")
                }
            });
            add_optional_row(ui, &mut has, t(locale, "device.row.knox"), knox);
            add_optional_row(ui, &mut has, t(locale, "device.row.bootloader"), bl);
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_storage_and_truncates_notes() {
        assert_eq!(format_storage_vendor("SKHYNIX"), "SK Hynix");
        assert_eq!(format_storage_vendor("SAMSUNG"), "Samsung");
        assert_eq!(format_storage_provisioning("PASS", Locale::En), "Passed");
        assert_eq!(format_storage_provisioning("fail", Locale::En), "Failed");
        assert_eq!(format_storage_provisioning("PASS", Locale::Ko), "정상");
        assert_eq!(truncate_dialog_notes("abcdef", 4), "abcd...");
        assert_eq!(truncate_dialog_notes("abc", 4), "abc");
        assert_eq!(normalize_ui_version("One UI 7.0"), "7.0");
    }
}
