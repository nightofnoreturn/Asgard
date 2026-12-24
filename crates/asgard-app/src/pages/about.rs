//! About page with update checks and Open Source Licenses attribution view.

use asgard_core::{APP_NAME, APP_VERSION, GITHUB_RELEASES_URL};
use egui::{RichText, Ui, vec2};
use egui_twoui::prelude::*;

use crate::i18n::tr;
use crate::shell::AsgardApp;
use crate::state::SettingsSubPage;
use crate::tasks::spawn_check_app_update;

fn section_heading(ui: &mut Ui, p: &TwoUiPalette, text: &str) {
    ui.add_space(18.0);
    ui.label(
        RichText::new(text)
            .font(font_id(ui, 15.5, TwoUiFontWeight::SemiBold))
            .color(p.text_primary),
    );
    ui.add_space(6.0);
}

fn body_text(ui: &mut Ui, p: &TwoUiPalette, text: &str) {
    ui.label(
        RichText::new(text)
            .font(font_id(ui, 13.5, TwoUiFontWeight::Regular))
            .color(p.text_secondary),
    );
}

fn credit_row(ui: &mut Ui, p: &TwoUiPalette, name: &str, detail: &str) {
    ui.label(
        RichText::new(name)
            .font(font_id(ui, 14.0, TwoUiFontWeight::Medium))
            .color(p.text_primary),
    );
    ui.label(
        RichText::new(detail)
            .font(font_id(ui, 12.5, TwoUiFontWeight::Regular))
            .color(p.text_muted),
    );
    ui.add_space(8.0);
}

impl AsgardApp {
    /// Renders the centered About screen with live GitHub release status.
    pub(crate) fn render_about_sub_page(&mut self, ui: &mut Ui) {
        let (checking, checked, update_available, latest_version, release_url, error) =
            match self.shared.lock() {
                Ok(g) => (
                    g.app_update.checking,
                    g.app_update.checked,
                    g.app_update.update_available,
                    g.app_update.latest_version.clone(),
                    g.app_update.release_url.clone(),
                    g.app_update.error.clone(),
                ),
                Err(_) => (false, false, false, None, None, None),
            };

        let p = &theme_from_ui(ui).palette;
        let korean = self.config.is_korean();
        let mut retry_check = false;

        ui.vertical_centered(|ui| {
            ui.add_space(72.0);
            ui.label(
                RichText::new(APP_NAME)
                    .font(font_id(ui, 34.0, TwoUiFontWeight::SemiBold))
                    .color(p.text_primary),
            );
            ui.add_space(16.0);
            ui.spacing_mut().item_spacing.y = 4.0;
            let ver_text = if korean {
                format!("버전 {APP_VERSION}")
            } else {
                format!("Version {APP_VERSION}")
            };
            for line in [
                ver_text,
                format!("asgard-core {APP_VERSION}"),
                "egui-twoui · samloader-odin".to_owned(),
            ] {
                ui.label(
                    RichText::new(line)
                        .font(font_id(ui, 13.5, TwoUiFontWeight::Regular))
                        .color(p.text_muted),
                );
            }

            ui.add_space(14.0);
            retry_check = render_update_status(
                ui,
                p,
                korean,
                checking,
                checked,
                update_available,
                latest_version.as_deref(),
                release_url.as_deref(),
                error.is_some(),
            );

            let pad = (ui.available_height() - 92.0).max(56.0);
            ui.add_space(pad);
            let lic_btn = TwoUiButton::contained(tr(
                korean,
                "Open source licenses",
                "오픈소스 라이선스",
            ))
            .min_size(vec2(248.0, 48.0));
            if ui.add(lic_btn).clicked() {
                self.settings_sub_page = SettingsSubPage::OpenSourceLicenses;
            }
        });

        if retry_check {
            spawn_check_app_update(
                &self.rt,
                self.shared.clone(),
                ui.ctx().clone(),
                APP_VERSION.to_owned(),
            );
        }
    }

