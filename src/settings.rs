//! Persistent application preferences stored as a freedesktop KeyFile under
//! `$XDG_CONFIG_HOME/io.github.meridian_de.locus/settings.conf`.

use crate::config;
use meridian_desktop::KeyFile;
use std::path::{Path, PathBuf};
use std::{env, fs};

const GROUP: &str = "Locus";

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

    pub fn save(&self) {
        if let Some(path) = Self::path() {
            self.save_to(&path);
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_settings() {
        let dir = env::temp_dir().join(format!("locus-settings-{}", std::process::id()));
        let path = dir.join("settings.conf");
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
}
