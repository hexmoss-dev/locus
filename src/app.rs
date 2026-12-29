//! Top-level `App` implementation for Locus: state management, suspension-aware
//! background sampling, D-Bus service actions, and modal overlays.

mod menu_bar;
mod processes;
mod services;
mod startup;
mod view;

#[cfg(test)]
mod tests;

use crate::autostart;
use crate::format;
use crate::process_details;
use crate::sampler::{self, BASELINE, ProcessSample, Sampler, Snapshot, System};
use crate::settings::{Settings, SettingsWriter};
use crate::state::{
    AddAppEntry, ConfirmAction, DetailsTab, FullLogModal, History, Message, PageId, ProcessRow,
    ProcessRowKey, ProcessSort, ProcessSortColumn, ServiceFilter, ServiceRow, ServiceSort,
    ServiceSortColumn,
};
use crate::systemd::{self, BootTimes, Scope as ServiceScope, ServiceDetails};
use meridian_toolkit::{App, Body, Context, Sender, Subscription, Task, Timer, WindowGeometry};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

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
    full_log_generation: u64,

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
        #[expect(unsafe_code, reason = "geteuid is only reached through libc")]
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
            full_log_generation: 0,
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

    #[cfg_attr(
        not(feature = "demo"),
        expect(
            clippy::unused_self,
            reason = "inspects self.source when the demo feature is enabled"
        )
    )]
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
                    let mut guard = sampler
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    let sampler = guard.get_or_insert_with(Sampler::new);
                    Message::SnapshotArrived(Box::new(sampler.sample(scope)))
                }));
            }
            #[cfg(feature = "demo")]
            SampleSource::Demo(demo) => {
                let demo = Arc::clone(demo);
                self.sample_task = Some(self.sender.spawn_blocking(move || {
                    let mut guard = demo
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    Message::SnapshotArrived(Box::new(guard.sample(scope)))
                }));
            }
        }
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

    fn select_page(&mut self, page: &PageId) -> bool {
        if self.active_page == *page {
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

    fn apply_window_changed(&mut self, geom: &WindowGeometry) -> bool {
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

    fn apply_details_message(&mut self, message: Message) -> bool {
        match message {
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
            _ => unreachable!(),
        }
    }

    fn apply_message(&mut self, message: Message) -> bool {
        match message {
            Message::SelectPage(page) => self.select_page(&page),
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
            Message::Refresh => {
                self.trigger_sample();
                match self.active_page {
                    PageId::Services if !self.services_loading => {
                        self.refresh_services();
                        self.refresh_service_details(true);
                    }
                    PageId::Startup => self.refresh_startup(),
                    _ => {}
                }
                false
            }
            Message::WindowChanged(geom) => self.apply_window_changed(&geom),
            Message::ToggleDetails
            | Message::OpenProcessDetails(_)
            | Message::OpenServiceDetails(_)
            | Message::SetDetailsTab(_) => self.apply_details_message(message),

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
            | Message::FullLogLoaded(_, _, _)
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
            | Message::ConfirmCancel => self.apply_settings_or_confirm_message(&message),
        }
    }

    fn apply_settings_or_confirm_message(&mut self, message: &Message) -> bool {
        match *message {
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
                                        autostart::remove(&entry)
                                            .map_err(autostart::AutostartError::from),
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
        self.build_body(cx)
    }

    fn subscriptions(&self, _cx: &Context) -> Vec<Subscription<Message>> {
        vec![Subscription::new(
            self.current_interval(),
            |period, sender| sender.every(period, Message::Tick),
        )]
    }
}
