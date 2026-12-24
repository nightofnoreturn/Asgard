//! Download Manager window tabs: status summary, connection details, and speed limit.

use std::path::PathBuf;

use asgard_core::{JobStage, WorkerProgress};
use egui::{
    Align, Color32, CornerRadius, Frame, Layout, Margin, RichText, Stroke, TextEdit, TextWrapMode,
    Ui, pos2, vec2,
};
use egui_twoui::prelude::*;

use crate::format::{format_bytes, format_duration_remaining};
use crate::state::ActiveDownloadJob;
use crate::widgets::progress_bar::render_segmented_progress_bar;
use crate::widgets::{RADIUS_CAPSULE, key_value_row};

pub(super) enum DlWinAction {
    None,
    Close,
    Pause,
    Resume,
    Cancel,
    OpenFolder(PathBuf),
    RemoveHistory,
    DeleteFiles,
}

pub(super) fn header_for_job(job: &ActiveDownloadJob) -> (&'static str, Option<String>) {
    if job.selected_tab == 1 {
        return ("Limit Speed", None);
    }
    let title = if job.failed_error.is_some() {
        "Failed"
    } else if job.paused {
        "Paused"
    } else {
        match job.stage {
            JobStage::Preparing => "Preparing",
            JobStage::Downloading => "Downloading",
            JobStage::Verifying => "Verifying",
            JobStage::Decrypting => "Decrypting",
            JobStage::Extracting => "Extracting",
            JobStage::Completed => "Completed",
        }
    };
    let subtitle = job.is_running().then(|| {
        format_duration_remaining(
            job.total_bytes.saturating_sub(job.current_bytes),
            job.bytes_per_sec,
        )
    });
    (title, subtitle.flatten())
}

pub(super) fn parse_kbps_to_bps(input: &str, fallback_mbps: f32) -> u64 {
    let kbps = input
        .trim()
        .parse::<f32>()
        .ok()
        .filter(|v| v.is_finite() && *v >= 1.0)
        .unwrap_or_else(|| (fallback_mbps * 1024.0).max(1.0));
    (f64::from(kbps) * 1024.0).round() as u64
}

fn info_row_divider(ui: &mut Ui, color: Color32) {
    let rect = ui.available_rect_before_wrap();
    ui.painter().line_segment(
        [
            pos2(rect.left() + 20.0, rect.top()),
            pos2(rect.right() - 20.0, rect.top()),
        ],
        Stroke::new(1.0, color),
    );
}

pub(super) fn render_download_tab(
    ui: &mut Ui,
    job: &mut ActiveDownloadJob,
    p: &TwoUiPalette,
    action: &mut DlWinAction,
) {
    let display_name = if job.file_name.trim().is_empty() {
        format!("{} ({})", job.fw_string, job.region)
    } else {
        job.file_name.clone()
    };
    ui.add(
        egui::Label::new(
            RichText::new(&display_name)
                .font(font_id(ui, 15.0, TwoUiFontWeight::SemiBold))
                .color(p.text_primary),
        )
        .wrap_mode(TextWrapMode::Truncate),
    );
    ui.add_space(12.0);

    let frac = if job.total_bytes > 0 {
        (job.current_bytes as f32 / job.total_bytes as f32).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let is_running = job.is_running();
    let is_downloading = job.stage == JobStage::Downloading && is_running;
    render_summary_card(ui, job, frac, is_running, p);

    ui.add_space(16.0);
    render_control_buttons(ui, job, is_downloading, p, action);

    if job.more_details_open && is_downloading {
        ui.add_space(14.0);
        render_connection_details(ui, job, is_running, p);
    }
}

fn render_summary_card(
    ui: &mut Ui,
    job: &ActiveDownloadJob,
    frac: f32,
    is_running: bool,
    p: &TwoUiPalette,
) {
    let size_display = if job.package_size > 0 {
        format_bytes(job.package_size)
    } else if job.total_bytes > 0 {
        format_bytes(job.total_bytes)
    } else {
        "Calculating...".to_owned()
    };
    let downloaded_display = if job.is_completed() {
        format!(
            "{} (100%)",
            format_bytes(job.package_size.max(job.total_bytes))
        )
    } else if job.total_bytes > 0 {
        format!(
            "{} / {} ({:.1}%)",
            format_bytes(job.current_bytes),
            format_bytes(job.total_bytes),
            frac * 100.0
        )
    } else {
        "0 B".to_owned()
    };
    let speed_display = if is_running && job.bytes_per_sec > 0 {
        format!("{}/s", format_bytes(job.bytes_per_sec))
    } else {
        "—".to_owned()
    };
    let time_left = if is_running {
        format_duration_remaining(
            job.total_bytes.saturating_sub(job.current_bytes),
            job.bytes_per_sec,
        )
        .unwrap_or_else(|| "Calculating...".to_owned())
    } else {
        "—".to_owned()
    };

    CardSection::new()
        .inner_margin(Margin::symmetric(0, 6))
        .show(ui, |ui| {
            key_value_row(ui, "File size", &size_display, false);
            info_row_divider(ui, p.divider);
            key_value_row(ui, "Downloaded", &downloaded_display, false);
            info_row_divider(ui, p.divider);
            key_value_row(ui, "Speed", &speed_display, false);
            info_row_divider(ui, p.divider);
            key_value_row(ui, "Time left", &time_left, false);

            if let Some(ref err) = job.failed_error {
                Frame::NONE
                    .inner_margin(Margin::symmetric(20, 6))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(err)
                                .font(font_id(ui, 12.5, TwoUiFontWeight::Medium))
                                .color(p.functional_red),
                        );
                    });
            }
            Frame::NONE
                .inner_margin(Margin::symmetric(20, 12))
                .show(ui, |ui| {
                    ui.add(
                        TwoUiProgressBar::determinate(frac)
                            .height(8.0)
                            .gradient(is_running),
                    );
                });
        });
}

