//! Dedicated Download Manager viewport window lifecycle and job control.

mod tabs;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use asgard_core::{
    DownloadHandle, DownloadOptions, HistoryItem, JobStage, derive_output_filenames,
};
use egui::{Frame, ViewportBuilder, ViewportCommand, ViewportId};
use egui_twoui::prelude::*;

use crate::format::{open_folder_in_os, save_downloads_history};
use crate::i18n::{Locale, t, tf};
use crate::shell::AsgardApp;
use crate::state::{ActiveDownloadJob, DownloadJobRecord, FirmwareBinaryInfoState};
use crate::tasks::{DownloadLaunchParams, spawn_firmware_download};
use crate::widgets::paint_scaffold_edge_fades;
use tabs::{
    DlWinAction, header_for_job, parse_kbps_to_bps, render_download_tab, render_limit_speed_tab,
};

fn dl_viewport_id(job_id: u64) -> ViewportId {
    ViewportId::from_hash_of(("asgard_dl_win", job_id))
}

impl AsgardApp {
    pub fn start_firmware_download(
        &mut self,
        item: &HistoryItem,
        model: &str,
        region: &str,
        imei_override: Option<String>,
        ctx: &egui::Context,
    ) {
        let model_upper = model.trim().to_ascii_uppercase();
        let region_upper = region.trim().to_ascii_uppercase();
        let fw_upper = item.firmware.trim().to_ascii_uppercase();

        if let Some(existing_id) =
            self.focus_existing_download(&model_upper, &region_upper, &fw_upper)
        {
            ctx.send_viewport_cmd_to(dl_viewport_id(existing_id), ViewportCommand::Focus);
            ctx.request_repaint();
            return;
        }

        let (initial_name, package_size) =
            self.initial_download_label(&model_upper, &region_upper, &fw_upper);
        let speed_cfg = self.initial_speed_config();
        let handle = DownloadHandle::new();
        handle.set_speed_limit_bps(speed_cfg.3);
        let options = self.build_download_options(speed_cfg.3);
        let job_id = self.allocate_download_id();
        let job = ActiveDownloadJob::new_job(
            job_id,
            (&model_upper, &region_upper, &fw_upper, &initial_name),
            options.output_dir.clone(),
            handle.clone(),
            (JobStage::Preparing, package_size, 0, None),
            speed_cfg,
        );
        if let Ok(mut guard) = self.shared.lock() {
            guard.active_downloads.push(job);
        }

        let custom_imei = imei_override
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .or_else(|| {
                let cfg = self.config.imei.trim();
                (!cfg.is_empty()).then(|| cfg.to_owned())
            });
        spawn_firmware_download(
            &self.rt,
            Arc::clone(&self.shared),
            Arc::clone(&self.imei_db),
            ctx.clone(),
            DownloadLaunchParams {
                job_id,
                fw: fw_upper,
                model: model_upper,
                region: region_upper,
                custom_imei,
                allow_mismatch: self.config.allow_mismatch,
                options,
                handle,
            },
        );
        ctx.send_viewport_cmd_to(dl_viewport_id(job_id), ViewportCommand::Focus);
        ctx.request_repaint();
    }

    pub fn resume_download_job(&mut self, job_id: u64, ctx: &egui::Context) {
        let mut launch_args = None;
        if let Ok(mut guard) = self.shared.lock()
            && let Some(job) = guard.active_downloads.iter_mut().find(|j| j.id == job_id)
        {
            let speed_bps = job
                .speed_limit_enabled
                .then(|| parse_kbps_to_bps(&job.speed_limit_input, job.speed_limit_mbps));
            let fresh_handle = DownloadHandle::new();
            fresh_handle.set_speed_limit_bps(speed_bps);
            job.paused = false;
            job.canceled = false;
            job.failed_error = None;
            job.stage = JobStage::Preparing;
            job.bytes_per_sec = 0;
            job.handle = fresh_handle.clone();
            launch_args = Some((
                job.fw_string.clone(),
                job.model.clone(),
                job.region.clone(),
                fresh_handle,
                speed_bps,
            ));
        }

        if let Some((fw, model, region, handle, speed_bps)) = launch_args {
            let custom_imei =
                (!self.config.imei.trim().is_empty()).then(|| self.config.imei.clone());
            spawn_firmware_download(
                &self.rt,
                Arc::clone(&self.shared),
                Arc::clone(&self.imei_db),
                ctx.clone(),
                DownloadLaunchParams {
                    job_id,
                    fw,
                    model,
                    region,
                    custom_imei,
                    allow_mismatch: self.config.allow_mismatch,
                    options: self.build_download_options(speed_bps),
                    handle,
                },
            );
            ctx.request_repaint();
        }
    }

