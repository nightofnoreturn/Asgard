//! Embedded JSON localization catalog with adaptive CLDR-style pluralization.

pub mod labels;

use std::collections::HashMap;
use std::sync::OnceLock;

pub use labels::*;

const EN_JSON: &str = include_str!("../../locales/en.json");
const KO_JSON: &str = include_str!("../../locales/ko.json");

/// Supported desktop UI locales.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Locale {
    #[default]
    En,
    Ko,
}

impl Locale {
    #[cfg(test)]
    pub const ALL: [Self; 2] = [Self::En, Self::Ko];

    /// Maps the persisted `history_lang_idx` preference to a UI locale.
    pub fn from_lang_idx(idx: usize) -> Self {
        match idx {
            1 => Self::Ko,
            _ => Self::En,
        }
    }

    #[cfg(test)]
    pub fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Ko => "ko",
        }
    }
}

/// Detects the OS default locale index (`1` for Korean, `0` otherwise).
pub fn detect_system_lang_idx() -> usize {
    #[cfg(target_os = "windows")]
    {
        unsafe extern "system" {
            fn GetUserDefaultLocaleName(lp_locale_name: *mut u16, cch_locale_name: i32) -> i32;
        }
        let mut buf = [0u16; 85];
        let len = unsafe { GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
        if len > 1 {
            let n = (len as usize).saturating_sub(1).min(buf.len());
            let name = String::from_utf16_lossy(&buf[..n]);
            if name.to_ascii_lowercase().starts_with("ko") {
                return 1;
            }
        }
        0
    }
    #[cfg(not(target_os = "windows"))]
    {
        for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
            if let Ok(val) = std::env::var(var)
                && !val.trim().is_empty()
            {
                return usize::from(val.to_ascii_lowercase().starts_with("ko"));
            }
        }
        0
    }
}

/// CLDR-style plural category used to pick locale-appropriate message variants.
///
/// Extend this enum with `Few`/`Many` variants when adding locales that require them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluralCategory {
    One,
    Other,
}

impl PluralCategory {
    pub fn suffix(self) -> &'static str {
        match self {
            Self::One => "one",
            Self::Other => "other",
        }
    }

    /// Resolves the plural category for `count` in `locale`.
    pub fn for_locale(locale: Locale, count: u64) -> Self {
        match locale {
            Locale::En => {
                if count == 1 {
                    Self::One
                } else {
                    Self::Other
                }
            }
            Locale::Ko => Self::Other,
        }
    }
}

struct Catalog {
    en: HashMap<String, String>,
    ko: HashMap<String, String>,
}

impl Catalog {
    fn load() -> Self {
        let en = serde_json::from_str(EN_JSON).expect("valid embedded en.json locale");
        let ko = serde_json::from_str(KO_JSON).expect("valid embedded ko.json locale");
        Self { en, ko }
    }

    fn map(&self, locale: Locale) -> &HashMap<String, String> {
        match locale {
            Locale::En => &self.en,
            Locale::Ko => &self.ko,
        }
    }

    fn lookup(&'static self, locale: Locale, key: &str) -> Option<&'static str> {
        self.map(locale)
            .get(key)
            .or_else(|| self.en.get(key))
            .map(String::as_str)
    }
}

fn catalog() -> &'static Catalog {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG.get_or_init(Catalog::load)
}

/// Resolves a static UI string for `locale`, falling back to English and then `key`.
pub fn t(locale: Locale, key: &str) -> &str {
    catalog().lookup(locale, key).unwrap_or(key)
}

/// Resolves a localized template string and substitutes `{name}` placeholders.
pub fn tf(locale: Locale, key: &str, args: &[(&str, &str)]) -> String {
    substitute_args(t(locale, key), args)
}

/// Resolves a locale-adaptive plural message for `count` under `base_key`.
///
/// Lookup order: `{base}.{cat}` in `locale` -> `{base}.other` in `locale`
/// -> `{base}.{en_cat}` in `en` -> `{base}.other` in `en` -> `base`.
pub fn tp(locale: Locale, base_key: &str, count: u64, extra_args: &[(&str, &str)]) -> String {
    let cat = catalog();
    let loc_key = format!(
        "{base_key}.{}",
        PluralCategory::for_locale(locale, count).suffix()
    );
    let loc_other = format!("{base_key}.other");
    let en_key = format!(
        "{base_key}.{}",
        PluralCategory::for_locale(Locale::En, count).suffix()
    );

    let template = cat
        .map(locale)
        .get(&loc_key)
        .or_else(|| cat.map(locale).get(&loc_other))
        .or_else(|| cat.en.get(&en_key))
        .or_else(|| cat.en.get(&loc_other))
        .map(String::as_str)
        .unwrap_or(base_key);

    let count_str = count.to_string();
    let mut out = template.replace("{count}", &count_str);
    for (name, value) in extra_args {
        out = out.replace(&format!("{{{name}}}"), value);
    }
    out
}

