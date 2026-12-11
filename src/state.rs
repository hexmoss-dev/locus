//! Ring-buffered history, active page selection, table row models, and app messages.

use crate::autostart;
use crate::process_details;
use crate::sampler::{Focus, ProcessSample, Scope as SamplerScope, Snapshot};
use crate::settings::{GraphRange, ProcessArrangement};
use crate::systemd::{
    Action as ServiceAction, BootTimes, Scope as ServiceScope, ServiceDetails, ServiceState,
};
use gettextrs::ngettext;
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

    pub fn window(&self, slots: usize) -> Vec<f64> {
        let take = slots.min(self.points.len());
        let skip = self.points.len().saturating_sub(take);
        self.points.iter().skip(skip).copied().collect()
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

    pub fn slots(&self, range: GraphRange, interval_secs: u32) -> usize {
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
    pub name: String,
    pub subtitle: String,
    pub icon: Option<Arc<str>>,
    pub user: String,
    pub pid: Option<u32>,
    pub pids: Vec<(u32, u64)>,
    pub cpu: f64,
    pub memory: u64,
    pub disk: Option<u64>,
    pub gpu: Option<f64>,
    pub stopped: bool,
    pub command: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetailsTab {
    Overview,
    Threads,
    Files,
    Network,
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
    ProcessDetailsLoaded(ProcessRowKey, Box<process_details::Details>),
    CopyText(String, String),

    // Services
    SetServiceScope(ServiceScope),
    SetServiceFilter(ServiceFilter),
    ToggleServiceSearch,
    ServiceSearchChanged(String),
    ServiceSortChanged(ServiceSort),
    ServiceRowPressed(usize),
    ServiceRowStepped(usize),
    ServicesLoaded(ServiceScope, Result<Vec<ServiceRow>, String>),
    ServiceDetailsLoaded(String, Result<ServiceDetails, String>, String),
    RunServiceAction(ServiceScope, String, ServiceAction),
    ServiceActionDone(String, Result<(), String>),
    OpenFullLog(ServiceScope, String),
    FullLogLoaded(String, Result<String, String>),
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
    AddAppSearchChanged(String),
    AddStartupApp(String),
    CloseAddAppDialog,
    StartupChanged(Result<(), String>),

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

/// Builds the flattened display rows for the Processes table according to arrangement,
/// search query, user filter, expansion set, and active sort column.
pub fn build_process_rows(
    processes: &[ProcessSample],
    arrangement: ProcessArrangement,
    show_all_users: bool,
    my_uid: u32,
    query: &str,
    expanded: &HashSet<ProcessRowKey>,
    sort: ProcessSort,
) -> Vec<ProcessRow> {
    let needle = query.trim().to_lowercase();
    let visible: Vec<&ProcessSample> = processes
        .iter()
        .filter(|p| show_all_users || p.uid == my_uid)
        .filter(|p| {
            if needle.is_empty() {
                return true;
            }
            p.name.to_lowercase().contains(&needle)
                || p.command.to_lowercase().contains(&needle)
                || p.user.to_lowercase().contains(&needle)
                || p.pid.to_string().contains(&needle)
                || p.app
                    .as_ref()
                    .is_some_and(|app| app.name.to_lowercase().contains(&needle))
        })
        .collect();

    if !needle.is_empty() || arrangement == ProcessArrangement::All {
        let mut rows: Vec<ProcessRow> = visible
            .into_iter()
            .map(|p| sample_to_row(p, 0, None))
            .collect();
        sort_rows(&mut rows, sort);
        return rows;
    }

    match arrangement {
        ProcessArrangement::Apps => build_apps_rows(&visible, expanded, sort),
        ProcessArrangement::Tree => build_tree_rows(&visible, expanded, sort),
        ProcessArrangement::All => unreachable!(),
    }
}

fn sample_to_row(sample: &ProcessSample, depth: usize, expanded: Option<bool>) -> ProcessRow {
    ProcessRow {
        key: ProcessRowKey::Pid(sample.pid),
        depth,
        expanded,
        name: sample.name.to_string(),
        subtitle: sample.user.to_string(),
        icon: sample.app.as_ref().and_then(|app| app.icon.clone()),
        user: sample.user.to_string(),
        pid: Some(sample.pid),
        pids: vec![(sample.pid, sample.start_time)],
        cpu: sample.cpu,
        memory: sample.memory,
        disk: sample.disk,
        gpu: sample.gpu,
        stopped: sample.stopped,
        command: sample.command.to_string(),
    }
}

fn build_apps_rows(
    visible: &[&ProcessSample],
    expanded: &HashSet<ProcessRowKey>,
    sort: ProcessSort,
) -> Vec<ProcessRow> {
    let mut by_app: HashMap<Arc<str>, Vec<&ProcessSample>> = HashMap::new();
    let mut standalone: Vec<&ProcessSample> = Vec::new();
    for &sample in visible {
        if let Some(app) = &sample.app {
            by_app.entry(app.id.clone()).or_default().push(sample);
        } else {
            standalone.push(sample);
        }
    }

    let mut groups: Vec<(ProcessRow, Vec<ProcessRow>)> = Vec::new();
    for (app_id, members) in by_app {
        let app = members[0].app.as_ref().expect("grouped by app");
        let key = ProcessRowKey::App(app_id);
        let is_open = expanded.contains(&key);
        let has_children = members.len() > 1;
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
            name: app.name.to_string(),
            subtitle: if has_children {
                ngettext(
                    "{n} process",
                    "{n} processes",
                    u32::try_from(members.len()).unwrap_or(u32::MAX),
                )
                .replace("{n}", &members.len().to_string())
            } else {
                members[0].user.to_string()
            },
            icon: app.icon.clone(),
            user: members[0].user.to_string(),
            pid: (members.len() == 1).then_some(members[0].pid),
            pids,
            cpu,
            memory,
            disk,
            gpu,
            stopped,
            command: members[0].command.to_string(),
        };
        let mut children = if has_children && is_open {
            members.iter().map(|p| sample_to_row(p, 1, None)).collect()
        } else {
            Vec::new()
        };
        sort_rows(&mut children, sort);
        groups.push((head, children));
    }

    for sample in standalone {
        groups.push((sample_to_row(sample, 0, None), Vec::new()));
    }

    groups.sort_by(|(a, _), (b, _)| compare_rows(a, b, sort));
    let mut out = Vec::with_capacity(visible.len());
    for (head, children) in groups {
        out.push(head);
        out.extend(children);
    }
    out
}

fn build_tree_rows(
    visible: &[&ProcessSample],
    expanded: &HashSet<ProcessRowKey>,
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

    let mut out = Vec::with_capacity(visible.len());
    fn visit(
        sample: &ProcessSample,
        depth: usize,
        children_map: &HashMap<u32, Vec<&ProcessSample>>,
        expanded: &HashSet<ProcessRowKey>,
        sort: ProcessSort,
        out: &mut Vec<ProcessRow>,
    ) {
        let key = ProcessRowKey::Pid(sample.pid);
        let kids = children_map.get(&sample.pid);
        let has_kids = kids.is_some_and(|k| !k.is_empty());
        // Expand roots by default unless explicitly collapsed? Here expanded set holds open nodes.
        let is_open = expanded.contains(&key);
        out.push(sample_to_row(sample, depth, has_kids.then_some(is_open)));
        if is_open && let Some(kids) = kids {
            let mut sorted_kids: Vec<ProcessRow> = kids
                .iter()
                .map(|k| sample_to_row(k, depth + 1, None))
                .collect();
            let mut pairs: Vec<(&ProcessSample, ProcessRow)> =
                kids.iter().copied().zip(sorted_kids.drain(..)).collect();
            pairs.sort_by(|(_, a), (_, b)| compare_rows(a, b, sort));
            for (kid, _) in pairs {
                visit(kid, depth + 1, children_map, expanded, sort, out);
            }
        }
    }

    let mut root_pairs: Vec<(&ProcessSample, ProcessRow)> = roots
        .into_iter()
        .map(|r| (r, sample_to_row(r, 0, None)))
        .collect();
    root_pairs.sort_by(|(_, a), (_, b)| compare_rows(a, b, sort));
    for (root, _) in root_pairs {
        visit(root, 0, &children_map, expanded, sort, &mut out);
    }
    out
}

fn sort_rows(rows: &mut [ProcessRow], sort: ProcessSort) {
    rows.sort_by(|a, b| compare_rows(a, b, sort));
}

fn compare_rows(a: &ProcessRow, b: &ProcessRow, sort: ProcessSort) -> std::cmp::Ordering {
    let ord = match sort.column {
        ProcessSortColumn::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
        ProcessSortColumn::Cpu => a.cpu.total_cmp(&b.cpu),
        ProcessSortColumn::Memory => a.memory.cmp(&b.memory),
        ProcessSortColumn::Disk => a.disk.unwrap_or(0).cmp(&b.disk.unwrap_or(0)),
        ProcessSortColumn::Gpu => a.gpu.unwrap_or(-1.0).total_cmp(&b.gpu.unwrap_or(-1.0)),
        ProcessSortColumn::Pid => a.pid.unwrap_or(0).cmp(&b.pid.unwrap_or(0)),
    };
    let ord = if sort.ascending { ord } else { ord.reverse() };
    ord.then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        .then_with(|| a.pid.cmp(&b.pid))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(pid: u32, name: &str, cpu: f64, memory: u64) -> ProcessSample {
        ProcessSample {
            pid,
            ppid: 1,
            start_time: 10,
            uid: 1000,
            user: Arc::from("alice"),
            name: Arc::from(name),
            command: Arc::from(name),
            cpu,
            memory,
            disk: None,
            gpu: None,
            stopped: false,
            app: None,
        }
    }

    #[test]
    fn process_rows_sort_by_logical_pid_column() {
        let samples = vec![
            sample(300, "gamma", 5.0, 100),
            sample(100, "alpha", 1.0, 300),
            sample(200, "beta", 9.0, 200),
        ];
        let rows = build_process_rows(
            &samples,
            ProcessArrangement::All,
            true,
            1000,
            "",
            &HashSet::new(),
            ProcessSort {
                column: ProcessSortColumn::Pid,
                ascending: true,
            },
        );
        let pids: Vec<Option<u32>> = rows.iter().map(|r| r.pid).collect();
        assert_eq!(pids, vec![Some(100), Some(200), Some(300)]);
    }
}
