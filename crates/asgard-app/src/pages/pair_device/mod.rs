//! Wireless ADB pairing page supporting QR code and 6-digit pairing code flows.

mod modals;

use std::sync::Arc;
use std::time::{Duration, Instant};

use asgard_core::{
    AdbMdnsService, ConnectedSamsungDevice, extract_serial_from_mdns_instance,
    generate_adb_qr_session,
};
use egui::{CornerRadius, Margin, Rect, RichText, Ui, Vec2};
use egui_twoui::prelude::*;

use crate::shell::AsgardApp;
use crate::state::{PairAttemptMode, WirelessPairState};
use crate::tasks::{WirelessPairRequest, spawn_pair_wireless_device, spawn_scan_mdns_services};
use crate::widgets::RADIUS_SUBSURFACE;

/// UI state owned by the wireless ADB pairing page and its modals.
pub struct PairDeviceUiState {
    pub qr_service: String,
    pub qr_password: String,
    pub qr_payload: String,
    pub qr_triggered_addr: Option<String>,
    pub device_list_open: bool,
    pub otp_modal_open: bool,
    pub otp_target: Option<(String, String)>,
    pub otp_digits: [Option<char>; 6],
    pub otp_focus_idx: usize,
    pub last_mdns_scan: Instant,
}

impl PairDeviceUiState {
    pub fn new() -> Self {
        let (qr_service, qr_password, qr_payload) = generate_adb_qr_session();
        let initial_scan = Instant::now()
            .checked_sub(Duration::from_secs(2))
            .unwrap_or_else(Instant::now);
        Self {
            qr_service,
            qr_password,
            qr_payload,
            qr_triggered_addr: None,
            device_list_open: false,
            otp_modal_open: false,
            otp_target: None,
            otp_digits: [None; 6],
            otp_focus_idx: 0,
            last_mdns_scan: initial_scan,
        }
    }
}

pub(super) fn resolve_service_device_name(
    svc: &AdbMdnsService,
    connected_devices: &[ConnectedSamsungDevice],
) -> String {
    if let Some(serial) = extract_serial_from_mdns_instance(&svc.instance) {
        if let Some(dev) = connected_devices.iter().find(|d| {
            d.serial
                .as_deref()
                .is_some_and(|s| s.eq_ignore_ascii_case(&serial))
                || d.usb_serial
                    .as_deref()
                    .is_some_and(|s| s.eq_ignore_ascii_case(&serial))
        }) {
            return dev.display_title().to_owned();
        }
        return serial;
    }
    svc.instance.clone()
}

fn render_scan_instructions_column(ui: &mut Ui) {
    let p = &theme_from_ui(ui).palette;
    ui.label(
        RichText::new("Scan to pair")
            .font(font_id(ui, 20.0, TwoUiFontWeight::SemiBold))
            .color(p.text_primary),
    );
    ui.add_space(10.0);

    ui.spacing_mut().item_spacing.y = 8.0;
    let steps = [
        "1. Open Settings and go to About phone.",
        "2. Tap Software information and tap Build number 7 times.",
        "3. Once Developer options is turned on, open it and go to Wireless debugging.",
        "4. Turn it on and tap Pair device with QR code to scan the QR code on screen.",
    ];
    for step in steps {
        ui.label(
            RichText::new(step)
                .font(font_id(ui, 14.0, TwoUiFontWeight::Regular))
                .color(p.text_secondary),
        );
    }

    ui.add_space(12.0);
    ui.label(
        RichText::new("This may require turning off Auto Blocker in Security and privacy.")
            .font(font_id(ui, 12.5, TwoUiFontWeight::Regular))
            .color(p.text_muted),
    );
}

impl AsgardApp {
    /// Generates a fresh QR pairing session token and resets prior pairing state.
    pub fn reset_pair_qr_session(&mut self) {
        let (svc, pwd, payload) = generate_adb_qr_session();
        self.pair.qr_service = svc;
        self.pair.qr_password = pwd;
        self.pair.qr_payload = payload;
        self.pair.qr_triggered_addr = None;
        if let Ok(mut guard) = self.shared.lock() {
            guard.wireless_pair.qr_paired = false;
        }
    }

