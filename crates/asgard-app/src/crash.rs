//! Panic hook, crash-log persistence, and isolated Windows SEH exception filter.

use std::sync::atomic::{AtomicBool, Ordering};

use asgard_core::APP_NAME;

static FATAL_SHOWN: AtomicBool = AtomicBool::new(false);

const CRASH_LOG_FILE: &str = "asgard-crash.log";

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    use std::io::Write as _;

    use super::CRASH_LOG_FILE;

    #[repr(C)]
    struct ExceptionRecord {
        exception_code: u32,
        _exception_flags: u32,
        _exception_record: *const ExceptionRecord,
        exception_address: *const c_void,
        _number_parameters: u32,
    }

    #[repr(C)]
    struct ExceptionPointers {
        exception_record: *const ExceptionRecord,
        _context_record: *const c_void,
    }

    type UnhandledExceptionFilter = unsafe extern "system" fn(*const ExceptionPointers) -> i32;

    unsafe extern "system" {
        fn SetUnhandledExceptionFilter(
            filter: Option<UnhandledExceptionFilter>,
        ) -> Option<UnhandledExceptionFilter>;
        fn SetThreadStackGuarantee(stack_size_in_bytes: *mut u32) -> i32;
    }

    fn extract_code_addr(info: *const ExceptionPointers) -> (u32, usize) {
        if !info.is_null() {
            unsafe {
                let rec = (*info).exception_record;
                if !rec.is_null() {
                    return ((*rec).exception_code, (*rec).exception_address as usize);
                }
            }
        }
        (0, 0)
    }

    unsafe extern "system" fn exception_filter(info: *const ExceptionPointers) -> i32 {
        let (code, addr) = extract_code_addr(info);
        let mut buf = [0u8; 96];
        let mut cur = std::io::Cursor::new(&mut buf[..]);
        let _ = write!(
            cur,
            "Windows unhandled exception 0x{code:08X} at 0x{addr:016X}"
        );
        let len = cur.position() as usize;
        if let Ok(msg) = std::str::from_utf8(&buf[..len]) {
            let _ = std::fs::write(std::env::temp_dir().join(CRASH_LOG_FILE), msg);
        }
        0
    }

    pub(super) fn install() {
        unsafe {
            let mut guarantee: u32 = 65_536;
            let _ = SetThreadStackGuarantee(&mut guarantee);
            let _ = SetUnhandledExceptionFilter(Some(exception_filter));
        }
    }
}

/// Writes crash details to the temp log, prints to stderr, and shows one fatal error dialog.
pub fn report_fatal(title: &str, details: &str) {
    let mut saved_paths = Vec::new();
    let temp_log = std::env::temp_dir().join(CRASH_LOG_FILE);
    if std::fs::write(&temp_log, details).is_ok() {
        saved_paths.push(temp_log.display().to_string());
    }
    eprintln!("{title}:\n{details}");

    if !FATAL_SHOWN.swap(true, Ordering::SeqCst) {
        let preview: String = details.chars().take(900).collect();
        let body = if saved_paths.is_empty() {
            preview
        } else {
            format!("{preview}\n\nLog:\n{}", saved_paths.join("\n"))
        };
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title(title)
            .set_description(&body)
            .set_buttons(rfd::MessageButtons::Ok)
            .show();
    }
}

/// Installs platform unhandled-exception handling and the Rust panic reporting hook.
pub fn install_crash_handler() {
    #[cfg(windows)]
    win::install();

    std::panic::set_hook(Box::new(|info| {
        let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_owned()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "Unknown panic".to_owned()
        };
        let loc = info.location().map_or_else(
            || "unknown location".to_owned(),
            |l| format!("{}:{}:{}", l.file(), l.line(), l.column()),
        );
        let base_msg = format!("Panic at {loc}:\n{payload}");
        let _ = std::fs::write(std::env::temp_dir().join(CRASH_LOG_FILE), &base_msg);
        let bt = std::backtrace::Backtrace::force_capture();
        let details = format!("{base_msg}\n\nBacktrace:\n{bt}");
        report_fatal(&format!("{APP_NAME} — Fatal Error"), &details);
    }));
}
