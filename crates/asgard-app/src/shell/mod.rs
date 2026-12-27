//! Desktop shell hosting navigation drawer, scaffold router, theme sync, and overlays.

mod sync;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use asgard_core::meta::CONFIG_STORAGE_KEY;
use asgard_core::{APP_NAME, ConnectedSamsungDevice, CscDb, GITHUB_REPO_URL, ImeiDb};
use egui::{CornerRadius, Frame, LayerId, Ui};
use egui_twoui::prelude::*;

use crate::dialogs::firmware_info::FirmwareInfoState;
use crate::fonts::install_fonts;
use crate::i18n::{Locale, detect_system_lang_idx, page_title, settings_subpage_title, t};
use crate::motion::{
    FlashAmbientInput, FlashLaunchSignal, MotionEngineState, ambient_card_fill, ambient_palette,
};
use crate::pages::browse::BrowseState;
use crate::pages::connected_device::ConnectedDeviceUiState;
use crate::pages::flash::FlashPageState;
use crate::pages::onboarding::OnboardingUiState;
use crate::pages::pair_device::PairDeviceUiState;
use crate::pages::settings::SettingsUiState;
use crate::state::{
    AppConfig, AppPage, CONNECTED_DEVICE_PAGE_BASE, SettingsSubPage, SharedUiState, SnackAction,
};
use crate::tasks::{spawn_scan_adb_devices, spawn_sync_galaxy_db};
use crate::theme::{resolve_initial_mode, sync_system_mode_if_needed, sync_theme};
use crate::widgets::paint_scaffold_edge_fades;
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
    pub(crate) motion: MotionEngineState,
    pub(crate) onboarding: OnboardingUiState,
    pub(crate) settings: SettingsUiState,
    pub(crate) downloads_search_open: bool,
    pub(crate) downloads_search_query: String,
    pub(crate) toast: TwoUiToastState,
    pub(crate) last_usb_scan: Instant,
    pub(crate) last_rendered_page_id: usize,
    pub(crate) active_snack_action: Option<SnackAction>,
    pub(crate) settings_sub_page: SettingsSubPage,
    drawer_open: bool,
    snackbar: TwoUiSnackBarState,
}

impl AsgardApp {
    /// Initializes persisted config, catalog cache, adaptive theme, fonts, and Tokio runtime.
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut config: AppConfig = cc
            .storage
            .and_then(|s| eframe::get_value(s, CONFIG_STORAGE_KEY))
            .unwrap_or_else(|| AppConfig {
                history_lang_idx: detect_system_lang_idx(),
                ..AppConfig::default()
            });
        config.dark_mode = resolve_initial_mode(&cc.egui_ctx, &config).is_dark();