    pub fn open_completed_download_window(&mut self, rec: &DownloadJobRecord, ctx: &egui::Context) {
        let mut focus_id = None;
        if let Ok(mut guard) = self.shared.lock() {
            if let Some(existing) = guard.active_downloads.iter_mut().find(|j| {
                j.is_completed()
                    && j.model == rec.model
                    && j.region == rec.region
                    && j.fw_string == rec.fw_string
                    && j.file_name == rec.file_name
            }) {
                existing.window_open = true;
                focus_id = Some(existing.id);
            } else {
                drop(guard);
                let job_id = self.allocate_download_id();
                let speed_cfg = self.initial_speed_config();
                let out_dir = rec
                    .output_path
                    .parent()
                    .map(Path::to_path_buf)
                    .unwrap_or_else(|| PathBuf::from(&self.config.output_dir));
                let job = ActiveDownloadJob::new_job(
                    job_id,
                    (&rec.model, &rec.region, &rec.fw_string, &rec.file_name),
                    out_dir,
                    DownloadHandle::new(),
                    (
                        JobStage::Completed,
                        rec.total_bytes,
                        rec.total_bytes,
                        Some(rec.output_path.clone()),
                    ),
                    speed_cfg,
                );
                if let Ok(mut g) = self.shared.lock() {
                    g.active_downloads.push(job);
                }
                focus_id = Some(job_id);
            }
        }
        if let Some(id) = focus_id {
            ctx.send_viewport_cmd_to(dl_viewport_id(id), ViewportCommand::Focus);
            ctx.request_repaint();
        }
    }

    pub fn render_download_windows(&mut self, ctx: &egui::Context) {
        let open_ids: Vec<u64> = self
            .shared
            .lock()
            .map(|g| {
                g.active_downloads
                    .iter()
                    .filter(|j| j.window_open)
                    .map(|j| j.id)
                    .collect()
            })
            .unwrap_or_default();

        let locale = self.config.locale();
        for job_id in open_ids {
            let Some(mut job_snap) = self
                .shared
                .lock()
                .ok()
                .and_then(|g| g.active_downloads.iter().find(|j| j.id == job_id).cloned())
            else {
                continue;
            };
            let (action, speed_changed) =
                show_single_download_viewport(ctx, locale, job_id, &mut job_snap);
            if speed_changed {
                let next_bps = job_snap.speed_limit_enabled.then(|| {
                    parse_kbps_to_bps(&job_snap.speed_limit_input, job_snap.speed_limit_mbps)
                });
                job_snap.handle.set_speed_limit_bps(next_bps);
            }
            self.sync_window_ui_state(job_id, &job_snap);
            self.apply_window_action(job_id, action, ctx);
        }
    }

    fn focus_existing_download(&self, model: &str, region: &str, fw: &str) -> Option<u64> {
        let mut guard = self.shared.lock().ok()?;
        let existing = guard.active_downloads.iter_mut().find(|j| {
            !j.canceled
                && !j.is_completed()
                && j.model == model
                && j.region == region
                && j.fw_string == fw
        })?;
        existing.window_open = true;
        Some(existing.id)
    }

    fn initial_download_label(&self, model: &str, region: &str, fw: &str) -> (String, u64) {
        let cache_key = format!("{model}|{region}|{fw}");
        let cached =
            self.shared
                .lock()
                .ok()
                .and_then(|g| match g.firmware_binary_info.get(&cache_key) {
                    Some(FirmwareBinaryInfoState::Ready(info)) => Some(info.clone()),
                    _ => None,
                });
        if let Some(info) = cached {
            let (_, dec_name) = derive_output_filenames(&info.file_name, fw, region);
            let clean = if self.config.extract_to_folder {
                dec_name
                    .strip_suffix(".zip")
                    .unwrap_or(&dec_name)
                    .to_owned()
            } else {
                dec_name
            };
            (clean, info.size)
        } else {
            (format!("{model}_{}_{region}", fw.replace('/', "_")), 0)
        }
    }

