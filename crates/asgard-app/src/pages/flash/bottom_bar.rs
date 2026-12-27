//! Floating Flash/Options bottom bar, 7-tap unlock gesture, and preflight launch trigger.

use std::sync::Arc;
use std::time::Instant;

use asgard_core::{DownloadModeSnapshot, FlashSafetyIssue, validate_flash_preflight};
use egui::{CornerRadius, Id, Rect, Sense, Ui, vec2};
use egui_twoui::prelude::*;
use egui_twoui::tokens::dimens;

use crate::i18n::{Locale, t, tp};
use crate::motion::FlashLaunchSignal;
use crate::shell::AsgardApp;
use crate::tasks::spawn_flash_execution;

impl AsgardApp {
    /// Renders the floating Flash/Options tab capsule and primary Flash launch button.
    pub fn render_flash_bottom_bar(
        &mut self,
        ui: &mut Ui,
        flash_flashing: bool,
        flash_verifying_md5: bool,
        flash_device_info: Option<&DownloadModeSnapshot>,
    ) {
        let theme = theme_from_ui(ui);
        let can_start = !flash_flashing
            && !flash_verifying_md5
            && (self.flash.options.device_info_only || !self.flash.slots.is_empty());

        let mut tab_draft = if self.flash.options_unlocked {
            self.flash.tab_idx
        } else {
            0
        };
        let mut start_clicked = false;
        let mut options_tapped = false;
        let mut launch_signal = FlashLaunchSignal::default();

        let locale = self.config.locale();
        show_bottom_floating_bar(ui, 16.0, Id::unique("asgard_flash_bottom_bar"), |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.add_enabled_ui(!flash_flashing, |ui| {
                    ui.allocate_ui(vec2(220.0, 64.0), |ui| {
                        let items = [
                            BottomNavItem::new(t(locale, "nav.flash"))
                                .icon(TwoUiIcon::LightningOutline),
                            BottomNavItem::new(t(locale, "nav.options"))
                                .icon(TwoUiIcon::SettingsOutline),
                        ];
                        MainTabBar::new("asgard_flash_main_tabs", &items, &mut tab_draft).show(ui);
                    });
                });
                if !flash_flashing && !self.flash.options_unlocked && tab_draft == 1 {
                    options_tapped = true;
                }
                (launch_signal, start_clicked) = render_flash_launch_button(
                    ui,
                    locale,
                    can_start,
                    self.flash.options.device_info_only,
                    &theme,
                );
            });
        });
        self.motion.flash_launch_signal = launch_signal;

        if !flash_flashing {
            if options_tapped {
                self.handle_options_tap(ui.ctx());
            } else if self.flash.options_unlocked {
                self.flash.tab_idx = tab_draft;
            }
        } else {
            self.flash.tab_idx = 0;
        }

        if start_clicked {
            self.trigger_flash_start(ui.ctx(), flash_device_info);
        }
    }

    fn handle_options_tap(&mut self, ctx: &egui::Context) {
        self.flash.tab_idx = 0;
        self.flash.options_tap_count = self.flash.options_tap_count.saturating_add(1);
        if self.flash.options_tap_count < 7 {
            let rem = u64::from(7 - self.flash.options_tap_count);
            let msg = tp(self.config.locale(), "flash.debug.taps_remaining", rem, &[]);
            self.toast.show_message(ctx, msg, 2.2);
        } else {
            self.flash.options_tap_count = 0;
            self.flash.options_unlock_dialog_open = true;
        }
    }

    fn trigger_flash_start(
        &mut self,
        ctx: &egui::Context,
        flash_device_info: Option<&DownloadModeSnapshot>,
    ) {
        if self.flash.options.device_info_only {
            spawn_flash_execution(
                &self.rt,
                Arc::clone(&self.shared),
                ctx.clone(),
                self.flash.slots.clone(),
                self.flash.options,
            );
            return;
        }
        let preflight = validate_flash_preflight(&self.flash.slots, flash_device_info);
        if let Some(FlashSafetyIssue::Blocked(msg)) = preflight
            .iter()
            .find(|i| matches!(i, FlashSafetyIssue::Blocked(_)))
        {
            self.flash.preflight_dialog_msg = msg.clone();
            self.flash.preflight_dialog_open = true;
            return;
        }
        for issue in &preflight {
            if let FlashSafetyIssue::Warning(msg) = issue {
                self.toast.show_message(ctx, msg.clone(), 3.0);
            }
        }
        self.flash.confirm_is_wipe = self.flash.slots.will_wipe_data();
        self.flash.confirm_opened_at = Instant::now();
        self.flash.confirm_dialog_open = true;
    }
}

fn render_flash_launch_button(
    ui: &mut Ui,
    locale: Locale,
    can_start: bool,
    device_info_only: bool,
    theme: &TwoUiTheme,
) -> (FlashLaunchSignal, bool) {
    let sense = if can_start {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(64.0, 64.0), sense);
    let signal = FlashLaunchSignal {
        hovered: can_start && resp.hovered(),
        pressed: can_start && resp.is_pointer_button_down_on(),
    };
    if ui.is_rect_visible(rect) {
        paint_floating_capsule(
            ui,
            rect,
            CornerRadius::same(dimens::CAPSULE_CORNER_RADIUS),
            theme.mode.is_dark(),
            &theme.palette,
        );
        let inner = rect.shrink(6.0);
        if can_start {
            if resp.is_pointer_button_down_on() {
                ui.painter().circle_filled(
                    inner.center(),
                    inner.width() * 0.5,
                    theme.palette.press_overlay,
                );
            } else if resp.hovered() {
                ui.painter().circle_filled(
                    inner.center(),
                    inner.width() * 0.5,
                    theme.palette.hover_overlay,
                );
            }
        }
        let tint = if can_start {
            if resp.hovered() {
                theme.palette.primary_high
            } else {
                theme.palette.text_primary
            }
        } else {
            theme.palette.text_disabled
        };
        TwoUiIcon::Lightning.paint(
            ui,
            Rect::from_center_size(inner.center(), vec2(22.0, 22.0)),
            tint,
        );
    }
    let tip = if device_info_only {
        t(locale, "flash.tooltip.read_device_info")
    } else {
        t(locale, "nav.flash")
    };
    (signal, can_start && resp.on_hover_text(tip).clicked())
}