fn substitute_args(template: &str, args: &[(&str, &str)]) -> String {
    let mut out = template.to_owned();
    for (name, value) in args {
        out = out.replace(&format!("{{{name}}}"), value);
    }
    out
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::state::{AppPage, SettingsSubPage};

    fn extract_placeholders(s: &str) -> BTreeSet<String> {
        let mut set = BTreeSet::new();
        let mut rest = s;
        while let Some(open) = rest.find('{') {
            let after = &rest[open + 1..];
            if let Some(close) = after.find('}') {
                let name = &after[..close];
                if !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                    set.insert(name.to_owned());
                }
                rest = &after[close + 1..];
            } else {
                break;
            }
        }
        set
    }

    #[test]
    fn locale_json_files_parse_with_non_empty_values() {
        let cat = catalog();
        for locale in Locale::ALL {
            let map = cat.map(locale);
            assert!(!map.is_empty(), "{} catalog is empty", locale.code());
            for (k, v) in map {
                assert!(
                    !v.trim().is_empty(),
                    "{} key `{k}` must not be empty",
                    locale.code()
                );
            }
        }
    }

    #[test]
    fn non_english_keys_exist_in_english_catalog() {
        let cat = catalog();
        for key in cat.ko.keys() {
            assert!(
                cat.en.contains_key(key),
                "orphaned ko.json key `{key}` missing from en.json"
            );
        }
    }

    #[test]
    fn placeholders_match_english_catalog() {
        let cat = catalog();
        for (key, ko_val) in &cat.ko {
            let en_val = &cat.en[key];
            assert_eq!(
                extract_placeholders(en_val),
                extract_placeholders(ko_val),
                "placeholder mismatch for key `{key}`"
            );
        }
    }

    #[test]
    fn fallback_returns_english_for_omitted_untranslatable_keys() {
        let cat = catalog();
        assert!(!cat.ko.contains_key("common.github"));
        assert!(!cat.ko.contains_key("device.row.knox"));
        assert_eq!(t(Locale::Ko, "common.github"), "GitHub");
        assert_eq!(t(Locale::Ko, "device.row.knox"), "Knox");
        assert_eq!(t(Locale::En, "missing.unknown.key"), "missing.unknown.key");
    }

    #[test]
    fn adaptive_pluralization_english_and_korean() {
        assert_eq!(tp(Locale::En, "browse.count.models", 0, &[]), "0 models");
        assert_eq!(tp(Locale::En, "browse.count.models", 1, &[]), "1 model");
        assert_eq!(tp(Locale::En, "browse.count.models", 5, &[]), "5 models");
        assert_eq!(tp(Locale::Ko, "browse.count.models", 0, &[]), "0개 모델");
        assert_eq!(tp(Locale::Ko, "browse.count.models", 1, &[]), "1개 모델");
        assert_eq!(tp(Locale::Ko, "browse.count.models", 5, &[]), "5개 모델");

        assert!(tp(Locale::En, "flash.debug.taps_remaining", 1, &[]).contains("1 more time "));
        assert!(tp(Locale::En, "flash.debug.taps_remaining", 3, &[]).contains("3 more times "));
        assert!(tp(Locale::Ko, "flash.debug.taps_remaining", 1, &[]).contains("1번 더"));
        assert!(tp(Locale::Ko, "flash.debug.taps_remaining", 3, &[]).contains("3번 더"));

        assert_eq!(
            tp(Locale::En, "downloads.toast.completed", 1, &[]),
            "1 download has been completed"
        );
        assert_eq!(
            tp(Locale::En, "downloads.toast.completed", 2, &[]),
            "2 downloads have been completed"
        );
        assert_eq!(
            tp(Locale::Ko, "downloads.toast.completed", 2, &[]),
            "2개 다운로드가 완료되었습니다"
        );
    }

    #[test]
    fn page_and_settings_titles_translate() {
        assert_eq!(page_title(AppPage::Browse, Locale::En), "Browse");
        assert_eq!(page_title(AppPage::Browse, Locale::Ko), "찾아보기");
        assert_eq!(page_title(AppPage::Flash, Locale::Ko), "플래시");
        assert_eq!(
            settings_subpage_title(SettingsSubPage::Advanced, Locale::En),
            "Advanced"
        );
        assert_eq!(
            settings_subpage_title(SettingsSubPage::OpenSourceLicenses, Locale::Ko),
            "오픈소스 라이선스"
        );
        assert_eq!(
            settings_subpage_title(SettingsSubPage::About, Locale::En),
            ""
        );
    }

    #[test]
    fn system_lang_detect_returns_valid_locale() {
        let idx = detect_system_lang_idx();
        assert!(matches!(
            Locale::from_lang_idx(idx),
            Locale::En | Locale::Ko
        ));
    }
}
