//! Desktop shell hosting navigation drawer, scaffold router, theme sync, and overlays.

mod sync;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use asgard_core::meta::CONFIG_STORAGE_KEY;
use asgard_core::{APP_NAME, APP_VERSION, ConnectedSamsungDevice, CscDb, ImeiDb};
use egui::{Frame, Ui};
use egui_twoui::prelude::*;

use crate::dialogs::firmware_info::FirmwareInfoState;
use crate::fonts::install_fonts;
use crate::i18n::{page_title, settings_subpage_title, tr};
use crate::pages::browse::BrowseState;
use crate::pages::connected_device::ConnectedDeviceUiState;
use crate::pages::flash::FlashPageState;
use crate::pages::pair_device::PairDeviceUiState;
use crate::state::{
    AppConfig, AppPage, CONNECTED_DEVICE_PAGE_BASE, SettingsSubPage, SharedUiState, SnackAction,
};
use crate::tasks::{spawn_scan_adb_devices, spawn_sync_galaxy_db};
use crate::theme::{resolve_initial_mode, sync_system_mode_if_needed, sync_theme};
use sync::{
    FrameSharedSnap, build_drawer_entries, init_shared_state, paint_flash_lock_veils,
    take_frame_snapshot,
};

/// Root `eframe::App` shell coordinating navigation, persistence, and global overlays.
pub struct AsgardApp {
    pub(crate) rt: Arc<tokio::runtime::Runtime>,
    pub(crate) shared: Arc<Mutex<SharedUiState>>,
    pub(crate) imei_db: Arc<ImeiDb>,
    pub(crate) csc_db: CscDb,
    pub(crate) config: AppConfig,
    pub(crate) page_id: usize,
    pub(crate) browse: BrowseState,
    pub(crate) firmware_info: FirmwareInfoState,
    pub(crate) connected: ConnectedDeviceUiState,
    pub(crate) pair: PairDeviceUiState,
    pub(crate) flash: FlashPageState,
    pub(crate) downloads_search_open: bool,
    pub(crate) downloads_search_query: String,
    pub(crate) toast: TwoUiToastState,
    pub(crate) last_usb_scan: Instant,
    pub(crate) last_rendered_page_id: usize,
    pub(crate) active_snack_action: Option<SnackAction>,
    settings_sub_page: SettingsSubPage,
    drawer_open: bool,
    snackbar: TwoUiSnackBarState,
}

impl AsgardApp {
    /// Initializes persisted config, catalog cache, adaptive theme, fonts, and Tokio runtime.
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut config: AppConfig = cc
            .storage
            .and_then(|s| eframe::get_value(s, CONFIG_STORAGE_KEY))
            .unwrap_or_default();
        config.dark_mode = resolve_initial_mode(&cc.egui_ctx, &config).is_dark();

        set_backdrop_blur_enabled(&cc.egui_ctx, cc.gl.is_some());
        let rt =
            Arc::new(tokio::runtime::Runtime::new().expect("failed to initialize Tokio runtime"));
        let (shared, needs_sync) = init_shared_state();
        if needs_sync {
            spawn_sync_galaxy_db(&rt, Arc::clone(&shared), cc.egui_ctx.clone(), false);
        }
        spawn_scan_adb_devices(&rt, Arc::clone(&shared), cc.egui_ctx.clone());

        let app = Self {
            rt,
            shared,
            imei_db: Arc::new(ImeiDb::load_embedded()),
            csc_db: CscDb::load_embedded(),
            config,
            page_id: AppPage::Browse.id(),
            browse: BrowseState::default(),
            firmware_info: FirmwareInfoState::default(),
            connected: ConnectedDeviceUiState::default(),
            pair: PairDeviceUiState::new(),
            flash: FlashPageState::load_initial(),
            downloads_search_open: false,
            downloads_search_query: String::new(),
            toast: TwoUiToastState::default(),
            last_usb_scan: Instant::now(),
            last_rendered_page_id: AppPage::Browse.id(),
            active_snack_action: None,
            settings_sub_page: SettingsSubPage::Root,
            drawer_open: true,
            snackbar: TwoUiSnackBarState::default(),
        };

