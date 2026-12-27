//! Hierarchical catalog steps: categories, tab sub-categories, lineups, models, and variants.

use asgard_core::{GalaxyCategory, GalaxyDevice, GalaxyTabSubCategory};
use egui::{Margin, RichText, Ui};
use egui_twoui::prelude::*;

use crate::i18n::{category_title, t, tab_subcategory_title, tf, tp};
use crate::motion::ambient_card_fill;
use crate::pages::browse::browse_back_header;
use crate::shell::AsgardApp;
use crate::state::BrowseStep;

impl AsgardApp {
    pub(super) fn render_active_catalog_step(&mut self, ui: &mut Ui) {
        match self.browse.step.clone() {
            BrowseStep::Categories => self.render_categories_step(ui),
            BrowseStep::TabSubCategories => self.render_tab_subcategories_step(ui),
            BrowseStep::Lineups { category, tab_sub } => {
                self.render_lineups_step(ui, category, tab_sub)
            }
            BrowseStep::Models {
                category,
                tab_sub,
                lineup_key,
                lineup_title,
            } => self.render_models_step(ui, category, tab_sub, &lineup_key, &lineup_title),
            BrowseStep::Variants {
                category,
                tab_sub,
                lineup_key,
                lineup_title,
                marketing_name,
            } => self.render_variants_step(
                ui,
                category,
                tab_sub,
                (lineup_key, lineup_title),
                &marketing_name,
            ),
            BrowseStep::RegionPicker { .. } => {}
        }
    }

    fn render_categories_step(&mut self, ui: &mut Ui) {
        let locale = self.config.locale();
        let Ok(guard) = self.shared.lock() else {
            return;
        };
        let counts = guard.device_catalog.category_counts();
        drop(guard);

        SectionHeader::new(t(locale, "browse.categories"))
            .top_space(4.0)
            .show(ui);
        let mut chosen = None;
        CardSection::new()
            .fill(ambient_card_fill(theme_from_ui(ui).palette.surface))
            .inner_margin(Margin::symmetric(0, 6))
            .show(ui, |ui| {
                for (idx, (cat, count)) in counts.into_iter().enumerate() {
                    let resp = ui.add(
                        CardItem::new(category_title(cat, locale))
                            .summary(tp(locale, "browse.count.models", count as u64, &[]))
                            .chevron()
                            .enabled(count > 0)
                            .top_divider(idx > 0),
                    );
                    if resp.clicked() {
                        chosen = Some(cat);
                    }
                }
            });

        if let Some(cat) = chosen {
            self.browse.step = match cat {
                GalaxyCategory::Tab => BrowseStep::TabSubCategories,
                _ => BrowseStep::Lineups {
                    category: cat,
                    tab_sub: None,
                },
            };
        }
    }

    fn render_tab_subcategories_step(&mut self, ui: &mut Ui) {
        let locale = self.config.locale();
        let Ok(guard) = self.shared.lock() else {
            return;
        };
        let subs = guard.device_catalog.tab_subcategory_counts();
        drop(guard);

        let total_models: usize = subs.iter().map(|(_, c)| *c).sum();
        let sub_text =
            (total_models > 0).then(|| tp(locale, "browse.count.models", total_models as u64, &[]));
        if browse_back_header(
            ui,
            locale,
            category_title(GalaxyCategory::Tab, locale),
            sub_text.as_deref(),
        ) {
            self.browse.step = BrowseStep::Categories;
            return;
        }
        ui.add_space(10.0);

        if subs.is_empty() {
            render_empty_card(ui, t(locale, "browse.no_devices"));
            return;
        }

        let mut chosen = None;
        CardSection::new()
            .fill(ambient_card_fill(theme_from_ui(ui).palette.surface))
            .inner_margin(Margin::symmetric(0, 6))
            .show(ui, |ui| {
                for (idx, (sub, count)) in subs.into_iter().enumerate() {
                    if ui
                        .add(
                            CardItem::new(tab_subcategory_title(sub, locale))
                                .summary(tp(locale, "browse.count.models", count as u64, &[]))
                                .chevron()
                                .top_divider(idx > 0),
                        )
                        .clicked()
                    {
                        chosen = Some(sub);
                    }
                }
            });

        if let Some(sub) = chosen {
            self.browse.step = BrowseStep::Lineups {
                category: GalaxyCategory::Tab,
                tab_sub: Some(sub),
            };
        }
    }