        set_backdrop_blur_enabled(&cc.egui_ctx, cc.gl.is_some());
        let rt =
            Arc::new(tokio::runtime::Runtime::new().expect("failed to initialize Tokio runtime"));
        let (shared, needs_sync) = init_shared_state(config.locale());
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
            motion: MotionEngineState::default(),
            onboarding: OnboardingUiState::default(),
            settings: SettingsUiState::default(),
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
        locale: Locale,
    ) -> (String, Option<String>) {
        if let Some(idx) = active_connected_idx {
            (connected_devices[idx].display_title().to_owned(), None)
        } else if current_page == AppPage::Downloads {
            self.downloads_header_info()
        } else if current_page == AppPage::Flash {
            let key = if self.flash.tab_idx == 1 && self.flash.options_unlocked {
                "nav.options"
            } else {
                "nav.flash"
            };
            (t(locale, key).to_owned(), None)
        } else if current_page == AppPage::Settings {
            (
                settings_subpage_title(self.settings_sub_page, locale).to_owned(),
                None,
            )
        } else {
            (page_title(current_page, locale).to_owned(), None)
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
        let is_about_page = active_connected.is_none()
            && current_page == AppPage::Settings
            && self.settings_sub_page == SettingsSubPage::About;
        let mut toggle_dl_search = false;
        let mut open_flash_help = false;

        let locale = self.config.locale();
        let is_ambient_page =
            active_connected.is_none() && matches!(current_page, AppPage::Browse | AppPage::Flash);
        let header_style = if is_ambient_page {
            ScaffoldHeaderStyle::FloatingPills
        } else {
            ScaffoldHeaderStyle::Standard
        };
        let scaffold_rect = ui.available_rect_before_wrap();
        let fade_bg = theme_from_ui(ui).palette.round_and_bg;
        let mut hidden_below = 0.0_f32;
        let resp = TwoUiScaffold::new("asgard_scaffold", title)
            .subtitle(subtitle)
            .nav_button(nav_button)
            .header_style(header_style)
            .title_pill_tooltip(t(locale, "nav.scroll_to_top"))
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
                            .tooltip(t(locale, "nav.search_downloads"));
                        if toolbar_ui.add(btn).clicked() {
                            toggle_dl_search = true;
                        }
                    }
                    if is_flash_page {
                        let btn = TwoUiIconButton::new(TwoUiIcon::HelpOutline)
                            .size(34.0)
                            .icon_size(16.0)
                            .tint(tint)
                            .tooltip(t(locale, "common.help"));
                        if toolbar_ui.add_enabled(!flash_flashing, btn).clicked() {
                            open_flash_help = true;
                        }
                    }
                    if is_about_page {
                        let btn = TwoUiIconButton::new(TwoUiIcon::InfoOutline)
                            .size(34.0)
                            .icon_size(16.0)
                            .tint(tint)
                            .tooltip(t(locale, "common.github"));
                        if toolbar_ui.add(btn).clicked() {
                            toolbar_ui
                                .ctx()
                                .open_url(egui::OpenUrl::new_tab(GITHUB_REPO_URL));
                        }
                    }
                },
                |ui| {
                    let clip = ui.clip_rect();
                    if let Some(dev) = active_connected {
                        self.render_connected_device_page(ui, dev);
                    } else {
                        match current_page {
                            AppPage::Browse => self.render_browse_page(ui),
                            AppPage::PairDevice => self.render_pair_device_page(ui),
                            AppPage::Downloads => self.render_downloads_page(ui),
                            AppPage::Flash => self.render_flash_page(ui),
                            AppPage::Settings => self.render_settings_page(ui),
                        }
                    }
                    ui.add_space(28.0);
                    hidden_below = (ui.cursor().top() - clip.bottom()).max(0.0);
                },
            );
        if !is_ambient_page {
            paint_scaffold_edge_fades(ui, "asgard_scaffold", scaffold_rect, fade_bg, hidden_below);
        }
        (resp.nav_clicked, toggle_dl_search, open_flash_help)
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
        locale: Locale,
    ) -> bool {
        let is_flash_page = active_connected_idx.is_none() && current_page == AppPage::Flash;
        let is_settings_sub = active_connected_idx.is_none()
            && current_page == AppPage::Settings
            && self.settings_sub_page != SettingsSubPage::Root;
        let is_browse_page = active_connected_idx.is_none() && current_page == AppPage::Browse;
        let show_browse_search = is_browse_page && self.show_browse_bottom_search();
        let show_browse_region_fab = is_browse_page && self.show_browse_region_fab();
        let bottom_offset = if is_flash_page || show_browse_search || show_browse_region_fab {
            88.0
        } else {
            24.0
        };
        self.snackbar.set_bottom_offset(bottom_offset);

        let (title, subtitle) = self.resolve_header(
            active_connected_idx,
            &snap.connected_devices,
            current_page,
            locale,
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
        let central_frame = if is_flash_page || is_browse_page {
            Frame::NONE
        } else {
            Frame::NONE.fill(theme.palette.round_and_bg)
        };
        egui::CentralPanel::default()
            .frame(central_frame)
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
                if show_browse_region_fab {
                    self.render_browse_region_fab(ui);
                }
            });

        if nav_clicked && !snap.flash_flashing {
            self.handle_nav_click(is_settings_sub);
        }
        if is_settings_sub
            && !self.has_open_settings_dialog()
            && ui.ctx().input(|i| i.key_pressed(egui::Key::Escape))
        {
            self.handle_nav_click(true);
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

    fn paint_fullscreen_ambient(
        &mut self,
        ctx: &egui::Context,
        snap: &FrameSharedSnap,
        is_flash_page: bool,
        is_browse_page: bool,
        dark: bool,
    ) {
        let palette = ambient_palette(dark);
        if is_flash_page {
            let can_start = !snap.flash_flashing
                && !snap.flash_verifying_md5
                && (self.flash.options.device_info_only || !self.flash.slots.is_empty());
            let input = FlashAmbientInput {
                slot_count: self.flash.slots.selected_packages().len(),
                can_start,
                launch_hovered: self.motion.flash_launch_signal.hovered,
                launch_pressed: self.motion.flash_launch_signal.pressed,
                confirm_open: self.flash.confirm_dialog_open,
                flashing: snap.flash_flashing,
                stage: snap.flash_stage,
            };
            self.motion.flash.sync(input);
            self.motion.flash.paint_fullscreen(ctx, &palette, dark);
        } else {
            self.motion.flash_launch_signal = FlashLaunchSignal::default();
            if is_browse_page {
                self.motion
                    .browse
                    .paint_fullscreen_background(ctx, &palette, dark);
            }
        }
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
        self.resolve_pending_builds(ui.ctx());

        let is_flash_candidate = self.page_id == AppPage::Flash.id();
        self.poll_devices_and_flash(ui.ctx(), is_flash_candidate, snap.is_busy);

        if self.page_id >= CONNECTED_DEVICE_PAGE_BASE
            && self.page_id - CONNECTED_DEVICE_PAGE_BASE >= snap.connected_devices.len()
        {
            self.page_id = AppPage::Browse.id();
        }

        let locale = self.config.locale();
        if let Ok(mut guard) = self.shared.lock() {
            guard.active_locale = locale;
        }
        if !self.config.onboarding_completed {
            self.render_onboarding_screen(ui, &snap.connected_devices);
            self.toast.ui(ui);
            return;
        }
        let dl_badge = snap.active_download_count.to_string();
        let entries = build_drawer_entries(&snap, locale, &dl_badge);
        let prev_page = self.page_id;
        let bg_rect = ui.ctx().content_rect();
        ui.ctx().layer_painter(LayerId::background()).rect_filled(
            bg_rect,
            CornerRadius::ZERO,
            theme.palette.round_and_bg,
        );
        let drawer_ambient = snap.flash_flashing
            || (self.page_id < CONNECTED_DEVICE_PAGE_BASE
                && matches!(
                    AppPage::from_id(self.page_id),
                    AppPage::Browse | AppPage::Flash
                ));
        let drawer_card_fill = ambient_card_fill(theme.palette.drawer_surface);
        let before_drawer = ui.available_rect_before_wrap();
        if snap.flash_flashing {
            let mut locked_page = AppPage::Flash.id();
            let mut locked_open = self.drawer_open;
            let mut drawer =
                TwoUiDrawer::new("asgard_drawer", APP_NAME, &entries, &mut locked_page)
                    .transparent_backdrop(drawer_ambient);
            if drawer_ambient {
                drawer = drawer.card_fill(drawer_card_fill);
            }
            drawer.show(ui, &mut locked_open, None);
        } else {
            let mut drawer =
                TwoUiDrawer::new("asgard_drawer", APP_NAME, &entries, &mut self.page_id)
                    .transparent_backdrop(drawer_ambient);
            if drawer_ambient {
                drawer = drawer.card_fill(drawer_card_fill);
            }
            drawer.show(ui, &mut self.drawer_open, None);
        }
        let after_drawer = ui.available_rect_before_wrap();
        self.handle_drawer_page_change(prev_page, &snap.connected_devices, snap.flash_flashing);

        let active_connected_idx =
            self.page_id
                .checked_sub(CONNECTED_DEVICE_PAGE_BASE)
                .filter(|&i| {
                    i < snap.connected_devices.len()
                        && snap.connected_devices[i].can_open_device_page()
                });
        let current_page = AppPage::from_id(self.page_id);
        let is_flash_page = active_connected_idx.is_none() && current_page == AppPage::Flash;
        let is_browse_page = active_connected_idx.is_none() && current_page == AppPage::Browse;
        self.paint_fullscreen_ambient(
            ui.ctx(),
            &snap,
            is_flash_page,
            is_browse_page,
            theme.mode.is_dark(),
        );
        let _ =
            self.render_central_and_floating(ui, &snap, active_connected_idx, current_page, locale);
        if snap.flash_flashing {
            paint_flash_lock_veils(ui.ctx(), before_drawer, after_drawer, &theme.palette);
        }

        self.render_default_region_dialog(ui.ctx());
        self.render_lower_binary_dialog(ui.ctx());
        self.render_builds_not_found_dialog(ui.ctx());
        self.render_builds_loading_overlay(ui.ctx());
        self.render_firmware_info_modal(ui.ctx());
        self.render_settings_dialogs(ui.ctx());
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
