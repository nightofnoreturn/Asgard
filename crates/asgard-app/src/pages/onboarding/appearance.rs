//! Onboarding Appearance screen with 3 interactive miniature theme preview cards.

use egui::{
    Align, Color32, CornerRadius, Id, Layout, Rect, RichText, Sense, Shape, Stroke, StrokeKind, Ui,
    pos2, vec2,
};
use egui_twoui::prelude::*;

use super::widgets::onboarding_primary_button;
use crate::i18n::t;
use crate::motion::OnboardingStep;
use crate::shell::AsgardApp;
use crate::theme::sync_theme;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ThemeChoice {
    Light,
    Dark,
    System,
}

fn paint_mini_ui_half(ui: &Ui, rect: Rect, is_dark: bool, clip_pts: Option<&[egui::Pos2]>) {
    let bg = if is_dark {
        Color32::from_rgb(0x0E, 0x0F, 0x14)
    } else {
        Color32::from_rgb(0xF3, 0xF4, 0xF8)
    };
    let card = if is_dark {
        Color32::from_rgb(0x1E, 0x20, 0x28)
    } else {
        Color32::from_rgb(0xFF, 0xFF, 0xFF)
    };
    let accent = if is_dark {
        Color32::from_rgb(0x3E, 0x91, 0xFF)
    } else {
        Color32::from_rgb(0x00, 0x72, 0xDE)
    };
    let painter = ui.painter();
    if let Some(pts) = clip_pts {
        painter.add(Shape::convex_polygon(pts.to_vec(), bg, Stroke::NONE));
    } else {
        painter.rect_filled(rect, CornerRadius::same(16), bg);
    }
    let orb_col = accent.gamma_multiply(if is_dark { 0.30 } else { 0.22 });
    painter.circle_filled(pos2(rect.right() - 18.0, rect.top() + 18.0), 34.0, orb_col);
    let side = Rect::from_min_max(
        pos2(rect.left() + 10.0, rect.top() + 12.0),
        pos2(rect.left() + 42.0, rect.bottom() - 12.0),
    );
    let top_card = Rect::from_min_max(
        pos2(rect.left() + 50.0, rect.top() + 26.0),
        pos2(rect.right() - 10.0, rect.top() + 58.0),
    );
    let bot_card = Rect::from_min_max(
        pos2(rect.left() + 50.0, rect.top() + 66.0),
        pos2(rect.right() - 10.0, rect.bottom() - 12.0),
    );
    if clip_pts.is_none() {
        painter.rect_filled(side, CornerRadius::same(8), card);
        painter.rect_filled(top_card, CornerRadius::same(8), card);
        painter.rect_filled(bot_card, CornerRadius::same(8), card);
        painter.circle_filled(
            pos2(top_card.left() + 14.0, top_card.center().y),
            5.0,
            accent,
        );
    }
}

fn render_theme_card(
    ui: &mut Ui,
    choice: ThemeChoice,
    label: &str,
    selected: bool,
    idx: usize,
    p: &TwoUiPalette,
) -> bool {
    let spring = animate_spring(
        ui,
        Id::unique(("asgard_onb_theme_spring", idx)),
        if selected { 1.0 } else { 0.0 },
        SpringConfig::STIFF,
    );
    let base_size = vec2(176.0, 146.0);
    let (slot, resp) =
        ui.allocate_exact_size(vec2(base_size.x, base_size.y + 30.0), Sense::click());
    let resp = apply_interactive_cursor(resp, true);
    let scale = 1.0 + spring * 0.035;
    let card_size = base_size * scale;
    let preview_rect = Rect::from_center_size(
        pos2(slot.center().x, slot.top() + base_size.y * 0.5),
        card_size,
    );
    let r = CornerRadius::same(16);

    if ui.is_rect_visible(preview_rect) {
        match choice {
            ThemeChoice::Light => paint_mini_ui_half(ui, preview_rect, false, None),
            ThemeChoice::Dark => paint_mini_ui_half(ui, preview_rect, true, None),
            ThemeChoice::System => {
                paint_mini_ui_half(ui, preview_rect, false, None);
                let tri = [
                    preview_rect.right_top(),
                    preview_rect.right_bottom(),
                    preview_rect.left_bottom(),
                ];
                paint_mini_ui_half(ui, preview_rect, true, Some(&tri));
                let card_m = Rect::from_center_size(preview_rect.center(), vec2(84.0, 46.0));
                ui.painter().rect_filled(
                    card_m,
                    CornerRadius::same(10),
                    p.surface.gamma_multiply(0.92),
                );
            }
        }
        if resp.hovered() && !selected {
            ui.painter().rect_filled(preview_rect, r, p.hover_overlay);
        }
        let stroke = if selected {
            Stroke::new(2.2, p.primary)
        } else {
            Stroke::new(1.0, p.floating_stroke)
        };
        ui.painter()
            .rect_stroke(preview_rect, r, stroke, StrokeKind::Inside);

        let badge_col = if selected { p.primary } else { p.text_muted };
        let fg = if selected {
            p.text_primary
        } else {
            p.text_secondary
        };
        let g = ui.painter().layout_no_wrap(
            label.to_owned(),
            font_id(ui, 14.5, TwoUiFontWeight::SemiBold),
            fg,
        );
        let y_lbl = slot.bottom() - 22.0;
        let dot_x = slot.center().x - g.size().x * 0.5 - 10.0;
        if selected {
            ui.painter()
                .circle_filled(pos2(dot_x, y_lbl + 8.0), 4.0, badge_col);
        }
        let text_x = slot.center().x - g.size().x * 0.5 + if selected { 4.0 } else { 0.0 };
        ui.painter().galley(pos2(text_x, y_lbl), g, fg);
    }
    resp.clicked()
}

