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

#[test]
fn case_insensitive_helpers_match_lowercase_for_ascii_and_unicode() {
    for (a, b) in [
        ("Alpha", "alpha"),
        ("beta", "ALPHA"),
        ("systemd-journald", "Systemd-Logind"),
        ("Firefox", "firefox"),
        ("Просмотр", "просмотр"),
        ("Über", "über"),
        ("Ядро", "архив"),
    ] {
        assert_eq!(
            cmp_ignore_case(a, b),
            a.to_lowercase().cmp(&b.to_lowercase()),
            "mismatch for ({a:?}, {b:?})"
        );
    }
    assert!(contains_ignore_case("Systemd-Journald", "journal"));
    assert!(!contains_ignore_case("Systemd-Journald", "nginx"));
    assert!(contains_ignore_case("Просмотр файлов", "файлов"));
}

#[test]
fn compare_samples_matches_compare_rows_across_all_columns() {
    let a = sample(10, "Beta", 2.0, 200);
    let b = sample(20, "alpha", 2.0, 200);
    let ra = sample_to_row(&a, 0, None);
    let rb = sample_to_row(&b, 0, None);
    for column in [
        ProcessSortColumn::Name,
        ProcessSortColumn::Cpu,
        ProcessSortColumn::Memory,
        ProcessSortColumn::Disk,
        ProcessSortColumn::Gpu,
        ProcessSortColumn::Pid,
    ] {
        for ascending in [false, true] {
            let sort = ProcessSort { column, ascending };
            assert_eq!(compare_samples(&a, &b, sort), compare_rows(&ra, &rb, sort));
        }
    }
}

#[test]
fn series_recent_matches_window_across_ring_wraparound() {
    let mut series = Series::default();
    for i in 0..(MAX_HISTORY + 75) {
        series.push(i as f64);
    }
    for slots in [1, 10, 60, 180, MAX_HISTORY, MAX_HISTORY + 50] {
        let recent = series.recent(slots);
        let collected: Vec<f64> = recent.iter().collect();
        let expected: Vec<f64> = series.window(slots);
        assert_eq!(collected, expected);
        assert_eq!(recent.len(), expected.len());
        for (idx, &val) in expected.iter().enumerate() {
            assert_eq!(recent.get(idx), Some(val));
        }
        assert_eq!(recent.get(expected.len()), None);
    }
}

fn tree_sample(
    pid: u32,
    parent_pid: u32,
    name: &str,
    cpu: f64,
    app: Option<Arc<crate::sampler::App>>,
) -> ProcessSample {
    ProcessSample {
        pid,
        ppid: parent_pid,
        start_time: 10,
        uid: 1000,
        user: Arc::from("alice"),
        name: Arc::from(name),
        command: Arc::from(name),
        cpu,
        memory: 1024,
        disk: None,
        gpu: None,
        stopped: false,
        app,
    }
}

#[test]
fn apps_arrangement_shows_only_grouped_apps_and_excludes_daemons() {
    let browser = Arc::new(crate::sampler::App {
        id: Arc::from("org.example.Browser"),
        name: Arc::from("Browser"),
        icon: None,
    });
    let editor = Arc::new(crate::sampler::App {
        id: Arc::from("org.example.Editor"),
        name: Arc::from("Editor"),
        icon: None,
    });
    let samples = vec![
        tree_sample(1, 0, "systemd", 0.5, None),
        tree_sample(10, 1, "avahi-daemon", 0.2, None),
        tree_sample(20, 1, "browser-main", 4.0, Some(Arc::clone(&browser))),
        tree_sample(21, 20, "browser-tab", 2.0, Some(browser)),
        tree_sample(30, 1, "editor", 1.0, Some(editor)),
    ];
    let sort = ProcessSort {
        column: ProcessSortColumn::Cpu,
        ascending: false,
    };

    let rows = build_process_rows(
        &samples,
        ProcessArrangement::Apps,
        true,
        1000,
        "",
        &HashSet::new(),
        sort,
    );
    let names: Vec<&str> = rows.iter().map(|r| r.name.as_ref()).collect();
    assert_eq!(names, vec!["Browser", "Editor"]);
    assert_eq!(rows[0].expanded, Some(false));
    assert_eq!(rows[0].cpu, 6.0);
    assert_eq!(rows[1].expanded, None);

    // Searching in Apps stays restricted to applications and excludes daemons.
    let search_daemon = build_process_rows(
        &samples,
        ProcessArrangement::Apps,
        true,
        1000,
        "avahi",
        &HashSet::new(),
        sort,
    );
    assert!(search_daemon.is_empty());

    let expanded = HashSet::from([ProcessRowKey::App(Arc::from("org.example.Browser"))]);
    let expanded_rows = build_process_rows(
        &samples,
        ProcessArrangement::Apps,
        true,
        1000,
        "",
        &expanded,
        sort,
    );
    let expanded_names: Vec<(&str, usize)> = expanded_rows
        .iter()
        .map(|r| (r.name.as_ref(), r.depth))
        .collect();
    assert_eq!(
        expanded_names,
        vec![
            ("Browser", 0),
            ("browser-main", 1),
            ("browser-tab", 1),
            ("Editor", 0),
        ]
    );
}

#[test]
fn tree_arrangement_expands_hierarchy_by_default_and_respects_collapsed() {
    let samples = vec![
        tree_sample(1, 0, "systemd", 0.1, None),
        tree_sample(10, 1, "session", 0.5, None),
        tree_sample(20, 10, "worker", 2.0, None),
        tree_sample(30, 1, "daemon", 0.2, None),
    ];
    let sort = ProcessSort {
        column: ProcessSortColumn::Cpu,
        ascending: false,
    };

    let rows = build_process_rows(
        &samples,
        ProcessArrangement::Tree,
        true,
        1000,
        "",
        &HashSet::new(),
        sort,
    );
    let shape: Vec<(&str, usize, Option<bool>)> = rows
        .iter()
        .map(|r| (r.name.as_ref(), r.depth, r.expanded))
        .collect();
    assert_eq!(
        shape,
        vec![
            ("systemd", 0, Some(true)),
            ("session", 1, Some(true)),
            ("worker", 2, None),
            ("daemon", 1, None),
        ]
    );

    let collapsed = HashSet::from([ProcessRowKey::Pid(10)]);
    let collapsed_rows = build_process_rows(
        &samples,
        ProcessArrangement::Tree,
        true,
        1000,
        "",
        &collapsed,
        sort,
    );
    let collapsed_shape: Vec<(&str, usize, Option<bool>)> = collapsed_rows
        .iter()
        .map(|r| (r.name.as_ref(), r.depth, r.expanded))
        .collect();
    assert_eq!(
        collapsed_shape,
        vec![
            ("systemd", 0, Some(true)),
            ("session", 1, Some(false)),
            ("daemon", 1, None),
        ]
    );

    let cycle = vec![
        tree_sample(50, 51, "alpha", 2.0, None),
        tree_sample(51, 50, "beta", 1.0, None),
    ];
    let cycle_rows = build_process_rows(
        &cycle,
        ProcessArrangement::Tree,
        true,
        1000,
        "",
        &HashSet::new(),
        sort,
    );
    assert_eq!(cycle_rows.len(), 2);
}
