//! Onboarding Workspace setup and Ready completion screens.

use std::path::Path;

use asgard_core::ConnectedSamsungDevice;
use egui::{
    Align, ColorImage, Id, Layout, Margin, RichText, TextureHandle, TextureOptions, Ui, vec2,
};
use egui_twoui::prelude::*;

use super::widgets::onboarding_primary_button;
use crate::i18n::{t, tf};
use crate::motion::{OnboardingStep, ambient_card_fill};
use crate::shell::AsgardApp;
use crate::widgets::TwoUiScrollArea;

const ICON_PNG: &[u8] = include_bytes!("../../../../../assets/asgard_icon.png");

fn load_emblem_texture(ctx: &egui::Context) -> Option<TextureHandle> {
    let key = Id::unique("asgard_onboarding_emblem_tex");
    if let Some(tex) = ctx.data(|d| d.get_temp::<TextureHandle>(key)) {
        return Some(tex);
    }
    let img = image::load_from_memory(ICON_PNG).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    let color = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], img.as_raw());
    let tex = ctx.load_texture("asgard_onb_emblem", color, TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(key, tex.clone()));
    Some(tex)
}

impl AsgardApp {
    pub(super) fn render_onboarding_workspace(&mut self, ui: &mut Ui, dark: bool) {
        let locale = self.config.locale();
        let p = theme_from_ui(ui).palette;

        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new(t(locale, "onboarding.workspace.title"))
                    .font(font_id(ui, 30.0, TwoUiFontWeight::Display))
                    .color(p.text_primary),
            );
            ui.add_space(6.0);
            ui.label(
                RichText::new(t(locale, "onboarding.workspace.subtitle"))
                    .font(font_id(ui, 14.5, TwoUiFontWeight::Regular))
                    .color(p.text_muted),
            );
        });
        ui.add_space(22.0);

        let mut pick_folder = false;
        let region_summary = self
            .config
            .default_region_csc
            .as_deref()
            .and_then(|code| self.csc_db.find_exact(code).map(|c| c.region_label()))
            .unwrap_or_else(|| t(locale, "onboarding.workspace.region_ask").to_owned());

        CardSection::new()
            .fill(ambient_card_fill(p.surface))
            .inner_margin(Margin::symmetric(0, 6))
            .show(ui, |ui| {
                let row = CardItem::new(t(locale, "onboarding.workspace.folder"))
                    .summary(&self.config.output_dir)
                    .trailing_text(t(locale, "onboarding.workspace.change_folder"));
                if ui.add(row).clicked() {
                    pick_folder = true;
                }
                SwitchItem::new(
                    &mut self.config.extract_to_folder,
                    t(locale, "settings.extract_to_folder"),
                )
                .top_divider(true)
                .show(ui);
                let reg_item = CardItem::new(t(locale, "onboarding.workspace.region"))
                    .summary(&region_summary)
                    .chevron()
                    .top_divider(true);
                if ui.add(reg_item).clicked() {
                    self.onboarding.region_picker_open = !self.onboarding.region_picker_open;
                }
            });

        if pick_folder {
            let mut dlg = rfd::FileDialog::new();
            let cur = Path::new(&self.config.output_dir);
            if cur.exists() {
                dlg = dlg.set_directory(cur);
            }
            if let Some(dir) = dlg.pick_folder() {
                self.config.output_dir = dir.to_string_lossy().into_owned();
            }
        }

        if self.onboarding.region_picker_open {
            ui.add_space(10.0);
            self.render_onboarding_region_picker(ui, locale, &p);
        }

        ui.add_space(26.0);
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
                    "asgard_onb_workspace_next",
                    t(locale, "onboarding.next"),
                    true,
                    dark,
                );
            });
        });

        if back {
            self.onboarding.step = OnboardingStep::Appearance;
        } else if next {
            self.onboarding.region_picker_open = false;
            self.onboarding.step = OnboardingStep::Ready;
        }
    }

    fn render_onboarding_region_picker(
        &mut self,
        ui: &mut Ui,
        locale: crate::i18n::Locale,
        p: &TwoUiPalette,
    ) {
        let mut chosen: Option<Option<String>> = None;
        CardSection::new()
            .fill(ambient_card_fill(p.surface))
            .inner_margin(Margin::symmetric(16, 12))
            .show(ui, |ui| {
                let _ = TwoUiSearchBar::new(&mut self.onboarding.region_query)
                    .hint(t(locale, "common.search"))
                    .show(ui);
                ui.add_space(8.0);
                let ordered = self.csc_db.search(&self.onboarding.region_query);
                TwoUiScrollArea::vertical("asgard_onb_region_scroll")
                    .max_height(180.0)
                    .fade_color(ambient_card_fill(p.surface))
                    .show(ui, |ui| {
                        let ask = CardItem::new(t(locale, "onboarding.workspace.region_ask"));
                        if ui.add(ask).clicked() {
                            chosen = Some(None);
                        }
                        for item in ordered.iter().take(60) {
                            let row = CardItem::new(item.region_label()).top_divider(true);
                            if ui.add(row).clicked() {
                                chosen = Some(Some(item.code.clone()));
                            }
                        }
                    });
            });
        if let Some(sel) = chosen {
            self.config.default_region_csc = sel;
            self.onboarding.region_picker_open = false;
        }
    }

    pub(super) fn render_onboarding_ready(
        &mut self,
        ui: &mut Ui,
        connected_devices: &[ConnectedSamsungDevice],
        dark: bool,
    ) {
        let locale = self.config.locale();
        let p = theme_from_ui(ui).palette;

        ui.vertical_centered(|ui| {
            if let Some(tex) = load_emblem_texture(ui.ctx()) {
                let (rect, _) = ui.allocate_exact_size(vec2(88.0, 88.0), egui::Sense::hover());
                ui.painter().image(
                    tex.id(),
                    rect,
                    egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
                ui.add_space(18.0);
            }
            ui.label(
                RichText::new(t(locale, "onboarding.ready.title"))
                    .font(font_id(ui, 34.0, TwoUiFontWeight::Display))
                    .color(p.text_primary),
            );
            ui.add_space(8.0);
            ui.label(
                RichText::new(t(locale, "onboarding.ready.subtitle"))
                    .font(font_id(ui, 15.0, TwoUiFontWeight::Regular))
                    .color(p.text_muted),
            );
            if let Some(dev) = connected_devices.first() {
                ui.add_space(18.0);
                let msg = tf(
                    locale,
                    "onboarding.ready.device_detected",
                    &[("device", dev.display_title())],
                );
                CardSection::new()
                    .fill(ambient_card_fill(p.surface))
                    .corner_radius(255)
                    .inner_margin(Margin::symmetric(18, 10))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(msg)
                                .font(font_id(ui, 13.5, TwoUiFontWeight::SemiBold))
                                .color(p.primary_high),
                        );
                    });
            }
            ui.add_space(34.0);
            let start = onboarding_primary_button(
                ui,
                "asgard_onb_ready_start",
                t(locale, "onboarding.start"),
                true,
                dark,
            );
            if start {
                self.config.onboarding_completed = true;
            }
        });
    }
}