fn render_control_buttons(
    ui: &mut Ui,
    job: &mut ActiveDownloadJob,
    is_downloading: bool,
    p: &TwoUiPalette,
    action: &mut DlWinAction,
) {
    let group_w = 40.0 + 18.0 + 128.0 + 18.0 + 40.0;
    let pad = ((ui.available_width() - group_w) * 0.5).max(0.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(pad);

        if job.is_completed() {
            if ui
                .add(
                    TwoUiIconButton::new(TwoUiIcon::Delete)
                        .size(40.0)
                        .icon_size(17.0)
                        .fill(p.surface_container)
                        .tint(p.text_primary)
                        .tooltip("Delete"),
                )
                .clicked()
            {
                job.delete_dialog_open = true;
            }
            ui.add_space(18.0);
            let target = job
                .completed_output
                .clone()
                .unwrap_or_else(|| job.output_dir.clone());
            if ui
                .add(TwoUiButton::contained_primary("Open folder").min_size(vec2(128.0, 40.0)))
                .clicked()
            {
                *action = DlWinAction::OpenFolder(target);
            }
        } else {
            let can_toggle =
                job.stage == JobStage::Downloading || job.paused || job.failed_error.is_some();
            let label = if job.paused {
                "Resume"
            } else if job.failed_error.is_some() {
                "Retry"
            } else {
                "Pause"
            };
            if ui
                .add(
                    TwoUiIconButton::new(TwoUiIcon::Close)
                        .size(40.0)
                        .icon_size(17.0)
                        .fill(p.surface_container)
                        .tint(p.text_primary)
                        .tooltip("Cancel"),
                )
                .clicked()
            {
                *action = DlWinAction::Cancel;
            }
            ui.add_space(18.0);
            if ui
                .add(
                    TwoUiButton::contained_primary(label)
                        .min_size(vec2(128.0, 40.0))
                        .enabled(can_toggle),
                )
                .clicked()
            {
                *action = if job.paused || job.failed_error.is_some() {
                    DlWinAction::Resume
                } else {
                    DlWinAction::Pause
                };
            }
        }

        ui.add_space(18.0);
        let (icon, tip) = if job.more_details_open && is_downloading {
            (TwoUiIcon::ChevronUp, "Hide details")
        } else {
            (TwoUiIcon::ChevronDown, "More details")
        };
        let fill = if is_downloading {
            p.surface_container
        } else {
            p.surface_container.gamma_multiply(0.45)
        };
        let tint = if is_downloading {
            p.text_primary
        } else {
            p.text_disabled
        };
        if ui
            .add_enabled(
                is_downloading,
                TwoUiIconButton::new(icon)
                    .size(40.0)
                    .icon_size(18.0)
                    .fill(fill)
                    .tint(tint)
                    .tooltip(tip),
            )
            .clicked()
        {
            job.more_details_open = !job.more_details_open;
        }
    });
}

