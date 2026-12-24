//! Desktop shell hosting navigation drawer, scaffold router, theme sync, and overlays.

use std::sync::Arc;

use asgard_core::meta::CONFIG_STORAGE_KEY;
use asgard_core::{APP_NAME, APP_VERSION, SegmentProgress};
use egui::{CornerRadius, Frame, Id, Rect, Sense, Ui};
use egui_twoui::prelude::*;

use crate::fonts::install_fonts;
use crate::i18n::{page_title, settings_subpage_title, tr};
use crate::state::{AppConfig, AppPage, SettingsSubPage};
use crate::theme::{accent_for_mode, resolve_initial_mode, sync_system_mode_if_needed, sync_theme};
use crate::widgets::progress_bar::render_segmented_progress_bar;
use crate::widgets::{RADIUS_CAPSULE, pill_tag, status_banner};

/// Root `eframe::App` shell coordinating navigation, persistence, and global overlays.
pub struct AsgardApp {
    _rt: Arc<tokio::runtime::Runtime>,
    config: AppConfig,
    page_id: usize,
    settings_sub_page: SettingsSubPage,
    drawer_open: bool,
    locked: bool,
    toast: TwoUiToastState,
    snackbar: TwoUiSnackBarState,
}

impl AsgardApp {
    /// Initializes persisted config, adaptive theme, typography, and the shared Tokio runtime.
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut config: AppConfig = cc
            .storage
            .and_then(|s| eframe::get_value(s, CONFIG_STORAGE_KEY))
            .unwrap_or_default();

        let initial_mode = resolve_initial_mode(&cc.egui_ctx, &config);
        config.dark_mode = initial_mode.is_dark();

        set_backdrop_blur_enabled(&cc.egui_ctx, cc.gl.is_some());
        let rt =
            Arc::new(tokio::runtime::Runtime::new().expect("failed to initialize Tokio runtime"));

        let app = Self {
            _rt: rt,
            config,
            page_id: AppPage::Browse.id(),
            settings_sub_page: SettingsSubPage::Root,
            drawer_open: true,
            locked: false,
            toast: TwoUiToastState::default(),
            snackbar: TwoUiSnackBarState::default(),
        };

