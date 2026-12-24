//! Localization helpers for English and Korean UI copy.

use crate::state::{AppPage, SettingsSubPage};

/// Selects between English and Korean UI strings.
pub fn tr<'a>(korean: bool, en: &'a str, ko: &'a str) -> &'a str {
    if korean { ko } else { en }
}

/// Returns the localized title shared by the navigation drawer and page header.
pub fn page_title(page: AppPage, korean: bool) -> &'static str {
    match page {
        AppPage::Browse => tr(korean, "Browse", "찾아보기"),
        AppPage::PairDevice => tr(korean, "Pair Device", "기기 페어링"),
        AppPage::Downloads => tr(korean, "Downloads", "다운로드"),
        AppPage::Flash => tr(korean, "Flash", "플래시"),
        AppPage::Settings => tr(korean, "Settings", "설정"),
    }
}

/// Returns the localized header title for a Settings sub-page.
pub fn settings_subpage_title(sub: SettingsSubPage, korean: bool) -> &'static str {
    match sub {
        SettingsSubPage::Root => page_title(AppPage::Settings, korean),
        SettingsSubPage::Advanced => tr(korean, "Advanced", "고급"),
        SettingsSubPage::About => "",
        SettingsSubPage::OpenSourceLicenses => {
            tr(korean, "Open source licenses", "오픈소스 라이선스")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translates_pages_and_settings_subpages() {
        assert_eq!(page_title(AppPage::Browse, false), "Browse");
        assert_eq!(page_title(AppPage::Browse, true), "찾아보기");
        assert_eq!(page_title(AppPage::Flash, true), "플래시");
        assert_eq!(
            settings_subpage_title(SettingsSubPage::Advanced, false),
            "Advanced"
        );
        assert_eq!(
            settings_subpage_title(SettingsSubPage::OpenSourceLicenses, true),
            "오픈소스 라이선스"
        );
        assert_eq!(settings_subpage_title(SettingsSubPage::About, false), "");
    }
}
