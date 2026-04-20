use crate::storage;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

static LOG_PATH: OnceLock<PathBuf> = OnceLock::new();

pub fn init() -> PathBuf {
    let path = LOG_PATH.get_or_init(default_log_path).clone();
    ensure_parent_dir(&path);
    install_panic_hook();
    log_info(&format!("Diagnostics initialized at {}", path.display()));
    path
}

pub fn log_info(message: &str) {
    write_log_line("INFO", message);
}

pub fn log_error(message: &str) {
    write_log_line("ERROR", message);
}

pub fn log_path() -> PathBuf {
    LOG_PATH.get_or_init(default_log_path).clone()
}

fn default_log_path() -> PathBuf {
    storage::app_data_dir().join("logs").join("appmgr.log")
}

fn ensure_parent_dir(path: &PathBuf) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
}

fn write_log_line(level: &str, message: &str) {
    let path = LOG_PATH.get_or_init(default_log_path).clone();
    ensure_parent_dir(&path);

    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or_default();

    let line = format!("[{timestamp}] {level}: {message}\n");
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = file.write_all(line.as_bytes());
    }
}

fn install_panic_hook() {
    let existing = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic_info| {
        let location = panic_info
            .location()
            .map(|location| format!("{}:{}", location.file(), location.line()))
            .unwrap_or_else(|| "unknown location".to_owned());
        let payload = if let Some(message) = panic_info.payload().downcast_ref::<&str>() {
            (*message).to_owned()
        } else if let Some(message) = panic_info.payload().downcast_ref::<String>() {
            message.clone()
        } else {
            "unknown panic payload".to_owned()
        };

        let combined = format!("Application panicked at {location}: {payload}");
        log_error(&combined);
        show_fatal_message("Desktop Organizer crashed", &format!("{combined}\n\nLog: {}", log_path().display()));
        existing(panic_info);
    }));
}

pub fn show_fatal_message(title: &str, message: &str) {
    #[cfg(target_os = "windows")]
    {
        use windows::core::PCWSTR;
        use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};

        let title_wide = to_wide(title);
        let message_wide = to_wide(message);
        unsafe {
            let _ = MessageBoxW(
                None,
                PCWSTR(message_wide.as_ptr()),
                PCWSTR(title_wide.as_ptr()),
                MB_OK | MB_ICONERROR,
            );
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (title, message);
    }
}

#[cfg(target_os = "windows")]
fn to_wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}
