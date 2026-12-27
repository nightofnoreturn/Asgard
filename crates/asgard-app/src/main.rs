#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod crash;
mod dialogs;
mod fonts;
mod format;
mod i18n;
mod motion;
mod pages;
mod shell;
mod state;
mod tasks;
mod theme;
mod widgets;
mod windows;

use std::sync::Arc;

use asgard_core::APP_NAME;

const ICON_PNG: &[u8] = include_bytes!("../../../assets/asgard_icon.png");

fn load_app_icon() -> Option<Arc<egui::IconData>> {
    eframe::icon_data::from_png_bytes(ICON_PNG)
        .ok()
        .map(Arc::new)
}

fn main() -> eframe::Result {
    crash::install_crash_handler();

    let mut viewport = egui::ViewportBuilder::default()
        .with_title(APP_NAME)
        .with_decorations(false)
        .with_inner_size([1120.0, 790.0])
        .with_min_inner_size([420.0, 540.0]);

    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Glow,
        viewport,
        ..Default::default()
    };

    if let Err(err) = eframe::run_native(
        APP_NAME,
        options,
        Box::new(|cc| Ok(Box::new(shell::AsgardApp::new(cc)))),
    ) {
        crash::report_fatal(&format!("{APP_NAME} — Startup Failed"), &format!("{err}"));
        return Err(err);
    }

    Ok(())
}