    fn initial_speed_config(&self) -> (bool, f32, String, Option<u64>) {
        let enabled = self.config.speed_limit_mbps > 0.0;
        let mbps = if enabled {
            self.config.speed_limit_mbps.clamp(0.01, 1024.0)
        } else {
            10.0
        };
        let input = format!("{:.0}", mbps * 1024.0);
        let bps = enabled.then(|| parse_kbps_to_bps(&input, mbps));
        (enabled, mbps, input, bps)
    }

    fn build_download_options(&self, speed_limit_bps: Option<u64>) -> DownloadOptions {
        DownloadOptions {
            output_dir: PathBuf::from(self.config.output_dir.trim()),
            connections: self.config.connections.clamp(1, 32),
            speed_limit_bps,
            verify_checksums: self.config.verify_checksums,
            decrypt_after_download: self.config.decrypt_after_download,
            delete_encrypted_after_decrypt: self.config.delete_encrypted,
            extract_to_folder: self.config.extract_to_folder,
        }
    }

    fn allocate_download_id(&self) -> u64 {
        let Ok(mut guard) = self.shared.lock() else {
            return 1;
        };
        loop {
            guard.next_download_id = guard.next_download_id.saturating_add(1).max(1);
            let candidate = guard.next_download_id;
            let conflict = guard.active_downloads.iter().any(|j| j.id == candidate)
                || guard.completed_downloads.iter().any(|r| r.id == candidate);
            if !conflict {
                return candidate;
            }
        }
    }

    fn sync_window_ui_state(&self, job_id: u64, snap: &ActiveDownloadJob) {
        if let Ok(mut guard) = self.shared.lock()
            && let Some(job) = guard.active_downloads.iter_mut().find(|j| j.id == job_id)
        {
            job.drawer_open = snap.drawer_open;
            job.selected_tab = snap.selected_tab;
            job.more_details_open = snap.more_details_open;
            job.delete_dialog_open = snap.delete_dialog_open;
            job.speed_limit_enabled = snap.speed_limit_enabled;
            job.speed_limit_mbps = snap.speed_limit_mbps;
            job.speed_limit_input = snap.speed_limit_input.clone();
        }
    }

    fn apply_window_action(&mut self, job_id: u64, action: DlWinAction, ctx: &egui::Context) {
        match action {
            DlWinAction::None => {}
            DlWinAction::Close => {
                if let Ok(mut g) = self.shared.lock() {
                    if let Some(j) = g.active_downloads.iter_mut().find(|j| j.id == job_id) {
                        j.window_open = false;
                    }
                    g.active_downloads
                        .retain(|j| !(j.id == job_id && j.is_completed()));
                }
                ctx.send_viewport_cmd_to(dl_viewport_id(job_id), ViewportCommand::Close);
            }
            DlWinAction::Pause => {
                if let Ok(mut g) = self.shared.lock()
                    && let Some(j) = g.active_downloads.iter_mut().find(|j| j.id == job_id)
                {
                    j.handle.pause();
                    j.paused = true;
                    j.bytes_per_sec = 0;
                    for w in &mut j.workers {
                        w.status = t(self.config.locale(), "worker.disconnected").to_owned();
                    }
                }
            }
            DlWinAction::Resume => self.resume_download_job(job_id, ctx),
            DlWinAction::Cancel => {
                if let Ok(mut g) = self.shared.lock() {
                    if let Some(j) = g.active_downloads.iter_mut().find(|j| j.id == job_id) {
                        j.canceled = true;
                        j.window_open = false;
                        j.handle.cancel();
                    }
                    g.active_downloads
                        .retain(|j| !(j.id == job_id && !j.is_running()));
                }
                ctx.send_viewport_cmd_to(dl_viewport_id(job_id), ViewportCommand::Close);
            }
            DlWinAction::OpenFolder(path) => {
                if let Err(err) = open_folder_in_os(&path) {
                    self.toast.show_message(ctx, format!("{err}"), 2.4);
                }
            }
            DlWinAction::RemoveHistory | DlWinAction::DeleteFiles => {
                let delete_files = matches!(action, DlWinAction::DeleteFiles);
                self.remove_download_record(job_id, delete_files);
                ctx.send_viewport_cmd_to(dl_viewport_id(job_id), ViewportCommand::Close);
            }
        }
    }

