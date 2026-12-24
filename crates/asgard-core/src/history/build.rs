//! Firmware build-code decoding, chronology comparison, and CSC fallback helpers.

use serde::{Deserialize, Serialize};

/// Classification of a firmware update based on its PDA update-type character (`U` vs `S`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FirmwareUpdateType {
    Feature,
    Security,
    Other(char),
}

/// Decoded metadata extracted from the trailing 8 characters of a PDA build string.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecodedBuildCode {
    pub region_group: String,
    pub update_type: FirmwareUpdateType,
    pub bootloader_bit: char,
    pub bootloader_level: u8,
    pub os_gen: char,
    pub year_code: char,
    pub year: Option<u16>,
    pub month_code: char,
    pub month: Option<u8>,
    pub revision_code: char,
    pub revision: Option<u8>,
}

fn decode_base36_digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'A'..=b'Z' => Some(10 + (byte - b'A')),
        _ => None,
    }
}

pub(crate) fn build_from_fw(fw: &str) -> String {
    fw.split('/').next().unwrap_or(fw).trim().to_owned()
}

pub(crate) fn normalize_firmware(raw: &str) -> String {
    let mut parts: Vec<String> = raw
        .split('/')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .collect();
    if parts.is_empty() {
        return String::new();
    }
    if parts.len() == 2 {
        parts.push(parts[0].clone());
        parts.push(parts[0].clone());
    } else if parts.len() == 3 {
        parts.push(parts[0].clone());
    }
    parts.join("/")
}

impl DecodedBuildCode {
    /// Decodes a PDA string or full slash-delimited firmware identifier.
    pub fn decode(pda_or_fw: &str) -> Option<Self> {
        let pda = build_from_fw(pda_or_fw).to_ascii_uppercase();
        if pda.len() < 10 || !pda.is_ascii() {
            return None;
        }
        let bytes = pda.as_bytes();
        let tail = &bytes[bytes.len() - 8..];
        if !tail.iter().all(u8::is_ascii_alphanumeric) {
            return None;
        }
        let [r0, r1, upd, bit, os_gen, yr, mo, rev] = [
            tail[0], tail[1], tail[2], tail[3], tail[4], tail[5], tail[6], tail[7],
        ];
        let bootloader_level = decode_base36_digit(bit)?;
        let update_type = match upd {
            b'U' => FirmwareUpdateType::Feature,
            b'S' => FirmwareUpdateType::Security,
            other => FirmwareUpdateType::Other(other as char),
        };
        let year = yr.is_ascii_uppercase().then(|| 2001 + u16::from(yr - b'A'));
        let month = matches!(mo, b'A'..=b'L').then(|| (mo - b'A') + 1);
        let revision = decode_base36_digit(rev);

        Some(Self {
            region_group: format!("{}{}", r0 as char, r1 as char),
            update_type,
            bootloader_bit: bit as char,
            bootloader_level,
            os_gen: os_gen as char,
            year_code: yr as char,
            year,
            month_code: mo as char,
            month,
            revision_code: rev as char,
            revision,
        })
    }

    /// Returns `true` when anti-rollback prevents downgrading from `installed_bootloader_level`.
    pub fn is_downgrade_blocked(&self, installed_bootloader_level: u8) -> bool {
        self.bootloader_level < installed_bootloader_level
    }

    pub fn month_short_name(&self) -> Option<&'static str> {
        match self.month? {
            1 => Some("Jan"),
            2 => Some("Feb"),
            3 => Some("Mar"),
            4 => Some("Apr"),
            5 => Some("May"),
            6 => Some("Jun"),
            7 => Some("Jul"),
            8 => Some("Aug"),
            9 => Some("Sep"),
            10 => Some("Oct"),
            11 => Some("Nov"),
            12 => Some("Dec"),
            _ => None,
        }
    }

    pub fn fallback_date_label(&self) -> Option<String> {
        Some(format!("{:04}-{:02}", self.year?, self.month?))
    }

    pub fn month_year_label(&self) -> Option<String> {
        Some(format!("{} {}", self.month_short_name()?, self.year?))
    }

    pub fn is_global(&self) -> bool {
        self.region_group.eq_ignore_ascii_case("XX")
    }

    pub fn region_classification(&self) -> String {
        if self.is_global() {
            format!("Global ({})", self.region_group)
        } else {
            format!("Non-Global ({})", self.region_group)
        }
    }

    pub fn binary_label(&self) -> String {
        if self.bootloader_bit.is_ascii_digit() {
            format!("{}", self.bootloader_level)
        } else {
            format!("{} ({})", self.bootloader_level, self.bootloader_bit)
        }
    }

    pub fn revision_label(&self) -> String {
        if self.revision_code.is_ascii_digit() {
            self.revision_code.to_string()
        } else if let Some(rev) = self.revision {
            format!("{} ({rev})", self.revision_code)
        } else {
            self.revision_code.to_string()
        }
    }
}

