//! Scoped progress adapter bridging `samloader-odin v3.0.1` events to UI callbacks.

use std::sync::Mutex;

use samloader_odin::{FlashEvent, FlashProgress};

use crate::device::DownloadModeSnapshot;

/// High-level stages emitted during a firmware flash workflow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FlashStage {
    #[default]
    Idle,
    VerifyingMd5,
    Preparing,
    Connecting,
    Handshake,
    Flashing,
    Rebooting,
    Completed,
    Failed,
}

impl FlashStage {
    pub fn label(self) -> &'static str {
        match self {
            Self::Idle => "Ready",
            Self::VerifyingMd5 => "Verifying MD5",
            Self::Preparing => "Preparing firmware",
            Self::Connecting => "Connecting",
            Self::Handshake => "Starting flash session",
            Self::Flashing => "Flashing",
            Self::Rebooting => "Rebooting device",
            Self::Completed => "Completed",
            Self::Failed => "Failed",
        }
    }
}

/// Event stream emitted to the desktop UI during flashing or MD5 verification.
#[derive(Debug, Clone)]
pub enum FlashProgressEvent {
    Stage(FlashStage),
    Log(String),
    DeviceInfo(DownloadModeSnapshot),
    FlashTotal { total_bytes: u64, partitions: usize },
    PartitionStart { name: String, size: u64 },
    PartitionDone(String),
    BytesProgress { current: u64, total: u64 },
    Md5Start { name: String, size: u64 },
    Md5Done(String),
}

struct ReportState {
    sink: Box<dyn FnMut(FlashProgressEvent) + Send>,
    in_flash_phase: bool,
    any_partition_started: bool,
    flash_done: u64,
    flash_total: u64,
    part_uncompressed: u64,
    part_wire_total: u64,
    part_wire_sent: u64,
    md5_done: u64,
    md5_total: u64,
}

impl ReportState {
    fn new(sink: Box<dyn FnMut(FlashProgressEvent) + Send>) -> Self {
        Self {
            sink,
            in_flash_phase: false,
            any_partition_started: false,
            flash_done: 0,
            flash_total: 0,
            part_uncompressed: 0,
            part_wire_total: 0,
            part_wire_sent: 0,
            md5_done: 0,
            md5_total: 0,
        }
    }

    fn emit(&mut self, ev: FlashProgressEvent) {
        (self.sink)(ev);
    }

    fn log(&mut self, msg: impl Into<String>) {
        self.emit(FlashProgressEvent::Log(msg.into()));
    }

    fn handle_event(&mut self, event: FlashEvent<'_>) {
        match event {
            FlashEvent::WaitingForDevice => {
                self.emit(FlashProgressEvent::Stage(FlashStage::Connecting));
                self.log("Waiting for Download Mode device...");
            }
            FlashEvent::HandshakeStart => {
                self.emit(FlashProgressEvent::Stage(FlashStage::Handshake));
                self.log("Initializing flash protocol...");
            }
            FlashEvent::HandshakeEnd => self.log("Handshake OK"),
            FlashEvent::SessionStart => self.log("Starting flash session..."),
            FlashEvent::SessionSetup => self.log("Setting up device session..."),
            FlashEvent::SessionReady => self.log("Session ready"),
            FlashEvent::SessionEnd => self.log("Ending session..."),
            FlashEvent::Reboot { download } => {
                self.emit(FlashProgressEvent::Stage(FlashStage::Rebooting));
                let msg = if download {
                    "Rebooting to Download Mode..."
                } else {
                    "Rebooting device..."
                };
                self.log(msg);
            }
            other => self.handle_transfer_event(other),
        }
    }

