use super::services::{SERVICE_LOG_REFRESH_INTERVAL, SERVICES_REFRESH_INTERVAL, services_due_at};
use super::*;
use crate::settings::{GraphRange, ProcessArrangement};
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
    let make = |pid: u32, ppid: u32, name: &str, app: Option<Arc<sampler::App>>| ProcessSample {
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
    let bottom_capsule = |d: &AppDriver<LocusApp>| {
        d.drawn_backgrounds()
            .into_iter()
            .find(|bg| bg.rect.y > 500.0 && bg.rect.width >= 100.0 && bg.radii[0] > 10.0)
    };
    let mut driver = AppDriver::with_size(360.0, 640.0, |sender| {
        LocusApp::new(sender, Settings::default())
    });
    driver.run_until("initial snapshot", |d| {
        d.with(|app| !app.processes.is_empty())
    });

    assert!(driver.shows("Processes"));
    assert_eq!(count_text(&driver, "Tree"), 1);
    let proc_bar =
        bottom_capsule(&driver).expect("narrow processes switcher should draw in bottom bar");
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
    let cpu_bar = bottom_capsule(&driver).expect("narrow range switcher should draw in bottom bar");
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
        now + SERVICES_REFRESH_INTERVAL.saturating_sub(Duration::from_millis(1)),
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
            loaded_at + SERVICE_LOG_REFRESH_INTERVAL.saturating_sub(Duration::from_millis(1)),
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

pub(super) fn test_process_sample(
    pid: u32,
    parent_pid: u32,
    name: &str,
    cpu: f64,
    app: Option<Arc<sampler::App>>,
) -> ProcessSample {
    ProcessSample {
        pid,
        ppid: parent_pid,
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
    let samples = vec![
        test_process_sample(1, 0, "systemd", 0.1, None),
        test_process_sample(10, 1, "avahi-daemon", 0.2, None),
        test_process_sample(20, 1, "browser-main", 4.0, Some(Arc::clone(&browser))),
        test_process_sample(21, 20, "browser-tab", 2.0, Some(browser)),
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
        processes: Some(vec![test_process_sample(1, 0, "systemd", 0.1, None)]),
        unmeasured: false,
    })));
    assert!(driver.with(|app| app.process_rows.is_empty()));
    assert!(driver.shows("No Running Apps"));
}

#[test]
fn window_resize_debounces_and_flushes_on_drop() {
    let dir = crate::test_fixtures::TestDir::new("app-resize");
    let path = dir.path().join("settings.conf");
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

    let child = crate::test_fixtures::ChildGuard::spawn_sleep("30");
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
        process_details::read(&[(pid, started)], 100, process_details::Section::Overview).nice == 5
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
            app.process_details_cache
                .as_ref()
                .is_some_and(|(_, det)| matches!(det.threads, process_details::Loaded::Ready(_)))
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
        driver.with(LocusApp::current_interval),
        Duration::from_secs(1)
    );
    let mut suspended = WindowState::default();
    suspended.suspended = true;
    driver.set_window_state(suspended);
    assert_eq!(
        driver.with(LocusApp::current_interval),
        Duration::from_secs(5)
    );
    driver.set_window_state(WindowState::default());
    assert_eq!(
        driver.with(LocusApp::current_interval),
        Duration::from_secs(1)
    );
}

fn numbered_process_samples(count: u32) -> Vec<ProcessSample> {
    (1..=count)
        .map(|pid| {
            let name = format!("proc-{pid:02}");
            test_process_sample(pid, 1, &name, f64::from(count + 1 - pid), None)
        })
        .collect()
}

fn numbered_service_rows(count: usize) -> Vec<crate::state::ServiceRow> {
    (0..count)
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
        .collect()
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
    driver.send(Message::SnapshotArrived(Box::new(Snapshot {
        system: System::default(),
        processes: Some(numbered_process_samples(25)),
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
        Ok(numbered_service_rows(25)),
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

#[test]
fn stale_full_log_after_close_or_scope_change_is_ignored() {
    let mut driver = AppDriver::with_size(1280.0, 800.0, |sender| {
        LocusApp::new_with_writer(
            sender,
            Settings::default(),
            SettingsWriter::with_path(None, Duration::from_secs(1)),
        )
    });

    driver.send(Message::OpenFullLog(
        ServiceScope::System,
        "sshd.service".to_owned(),
    ));
    let first_gen = driver.with(|app| app.full_log_generation);
    driver.send(Message::CloseFullLog);
    assert!(driver.with(|app| app.log_task.is_none()));
    driver.send(Message::FullLogLoaded(
        first_gen,
        "sshd.service".to_owned(),
        Ok("stale closed log".to_owned()),
    ));
    assert!(
        driver.with(|app| app.full_log.is_none()),
        "FullLogLoaded after CloseFullLog must not reopen the modal"
    );

    driver.send(Message::OpenFullLog(
        ServiceScope::System,
        "sshd.service".to_owned(),
    ));
    let second_gen = driver.with(|app| app.full_log_generation);
    driver.send(Message::SetServiceScope(ServiceScope::User));
    assert!(driver.with(|app| app.log_task.is_none()));
    driver.send(Message::FullLogLoaded(
        second_gen,
        "sshd.service".to_owned(),
        Ok("stale scope log".to_owned()),
    ));
    assert!(
        driver.with(|app| app.full_log.is_none()),
        "FullLogLoaded after SetServiceScope must be ignored"
    );
}

#[test]
fn escape_closes_active_search_bar_unless_modal_is_open() {
    let mut driver = AppDriver::with_size(1280.0, 800.0, |sender| {
        LocusApp::new_with_writer(
            sender,
            Settings::default(),
            SettingsWriter::with_path(None, Duration::from_secs(1)),
        )
    });

    driver.send(Message::ToggleProcessSearch);
    driver.send(Message::ProcessSearchChanged("worker".into()));
    assert!(driver.with(|app| app.process_search_open && app.process_search_query == "worker"));

    // While a modal dialog is open, Escape must not close the search bar underneath.
    driver.send(Message::OpenPreferences);
    driver.shortcut("Escape");
    assert!(driver.with(|app| app.process_search_open && app.process_search_query == "worker"));
    driver.send(Message::ClosePreferences);

    // Without a modal overlay, Escape closes Processes search and clears the query.
    driver.shortcut("Escape");
    assert!(driver.with(|app| !app.process_search_open && app.process_search_query.is_empty()));

    // Repeat on Services page.
    driver.send(Message::SelectPage(PageId::Services));
    driver.send(Message::ToggleServiceSearch);
    driver.send(Message::ServiceSearchChanged("sshd".into()));
    assert!(driver.with(|app| app.service_search_open && app.service_search_query == "sshd"));
    driver.shortcut("Escape");
    assert!(driver.with(|app| !app.service_search_open && app.service_search_query.is_empty()));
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