    fn maybe_trigger_qr_pair(
        &mut self,
        ctx: &egui::Context,
        wireless_pair: &WirelessPairState,
        connected_devices: &[ConnectedSamsungDevice],
    ) {
        if wireless_pair.pairing || wireless_pair.qr_paired {
            return;
        }
        let Some(qr_match) = wireless_pair.mdns_services.iter().find(|svc| {
            svc.service_type == "_adb-tls-pairing._tcp"
                && svc.instance.eq_ignore_ascii_case(&self.pair.qr_service)
        }) else {
            self.pair.qr_triggered_addr = None;
            return;
        };
        if self.pair.qr_triggered_addr.as_deref() == Some(qr_match.address.as_str()) {
            return;
        }
        self.pair.qr_triggered_addr = Some(qr_match.address.clone());
        let hint = resolve_service_device_name(qr_match, connected_devices);
        spawn_pair_wireless_device(
            &self.rt,
            Arc::clone(&self.shared),
            ctx.clone(),
            WirelessPairRequest {
                address: qr_match.address.clone(),
                code: self.pair.qr_password.clone(),
                mode: PairAttemptMode::Qr,
                device_name_hint: Some(hint),
            },
        );
    }

    /// Renders the wireless ADB pairing page and polls mDNS services every 1.5 seconds.
    pub fn render_pair_device_page(&mut self, ui: &mut Ui) {
        if self.pair.last_mdns_scan.elapsed() >= Duration::from_millis(1500) {
            self.pair.last_mdns_scan = Instant::now();
            spawn_scan_mdns_services(&self.rt, Arc::clone(&self.shared), ui.ctx().clone());
        }
        ui.ctx().request_repaint_after(Duration::from_millis(1500));

        let (wireless_pair, connected_devices) = self
            .shared
            .lock()
            .map(|g| (g.wireless_pair.clone(), g.connected_devices.clone()))
            .unwrap_or_default();

        if wireless_pair.pairing {
            ui.ctx().request_repaint();
        }
        self.maybe_trigger_qr_pair(ui.ctx(), &wireless_pair, &connected_devices);

        CardSection::new()
            .inner_margin(Margin::symmetric(24, 24))
            .show(ui, |ui| {
                let avail_w = ui.available_width().max(260.0);
                if avail_w >= 580.0 {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 28.0;
                        ui.vertical(|ui| {
                            ui.set_width(220.0);
                            self.render_qr_pair_column(ui, &wireless_pair);
                        });
                        let right_w = (avail_w - 220.0 - 28.0).max(220.0);
                        ui.vertical(|ui| {
                            ui.set_width(right_w);
                            render_scan_instructions_column(ui);
                        });
                    });
                } else {
                    ui.vertical_centered(|ui| {
                        ui.set_width(220.0);
                        self.render_qr_pair_column(ui, &wireless_pair);
                    });
                    ui.add_space(20.0);
                    render_scan_instructions_column(ui);
                }
            });
    }

    fn render_qr_pair_column(&mut self, ui: &mut Ui, wireless_pair: &WirelessPairState) {
        let p = &theme_from_ui(ui).palette;
        let qr_rect = ui
            .add(TwoUiQrCode::new(&self.pair.qr_payload).size(220.0))
            .rect;

        let is_qr_pairing =
            wireless_pair.pairing && wireless_pair.active_mode == PairAttemptMode::Qr;
        if is_qr_pairing {
            ui.painter().rect_filled(
                qr_rect,
                CornerRadius::same(RADIUS_SUBSURFACE),
                p.round_and_bg.gamma_multiply(0.76),
            );
            let spin_rect = Rect::from_center_size(qr_rect.center(), Vec2::splat(52.0));
            TwoUiSpinner::paint_indeterminate_at(ui, spin_rect, 6.0, p);
        } else if wireless_pair.qr_paired {
            ui.painter().rect_filled(
                qr_rect,
                CornerRadius::same(RADIUS_SUBSURFACE),
                p.round_and_bg.gamma_multiply(0.78),
            );
            let check_rect = Rect::from_center_size(qr_rect.center(), Vec2::splat(64.0));
            TwoUiIcon::CheckboxChecked.paint(ui, check_rect, p.functional_green);
        }

        ui.add_space(14.0);
        if ui
            .add(
                TwoUiButton::new("Pair with pairing code")
                    .fill_width(true)
                    .enabled(!wireless_pair.pairing),
            )
            .clicked()
            && !wireless_pair.pairing
        {
            self.pair.device_list_open = true;
            self.pair.last_mdns_scan = Instant::now();
            spawn_scan_mdns_services(&self.rt, Arc::clone(&self.shared), ui.ctx().clone());
        }
    }
}