        sync_theme(&cc.egui_ctx, &app.config);
        install_fonts(&cc.egui_ctx);
        app
    }

    fn build_drawer_entries(&self, korean: bool) -> Vec<DrawerEntry<'static>> {
        let item =
            |page: AppPage| DrawerEntry::item(page.id(), page_title(page, korean), page.icon());
        vec![
            item(AppPage::PairDevice),
            DrawerEntry::DottedDivider,
            item(AppPage::Browse),
            item(AppPage::Downloads),
            item(AppPage::Flash),
            DrawerEntry::DottedDivider,
            item(AppPage::Settings),
        ]
    }

    fn render_page_body(&mut self, ui: &mut Ui, page: AppPage) {
        let theme = theme_from_ui(ui);
        let p = &theme.palette;
        let accent = accent_for_mode(theme.mode);
        let korean = self.config.is_korean();

        match page {
            AppPage::Browse => {
                status_banner(
                    ui,
                    TwoUiIcon::Search,
                    accent,
                    tr(
                        korean,
                        "Browse catalog shell ready",
                        "카탈로그 탐색 셸 준비 완료",
                    ),
                    Some(tr(
                        korean,
                        "Device catalog and build picker arrive in Phase 4.",
                        "기기 카탈로그 및 빌드 선택 기능은 Phase 4에서 추가됩니다.",
                    )),
                );
                ui.add_space(10.0);
                pill_tag(ui, &format!("v{APP_VERSION}"), accent, egui::Color32::WHITE);
            }
            AppPage::PairDevice => {
                status_banner(
                    ui,
                    TwoUiIcon::QrCode,
                    accent,
                    tr(
                        korean,
                        "Wireless pairing shell ready",
                        "무선 페어링 셸 준비 완료",
                    ),
                    Some(tr(
                        korean,
                        "mDNS discovery and QR pairing arrive in Phase 4.",
                        "mDNS 탐색 및 QR 페어링 기능은 Phase 4에서 추가됩니다.",
                    )),
                );
            }
            AppPage::Downloads => {
                self.render_downloads_preview(ui, p, accent, korean);
            }
            AppPage::Flash => {
                self.render_flash_preview(ui, accent, korean);
            }
            AppPage::Settings => {
                self.render_settings_preview(ui, korean);
            }
        }
    }

    fn render_downloads_preview(
        &mut self,
        ui: &mut Ui,
        p: &TwoUiPalette,
        accent: egui::Color32,
        korean: bool,
    ) {
        status_banner(
            ui,
            TwoUiIcon::Download,
            accent,
            tr(
                korean,
                "Download manager ready",
                "다운로드 관리자 준비 완료",
            ),
            None,
        );
        ui.add_space(12.0);
        let demo_segments = [
            SegmentProgress {
                start: 0,
                downloaded: 320,
                end: 500,
                active: true,
            },
            SegmentProgress {
                start: 500,
                downloaded: 220,
                end: 1000,
                active: true,
            },
        ];
        render_segmented_progress_bar(ui, &demo_segments, 1000, true, p);
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if ui
                .add(TwoUiButton::outline(tr(
                    korean,
                    "Show toast",
                    "토스트 표시",
                )))
                .clicked()
            {
                self.toast.show_message(
                    ui.ctx(),
                    tr(korean, "Shell toast ready", "토스트 준비 완료"),
                    2.0,
                );
            }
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
        });
    }

    fn render_flash_preview(&mut self, ui: &mut Ui, accent: egui::Color32, korean: bool) {
        status_banner(
            ui,
            TwoUiIcon::LightningOutline,
            accent,
            tr(korean, "Safe flash shell ready", "안전 플래시 셸 준비 완료"),
            Some(tr(
                korean,
                "Slot pickers and safety dialogs arrive in Phase 4.",
                "슬롯 선택기 및 안전 대화상자는 Phase 4에서 추가됩니다.",
            )),
        );
        ui.add_space(10.0);
        let label = tr(korean, "Preview lock veil", "잠금 오버레이 미리보기");
        if ui.add(TwoUiButton::outline(label)).clicked() {
            self.locked = !self.locked;
        }
    }

    fn render_settings_preview(&mut self, ui: &mut Ui, korean: bool) {
        match self.settings_sub_page {
            SettingsSubPage::Root => {
                let prev_follow = self.config.follow_system;
                let prev_dark = self.config.dark_mode;
                CardSection::new().show(ui, |ui| {
                    ui.add(SwitchItem::new(
                        &mut self.config.follow_system,
                        tr(korean, "Follow system theme", "시스템 테마 따르기"),
                    ));
                    ui.add_enabled(
                        !self.config.follow_system,
                        SwitchItem::new(
                            &mut self.config.dark_mode,
                            tr(korean, "Dark mode", "다크 모드"),
                        ),
                    );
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
                    "Advanced options will be wired in Task 21.",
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
                    "Open source attribution page will be populated in Task 21.",
                    "오픈소스 라이선스 고지 내용은 Task 21에서 채워집니다.",
                ));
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

        let korean = self.config.is_korean();
        let entries = self.build_drawer_entries(korean);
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
        let title = if current_page == AppPage::Settings {
            settings_subpage_title(self.settings_sub_page, korean)
        } else {
            page_title(current_page, korean)
        };
        let nav_button = if is_settings_sub {
            ScaffoldNavButton::Back
        } else {
            ScaffoldNavButton::DrawerMenu
        };

        let mut nav_clicked = false;
        let panel_frame = Frame::NONE.fill(theme.palette.round_and_bg);
        egui::CentralPanel::default()
            .frame(panel_frame)
            .show(ui, |ui| {
                nav_clicked = self.show_scaffold(ui, current_page, title, nav_button);
            });

        if nav_clicked {
            self.handle_nav_click(is_settings_sub);
        }

        if self.locked {
            let drawer_rect = Rect::from_min_max(
                before_drawer.min,
                egui::pos2(after_drawer.left(), before_drawer.bottom()),
            );
            paint_locked_veil(
                ui.ctx(),
                Id::unique("asgard_lock_veil"),
                drawer_rect,
                CornerRadius::same(RADIUS_CAPSULE),
                theme.palette.backdrop.gamma_multiply(0.35),
            );
            if ui.ctx().input(|i| i.key_pressed(egui::Key::Escape)) {
                self.locked = false;
            }
        }

        let _ = self.snackbar.render(ui.ctx(), ui.ctx().content_rect());
        self.toast.ui(ui);
    }
}

impl AsgardApp {
    fn show_scaffold(
        &mut self,
        ui: &mut Ui,
        current_page: AppPage,
        title: &str,
        nav_button: ScaffoldNavButton,
    ) -> bool {
        TwoUiScaffold::new("asgard_scaffold", title)
            .nav_button(nav_button)
            .window_controls(true)
            .show(
                ui,
                |_toolbar_ui| {},
                |ui| {
                    self.render_page_body(ui, current_page);
                    ui.add_space(28.0);
                },
            )
            .nav_clicked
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
