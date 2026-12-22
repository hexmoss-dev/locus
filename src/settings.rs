//! Persistent application preferences stored as a freedesktop KeyFile under
//! `$XDG_CONFIG_HOME/org.hexmoss.Locus/settings.conf`.

use crate::config;
use meridian_desktop::KeyFile;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use std::{env, fs};

const GROUP: &str = "Locus";
const RESIZE_SAVE_DEBOUNCE: Duration = Duration::from_millis(300);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProcessArrangement {
    Apps,
    Tree,
    All,
}

impl ProcessArrangement {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Apps => "apps",
            Self::Tree => "tree",
            Self::All => "all",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value {
            "tree" => Self::Tree,
            "all" => Self::All,
            _ => Self::Apps,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GraphRange {
    OneMinute,
    TwoMinutes,
    FiveMinutes,
}

impl GraphRange {
    pub fn seconds(self) -> u64 {
        match self {
            Self::OneMinute => 60,
            Self::TwoMinutes => 120,
            Self::FiveMinutes => 300,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::OneMinute => "1min",
            Self::TwoMinutes => "2min",
            Self::FiveMinutes => "5min",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value {
            "2min" => Self::TwoMinutes,
            "5min" => Self::FiveMinutes,
            _ => Self::OneMinute,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub resources_interval: u32,
    pub processes_interval: u32,
    pub binary_units: bool,
    pub show_all_processes: bool,
    pub arrangement: ProcessArrangement,
    pub graph_range: GraphRange,
    pub window_width: u32,
    pub window_height: u32,
    pub window_maximized: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            resources_interval: 2,
            processes_interval: 2,
            binary_units: true,
            show_all_processes: true,
            arrangement: ProcessArrangement::Apps,
            graph_range: GraphRange::OneMinute,
            window_width: 1040,
            window_height: 720,
            window_maximized: false,
        }
    }
}

impl Settings {
    pub fn path() -> Option<PathBuf> {
        let base = env::var_os("XDG_CONFIG_HOME")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
        Some(base.join(config::APP_ID).join("settings.conf"))
    }

    pub fn load() -> Self {
        Self::path()
            .map(|path| Self::load_from(&path))
            .unwrap_or_default()
    }

    pub fn load_from(path: &Path) -> Self {
        let Ok(file) = KeyFile::load(path) else {
            return Self::default();
        };
        let mut settings = Self::default();
        if let Some(value) = file.uint64(GROUP, "resources-update-interval") {
            settings.resources_interval = u32::try_from(value).unwrap_or(2).clamp(1, 10);
        }
        if let Some(value) = file.uint64(GROUP, "processes-update-interval") {
            settings.processes_interval = u32::try_from(value).unwrap_or(2).clamp(1, 10);
        }
        if let Some(value) = file.boolean(GROUP, "binary-units") {
            settings.binary_units = value;
        }
        if let Some(value) = file.boolean(GROUP, "show-all-processes") {
            settings.show_all_processes = value;
        }
        if let Some(value) = file.string(GROUP, "process-arrangement") {
            settings.arrangement = ProcessArrangement::parse(&value);
        }
        if let Some(value) = file.string(GROUP, "graph-range") {
            settings.graph_range = GraphRange::parse(&value);
        }
        if let Some(value) = file.uint64(GROUP, "window-width") {
            settings.window_width = u32::try_from(value).unwrap_or(1040).clamp(360, 4096);
        }
        if let Some(value) = file.uint64(GROUP, "window-height") {
            settings.window_height = u32::try_from(value).unwrap_or(720).clamp(294, 4096);
        }
        if let Some(value) = file.boolean(GROUP, "window-maximized") {
            settings.window_maximized = value;
        }
        settings
    }

    pub fn save_to(&self, path: &Path) {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let mut file = KeyFile::load(path).unwrap_or_default();
        file.set_uint64(
            GROUP,
            "resources-update-interval",
            u64::from(self.resources_interval),
        );
        file.set_uint64(
            GROUP,
            "processes-update-interval",
            u64::from(self.processes_interval),
        );
        file.set_boolean(GROUP, "binary-units", self.binary_units);
        file.set_boolean(GROUP, "show-all-processes", self.show_all_processes);
        file.set_string(GROUP, "process-arrangement", self.arrangement.as_str());
        file.set_string(GROUP, "graph-range", self.graph_range.as_str());
        file.set_uint64(GROUP, "window-width", u64::from(self.window_width));
        file.set_uint64(GROUP, "window-height", u64::from(self.window_height));
        file.set_boolean(GROUP, "window-maximized", self.window_maximized);
        let _ = file.save(path);
    }
}

struct WriterState {
    pending: Option<Settings>,
    deadline: Option<Instant>,
    closed: bool,
}

/// Coalesced background writer for [`Settings`] that debounces rapid resize updates off
/// the UI thread and flushes any pending snapshot before dropping.
pub struct SettingsWriter {
    path: Option<PathBuf>,
    debounce: Duration,
    shared: Arc<(Mutex<WriterState>, Condvar)>,
    worker: Option<JoinHandle<()>>,
}

impl SettingsWriter {
    pub fn new() -> Self {
        Self::with_path(Settings::path(), RESIZE_SAVE_DEBOUNCE)
    }

    #[cfg(feature = "demo")]
    pub fn disabled() -> Self {
        Self::with_path(None, RESIZE_SAVE_DEBOUNCE)
    }

    pub fn with_path(path: Option<PathBuf>, debounce: Duration) -> Self {
        Self {
            path,
            debounce,
            shared: Arc::new((
                Mutex::new(WriterState {
                    pending: None,
                    deadline: None,
                    closed: false,
                }),
                Condvar::new(),
            )),
            worker: None,
        }
    }

    /// Schedules a debounced off-thread write (for high-frequency window geometry events).
    pub fn schedule(&mut self, settings: Settings) {
        self.enqueue(settings, self.debounce);
    }

    /// Writes `settings` off-thread as soon as the worker wakes (for discrete preference changes).
    pub fn save(&mut self, settings: Settings) {
        self.enqueue(settings, Duration::ZERO);
    }

    fn enqueue(&mut self, settings: Settings, delay: Duration) {
        let Some(path) = self.path.clone() else {
            return;
        };
        if self.worker.is_none() {
            let shared = Arc::clone(&self.shared);
            self.worker = Some(thread::spawn(move || writer_loop(&path, &shared)));
        }
        let (lock, wake) = &*self.shared;
        let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
        state.pending = Some(settings);
        state.deadline = Some(Instant::now() + delay);
        wake.notify_one();
    }
}

impl Drop for SettingsWriter {
    fn drop(&mut self) {
        let Some(handle) = self.worker.take() else {
            return;
        };
        let (lock, wake) = &*self.shared;
        {
            let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
            state.closed = true;
            wake.notify_one();
        }
        let _ = handle.join();
    }
}

fn writer_loop(path: &Path, shared: &(Mutex<WriterState>, Condvar)) {
    let (lock, wake) = shared;
    let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
    loop {
        if let Some(deadline) = state.deadline
            && !state.closed
        {
            let now = Instant::now();
            if now < deadline {
                let (next, _) = wake
                    .wait_timeout(state, deadline - now)
                    .unwrap_or_else(|e| e.into_inner());
                state = next;
                continue;
            }
        }
        if let Some(settings) = state.pending.take() {
            state.deadline = None;
            drop(state);
            settings.save_to(path);
            state = lock.lock().unwrap_or_else(|e| e.into_inner());
            continue;
        }
        if state.closed {
            break;
        }
        state = wake.wait(state).unwrap_or_else(|e| e.into_inner());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn temp_settings_path(tag: &str) -> (PathBuf, PathBuf) {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = env::temp_dir().join(format!("locus-settings-{tag}-{}-{n}", std::process::id()));
        (dir.join("settings.conf"), dir)
    }

    #[test]
    fn round_trips_settings() {
        let (path, dir) = temp_settings_path("roundtrip");
        let original = Settings {
            resources_interval: 1,
            processes_interval: 5,
            binary_units: false,
            show_all_processes: false,
            arrangement: ProcessArrangement::Tree,
            graph_range: GraphRange::FiveMinutes,
            window_width: 1200,
            window_height: 820,
            window_maximized: true,
        };
        original.save_to(&path);
        assert_eq!(Settings::load_from(&path), original);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn writer_coalesces_rapid_updates_off_thread() {
        let (path, dir) = temp_settings_path("coalesce");
        let mut writer = SettingsWriter::with_path(Some(path.clone()), Duration::from_millis(40));
        for width in 900..=920 {
            writer.schedule(Settings {
                window_width: width,
                window_height: 700,
                ..Settings::default()
            });
        }
        assert!(
            !path.exists(),
            "debounced schedule should not write synchronously on the caller thread"
        );
        let deadline = Instant::now() + Duration::from_secs(2);
        while !path.exists() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        assert!(path.exists(), "debounced write should flush after settle");
        assert_eq!(Settings::load_from(&path).window_width, 920);
        drop(writer);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn writer_flushes_pending_geometry_on_drop() {
        let (path, dir) = temp_settings_path("drop-flush");
        let expected = Settings {
            window_width: 1440,
            window_height: 900,
            window_maximized: true,
            ..Settings::default()
        };
        {
            let mut writer = SettingsWriter::with_path(Some(path.clone()), Duration::from_secs(30));
            writer.schedule(expected.clone());
            assert!(!path.exists());
        }
        assert_eq!(Settings::load_from(&path), expected);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn writer_save_writes_promptly_without_debounce() {
        let (path, dir) = temp_settings_path("immediate");
        let mut writer = SettingsWriter::with_path(Some(path.clone()), Duration::from_secs(30));
        let expected = Settings {
            binary_units: false,
            ..Settings::default()
        };
        writer.save(expected.clone());
        let deadline = Instant::now() + Duration::from_secs(2);
        while !path.exists() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        assert!(
            path.exists(),
            "discrete save should not wait for resize debounce"
        );
        assert_eq!(Settings::load_from(&path), expected);
        drop(writer);
        let _ = fs::remove_dir_all(dir);
    }
}