impl AsgardApp {
    pub(super) fn render_onboarding_appearance(&mut self, ui: &mut Ui, dark: bool) {
        let locale = self.config.locale();
        let p = theme_from_ui(ui).palette;

        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new(t(locale, "onboarding.appearance.title"))
                    .font(font_id(ui, 30.0, TwoUiFontWeight::Display))
                    .color(p.text_primary),
            );
            ui.add_space(6.0);
            ui.label(
                RichText::new(t(locale, "onboarding.appearance.subtitle"))
                    .font(font_id(ui, 14.5, TwoUiFontWeight::Regular))
                    .color(p.text_muted),
            );
        });
        ui.add_space(32.0);

        let active = if self.config.follow_system {
            ThemeChoice::System
        } else if self.config.dark_mode {
            ThemeChoice::Dark
        } else {
            ThemeChoice::Light
        };
        let mut chosen = None;
        ui.horizontal(|ui| {
            let total_w = 176.0 * 3.0 + 18.0 * 2.0;
            let pad = ((ui.available_width() - total_w) * 0.5).max(0.0);
            if pad > 0.5 {
                ui.add_space(pad);
            }
            ui.spacing_mut().item_spacing.x = 18.0;
            if render_theme_card(
                ui,
                ThemeChoice::Light,
                t(locale, "settings.theme.light"),
                active == ThemeChoice::Light,
                0,
                &p,
            ) {
                chosen = Some(ThemeChoice::Light);
            }
            if render_theme_card(
                ui,
                ThemeChoice::Dark,
                t(locale, "settings.theme.dark"),
                active == ThemeChoice::Dark,
                1,
                &p,
            ) {
                chosen = Some(ThemeChoice::Dark);
            }
            if render_theme_card(
                ui,
                ThemeChoice::System,
                t(locale, "settings.theme.system"),
                active == ThemeChoice::System,
                2,
                &p,
            ) {
                chosen = Some(ThemeChoice::System);
            }
        });
        if let Some(choice) = chosen {
            match choice {
                ThemeChoice::Light => {
                    self.config.follow_system = false;
                    self.config.dark_mode = false;
                }
                ThemeChoice::Dark => {
                    self.config.follow_system = false;
                    self.config.dark_mode = true;
                }
                ThemeChoice::System => {
                    self.config.follow_system = true;
                    if let Some(os) = detect_system_mode(ui.ctx(), true) {
                        self.config.dark_mode = os.is_dark();
                    }
                }
            }
            sync_theme(ui.ctx(), &self.config);
        }

        ui.add_space(36.0);
        let mut back = false;
        let mut next = false;
        ui.horizontal(|ui| {
            if ui
                .add(TwoUiButton::outline(t(locale, "common.back")).min_size(vec2(116.0, 48.0)))
                .clicked()
            {
                back = true;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                next = onboarding_primary_button(
                    ui,
                    "asgard_onb_appearance_next",
                    t(locale, "onboarding.next"),
                    true,
                    dark,
                );
            });
        });

        if back {
            self.onboarding.step = OnboardingStep::TermsOfService;
        } else if next {
            self.onboarding.step = OnboardingStep::Workspace;
        }
    }
}