/// Returns `true` when `candidate` is strictly newer chronologically than `installed`.
pub fn is_build_newer(candidate: &str, installed: &str) -> bool {
    let cand_pda = build_from_fw(candidate).to_ascii_uppercase();
    let inst_pda = build_from_fw(installed).to_ascii_uppercase();
    if cand_pda.is_empty() || inst_pda.is_empty() || cand_pda == inst_pda {
        return false;
    }
    let (Some(c), Some(i)) = (
        DecodedBuildCode::decode(&cand_pda),
        DecodedBuildCode::decode(&inst_pda),
    ) else {
        return false;
    };
    let c_key = (
        c.bootloader_level,
        c.os_gen,
        c.year.unwrap_or(0),
        c.month.unwrap_or(0),
        c.revision.unwrap_or(0),
    );
    let i_key = (
        i.bootloader_level,
        i.os_gen,
        i.year.unwrap_or(0),
        i.month.unwrap_or(0),
        i.revision.unwrap_or(0),
    );
    c_key > i_key
}

/// Hardware-suffix CSC fallback used only when live sales-code telemetry is unavailable.
pub fn fallback_csc_for_model(model: &str) -> &'static str {
    let base = model.trim().split('/').next().unwrap_or("").trim();
    let upper = base.to_ascii_uppercase();
    if upper.ends_with("U1") || upper.ends_with('U') {
        "XAA"
    } else if upper.ends_with('N') {
        "KOO"
    } else if upper.ends_with('W') {
        "XAC"
    } else if upper.ends_with('0') {
        "TGY"
    } else if upper.ends_with('E') || upper.ends_with('F') {
        "INS"
    } else {
        "EUX"
    }
}

/// Extracts a numbered `One UI <ver>` heading from the first non-empty line of release notes.
pub fn extract_one_ui_version_from_notes(notes: &str) -> Option<String> {
    let first_line = notes.lines().map(str::trim).find(|l| !l.is_empty())?;
    let lower = first_line.to_ascii_lowercase();
    let pos = lower.find("one ui")?;
    let after = lower[pos + "one ui".len()..].trim_start();
    let after = after.strip_prefix('v').unwrap_or(after).trim_start();
    let bytes = after.as_bytes();
    if !bytes.first().is_some_and(u8::is_ascii_digit) {
        return None;
    }
    let mut end = 0usize;
    while end < bytes.len() && (bytes[end].is_ascii_digit() || bytes[end] == b'.') {
        end += 1;
    }
    let ver = after[..end].trim_end_matches('.');
    (!ver.is_empty()).then(|| format!("One UI {ver}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_pda_build_codes_and_compares_chronology() {
        let ezjd = DecodedBuildCode::decode("S921BXXUIEZJD").expect("valid PDA");
        assert_eq!(ezjd.region_group, "XX");
        assert_eq!(ezjd.update_type, FirmwareUpdateType::Feature);
        assert_eq!(ezjd.bootloader_level, 18);
        assert_eq!(ezjd.year, Some(2026));
        assert_eq!(ezjd.month, Some(10));
        assert_eq!(ezjd.revision, Some(13));
        assert_eq!(ezjd.fallback_date_label().as_deref(), Some("2026-10"));
        assert_eq!(ezjd.month_year_label().as_deref(), Some("Oct 2026"));
        assert_eq!(ezjd.region_classification(), "Global (XX)");
        assert_eq!(ezjd.binary_label(), "18 (I)");
        assert_eq!(ezjd.revision_label(), "D (13)");
        assert!(is_build_newer("S921BXXUIEZJE", "S921BXXUIEZJD"));
        assert!(!is_build_newer("S921BXXUIEZJA", "S921BXXUIEZJD"));
        assert_eq!(fallback_csc_for_model("SM-S921B"), "EUX");
        assert_eq!(fallback_csc_for_model("SM-S921U1"), "XAA");
    }

    #[test]
    fn extracts_numbered_one_ui_only_from_first_line() {
        assert_eq!(
            extract_one_ui_version_from_notes("One UI 8.5\nVisual updates").as_deref(),
            Some("One UI 8.5")
        );
        assert_eq!(
            extract_one_ui_version_from_notes("One UI Update\nDetails"),
            None
        );
        assert_eq!(
            extract_one_ui_version_from_notes("• Security\nOne UI 9 on line 2"),
            None
        );
    }
}