    fn render_lineups_step(
        &mut self,
        ui: &mut Ui,
        category: GalaxyCategory,
        tab_sub: Option<GalaxyTabSubCategory>,
    ) {
        let locale = self.config.locale();
        let Ok(guard) = self.shared.lock() else {
            return;
        };
        let lineups = guard.device_catalog.lineups_for(category, tab_sub);
        drop(guard);

        let title = tab_sub.map_or_else(
            || category_title(category, locale),
            |s| tab_subcategory_title(s, locale),
        );
        let total_models: usize = lineups.iter().map(|l| l.device_names.len()).sum();
        let sub_text =
            (total_models > 0).then(|| tp(locale, "browse.count.models", total_models as u64, &[]));
        if browse_back_header(ui, locale, title, sub_text.as_deref()) {
            self.browse.step = if tab_sub.is_some() {
                BrowseStep::TabSubCategories
            } else {
                BrowseStep::Categories
            };
            return;
        }
        ui.add_space(10.0);

        if lineups.is_empty() {
            render_empty_card(ui, t(locale, "browse.no_devices"));
            return;
        }

        let mut picked_idx = None;
        CardSection::new()
            .fill(ambient_card_fill(theme_from_ui(ui).palette.surface))
            .inner_margin(Margin::symmetric(0, 6))
            .show(ui, |ui| {
                for (idx, lineup) in lineups.iter().enumerate() {
                    let summary = if lineup.device_names.len() > 1 {
                        let models = tp(
                            locale,
                            "browse.count.models",
                            lineup.device_names.len() as u64,
                            &[],
                        );
                        let variants = tp(
                            locale,
                            "browse.count.variants",
                            lineup.total_variants as u64,
                            &[],
                        );
                        tf(
                            locale,
                            "browse.count.pair",
                            &[("first", &models), ("second", &variants)],
                        )
                    } else if lineup.total_variants > 1 {
                        tp(
                            locale,
                            "browse.count.variants",
                            lineup.total_variants as u64,
                            &[],
                        )
                    } else {
                        tp(locale, "browse.count.models", 1, &[])
                    };
                    if ui
                        .add(
                            CardItem::new(&lineup.display_title)
                                .summary(summary)
                                .chevron()
                                .top_divider(idx > 0),
                        )
                        .clicked()
                    {
                        picked_idx = Some(idx);
                    }
                }
            });

        if let Some(idx) = picked_idx
            && let Some(lineup) = lineups.into_iter().nth(idx)
        {
            self.advance_from_lineup(category, tab_sub, lineup, ui.ctx());
        }
    }

    fn advance_from_lineup(
        &mut self,
        category: GalaxyCategory,
        tab_sub: Option<GalaxyTabSubCategory>,
        lineup: asgard_core::catalog::devices::GalaxyLineupGroup,
        ctx: &egui::Context,
    ) {
        if lineup.device_names.len() > 1 {
            self.browse.step = BrowseStep::Models {
                category,
                tab_sub,
                lineup_key: lineup.key,
                lineup_title: lineup.display_title,
            };
            return;
        }
        let Some(single_name) = lineup.device_names.into_iter().next() else {
            return;
        };
        let variants = self
            .shared
            .lock()
            .map(|g| g.device_catalog.variants_for_marketing_name(&single_name))
            .unwrap_or_default();
        if variants.len() == 1
            && let Some(dev) = variants.into_iter().next()
        {
            self.select_device_variant(dev, ctx);
        } else {
            self.browse.step = BrowseStep::Variants {
                category,
                tab_sub,
                lineup_key: None,
                lineup_title: None,
                marketing_name: single_name,
            };
        }
    }

