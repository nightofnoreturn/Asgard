//! Device render splash card, update status slot, and quick-action buttons.

use std::sync::Arc;

use asgard_core::{ConnectedSamsungDevice, GalaxyDevice, render_cache_key};
use egui::{Color32, CornerRadius, Margin, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2};
use egui_twoui::prelude::*;

use crate::i18n::{Locale, t};
use crate::shell::AsgardApp;
use crate::state::{AppPage, BrowseStep, DeviceRenderState, DeviceUpdateState};
use crate::tasks::{DeviceUpdateRequest, spawn_check_device_update, spawn_fetch_device_render};

enum SplashHeroState {
    Texture(egui::TextureHandle),
    Loading,
    Fallback,
}

fn short_build_tail(build: &str) -> &str {
    let trimmed = build.trim();
    let start = trimmed.len().saturating_sub(4);
    if trimmed.is_char_boundary(start) {
        &trimmed[start..]
    } else {
        trimmed
    }
}

fn target_galaxy_device(
    dev: &ConnectedSamsungDevice,
    catalog_dev: Option<&GalaxyDevice>,
) -> GalaxyDevice {
    catalog_dev.cloned().unwrap_or_else(|| GalaxyDevice {
        marketing_name: dev.display_title().to_owned(),
        device: dev.codename.clone().unwrap_or_default(),
        model: dev.model.clone(),
    })
}

fn paint_official_render_hero(ui: &mut Ui, texture: &egui::TextureHandle) {
    let (outer, _) = ui.allocate_exact_size(egui::vec2(204.0, 204.0), Sense::hover());
    if !ui.is_rect_visible(outer) {
        return;
    }
    let tex_sz = texture.resolution_vec2();
    let draw_size = if tex_sz.x > 0.0 && tex_sz.y > 0.0 {
        let scale = (outer.width() / tex_sz.x).min(outer.height() / tex_sz.y);
        tex_sz * scale
    } else {
        egui::vec2(180.0, 180.0)
    };
    let draw_rect = Rect::from_center_size(outer.center(), draw_size);
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    ui.painter()
        .image(texture.id(), draw_rect, uv, Color32::WHITE);
}

fn paint_loading_splash_hero(ui: &mut Ui) {
    let (outer, _) = ui.allocate_exact_size(egui::vec2(204.0, 204.0), Sense::hover());
    let spinner_rect = Rect::from_center_size(outer.center(), egui::vec2(36.0, 36.0));
    ui.put(
        spinner_rect,
        TwoUiSpinner::indeterminate(SpinnerSize::Medium),
    );
}

fn paint_fallback_device_hero(ui: &mut Ui, theme: &TwoUiTheme, build_tail: Option<&str>) {
    let p = &theme.palette;
    let (outer, _) = ui.allocate_exact_size(egui::vec2(132.0, 204.0), Sense::hover());
    if !ui.is_rect_visible(outer) {
        return;
    }
    let painter = ui.painter();
    let chassis = Rect::from_center_size(outer.center(), egui::vec2(110.0, 192.0));
    let frame_col = if theme.mode.is_dark() {
        Color32::from_rgb(0x28, 0x2B, 0x34)
    } else {
        Color32::from_rgb(0x2E, 0x32, 0x3C)
    };
    painter.rect_filled(chassis, CornerRadius::same(22), frame_col);
    painter.rect_stroke(
        chassis,
        CornerRadius::same(22),
        Stroke::new(1.5, p.outline),
        StrokeKind::Inside,
    );

    let vol_rect = Rect::from_min_size(
        pos2(chassis.right() - 0.5, chassis.top() + 42.0),
        egui::vec2(2.5, 32.0),
    );
    let pwr_rect = Rect::from_min_size(
        pos2(chassis.right() - 0.5, chassis.top() + 84.0),
        egui::vec2(2.5, 16.0),
    );
    painter.rect_filled(vol_rect, CornerRadius::same(1), p.outline);
    painter.rect_filled(pwr_rect, CornerRadius::same(1), p.outline);

    let screen = chassis.shrink(5.0);
    painter.rect_filled(
        screen,
        CornerRadius::same(18),
        Color32::from_rgb(0x0D, 0x10, 0x18),
    );
    painter.circle_filled(
        pos2(screen.center().x, screen.top() + 9.0),
        2.4,
        Color32::from_rgb(0x24, 0x28, 0x33),
    );
    let icon_rect = Rect::from_center_size(
        pos2(screen.center().x, screen.center().y - 6.0),
        egui::vec2(26.0, 26.0),
    );
    TwoUiIcon::DeviceOutline.paint(ui, icon_rect, Color32::WHITE.gamma_multiply(0.92));

    if let Some(tail) = build_tail.filter(|s| !s.is_empty()) {
        let fg = Color32::WHITE.gamma_multiply(0.82);
        let g = painter.layout_no_wrap(
            tail.to_owned(),
            font_id(ui, 11.0, TwoUiFontWeight::SemiBold),
            fg,
        );
        painter.galley(
            pos2(screen.center().x - g.size().x * 0.5, screen.bottom() - 32.0),
            g,
            fg,
        );
    }
    let bar = Rect::from_center_size(
        pos2(screen.center().x, screen.bottom() - 8.0),
        egui::vec2(34.0, 3.0),
    );
    painter.rect_filled(
        bar,
        CornerRadius::same(2),
        Color32::WHITE.gamma_multiply(0.45),
    );
}