        sync_theme(&cc.egui_ctx, &app.config);
        install_fonts(&cc.egui_ctx);
        app
    }

    pub(crate) fn show_snackbar_with_action(
        &mut self,
        ctx: &egui::Context,
        msg: impl Into<String>,
        action_label: Option<&str>,
        action: SnackAction,
    ) {
        self.active_snack_action = Some(action);
        self.snackbar.show_message(ctx, msg, action_label);
    }

    fn resolve_header(
        &self,
        active_connected_idx: Option<usize>,
        connected_devices: &[ConnectedSamsungDevice],
        current_page: AppPage,
        korean: bool,
    ) -> (String, Option<String>) {
        if let Some(idx) = active_connected_idx {
            (connected_devices[idx].display_title().to_owned(), None)
        } else if current_page == AppPage::Downloads {
            self.downloads_header_info()
        } else if current_page == AppPage::Flash {
            let title = if self.flash.tab_idx == 1 && self.flash.options_unlocked {
                "Options"
            } else {
                "Flash"
            };
            (title.to_owned(), None)
        } else if current_page == AppPage::Settings {
            (
                settings_subpage_title(self.settings_sub_page, korean).to_owned(),
                None,
            )
        } else {
            (page_title(current_page, korean).to_owned(), None)
        }
    }

    fn render_scaffold(
        &mut self,
        ui: &mut Ui,
        active_connected: Option<&ConnectedSamsungDevice>,
        current_page: AppPage,
        header: (&str, Option<&str>),
        nav_button: ScaffoldNavButton,
        flash_flashing: bool,
    ) -> (bool, bool, bool) {
        let (title, subtitle) = header;
        let is_dl_page = active_connected.is_none() && current_page == AppPage::Downloads;
        let is_flash_page = active_connected.is_none() && current_page == AppPage::Flash;
        let mut toggle_dl_search = false;
        let mut open_flash_help = false;

        let resp = TwoUiScaffold::new("asgard_scaffold", title)
            .subtitle(subtitle)
            .nav_button(nav_button)
            .window_controls(true)
            .show(
                ui,
                |toolbar_ui| {
                    let tint = theme_from_ui(toolbar_ui).palette.text_primary;
                    if is_dl_page {
                        let btn = TwoUiIconButton::new(TwoUiIcon::Search)
                            .size(34.0)
                            .icon_size(15.0)
                            .tint(tint)
                            .tooltip("Search downloads");
                        if toolbar_ui.add(btn).clicked() {
                            toggle_dl_search = true;
                        }
                    }
                    if is_flash_page {
                        let btn = TwoUiIconButton::new(TwoUiIcon::HelpOutline)
                            .size(34.0)
                            .icon_size(16.0)
                            .tint(tint)
                            .tooltip("Help");
                        if toolbar_ui.add_enabled(!flash_flashing, btn).clicked() {
                            open_flash_help = true;
                        }
                    }
                },
                |ui| {
                    if let Some(dev) = active_connected {
                        self.render_connected_device_page(ui, dev);
                    } else {
                        match current_page {
                            AppPage::Browse => self.render_browse_page(ui),
                            AppPage::PairDevice => self.render_pair_device_page(ui),
                            AppPage::Downloads => self.render_downloads_page(ui),
                            AppPage::Flash => self.render_flash_page(ui),
                            AppPage::Settings => self.render_settings_preview(ui),
                        }
                    }
                    ui.add_space(28.0);
                },
            );
        (resp.nav_clicked, toggle_dl_search, open_flash_help)
    }

    fn render_settings_preview(&mut self, ui: &mut Ui) {
        let korean = self.config.is_korean();
        match self.settings_sub_page {
            SettingsSubPage::Root => {
                let (prev_follow, prev_dark) = (self.config.follow_system, self.config.dark_mode);
                CardSection::new().show(ui, |ui| {
                    SwitchItem::new(
                        &mut self.config.follow_system,
                        tr(korean, "Follow system theme", "시스템 테마 따르기"),
                    )
                    .show(ui);
                    SwitchItem::new(
                        &mut self.config.dark_mode,
                        tr(korean, "Dark mode", "다크 모드"),
                    )
                    .enabled(!self.config.follow_system)
                    .show(ui);
                });
                if self.config.follow_system != prev_follow || self.config.dark_mode != prev_dark {
                    sync_theme(ui.ctx(), &self.config);
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    let lang_btn = tr(korean, "Switch to Korean", "영어로 전환");
                    if ui.add(TwoUiButton::outline(lang_btn)).clicked() {
                        self.config.history_lang_idx = usize::from(!korean);
                    }
                    if ui
                        .add(TwoUiButton::outline(tr(korean, "Advanced", "고급")))
                        .clicked()
                    {
                        self.settings_sub_page = SettingsSubPage::Advanced;
                    }
                    if ui
                        .add(TwoUiButton::outline(tr(korean, "About", "정보")))
                        .clicked()
                    {
                        self.settings_sub_page = SettingsSubPage::About;
                    }
                });
            }
            SettingsSubPage::Advanced => {
                ui.label(tr(
                    korean,
                    "Advanced options arrive in Task 21.",
                    "고급 옵션은 Task 21에서 연결됩니다.",
                ));
            }
            SettingsSubPage::About => {
                ui.label(format!("{APP_NAME} v{APP_VERSION}"));
                ui.add_space(8.0);
                let lic = tr(korean, "Open source licenses", "오픈소스 라이선스");
                if ui.add(TwoUiButton::outline(lic)).clicked() {
                    self.settings_sub_page = SettingsSubPage::OpenSourceLicenses;
                }
            }
            SettingsSubPage::OpenSourceLicenses => {
                ui.label(tr(
                    korean,
                    "License attribution arrives in Task 21.",
                    "오픈소스 라이선스 고지는 Task 21에서 채워집니다.",
                ));
            }
        }
    }

    fn handle_nav_click(&mut self, is_settings_sub: bool) {
        if is_settings_sub {
            self.settings_sub_page = match self.settings_sub_page {
                SettingsSubPage::OpenSourceLicenses => SettingsSubPage::About,
                _ => SettingsSubPage::Root,
            };
        } else {
            self.drawer_open = !self.drawer_open;
        }
    }

    fn render_central_and_floating(
        &mut self,
        ui: &mut Ui,
        snap: &FrameSharedSnap,
        active_connected_idx: Option<usize>,
        current_page: AppPage,
        korean: bool,
    ) -> bool {
        let is_flash_page = active_connected_idx.is_none() && current_page == AppPage::Flash;
        let is_settings_sub = active_connected_idx.is_none()
            && current_page == AppPage::Settings
            && self.settings_sub_page != SettingsSubPage::Root;
        let is_browse_page = active_connected_idx.is_none() && current_page == AppPage::Browse;
        let show_browse_search = is_browse_page && self.show_browse_bottom_search();
        let bottom_offset = if is_flash_page || show_browse_search {
            88.0
        } else {
            24.0
        };
        self.snackbar.set_bottom_offset(bottom_offset);

        let (title, subtitle) = self.resolve_header(
            active_connected_idx,
            &snap.connected_devices,
            current_page,
            korean,
        );
        let nav_button = if is_settings_sub {
            ScaffoldNavButton::Back
        } else {
            ScaffoldNavButton::DrawerMenu
        };
        let active_dev = active_connected_idx.map(|i| &snap.connected_devices[i]);
        let theme = theme_from_ui(ui);

        let mut nav_clicked = false;
        let mut toggle_dl_search = false;
        let mut open_flash_help = false;
        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(theme.palette.round_and_bg))
            .show(ui, |ui| {
                (nav_clicked, toggle_dl_search, open_flash_help) = self.render_scaffold(
                    ui,
                    active_dev,
                    current_page,
                    (&title, subtitle.as_deref()),
                    nav_button,
                    snap.flash_flashing,
                );
                if is_flash_page {
                    self.render_flash_bottom_bar(
                        ui,
                        snap.flash_flashing,
                        snap.flash_verifying_md5,
                        snap.flash_device_info.as_ref(),
                    );
                }
                if show_browse_search {
                    self.render_browse_bottom_search_bar(ui);
                }
            });

        if nav_clicked && !snap.flash_flashing {
            self.handle_nav_click(is_settings_sub);
        }
        if toggle_dl_search {
            self.downloads_search_open = !self.downloads_search_open;
            if !self.downloads_search_open {
                self.downloads_search_query.clear();
            }
        }
        if open_flash_help && !snap.flash_flashing {
            self.flash.help_dialog_open = true;
        }
        is_flash_page
    }
}

