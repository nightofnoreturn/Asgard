//! Isolated OS sleep-inhibition guard held for the duration of a flash operation.

#[cfg(target_os = "windows")]
mod sys {
    use std::sync::mpsc;
    use std::thread::JoinHandle;

    const ES_CONTINUOUS: u32 = 0x8000_0000;
    const ES_SYSTEM_REQUIRED: u32 = 0x0000_0001;
    const ES_DISPLAY_REQUIRED: u32 = 0x0000_0002;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetThreadExecutionState(es_flags: u32) -> u32;
    }

    pub(crate) struct SystemWakeLock {
        stop_tx: Option<mpsc::Sender<()>>,
        join: Option<JoinHandle<()>>,
    }

    impl SystemWakeLock {
        pub(crate) fn acquire() -> Self {
            let (stop_tx, stop_rx) = mpsc::channel();
            // Dedicated thread keeps Win32 per-thread execution state active across async awaits.
            let join = std::thread::Builder::new()
                .name("asgard-wakelock".to_owned())
                .spawn(move || {
                    unsafe {
                        let _ = SetThreadExecutionState(
                            ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED,
                        );
                    }
                    let _ = stop_rx.recv();
                    unsafe {
                        let _ = SetThreadExecutionState(ES_CONTINUOUS);
                    }
                })
                .ok();
            Self {
                stop_tx: Some(stop_tx),
                join,
            }
        }
    }

    impl Drop for SystemWakeLock {
        fn drop(&mut self) {
            drop(self.stop_tx.take());
            if let Some(handle) = self.join.take() {
                let _ = handle.join();
            }
        }
    }
}

#[cfg(target_os = "linux")]
mod sys {
    use std::process::{Child, Command, Stdio};

    pub(crate) struct SystemWakeLock {
        child: Option<Child>,
    }

    impl SystemWakeLock {
        pub(crate) fn acquire() -> Self {
            let child = Command::new("systemd-inhibit")
                .args([
                    "--what=idle:sleep",
                    "--who=Asgard",
                    "--why=Flashing device firmware",
                    "--mode=block",
                    "cat",
                ])
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .ok();
            Self { child }
        }
    }

    impl Drop for SystemWakeLock {
        fn drop(&mut self) {
            if let Some(mut child) = self.child.take() {
                drop(child.stdin.take());
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
mod sys {
    pub(crate) struct SystemWakeLock;

    impl SystemWakeLock {
        pub(crate) fn acquire() -> Self {
            Self
        }
    }
}

pub(crate) use sys::SystemWakeLock;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_wake_lock_is_send_and_drops_cleanly() {
        fn assert_send<T: Send>() {}
        assert_send::<SystemWakeLock>();

        let lock = SystemWakeLock::acquire();
        drop(lock);
    }
}
