//! Synthetic telemetry and startup fixtures for `--demo` screenshots without touching host
//! `/proc`, `/sys`, D-Bus, or autostart directories.

use crate::autostart;
use crate::gpu::Gpu;
use crate::procfs::Memory;
use crate::sampler::{
    App as DesktopApp, CpuDetail, Disk, FileSystem, MemoryDetail, ProcessSample, Scope, Snapshot,
    System,
};
use crate::settings::{GraphRange, ProcessArrangement, Settings};
use crate::state::{AddAppEntry, History};
use crate::systemd::BootTimes;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

const KIB: u64 = 1024;
const MIB: u64 = 1024 * KIB;
const GIB: u64 = 1024 * MIB;

const HISTORY_POINTS: usize = 60;
const DEMO_UID: u32 = 1000;

const MEM_TOTAL: u64 = 16 * GIB;
const MEM_USED_BASE: u64 = 4_187_593_114;
const MEM_CACHE: u64 = 3_650_722_202;
const SWAP_TOTAL: u64 = 8_375_186_227;

const DISK_NAME: &str = "nvme0n1";
const DISK_SIZE: u64 = 1_000_204_886_016;

const GPU_SLOT: &str = "0000:00:02.0";
const VRAM_TOTAL: u64 = 8 * GIB;
const VRAM_USED_BASE: u64 = 1_932_735_283;

pub struct DemoStartup {
    pub entries: Vec<autostart::Entry>,
    pub start_times: HashMap<String, Duration>,
    pub boot: Option<BootTimes>,
    pub slowest: Vec<(String, Duration)>,
}

pub fn settings() -> Settings {
    Settings {
        resources_interval: 1,
        processes_interval: 1,
        binary_units: true,
        show_all_processes: true,
        arrangement: ProcessArrangement::Apps,
        graph_range: GraphRange::OneMinute,
        window_width: 960,
        window_height: 640,
        window_maximized: false,
    }
}

pub fn uid() -> u32 {
    DEMO_UID
}

pub fn startup_data() -> DemoStartup {
    let entries = vec![
        autostart::Entry::demo("backup-monitor", "Backup Monitor", "drive-harddisk", true),
        autostart::Entry::demo("chat", "Chat", "internet-chat", false),
        autostart::Entry::demo("file-sync", "File Sync", "folder-sync", true),
        autostart::Entry::demo("weather-sync", "Weather Sync", "weather", true),
    ];
    let start_times = HashMap::from([
        ("backup-monitor".to_owned(), Duration::from_millis(400)),
        ("file-sync".to_owned(), Duration::from_millis(300)),
        ("weather-sync".to_owned(), Duration::from_millis(200)),
    ]);
    let boot = Some(BootTimes {
        firmware: Duration::from_millis(2400),
        loader: Duration::ZERO,
        kernel: Duration::from_millis(1800),
        system: Duration::from_millis(3600),
        session: Duration::from_millis(900),
        at: 0,
    });
    DemoStartup {
        entries,
        start_times,
        boot,
        slowest: Vec::new(),
    }
}

pub fn addable_apps(existing: &HashSet<&str>) -> Vec<AddAppEntry> {
    let candidates = [
        (
            "notes",
            "Notes",
            "Quick notes and checklists",
            "folder-notes",
        ),
        (
            "music",
            "Music",
            "Play local audio",
            "multimedia-audio-player",
        ),
        (
            "photos",
            "Photos",
            "Browse photo albums",
            "multimedia-photo-viewer",
        ),
    ];
    candidates
        .into_iter()
        .filter(|(id, ..)| !existing.contains(*id))
        .map(|(id, name, comment, icon)| AddAppEntry {
            desktop_id: format!("{id}.desktop"),
            name: name.to_owned(),
            comment: comment.to_owned(),
            icon: Some(icon.to_owned()),
        })
        .collect()
}

pub struct DemoSampler {
    step: usize,
}

impl DemoSampler {
    pub fn new() -> Self {
        Self { step: 0 }
    }

    pub fn seed_history(&mut self) -> (History, Snapshot) {
        let mut history = History::default();
        let mut latest = None;
        for step in 0..HISTORY_POINTS {
            let snap = snapshot_at(step, true, true);
            history.record(&snap);
            latest = Some(snap);
        }
        self.step = HISTORY_POINTS;
        let current = latest.expect("HISTORY_POINTS is non-zero");
        (history, current)
    }

    pub fn sample(&mut self, scope: Scope) -> Snapshot {
        let snap = snapshot_at(self.step, scope.processes, scope.filesystems);
        self.step += 1;
        snap
    }
}

