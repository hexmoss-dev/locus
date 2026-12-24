//! Top-level `App` implementation for Locus: state management, suspension-aware
//! background sampling, D-Bus service actions, and modal overlays.

use crate::autostart;
use crate::format;
use crate::process_details;
use crate::sampler::{self, BASELINE, ProcessSample, Sampler, Snapshot, System};
use crate::settings::{ProcessArrangement, Settings, SettingsWriter};
use crate::state::{
    AddAppEntry, ConfirmAction, DetailsTab, FullLogModal, History, Message, PageId, ProcessRow,
    ProcessRowKey, ProcessSort, ProcessSortColumn, ServiceFilter, ServiceRow, ServiceSort,
    ServiceSortColumn, build_process_rows,
};
use crate::systemd::{self, BootTimes, Scope as ServiceScope, ServiceDetails};
use crate::tr;
use crate::ui::palette::Palette;
use crate::ui::{details, performance, preferences, processes, services, sidebar, startup};
use meridian_desktop::apps;
use meridian_toolkit::{
    Answer, App, Body, Context, MenuItem, Sender, ShortcutSection, Subscription, Task, Timer, View,
    alert,
};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const SERVICES_REFRESH_INTERVAL: Duration = Duration::from_secs(5);
const SERVICE_LOG_REFRESH_INTERVAL: Duration = Duration::from_secs(30);
/// Heavy detail tabs (`/proc/{pid}/task`, `/proc/{pid}/fd`, `/proc/{pid}/net`) refresh on a
/// slower cadence on background ticks; tab switches and selection changes still read immediately.
const HEAVY_DETAILS_REFRESH_INTERVAL: Duration = Duration::from_secs(5);

fn services_due_at(refreshed_at: Option<Instant>, now: Instant) -> bool {
    refreshed_at.is_none_or(|at| now.saturating_duration_since(at) >= SERVICES_REFRESH_INTERVAL)
}

fn service_log_due_at(refreshed: Option<&(String, Instant)>, unit: &str, now: Instant) -> bool {
    refreshed.is_none_or(|(cached_unit, at)| {
        cached_unit != unit || now.saturating_duration_since(*at) >= SERVICE_LOG_REFRESH_INTERVAL
    })
}

enum SampleSource {
    Live(Arc<Mutex<Option<Sampler>>>),
    #[cfg(feature = "demo")]
    Demo(Arc<Mutex<crate::demo::DemoSampler>>),
}

pub struct LocusApp {
    sender: Sender<Message>,
    source: SampleSource,
    settings: Settings,
    settings_writer: SettingsWriter,
    my_uid: u32,
    systemd_available: bool,

    // Window & lifecycle
    suspended: bool,
    active_page: PageId,
    details_open: bool,
    details_tab: DetailsTab,
    preferences_open: bool,

    // System readings & history
    system: Rc<System>,
    processes: Vec<ProcessSample>,
    history: Rc<RefCell<History>>,
    sample_gen: u64,
    sampling_busy: bool,
    baseline_timer: Option<Timer>,
    sample_task: Option<Task>,
    details_task: Option<Task>,
    services_task: Option<Task>,
    service_details_task: Option<Task>,
    startup_task: Option<Task>,
    log_task: Option<Task>,

    // Processes page state
    process_rows: Rc<[ProcessRow]>,
    process_sort: ProcessSort,
    process_search_open: bool,
    process_search_query: String,
    process_expanded: HashSet<ProcessRowKey>,
    process_tree_collapsed: HashSet<ProcessRowKey>,
    selected_process: Option<ProcessRowKey>,
    process_table_hovered: bool,
    process_details_cache: Option<(ProcessRowKey, process_details::Details)>,
    process_details_refreshed_at: Option<(ProcessRowKey, DetailsTab, Instant)>,

    // Services page state
    service_scope: ServiceScope,
    service_filter: ServiceFilter,
    service_search_open: bool,
    service_search_query: String,
    service_sort: ServiceSort,
    service_rows: Vec<ServiceRow>,
    service_visible: Rc<[ServiceRow]>,
    selected_service: Option<String>,
    services_loading: bool,
    services_refreshed_at: Option<Instant>,
    services_error: Option<String>,
    service_details_cache: Option<(String, ServiceDetails)>,
    service_log_refreshed: Option<(String, Instant)>,
    service_log_snippet: String,
    full_log: Option<FullLogModal>,

    // Startup page state
    startup_entries: Vec<autostart::Entry>,
    startup_times: HashMap<String, Duration>,
    boot_times: Option<BootTimes>,
    slowest_services: Vec<(String, Duration)>,
    startup_loaded: bool,
    add_app_open: bool,
    add_app_loading: bool,
    add_app_task: Option<Task>,
    add_app_query: String,
    installed_apps: Vec<AddAppEntry>,

    // Confirmation alert
    confirm: Option<ConfirmAction>,
}

impl LocusApp {
    pub fn new(sender: Sender<Message>, settings: Settings) -> Self {
        Self::new_with_writer(sender, settings, SettingsWriter::new())
    }

    fn new_with_writer(
        sender: Sender<Message>,
        settings: Settings,
        settings_writer: SettingsWriter,
    ) -> Self {
        format::set_binary(settings.binary_units);
        // SAFETY: geteuid is always safe to call and returns the process's effective UID.
        let my_uid = unsafe { libc::geteuid() };
        let systemd_available = systemd::is_running();
        let mut app = Self::with_source(
            sender,
            SampleSource::Live(Arc::new(Mutex::new(None))),
            settings,
            settings_writer,
            my_uid,
            systemd_available,
        );
        app.trigger_sample();
        app
    }

    #[cfg(feature = "demo")]
    pub fn new_demo(sender: Sender<Message>, settings: Settings) -> Self {
        format::set_binary(settings.binary_units);
        let mut demo_sampler = crate::demo::DemoSampler::new();
        let (history, snapshot) = demo_sampler.seed_history();
        let startup = crate::demo::startup_data();
        let mut app = Self::with_source(
            sender,
            SampleSource::Demo(Arc::new(Mutex::new(demo_sampler))),
            settings,
            SettingsWriter::disabled(),
            crate::demo::uid(),
            false,
        );
        app.history = Rc::new(RefCell::new(history));
        app.system = Rc::new(snapshot.system);
        app.sample_gen = 1;
        app.processes = snapshot.processes.unwrap_or_default();
        app.startup_entries = startup.entries;
        app.startup_times = startup.start_times;
        app.boot_times = startup.boot;
        app.slowest_services = startup.slowest;
        app.startup_loaded = true;
        app.rebuild_process_rows();
        app
    }

    fn with_source(
        sender: Sender<Message>,
        source: SampleSource,
        settings: Settings,
        settings_writer: SettingsWriter,
        my_uid: u32,
        systemd_available: bool,
    ) -> Self {
        Self {
            sender,
            source,
            settings,
            settings_writer,
            my_uid,
            systemd_available,
            suspended: false,
            active_page: PageId::Processes,
            details_open: false,
            details_tab: DetailsTab::Overview,
            preferences_open: false,
            system: Rc::new(System::default()),
            processes: Vec::new(),
            history: Rc::new(RefCell::new(History::default())),
            sample_gen: 0,
            sampling_busy: false,
            baseline_timer: None,
            sample_task: None,
            details_task: None,
            services_task: None,
            service_details_task: None,
            startup_task: None,
            log_task: None,
            process_rows: Rc::from([]),
            process_sort: ProcessSort {
                column: ProcessSortColumn::Cpu,
                ascending: false,
            },
            process_search_open: false,
            process_search_query: String::new(),
            process_expanded: HashSet::new(),
            process_tree_collapsed: HashSet::new(),
            selected_process: None,
            process_table_hovered: false,
            process_details_cache: None,
            process_details_refreshed_at: None,
            service_scope: ServiceScope::System,
            service_filter: ServiceFilter::All,
            service_search_open: false,
            service_search_query: String::new(),
            service_sort: ServiceSort {
                column: ServiceSortColumn::Name,
                ascending: true,
            },
            service_rows: Vec::new(),
            service_visible: Rc::from([]),
            selected_service: None,
            services_loading: false,
            services_refreshed_at: None,
            services_error: None,
            service_details_cache: None,
            service_log_refreshed: None,
            service_log_snippet: String::new(),
            full_log: None,
            startup_entries: Vec::new(),
            startup_times: HashMap::new(),
            boot_times: None,
            slowest_services: Vec::new(),
            startup_loaded: false,
            add_app_open: false,
            add_app_loading: false,
            add_app_task: None,
            add_app_query: String::new(),
            installed_apps: Vec::new(),
            confirm: None,
        }
    }

    fn is_demo(&self) -> bool {
        #[cfg(feature = "demo")]
        {
            matches!(self.source, SampleSource::Demo(_))
        }
        #[cfg(not(feature = "demo"))]
        {
            false
        }
    }

    fn save_settings(&mut self) {
        if !self.is_demo() {
            self.settings_writer.save(self.settings.clone());
        }
    }

    fn save_settings_debounced(&mut self) {
        if !self.is_demo() {
            self.settings_writer.schedule(self.settings.clone());
        }
    }

    fn current_interval(&self) -> Duration {
        let secs = if !self.suspended && self.active_page == PageId::Processes {
            self.settings.processes_interval
        } else {
            self.settings.resources_interval
        };
        Duration::from_secs(u64::from(secs.clamp(1, 10)))
    }