fn paint_update_status_slot(ui: &mut Ui, locale: Locale, update_state: &DeviceUpdateState) {
    let p = &theme_from_ui(ui).palette;
    let status_w = ui.available_width().max(120.0);
    let (slot_rect, slot_resp) = ui.allocate_exact_size(egui::vec2(status_w, 42.0), Sense::hover());
    if !ui.is_rect_visible(slot_rect) || update_state.loading || !update_state.checked {
        return;
    }
    let wrap_w = (status_w - 8.0).max(80.0);
    if update_state.update_available {
        let g1 = ui.painter().layout(
            t(locale, "device.update_available").to_owned(),
            font_id(ui, 14.5, TwoUiFontWeight::SemiBold),
            p.text_primary,
            wrap_w,
        );
        let g2 = update_state.latest_build.as_ref().map(|latest| {
            ui.painter().layout(
                latest.clone(),
                font_id(ui, 12.5, TwoUiFontWeight::Regular),
                p.text_muted,
                wrap_w,
            )
        });
        let total_h = g1.size().y + g2.as_ref().map_or(0.0, |g| 2.0 + g.size().y);
        let top_y = slot_rect.center().y - total_h * 0.5;
        let g1_h = g1.size().y;
        ui.painter().galley(
            pos2(slot_rect.center().x - g1.size().x * 0.5, top_y),
            g1,
            p.text_primary,
        );
        if let Some(g2) = g2 {
            ui.painter().galley(
                pos2(slot_rect.center().x - g2.size().x * 0.5, top_y + g1_h + 2.0),
                g2,
                p.text_muted,
            );
        }
        return;
    }
    if let Some(ref err) = update_state.error {
        let g = ui.painter().layout(
            t(locale, "device.check_failed").to_owned(),
            font_id(ui, 14.0, TwoUiFontWeight::Medium),
            p.text_muted,
            wrap_w,
        );
        ui.painter().galley(
            pos2(
                slot_rect.center().x - g.size().x * 0.5,
                slot_rect.center().y - g.size().y * 0.5,
            ),
            g,
            p.text_muted,
        );
        let _ = slot_resp.on_hover_text(err);
        return;
    }
    let g = ui.painter().layout(
        t(locale, "device.up_to_date").to_owned(),
        font_id(ui, 14.0, TwoUiFontWeight::Medium),
        p.text_secondary,
        wrap_w,
    );
    ui.painter().galley(
        pos2(
            slot_rect.center().x - g.size().x * 0.5,
            slot_rect.center().y - g.size().y * 0.5,
        ),
        g,
        p.text_secondary,
    );
}

impl AsgardApp {
    fn resolve_splash_hero_state(
        &mut self,
        ctx: &egui::Context,
        model: &str,
        color_code: Option<&str>,
    ) -> SplashHeroState {
        let render_key = render_cache_key(model, color_code);
        if let Some(tex) = self.connected.render_textures.get(&render_key) {
            return SplashHeroState::Texture(tex.clone());
        }
        if render_key.is_empty() {
            return SplashHeroState::Fallback;
        }

        let mut needs_spawn = false;
        let mut ready_pixels = None;
        let mut is_loading = false;
        if let Ok(mut guard) = self.shared.lock() {
            match guard.device_renders.get_mut(&render_key) {
                None => {
                    needs_spawn = true;
                    is_loading = true;
                }
                Some(DeviceRenderState::Loading) => is_loading = true,
                Some(DeviceRenderState::Uploaded | DeviceRenderState::Unavailable) => {}
                Some(slot @ DeviceRenderState::Ready { .. }) => {
                    if let DeviceRenderState::Ready {
                        width,
                        height,
                        rgba,
                    } = std::mem::replace(slot, DeviceRenderState::Uploaded)
                    {
                        ready_pixels = Some((width, height, rgba));
                    }
                }
            }
        }
        if needs_spawn {
            spawn_fetch_device_render(
                &self.rt,
                Arc::clone(&self.shared),
                ctx.clone(),
                model.to_owned(),
                color_code.map(str::to_owned),
            );
        }
        if let Some((width, height, rgba)) = ready_pixels {
            let img =
                egui::ColorImage::from_rgba_unmultiplied([width as usize, height as usize], &rgba);
            let tex = ctx.load_texture(
                format!("asgard_render_{render_key}"),
                img,
                egui::TextureOptions::LINEAR,
            );
            self.connected
                .render_textures
                .insert(render_key, tex.clone());
            return SplashHeroState::Texture(tex);
        }
        if is_loading {
            SplashHeroState::Loading
        } else {
            SplashHeroState::Fallback
        }
    }

