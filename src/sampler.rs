//! Reads the state of the machine from /proc and /sys. Runs on a worker thread: nothing in
//! here touches the UI, and a [`Sampler`] moves to the worker and back for each reading.

mod devices;
mod io_read;
mod processes;

#[cfg(test)]
mod tests;

use crate::gpu::{self, Gpu};
use crate::procfs::{self, CpuTimes, DiskCounters, Memory};
use devices::{
    DiskFacts, cpu_sensor, disks_of_source, interface_addresses, is_physical, link_detail,
    link_kind, millidegrees, moved, usage,
};
use io_read::{push_u32, read_text};
use processes::{AppIndex, Tracked};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How long after a reading without rates the next is taken, to measure them.
pub const BASELINE: Duration = Duration::from_millis(250);

#[derive(Debug, Clone)]
pub struct ProcessSample {
    pub pid: u32,
    pub ppid: u32,
    pub start_time: u64,
    /// The installed app the process is part of.
    pub app: Option<Arc<App>>,
    pub name: Arc<str>,
    pub command: Arc<str>,
    pub uid: u32,
    pub user: Arc<str>,
    /// Share of the whole machine's processor time, from 0 to 100.
    pub cpu: f64,
    /// Resident memory not shared with other processes, in bytes.
    pub memory: u64,
    /// Bytes per second read from and written to storage; `None` where the process does
    /// not let this user see it.
    pub disk: Option<u64>,
    /// Share of the time the busiest engine of a graphics card spent on the process's
    /// work, from 0 to 100; `None` where the process does not let this user see it.
    pub gpu: Option<f64>,
    pub stopped: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileSystem {
    pub mount_point: String,
    pub source: String,
    pub fs_type: String,
    /// The disks it lies on, by name; none when its device leads to no disk.
    pub disks: Vec<Arc<str>>,
    pub size: u64,
    pub used: u64,
    /// What an unprivileged user can still write, less than `size - used` where the file
    /// system keeps blocks back for root.
    pub available: u64,
}

#[derive(Debug, Clone, Default)]
pub struct System {
    pub cpu_model: Option<Arc<str>>,
    /// Processor usage of the whole machine, from 0 to 100.
    pub cpu: f64,
    /// Usage of each online processor, from 0 to 100.
    pub cores: Vec<f64>,
    pub memory: Memory,
    /// Bytes per second over the network interfaces and to and from the disks.
    pub received: f64,
    pub sent: f64,
    pub read: f64,
    pub written: f64,
    pub disks: Vec<Disk>,
    pub links: Vec<Link>,
    /// The mounted file systems, when they were asked for.
    pub filesystems: Option<Vec<FileSystem>>,
    pub gpus: Vec<Gpu>,
    /// What only the page of the processor shows, while it is shown.
    pub cpu_detail: Option<CpuDetail>,
    /// What only the page of the memory shows, while it is shown.
    pub memory_detail: Option<MemoryDetail>,
}

/// A disk and what it did since the last reading.
#[derive(Debug, Clone)]
pub struct Disk {
    pub name: Arc<str>,
    pub model: Option<Arc<str>>,
    /// Spinning platters, as opposed to flash.
    pub rotational: bool,
    pub size: u64,
    /// Bytes per second.
    pub read: f64,
    pub written: f64,
    /// Share of the time it had requests in progress, from 0 to 100.
    pub active: f64,
    /// How long a request took on average, in milliseconds, where any completed.
    pub response: Option<f64>,
    /// In degrees Celsius; read only while the page of the disks is shown.
    pub temperature: Option<f64>,
}

/// A network interface and what it did since the last reading.
#[derive(Debug, Clone)]
pub struct Link {
    pub name: Arc<str>,
    pub kind: LinkKind,
    /// Bytes per second.
    pub received: f64,
    pub sent: f64,
    /// Bytes since the machine started.
    pub total_received: u64,
    pub total_sent: u64,
    /// Read only while the page of the interfaces is shown.
    pub detail: Option<LinkDetail>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkKind {
    Ethernet,
    Wireless,
    /// Bridges, tunnels and container links, counted where there is no hardware.
    Virtual,
}

#[derive(Debug, Clone, Default)]
pub struct LinkDetail {
    /// In megabits per second, where the driver says.
    pub speed: Option<u32>,
    pub ipv4: Vec<String>,
    pub ipv6: Vec<String>,
    pub hardware_address: Option<String>,
    pub driver: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct CpuDetail {
    /// The average clock of the processors, in hertz.
    pub speed: Option<f64>,
    /// In degrees Celsius.
    pub temperature: Option<f64>,
    pub load: Option<f64>,
    pub processes: u64,
    pub threads: Option<u64>,
    /// Share of the last ten seconds some task waited for a processor.
    pub pressure: Option<f64>,
    /// Seconds since the machine started.
    pub uptime: Option<u64>,
}

#[derive(Debug, Clone, Default)]
pub struct MemoryDetail {
    /// Bytes stored in compressed swap and what they take up, where there is such swap.
    pub compressed_swap: Option<(u64, u64)>,
    /// Share of the last ten seconds some task waited for memory.
    pub pressure: Option<f64>,
}

/// An app a launcher shows, as its desktop file describes it.
#[derive(Debug)]
pub struct App {
    /// The desktop file's name.
    pub id: Arc<str>,
    pub name: Arc<str>,
    /// Icon name or path from the desktop entry's `Icon` key.
    pub icon: Option<Arc<str>>,
}

/// What a reading covers besides the machine's totals, which it always reads.
#[derive(Debug, Clone, Copy, Default)]
pub struct Scope {
    pub processes: bool,
    pub process_details: bool,
    pub filesystems: bool,
    /// The kind of device whose page is shown, to read what only that page needs.
    pub focus: Option<Focus>,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct ProcessMetrics {
    pub(super) memory: bool,
    pub(super) disk: bool,
    pub(super) gpu: bool,
}

impl Scope {
    fn process_metrics(self) -> ProcessMetrics {
        match self.focus {
            None => ProcessMetrics {
                memory: true,
                disk: true,
                gpu: true,
            },
            Some(Focus::Cpu | Focus::Disk | Focus::Network) => ProcessMetrics {
                memory: self.process_details,
                disk: false,
                gpu: false,
            },
            Some(Focus::Memory) => ProcessMetrics {
                memory: true,
                disk: false,
                gpu: false,
            },
            Some(Focus::Gpu) => ProcessMetrics {
                memory: self.process_details,
                disk: false,
                gpu: true,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Cpu,
    Memory,
    Disk,
    Network,
    Gpu,
}

#[derive(Debug, Clone)]
pub struct Snapshot {
    pub system: System,
    /// Every process but kernel threads, when they were asked for.
    pub processes: Option<Vec<ProcessSample>>,
    /// The reading had nothing earlier to measure rates against, of the machine or of the
    /// processes it lists, and leaves them to a second reading `BASELINE` later.
    pub unmeasured: bool,
}

enum CpuSensor {
    Unprobed,
    Found(PathBuf),
    Missing,
}

/// The counters of the previous reading, which the next one's rates are measured against.
pub struct Sampler {
    ticks_per_second: f64,
    page_size: u64,
    cpu_model: Option<Arc<str>>,
    gpus: Vec<gpu::Card>,
    /// Reused for every file read, so a reading allocates only for what it keeps.
    text: String,
    stat: String,
    bytes: Vec<u8>,
    path: String,
    at: Option<Instant>,
    cpu: Vec<CpuTimes>,
    /// Bytes received and sent by each network interface counted, and read and written by
    /// each disk, at the last reading.
    links: HashMap<String, (u64, u64)>,
    disks: HashMap<String, DiskCounters>,
    /// Whether an interface or a block device is hardware, by name.
    physical_links: HashMap<String, bool>,
    physical_disks: HashMap<String, bool>,
    disk_facts: HashMap<String, DiskFacts>,
    /// The disks each mounted device lies on, by the device's path.
    disks_of_source: HashMap<String, Vec<Arc<str>>>,
    /// The temperature sensor of the processor, once looked for.
    cpu_sensor: CpuSensor,
    /// Share of its time each engine spent on the processes read, by card and engine.
    engine_use: HashMap<String, f64>,
    processes_at: Option<Instant>,
    io_at: Option<Instant>,
    gpu_at: Option<Instant>,
    processes: HashMap<u32, Tracked>,
    generation: u64,
    users: HashMap<u32, Arc<str>>,
    apps: AppIndex,
}

impl Default for Sampler {
    fn default() -> Self {
        Self::new()
    }
}

impl Sampler {
    pub fn new() -> Self {
        #[expect(unsafe_code, reason = "sysconf is only reached through libc")]
        // SAFETY: sysconf only reads a configuration value.
        let (ticks, page) = unsafe {
            (
                libc::sysconf(libc::_SC_CLK_TCK),
                libc::sysconf(libc::_SC_PAGESIZE),
            )
        };
        let cpu_model = fs::read_to_string("/proc/cpuinfo")
            .ok()
            .and_then(|text| procfs::parse_cpu_model(&text))
            .map(Arc::from);
        Self {
            ticks_per_second: if ticks > 0 { ticks as f64 } else { 100.0 },
            page_size: u64::try_from(page).unwrap_or(4096),
            cpu_model,
            gpus: gpu::cards(),
            text: String::new(),
            stat: String::new(),
            bytes: Vec::new(),
            path: String::new(),
            at: None,
            cpu: Vec::new(),
            links: HashMap::new(),
            disks: HashMap::new(),
            physical_links: HashMap::new(),
            physical_disks: HashMap::new(),
            disk_facts: HashMap::new(),
            disks_of_source: HashMap::new(),
            cpu_sensor: CpuSensor::Unprobed,
            engine_use: HashMap::new(),
            processes_at: None,
            io_at: None,
            gpu_at: None,
            processes: HashMap::new(),
            generation: 0,
            users: HashMap::new(),
            apps: AppIndex::default(),
        }
    }

    /// Reads the machine, and what else `scope` asks for. A first reading, of the machine
    /// or of its processes, has no rates, and is returned at once all the same, since what
    /// else it knows is of use before them.
    pub fn sample(&mut self, scope: Scope) -> Snapshot {
        let unmeasured = self.at.is_none() || (scope.processes && self.processes_at.is_none());
        let mut snapshot = self.take(scope);
        snapshot.unmeasured = unmeasured;
        snapshot
    }

    fn take(&mut self, scope: Scope) -> Snapshot {
        let now = Instant::now();
        let seconds = self.at.map(|at| now.duration_since(at).as_secs_f64());
        self.at = Some(now);
        let mut system =
            self.read_system(seconds.filter(|s| *s > 0.0), scope.focus, !scope.processes);
        if scope.filesystems {
            system.filesystems = Some(self.read_filesystems());
        }
        let processes = if scope.processes {
            let (samples, total_pids) = self.read_processes(now, scope.process_metrics());
            if let Some(detail) = &mut system.cpu_detail {
                detail.processes = total_pids;
            }
            Some(samples)
        } else {
            // The counters kept would be stale by the time processes are asked for again.
            self.processes_at = None;
            self.io_at = None;
            self.gpu_at = None;
            None
        };
        if scope.focus == Some(Focus::Gpu) {
            self.add_engines(&mut system.gpus);
        }
        Snapshot {
            system,
            processes,
            unmeasured: false,
        }
    }

    /// Writes the use of each engine read from the processes into the cards it belongs to.
    fn add_engines(&self, gpus: &mut [Gpu]) {
        for gpu in gpus {
            let prefix = format!("{} ", gpu.slot);
            gpu.engines = self
                .engine_use
                .iter()
                .filter_map(|(key, share)| {
                    Some((key.strip_prefix(&prefix)?.to_owned(), share.min(100.0)))
                })
                .collect();
            gpu.engines.sort_by(|a, b| a.0.cmp(&b.0));
        }
    }

    fn read_system(
        &mut self,
        seconds: Option<f64>,
        focus: Option<Focus>,
        count_processes: bool,
    ) -> System {
        let mut system = System {
            cpu_model: self.cpu_model.clone(),
            ..System::default()
        };

        if read_text("/proc/stat", &mut self.text).is_ok() {
            let times = procfs::parse_cpu_times(&self.text);
            let mut usage = times.iter().enumerate().map(|(i, now)| {
                self.cpu
                    .get(i)
                    .map_or(0.0, |before| now.usage_since(*before))
            });
            system.cpu = usage.next().unwrap_or(0.0);
            system.cores = usage.collect();
            self.cpu = times;
        }

        if read_text("/proc/meminfo", &mut self.text).is_ok() {
            system.memory = procfs::parse_meminfo(&self.text);
        }

        if read_text("/proc/net/dev", &mut self.text).is_ok() {
            self.read_net_links(&mut system, seconds, focus);
        }

        if read_text("/proc/diskstats", &mut self.text).is_ok() {
            self.read_disk_stats(&mut system, seconds, focus);
        }

        match focus {
            Some(Focus::Cpu) => {
                system.cpu_detail = Some(self.read_cpu_detail(count_processes));
            }
            Some(Focus::Memory) => system.memory_detail = Some(self.read_memory_detail()),
            _ => {}
        }

        let gpu_detail = focus == Some(Focus::Gpu);
        system.gpus = self
            .gpus
            .iter()
            .map(|card| card.read(gpu_detail, &mut self.text))
            .collect();
        system
    }

    fn read_net_links(&mut self, system: &mut System, seconds: Option<f64>, focus: Option<Focus>) {
        let per_second = |bytes: u64| seconds.map_or(0.0, |s| bytes as f64 / s);
        let parsed = procfs::parse_net_dev(&self.text);
        let live: HashSet<&str> = parsed.iter().map(|(name, _, _)| *name).collect();
        self.physical_links
            .retain(|name, _| live.contains(name.as_str()));
        let links: Vec<_> = parsed
            .into_iter()
            .filter(|(name, _, _)| *name != "lo")
            .map(|(name, received, sent)| {
                let physical = is_physical(&mut self.physical_links, "/sys/class/net", name);
                (name, received, sent, physical)
            })
            .collect();
        // Bridges, tunnels and container links carry traffic the hardware carries too,
        // so they count only where there is no hardware, as in a container.
        let hardware = links.iter().any(|link| link.3);
        let counters: HashMap<String, (u64, u64)> = links
            .into_iter()
            .filter(|link| link.3 == hardware)
            .map(|(name, received, sent, _)| (name.to_owned(), (received, sent)))
            .collect();
        let (received, sent) = moved(&counters, &self.links);
        system.received = per_second(received);
        system.sent = per_second(sent);
        let addresses = (focus == Some(Focus::Network)).then(interface_addresses);
        system.links = counters
            .iter()
            .map(|(name, &(total_received, total_sent))| {
                let (received, sent) = self.links.get(name).map_or((0, 0), |before| {
                    (
                        total_received.saturating_sub(before.0),
                        total_sent.saturating_sub(before.1),
                    )
                });
                Link {
                    name: Arc::from(name.as_str()),
                    kind: link_kind(name, hardware),
                    received: per_second(received),
                    sent: per_second(sent),
                    total_received,
                    total_sent,
                    detail: addresses
                        .as_ref()
                        .map(|addresses| link_detail(name, addresses.get(name.as_str()))),
                }
            })
            .collect();
        system.links.sort_by(|a, b| a.name.cmp(&b.name));
        self.links = counters;
    }

    fn read_disk_stats(&mut self, system: &mut System, seconds: Option<f64>, focus: Option<Focus>) {
        let per_second = |bytes: u64| seconds.map_or(0.0, |s| bytes as f64 / s);
        // Partitions, device mapper and RAID devices repeat what their disks do.
        let parsed = procfs::parse_diskstats(&self.text);
        let live: HashSet<&str> = parsed.iter().map(|(name, _)| *name).collect();
        self.physical_disks
            .retain(|name, _| live.contains(name.as_str()));
        let counters: HashMap<String, DiskCounters> = parsed
            .into_iter()
            .filter(|(name, _)| is_physical(&mut self.physical_disks, "/sys/block", name))
            .map(|(name, counters)| (name.to_owned(), counters))
            .collect();
        self.disk_facts
            .retain(|name, _| counters.contains_key(name));
        let before = &self.disks;
        let (read, written) = counters
            .iter()
            .filter_map(|(name, now)| {
                let was = before.get(name)?;
                Some((
                    now.sectors_read.saturating_sub(was.sectors_read),
                    now.sectors_written.saturating_sub(was.sectors_written),
                ))
            })
            .fold((0, 0), |(r, w), (dr, dw)| (r + dr, w + dw));
        system.read = per_second(read * 512);
        system.written = per_second(written * 512);
        system.disks = counters
            .iter()
            .map(|(name, now)| {
                let was = before.get(name).copied().unwrap_or(*now);
                let facts = self
                    .disk_facts
                    .entry(name.clone())
                    .or_insert_with(|| DiskFacts::read(name));
                let requests = now.requests.saturating_sub(was.requests);
                let active_ms = now.active_ms.saturating_sub(was.active_ms);
                Disk {
                    name: Arc::from(name.as_str()),
                    model: facts.model.clone(),
                    rotational: facts.rotational,
                    size: facts.size,
                    read: per_second(now.sectors_read.saturating_sub(was.sectors_read) * 512),
                    written: per_second(
                        now.sectors_written.saturating_sub(was.sectors_written) * 512,
                    ),
                    active: seconds.map_or(0.0, |s| (active_ms as f64 / (s * 10.0)).min(100.0)),
                    response: (requests > 0).then(|| {
                        now.request_ms.saturating_sub(was.request_ms) as f64 / requests as f64
                    }),
                    temperature: facts
                        .sensor
                        .as_ref()
                        .filter(|_| focus == Some(Focus::Disk))
                        .and_then(|sensor| millidegrees(sensor)),
                }
            })
            .collect();
        system.disks.sort_by(|a, b| a.name.cmp(&b.name));
        self.disks = counters;
    }

    fn read_cpu_detail(&mut self, count_processes: bool) -> CpuDetail {
        let mut detail = CpuDetail::default();
        if matches!(self.cpu_sensor, CpuSensor::Unprobed) {
            self.cpu_sensor = cpu_sensor().map_or(CpuSensor::Missing, CpuSensor::Found);
        }
        detail.temperature = match &self.cpu_sensor {
            CpuSensor::Found(sensor) => millidegrees(sensor),
            CpuSensor::Unprobed | CpuSensor::Missing => None,
        };
        let mut speeds = Vec::with_capacity(self.cpu.len());
        for cpu in 0..self.cpu.len().saturating_sub(1) {
            self.path.clear();
            self.path.push_str("/sys/devices/system/cpu/cpu");
            push_u32(&mut self.path, cpu as u32);
            self.path.push_str("/cpufreq/scaling_cur_freq");
            if read_text(&self.path, &mut self.text).is_ok()
                && let Ok(khz) = self.text.trim().parse::<f64>()
            {
                speeds.push(khz * 1e3);
            }
        }
        if !speeds.is_empty() {
            detail.speed = Some(speeds.iter().sum::<f64>() / speeds.len() as f64);
        }
        if read_text("/proc/loadavg", &mut self.text).is_ok()
            && let Some((load, threads)) = procfs::parse_loadavg(&self.text)
        {
            detail.load = Some(load);
            detail.threads = Some(threads);
        }
        if read_text("/proc/pressure/cpu", &mut self.text).is_ok() {
            detail.pressure = procfs::parse_pressure(&self.text);
        }
        if read_text("/proc/uptime", &mut self.text).is_ok() {
            detail.uptime = self
                .text
                .split_ascii_whitespace()
                .next()
                .and_then(|seconds| seconds.parse::<f64>().ok())
                .map(|seconds| seconds as u64);
        }
        if count_processes {
            detail.processes = fs::read_dir("/proc").map_or(0, |entries| {
                entries
                    .flatten()
                    .filter(|entry| {
                        entry
                            .file_name()
                            .as_bytes()
                            .first()
                            .is_some_and(u8::is_ascii_digit)
                    })
                    .count() as u64
            });
        }
        detail
    }

    fn read_memory_detail(&mut self) -> MemoryDetail {
        let mut detail = MemoryDetail::default();
        if read_text("/proc/pressure/memory", &mut self.text).is_ok() {
            detail.pressure = procfs::parse_pressure(&self.text);
        }
        let Ok(devices) = fs::read_dir("/sys/block") else {
            return detail;
        };
        for device in devices.flatten() {
            if device.file_name().as_bytes().starts_with(b"zram")
                && read_text(device.path().join("mm_stat"), &mut self.text).is_ok()
                && let Some((stored, compressed)) = procfs::parse_zram_stat(&self.text)
            {
                let total = detail.compressed_swap.get_or_insert((0, 0));
                total.0 += stored;
                total.1 += compressed;
            }
        }
        detail
    }

    fn read_filesystems(&mut self) -> Vec<FileSystem> {
        if read_text("/proc/self/mountinfo", &mut self.text).is_err() {
            return Vec::new();
        }
        let mounts = procfs::parse_mountinfo(&self.text);
        let live_sources: HashSet<&str> = mounts.iter().map(|m| m.source.as_str()).collect();
        self.disks_of_source
            .retain(|source, _| live_sources.contains(source.as_str()));
        mounts
            .into_iter()
            .filter_map(|mount| {
                let (size, used, available) = usage(&mount.mount_point)?;
                let disks = self
                    .disks_of_source
                    .entry(mount.source.clone())
                    .or_insert_with(|| disks_of_source(&mount.source))
                    .clone();
                (size > 0).then_some(FileSystem {
                    disks,
                    mount_point: mount.mount_point,
                    source: mount.source,
                    fs_type: mount.fs_type,
                    size,
                    used,
                    available,
                })
            })
            .collect()
    }
}