impl eframe::App for AsgardApp {
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, CONFIG_STORAGE_KEY, &self.config);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        if sync_system_mode_if_needed(ui.ctx(), &mut self.config) {
            ui.ctx().request_repaint();
        }
        let theme = theme_from_ui(ui);
        apply_borderless_window_resize(ui.ctx(), &theme.palette);

        let snap = take_frame_snapshot(&self.shared);
        self.apply_frame_events(ui.ctx(), &snap);

        let is_flash_candidate = self.page_id == AppPage::Flash.id();
        self.poll_devices_and_flash(ui.ctx(), is_flash_candidate, snap.is_busy);

        if self.page_id >= CONNECTED_DEVICE_PAGE_BASE
            && self.page_id - CONNECTED_DEVICE_PAGE_BASE >= snap.connected_devices.len()
        {
            self.page_id = AppPage::Browse.id();
        }

        let korean = self.config.is_korean();
        let dl_badge = snap.active_download_count.to_string();
        let entries = build_drawer_entries(&snap, korean, &dl_badge);
        let prev_page = self.page_id;
        let before_drawer = ui.available_rect_before_wrap();
        if snap.flash_flashing {
            let mut locked_page = AppPage::Flash.id();
            let mut locked_open = self.drawer_open;
            TwoUiDrawer::new("asgard_drawer", APP_NAME, &entries, &mut locked_page).show(
                ui,
                &mut locked_open,
                None,
            );
        } else {
            TwoUiDrawer::new("asgard_drawer", APP_NAME, &entries, &mut self.page_id).show(
                ui,
                &mut self.drawer_open,
                None,
            );
        }
        let after_drawer = ui.available_rect_before_wrap();
        self.handle_drawer_page_change(prev_page, &snap.connected_devices, snap.flash_flashing);

        let active_connected_idx = self
            .page_id
            .checked_sub(CONNECTED_DEVICE_PAGE_BASE)
            .filter(|&i| {
                i < snap.connected_devices.len() && snap.connected_devices[i].can_open_device_page()
            });
        let current_page = AppPage::from_id(self.page_id);
        let _ = self.render_central_and_floating(
            ui,
            &snap,
            active_connected_idx,
            current_page,
            korean,
        );
        if snap.flash_flashing {
            paint_flash_lock_veils(ui.ctx(), before_drawer, after_drawer, &theme.palette);
        }

        self.render_default_region_dialog(ui.ctx());
        self.render_lower_binary_dialog(ui.ctx());
        self.render_firmware_info_modal(ui.ctx());
        self.render_flash_dialogs(ui.ctx(), &snap.connected_devices);
        self.render_non_adb_dialog(ui.ctx());
        let active_dev = active_connected_idx.map(|i| &snap.connected_devices[i]);
        self.render_whats_new_dialog(ui.ctx(), active_dev);
        self.handle_snackbar_action(ui.ctx(), &snap.connected_devices, snap.flash_flashing);
        self.render_pair_device_modals(ui.ctx());
        self.render_download_windows(ui.ctx());
        self.finalize_page_transition(prev_page, snap.flash_flashing);
        self.toast.ui(ui);

        if snap.has_active_work() {
            ui.ctx().request_repaint_after(Duration::from_millis(120));
        }
    }
}