    pub(super) fn render_device_splash_pane(
        &mut self,
        ui: &mut Ui,
        dev: &ConnectedSamsungDevice,
        catalog_dev: Option<&GalaxyDevice>,
        update_state: &DeviceUpdateState,
    ) {
        let theme = theme_from_ui(ui);
        let p = &theme.palette;
        let build_tail = dev.firmware_build.as_deref().map(short_build_tail);
        let hero_state =
            self.resolve_splash_hero_state(ui.ctx(), &dev.model, dev.color_code.as_deref());
        if matches!(hero_state, SplashHeroState::Loading) {
            ui.ctx().request_repaint();
        }
        let heading = catalog_dev
            .map(|c| c.marketing_name.as_str())
            .unwrap_or_else(|| dev.display_title());

        CardSection::new()
            .inner_margin(Margin::symmetric(20, 22))
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    match &hero_state {
                        SplashHeroState::Texture(tex) => paint_official_render_hero(ui, tex),
                        SplashHeroState::Loading => paint_loading_splash_hero(ui),
                        SplashHeroState::Fallback => {
                            paint_fallback_device_hero(ui, &theme, build_tail);
                        }
                    }
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new(heading)
                            .font(font_id(ui, 17.5, TwoUiFontWeight::SemiBold))
                            .color(p.text_primary),
                    );
                    if !heading.eq_ignore_ascii_case(&dev.model) {
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new(&dev.model)
                                .font(font_id(ui, 13.5, TwoUiFontWeight::Medium))
                                .color(p.text_muted),
                        );
                    }
                    if let Some(serial) = dev.effective_serial() {
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new(serial)
                                .font(font_id(ui, 12.5, TwoUiFontWeight::Regular))
                                .color(p.text_muted),
                        );
                    }
                });
            });

        let locale = self.config.locale();
        if dev.is_download_mode() {
            ui.add_space(10.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new(t(locale, "conn.download_mode"))
                        .font(font_id(ui, 13.5, TwoUiFontWeight::Medium))
                        .color(p.text_muted),
                );
            });
            return;
        }

        ui.add_space(8.0);
        paint_update_status_slot(ui, locale, update_state);
        ui.add_space(6.0);
        self.render_splash_actions(ui, dev, catalog_dev, update_state);
    }

    fn render_splash_actions(
        &mut self,
        ui: &mut Ui,
        dev: &ConnectedSamsungDevice,
        catalog_dev: Option<&GalaxyDevice>,
        update_state: &DeviceUpdateState,
    ) {
        let show_update_now =
            update_state.checked && update_state.update_available && !update_state.loading;
        let mut open_update_now = false;
        let mut run_check_update = false;
        let mut open_history = false;

        let locale = self.config.locale();
        ui.vertical_centered(|ui| {
            if show_update_now {
                if ui
                    .add(TwoUiButton::contained_primary(t(
                        locale,
                        "device.update_now",
                    )))
                    .clicked()
                {
                    open_update_now = true;
                }
            } else {
                let btn = TwoUiButton::contained_primary(t(locale, "device.check_update"))
                    .loading(update_state.loading);
                if ui.add(btn).clicked() && !update_state.loading {
                    run_check_update = true;
                }
            }
            ui.add_space(10.0);
            if ui
                .add(TwoUiButton::new(t(locale, "device.version_history")))
                .clicked()
            {
                open_history = true;
            }
        });

        if open_update_now {
            let latest_item = update_state.latest_item.clone().or_else(|| {
                update_state
                    .history
                    .as_ref()
                    .and_then(|h| h.items.first().cloned())
            });
            if let Some(item) = latest_item {
                let model = dev.model.trim().to_ascii_uppercase();
                let region = update_state
                    .region_used
                    .clone()
                    .filter(|r| !r.trim().is_empty())
                    .unwrap_or_else(|| self.effective_device_csc(dev));
                let imei = if !self.config.imei.trim().is_empty() {
                    Some(self.config.imei.trim().to_owned())
                } else {
                    dev.serial
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                };
                self.open_firmware_info_for(item, model, region, imei, ui.ctx());
            } else {
                run_check_update = true;
            }
        }
        if run_check_update {
            spawn_check_device_update(
                &self.rt,
                Arc::clone(&self.shared),
                ui.ctx().clone(),
                DeviceUpdateRequest {
                    device_id: dev.device_id.clone(),
                    model: dev.model.clone(),
                    region: self.effective_device_csc(dev),
                    installed_build: dev.firmware_build.clone(),
                    lang: self.config.changelog_lang(),
                    mark_checked: true,
                },
            );
        }
        if open_history {
            let target = target_galaxy_device(dev, catalog_dev);
            let region = self.resolve_device_csc_item(dev);
            self.browse.selected_device = Some(target.clone());
            self.browse.selected_region = Some(region.clone());
            self.config.model = target.model.clone();
            self.config.csc = region.code.clone();
            if matches!(self.browse.step, BrowseStep::RegionPicker { .. }) {
                self.browse.step = BrowseStep::Categories;
            }
            self.page_id = AppPage::Browse.id();
            self.fetch_builds_for_selection(&target, &region, ui.ctx());
        }
    }
}
