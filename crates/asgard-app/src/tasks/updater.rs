//! Background Tokio task for checking GitHub release updates.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use asgard_core::check_app_update;

use crate::state::SharedUiState;

/// Queries the latest GitHub release and updates `SharedUiState::app_update`.
pub fn spawn_check_app_update(
    rt: &tokio::runtime::Runtime,
    shared: Arc<Mutex<SharedUiState>>,
    ctx: egui::Context,
    current_version: String,
) {
    if let Ok(mut guard) = shared.lock() {
        if guard.app_update.checking {
            return;
        }
        guard.app_update.checking = true;
        guard.app_update.error = None;
    }
    ctx.request_repaint();

    rt.spawn(async move {
        let started = Instant::now();
        let res = check_app_update(&current_version).await;
        let min_anim = Duration::from_millis(350);
        if let Some(wait) = min_anim.checked_sub(started.elapsed()) {
            tokio::time::sleep(wait).await;
        }

        if let Ok(mut guard) = shared.lock() {
            guard.app_update.checking = false;
            guard.app_update.checked = true;
            match res {
                Ok(info) => {
                    guard.app_update.update_available = info.update_available;
                    guard.app_update.latest_version = Some(info.latest_version);
                    guard.app_update.release_url = Some(info.release_url);
                    guard.app_update.error = None;
                }
                Err(err) => {
                    guard.app_update.error = Some(err.to_string());
                }
            }
        }
        ctx.request_repaint();
    });
}