    fn handle_transfer_event(&mut self, event: FlashEvent<'_>) {
        match event {
            FlashEvent::FlashStart {
                total_bytes,
                partitions,
            } => {
                self.in_flash_phase = true;
                self.flash_done = 0;
                self.flash_total = total_bytes;
                self.emit(FlashProgressEvent::Stage(FlashStage::Flashing));
                self.emit(FlashProgressEvent::FlashTotal {
                    total_bytes,
                    partitions,
                });
                self.emit(FlashProgressEvent::BytesProgress {
                    current: 0,
                    total: total_bytes,
                });
            }
            FlashEvent::PartitionStart {
                name,
                uncompressed_size,
                transfer_size,
            } => {
                self.any_partition_started = true;
                self.part_uncompressed = uncompressed_size;
                self.part_wire_total = transfer_size.max(1);
                self.part_wire_sent = 0;
                self.emit(FlashProgressEvent::PartitionStart {
                    name: name.to_owned(),
                    size: uncompressed_size,
                });
                self.log(format!("Flashing {name}..."));
            }
            FlashEvent::PartitionEnd(name) => {
                self.flash_done = self
                    .flash_done
                    .saturating_add(self.part_uncompressed)
                    .min(self.flash_total);
                self.emit(FlashProgressEvent::BytesProgress {
                    current: self.flash_done,
                    total: self.flash_total,
                });
                self.emit(FlashProgressEvent::PartitionDone(name.to_owned()));
            }
            FlashEvent::PartitionFail(name) => self.log(format!("{name} failed")),
            FlashEvent::Md5Start { name, size } => {
                self.in_flash_phase = false;
                self.md5_done = 0;
                self.md5_total = size.max(1);
                self.emit(FlashProgressEvent::Stage(FlashStage::VerifyingMd5));
                self.emit(FlashProgressEvent::Md5Start {
                    name: name.to_owned(),
                    size,
                });
                self.log(format!("Verifying MD5 for {name}..."));
            }
            FlashEvent::Md5End(name) => {
                self.emit(FlashProgressEvent::Md5Done(name.to_owned()));
                self.log(format!("MD5 OK: {name}"));
            }
            FlashEvent::Md5Fail(name) => self.log(format!("MD5 mismatch: {name}")),
            _ => {}
        }
    }
}

/// Scoped `FlashProgress` implementation used with `samloader_odin::with_progress`.
pub(crate) struct AsgardFlashReporter {
    state: Mutex<ReportState>,
}

impl AsgardFlashReporter {
    pub(crate) fn new<F>(sink: F) -> Self
    where
        F: FnMut(FlashProgressEvent) + Send + 'static,
    {
        Self {
            state: Mutex::new(ReportState::new(Box::new(sink))),
        }
    }

    pub(crate) fn emit(&self, ev: FlashProgressEvent) {
        if let Ok(mut guard) = self.state.lock() {
            (guard.sink)(ev);
        }
    }

    pub(crate) fn has_started_writing(&self) -> bool {
        self.state
            .lock()
            .map(|guard| guard.any_partition_started)
            .unwrap_or(false)
    }
}

impl FlashProgress for AsgardFlashReporter {
    fn inc(&self, bytes: u64) {
        let Ok(mut st) = self.state.lock() else {
            return;
        };
        if st.in_flash_phase {
            st.part_wire_sent = st.part_wire_sent.saturating_add(bytes);
            let scaled = if st.part_wire_total > 0 {
                (u128::from(st.part_wire_sent) * u128::from(st.part_uncompressed)
                    / u128::from(st.part_wire_total)) as u64
            } else {
                0
            };
            let total = st.flash_total;
            let cur = st
                .flash_done
                .saturating_add(scaled.min(st.part_uncompressed))
                .min(total);
            st.emit(FlashProgressEvent::BytesProgress {
                current: cur,
                total,
            });
        } else if st.md5_total > 0 {
            let total = st.md5_total;
            st.md5_done = st.md5_done.saturating_add(bytes).min(total);
            let current = st.md5_done;
            st.emit(FlashProgressEvent::BytesProgress { current, total });
        }
    }

    fn eprintln(&self, msg: &str) {
        self.emit(FlashProgressEvent::Log(msg.to_owned()));
    }

    fn on_event(&self, event: FlashEvent<'_>) {
        if let Ok(mut st) = self.state.lock() {
            st.handle_event(event);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    #[test]
    fn reporter_scales_compressed_partition_progress_and_tracks_writes() {
        let events = Arc::new(Mutex::new(Vec::new()));
        let captured = Arc::clone(&events);
        let reporter = AsgardFlashReporter::new(move |ev| {
            captured.lock().expect("lock").push(ev);
        });

        assert!(!reporter.has_started_writing());
        reporter.on_event(FlashEvent::FlashStart {
            total_bytes: 1000,
            partitions: 1,
        });
        reporter.on_event(FlashEvent::PartitionStart {
            name: "SUPER",
            uncompressed_size: 1000,
            transfer_size: 500,
        });
        assert!(reporter.has_started_writing());

        reporter.inc(250);
        reporter.on_event(FlashEvent::PartitionEnd("SUPER"));

        let recorded = events.lock().expect("lock");
        let progress_vals: Vec<(u64, u64)> = recorded
            .iter()
            .filter_map(|e| match e {
                FlashProgressEvent::BytesProgress { current, total } => Some((*current, *total)),
                _ => None,
            })
            .collect();
        assert_eq!(progress_vals, vec![(0, 1000), (500, 1000), (1000, 1000)]);
    }
}
