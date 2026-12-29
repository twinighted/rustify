//! The run log: a few lines about each run, for the times when the window never comes back and
//! nothing else is left to look at. It is written to `run.log` in the data directory
//! (`%LOCALAPPDATA%\rustify\run.log` on Windows) and flushed after every line. A panic is
//! written there too, with its place and message, because a release window has no console to
//! show it. The file is small and only grows by a few lines per run.
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

static FILE: OnceLock<Mutex<Option<File>>> = OnceLock::new();
static START: OnceLock<Instant> = OnceLock::new();

/// A run that finds the file larger than this starts a new one; the last one is kept as `run.old.log`.
const KEEP: u64 = 128 * 1024;
/// The longest line kept; a long message is cut there.
const MOST: usize = 600;

/// The file of the log, next to the settings.
pub fn path() -> PathBuf {
    crate::user_data::data_dir().join("run.log")
}

/// One line of the log as it is written: the time since the start of the run, then the text.
fn row(at: f64, what: &str) -> String {
    let mut text: String = what.chars().map(|c| if c == '\n' || c == '\r' { ' ' } else { c }).collect();
    if text.len() > MOST {
        let mut cut = MOST;
        while !text.is_char_boundary(cut) {
            cut -= 1;
        }
        text.truncate(cut);
    }
    format!("{at:>8.3}s {text}\n")
}

/// Opens the log for this run and sends every panic into it. Call it first thing in `main`.
pub fn open() {
    let _ = START.set(Instant::now());
    let file = path();
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if std::fs::metadata(&file).is_ok_and(|m| m.len() > KEEP) {
        let _ = std::fs::rename(&file, file.with_extension("old.log"));
    }
    let opened = OpenOptions::new().create(true).append(true).open(&file).ok();
    let _ = FILE.set(Mutex::new(opened));
    std::panic::set_hook(Box::new(|info| {
        let place = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_default();
        let text = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| (*s).to_owned())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "unknown panic".to_owned());
        line(&format!("PANIC at {place}: {text}"));
        // The frames of the app itself, the host and the standard library's first few, so the
        // place is clear without a debugger.
        let trace = std::backtrace::Backtrace::force_capture().to_string();
        let mut kept = 0;
        for frame in trace.lines() {
            let own = frame.contains("rustify") || frame.contains("rust_glass") || frame.contains("Rustify");
            let first = kept < 3 && frame.trim_start().starts_with(|c: char| c.is_ascii_digit());
            if (own || first) && kept < 30 {
                line(&format!("  {frame}"));
                kept += 1;
            }
        }
    }));
    #[cfg(windows)]
    crash_filter::install();
}

/// A crash (an access violation or another fatal fault) is not a panic, so the hook above never
/// sees it. This filter writes the exception code and the address into the log first, so the
/// last lines of the log say where it happened.
#[cfg(windows)]
mod crash_filter {
    use super::line;

    #[repr(C)]
    struct ExceptionRecord {
        code: u32,
        flags: u32,
        record: *mut ExceptionRecord,
        address: *mut core::ffi::c_void,
        number_parameters: u32,
        info: [usize; 15],
    }

    #[repr(C)]
    struct ExceptionPointers {
        record: *mut ExceptionRecord,
        context: *mut core::ffi::c_void,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn SetUnhandledExceptionFilter(
            filter: Option<unsafe extern "system" fn(*mut ExceptionPointers) -> i32>,
        ) -> *mut core::ffi::c_void;
    }

    unsafe extern "system" fn filter(what: *mut ExceptionPointers) -> i32 {
        if !what.is_null() {
            let record = unsafe { (*what).record };
            if !record.is_null() {
                let (code, address) = unsafe { ((*record).code, (*record).address as usize) };
                line(&format!("CRASH: exception {code:#010x} at {address:#x}"));
            }
        }
        0 // EXCEPTION_CONTINUE_SEARCH: the system still handles it as usual.
    }

    pub fn install() {
        unsafe {
            SetUnhandledExceptionFilter(Some(filter));
        }
    }
}

/// Writes one line to the log and flushes it. Safe to call from any thread.
pub fn line(what: &str) {
    let at = START.get().map_or(0.0, |s| s.elapsed().as_secs_f64());
    let row = row(at, what);
    let slot = FILE.get_or_init(|| Mutex::new(None));
    match slot.lock() {
        Ok(mut guard) => {
            if let Some(file) = guard.as_mut() {
                let _ = file.write_all(row.as_bytes());
                let _ = file.flush();
            }
        }
        Err(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_always_one_line_and_short() {
        assert_eq!(row(1.5, "wake: awake=false"), "   1.500s wake: awake=false\n");
        assert_eq!(row(0.0, "two\nlines\r\nhere"), "   0.000s two lines  here\n");
        let long = row(2.0, &"x".repeat(5000));
        assert!(long.len() <= MOST + 16, "{}", long.len());
        assert!(long.ends_with('\n'), "a cut line still ends the line");
        let cut = row(2.0, &format!("{}é", "x".repeat(599)));
        assert!(cut.ends_with('\n'), "a cut in a letter of two bytes still works");
    }

    #[test]
    fn the_log_sits_next_to_the_settings() {
        let p = path();
        assert_eq!(p.file_name().unwrap(), "run.log");
        assert_eq!(p, crate::user_data::data_dir().join("run.log"));
    }
}