fn render_connection_details(
    ui: &mut Ui,
    job: &ActiveDownloadJob,
    is_running: bool,
    p: &TwoUiPalette,
) {
    ui.horizontal(|ui| {
        ui.add_space(12.0);
        ui.label(
            RichText::new("Connection")
                .font(font_id(ui, 13.5, TwoUiFontWeight::Medium))
                .color(p.text_muted),
        );
    });
    ui.add_space(6.0);

    CardSection::new()
        .inner_margin(Margin::symmetric(20, 16))
        .show(ui, |ui| {
            let bar_total = job.package_size.max(job.total_bytes);
            render_segmented_progress_bar(ui, &job.segments, bar_total, is_running, p);
            ui.add_space(14.0);

            let rows = fallback_worker_rows(job, is_running);
            if rows.is_empty() {
                ui.label(
                    RichText::new("Waiting...")
                        .font(font_id(ui, 13.0, TwoUiFontWeight::Regular))
                        .color(p.text_muted),
                );
                return;
            }
            ui.spacing_mut().item_spacing.y = 8.0;
            for worker in &rows {
                ui.horizontal(|ui| {
                    ui.allocate_ui_with_layout(
                        vec2(26.0, 20.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.label(
                                RichText::new(format!("{}", worker.id))
                                    .font(font_id(ui, 13.0, TwoUiFontWeight::Medium))
                                    .color(p.text_muted),
                            );
                        },
                    );
                    ui.add_space(16.0);
                    ui.allocate_ui_with_layout(
                        vec2(108.0, 20.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.label(
                                RichText::new(format_bytes(worker.downloaded))
                                    .font(font_id(ui, 13.0, TwoUiFontWeight::Regular))
                                    .color(p.text_primary),
                            );
                        },
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(&worker.status)
                                    .font(font_id(ui, 13.0, TwoUiFontWeight::Regular))
                                    .color(p.text_muted),
                            )
                            .wrap_mode(TextWrapMode::Truncate),
                        );
                    });
                });
            }
        });
}

fn fallback_worker_rows(job: &ActiveDownloadJob, is_running: bool) -> Vec<WorkerProgress> {
    if !job.workers.is_empty() {
        return job.workers.clone();
    }
    job.segments
        .iter()
        .enumerate()
        .map(|(idx, seg)| {
            let seg_len = seg.end.saturating_sub(seg.start);
            let status = if seg.downloaded >= seg_len && seg_len > 0 {
                "Complete"
            } else if seg.active && is_running {
                "Receiving data..."
            } else if job.paused {
                "Disconnected"
            } else {
                "Waiting..."
            };
            WorkerProgress {
                id: idx + 1,
                downloaded: seg.downloaded,
                status: status.to_owned(),
            }
        })
        .collect()
}

pub(super) fn render_limit_speed_tab(
    ui: &mut Ui,
    job: &mut ActiveDownloadJob,
    p: &TwoUiPalette,
) -> bool {
    let mut changed = false;
    let prev = job.speed_limit_enabled;
    let _ = ui.add(TwoUiSwitchBar::new(&mut job.speed_limit_enabled).labels("On", "Off"));
    if job.speed_limit_enabled != prev {
        changed = true;
    }
    ui.add_space(10.0);

    ui.add_enabled_ui(job.speed_limit_enabled, |ui| {
        CardSection::new()
            .inner_margin(Margin::symmetric(16, 10))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let fg = if job.speed_limit_enabled {
                        p.text_primary
                    } else {
                        p.text_disabled
                    };
                    ui.label(
                        RichText::new("Custom limit")
                            .font(font_id(ui, 14.5, TwoUiFontWeight::Medium))
                            .color(fg),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new("KB/s")
                                .font(font_id(ui, 13.0, TwoUiFontWeight::Regular))
                                .color(p.text_muted),
                        );
                        ui.add_space(6.0);
                        let resp = Frame::NONE
                            .fill(p.surface_container)
                            .corner_radius(CornerRadius::same(RADIUS_CAPSULE))
                            .stroke(Stroke::new(1.0, p.divider))
                            .inner_margin(Margin::symmetric(10, 3))
                            .show(ui, |ui| {
                                ui.spacing_mut().interact_size.y = 18.0;
                                ui.set_width(58.0);
                                ui.add_enabled(
                                    job.speed_limit_enabled,
                                    TextEdit::singleline(&mut job.speed_limit_input)
                                        .frame(Frame::NONE)
                                        .margin(Margin::ZERO)
                                        .desired_width(58.0)
                                        .font(font_id(ui, 13.5, TwoUiFontWeight::Medium))
                                        .text_color(fg),
                                )
                            })
                            .inner;
                        if resp.changed()
                            && let Ok(val) = job.speed_limit_input.trim().parse::<f32>()
                            && val.is_finite()
                            && val >= 1.0
                        {
                            job.speed_limit_mbps = (val / 1024.0).clamp(0.01, 1024.0);
                            changed = true;
                        }
                    });
                });
            });
    });

    changed
}