    fn trigger_sample(&mut self) {
        if self.sampling_busy {
            return;
        }
        self.sampling_busy = true;
        // When suspended, skip process/filesystem/focus reads while keeping cheap
        // system totals so graph histories have no gap.
        let scope = if self.suspended {
            sampler::Scope::default()
        } else {
            self.active_page
                .sampler_scope(self.details_open, self.selected_process.is_some())
        };
        match &self.source {
            SampleSource::Live(sampler) => {
                let sampler = Arc::clone(sampler);
                self.sample_task = Some(self.sender.spawn_blocking(move || {
                    let mut guard = sampler.lock().unwrap_or_else(|e| e.into_inner());
                    let sampler = guard.get_or_insert_with(Sampler::new);
                    Message::SnapshotArrived(Box::new(sampler.sample(scope)))
                }));
            }
            #[cfg(feature = "demo")]
            SampleSource::Demo(demo) => {
                let demo = Arc::clone(demo);
                self.sample_task = Some(self.sender.spawn_blocking(move || {
                    let mut guard = demo.lock().unwrap_or_else(|e| e.into_inner());
                    Message::SnapshotArrived(Box::new(guard.sample(scope)))
                }));
            }
        }
    }

    fn refresh_process_rows_for_snapshot(&mut self) {
        if self.process_table_hovered && !self.process_rows.is_empty() {
            // Keep existing row order while hovering so clicks never miss a moving target,
            // refreshing only the live numbers in place.
            let by_pid: HashMap<u32, &ProcessSample> =
                self.processes.iter().map(|p| (p.pid, p)).collect();
            let mut updated: Vec<ProcessRow> = self.process_rows.iter().cloned().collect();
            for row in &mut updated {
                if let Some(pid) = row.pid {
                    if let Some(sample) = by_pid.get(&pid) {
                        row.cpu = sample.cpu;
                        row.memory = sample.memory;
                        row.disk = sample.disk;
                        row.gpu = sample.gpu;
                        row.stopped = sample.stopped;
                    }
                } else {
                    let members: Vec<&ProcessSample> = row
                        .pids
                        .iter()
                        .filter_map(|(pid, _)| by_pid.get(pid).copied())
                        .collect();
                    if !members.is_empty() {
                        row.cpu = members.iter().map(|p| p.cpu).sum();
                        row.memory = members.iter().map(|p| p.memory).sum();
                        row.disk = members.iter().filter_map(|p| p.disk).reduce(|a, b| a + b);
                        row.gpu = members.iter().filter_map(|p| p.gpu).reduce(f64::max);
                        row.stopped = members.iter().all(|p| p.stopped);
                    }
                }
            }
            self.process_rows = Rc::from(updated);
            return;
        }
        self.rebuild_process_rows();
    }

    fn rebuild_process_rows(&mut self) {
        let toggled = match self.settings.arrangement {
            ProcessArrangement::Tree => &self.process_tree_collapsed,
            ProcessArrangement::Apps | ProcessArrangement::All => &self.process_expanded,
        };
        self.process_rows = Rc::from(build_process_rows(
            &self.processes,
            self.settings.arrangement,
            self.settings.show_all_processes,
            self.my_uid,
            &self.process_search_query,
            toggled,
            self.process_sort,
        ));
    }

    fn refresh_process_details(&mut self) {
        if self.is_demo() || !self.details_open || self.suspended {
            return;
        }
        let Some(key) = &self.selected_process else {
            return;
        };
        let Some(row) = self.process_rows.iter().find(|r| &r.key == key) else {
            return;
        };
        let key_owned = key.clone();
        let tab = self.details_tab;
        let section = tab.section();
        let pids = row.pids.clone();
        self.process_details_refreshed_at = Some((key_owned.clone(), tab, Instant::now()));
        // SAFETY: sysconf(_SC_CLK_TCK) is a read-only POSIX query.
        let ticks = unsafe { libc::sysconf(libc::_SC_CLK_TCK) }.max(1) as u64;
        self.details_task = Some(self.sender.spawn_blocking(move || {
            let details = process_details::read(&pids, ticks, section);
            Message::ProcessDetailsLoaded(key_owned, section, Box::new(details))
        }));
    }

    fn refresh_process_details_if_due(&mut self) {
        if self.details_tab == DetailsTab::Overview {
            self.refresh_process_details();
            return;
        }
        let Some(key) = &self.selected_process else {
            return;
        };
        let due = self.process_details_refreshed_at.as_ref().is_none_or(
            |(cached_key, cached_tab, at)| {
                cached_key != key
                    || *cached_tab != self.details_tab
                    || at.elapsed() >= HEAVY_DETAILS_REFRESH_INTERVAL
            },
        );
        if due {
            self.refresh_process_details();
        }
    }

    fn services_due(&self) -> bool {
        services_due_at(self.services_refreshed_at, Instant::now())
    }

    fn refresh_services(&mut self) {
        if !self.systemd_available {
            return;
        }
        self.services_loading = true;
        self.services_refreshed_at = Some(Instant::now());
        let scope = self.service_scope;
        self.services_task = Some(self.sender.spawn_blocking(move || {
            let result = systemd::list_services(scope).map(|states| {
                let usage = systemd::read_usage(scope);
                states
                    .into_iter()
                    .map(|state| {
                        let memory = usage.get(&state.name).copied().unwrap_or(0);
                        ServiceRow { state, memory }
                    })
                    .collect()
            });
            Message::ServicesLoaded(scope, result)
        }));
    }

    fn service_log_reuse_signature(
        &self,
        unit: &str,
        force_log: bool,
        now: Instant,
    ) -> Option<(u32, u64)> {
        if force_log || service_log_due_at(self.service_log_refreshed.as_ref(), unit, now) {
            return None;
        }
        self.service_details_cache
            .as_ref()
            .filter(|(u, _)| u == unit)
            .map(|(_, d)| (d.main_pid, d.active_since_usec))
    }

    fn refresh_service_details(&mut self, force_log: bool) {
        if !self.details_open || self.active_page != PageId::Services {
            return;
        }
        let Some(unit) = self.selected_service.clone() else {
            return;
        };
        let scope = self.service_scope;
        let cached_sig = self.service_log_reuse_signature(&unit, force_log, Instant::now());
        self.service_details_task = Some(self.sender.spawn_blocking(move || {
            let details = systemd::read_details(scope, &unit);
            let unchanged = matches!(
                (&details, cached_sig),
                (Ok(det), Some((pid, since)))
                    if det.main_pid == pid && det.active_since_usec == since
            );
            let log = if unchanged {
                None
            } else {
                Some(systemd::read_log(scope, &unit, 25).unwrap_or_default())
            };
            Message::ServiceDetailsLoaded(unit, details, log)
        }));
    }

    fn refresh_startup(&mut self) {
        if self.is_demo() {
            return;
        }
        self.startup_loaded = true;
        let has_systemd = self.systemd_available;
        self.startup_task = Some(self.sender.spawn_blocking(move || {
            let entries = autostart::list();
            let telemetry = if has_systemd {
                let units: Vec<(String, String)> = entries
                    .iter()
                    .map(|entry| (entry.id.clone(), autostart::unit_of(&entry.id)))
                    .collect();
                systemd::read_startup_telemetry(&units, 6)
            } else {
                systemd::StartupTelemetry::default()
            };
            Message::StartupLoaded {
                entries,
                start_times: telemetry.start_times,
                boot: telemetry.boot,
                slowest: telemetry.slowest,
            }
        }));
    }

    fn send_signal(&self, pids: Vec<(u32, u64)>, name: String, signal: i32) {
        if self.is_demo() {
            return;
        }
        self.sender
            .spawn_blocking(move || {
                let mut sent = 0usize;
                let mut denied = false;
                let mut vanished = 0usize;
                for (pid, start_time) in pids {
                    match process_details::send_signal(pid, start_time, signal) {
                        Ok(()) => sent += 1,
                        Err(err) if err.raw_os_error() == Some(libc::ESRCH) => vanished += 1,
                        Err(_) => denied = true,
                    }
                }
                Message::ProcessSignaled {
                    name,
                    signal,
                    sent,
                    vanished,
                    denied,
                }
            })
            .detach();
    }

    fn shortcut_sections(&self) -> Vec<ShortcutSection> {
        let search_label = if self.systemd_available {
            tr!("shortcuts-search-processes-or-services")
        } else {
            tr!("shortcuts-search-processes")
        };
        vec![ShortcutSection {
            title: tr!("shortcuts-navigation"),
            shortcuts: vec![
                (tr!("shortcuts-switch-pages"), vec!["<Alt>1..5".to_owned()]),
                (search_label, vec!["<Control>f".to_owned()]),
                (tr!("preferences"), vec!["<Control>comma".to_owned()]),
            ],
        }]
    }

