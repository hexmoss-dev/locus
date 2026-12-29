//! Ring-buffered history, active page selection, table row models, and app messages.

use crate::autostart;
use crate::process_details;
use crate::sampler::{Focus, ProcessSample, Scope as SamplerScope, Snapshot};
use crate::settings::{GraphRange, ProcessArrangement};
use crate::systemd::{
    Action as ServiceAction, BootTimes, Scope as ServiceScope, ServiceDetails, ServiceState,
    SystemdError,
};
use crate::tr;
use meridian_toolkit::WindowGeometry;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::time::Duration;

/// Five minutes at 1-second minimum interval plus headroom.
pub const MAX_HISTORY: usize = 320;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PageId {
    Processes,
    Services,
    Startup,
    Cpu,
    Memory,
    Disk(Arc<str>),
    Network(Arc<str>),
    Gpu(Arc<str>),
}

impl PageId {
    pub fn sampler_scope(&self, details_open: bool, has_process_selection: bool) -> SamplerScope {
        let focus = match self {
            Self::Cpu => Some(Focus::Cpu),
            Self::Memory => Some(Focus::Memory),
            Self::Disk(_) => Some(Focus::Disk),
            Self::Network(_) => Some(Focus::Network),
            Self::Gpu(_) => Some(Focus::Gpu),
            _ => None,
        };
        let processes = matches!(
            self,
            Self::Processes | Self::Cpu | Self::Memory | Self::Gpu(_)
        ) || (details_open && has_process_selection);
        let filesystems = matches!(self, Self::Disk(_));
        SamplerScope {
            processes,
            process_details: details_open && has_process_selection,
            filesystems,
            focus,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct SeriesWindow<'a> {
    first: &'a [f64],
    second: &'a [f64],
}

impl<'a> SeriesWindow<'a> {
    #[cfg(test)]
    pub fn from_slice(slice: &'a [f64]) -> Self {
        Self {
            first: slice,
            second: &[],
        }
    }

    pub fn len(self) -> usize {
        self.first.len() + self.second.len()
    }

    pub fn get(self, index: usize) -> Option<f64> {
        if index < self.first.len() {
            Some(self.first[index])
        } else {
            self.second.get(index - self.first.len()).copied()
        }
    }

    pub fn iter(self) -> impl Iterator<Item = f64> + 'a {
        self.first.iter().chain(self.second.iter()).copied()
    }
}

#[derive(Debug, Clone, Default)]
pub struct Series {
    points: VecDeque<f64>,
}

impl Series {
    pub fn push(&mut self, value: f64) {
        if self.points.len() >= MAX_HISTORY {
            self.points.pop_front();
        }
        self.points.push_back(value);
    }

    pub fn recent(&self, slots: usize) -> SeriesWindow<'_> {
        let take = slots.min(self.points.len());
        let skip = self.points.len().saturating_sub(take);
        let (front, back) = self.points.as_slices();
        if skip < front.len() {
            SeriesWindow {
                first: &front[skip..],
                second: back,
            }
        } else {
            SeriesWindow {
                first: &back[skip - front.len()..],
                second: &[],
            }
        }
    }

    #[cfg(test)]
    pub fn window(&self, slots: usize) -> Vec<f64> {
        self.recent(slots).iter().collect()
    }
}

#[derive(Debug, Clone, Default)]
pub struct History {
    pub cpu: Series,
    pub cores: Vec<Series>,
    pub memory: Series,
    pub swap: Series,
    pub disk_read: HashMap<Arc<str>, Series>,
    pub disk_write: HashMap<Arc<str>, Series>,
    pub disk_active: HashMap<Arc<str>, Series>,
    pub net_down: HashMap<Arc<str>, Series>,
    pub net_up: HashMap<Arc<str>, Series>,
    pub gpu_usage: HashMap<Arc<str>, Series>,
    pub gpu_vram: HashMap<Arc<str>, Series>,
    pub process_cpu: HashMap<u32, Series>,
    pub process_mem: HashMap<u32, Series>,
}

