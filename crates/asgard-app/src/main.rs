#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::Arc;

use asgard_core::APP_NAME;
use egui_twoui::prelude::theme_from_ui;

const ICON_PNG: &[u8] = include_bytes!("../../../assets/asgard_icon.png");

struct AsgardSmokeApp;

impl eframe::App for AsgardSmokeApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let _ = theme_from_ui(ui);
        ui.centered_and_justified(|ui| {
            ui.label(APP_NAME);
        });
    }
}

fn load_app_icon() -> Option<Arc<egui::IconData>> {
    eframe::icon_data::from_png_bytes(ICON_PNG)
        .ok()
        .map(Arc::new)
}

fn main() -> eframe::Result {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(APP_NAME)
        .with_inner_size([1120.0, 760.0])
        .with_min_inner_size([480.0, 540.0]);

    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Glow,
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        APP_NAME,
        options,
        Box::new(|_cc| Ok(Box::new(AsgardSmokeApp))),
    )
}
