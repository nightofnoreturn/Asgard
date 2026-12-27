//! Embedded ambient clip registry parsed once from `assets/motion/*.json`.

use std::sync::OnceLock;

use egui_twoui::prelude::AmbientClip;

/// Stable identifiers for all embedded ambient motion clips.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MotionClipId {
    FlashIdle,
    FlashFiles1,
    FlashFiles2,
    FlashFiles3,
    FlashFiles4Ready,
    FlashIgnition,
    FlashFlashing,
    FlashComplete,
    FlashFailed,
    BrowseIdle,
    TileCurrent,
    TileLatest,
    TileLatestCurrent,
    WelcomeDarkIntro,
    WelcomeDarkIdle,
    WelcomeLightIntro,
    WelcomeLightIdle,
    TosDarkEnter,
    TosDarkIdle,
    TosLightEnter,
    TosLightIdle,
}

impl MotionClipId {
    pub const ALL: [Self; 21] = [
        Self::FlashIdle,
        Self::FlashFiles1,
        Self::FlashFiles2,
        Self::FlashFiles3,
        Self::FlashFiles4Ready,
        Self::FlashIgnition,
        Self::FlashFlashing,
        Self::FlashComplete,
        Self::FlashFailed,
        Self::BrowseIdle,
        Self::TileCurrent,
        Self::TileLatest,
        Self::TileLatestCurrent,
        Self::WelcomeDarkIntro,
        Self::WelcomeDarkIdle,
        Self::WelcomeLightIntro,
        Self::WelcomeLightIdle,
        Self::TosDarkEnter,
        Self::TosDarkIdle,
        Self::TosLightEnter,
        Self::TosLightIdle,
    ];

    /// Maps the number of populated firmware slots (`0..=4`) to its ambient clip.
    pub const fn for_slot_count(count: usize) -> Self {
        match count {
            0 => Self::FlashIdle,
            1 => Self::FlashFiles1,
            2 => Self::FlashFiles2,
            3 => Self::FlashFiles3,
            _ => Self::FlashFiles4Ready,
        }
    }

    const fn index(self) -> usize {
        self as usize
    }

    const fn raw_json(self) -> &'static str {
        match self {
            Self::FlashIdle => include_str!("../../../../assets/motion/asgard_00_idle.json"),
            Self::FlashFiles1 => include_str!("../../../../assets/motion/asgard_01_files_1.json"),
            Self::FlashFiles2 => include_str!("../../../../assets/motion/asgard_02_files_2.json"),
            Self::FlashFiles3 => include_str!("../../../../assets/motion/asgard_03_files_3.json"),
            Self::FlashFiles4Ready => {
                include_str!("../../../../assets/motion/asgard_04_files_4_ready.json")
            }
            Self::FlashIgnition => {
                include_str!("../../../../assets/motion/asgard_05_ignition.json")
            }
            Self::FlashFlashing => {
                include_str!("../../../../assets/motion/asgard_06_flashing.json")
            }
            Self::FlashComplete => {
                include_str!("../../../../assets/motion/asgard_07_complete.json")
            }
            Self::FlashFailed => include_str!("../../../../assets/motion/asgard_08_failed.json"),
            Self::BrowseIdle => include_str!("../../../../assets/motion/asgard_browse_idle.json"),
            Self::TileCurrent => include_str!("../../../../assets/motion/asgard_tile_current.json"),
            Self::TileLatest => include_str!("../../../../assets/motion/asgard_tile_latest.json"),
            Self::TileLatestCurrent => {
                include_str!("../../../../assets/motion/asgard_tile_latest_current.json")
            }
            Self::WelcomeDarkIntro => {
                include_str!("../../../../assets/motion/asgard_welcome_dark_intro.json")
            }
            Self::WelcomeDarkIdle => {
                include_str!("../../../../assets/motion/asgard_welcome_dark_idle.json")
            }
            Self::WelcomeLightIntro => {
                include_str!("../../../../assets/motion/asgard_welcome_light_intro.json")
            }
            Self::WelcomeLightIdle => {
                include_str!("../../../../assets/motion/asgard_welcome_light_idle.json")
            }
            Self::TosDarkEnter => {
                include_str!("../../../../assets/motion/asgard_tos_dark_enter.json")
            }
            Self::TosDarkIdle => {
                include_str!("../../../../assets/motion/asgard_tos_dark_idle.json")
            }
            Self::TosLightEnter => {
                include_str!("../../../../assets/motion/asgard_tos_light_enter.json")
            }
            Self::TosLightIdle => {
                include_str!("../../../../assets/motion/asgard_tos_light_idle.json")
            }
        }
    }
}

fn parsed_clips() -> &'static [AmbientClip; 21] {
    static CACHE: OnceLock<[AmbientClip; 21]> = OnceLock::new();
    CACHE.get_or_init(|| {
        MotionClipId::ALL.map(|id| {
            AmbientClip::from_json(id.raw_json())
                .unwrap_or_else(|err| panic!("invalid embedded motion clip {id:?}: {err}"))
        })
    })
}

/// Returns a cloned copy of the pre-parsed embedded clip for `id`.
pub fn load_clip(id: MotionClipId) -> AmbientClip {
    parsed_clips()[id.index()].clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_embedded_clips_parse_cleanly() {
        for id in MotionClipId::ALL {
            let clip = load_clip(id);
            assert!(
                clip.keyframes.len() >= 2,
                "{id:?} must contain at least 2 keyframes"
            );
            assert!(clip.duration_s >= 0.1, "{id:?} must have duration_s >= 0.1");
        }
    }

    #[test]
    fn ignition_clip_has_two_phases() {
        let clip = load_clip(MotionClipId::FlashIgnition);
        assert_eq!(clip.keyframes.len(), 3);
        assert!((clip.keyframes[0].time_s - 0.0).abs() < 1e-3);
        assert!((clip.keyframes[1].time_s - 0.9).abs() < 1e-3);
        assert!((clip.keyframes[2].time_s - 1.6).abs() < 1e-3);
    }

    #[test]
    fn welcome_intro_clips_have_five_keyframes() {
        for id in [
            MotionClipId::WelcomeDarkIntro,
            MotionClipId::WelcomeLightIntro,
        ] {
            let clip = load_clip(id);
            assert_eq!(clip.keyframes.len(), 5);
            assert!((clip.keyframes[3].time_s - 4.4).abs() < 1e-3);
            assert!((clip.keyframes[4].time_s - 6.4).abs() < 1e-3);
        }
    }
}