fn snapshot_at(step: usize, include_processes: bool, include_filesystems: bool) -> Snapshot {
    let cores = cpu_cores_at(step);
    let cpu = cores.iter().sum::<f64>() / cores.len() as f64;
    let disk = disk_at(step);
    let system = System {
        cpu_model: Some(Arc::from("Demo CPU")),
        cpu,
        cores,
        memory: memory_at(step),
        received: 0.0,
        sent: 0.0,
        read: disk.read,
        written: disk.written,
        disks: vec![disk],
        links: Vec::new(),
        filesystems: include_filesystems.then(demo_filesystems),
        gpus: vec![gpu_at(step)],
        cpu_detail: Some(cpu_detail_at(step)),
        memory_detail: Some(MemoryDetail {
            compressed_swap: None,
            pressure: Some(0.2),
        }),
    };
    let processes = include_processes.then(|| processes_at(step));
    Snapshot {
        system,
        processes,
        unmeasured: false,
    }
}

fn cpu_cores_at(step: usize) -> Vec<f64> {
    const BASES: [f64; 8] = [30.0, 27.0, 25.0, 32.0, 24.0, 29.0, 26.0, 31.0];
    const PHASES: [f64; 8] = [0.0, 0.85, 1.7, 2.55, 3.4, 4.25, 5.1, 5.95];
    let t = step as f64;
    let shared = 4.2 * (t * 0.11).sin() + 2.0 * (t * 0.24 + 0.7).cos();
    (0..8)
        .map(|idx| {
            let phase = PHASES[idx];
            let local = 2.6 * (t * 0.19 + phase).sin() + 1.3 * (t * 0.41 + phase * 1.5).cos();
            (BASES[idx] + shared + local).clamp(20.0, 38.0)
        })
        .collect()
}

fn cpu_detail_at(step: usize) -> CpuDetail {
    let t = step as f64;
    CpuDetail {
        speed: Some(3_400_000_000.0 + 120_000_000.0 * (t * 0.15).sin()),
        temperature: Some(48.0),
        load: Some(1.42),
        processes: 148,
        threads: Some(612),
        pressure: Some(0.3),
        uptime: Some(12_840 + step as u64),
    }
}

fn memory_at(step: usize) -> Memory {
    let t = step as f64;
    let delta = (24.0 * (t * 0.09).sin() + 10.0 * (t * 0.21 + 1.0).cos()) * MIB as f64;
    let used = (MEM_USED_BASE as f64 + delta).round() as u64;
    let available = MEM_TOTAL.saturating_sub(used);
    let free = available.saturating_sub(MEM_CACHE);
    Memory {
        total: MEM_TOTAL,
        used,
        free,
        buffers: 0,
        cache: MEM_CACHE,
        available,
        committed: used + 960 * MIB,
        swap_total: SWAP_TOTAL,
        swap_used: 0,
    }
}

fn disk_at(step: usize) -> Disk {
    let t = step as f64;
    let read_wave =
        (t * 0.17).sin().max(0.0).powi(2) * 860.0 + (t * 0.41 + 1.1).cos().max(0.0) * 260.0;
    let write_wave =
        (t * 0.14 + 2.0).sin().max(0.0).powi(2) * 420.0 + (t * 0.37).cos().max(0.0) * 140.0;
    let read = (160.0 + read_wave) * KIB as f64;
    let written = (84.0 + write_wave) * KIB as f64;
    let active = ((read + written) / (260.0 * KIB as f64)).clamp(1.0, 5.0);
    Disk {
        name: Arc::from(DISK_NAME),
        model: Some(Arc::from("NVMe SSD 1 TB")),
        rotational: false,
        size: DISK_SIZE,
        read,
        written,
        active,
        response: Some(0.4),
        temperature: Some(38.0),
    }
}

fn demo_filesystems() -> Vec<FileSystem> {
    let size = 931 * GIB;
    let used = 284 * GIB;
    vec![FileSystem {
        mount_point: "/".to_owned(),
        source: "/dev/nvme0n1p2".to_owned(),
        fs_type: "btrfs".to_owned(),
        disks: vec![Arc::from(DISK_NAME)],
        size,
        used,
        available: size - used,
    }]
}

fn gpu_at(step: usize) -> Gpu {
    let t = step as f64;
    let usage =
        (27.0 + 6.5 * (t * 0.12 + 0.5).sin() + 3.0 * (t * 0.27 + 1.4).cos()).clamp(14.0, 42.0);
    let vram_delta = (14.0 * (t * 0.08 + 0.3).sin()) * MIB as f64;
    let vram_used = (VRAM_USED_BASE as f64 + vram_delta).round() as u64;
    Gpu {
        slot: Arc::from(GPU_SLOT),
        name: Some(Arc::from("Integrated Graphics")),
        usage: Some(usage),
        memory: Some((vram_used, VRAM_TOTAL)),
        temperature: Some(46.0),
        asleep: false,
        power: Some(18.0),
        clock: Some(1_150_000_000.0),
        fan: Some(820),
        engines: Vec::new(),
    }
}