    fn reveal_pid(&mut self, pid: u32) -> ProcessRowKey {
        if !self.process_search_query.is_empty() {
            self.process_search_query.clear();
            self.process_search_open = false;
        }
        match self.settings.arrangement {
            ProcessArrangement::All => ProcessRowKey::Pid(pid),
            ProcessArrangement::Apps => {
                let Some(app_id) = self
                    .processes
                    .iter()
                    .find(|p| p.pid == pid)
                    .and_then(|p| p.app.as_ref().map(|a| Arc::clone(&a.id)))
                else {
                    self.settings.arrangement = ProcessArrangement::All;
                    return ProcessRowKey::Pid(pid);
                };
                let members = self
                    .processes
                    .iter()
                    .filter(|p| {
                        (self.settings.show_all_processes || p.uid == self.my_uid)
                            && p.app.as_ref().is_some_and(|a| a.id == app_id)
                    })
                    .count();
                let group_key = ProcessRowKey::App(app_id);
                if members > 1 {
                    self.process_expanded.insert(group_key);
                    ProcessRowKey::Pid(pid)
                } else {
                    group_key
                }
            }
            ProcessArrangement::Tree => {
                let by_pid: HashMap<u32, u32> =
                    self.processes.iter().map(|p| (p.pid, p.ppid)).collect();
                let mut seen = HashSet::from([pid]);
                let mut current = pid;
                while let Some(&parent) = by_pid.get(&current) {
                    if !seen.insert(parent) || !by_pid.contains_key(&parent) {
                        break;
                    }
                    self.process_tree_collapsed
                        .remove(&ProcessRowKey::Pid(parent));
                    current = parent;
                }
                ProcessRowKey::Pid(pid)
            }
        }
    }

    fn selected_process_row(&self) -> Option<&ProcessRow> {
        let key = self.selected_process.as_ref()?;
        self.process_rows.iter().find(|r| &r.key == key)
    }

    fn selected_service_row(&self) -> Option<&ServiceRow> {
        let name = self.selected_service.as_deref()?;
        self.service_rows.iter().find(|r| r.state.name == name)
    }

    fn handle_snapshot(&mut self, snapshot: Snapshot) {
        self.sampling_busy = false;
        let unmeasured = snapshot.unmeasured;
        self.history.borrow_mut().record(&snapshot);
        self.system = Rc::new(snapshot.system);
        self.sample_gen = self.sample_gen.wrapping_add(1);
        if let Some(procs) = snapshot.processes {
            self.processes = procs;
            self.refresh_process_rows_for_snapshot();
            if let Some(row) = self.selected_process_row() {
                let pid_key = row
                    .pid
                    .unwrap_or_else(|| row.pids.first().map_or(0, |(p, _)| *p));
                let mem_pct = format::share(row.memory, self.system.memory.total);
                self.history
                    .borrow_mut()
                    .record_selected_process(pid_key, row.cpu, mem_pct);
            }
        }
        if unmeasured {
            // Schedule the 250ms baseline follow-up so rates and first graph points appear fast.
            self.baseline_timer = Some(self.sender.after(BASELINE, Message::Tick));
        } else if self.details_open && self.active_page != PageId::Services {
            self.refresh_process_details_if_due();
        }
    }

    fn render_confirm(&self, action: &ConfirmAction) -> View<Message> {
        match action {
            ConfirmAction::SignalProcess { name, signal, .. } => {
                let (title, body, confirm_label) = if *signal == libc::SIGKILL {
                    (
                        tr!("confirm-kill-process-title"),
                        tr!("confirm-kill-process-body", name = name),
                        tr!("action-kill"),
                    )
                } else {
                    (
                        tr!("confirm-end-process-title"),
                        tr!("confirm-end-process-body", name = name),
                        tr!("action-end"),
                    )
                };
                alert(title)
                    .body(body)
                    .answer(tr!("action-cancel"), Answer::Plain, Message::ConfirmCancel)
                    .answer(confirm_label, Answer::Destructive, Message::ConfirmProceed)
                    .into()
            }
            ConfirmAction::RemoveStartup(entry) => alert(tr!("confirm-remove-startup-title"))
                .body(tr!("confirm-remove-startup-body", name = &entry.name))
                .answer(tr!("action-cancel"), Answer::Plain, Message::ConfirmCancel)
                .answer(
                    tr!("action-remove"),
                    Answer::Destructive,
                    Message::ConfirmProceed,
                )
                .into(),
        }
    }
    fn apply_message(&mut self, message: Message) -> bool {
        match message {
            Message::SelectPage(page) => {
                if self.active_page == page {
                    return false;
                }
                self.active_page = page.clone();
                match page {
                    PageId::Services if self.service_rows.is_empty() || self.services_due() => {
                        self.refresh_services();
                    }
                    PageId::Startup if !self.startup_loaded => {
                        self.refresh_startup();
                    }
                    _ => {}
                }
                self.trigger_sample();
                true
            }
            Message::SnapshotArrived(snapshot) => {
                self.handle_snapshot(*snapshot);
                !self.suspended
            }
            Message::Tick => {
                self.trigger_sample();
                if self.active_page == PageId::Services
                    && !self.suspended
                    && !self.services_loading
                    && self.services_due()
                {
                    self.refresh_services();
                    self.refresh_service_details(false);
                }
                false
            }
            Message::WindowChanged(geom) => {
                let was_suspended = self.suspended;
                let prev_interval = self.current_interval();
                self.suspended = geom.state.suspended;
                let prev = (
                    self.settings.window_width,
                    self.settings.window_height,
                    self.settings.window_maximized,
                );
                if !geom.state.maximized && geom.width >= 360.0 && geom.height >= 294.0 {
                    self.settings.window_width = geom.width.round() as u32;
                    self.settings.window_height = geom.height.round() as u32;
                }
                self.settings.window_maximized = geom.state.maximized;
                if prev
                    != (
                        self.settings.window_width,
                        self.settings.window_height,
                        self.settings.window_maximized,
                    )
                {
                    self.save_settings_debounced();
                }
                if was_suspended && !self.suspended {
                    self.trigger_sample();
                    return true;
                }
                self.current_interval() != prev_interval
            }
            Message::ToggleDetails => {
                self.details_open = !self.details_open;
                if self.details_open {
                    if self.active_page == PageId::Services {
                        self.refresh_service_details(true);
                    } else {
                        self.refresh_process_details();
                    }
                }
                true
            }
            Message::OpenProcessDetails(key) => {
                self.selected_process = Some(key);
                self.details_open = true;
                self.refresh_process_details();
                true
            }
            Message::OpenServiceDetails(unit) => {
                self.selected_service = Some(unit);
                self.details_open = true;
                self.refresh_service_details(true);
                true
            }
            Message::SetDetailsTab(tab) => {
                if self.details_tab == tab {
                    return false;
                }
                self.details_tab = tab;
                if self.details_open && self.active_page != PageId::Services {
                    self.refresh_process_details();
                }
                true
            }

            // Processes
            Message::SetArrangement(_)
            | Message::ToggleProcessSearch
            | Message::ProcessSearchChanged(_)
            | Message::ProcessSortChanged(_)
            | Message::ProcessRowPressed(_)
            | Message::ProcessRowStepped(_)
            | Message::ProcessToggleExpand(_)
            | Message::ProcessTableHovered(_)
            | Message::JumpToPid(_)
            | Message::AskSignalProcess { .. }
            | Message::SendSignalImmediate { .. }
            | Message::SetNice { .. }
            | Message::SetIdlePriority { .. }
            | Message::ProcessSignaled { .. }
            | Message::ProcessPriorityDone { .. }
            | Message::ProcessDetailsLoaded(_, _, _)
            | Message::CopyText(_, _) => self.apply_process_message(message),

            // Services
            Message::SetServiceScope(_)
            | Message::SetServiceFilter(_)
            | Message::ToggleServiceSearch
            | Message::ServiceSearchChanged(_)
            | Message::ServiceSortChanged(_)
            | Message::ServiceRowPressed(_)
            | Message::ServiceRowStepped(_)
            | Message::ServicesLoaded(_, _)
            | Message::ServiceDetailsLoaded(_, _, _)
            | Message::RunServiceAction(_, _, _)
            | Message::ServiceActionDone(_, _)
            | Message::OpenFullLog(_, _)
            | Message::FullLogLoaded(_, _)
            | Message::FullLogSearchChanged(_)
            | Message::CloseFullLog => self.apply_service_message(message),

            // Startup
            Message::StartupLoaded { .. }
            | Message::ToggleStartupEntry(_, _)
            | Message::AskRemoveStartup(_)
            | Message::OpenAddAppDialog
            | Message::InstalledAppsLoaded(_)
            | Message::AddAppSearchChanged(_)
            | Message::AddStartupApp(_)
            | Message::CloseAddAppDialog
            | Message::StartupChanged(_) => self.apply_startup_message(message),

            // Preferences, graph range, and confirmation alert
            Message::SetGraphRange(_)
            | Message::OpenPreferences
            | Message::ClosePreferences
            | Message::SetResourcesInterval(_)
            | Message::SetProcessesInterval(_)
            | Message::SetBinaryUnits(_)
            | Message::SetShowAllProcesses(_)
            | Message::ConfirmProceed
            | Message::ConfirmCancel => self.apply_settings_or_confirm_message(message),
        }
    }

