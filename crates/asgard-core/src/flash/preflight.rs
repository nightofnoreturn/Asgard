//! Preflight compatibility checks and build-string metadata extraction.

use crate::device::DownloadModeSnapshot;
use crate::flash::slots::{FlashFirmwareSlots, FlashSlotKind, is_supported_package};
use crate::history::DecodedBuildCode;

/// Safety validation outcome produced before opening a flashing session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FlashSafetyIssue {
    Warning(String),
    Blocked(String),
}

/// Extracts the bootloader security binary revision from a firmware build code.
pub fn extract_binary_from_build(build: &str) -> Option<u8> {
    DecodedBuildCode::decode(build).map(|d| d.bootloader_level)
}

fn strip_archive_ext(name: &str) -> &str {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".tar.md5") {
        &name[..name.len() - 8]
    } else if lower.ends_with(".tar") {
        &name[..name.len() - 4]
    } else {
        name
    }
}

fn normalize_model_code(raw: &str) -> String {
    let upper = raw.trim().to_ascii_uppercase();
    upper.strip_prefix("SM-").unwrap_or(&upper).to_owned()
}

/// Inspects loaded slot filenames for a build token and returns `(model_prefix, binary_level)`.
pub fn extract_model_and_binary_from_slots(
    slots: &FlashFirmwareSlots,
) -> (Option<String>, Option<u8>) {
    for kind in [
        FlashSlotKind::Ap,
        FlashSlotKind::Bl,
        FlashSlotKind::Csc,
        FlashSlotKind::Cp,
    ] {
        let Some(fname) = slots
            .slot(kind)
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
        else {
            continue;
        };
        if let Some(found) = parse_build_token_from_stem(strip_archive_ext(fname)) {
            return (Some(found.0), Some(found.1));
        }
    }
    (None, None)
}

fn parse_build_token_from_stem(stem: &str) -> Option<(String, u8)> {
    for token in stem.split('_') {
        if token.len() < 12 || !token.is_ascii() {
            continue;
        }
        let bytes = token.as_bytes();
        let tail = &bytes[bytes.len() - 8..];
        let looks_like_build = bytes[0].is_ascii_uppercase()
            && bytes[1].is_ascii_digit()
            && tail[0].is_ascii_alphabetic()
            && tail[1].is_ascii_alphabetic()
            && tail[2].is_ascii_alphabetic();
        if !looks_like_build {
            continue;
        }
        if let Some(decoded) = DecodedBuildCode::decode(token) {
            let model_prefix = token[..token.len() - 8].to_ascii_uppercase();
            return Some((model_prefix, decoded.bootloader_level));
        }
    }
    None
}

/// Validates selected packages against optional Download Mode `DVIF` device metadata.
pub fn validate_flash_preflight(
    slots: &FlashFirmwareSlots,
    device: Option<&DownloadModeSnapshot>,
) -> Vec<FlashSafetyIssue> {
    let mut issues = Vec::new();
    for (kind, path) in slots.selected_packages() {
        if !path.is_file() {
            issues.push(FlashSafetyIssue::Blocked(format!(
                "{} file not found: {}",
                kind.label(),
                path.display()
            )));
            continue;
        }
        if !is_supported_package(&path) {
            issues.push(FlashSafetyIssue::Blocked(format!(
                "{} must be an official .tar or .tar.md5 package",
                kind.label()
            )));
        }
    }

    let Some(dev) = device else {
        return issues;
    };
    let (fw_model, fw_binary) = extract_model_and_binary_from_slots(slots);

    if let (Some(dev_model), Some(pkg_model)) = (&dev.model, &fw_model) {
        let norm_dev = normalize_model_code(dev_model);
        let norm_pkg = normalize_model_code(pkg_model);
        if !norm_dev.is_empty() && !norm_pkg.is_empty() && norm_dev != norm_pkg {
            issues.push(FlashSafetyIssue::Blocked(format!(
                "Model mismatch: connected device is {dev_model}, \
                 but selected firmware is for SM-{norm_pkg}"
            )));
        }
    }

    if let (Some(dev_bin), Some(pkg_bin)) = (dev.binary_version, fw_binary)
        && pkg_bin < dev_bin
    {
        issues.push(FlashSafetyIssue::Blocked(format!(
            "Downgrade blocked: device bootloader binary (B{dev_bin}) \
             is higher than firmware binary (B{pkg_bin})"
        )));
    }

    if let Some(temp) = dev.temperature
        && temp >= 55
    {
        issues.push(FlashSafetyIssue::Warning(format!(
            "Device temperature is warm ({temp}°C). Let it cool if flashing fails."
        )));
    }

    issues
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use tempfile::tempdir;

    use super::*;

    #[test]
    fn extracts_binary_and_model_from_build_strings() {
        assert_eq!(extract_binary_from_build("F968BXXS7BZH3"), Some(7));
        assert_eq!(extract_binary_from_build("S928BXXUAAYB7"), Some(10));

        let slots = FlashFirmwareSlots {
            ap: Some(PathBuf::from("AP_S928BXXU4AYB7_CL999_user.tar.md5")),
            ..Default::default()
        };
        let (model, bin) = extract_model_and_binary_from_slots(&slots);
        assert_eq!(model.as_deref(), Some("S928B"));
        assert_eq!(bin, Some(4));
    }

    #[test]
    fn preflight_blocks_model_mismatch_and_binary_downgrade() {
        let dir = tempdir().expect("tempdir");
        let ap = dir.path().join("AP_S928BXXU4AYB7_CL123.tar.md5");
        std::fs::write(&ap, b"dummy").expect("write");

        let slots = FlashFirmwareSlots {
            ap: Some(ap),
            ..Default::default()
        };

        let mismatch = DownloadModeSnapshot {
            model: Some("SM-S921B".into()),
            binary_version: Some(4),
            ..Default::default()
        };
        let issues = validate_flash_preflight(&slots, Some(&mismatch));
        assert!(
            issues
                .iter()
                .any(|i| matches!(i, FlashSafetyIssue::Blocked(m) if m.contains("Model mismatch")))
        );

        let higher_bin = DownloadModeSnapshot {
            model: Some("SM-S928B".into()),
            binary_version: Some(6),
            ..Default::default()
        };
        let issues = validate_flash_preflight(&slots, Some(&higher_bin));
        assert!(
            issues.iter().any(
                |i| matches!(i, FlashSafetyIssue::Blocked(m) if m.contains("Downgrade blocked"))
            )
        );
    }
}