    /// Renders open-source attributions and license notices.
    pub(crate) fn render_licenses_sub_page(&mut self, ui: &mut Ui) {
        let p = &theme_from_ui(ui).palette;

        ui.add_space(8.0);
        ui.label(
            RichText::new("Open Source Announcement")
                .font(font_id(ui, 16.0, TwoUiFontWeight::SemiBold))
                .color(p.text_primary),
        );
        ui.add_space(8.0);
        body_text(
            ui,
            p,
            "Asgard is an independent open-source project licensed under the MIT License. \
             It incorporates and builds upon software, protocols, icons, and design tokens \
             provided under MIT, Apache 2.0, MPL-2.0, GPL-3.0 (protocol reference), and \
             SIL Open Font License 1.1 terms.",
        );
        ui.add_space(6.0);
        body_text(
            ui,
            p,
            "Asgard is not affiliated with, endorsed by, or sponsored by Samsung Electronics \
             Co., Ltd. All product names and trademarks belong to their respective owners.",
        );

        render_protocol_credits(ui, p);
        render_ui_and_crate_credits(ui, p);
        render_license_texts(ui, p);
        ui.add_space(16.0);
    }
}

fn render_update_status(
    ui: &mut Ui,
    p: &TwoUiPalette,
    korean: bool,
    checking: bool,
    checked: bool,
    update_available: bool,
    latest_version: Option<&str>,
    release_url: Option<&str>,
    has_error: bool,
) -> bool {
    if checking {
        ui.add(TwoUiSpinner::indeterminate(SpinnerSize::Small));
        ui.add_space(6.0);
        let msg = tr(korean, "Checking for updates...", "업데이트 확인 중...");
        ui.label(
            RichText::new(msg)
                .font(font_id(ui, 13.5, TwoUiFontWeight::Regular))
                .color(p.text_muted),
        );
        return false;
    }
    if update_available {
        let msg = match latest_version {
            Some(v) if korean => format!("새 버전이 있습니다 (v{v})."),
            Some(v) => format!("A new version is available (v{v})."),
            None => tr(
                korean,
                "A new version is available.",
                "새 버전이 있습니다.",
            )
            .to_owned(),
        };
        ui.label(
            RichText::new(msg)
                .font(font_id(ui, 13.5, TwoUiFontWeight::Medium))
                .color(p.primary_high),
        );
        ui.add_space(14.0);
        let btn = TwoUiButton::contained_primary(tr(korean, "Update", "업데이트"))
            .min_size(vec2(220.0, 48.0));
        if ui.add(btn).clicked() {
            let url = release_url.unwrap_or(GITHUB_RELEASES_URL);
            ui.ctx().open_url(egui::OpenUrl::new_tab(url));
        }
        return false;
    }
    if has_error {
        let msg = tr(
            korean,
            "Couldn't check for updates.",
            "업데이트 확인 실패.",
        );
        ui.label(
            RichText::new(msg)
                .font(font_id(ui, 13.5, TwoUiFontWeight::Regular))
                .color(p.text_muted),
        );
        ui.add_space(12.0);
        let btn = TwoUiButton::contained(tr(korean, "Retry", "다시 시도"))
            .min_size(vec2(180.0, 44.0));
        return ui.add(btn).clicked();
    }
    if checked {
        let msg = tr(
            korean,
            "The latest version is installed.",
            "최신 버전이 설치되어 있습니다.",
        );
        ui.label(
            RichText::new(msg)
                .font(font_id(ui, 13.5, TwoUiFontWeight::Regular))
                .color(p.text_muted),
        );
    }
    false
}

fn render_protocol_credits(ui: &mut Ui, p: &TwoUiPalette) {
    section_heading(ui, p, "Firmware, Protocol & Flashing");
    credit_row(
        ui,
        p,
        "SamloaderKotlin",
        "https://github.com/zacharee/SamloaderKotlin — Zachary Wander (MIT License). \
         FUS protocol reference, auth parameter data, and CSC/TAC lookup datasets.",
    );
    credit_row(
        ui,
        p,
        "samloader",
        "https://github.com/nlscc/samloader — nlscc (GPL-3.0). \
         Protocol reference for firmware requests and decryption workflow.",
    );
    credit_row(
        ui,
        p,
        "samloader-rs / samloader-odin",
        "https://github.com/topjohnwu/samloader-rs — topjohnwu (Apache License 2.0). \
         Native Rust Download Mode flashing backend (nusb / serialport).",
    );
}

