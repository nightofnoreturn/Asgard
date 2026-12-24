//! Firmware package slot scanning, selection, and CSC wipe-mode tracking.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Firmware archive slot identifiers for official multi-part packages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FlashSlotKind {
    Bl,
    Ap,
    Cp,
    Csc,
}

impl FlashSlotKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Bl => "BL",
            Self::Ap => "AP",
            Self::Cp => "CP",
            Self::Csc => "CSC",
        }
    }
}

/// User-data preservation mode controlled by `HOME_CSC` vs `CSC` selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FlashCscMode {
    #[default]
    KeepData,
    CleanInstall,
}

/// Selected firmware archive paths for a flashing session.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FlashFirmwareSlots {
    pub folder: Option<PathBuf>,
    pub bl: Option<PathBuf>,
    pub ap: Option<PathBuf>,
    pub cp: Option<PathBuf>,
    pub csc: Option<PathBuf>,
    pub home_csc_available: Option<PathBuf>,
    pub csc_wipe_available: Option<PathBuf>,
    pub csc_mode: FlashCscMode,
}

impl FlashFirmwareSlots {
    /// Scans an extracted firmware folder and populates `BL`, `AP`, `CP`, and `CSC`.
    ///
    /// Prefers `HOME_CSC` over `CSC` so user data stays preserved by default.
    pub fn scan_firmware_folder(dir: &Path) -> std::io::Result<Self> {
        let mut slots = Self {
            folder: Some(dir.to_path_buf()),
            ..Self::default()
        };

        for entry in std::fs::read_dir(dir)? {
            let path = entry?.path();
            if !path.is_file() || !is_supported_package(&path) {
                continue;
            }
            let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            assign_scanned_file(&mut slots, &name.to_ascii_uppercase(), path);
        }

        if let Some(ref home) = slots.home_csc_available {
            slots.csc_mode = FlashCscMode::KeepData;
            slots.csc = Some(home.clone());
        } else if let Some(ref wipe) = slots.csc_wipe_available {
            slots.csc_mode = FlashCscMode::CleanInstall;
            slots.csc = Some(wipe.clone());
        }

        Ok(slots)
    }

    pub fn set_slot(&mut self, slot: FlashSlotKind, path: Option<PathBuf>) {
        match slot {
            FlashSlotKind::Bl => self.bl = path,
            FlashSlotKind::Ap => self.ap = path,
            FlashSlotKind::Cp => self.cp = path,
            FlashSlotKind::Csc => {
                if let Some(ref p) = path {
                    self.csc_mode = if is_home_csc_path(p) {
                        FlashCscMode::KeepData
                    } else {
                        FlashCscMode::CleanInstall
                    };
                }
                self.csc = path;
            }
        }
    }

    pub fn slot(&self, slot: FlashSlotKind) -> Option<&PathBuf> {
        match slot {
            FlashSlotKind::Bl => self.bl.as_ref(),
            FlashSlotKind::Ap => self.ap.as_ref(),
            FlashSlotKind::Cp => self.cp.as_ref(),
            FlashSlotKind::Csc => self.csc.as_ref(),
        }
    }

    pub fn set_csc_mode(&mut self, mode: FlashCscMode) {
        self.csc_mode = mode;
        match mode {
            FlashCscMode::KeepData => {
                if let Some(ref home) = self.home_csc_available {
                    self.csc = Some(home.clone());
                }
            }
            FlashCscMode::CleanInstall => {
                if let Some(ref wipe) = self.csc_wipe_available {
                    self.csc = Some(wipe.clone());
                }
            }
        }
    }

    pub fn can_toggle_csc_mode(&self) -> bool {
        self.home_csc_available.is_some() && self.csc_wipe_available.is_some()
    }

    pub fn selected_packages(&self) -> Vec<(FlashSlotKind, PathBuf)> {
        let mut out = Vec::with_capacity(4);
        for kind in [
            FlashSlotKind::Bl,
            FlashSlotKind::Ap,
            FlashSlotKind::Cp,
            FlashSlotKind::Csc,
        ] {
            if let Some(path) = self.slot(kind) {
                out.push((kind, path.clone()));
            }
        }
        out
    }

    pub fn is_empty(&self) -> bool {
        self.bl.is_none() && self.ap.is_none() && self.cp.is_none() && self.csc.is_none()
    }

    /// Returns `true` when the active CSC archive is not a `HOME_CSC` package.
    pub fn will_wipe_data(&self) -> bool {
        self.csc.as_ref().is_some_and(|p| !is_home_csc_path(p))
    }
}

fn assign_scanned_file(slots: &mut FlashFirmwareSlots, upper: &str, path: PathBuf) {
    if upper.starts_with("HOME_CSC_") {
        slots.home_csc_available = Some(path);
    } else if upper.starts_with("CSC_") {
        slots.csc_wipe_available = Some(path);
    } else if (upper.starts_with("BL_") || upper.starts_with("BOOTLOADER_")) && slots.bl.is_none() {
        slots.bl = Some(path);
    } else if (upper.starts_with("AP_") || upper.starts_with("CODE_") || upper.starts_with("PDA_"))
        && slots.ap.is_none()
    {
        slots.ap = Some(path);
    } else if (upper.starts_with("CP_")
        || upper.starts_with("MODEM_")
        || upper.starts_with("PHONE_"))
        && slots.cp.is_none()
    {
        slots.cp = Some(path);
    }
}

fn is_home_csc_path(path: &Path) -> bool {
    path.file_name().and_then(|s| s.to_str()).is_some_and(|n| {
        let upper = n.to_ascii_uppercase();
        upper.starts_with("HOME_CSC_")
            || upper.ends_with("_HOME.TAR.MD5")
            || upper.ends_with("_HOME.TAR")
    })
}

pub(crate) fn is_supported_package(path: &Path) -> bool {
    path.file_name().and_then(|s| s.to_str()).is_some_and(|n| {
        let lower = n.to_ascii_lowercase();
        lower.ends_with(".tar.md5") || lower.ends_with(".tar")
    })
}

#[cfg(test)]
mod tests {
    use tempfile::tempdir;

    use super::*;

    #[test]
    fn scans_official_firmware_folder_and_prefers_home_csc() {
        let dir = tempdir().expect("tempdir");
        let bl = dir.path().join("BL_S928BXXU4AYB7_CL123_MQB.tar.md5");
        let ap = dir.path().join("AP_S928BXXU4AYB7_CL123_MQB.tar.md5");
        let cp = dir.path().join("CP_S928BXXU4AYB7_CP123.tar.md5");
        let csc = dir.path().join("CSC_OXM_S928BOXM4AYB7_CL123.tar.md5");
        let home = dir.path().join("HOME_CSC_OXM_S928BOXM4AYB7_CL123.tar.md5");
        for f in [&bl, &ap, &cp, &csc, &home] {
            std::fs::write(f, b"dummy").expect("write");
        }

        let mut slots = FlashFirmwareSlots::scan_firmware_folder(dir.path()).expect("scan");
        assert_eq!(slots.bl.as_ref(), Some(&bl));
        assert_eq!(slots.ap.as_ref(), Some(&ap));
        assert_eq!(slots.cp.as_ref(), Some(&cp));
        assert_eq!(slots.csc.as_ref(), Some(&home));
        assert_eq!(slots.csc_mode, FlashCscMode::KeepData);
        assert!(!slots.will_wipe_data());
        assert!(slots.can_toggle_csc_mode());

        slots.set_csc_mode(FlashCscMode::CleanInstall);
        assert_eq!(slots.csc.as_ref(), Some(&csc));
        assert!(slots.will_wipe_data());
    }
}