struct ProcessSpec {
    app_idx: usize,
    pid: u32,
    ppid: u32,
    name: &'static str,
    command: &'static str,
    cpu: f64,
    memory_mib: u64,
    disk_kib: Option<u64>,
    gpu: Option<f64>,
}

const DEMO_APPS: [(&str, &str, &str); 8] = [
    ("org.example.Browser", "Browser", "internet-web-browser"),
    ("org.example.Photos", "Photos", "multimedia-photo-viewer"),
    ("org.example.Editor", "Editor", "accessories-text-editor"),
    ("org.example.Music", "Music", "multimedia-audio-player"),
    ("org.example.Terminal", "Terminal", "utilities-terminal"),
    ("org.example.Files", "Files", "system-file-manager"),
    ("org.example.Notes", "Notes", "folder-notes"),
    ("org.example.Settings", "Settings", "preferences-system"),
];

const DEMO_PROCESSES: [ProcessSpec; 13] = [
    ProcessSpec {
        app_idx: 0,
        pid: 2104,
        ppid: 1,
        name: "browser",
        command: "/usr/bin/browser",
        cpu: 9.8,
        memory_mib: 840,
        disk_kib: Some(320),
        gpu: Some(14.0),
    },
    ProcessSpec {
        app_idx: 0,
        pid: 2118,
        ppid: 2104,
        name: "browser-content",
        command: "/usr/bin/browser --type=content",
        cpu: 1.0,
        memory_mib: 112,
        disk_kib: Some(90),
        gpu: None,
    },
    ProcessSpec {
        app_idx: 0,
        pid: 2129,
        ppid: 2104,
        name: "browser-network",
        command: "/usr/bin/browser --type=network",
        cpu: 0.4,
        memory_mib: 92,
        disk_kib: Some(32),
        gpu: None,
    },
    ProcessSpec {
        app_idx: 1,
        pid: 2240,
        ppid: 1,
        name: "photos",
        command: "/usr/bin/photos",
        cpu: 5.8,
        memory_mib: 336,
        disk_kib: Some(164),
        gpu: Some(8.0),
    },
    ProcessSpec {
        app_idx: 1,
        pid: 2248,
        ppid: 2240,
        name: "photos-loader",
        command: "/usr/libexec/photos-loader",
        cpu: 0.6,
        memory_mib: 84,
        disk_kib: Some(48),
        gpu: None,
    },
    ProcessSpec {
        app_idx: 2,
        pid: 2310,
        ppid: 1,
        name: "editor",
        command: "/usr/bin/editor",
        cpu: 3.6,
        memory_mib: 264,
        disk_kib: Some(54),
        gpu: Some(2.0),
    },
    ProcessSpec {
        app_idx: 2,
        pid: 2319,
        ppid: 2310,
        name: "editor-lsp",
        command: "/usr/libexec/editor-lsp",
        cpu: 0.5,
        memory_mib: 96,
        disk_kib: Some(18),
        gpu: None,
    },
    ProcessSpec {
        app_idx: 3,
        pid: 2412,
        ppid: 1,
        name: "music",
        command: "/usr/bin/music",
        cpu: 2.3,
        memory_mib: 164,
        disk_kib: Some(36),
        gpu: Some(1.0),
    },
    ProcessSpec {
        app_idx: 4,
        pid: 2501,
        ppid: 1,
        name: "terminal",
        command: "/usr/bin/terminal",
        cpu: 1.1,
        memory_mib: 78,
        disk_kib: Some(12),
        gpu: Some(1.0),
    },
    ProcessSpec {
        app_idx: 4,
        pid: 2508,
        ppid: 2501,
        name: "shell",
        command: "/bin/sh",
        cpu: 0.2,
        memory_mib: 16,
        disk_kib: None,
        gpu: None,
    },
    ProcessSpec {
        app_idx: 5,
        pid: 2615,
        ppid: 1,
        name: "files",
        command: "/usr/bin/files",
        cpu: 0.9,
        memory_mib: 128,
        disk_kib: Some(24),
        gpu: None,
    },
    ProcessSpec {
        app_idx: 6,
        pid: 2704,
        ppid: 1,
        name: "notes",
        command: "/usr/bin/notes",
        cpu: 0.5,
        memory_mib: 86,
        disk_kib: None,
        gpu: None,
    },
    ProcessSpec {
        app_idx: 7,
        pid: 2811,
        ppid: 1,
        name: "settings",
        command: "/usr/bin/settings",
        cpu: 0.3,
        memory_mib: 68,
        disk_kib: None,
        gpu: None,
    },
];