    fn remove_download_record(&self, job_id: u64, delete_files: bool) {
        let Ok(mut g) = self.shared.lock() else {
            return;
        };
        if let Some(target) = g.active_downloads.iter().find(|j| j.id == job_id).cloned() {
            if delete_files && let Some(ref out_path) = target.completed_output {
                if out_path.is_dir() {
                    let _ = std::fs::remove_dir_all(out_path);
                } else if out_path.is_file() {
                    let _ = std::fs::remove_file(out_path);
                }
            }
            g.completed_downloads.retain(|r| {
                !(r.model == target.model
                    && r.region == target.region
                    && r.fw_string == target.fw_string
                    && r.file_name == target.file_name)
            });
            save_downloads_history(&g.completed_downloads);
        }
        g.active_downloads.retain(|j| j.id != job_id);
    }
}

fn show_single_download_viewport(
    ctx: &egui::Context,
    locale: Locale,
    job_id: u64,
    job_snap: &mut ActiveDownloadJob,
) -> (DlWinAction, bool) {
    let win_title = if job_snap.file_name.trim().is_empty() {
        tf(
            locale,
            "downloads.win.title_fallback",
            &[("fw", &job_snap.fw_string)],
        )
    } else {
        job_snap.file_name.clone()
    };
    let dialog_body = win_title.clone();
    let builder = ViewportBuilder::default()
        .with_title(win_title)
        .with_decorations(false)
        .with_inner_size([680.0, 520.0])
        .with_min_inner_size([560.0, 420.0]);

    let mut action = DlWinAction::None;
    let mut body_action = DlWinAction::None;
    let mut speed_changed = false;

    ctx.show_viewport_immediate(dl_viewport_id(job_id), builder, |ui, _class| {
        let p = theme_from_ui(ui).palette;
        apply_borderless_window_resize(ui.ctx(), &p);
        if ui.ctx().input(|i| i.viewport().close_requested()) {
            action = DlWinAction::Close;
        }
        if job_snap.is_running() {
            ui.ctx().request_repaint_after(Duration::from_millis(200));
        }

        let dl_tab = t(locale, "downloads.win.tab_download");
        let entries = [
            DrawerEntry::item(0, dl_tab, TwoUiIcon::Download),
            DrawerEntry::item(
                1,
                t(locale, "downloads.win.tab_limit_speed"),
                TwoUiIcon::Speed,
            ),
        ];
        TwoUiDrawer::new(
            &format!("asgard_dl_drawer_{job_id}"),
            dl_tab,
            &entries,
            &mut job_snap.selected_tab,
        )
        .rail_on_wide(true)
        .show(ui, &mut job_snap.drawer_open, None);

        let (header_title, header_sub) = header_for_job(job_snap, locale);
        let sid = format!("asgard_dl_scaffold_{job_id}");
        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(p.round_and_bg))
            .show(ui, |ui| {
                let s_rect = ui.available_rect_before_wrap();
                let mut hidden_below = 0.0_f32;
                let resp = TwoUiScaffold::new(&sid, header_title)
                    .subtitle(header_sub.as_deref())
                    .nav_button(ScaffoldNavButton::DrawerMenu)
                    .window_controls(true)
                    .show(
                        ui,
                        |_| {},
                        |b| {
                            let clip = b.clip_rect();
                            if job_snap.selected_tab == 1 {
                                speed_changed |= render_limit_speed_tab(b, locale, job_snap, &p);
                            } else {
                                render_download_tab(b, locale, job_snap, &p, &mut body_action);
                            }
                            b.add_space(24.0);
                            hidden_below = (b.cursor().top() - clip.bottom()).max(0.0);
                        },
                    );
                paint_scaffold_edge_fades(ui, &sid, s_rect, p.round_and_bg, hidden_below);
                if resp.nav_clicked {
                    job_snap.drawer_open = !job_snap.drawer_open;
                }
            });

        if let Some(choice) = TwoUiDialog::new(
            &format!("asgard_dl_del_dlg_{job_id}"),
            t(locale, "downloads.win.delete_title"),
        )
        .width(450.0)
        .body(&dialog_body)
        .action(DialogAction::cancel(t(locale, "common.cancel")))
        .action(DialogAction::primary(t(
            locale,
            "downloads.win.remove_history",
        )))
        .action(DialogAction::destructive(t(
            locale,
            "downloads.win.delete_file",
        )))
        .show(ui.ctx(), &mut job_snap.delete_dialog_open, |_| {})
        {
            match choice {
                1 => body_action = DlWinAction::RemoveHistory,
                2 => body_action = DlWinAction::DeleteFiles,
                _ => {}
            }
        }
    });

    if !matches!(body_action, DlWinAction::None) {
        action = body_action;
    }
    (action, speed_changed)
}