    fn apply_process_message(&mut self, message: Message) -> bool {
        match message {
            Message::SetArrangement(arr) => {
                if self.settings.arrangement == arr {
                    return false;
                }
                self.settings.arrangement = arr;
                self.process_table_hovered = false;
                self.save_settings();
                self.rebuild_process_rows();
                true
            }
            Message::ToggleProcessSearch => {
                self.process_search_open = !self.process_search_open;
                if !self.process_search_open && !self.process_search_query.is_empty() {
                    self.process_search_query.clear();
                    self.rebuild_process_rows();
                }
                true
            }
            Message::ProcessSearchChanged(query) => {
                if self.process_search_query == query {
                    return false;
                }
                self.process_search_query = query;
                self.rebuild_process_rows();
                true
            }
            Message::ProcessSortChanged(sort) => {
                if self.process_sort == sort && !self.process_table_hovered {
                    return false;
                }
                self.process_sort = sort;
                self.process_table_hovered = false;
                self.rebuild_process_rows();
                true
            }
            Message::ProcessRowPressed(idx) | Message::ProcessRowStepped(idx) => {
                let Some(row) = self.process_rows.get(idx) else {
                    return false;
                };
                if self.selected_process.as_ref() == Some(&row.key) {
                    return false;
                }
                self.selected_process = Some(row.key.clone());
                self.refresh_process_details();
                true
            }
            Message::ProcessToggleExpand(key) => {
                let toggled = match self.settings.arrangement {
                    ProcessArrangement::Tree => &mut self.process_tree_collapsed,
                    ProcessArrangement::Apps | ProcessArrangement::All => {
                        &mut self.process_expanded
                    }
                };
                if !toggled.remove(&key) {
                    toggled.insert(key);
                }
                self.process_table_hovered = false;
                self.rebuild_process_rows();
                true
            }
            Message::ProcessTableHovered(hovered) => {
                if self.process_table_hovered == hovered {
                    return false;
                }
                self.process_table_hovered = hovered;
                if !hovered {
                    self.rebuild_process_rows();
                    return true;
                }
                false
            }
            Message::JumpToPid(pid) => {
                self.active_page = PageId::Processes;
                let key = self.reveal_pid(pid);
                self.selected_process = Some(key);
                self.details_open = true;
                self.process_table_hovered = false;
                self.rebuild_process_rows();
                self.refresh_process_details();
                true
            }
            Message::AskSignalProcess { pids, name, signal } => {
                self.confirm = Some(ConfirmAction::SignalProcess { pids, name, signal });
                true
            }
            Message::SendSignalImmediate { pids, name, signal } => {
                self.send_signal(pids, name, signal);
                false
            }
            Message::SetNice { pids, nice } => {
                if self.is_demo() {
                    return false;
                }
                self.sender
                    .spawn_blocking(move || {
                        let mut ok = true;
                        for (pid, start_time) in pids {
                            if process_details::set_nice(pid, start_time, nice).is_err() {
                                ok = false;
                            }
                        }
                        Message::ProcessPriorityDone {
                            is_policy: false,
                            ok,
                        }
                    })
                    .detach();
                false
            }
            Message::SetIdlePriority { pids, idle } => {
                if self.is_demo() {
                    return false;
                }
                self.sender
                    .spawn_blocking(move || {
                        let mut ok = true;
                        for (pid, start_time) in pids {
                            if process_details::set_in_background(pid, start_time, idle).is_err() {
                                ok = false;
                            }
                        }
                        Message::ProcessPriorityDone {
                            is_policy: true,
                            ok,
                        }
                    })
                    .detach();
                false
            }
            Message::ProcessSignaled {
                name,
                signal,
                sent,
                vanished,
                denied,
            } => {
                let toast = if denied {
                    tr!("signal-permission-denied", name = &name)
                } else if sent == 0 && vanished > 0 {
                    tr!("signal-not-running", name = &name)
                } else {
                    match signal {
                        libc::SIGKILL => tr!("signal-killed", name = &name),
                        libc::SIGTERM => tr!("signal-ended", name = &name),
                        libc::SIGSTOP => tr!("signal-stopped", name = &name),
                        libc::SIGCONT => tr!("signal-continued", name = &name),
                        _ => tr!("signal-sent", name = &name),
                    }
                };
                self.sender.toast(toast);
                self.trigger_sample();
                false
            }
            Message::ProcessPriorityDone { is_policy, ok } => {
                let toast = match (is_policy, ok) {
                    (false, true) => tr!("toast-priority-updated"),
                    (false, false) => tr!("toast-priority-denied"),
                    (true, true) => tr!("toast-policy-updated"),
                    (true, false) => tr!("toast-policy-denied"),
                };
                self.sender.toast(toast);
                self.refresh_process_details();
                false
            }
            Message::ProcessDetailsLoaded(key, section, det) => {
                if self.selected_process.as_ref() != Some(&key) {
                    return false;
                }
                match &mut self.process_details_cache {
                    Some((cached_key, cached)) if *cached_key == key => {
                        cached.merge(section, *det);
                    }
                    cache => {
                        *cache = Some((key, *det));
                    }
                }
                true
            }
            Message::CopyText(text, toast_msg) => {
                self.sender.copy_text(text);
                self.sender.toast(toast_msg);
                false
            }
            _ => unreachable!(),
        }
    }

    fn apply_service_message(&mut self, message: Message) -> bool {
        match message {
            Message::SetServiceScope(scope) => {
                if self.service_scope == scope {
                    return false;
                }
                self.service_scope = scope;
                self.selected_service = None;
                self.service_details_cache = None;
                self.service_log_refreshed = None;
                self.service_log_snippet.clear();
                self.refresh_services();
                true
            }
            Message::SetServiceFilter(filter) => {
                if self.service_filter == filter {
                    return false;
                }
                self.service_filter = filter;
                self.service_visible = services::filter_and_sort(
                    &self.service_rows,
                    self.service_filter,
                    &self.service_search_query,
                    self.service_sort,
                );
                true
            }
            Message::ToggleServiceSearch => {
                self.service_search_open = !self.service_search_open;
                if !self.service_search_open && !self.service_search_query.is_empty() {
                    self.service_search_query.clear();
                    self.service_visible = services::filter_and_sort(
                        &self.service_rows,
                        self.service_filter,
                        &self.service_search_query,
                        self.service_sort,
                    );
                }
                true
            }
            Message::ServiceSearchChanged(query) => {
                if self.service_search_query == query {
                    return false;
                }
                self.service_search_query = query;
                self.service_visible = services::filter_and_sort(
                    &self.service_rows,
                    self.service_filter,
                    &self.service_search_query,
                    self.service_sort,
                );
                true
            }
            Message::ServiceSortChanged(sort) => {
                if self.service_sort == sort {
                    return false;
                }
                self.service_sort = sort;
                self.service_visible = services::filter_and_sort(
                    &self.service_rows,
                    self.service_filter,
                    &self.service_search_query,
                    self.service_sort,
                );
                true
            }
            Message::ServiceRowPressed(idx) | Message::ServiceRowStepped(idx) => {
                let Some(row) = self.service_visible.get(idx) else {
                    return false;
                };
                if self.selected_service.as_deref() == Some(row.state.name.as_str()) {
                    return false;
                }
                self.selected_service = Some(row.state.name.clone());
                self.refresh_service_details(true);
                true
            }
            Message::ServicesLoaded(scope, result) => {
                if scope != self.service_scope {
                    return false;
                }
                self.services_loading = false;
                match result {
                    Ok(rows) => {
                        self.services_error = None;
                        self.service_rows = rows;
                        self.service_visible = services::filter_and_sort(
                            &self.service_rows,
                            self.service_filter,
                            &self.service_search_query,
                            self.service_sort,
                        );
                    }
                    Err(err) => {
                        self.services_error = Some(err);
                    }
                }
                true
            }
            Message::ServiceDetailsLoaded(unit, details, log) => {
                if self.selected_service.as_deref() != Some(unit.as_str()) {
                    return false;
                }
                if let Ok(det) = details {
                    self.service_details_cache = Some((unit.clone(), det));
                }
                if let Some(log) = log {
                    self.service_log_refreshed = Some((unit, Instant::now()));
                    self.service_log_snippet = log;
                }
                true
            }
            Message::RunServiceAction(scope, unit, action) => {
                self.sender
                    .spawn_blocking(move || {
                        let res = systemd::perform(scope, &unit, action);
                        Message::ServiceActionDone(unit, res)
                    })
                    .detach();
                false
            }
            Message::ServiceActionDone(unit, result) => {
                match result {
                    Ok(()) => {
                        self.sender
                            .toast(tr!("toast-service-updated", unit = &unit));
                        self.refresh_services();
                        self.refresh_service_details(true);
                    }
                    Err(err) => {
                        self.sender.toast(format!("{unit}: {err}"));
                    }
                }
                false
            }
            Message::OpenFullLog(scope, unit) => {
                self.log_task = Some(self.sender.spawn_blocking(move || {
                    let res = systemd::read_log(scope, &unit, 1000);
                    Message::FullLogLoaded(unit, res)
                }));
                false
            }
            Message::FullLogLoaded(unit, result) => match result {
                Ok(text) => {
                    let body = if text.trim().is_empty() {
                        tr!("log-no-entries")
                    } else {
                        text
                    };
                    self.full_log = Some(FullLogModal {
                        unit,
                        text: body,
                        query: String::new(),
                    });
                    true
                }
                Err(err) => {
                    self.sender.toast(err);
                    false
                }
            },
            Message::FullLogSearchChanged(query) => {
                let Some(modal) = &mut self.full_log else {
                    return false;
                };
                if modal.query == query {
                    return false;
                }
                modal.query = query;
                true
            }
            Message::CloseFullLog => self.full_log.take().is_some(),
            _ => unreachable!(),
        }
    }