impl History {
    pub fn record(&mut self, snapshot: &Snapshot) {
        if snapshot.unmeasured {
            return;
        }
        let sys = &snapshot.system;
        self.cpu.push(sys.cpu);
        if self.cores.len() != sys.cores.len() {
            self.cores.resize_with(sys.cores.len(), Series::default);
        }
        for (series, &value) in self.cores.iter_mut().zip(&sys.cores) {
            series.push(value);
        }
        let mem_pct = crate::format::share(sys.memory.used, sys.memory.total);
        self.memory.push(mem_pct);
        let swap_pct = crate::format::share(sys.memory.swap_used, sys.memory.swap_total);
        self.swap.push(swap_pct);
        for disk in &sys.disks {
            self.disk_read
                .entry(disk.name.clone())
                .or_default()
                .push(disk.read);
            self.disk_write
                .entry(disk.name.clone())
                .or_default()
                .push(disk.written);
            self.disk_active
                .entry(disk.name.clone())
                .or_default()
                .push(disk.active);
        }
        for link in &sys.links {
            self.net_down
                .entry(link.name.clone())
                .or_default()
                .push(link.received);
            self.net_up
                .entry(link.name.clone())
                .or_default()
                .push(link.sent);
        }
        for gpu in &sys.gpus {
            self.gpu_usage
                .entry(gpu.slot.clone())
                .or_default()
                .push(gpu.usage.unwrap_or(0.0));
            let vram = gpu
                .memory
                .map_or(0.0, |(used, total)| crate::format::share(used, total));
            self.gpu_vram
                .entry(gpu.slot.clone())
                .or_default()
                .push(vram);
        }
    }

    pub fn record_selected_process(&mut self, pid: u32, cpu: f64, mem_pct: f64) {
        self.process_cpu.entry(pid).or_default().push(cpu);
        self.process_mem.entry(pid).or_default().push(mem_pct);
        if self.process_cpu.len() > 32 {
            self.process_cpu.retain(|&k, _| k == pid);
            self.process_mem.retain(|&k, _| k == pid);
        }
    }

