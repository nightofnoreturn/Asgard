//! Desktop shell hosting navigation drawer, scaffold router, theme sync, and overlays.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use asgard_core::meta::CONFIG_STORAGE_KEY;
use asgard_core::{
    APP_NAME, APP_VERSION, CscDb, DeviceCatalog, ImeiDb, default_device_cache_path,
    load_galaxy_cache,
};
use egui::{CornerRadius, Frame, Id, Rect, Sense, Ui, pos2};
use egui_twoui::prelude::*;

use crate::dialogs::firmware_info::FirmwareInfoState;
use crate::fonts::install_fonts;
use crate::format::load_downloads_history;
use crate::i18n::{page_title, settings_subpage_title, tr};
use crate::pages::browse::BrowseState;
use crate::state::{AppConfig, AppPage, SettingsSubPage, SharedUiState};
use crate::tasks::spawn_sync_galaxy_db;
use crate::theme::{accent_for_mode, resolve_initial_mode, sync_system_mode_if_needed, sync_theme};
use crate::widgets::{RADIUS_CAPSULE, status_banner};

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
    pub(crate) downloads_search_open: bool,
    pub(crate) downloads_search_query: String,
    pub(crate) toast: TwoUiToastState,
    settings_sub_page: SettingsSubPage,
    drawer_open: bool,
    locked: bool,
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

        let app = Self {
            rt,
            shared,
            imei_db: Arc::new(ImeiDb::load_embedded()),
            csc_db: CscDb::load_embedded(),
            config,
            page_id: AppPage::Browse.id(),
            browse: BrowseState::default(),
            firmware_info: FirmwareInfoState::default(),
            downloads_search_open: false,
            downloads_search_query: String::new(),
            toast: TwoUiToastState::default(),
            settings_sub_page: SettingsSubPage::Root,
            drawer_open: true,
            locked: false,
            snackbar: TwoUiSnackBarState::default(),
        };

        sync_theme(&cc.egui_ctx, &app.config);
        install_fonts(&cc.egui_ctx);
        app
    }

    fn drain_shared_notifications(&mut self, ctx: &egui::Context) -> (usize, bool) {
        let (pending_toast, newly_completed, active_dl_count, db_syncing) = self
            .shared
            .lock()
            .map(|mut g| {
                let toast = g.pending_toast.take();
                let done = std::mem::take(&mut g.newly_completed_count);
                let active = g
                    .active_downloads
                    .iter()
                    .filter(|j| !j.is_completed() && !j.canceled)
                    .count();
                (toast, done, active, g.device_db_syncing)
            })
            .unwrap_or((None, 0, 0, false));

        if let Some(msg) = pending_toast {
            self.toast.show_message(ctx, msg, 2.4);
        }
        if newly_completed > 0 {
            let msg = if newly_completed == 1 {
                "1 download has been completed".to_owned()
            } else {
                format!("{newly_completed} downloads have been completed")
            };
            self.toast.show_message(ctx, msg, 2.8);
        }
        (active_dl_count, db_syncing)
    }

    fn build_drawer_entries<'a>(
        &self,
        korean: bool,
        active_dl_count: usize,
        dl_badge: &'a str,
    ) -> Vec<DrawerEntry<'a>> {
        let item =
            |page: AppPage| DrawerEntry::item(page.id(), page_title(page, korean), page.icon());
        let dl_entry = if active_dl_count > 0 {
            DrawerEntry::with_badge(
                AppPage::Downloads.id(),
                page_title(AppPage::Downloads, korean),
                AppPage::Downloads.icon(),
                dl_badge,
            )
        } else {
            item(AppPage::Downloads)
        };
        vec![
            item(AppPage::PairDevice),
            DrawerEntry::DottedDivider,
            item(AppPage::Browse),
            dl_entry,
            item(AppPage::Flash),
            DrawerEntry::DottedDivider,
            item(AppPage::Settings),
        ]
    }

    fn render_scaffold(
        &mut self,
        ui: &mut Ui,
        current_page: AppPage,
        header: (&str, Option<&str>),
        nav_button: ScaffoldNavButton,
    ) -> (bool, bool) {
        let (title, subtitle) = header;
        let is_dl_page = current_page == AppPage::Downloads;
        let mut toggle_dl_search = false;
        let resp = TwoUiScaffold::new("asgard_scaffold", title)
            .subtitle(subtitle)
            .nav_button(nav_button)
            .window_controls(true)
            .show(
                ui,
                |toolbar_ui| {
                    if is_dl_page
                        && toolbar_ui
                            .add(
                                TwoUiIconButton::new(TwoUiIcon::Search)
                                    .size(34.0)
                                    .icon_size(15.0)
                                    .tint(theme_from_ui(toolbar_ui).palette.text_primary)
                                    .tooltip("Search downloads"),
                            )
                            .clicked()
                    {
                        toggle_dl_search = true;
                    }
                },
                |ui| {
                    match current_page {
                        AppPage::Browse => self.render_browse_page(ui),
                        AppPage::Downloads => self.render_downloads_page(ui),
                        AppPage::PairDevice => self.render_pair_placeholder(ui),
                        AppPage::Flash => self.render_flash_placeholder(ui),
                        AppPage::Settings => self.render_settings_preview(ui),
                    }
                    ui.add_space(28.0);
                },
            );
        (resp.nav_clicked, toggle_dl_search)
    }

    fn render_pair_placeholder(&mut self, ui: &mut Ui) {
        let theme = theme_from_ui(ui);
        let korean = self.config.is_korean();
        status_banner(
            ui,
            TwoUiIcon::QrCode,
            accent_for_mode(theme.mode),
            tr(
                korean,
                "Wireless pairing arrives in Tasks 19-20",
                "무선 페어링은 Tasks 19-20에서 추가됩니다",
            ),
            None,
        );
        ui.add_space(10.0);
        if ui
            .add(TwoUiButton::outline(tr(
                korean,
                "Show snackbar",
                "스낵바 표시",
            )))
            .clicked()
        {
            self.snackbar.show_message(
                ui.ctx(),
                tr(korean, "Shell snackbar ready", "스낵바 준비 완료"),
                Some(tr(korean, "OK", "확인")),
            );
        }
    }

    fn render_flash_placeholder(&mut self, ui: &mut Ui) {
        let theme = theme_from_ui(ui);
        let korean = self.config.is_korean();
        status_banner(
            ui,
            TwoUiIcon::LightningOutline,
            accent_for_mode(theme.mode),
            tr(
                korean,
                "Safe flash UI arrives in Tasks 19-20",
                "안전 플래시 UI는 Tasks 19-20에서 추가됩니다",
            ),
            None,
        );
        ui.add_space(10.0);
        if ui
            .add(TwoUiButton::outline(tr(
                korean,
                "Preview lock veil",
                "잠금 오버레이 미리보기",
            )))
            .clicked()
        {
            self.locked = !self.locked;
        }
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
                    if ui
                        .add(TwoUiButton::outline(tr(
                            korean,
                            "Switch to Korean",
                            "영어로 전환",
                        )))
                        .clicked()
                    {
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
}

impl eframe::App for AsgardApp {
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, CONFIG_STORAGE_KEY, &self.config);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        if sync_system_mode_if_needed(ui.ctx(), &mut self.config) {
            ui.ctx().request_repaint();
        }
        let (active_dl_count, db_syncing) = self.drain_shared_notifications(ui.ctx());
        if active_dl_count > 0 || db_syncing {
            ui.ctx().request_repaint_after(Duration::from_millis(120));
        }

        let theme = theme_from_ui(ui);
        apply_borderless_window_resize(ui.ctx(), &theme.palette);
        let korean = self.config.is_korean();
        let dl_badge = active_dl_count.to_string();
        let entries = self.build_drawer_entries(korean, active_dl_count, &dl_badge);

        let prev_page = self.page_id;
        let before_drawer = ui.available_rect_before_wrap();
        TwoUiDrawer::new("asgard_drawer", APP_NAME, &entries, &mut self.page_id).show(
            ui,
            &mut self.drawer_open,
            None,
        );
        let after_drawer = ui.available_rect_before_wrap();
        if self.page_id != prev_page && AppPage::from_id(prev_page) == AppPage::Settings {
            self.settings_sub_page = SettingsSubPage::Root;
        }

        let current_page = AppPage::from_id(self.page_id);
        let is_settings_sub =
            current_page == AppPage::Settings && self.settings_sub_page != SettingsSubPage::Root;
        let (title, subtitle) = match current_page {
            AppPage::Downloads => self.downloads_header_info(),
            AppPage::Settings => (
                settings_subpage_title(self.settings_sub_page, korean).to_owned(),
                None,
            ),
            _ => (page_title(current_page, korean).to_owned(), None),
        };
        let nav_button = if is_settings_sub {
            ScaffoldNavButton::Back
        } else {
            ScaffoldNavButton::DrawerMenu
        };

        let show_browse_search =
            current_page == AppPage::Browse && self.show_browse_bottom_search();
        self.snackbar
            .set_bottom_offset(if show_browse_search { 88.0 } else { 24.0 });

        let mut nav_clicked = false;
        let mut toggle_dl_search = false;
        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(theme.palette.round_and_bg))
            .show(ui, |ui| {
                (nav_clicked, toggle_dl_search) = self.render_scaffold(
                    ui,
                    current_page,
                    (&title, subtitle.as_deref()),
                    nav_button,
                );
                if show_browse_search {
                    self.render_browse_bottom_search_bar(ui);
                }
            });

        if nav_clicked {
            self.handle_nav_click(is_settings_sub);
        }
        if toggle_dl_search {
            self.downloads_search_open = !self.downloads_search_open;
            if !self.downloads_search_open {
                self.downloads_search_query.clear();
            }
        }

        if self.locked {
            let rect = Rect::from_min_max(
                before_drawer.min,
                pos2(after_drawer.left(), before_drawer.bottom()),
            );
            paint_locked_veil(
                ui.ctx(),
                Id::unique("asgard_lock_veil"),
                rect,
                CornerRadius::same(RADIUS_CAPSULE),
                theme.palette.backdrop.gamma_multiply(0.35),
            );
            if ui.ctx().input(|i| i.key_pressed(egui::Key::Escape)) {
                self.locked = false;
            }
        }

        self.render_default_region_dialog(ui.ctx());
        self.render_lower_binary_dialog(ui.ctx());
        self.render_firmware_info_modal(ui.ctx());
        self.render_download_windows(ui.ctx());
        let _ = self.snackbar.render(ui.ctx(), ui.ctx().content_rect());
        self.toast.ui(ui);
    }
}

fn init_shared_state() -> (Arc<Mutex<SharedUiState>>, bool) {
    let mut initial = SharedUiState::default();
    initial.completed_downloads = load_downloads_history();
    initial.next_download_id = initial
        .completed_downloads
        .iter()
        .map(|r| r.id)
        .max()
        .unwrap_or(0);
    let cache_path = default_device_cache_path();
    let needs_sync = match load_galaxy_cache(&cache_path) {
        Some(cache) => {
            initial.device_catalog = DeviceCatalog::from_cache(&cache);
            initial.device_catalog_revision = 1;
            false
        }
        None => true,
    };
    (Arc::new(Mutex::new(initial)), needs_sync)
}

fn paint_locked_veil(
    ctx: &egui::Context,
    id: Id,
    rect: Rect,
    radius: CornerRadius,
    veil_color: egui::Color32,
) {
    if rect.width() <= 1.0 || rect.height() <= 1.0 {
        return;
    }
    egui::Area::new(id)
        .fixed_pos(rect.min)
        .movable(false)
        .constrain(false)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            let (r, _) = ui.allocate_exact_size(rect.size(), Sense::click_and_drag());
            ui.painter().rect_filled(r, radius, veil_color);
        });
}