fn processes_at(step: usize) -> Vec<ProcessSample> {
    let user: Arc<str> = Arc::from("alex");
    let t = step as f64;
    let apps: Vec<Arc<DesktopApp>> = DEMO_APPS
        .iter()
        .map(|&(id, name, icon)| {
            Arc::new(DesktopApp {
                id: Arc::from(id),
                name: Arc::from(name),
                icon: Some(Arc::from(icon)),
            })
        })
        .collect();

    DEMO_PROCESSES
        .iter()
        .enumerate()
        .map(|(idx, spec)| {
            let drift = 0.2 * (t * 0.18 + idx as f64 * 0.4).sin();
            ProcessSample {
                pid: spec.pid,
                ppid: spec.ppid,
                start_time: 1_200 + u64::from(spec.pid),
                app: Some(Arc::clone(&apps[spec.app_idx])),
                name: Arc::from(spec.name),
                command: Arc::from(spec.command),
                uid: DEMO_UID,
                user: Arc::clone(&user),
                cpu: (spec.cpu + drift).max(0.1),
                memory: spec.memory_mib * MIB,
                disk: spec.disk_kib.map(|k| k * KIB),
                gpu: spec.gpu,
                stopped: false,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format;

    #[test]
    fn seed_history_populates_60_seconds_with_expected_demo_hardware() {
        format::set_binary(true);
        let mut sampler = DemoSampler::new();
        let (history, snap) = sampler.seed_history();

        assert_eq!(history.cpu.window(60).len(), 60);
        assert_eq!(history.cores.len(), 8);
        for core_series in &history.cores {
            assert_eq!(core_series.window(60).len(), 60);
        }
        assert_eq!(snap.system.cpu_model.as_deref(), Some("Demo CPU"));
        assert_eq!(snap.system.cores.len(), 8);
        assert!(
            snap.system
                .cores
                .iter()
                .all(|&v| (20.0..=38.0).contains(&v))
        );

        let mem = snap.system.memory;
        assert_eq!(
            format::used_of(mem.used, mem.total),
            "3.9\u{a0}GiB of 16.0\u{a0}GiB"
        );
        assert_eq!(format::size(mem.cache), "3.4\u{a0}GiB");
        let free = mem.total.saturating_sub(mem.used).saturating_sub(mem.cache);
        assert_eq!(format::size(free), "8.7\u{a0}GiB");
        assert_eq!(
            format::used_of(mem.swap_used, mem.swap_total),
            "0 bytes of 7.8\u{a0}GiB"
        );
        assert_eq!(
            snap.system.memory_detail.as_ref().and_then(|d| d.pressure),
            Some(0.2)
        );

        assert_eq!(snap.system.disks.len(), 1);
        assert_eq!(snap.system.disks[0].name.as_ref(), "nvme0n1");
        assert_eq!(snap.system.disks[0].model.as_deref(), Some("NVMe SSD 1 TB"));
        assert_eq!(
            history.disk_read[&Arc::from("nvme0n1")].window(60).len(),
            60
        );

        assert_eq!(snap.system.gpus.len(), 1);
        let gpu = &snap.system.gpus[0];
        assert_eq!(gpu.slot.as_ref(), "0000:00:02.0");
        assert_eq!(gpu.name.as_deref(), Some("Integrated Graphics"));
        let (vram_used, vram_total) = gpu.memory.expect("demo GPU has VRAM");
        assert_eq!(
            format::used_of(vram_used, vram_total),
            "1.8\u{a0}GiB of 8.0\u{a0}GiB"
        );
        assert_eq!(gpu.temperature, Some(46.0));
        assert_eq!(gpu.power, Some(18.0));
        assert_eq!(gpu.clock, Some(1_150_000_000.0));
        assert_eq!(gpu.fan, Some(820));
        assert_eq!(history.gpu_usage[&gpu.slot].window(60).len(), 60);

        let procs = snap.processes.expect("demo seed includes processes");
        assert!(
            procs
                .iter()
                .all(|p| p.user.as_ref() == "alex" && p.app.is_some())
        );
        let app_names: HashSet<&str> = procs
            .iter()
            .filter_map(|p| p.app.as_ref().map(|a| a.name.as_ref()))
            .collect();
        for expected in [
            "Photos", "Music", "Files", "Notes", "Settings", "Editor", "Terminal", "Browser",
        ] {
            assert!(app_names.contains(expected), "missing app {expected}");
        }
    }

    #[test]
    fn startup_entries_are_only_clean_user_apps() {
        let data = startup_data();
        let names: Vec<&str> = data.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(
            names,
            vec!["Backup Monitor", "Chat", "File Sync", "Weather Sync"]
        );
        assert!(
            data.entries
                .iter()
                .all(|e| e.in_user_folder && !e.in_system_folder)
        );
    }
}