    pub fn slots(range: GraphRange, interval_secs: u32) -> usize {
        let interval = u64::from(interval_secs.max(1));
        usize::try_from((range.seconds() / interval).max(10)).unwrap_or(60)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ProcessRowKey {
    App(Arc<str>),
    Pid(u32),
}

#[derive(Debug, Clone)]
pub struct ProcessRow {
    pub key: ProcessRowKey,
    pub depth: usize,
    pub expanded: Option<bool>,
    pub name: Arc<str>,
    pub subtitle: Arc<str>,
    pub icon: Option<Arc<str>>,
    pub user: Arc<str>,
    pub pid: Option<u32>,
    pub pids: Vec<(u32, u64)>,
    pub cpu: f64,
    pub memory: u64,
    pub disk: Option<u64>,
    pub gpu: Option<f64>,
    pub stopped: bool,
    pub command: Arc<str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetailsTab {
    Overview,
    Threads,
    Files,
    Network,
}

impl DetailsTab {
    pub fn section(self) -> process_details::Section {
        match self {
            Self::Overview => process_details::Section::Overview,
            Self::Threads => process_details::Section::Threads,
            Self::Files => process_details::Section::Files,
            Self::Network => process_details::Section::Network,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceFilter {
    All,
    Running,
    Failed,
    Inactive,
}

#[derive(Debug, Clone)]
pub struct ServiceRow {
    pub state: ServiceState,
    pub memory: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessSortColumn {
    Name,
    Cpu,
    Memory,
    Disk,
    Gpu,
    Pid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcessSort {
    pub column: ProcessSortColumn,
    pub ascending: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceSortColumn {
    Name,
    State,
    Startup,
    Memory,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServiceSort {
    pub column: ServiceSortColumn,
    pub ascending: bool,
}

#[derive(Debug, Clone)]
pub enum ConfirmAction {
    SignalProcess {
        pids: Vec<(u32, u64)>,
        name: String,
        signal: i32,
    },
    RemoveStartup(autostart::Entry),
}

#[derive(Debug, Clone)]
pub struct FullLogModal {
    pub unit: String,
    pub text: String,
    pub query: String,
}

#[derive(Debug, Clone)]
pub struct AddAppEntry {
    pub desktop_id: String,
    pub name: String,
    pub comment: String,
    pub icon: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Message {
    SelectPage(PageId),
    SnapshotArrived(Box<Snapshot>),
    Tick,
    Refresh,
    WindowChanged(WindowGeometry),
    ToggleDetails,
    OpenProcessDetails(ProcessRowKey),
    OpenServiceDetails(String),
    SetDetailsTab(DetailsTab),

    // Processes
    SetArrangement(ProcessArrangement),
    ToggleProcessSearch,
    ProcessSearchChanged(String),
    ProcessSortChanged(ProcessSort),
    ProcessRowPressed(usize),
    ProcessRowStepped(usize),
    ProcessToggleExpand(ProcessRowKey),
    ProcessTableHovered(bool),
    JumpToPid(u32),
    AskSignalProcess {
        pids: Vec<(u32, u64)>,
        name: String,
        signal: i32,
    },
    SendSignalImmediate {
        pids: Vec<(u32, u64)>,
        name: String,
        signal: i32,
    },
    SetNice {
        pids: Vec<(u32, u64)>,
        nice: i32,
    },
    SetIdlePriority {
        pids: Vec<(u32, u64)>,
        idle: bool,
    },
    ProcessSignaled {
        name: String,
        signal: i32,
        sent: usize,
        vanished: usize,
        denied: bool,
    },
    ProcessPriorityDone {
        is_policy: bool,
        ok: bool,
    },
    ProcessDetailsLoaded(
        ProcessRowKey,
        process_details::Section,
        Box<process_details::Details>,
    ),
    CopyText(String, String),

    // Services
    SetServiceScope(ServiceScope),
    SetServiceFilter(ServiceFilter),
    ToggleServiceSearch,
    ServiceSearchChanged(String),
    ServiceSortChanged(ServiceSort),
    ServiceRowPressed(usize),
    ServiceRowStepped(usize),
    ServicesLoaded(ServiceScope, Result<Vec<ServiceRow>, SystemdError>),
    ServiceDetailsLoaded(String, Result<ServiceDetails, SystemdError>, Option<String>),
    RunServiceAction(ServiceScope, String, ServiceAction),
    ServiceActionDone(String, Result<(), SystemdError>),
    OpenFullLog(ServiceScope, String),
    FullLogLoaded(u64, String, Result<String, SystemdError>),
    FullLogSearchChanged(String),
    CloseFullLog,

    // Startup
    StartupLoaded {
        entries: Vec<autostart::Entry>,
        start_times: HashMap<String, Duration>,
        boot: Option<BootTimes>,
        slowest: Vec<(String, Duration)>,
    },
    ToggleStartupEntry(autostart::Entry, bool),
    AskRemoveStartup(autostart::Entry),
    OpenAddAppDialog,
    InstalledAppsLoaded(Vec<AddAppEntry>),
    AddAppSearchChanged(String),
    AddStartupApp(String),
    CloseAddAppDialog,
    StartupChanged(Result<(), autostart::AutostartError>),

    // Graph range & preferences
    SetGraphRange(GraphRange),
    OpenPreferences,
    ClosePreferences,
    SetResourcesInterval(u32),
    SetProcessesInterval(u32),
    SetBinaryUnits(bool),
    SetShowAllProcesses(bool),

    // Confirm alert
    ConfirmProceed,
    ConfirmCancel,
}

/// Case-insensitive lexicographical comparison without heap allocations.
pub fn cmp_ignore_case(a: &str, b: &str) -> std::cmp::Ordering {
    if a.is_ascii() && b.is_ascii() {
        return a
            .bytes()
            .map(|byte| byte.to_ascii_lowercase())
            .cmp(b.bytes().map(|byte| byte.to_ascii_lowercase()));
    }
    a.chars()
        .flat_map(char::to_lowercase)
        .cmp(b.chars().flat_map(char::to_lowercase))
}

/// Case-insensitive substring check against an already-lowercased `needle_lower`.
pub fn contains_ignore_case(haystack: &str, needle_lower: &str) -> bool {
    if needle_lower.is_empty() {
        return true;
    }
    if haystack.is_ascii() && needle_lower.is_ascii() {
        return haystack
            .as_bytes()
            .windows(needle_lower.len())
            .any(|window| window.eq_ignore_ascii_case(needle_lower.as_bytes()));
    }
    haystack.to_lowercase().contains(needle_lower)
}

/// Builds the flattened display rows for the Processes table according to arrangement,
/// search query, user filter, per-mode toggle set, and active sort column.
///
/// `toggled` holds expanded app keys in [`ProcessArrangement::Apps`] and collapsed PID keys
/// in [`ProcessArrangement::Tree`].
pub fn build_process_rows(
    processes: &[ProcessSample],
    arrangement: ProcessArrangement,
    show_all_users: bool,
    my_uid: u32,
    query: &str,
    toggled: &HashSet<ProcessRowKey>,
    sort: ProcessSort,
) -> Vec<ProcessRow> {
    let needle = query.trim().to_lowercase();
    let needle_is_digits = !needle.is_empty() && needle.bytes().all(|b| b.is_ascii_digit());
    let visible: Vec<&ProcessSample> = processes
        .iter()
        .filter(|p| show_all_users || p.uid == my_uid)
        .filter(|p| arrangement != ProcessArrangement::Apps || p.app.is_some())
        .filter(|p| {
            if needle.is_empty() {
                return true;
            }
            contains_ignore_case(&p.name, &needle)
                || contains_ignore_case(&p.command, &needle)
                || contains_ignore_case(&p.user, &needle)
                || (needle_is_digits && p.pid.to_string().contains(&needle))
                || p.app
                    .as_ref()
                    .is_some_and(|app| contains_ignore_case(&app.name, &needle))
        })
        .collect();

    match arrangement {
        ProcessArrangement::Apps => build_apps_rows(&visible, toggled, sort, !needle.is_empty()),
        ProcessArrangement::Tree if needle.is_empty() => build_tree_rows(&visible, toggled, sort),
        ProcessArrangement::All | ProcessArrangement::Tree => {
            let mut rows: Vec<ProcessRow> = visible
                .into_iter()
                .map(|p| sample_to_row(p, 0, None))
                .collect();
            sort_rows(&mut rows, sort);
            rows
        }
    }
}

fn sample_to_row(sample: &ProcessSample, depth: usize, expanded: Option<bool>) -> ProcessRow {
    ProcessRow {
        key: ProcessRowKey::Pid(sample.pid),
        depth,
        expanded,
        name: Arc::clone(&sample.name),
        subtitle: Arc::clone(&sample.user),
        icon: sample.app.as_ref().and_then(|app| app.icon.clone()),
        user: Arc::clone(&sample.user),
        pid: Some(sample.pid),
        pids: vec![(sample.pid, sample.start_time)],
        cpu: sample.cpu,
        memory: sample.memory,
        disk: sample.disk,
        gpu: sample.gpu,
        stopped: sample.stopped,
        command: Arc::clone(&sample.command),
    }
}

fn build_apps_rows(
    visible: &[&ProcessSample],
    expanded: &HashSet<ProcessRowKey>,
    sort: ProcessSort,
    auto_expand: bool,
) -> Vec<ProcessRow> {
    let mut by_app: HashMap<Arc<str>, Vec<&ProcessSample>> = HashMap::new();
    for &sample in visible {
        if let Some(app) = &sample.app {
            by_app.entry(app.id.clone()).or_default().push(sample);
        }
    }

    let mut groups: Vec<(ProcessRow, Vec<ProcessRow>)> = Vec::with_capacity(by_app.len());
    for (app_id, members) in by_app {
        let app = members[0].app.as_ref().expect("grouped by app");
        let key = ProcessRowKey::App(app_id);
        let has_children = members.len() > 1;
        let is_open = has_children && (auto_expand || expanded.contains(&key));
        let cpu: f64 = members.iter().map(|p| p.cpu).sum();
        let memory: u64 = members.iter().map(|p| p.memory).sum();
        let disk = members.iter().filter_map(|p| p.disk).reduce(|a, b| a + b);
        let gpu = members.iter().filter_map(|p| p.gpu).reduce(f64::max);
        let stopped = members.iter().all(|p| p.stopped);
        let pids: Vec<(u32, u64)> = members.iter().map(|p| (p.pid, p.start_time)).collect();
        let head = ProcessRow {
            key,
            depth: 0,
            expanded: has_children.then_some(is_open),
            name: Arc::clone(&app.name),
            subtitle: if has_children {
                Arc::from(tr!("process-count", count = members.len()))
            } else {
                Arc::clone(&members[0].user)
            },
            icon: app.icon.clone(),
            user: Arc::clone(&members[0].user),
            pid: (members.len() == 1).then_some(members[0].pid),
            pids,
            cpu,
            memory,
            disk,
            gpu,
            stopped,
            command: Arc::clone(&members[0].command),
        };
        let mut children = if is_open {
            members.iter().map(|p| sample_to_row(p, 1, None)).collect()
        } else {
            Vec::new()
        };
        sort_rows(&mut children, sort);
        groups.push((head, children));
    }

    groups.sort_by(|(a, _), (b, _)| compare_rows(a, b, sort));
    let mut out = Vec::with_capacity(visible.len());
    for (head, children) in groups {
        out.push(head);
        out.extend(children);
    }
    out
}

struct TreeWalk<'a> {
    children_map: &'a HashMap<u32, Vec<&'a ProcessSample>>,
    collapsed: &'a HashSet<ProcessRowKey>,
    sort: ProcessSort,
    visited: HashSet<u32>,
    out: Vec<ProcessRow>,
}

impl<'a> TreeWalk<'a> {
    fn visit_sorted(&mut self, samples: &[&'a ProcessSample], depth: usize) {
        let mut sorted: Vec<&'a ProcessSample> = samples.to_vec();
        sorted.sort_by(|a, b| compare_samples(a, b, self.sort));
        for sample in sorted {
            self.visit(sample, depth);
        }
    }

    fn visit(&mut self, sample: &'a ProcessSample, depth: usize) {
        if !self.visited.insert(sample.pid) {
            return;
        }
        let key = ProcessRowKey::Pid(sample.pid);
        let kids = self.children_map.get(&sample.pid);
        let has_kids = kids.is_some_and(|k| !k.is_empty());
        let is_open = has_kids && !self.collapsed.contains(&key);
        self.out
            .push(sample_to_row(sample, depth, has_kids.then_some(is_open)));
        let Some(kids) = kids else {
            return;
        };
        if is_open {
            self.visit_sorted(kids, depth + 1);
        } else {
            self.mark_subtree(sample.pid);
        }
    }

    fn mark_subtree(&mut self, pid: u32) {
        let Some(kids) = self.children_map.get(&pid) else {
            return;
        };
        for kid in kids {
            if self.visited.insert(kid.pid) {
                self.mark_subtree(kid.pid);
            }
        }
    }
}

fn build_tree_rows(
    visible: &[&ProcessSample],
    collapsed: &HashSet<ProcessRowKey>,
    sort: ProcessSort,
) -> Vec<ProcessRow> {
    let by_pid: HashMap<u32, &ProcessSample> = visible.iter().map(|&p| (p.pid, p)).collect();
    let mut children_map: HashMap<u32, Vec<&ProcessSample>> = HashMap::new();
    let mut roots: Vec<&ProcessSample> = Vec::new();
    for &sample in visible {
        if sample.ppid != sample.pid && by_pid.contains_key(&sample.ppid) {
            children_map.entry(sample.ppid).or_default().push(sample);
        } else {
            roots.push(sample);
        }
    }

    let mut walk = TreeWalk {
        children_map: &children_map,
        collapsed,
        sort,
        visited: HashSet::with_capacity(visible.len()),
        out: Vec::with_capacity(visible.len()),
    };
    walk.visit_sorted(&roots, 0);

    // Visit any detached cycle remaining after a PID wraparound race.
    if walk.visited.len() < visible.len() {
        let orphans: Vec<&ProcessSample> = visible
            .iter()
            .copied()
            .filter(|s| !walk.visited.contains(&s.pid))
            .collect();
        walk.visit_sorted(&orphans, 0);
    }
    walk.out
}

fn sort_rows(rows: &mut [ProcessRow], sort: ProcessSort) {
    rows.sort_by(|a, b| compare_rows(a, b, sort));
}

struct ProcessSortFields<'a> {
    name: &'a str,
    cpu: f64,
    memory: u64,
    disk: Option<u64>,
    gpu: Option<f64>,
    pid: Option<u32>,
}

impl<'a> ProcessSortFields<'a> {
    fn from_row(row: &'a ProcessRow) -> Self {
        Self {
            name: &row.name,
            cpu: row.cpu,
            memory: row.memory,
            disk: row.disk,
            gpu: row.gpu,
            pid: row.pid,
        }
    }

    fn from_sample(sample: &'a ProcessSample) -> Self {
        Self {
            name: &sample.name,
            cpu: sample.cpu,
            memory: sample.memory,
            disk: sample.disk,
            gpu: sample.gpu,
            pid: Some(sample.pid),
        }
    }
}

fn compare_process_fields(
    a: &ProcessSortFields<'_>,
    b: &ProcessSortFields<'_>,
    sort: ProcessSort,
) -> std::cmp::Ordering {
    let ord = match sort.column {
        ProcessSortColumn::Name => cmp_ignore_case(a.name, b.name),
        ProcessSortColumn::Cpu => a.cpu.total_cmp(&b.cpu),
        ProcessSortColumn::Memory => a.memory.cmp(&b.memory),
        ProcessSortColumn::Disk => a.disk.unwrap_or(0).cmp(&b.disk.unwrap_or(0)),
        ProcessSortColumn::Gpu => a.gpu.unwrap_or(-1.0).total_cmp(&b.gpu.unwrap_or(-1.0)),
        ProcessSortColumn::Pid => a.pid.unwrap_or(0).cmp(&b.pid.unwrap_or(0)),
    };
    let ord = if sort.ascending { ord } else { ord.reverse() };
    ord.then_with(|| cmp_ignore_case(a.name, b.name))
        .then_with(|| a.pid.cmp(&b.pid))
}

fn compare_rows(a: &ProcessRow, b: &ProcessRow, sort: ProcessSort) -> std::cmp::Ordering {
    compare_process_fields(
        &ProcessSortFields::from_row(a),
        &ProcessSortFields::from_row(b),
        sort,
    )
}

fn compare_samples(a: &ProcessSample, b: &ProcessSample, sort: ProcessSort) -> std::cmp::Ordering {
    compare_process_fields(
        &ProcessSortFields::from_sample(a),
        &ProcessSortFields::from_sample(b),
        sort,
    )
}

#[cfg(test)]
mod tests;