fn render_ui_and_crate_credits(ui: &mut Ui, p: &TwoUiPalette) {
    section_heading(ui, p, "UI Components, Icons & Typography");
    credit_row(
        ui,
        p,
        "egui-twoui / TwoUI-Crate",
        "https://github.com/nightofnoreturn/TwoUI-Crate (MIT / Apache-2.0). \
         Desktop widget, layout, blur, and icon library for egui.",
    );
    credit_row(
        ui,
        p,
        "tribalfs/sesl-androidx",
        "https://github.com/tribalfs/sesl-androidx (Apache License 2.0). \
         Design tokens, dimension constants, pickers, spinners, and preference styling.",
    );
    credit_row(
        ui,
        p,
        "tribalfs/sesl-material-components-android",
        "https://github.com/tribalfs/sesl-material-components-android (Apache License 2.0). \
         Floating toolbar, capsules, dialogs, snackbars, and scrollbar geometry.",
    );
    credit_row(
        ui,
        p,
        "tribalfs/oneui-design",
        "https://github.com/tribalfs/oneui-design — Copyright (c) 2024 Tribalfs; \
         based on work by Yanndroid & BlackMesa123 (MIT License).",
    );
    credit_row(
        ui,
        p,
        "OneUIProject/oneui-icons",
        "https://github.com/OneUIProject/oneui-icons — Copyright (c) 2022 Yanndroid & \
         BlackMesa123, with thanks to Maulana990 (MIT License).",
    );
    credit_row(
        ui,
        p,
        "Roboto Flex",
        "https://github.com/googlefonts/roboto-flex — Font Bureau / Google Fonts \
         (SIL Open Font License 1.1).",
    );

    section_heading(ui, p, "Rust Language & Core Crates");
    credit_row(
        ui,
        p,
        "The Rust Programming Language",
        "https://www.rust-lang.org — The Rust Project Developers (MIT / Apache-2.0).",
    );
    credit_row(
        ui,
        p,
        "egui & eframe (0.38)",
        "https://github.com/emilk/egui — Emil Ernerfeldt and contributors (MIT / Apache-2.0).",
    );
    credit_row(
        ui,
        p,
        "tokio & futures-util",
        "Asynchronous runtime and stream utilities (MIT / Apache-2.0).",
    );
    credit_row(
        ui,
        p,
        "reqwest",
        "HTTP client using native-tls on Windows and rustls on Linux (MIT / Apache-2.0).",
    );
    credit_row(
        ui,
        p,
        "aes & md-5 (RustCrypto)",
        "Hardware-accelerated AES decryption and MD5 hashing (MIT / Apache-2.0).",
    );
    credit_row(
        ui,
        p,
        "crc32fast, rayon, zip, roxmltree",
        "CRC32 checksums, parallel decryption, extraction, and XML parsing (MIT / Apache-2.0).",
    );
    credit_row(
        ui,
        p,
        "serde, serde_json, base64, hex, thiserror, tempfile",
        "Serialization, encoding, error handling, and test utilities (MIT / Apache-2.0).",
    );
    credit_row(
        ui,
        p,
        "image, rfd, resvg, qrcode, nusb, serialport",
        "PNG decoding (MIT/Apache-2.0), file dialogs (MIT), SVG rasterization via resvg \
         (MPL-2.0), QR encoding (MIT/Apache-2.0), and USB/serial transport.",
    );
}

fn render_license_texts(ui: &mut Ui, p: &TwoUiPalette) {
    section_heading(ui, p, "Apache License, Version 2.0");
    body_text(
        ui,
        p,
        "http://www.apache.org/licenses/LICENSE-2.0\n\n\
         Licensed under the Apache License, Version 2.0. Unless required by applicable law \
         or agreed to in writing, software distributed under the License is distributed on \
         an \"AS IS\" BASIS, WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND.",
    );
    section_heading(ui, p, "MIT License");
    body_text(
        ui,
        p,
        "Permission is hereby granted, free of charge, to any person obtaining a copy of \
         this software and associated documentation files, to deal in the Software without \
         restriction, including without limitation the rights to use, copy, modify, merge, \
         publish, distribute, sublicense, and/or sell copies of the Software, subject to \
         inclusion of the original copyright and permission notice.\n\n\
         THE SOFTWARE IS PROVIDED \"AS IS\", WITHOUT WARRANTY OF ANY KIND.",
    );
    section_heading(ui, p, "Mozilla Public License 2.0 (resvg)");
    body_text(
        ui,
        p,
        "https://www.mozilla.org/en-US/MPL/2.0/\n\n\
         resvg is used for runtime SVG vector icon rasterization under MPL-2.0.",
    );
    section_heading(ui, p, "SIL Open Font License 1.1 (Roboto Flex)");
    body_text(
        ui,
        p,
        "https://openfontlicense.org/\n\n\
         Roboto Flex is licensed under the SIL Open Font License, Version 1.1.",
    );
}
