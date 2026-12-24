//! Settings page state, sub-page router, and modal dialog coordinators.

mod advanced;
mod dialogs;
mod root;

use egui::Ui;

use crate::shell::AsgardApp;
use crate::state::SettingsSubPage;

/// Radio choice modal variants surfaced from Settings root items.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsChoiceDialog {
    Theme,
    Language,
    AfterDownload,
    Connections,
}

/// UI state owned by Settings sub-pages and their modal dialogs.
#[derive(Debug, Default)]
pub struct SettingsUiState {
    pub choice_dialog: Option<SettingsChoiceDialog>,
    pub imei_dialog_open: bool,
    pub imei_draft: String,
    pub region_dialog_open: bool,
    pub region_query: String,
    pub reset_dialog_open: bool,
}

impl AsgardApp {
    /// Returns `true` when any Settings modal dialog is currently open.
    pub fn has_open_settings_dialog(&self) -> bool {
        self.settings.choice_dialog.is_some()
            || self.settings.imei_dialog_open
            || self.settings.region_dialog_open
            || self.settings.reset_dialog_open
    }

    /// Dispatches rendering to the active Settings sub-page.
    pub fn render_settings_page(&mut self, ui: &mut Ui) {
        match self.settings_sub_page {
            SettingsSubPage::Root => self.render_settings_root_page(ui),
            SettingsSubPage::Advanced => self.render_settings_advanced_page(ui),
            SettingsSubPage::About => self.render_about_sub_page(ui),
            SettingsSubPage::OpenSourceLicenses => self.render_licenses_sub_page(ui),
        }
    }
}
