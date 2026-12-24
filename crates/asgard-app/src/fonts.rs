//! Typography setup and platform CJK fallback font loading.

use egui::epaint::text::{FontInsert, FontPriority, InsertFontFamily};
use egui::{Context, FontData, FontFamily};
use egui_twoui::prelude::{TwoUiFontWeight, TwoUiTypography, install_typography};

/// Installs tuned UI typography plus the first available platform CJK fallback font.
pub fn install_fonts(ctx: &Context) {
    install_typography(ctx, TwoUiTypography::tuned());
    install_cjk_fallback(ctx);
}

fn install_cjk_fallback(ctx: &Context) {
    let candidates: &[&str] = if cfg!(target_os = "windows") {
        &[
            r"C:\Windows\Fonts\malgun.ttf",
            r"C:\Windows\Fonts\gulim.ttc",
        ]
    } else if cfg!(target_os = "macos") {
        &["/System/Library/Fonts/AppleSDGothicNeo.ttc"]
    } else {
        &[
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/truetype/noto/NotoSansKR-Regular.ttf",
            "/usr/share/fonts/truetype/nanum/NanumGothic.ttf",
        ]
    };

    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            ctx.add_font(FontInsert::new(
                "asgard_cjk_fallback",
                FontData::from_owned(bytes),
                fallback_families(),
            ));
            break;
        }
    }
}

fn fallback_families() -> Vec<InsertFontFamily> {
    let families = [
        TwoUiFontWeight::Regular.to_family(),
        TwoUiFontWeight::Medium.to_family(),
        TwoUiFontWeight::SemiBold.to_family(),
        TwoUiFontWeight::Display.to_family(),
        FontFamily::Monospace,
    ];
    families
        .into_iter()
        .map(|family| InsertFontFamily {
            family,
            priority: FontPriority::Lowest,
        })
        .collect()
}