    fn render_models_step(
        &mut self,
        ui: &mut Ui,
        category: GalaxyCategory,
        tab_sub: Option<GalaxyTabSubCategory>,
        lineup_key: &str,
        lineup_title: &str,
    ) {
        let locale = self.config.locale();
        let Ok(guard) = self.shared.lock() else {
            return;
        };
        let models = guard
            .device_catalog
            .models_for_lineup(category, tab_sub, lineup_key);
        drop(guard);

        let sub_text = (!models.is_empty())
            .then(|| tp(locale, "browse.count.models", models.len() as u64, &[]));
        if browse_back_header(ui, locale, lineup_title, sub_text.as_deref()) {
            self.browse.step = BrowseStep::Lineups { category, tab_sub };
            return;
        }
        ui.add_space(10.0);

        if models.is_empty() {
            render_empty_card(ui, t(locale, "browse.no_models"));
            return;
        }

        let mut picked_idx = None;
        CardSection::new()
            .fill(ambient_card_fill(theme_from_ui(ui).palette.surface))
            .inner_margin(Margin::symmetric(0, 6))
            .show(ui, |ui| {
                for (idx, group) in models.iter().enumerate() {
                    let summary = if group.variants.len() > 1 {
                        tp(
                            locale,
                            "browse.count.variants",
                            group.variants.len() as u64,
                            &[],
                        )
                    } else {
                        group
                            .variants
                            .first()
                            .map(|f| f.model.clone())
                            .unwrap_or_default()
                    };
                    if ui
                        .add(
                            CardItem::new(&group.marketing_name)
                                .summary(summary)
                                .chevron()
                                .top_divider(idx > 0),
                        )
                        .clicked()
                    {
                        picked_idx = Some(idx);
                    }
                }
            });

        if let Some(idx) = picked_idx
            && let Some(mut group) = models.into_iter().nth(idx)
        {
            if group.variants.len() == 1
                && let Some(dev) = group.variants.pop()
            {
                self.select_device_variant(dev, ui.ctx());
            } else {
                self.browse.step = BrowseStep::Variants {
                    category,
                    tab_sub,
                    lineup_key: Some(lineup_key.to_owned()),
                    lineup_title: Some(lineup_title.to_owned()),
                    marketing_name: group.marketing_name,
                };
            }
        }
    }

    fn render_variants_step(
        &mut self,
        ui: &mut Ui,
        category: GalaxyCategory,
        tab_sub: Option<GalaxyTabSubCategory>,
        lineup: (Option<String>, Option<String>),
        marketing_name: &str,
    ) {
        let locale = self.config.locale();
        if browse_back_header(
            ui,
            locale,
            marketing_name,
            Some(t(locale, "browse.available_models")),
        ) {
            self.browse.step = match lineup {
                (Some(key), Some(title)) => BrowseStep::Models {
                    category,
                    tab_sub,
                    lineup_key: key,
                    lineup_title: title,
                },
                _ => BrowseStep::Lineups { category, tab_sub },
            };
            return;
        }
        ui.add_space(10.0);

        let Ok(guard) = self.shared.lock() else {
            return;
        };
        let variants = guard
            .device_catalog
            .variants_for_marketing_name(marketing_name);
        drop(guard);

        if variants.is_empty() {
            render_empty_card(ui, t(locale, "browse.no_variants"));
            return;
        }

        let mut picked: Option<GalaxyDevice> = None;
        CardSection::new()
            .fill(ambient_card_fill(theme_from_ui(ui).palette.surface))
            .inner_margin(Margin::symmetric(0, 6))
            .show(ui, |ui| {
                for (idx, dev) in variants.iter().enumerate() {
                    let summary = if dev.device.trim().is_empty() {
                        dev.marketing_name.clone()
                    } else {
                        format!("{} · {}", dev.marketing_name, dev.device)
                    };
                    if ui
                        .add(
                            CardItem::new(&dev.model)
                                .summary(summary)
                                .chevron()
                                .top_divider(idx > 0),
                        )
                        .clicked()
                    {
                        picked = Some(dev.clone());
                    }
                }
            });

        if let Some(dev) = picked {
            self.select_device_variant(dev, ui.ctx());
        }
    }
}

pub(super) fn render_empty_card(ui: &mut Ui, text: &str) {
    let p = theme_from_ui(ui).palette;
    CardSection::new()
        .fill(ambient_card_fill(p.surface))
        .inner_margin(Margin::symmetric(20, 18))
        .show(ui, |ui| {
            ui.label(
                RichText::new(text)
                    .font(font_id(ui, 14.5, TwoUiFontWeight::Medium))
                    .color(p.text_muted),
            );
        });
}
