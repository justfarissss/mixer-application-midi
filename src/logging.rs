//! Tiny file logger (no external logging framework, keeps the binary small).

use parking_lot::Mutex;
use std::collections::VecDeque;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

struct LogState {
    file: Option<File>,
    path: Option<PathBuf>,
    recent: VecDeque<String>,
}

static STATE: OnceLock<Mutex<LogState>> = OnceLock::new();

fn state() -> &'static Mutex<LogState> {
    STATE.get_or_init(|| {
        Mutex::new(LogState {
            file: None,
            path: None,
            recent: VecDeque::new(),
        })
    })
}

/// Start logging into `<dir>/midi-mixer-rs.log`. Rotates to `.old.log` when
/// the log grows over 2 MiB so it can never fill the disk.
pub fn init(dir: &Path) -> PathBuf {
    let log_dir = dir.join("logs");
    let _ = std::fs::create_dir_all(&log_dir);
    let path = log_dir.join("midi-mixer-rs.log");
    if let Ok(meta) = std::fs::metadata(&path) {
        if meta.len() > 2 * 1024 * 1024 {
            let old = log_dir.join("midi-mixer-rs.old.log");
            let _ = std::fs::remove_file(&old);
            let _ = std::fs::rename(&path, &old);
        }
    }
    let mut st = state().lock();
    st.path = Some(path.clone());
    st.file = OpenOptions::new().create(true).append(true).open(&path).ok();
    drop(st);
    path
}

pub fn log_path() -> Option<PathBuf> {
    state().lock().path.clone()
}

pub fn log(level: &str, message: &str) {
    let now = chrono::Local::now();
    let line = format!("[{}] [{}] {}", now.format("%Y-%m-%d %H:%M:%S%.3f"), level, message);
    {
        let mut st = state().lock();
        if let Some(f) = st.file.as_mut() {
            let _ = writeln!(f, "{line}");
        }
        if st.recent.len() >= 400 {
            st.recent.pop_front();
        }
        st.recent.push_back(line.clone());
    }
    #[cfg(debug_assertions)]
    eprintln!("{line}");
}

pub fn info(message: &str) {
    log("info", message);
}

pub fn warn(message: &str) {
    log("warn", message);
}

pub fn error(message: &str) {
    log("error", message);
}

/// Most recent log lines (up to 400) for the in-app log viewer.
pub fn recent() -> Vec<String> {
    state().lock().recent.iter().cloned().collect()
}