    fn apply_startup_message(&mut self, message: Message) -> bool {
        match message {
            Message::StartupLoaded {
                entries,
                start_times,
                boot,
                slowest,
            } => {
                self.startup_entries = entries;
                self.startup_times = start_times;
                self.boot_times = boot;
                self.slowest_services = slowest;
                true
            }
            Message::ToggleStartupEntry(entry, enabled) => {
                if self.is_demo() {
                    if let Some(target) = self.startup_entries.iter_mut().find(|e| e.id == entry.id)
                    {
                        target.enabled = enabled;
                    }
                    return true;
                }
                self.sender
                    .spawn_blocking(move || {
                        Message::StartupChanged(
                            autostart::set_enabled(&entry, enabled).map_err(|e| e.to_string()),
                        )
                    })
                    .detach();
                false
            }
            Message::AskRemoveStartup(entry) => {
                self.confirm = Some(ConfirmAction::RemoveStartup(entry));
                true
            }
            Message::OpenAddAppDialog => {
                self.add_app_query.clear();
                self.add_app_open = true;
                #[cfg(feature = "demo")]
                if self.is_demo() {
                    let existing: HashSet<&str> =
                        self.startup_entries.iter().map(|e| e.id.as_str()).collect();
                    self.installed_apps = crate::demo::addable_apps(&existing);
                    self.add_app_loading = false;
                    return true;
                }
                let existing: HashSet<String> =
                    self.startup_entries.iter().map(|e| e.id.clone()).collect();
                self.installed_apps.clear();
                self.add_app_loading = true;
                self.add_app_task = Some(self.sender.spawn_blocking(move || {
                    Message::InstalledAppsLoaded(Self::collect_installed_apps(&existing))
                }));
                true
            }
            Message::InstalledAppsLoaded(list) => {
                self.add_app_loading = false;
                self.installed_apps = list;
                self.add_app_open
            }
            Message::AddAppSearchChanged(query) => {
                if self.add_app_query == query {
                    return false;
                }
                self.add_app_query = query;
                true
            }
            Message::AddStartupApp(desktop_id) => {
                self.add_app_open = false;
                self.add_app_loading = false;
                self.add_app_task = None;
                if self.is_demo() {
                    return true;
                }
                self.sender
                    .spawn_blocking(move || {
                        Message::StartupChanged(
                            autostart::add(&desktop_id).map_err(|e| e.to_string()),
                        )
                    })
                    .detach();
                true
            }
            Message::CloseAddAppDialog => {
                if !self.add_app_open {
                    return false;
                }
                self.add_app_open = false;
                self.add_app_loading = false;
                self.add_app_task = None;
                true
            }
            Message::StartupChanged(result) => {
                if let Err(err) = result {
                    self.sender.toast(err);
                }
                self.refresh_startup();
                false
            }
            _ => unreachable!(),
        }
    }

    fn collect_installed_apps(existing: &HashSet<String>) -> Vec<AddAppEntry> {
        let mut list: Vec<AddAppEntry> = apps::all()
            .into_iter()
            .filter(|entry| entry.shows() && !existing.contains(entry.app_id()))
            .map(|entry| AddAppEntry {
                desktop_id: entry.id().to_owned(),
                name: entry.name(),
                comment: entry.comment().unwrap_or_default(),
                icon: entry.string("Icon").filter(|i| !i.is_empty()),
            })
            .collect();
        list.sort_by_key(|a| a.name.to_lowercase());
        list
    }

    fn apply_settings_or_confirm_message(&mut self, message: Message) -> bool {
        match message {
            Message::SetGraphRange(range) => {
                if self.settings.graph_range == range {
                    return false;
                }
                self.settings.graph_range = range;
                self.save_settings();
                true
            }
            Message::OpenPreferences => {
                if self.preferences_open {
                    return false;
                }
                self.preferences_open = true;
                true
            }
            Message::ClosePreferences => {
                if !self.preferences_open {
                    return false;
                }
                self.preferences_open = false;
                true
            }
            Message::SetResourcesInterval(secs) => {
                if self.settings.resources_interval == secs {
                    return false;
                }
                self.settings.resources_interval = secs;
                self.save_settings();
                true
            }
            Message::SetProcessesInterval(secs) => {
                if self.settings.processes_interval == secs {
                    return false;
                }
                self.settings.processes_interval = secs;
                self.save_settings();
                true
            }
            Message::SetBinaryUnits(binary) => {
                if self.settings.binary_units == binary {
                    return false;
                }
                self.settings.binary_units = binary;
                format::set_binary(binary);
                self.save_settings();
                true
            }
            Message::SetShowAllProcesses(all) => {
                if self.settings.show_all_processes == all {
                    return false;
                }
                self.settings.show_all_processes = all;
                self.save_settings();
                self.rebuild_process_rows();
                true
            }
            Message::ConfirmProceed => {
                let Some(action) = self.confirm.take() else {
                    return false;
                };
                match action {
                    ConfirmAction::SignalProcess { pids, name, signal } => {
                        self.send_signal(pids, name, signal);
                    }
                    ConfirmAction::RemoveStartup(entry) => {
                        if self.is_demo() {
                            self.startup_entries.retain(|e| e.id != entry.id);
                        } else {
                            self.sender
                                .spawn_blocking(move || {
                                    Message::StartupChanged(
                                        autostart::remove(&entry).map_err(|e| e.to_string()),
                                    )
                                })
                                .detach();
                        }
                    }
                }
                true
            }
            Message::ConfirmCancel => self.confirm.take().is_some(),
            _ => unreachable!(),
        }
    }
}

impl App for LocusApp {
    type Message = Message;

    fn update(&mut self, message: Message) {
        let _ = self.apply_message(message);
    }

    fn update_changed(&mut self, message: Message) -> bool {
        self.apply_message(message)
    }

    fn body(&self, cx: &Context) -> Body<Message> {
        let interval_secs = self.settings.resources_interval;
        let palette = Palette::for_style(cx.style());
        let narrow = cx.narrow();
        let side = sidebar::view(sidebar::SidebarProps {
            open: cx.sidebar_open(),
            sample_gen: self.sample_gen,
            system: &self.system,
            history: &self.history,
            active: &self.active_page,
            range: self.settings.graph_range,
            interval_secs,
            systemd_available: self.systemd_available,
            binary_units: self.settings.binary_units,
            scheme: cx.style().scheme,
            density: cx.style().density,
        });

        let win_w = cx
            .size()
            .map_or(self.settings.window_width as f32, |(w, _)| w);
        let docked_side = if cx.sidebar_open() && !cx.sidebar_floating() {
            280.0
        } else {
            0.0
        };
        let docked_info = if self.details_open && !cx.info_floating() {
            360.0
        } else {
            0.0
        };
        let content_width = (win_w - docked_side - docked_info).max(320.0);
        let top_clearance = meridian_toolkit::toolbar_height(cx.style().corner_scale);
        let bottom_clearance = cx.bottom_clearance();

        let history = self.history.borrow();
        let perf_ctx = performance::PerformanceContext {
            system: &self.system,
            history: &history,
            range: self.settings.graph_range,
            interval_secs,
            narrow,
            palette: &palette,
        };

        let page = match &self.active_page {
            PageId::Processes => processes::page(processes::ProcessesProps {
                rows: &self.process_rows,
                has_processes: !self.processes.is_empty(),
                system: &self.system,
                arrangement: self.settings.arrangement,
                search_open: self.process_search_open,
                search_query: &self.process_search_query,
                sort: self.process_sort,
                selected: self.selected_process.as_ref(),
                content_width,
                narrow,
                top_clearance,
                bottom_clearance,
                style: cx.style(),
            }),
            PageId::Services => services::page(services::ServicesProps {
                all_rows: &self.service_rows,
                visible_rows: &self.service_visible,
                scope: self.service_scope,
                filter: self.service_filter,
                search_open: self.service_search_open,
                search_query: &self.service_search_query,
                sort: self.service_sort,
                selected: self.selected_service.as_deref(),
                loading: self.services_loading,
                error: self.services_error.as_deref(),
                content_width,
                narrow,
                top_clearance,
                bottom_clearance,
            }),
            PageId::Startup => startup::page(startup::StartupProps {
                entries: &self.startup_entries,
                start_times: &self.startup_times,
                boot: self.boot_times.as_ref(),
                slowest: &self.slowest_services,
            }),
            PageId::Cpu => performance::cpu_page(&perf_ctx, &self.processes),
            PageId::Memory => performance::memory_page(&perf_ctx, &self.processes),
            PageId::Disk(name) => performance::disk_page(&perf_ctx, name),
            PageId::Network(name) => performance::network_page(&perf_ctx, name),
            PageId::Gpu(slot) => performance::gpu_page(&perf_ctx, slot, &self.processes),
        };

        let proc_det = self
            .process_details_cache
            .as_ref()
            .filter(|(k, _)| self.selected_process.as_ref() == Some(k))
            .map(|(_, d)| d);
        let svc_det = self
            .service_details_cache
            .as_ref()
            .filter(|(u, _)| self.selected_service.as_deref() == Some(u.as_str()))
            .map(|(_, d)| d);

        let info_panel = details::view(details::DetailsProps {
            active_page: &self.active_page,
            selected_process: self.selected_process_row(),
            process_details: proc_det,
            details_tab: self.details_tab,
            selected_service: self.selected_service_row(),
            service_scope: self.service_scope,
            service_details: svc_det,
            service_log: &self.service_log_snippet,
            history: &history,
            range: self.settings.graph_range,
            interval_secs,
            palette: &palette,
        });

        let mut body = Body::sidebar(side, page)
            .window_title(tr!("window-title"))
            .sidebar_width(256.0, 296.0)
            .sidebar_proportional()
            .info(info_panel)
            .info_width(360.0, 400.0)
            .info_open(self.details_open, Message::ToggleDetails)
            .on_window_change(Message::WindowChanged)
            .menu(vec![vec![MenuItem::new(
                tr!("preferences"),
                Message::OpenPreferences,
            )]])
            .shortcuts(self.shortcut_sections())
            .shortcut("<Control>comma", Message::OpenPreferences)
            .shortcut("<Alt>1", Message::SelectPage(PageId::Processes))
            .shortcut("<Alt>3", Message::SelectPage(PageId::Startup))
            .shortcut("<Alt>4", Message::SelectPage(PageId::Cpu))
            .shortcut("<Alt>5", Message::SelectPage(PageId::Memory));

        if self.systemd_available {
            body = body.shortcut("<Alt>2", Message::SelectPage(PageId::Services));
        }
        match self.active_page {
            PageId::Processes => {
                body = body.shortcut("<Control>f", Message::ToggleProcessSearch);
            }
            PageId::Services => {
                body = body.shortcut("<Control>f", Message::ToggleServiceSearch);
            }
            _ => {}
        }

        if self.preferences_open {
            body = body.over([preferences::dialog(&self.settings)]);
        }
        if self.add_app_open {
            body = body.over([startup::add_app_dialog(
                &self.installed_apps,
                &self.add_app_query,
                self.add_app_loading,
            )]);
        }
        if let Some(modal) = &self.full_log {
            body = body.over([details::full_log_dialog(modal)]);
        }
        if let Some(action) = &self.confirm {
            body = body.over([self.render_confirm(action)]);
        }

        body
    }

    fn subscriptions(&self, _cx: &Context) -> Vec<Subscription<Message>> {
        vec![Subscription::new(
            self.current_interval(),
            |period, sender| sender.every(period, Message::Tick),
        )]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::GraphRange;
    use meridian_toolkit::testing::AppDriver;
    use meridian_toolkit::{CheckState, WindowState};
    use std::cell::Cell;

    struct CountingApp {
        inner: LocusApp,
        body_calls: Cell<usize>,
        tick_changed: Cell<Option<bool>>,
    }

    impl App for CountingApp {
        type Message = Message;

        fn update(&mut self, message: Message) {
            self.inner.update(message);
        }

        fn update_changed(&mut self, message: Message) -> bool {
            let is_tick = matches!(message, Message::Tick);
            let changed = self.inner.update_changed(message);
            if is_tick {
                self.tick_changed.set(Some(changed));
            }
            changed
        }

        fn body(&self, cx: &Context) -> Body<Message> {
            self.body_calls.set(self.body_calls.get() + 1);
            self.inner.body(cx)
        }
    }

    #[test]
    fn update_changed_skips_noop_and_suspended_rebuilds() {
        let mut driver = AppDriver::with_size(1280.0, 800.0, |sender| CountingApp {
            inner: LocusApp::new(sender, Settings::default()),
            body_calls: Cell::new(0),
            tick_changed: Cell::new(None),
        });
        // Wait for both the initial snapshot and its one-shot baseline follow-up so no
        // background sample can finish mid-assertion and trigger an unrelated rebuild.
        driver.run_until("baseline sample", |d| {
            d.with(|app| {
                !app.inner.processes.is_empty()
                    && !app.inner.history.borrow().cpu.window(1).is_empty()
                    && !app.inner.sampling_busy
            })
        });
        assert_eq!(driver.with(|app| app.tick_changed.get()), Some(false));

        let baseline = driver.with(|app| app.body_calls.get());
        driver.send(Message::SelectPage(PageId::Processes));
        driver.send(Message::ProcessTableHovered(true));
        driver.send(Message::ProcessTableHovered(true));
        assert_eq!(driver.with(|app| app.body_calls.get()), baseline);

        driver.send(Message::ProcessTableHovered(false));
        assert_eq!(driver.with(|app| app.body_calls.get()), baseline + 1);

        let mut suspended = WindowState::default();
        suspended.suspended = true;
        driver.set_window_state(suspended);
        let while_suspended = driver.with(|app| app.body_calls.get());
        driver.send(Message::Tick);
        driver.send(Message::SnapshotArrived(Box::new(Snapshot {
            system: System::default(),
            processes: None,
            unmeasured: false,
        })));
        assert_eq!(driver.with(|app| app.body_calls.get()), while_suspended);

        driver.set_window_state(WindowState::default());
        assert!(driver.with(|app| app.body_calls.get()) > while_suspended);
    }

    #[test]
    fn app_driver_exposes_primary_views_and_preferences_modal() {
        let mut driver = AppDriver::with_size(1280.0, 800.0, |sender| {
            LocusApp::new(sender, Settings::default())
        });
        driver.run_until("initial snapshot", |d| {
            d.with(|app| !app.processes.is_empty())
        });

        assert!(driver.shows("Processes"));
        assert!(driver.shows("Search"));
        assert_eq!(driver.check_state("Search"), Some(CheckState::Unchecked));

        driver.shortcut("<Control>comma");
        assert!(driver.shows("Preferences"));
        assert!(driver.shows("Binary Units"));

        driver.send(Message::ClosePreferences);
        assert!(!driver.shows("Binary Units"));

        driver.shortcut("<Control>f");
        assert!(driver.with(|app| app.process_search_open));
        assert_eq!(driver.check_state("Search"), Some(CheckState::Checked));

        driver.send(Message::ProcessTableHovered(true));
        driver.send(Message::ProcessSearchChanged(
            "zzzznonexistent-process".to_owned(),
        ));
        assert!(driver.with(|app| app.process_rows.is_empty()));
        assert!(driver.shows("No Matching Processes"));

        driver.send(Message::SelectPage(PageId::Services));
        assert_eq!(driver.check_state("Search"), Some(CheckState::Unchecked));
        driver.send(Message::ToggleServiceSearch);
        assert!(driver.with(|app| app.service_search_open));
        assert_eq!(driver.check_state("Search"), Some(CheckState::Checked));
    }

    #[test]
    fn jump_to_pid_reveals_app_and_tree_rows() {
        let mut driver = AppDriver::with_size(1280.0, 800.0, |sender| {
            LocusApp::new(sender, Settings::default())
        });
        driver.run_until("initial snapshot", |d| {
            d.with(|app| !app.processes.is_empty())
        });
        let single_app = Arc::new(sampler::App {
            id: Arc::from("org.example.Solo"),
            name: Arc::from("Solo"),
            icon: None,
        });
        let multi_app = Arc::new(sampler::App {
            id: Arc::from("org.example.Browser"),
            name: Arc::from("Browser"),
            icon: None,
        });
        let make =
            |pid: u32, ppid: u32, name: &str, app: Option<Arc<sampler::App>>| ProcessSample {
                pid,
                ppid,
                start_time: 100,
                app,
                name: Arc::from(name),
                command: Arc::from(name),
                uid: 1000,
                user: Arc::from("alice"),
                cpu: 5.0,
                memory: 1024,
                disk: None,
                gpu: None,
                stopped: false,
            };
        let samples = vec![
            make(10, 1, "solo", Some(single_app)),
            make(20, 1, "browser-main", Some(Arc::clone(&multi_app))),
            make(21, 20, "browser-tab", Some(multi_app)),
            make(30, 1, "parent", None),
            make(31, 30, "child", None),
        ];
        driver.send(Message::SnapshotArrived(Box::new(Snapshot {
            system: System::default(),
            processes: Some(samples),
            unmeasured: false,
        })));

        // Single-process app in Apps mode selects the App row itself.
        driver.send(Message::ProcessSearchChanged("unrelated".to_owned()));
        driver.send(Message::JumpToPid(10));
        assert!(driver.with(|app| app.selected_process_row().is_some()));

        // Multi-process collapsed app in Apps mode expands the app and selects the PID row.
        driver.send(Message::JumpToPid(21));
        assert!(driver.with(|app| {
            app.selected_process_row()
                .is_some_and(|row| row.pid == Some(21))
        }));

        // Nested process in Tree mode expands its ancestors and selects the child PID row.
        driver.send(Message::SetArrangement(ProcessArrangement::Tree));
        driver.send(Message::JumpToPid(31));
        assert!(driver.with(|app| {
            app.selected_process_row()
                .is_some_and(|row| row.pid == Some(31))
        }));
    }

    #[test]
    fn narrow_pages_float_switchers_in_bottom_bar() {
        let count_text = |d: &AppDriver<LocusApp>, text: &str| {
            d.texts().iter().filter(|t| t.as_str() == text).count()
        };
        let mut driver = AppDriver::with_size(360.0, 640.0, |sender| {
            LocusApp::new(sender, Settings::default())
        });
        driver.run_until("initial snapshot", |d| {
            d.with(|app| !app.processes.is_empty())
        });

        assert!(driver.shows("Processes"));
        assert_eq!(count_text(&driver, "Tree"), 1);
        let proc_bar = driver
            .drawn_background_of_key("bottom-bar")
            .expect("narrow processes switcher should draw in bottom bar");
        assert!(proc_bar.rect.y > 500.0, "processes bar: {proc_bar:?}");
        driver.press("Tree");
        assert_eq!(
            driver.with(|app| app.settings.arrangement),
            ProcessArrangement::Tree
        );
        driver.shortcut("<Control>f");
        assert_eq!(driver.check_state("Search"), Some(CheckState::Checked));
        assert_eq!(count_text(&driver, "Tree"), 1);

        driver.send(Message::SelectPage(PageId::Services));
        assert!(driver.shows("Services") && driver.shows("Search"));
        assert_eq!(count_text(&driver, "User"), 1);
        driver.press("User");
        assert_eq!(driver.with(|app| app.service_scope), ServiceScope::User);

        driver.send(Message::SelectPage(PageId::Cpu));
        assert_eq!(count_text(&driver, "5 min"), 1);
        let cpu_bar = driver
            .drawn_background_of_key("bottom-bar")
            .expect("narrow range switcher should draw in bottom bar");
        assert!(cpu_bar.rect.y > 500.0, "range bar: {cpu_bar:?}");
        driver.press("5 min");
        assert_eq!(
            driver.with(|app| app.settings.graph_range),
            GraphRange::FiveMinutes
        );
    }

    #[test]
    fn services_refresh_cadence_respects_five_second_limit() {
        let now = Instant::now();
        assert!(services_due_at(None, now));
        assert!(!services_due_at(Some(now), now));
        assert!(!services_due_at(
            Some(now),
            now + SERVICES_REFRESH_INTERVAL - Duration::from_millis(1),
        ));
        assert!(services_due_at(Some(now), now + SERVICES_REFRESH_INTERVAL));
    }

    #[test]
    fn service_log_refreshes_periodically_even_when_pid_and_timestamp_match() {
        let mut driver = AppDriver::with_size(1280.0, 800.0, |sender| {
            LocusApp::new_with_writer(
                sender,
                Settings::default(),
                SettingsWriter::with_path(None, Duration::from_secs(1)),
            )
        });
        let unit = "sshd.service".to_owned();
        let details = ServiceDetails {
            main_pid: 4242,
            active_since_usec: 1_700_000_000,
            ..ServiceDetails::default()
        };
        driver.send(Message::OpenServiceDetails(unit.clone()));
        driver.send(Message::ServiceDetailsLoaded(
            unit.clone(),
            Ok(details.clone()),
            Some("first line".to_owned()),
        ));

        let loaded_at = driver
            .with(|app| app.service_log_refreshed.as_ref().map(|(_, at)| *at))
            .expect("log refresh timestamp recorded");
        assert_eq!(
            driver.with(|app| app.service_log_reuse_signature(&unit, false, loaded_at)),
            Some((4242, 1_700_000_000))
        );
        assert_eq!(
            driver.with(|app| app.service_log_reuse_signature(&unit, true, loaded_at)),
            None
        );
        assert_eq!(
            driver.with(|app| app.service_log_reuse_signature("other.service", false, loaded_at)),
            None
        );
        assert_eq!(
            driver.with(|app| app.service_log_reuse_signature(
                &unit,
                false,
                loaded_at + SERVICE_LOG_REFRESH_INTERVAL - Duration::from_millis(1),
            )),
            Some((4242, 1_700_000_000))
        );
        assert_eq!(
            driver.with(|app| app.service_log_reuse_signature(
                &unit,
                false,
                loaded_at + SERVICE_LOG_REFRESH_INTERVAL,
            )),
            None
        );

        driver.send(Message::ServiceDetailsLoaded(
            unit.clone(),
            Ok(details),
            None,
        ));
        assert_eq!(
            driver.with(|app| app.service_log_refreshed.as_ref().map(|(_, at)| *at)),
            Some(loaded_at)
        );
        assert_eq!(
            driver.with(|app| app.service_log_snippet.clone()),
            "first line"
        );
    }

    #[test]
    fn processes_tabs_switch_cleanly_between_apps_tree_and_all() {
        let mut driver = AppDriver::with_size(1280.0, 800.0, |sender| {
            LocusApp::new(sender, Settings::default())
        });
        driver.run_until("initial snapshot", |d| {
            d.with(|app| !app.processes.is_empty() && !app.sampling_busy)
        });

        let browser = Arc::new(sampler::App {
            id: Arc::from("org.example.Browser"),
            name: Arc::from("Browser"),
            icon: None,
        });
        let make = |pid: u32, ppid: u32, name: &str, cpu: f64, app: Option<Arc<sampler::App>>| {
            ProcessSample {
                pid,
                ppid,
                start_time: 100,
                app,
                name: Arc::from(name),
                command: Arc::from(name),
                uid: 1000,
                user: Arc::from("alice"),
                cpu,
                memory: 1024,
                disk: None,
                gpu: None,
                stopped: false,
            }
        };
        let samples = vec![
            make(1, 0, "systemd", 0.1, None),
            make(10, 1, "avahi-daemon", 0.2, None),
            make(20, 1, "browser-main", 4.0, Some(Arc::clone(&browser))),
            make(21, 20, "browser-tab", 2.0, Some(browser)),
        ];
        driver.send(Message::SnapshotArrived(Box::new(Snapshot {
            system: System::default(),
            processes: Some(samples),
            unmeasured: false,
        })));

        // Apps tab shows only user applications, never raw daemons.
        assert_eq!(
            driver.with(|app| app.settings.arrangement),
            ProcessArrangement::Apps
        );
        assert!(driver.shows("Browser"));
        assert!(!driver.shows("avahi-daemon"));
        assert!(!driver.shows("systemd"));

        // Switching to Tree shows the expanded parent-child hierarchy.
        driver.press("Tree");
        assert_eq!(
            driver.with(|app| app.settings.arrangement),
            ProcessArrangement::Tree
        );
        assert!(driver.shows("systemd"));
        assert!(driver.shows("browser-main"));
        assert!(driver.shows("browser-tab"));
        assert!(driver.shows("avahi-daemon"));
        let tree_depths: Vec<(String, usize)> = driver.with(|app| {
            app.process_rows
                .iter()
                .map(|r| (r.name.to_string(), r.depth))
                .collect()
        });
        assert_eq!(
            tree_depths,
            vec![
                ("systemd".to_owned(), 0),
                ("browser-main".to_owned(), 1),
                ("browser-tab".to_owned(), 2),
                ("avahi-daemon".to_owned(), 1),
            ]
        );

        // Collapsing a parent branch in Tree hides its child.
        driver.send(Message::ProcessToggleExpand(ProcessRowKey::Pid(20)));
        assert!(!driver.shows("browser-tab"));

        // Switching to All shows every process flat with no hierarchy.
        driver.press("All");
        assert_eq!(
            driver.with(|app| app.settings.arrangement),
            ProcessArrangement::All
        );
        assert!(driver.shows("browser-main"));
        assert!(driver.shows("browser-tab"));
        assert!(driver.shows("avahi-daemon"));
        assert!(driver.shows("systemd"));
        assert!(driver.with(|app| {
            app.process_rows
                .iter()
                .all(|r| r.depth == 0 && r.expanded.is_none())
        }));

        // Switching back to Apps restores app-only rows and handles JumpToPid for a daemon.
        driver.press("Apps");
        assert!(driver.shows("Browser"));
        assert!(!driver.shows("avahi-daemon"));
        driver.send(Message::JumpToPid(10));
        assert_eq!(
            driver.with(|app| app.settings.arrangement),
            ProcessArrangement::All
        );
        assert!(driver.with(|app| {
            app.selected_process_row()
                .is_some_and(|row| row.pid == Some(10))
        }));

        // Empty Apps tab when only background processes run shows a clear empty state.
        driver.press("Apps");
        driver.send(Message::SnapshotArrived(Box::new(Snapshot {
            system: System::default(),
            processes: Some(vec![make(1, 0, "systemd", 0.1, None)]),
            unmeasured: false,
        })));
        assert!(driver.with(|app| app.process_rows.is_empty()));
        assert!(driver.shows("No Running Apps"));
    }

    #[test]
    fn window_resize_debounces_and_flushes_on_drop() {
        let dir = std::env::temp_dir().join(format!("locus-app-resize-{}", std::process::id()));
        let path = dir.join("settings.conf");
        let _ = std::fs::remove_dir_all(&dir);
        {
            let writer = SettingsWriter::with_path(Some(path.clone()), Duration::from_secs(30));
            let mut driver = AppDriver::with_size(1040.0, 720.0, |sender| {
                LocusApp::new_with_writer(sender, Settings::default(), writer)
            });
            for w in [1100.0, 1150.0, 1280.0] {
                driver.send(Message::WindowChanged(
                    meridian_toolkit::WindowGeometry::new(w, 840.0),
                ));
            }
            assert!(
                !path.exists(),
                "window resize should debounce writes instead of blocking synchronously"
            );
        }
        let saved = Settings::load_from(&path);
        assert_eq!((saved.window_width, saved.window_height), (1280, 840));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn open_add_app_dialog_loads_apps_off_thread() {
        let mut driver = AppDriver::with_size(1280.0, 800.0, |sender| {
            LocusApp::new_with_writer(
                sender,
                Settings::default(),
                SettingsWriter::with_path(None, Duration::from_secs(1)),
            )
        });
        driver.send(Message::OpenAddAppDialog);
        assert!(driver.with(|app| app.add_app_open));
        assert!(driver.shows("Add Startup App"));
        driver.run_until("installed apps loaded", |d| {
            d.with(|app| !app.add_app_loading)
        });
        driver.send(Message::CloseAddAppDialog);
        assert!(driver.with(|app| !app.add_app_open));
    }

    #[test]
    fn signal_and_priority_messages_run_off_thread() {
        use std::os::unix::process::ExitStatusExt;
        use std::process::Command;

        let mut child = Command::new("sleep").arg("30").spawn().unwrap();
        let pid = child.id();
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
        let started = crate::procfs::parse_stat(&stat).unwrap().start_time;

        let mut driver = AppDriver::with_size(1280.0, 800.0, |sender| {
            LocusApp::new_with_writer(
                sender,
                Settings::default(),
                SettingsWriter::with_path(None, Duration::from_secs(1)),
            )
        });
        driver.send(Message::SetNice {
            pids: vec![(pid, started)],
            nice: 5,
        });
        driver.run_until("nice applied off-thread", |_| {
            process_details::read(&[(pid, started)], 100, process_details::Section::Overview).nice
                == 5
        });

        driver.send(Message::SendSignalImmediate {
            pids: vec![(pid, started)],
            name: "sleep".to_owned(),
            signal: libc::SIGKILL,
        });
        let status = child.wait().unwrap();
        assert_eq!(status.signal(), Some(libc::SIGKILL));
    }

    #[test]
    fn chart_guides_draw_as_horizontal_quads_and_sidebar_skips_when_closed() {
        let mut driver = AppDriver::with_size(1280.0, 800.0, |sender| {
            LocusApp::new_with_writer(
                sender,
                Settings::default(),
                SettingsWriter::with_path(None, Duration::from_secs(1)),
            )
        });
        driver.run_until("baseline sample", |d| {
            d.with(|app| !app.processes.is_empty() && !app.sampling_busy)
        });
        driver.send(Message::SelectPage(PageId::Cpu));

        let g0 = driver
            .drawn_background_of_key(("chart-guide", 0_usize))
            .expect("25% chart guide draws as quad");
        let g1 = driver
            .drawn_background_of_key(("chart-guide", 1_usize))
            .expect("50% chart guide draws as quad");
        let g2 = driver
            .drawn_background_of_key(("chart-guide", 2_usize))
            .expect("75% chart guide draws as quad");
        assert!((g0.rect.height - 1.0).abs() < 0.01);
        assert!(g0.rect.width > 100.0);
        assert!(g0.rect.y < g1.rect.y && g1.rect.y < g2.rect.y);

        // On narrow windows where the sidebar starts closed, sidebar device labels are not built.
        let narrow_driver = AppDriver::with_size(360.0, 640.0, |sender| {
            LocusApp::new_with_writer(
                sender,
                Settings::default(),
                SettingsWriter::with_path(None, Duration::from_secs(1)),
            )
        });
        assert!(!narrow_driver.shows("Performance"));
    }

    #[test]
    fn closed_details_skips_info_panel_build_and_tab_switch_loads_section() {
        let mut driver = AppDriver::with_size(1280.0, 800.0, |sender| {
            LocusApp::new_with_writer(
                sender,
                Settings::default(),
                SettingsWriter::with_path(None, Duration::from_secs(1)),
            )
        });
        driver.run_until("initial snapshot", |d| {
            d.with(|app| !app.processes.is_empty() && !app.sampling_busy)
        });
        driver.send(Message::SetArrangement(ProcessArrangement::All));
        driver.send(Message::ProcessRowPressed(0));
        assert!(driver.with(|app| !app.details_open));
        assert!(!driver.shows("Overview"));
        assert!(driver.with(|app| app.process_details_cache.is_none()));

        // Opening Details loads Overview only, leaving heavy tabs Pending.
        driver.send(Message::ToggleDetails);
        driver.run_until("overview loaded", |d| {
            d.with(|app| {
                app.process_details_cache
                    .as_ref()
                    .is_some_and(|(_, det)| det.overview_loaded)
            })
        });
        assert!(driver.shows("Overview"));
        assert!(driver.with(|app| {
            let det = &app.process_details_cache.as_ref().unwrap().1;
            det.threads == process_details::Loaded::Pending
                && det.files == process_details::Loaded::Pending
                && det.sockets == process_details::Loaded::Pending
        }));

        // Switching to Threads loads Threads while keeping Overview cached.
        driver.send(Message::SetDetailsTab(DetailsTab::Threads));
        driver.run_until("threads loaded", |d| {
            d.with(|app| {
                app.process_details_cache.as_ref().is_some_and(|(_, det)| {
                    matches!(det.threads, process_details::Loaded::Ready(_))
                })
            })
        });
        assert!(driver.with(|app| {
            let det = &app.process_details_cache.as_ref().unwrap().1;
            det.overview_loaded
                && det.files == process_details::Loaded::Pending
                && det.sockets == process_details::Loaded::Pending
        }));
    }

    #[test]
    fn suspended_window_uses_resources_interval_for_graphs() {
        let settings = Settings {
            processes_interval: 1,
            resources_interval: 5,
            ..Settings::default()
        };
        let mut driver = AppDriver::with_size(1280.0, 800.0, |sender| {
            LocusApp::new_with_writer(
                sender,
                settings,
                SettingsWriter::with_path(None, Duration::from_secs(1)),
            )
        });
        assert_eq!(
            driver.with(|app| app.current_interval()),
            Duration::from_secs(1)
        );
        let mut suspended = WindowState::default();
        suspended.suspended = true;
        driver.set_window_state(suspended);
        assert_eq!(
            driver.with(|app| app.current_interval()),
            Duration::from_secs(5)
        );
        driver.set_window_state(WindowState::default());
        assert_eq!(
            driver.with(|app| app.current_interval()),
            Duration::from_secs(1)
        );
    }

    #[test]
    fn processes_and_services_use_unified_table_header_band_under_toolbar() {
        let mut driver = AppDriver::with_size(1000.0, 520.0, |sender| {
            LocusApp::new_with_writer(
                sender,
                Settings {
                    arrangement: ProcessArrangement::All,
                    ..Settings::default()
                },
                SettingsWriter::with_path(None, Duration::from_secs(1)),
            )
        });
        driver.run_until("initial snapshot", |d| {
            d.with(|app| !app.processes.is_empty() && !app.sampling_busy)
        });
        let samples = (1..=25)
            .map(|pid| ProcessSample {
                pid,
                ppid: 1,
                start_time: 100,
                app: None,
                name: Arc::from(format!("proc-{pid:02}")),
                command: Arc::from(format!("proc-{pid:02}")),
                uid: 1000,
                user: Arc::from("alice"),
                cpu: f64::from(26 - pid),
                memory: 1024,
                disk: None,
                gpu: None,
                stopped: false,
            })
            .collect();
        driver.send(Message::SnapshotArrived(Box::new(Snapshot {
            system: System::default(),
            processes: Some(samples),
            unmeasured: false,
        })));

        assert!(
            driver
                .drawn_background_of_key("table-header-backdrop")
                .is_none(),
            "unscrolled processes table must not show header backdrop"
        );
        assert!(
            driver
                .drawn_background_of_key("scrolled-header-band")
                .is_none()
        );

        let first_name = driver.with(|app| app.process_rows[0].name.to_string());
        driver.scroll_in(&first_name, 120.0);
        assert!(
            driver
                .drawn_background_of_key("scrolled-header-band")
                .is_none(),
            "scrolled processes table must suppress middle toolbar hairline"
        );
        assert!(
            driver
                .drawn_background_of_key("table-header-backdrop")
                .is_some(),
            "scrolled processes table must mount unified table-header-backdrop"
        );

        driver.shortcut("<Control>f");
        assert!(
            driver
                .drawn_background_of_key("table-header-backdrop")
                .is_none(),
            "opening search bar must stack table below search without header backdrop"
        );
        driver.shortcut("<Control>f");

        // Services page uses the same unified table header band under the floating toolbar.
        driver.send(Message::ServicesLoaded(
            ServiceScope::System,
            Ok((0..25)
                .map(|i| crate::state::ServiceRow {
                    state: crate::systemd::ServiceState {
                        name: format!("svc-{i:02}.service"),
                        description: format!("Service {i}"),
                        active: "active".to_owned(),
                        sub: "running".to_owned(),
                        file_state: "enabled".to_owned(),
                    },
                    memory: 0,
                })
                .collect()),
        ));
        driver.send(Message::SelectPage(PageId::Services));
        assert!(
            driver
                .drawn_background_of_key("table-header-backdrop")
                .is_none()
        );
        driver.scroll_in("svc-00.service", 120.0);
        assert!(
            driver
                .drawn_background_of_key("scrolled-header-band")
                .is_none()
        );
        assert!(
            driver
                .drawn_background_of_key("table-header-backdrop")
                .is_some(),
            "scrolled services table must mount unified table-header-backdrop"
        );
    }

    #[cfg(feature = "demo")]
    #[test]
    fn demo_app_renders_all_five_screenshot_views_with_synthetic_data() {
        let mut driver = AppDriver::with_size(960.0, 640.0, |sender| {
            LocusApp::new_demo(sender, crate::demo::settings())
        });

        assert!(driver.shows("Browser"));
        assert!(driver.shows("Photos"));
        assert!(driver.shows("Demo CPU"));
        assert!(driver.shows("NVMe SSD 1 TB"));
        assert!(driver.shows("Integrated Graphics"));

        driver.send(Message::SelectPage(PageId::Cpu));
        assert!(driver.shows("Core 0"));
        assert!(driver.shows("Core 7"));
        assert!(!driver.shows("Core 8"));

        driver.send(Message::SelectPage(PageId::Memory));
        assert!(driver.shows("3.9\u{a0}GiB of 16.0\u{a0}GiB"));
        assert!(driver.shows("0 bytes of 7.8\u{a0}GiB"));
        assert!(driver.shows("0.2%"));

        driver.send(Message::SelectPage(PageId::Gpu(Arc::from("0000:00:02.0"))));
        assert!(driver.shows("Integrated Graphics"));
        assert!(driver.shows("1.8\u{a0}GiB of 8.0\u{a0}GiB"));
        assert!(driver.shows("0000:00:02.0"));
        assert!(driver.shows("820 RPM"));

        driver.send(Message::SelectPage(PageId::Startup));
        assert!(driver.shows("Backup Monitor"));
        assert!(driver.shows("Chat"));
        assert!(driver.shows("File Sync"));
        assert!(driver.shows("Weather Sync"));
    }
}
