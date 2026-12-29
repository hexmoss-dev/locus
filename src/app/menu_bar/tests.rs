use std::sync::Arc;
use std::time::Duration;

use meridian_toolkit::testing::AppDriver;
use meridian_toolkit::{About, Role};

use crate::app::{LocusApp, tests::test_process_sample};
use crate::gpu::Gpu;
use crate::sampler::{Disk, Link, LinkKind, Snapshot, System};
use crate::settings::{GraphRange, ProcessArrangement, Settings, SettingsWriter};
use crate::state::{ConfirmAction, Message, PageId, ServiceFilter, ServiceRow};
use crate::systemd::{Scope as ServiceScope, ServiceState};
use crate::tr;

fn driven_menu_app(systemd_available: bool) -> AppDriver<LocusApp> {
    let about = About::default().name(tr!("window-title"));
    let mut driver = AppDriver::with_about(about, 1280.0, 800.0, move |sender| {
        let mut app = LocusApp::new_with_writer(
            sender,
            Settings::default(),
            SettingsWriter::with_path(None, Duration::from_secs(1)),
        );
        app.systemd_available = systemd_available;
        app
    });
    driver.run_until("baseline sample", |d| {
        d.with(|app| {
            !app.processes.is_empty()
                && !app.history.borrow().cpu.window(1).is_empty()
                && !app.sampling_busy
        })
    });
    driver
}

fn synthetic_system() -> System {
    System {
        disks: vec![Disk {
            name: Arc::from("nvme0n1"),
            model: None,
            size: 1_000_000,
            rotational: false,
            read: 0.0,
            written: 0.0,
            active: 0.0,
            response: None,
            temperature: None,
        }],
        links: vec![Link {
            name: Arc::from("wlan0"),
            kind: LinkKind::Wireless,
            received: 0.0,
            sent: 0.0,
            total_received: 0,
            total_sent: 0,
            detail: None,
        }],
        gpus: vec![Gpu {
            slot: Arc::from("0000:00:02.0"),
            name: Some(Arc::from("Integrated GPU")),
            usage: None,
            memory: None,
            temperature: None,
            power: None,
            clock: None,
            fan: None,
            engines: Vec::new(),
            asleep: false,
        }],
        ..System::default()
    }
}

fn inject_synthetic(driver: &mut AppDriver<LocusApp>) {
    driver.run_until("sampler idle", |d| d.with(|app| !app.sampling_busy));
    driver.send(Message::SnapshotArrived(Box::new(Snapshot {
        system: synthetic_system(),
        processes: Some(Vec::new()),
        unmeasured: false,
    })));
}

fn find_item(
    driver: &AppDriver<LocusApp>,
    menu_label: &str,
    item_label: &str,
) -> (u32, bool, bool, String, Option<String>, String) {
    let snapshot = driver.app_menu_snapshot().expect("global menu snapshot");
    let menu = snapshot
        .menus
        .iter()
        .find(|m| m.label == menu_label)
        .unwrap_or_else(|| panic!("menu {menu_label:?} missing"));
    let item = menu
        .items
        .iter()
        .find(|i| i.label == item_label)
        .unwrap_or_else(|| panic!("item {item_label:?} missing in {menu_label:?}"));
    (
        item.id,
        item.enabled,
        item.destructive,
        format!("{:?}", item.toggle),
        item.accelerator.clone(),
        format!("{:?}", item.kind),
    )
}

fn has_item(driver: &AppDriver<LocusApp>, menu_label: &str, item_label: &str) -> bool {
    let snapshot = driver.app_menu_snapshot().expect("global menu snapshot");
    snapshot
        .menus
        .iter()
        .find(|m| m.label == menu_label)
        .is_some_and(|m| m.items.iter().any(|i| i.label == item_label))
}

#[test]
fn snapshot_publishes_app_menu_and_three_top_menus_with_mnemonics() {
    let driver = driven_menu_app(true);
    let snapshot = driver.app_menu_snapshot().expect("global menu snapshot");

    let headers: Vec<(&str, Option<char>)> = snapshot
        .menus
        .iter()
        .map(|menu| (menu.label.as_str(), menu.mnemonic))
        .collect();
    let expected = [
        (tr!("window-title"), None),
        (tr!("menu-actions"), Some('a')),
        (tr!("menu-view"), Some('v')),
        (tr!("menu-go"), Some('g')),
    ];
    let expected_refs: Vec<(&str, Option<char>)> = expected
        .iter()
        .map(|(label, mnemonic)| (label.as_str(), *mnemonic))
        .collect();
    assert_eq!(headers, expected_refs);

    let (_, prefs_enabled, _, _, prefs_accel, _) =
        find_item(&driver, &tr!("window-title"), &tr!("preferences"));
    assert!(prefs_enabled);
    assert_eq!(prefs_accel.as_deref(), Some("Ctrl+,"));

    let (_, end_enabled, end_destructive, _, _, _) =
        find_item(&driver, &tr!("menu-actions"), &tr!("action-end-process"));
    assert!(!end_enabled);
    assert!(end_destructive);

    let (_, details_enabled, _, details_toggle, details_accel, _) =
        find_item(&driver, &tr!("menu-view"), &tr!("action-details"));
    assert!(details_enabled);
    assert_eq!(details_toggle, "Checkbox(false)");
    assert_eq!(details_accel.as_deref(), Some("F8"));

    let (_, procs_enabled, _, procs_toggle, procs_accel, _) =
        find_item(&driver, &tr!("menu-go"), &tr!("page-processes"));
    assert!(procs_enabled);
    assert_eq!(procs_toggle, "Radio(true)");
    assert_eq!(procs_accel.as_deref(), Some("Alt+1"));

    let driver_no_systemd = driven_menu_app(false);
    assert!(!has_item(
        &driver_no_systemd,
        &tr!("menu-go"),
        &tr!("page-services")
    ));
    assert!(!has_item(
        &driver_no_systemd,
        &tr!("menu-view"),
        &tr!("page-services")
    ));
}

#[test]
fn process_selection_drives_actions_menu_and_modal_suppression() {
    let mut driver = driven_menu_app(true);
    driver.send(Message::SetArrangement(ProcessArrangement::All));
    let running = test_process_sample(42, 1, "worker", 12.0, None);
    let mut paused = test_process_sample(43, 1, "paused", 5.0, None);
    paused.stopped = true;
    driver.send(Message::SnapshotArrived(Box::new(Snapshot {
        system: System::default(),
        processes: Some(vec![running, paused]),
        unmeasured: false,
    })));

    assert!(!find_item(&driver, &tr!("menu-actions"), &tr!("action-end-process")).1);
    assert!(!find_item(&driver, &tr!("menu-actions"), &tr!("action-copy-pid")).1);

    driver.send(Message::ProcessRowPressed(0));
    assert!(find_item(&driver, &tr!("menu-actions"), &tr!("action-stop")).1);
    assert!(find_item(&driver, &tr!("menu-actions"), &tr!("action-copy-pid")).1);
    assert!(find_item(&driver, &tr!("menu-actions"), &tr!("action-copy-command")).1);
    assert!(find_item(&driver, &tr!("menu-actions"), &tr!("action-end-process")).1);
    assert!(find_item(&driver, &tr!("menu-actions"), &tr!("action-kill-process")).1);

    let end_id = find_item(&driver, &tr!("menu-actions"), &tr!("action-end-process")).0;
    assert!(driver.activate_global_menu_item(end_id));
    assert!(driver.with(|app| matches!(
        app.confirm,
        Some(ConfirmAction::SignalProcess {
            signal: libc::SIGTERM,
            ..
        })
    )));

    let prefs_id = find_item(&driver, &tr!("window-title"), &tr!("preferences")).0;
    assert!(!driver.activate_global_menu_item(prefs_id));
    driver.send(Message::ConfirmCancel);

    driver.send(Message::ProcessRowPressed(1));
    assert!(find_item(&driver, &tr!("menu-actions"), &tr!("action-continue")).1);
}

#[test]
fn service_selection_add_startup_and_refresh_drive_actions_menu() {
    let mut driver = driven_menu_app(true);
    let services_go_id = find_item(&driver, &tr!("menu-go"), &tr!("page-services")).0;
    assert!(driver.activate_global_menu_item(services_go_id));
    assert_eq!(driver.with(|app| app.active_page.clone()), PageId::Services);
    assert!(!find_item(&driver, &tr!("menu-actions"), &tr!("action-start")).1);
    assert!(find_item(&driver, &tr!("menu-view"), &tr!("page-services")).1);

    driver.send(Message::ServicesLoaded(
        ServiceScope::System,
        Ok(vec![ServiceRow {
            state: ServiceState {
                name: "sshd.service".to_owned(),
                description: "OpenSSH".to_owned(),
                active: "active".to_owned(),
                sub: "running".to_owned(),
                file_state: "enabled".to_owned(),
            },
            memory: 0,
        }]),
    ));
    driver.send(Message::ServiceRowPressed(0));
    assert!(!find_item(&driver, &tr!("menu-actions"), &tr!("action-start")).1);
    assert!(find_item(&driver, &tr!("menu-actions"), &tr!("action-restart")).1);
    let (_, stop_enabled, stop_destructive, _, _, _) =
        find_item(&driver, &tr!("menu-actions"), &tr!("action-stop"));
    assert!(stop_enabled);
    assert!(stop_destructive);
    assert!(
        find_item(
            &driver,
            &tr!("menu-actions"),
            &tr!("action-disable-at-boot")
        )
        .1
    );
    assert!(find_item(&driver, &tr!("menu-actions"), &tr!("action-view-full-log")).1);
    assert!(find_item(&driver, &tr!("menu-actions"), &tr!("action-copy-unit-name")).1);

    let add_app_id = find_item(&driver, &tr!("menu-actions"), &tr!("menu-add-startup-app")).0;
    assert!(driver.activate_global_menu_item(add_app_id));
    assert!(driver.with(|app| app.add_app_open));
    driver.send(Message::CloseAddAppDialog);

    let prev_refresh = driver.with(|app| app.services_refreshed_at);
    let refresh_id = find_item(&driver, &tr!("menu-actions"), &tr!("menu-refresh")).0;
    assert!(driver.activate_global_menu_item(refresh_id));
    assert!(driver.with(|app| {
        app.services_task.is_some()
            && (app.services_loading || app.services_refreshed_at > prev_refresh)
    }));
}

#[test]
fn go_menu_switches_performance_pages_and_detected_devices() {
    let mut driver = driven_menu_app(true);
    inject_synthetic(&mut driver);

    let cpu_id = find_item(&driver, &tr!("menu-go"), &tr!("device-cpu")).0;
    assert!(driver.activate_global_menu_item(cpu_id));
    assert_eq!(driver.with(|app| app.active_page.clone()), PageId::Cpu);
    assert!(!find_item(&driver, &tr!("menu-actions"), &tr!("search")).1);

    inject_synthetic(&mut driver);
    let disk_id = find_item(&driver, &tr!("menu-go"), "nvme0n1").0;
    assert!(driver.activate_global_menu_item(disk_id));
    assert_eq!(
        driver.with(|app| app.active_page.clone()),
        PageId::Disk(Arc::from("nvme0n1"))
    );

    inject_synthetic(&mut driver);
    let gpu_id = find_item(&driver, &tr!("menu-go"), "Integrated GPU").0;
    assert!(driver.activate_global_menu_item(gpu_id));
    assert_eq!(
        driver.with(|app| app.active_page.clone()),
        PageId::Gpu(Arc::from("0000:00:02.0"))
    );
}

#[test]
fn view_menu_toggles_units_details_graph_history_and_service_filter() {
    let _binary_guard = crate::format::lock_binary_for_test();
    let mut driver = driven_menu_app(true);

    let binary_id = find_item(&driver, &tr!("menu-view"), &tr!("prefs-binary-units")).0;
    assert_eq!(
        find_item(&driver, &tr!("menu-view"), &tr!("prefs-binary-units")).3,
        "Checkbox(true)"
    );
    assert!(driver.activate_global_menu_item(binary_id));
    assert!(!driver.with(|app| app.settings.binary_units));
    assert_eq!(
        find_item(&driver, &tr!("menu-view"), &tr!("prefs-binary-units")).3,
        "Checkbox(false)"
    );
    assert!(driver.activate_global_menu_item(binary_id));
    assert!(driver.with(|app| app.settings.binary_units));
    assert_eq!(
        find_item(&driver, &tr!("menu-view"), &tr!("prefs-binary-units")).3,
        "Checkbox(true)"
    );

    let details_id = find_item(&driver, &tr!("menu-view"), &tr!("action-details")).0;
    assert!(driver.activate_global_menu_item(details_id));
    assert!(driver.with(|app| app.details_open));
    assert!(driver.activate_global_menu_item(details_id));
    assert!(!driver.with(|app| app.details_open));

    let cpu_id = find_item(&driver, &tr!("menu-go"), &tr!("device-cpu")).0;
    assert!(driver.activate_global_menu_item(cpu_id));
    driver.run_until("cpu sample settled", |d| d.with(|app| !app.sampling_busy));
    driver.press("Window Menu");
    driver.press(&tr!("menu-view"));
    driver.press(&tr!("prefs-graph-history"));
    driver.press_as(Role::MenuItemRadio, &tr!("range-5-minutes"));
    assert_eq!(
        driver.with(|app| app.settings.graph_range),
        GraphRange::FiveMinutes
    );

    let services_id = find_item(&driver, &tr!("menu-go"), &tr!("page-services")).0;
    assert!(driver.activate_global_menu_item(services_id));
    driver.send(Message::ServicesLoaded(
        ServiceScope::System,
        Ok(Vec::new()),
    ));
    driver.run_until("services sample settled", |d| {
        d.with(|app| !app.sampling_busy)
    });
    driver.press("Window Menu");
    driver.press(&tr!("menu-view"));
    driver.press_as(Role::MenuItem, &tr!("page-services"));
    driver.press_as(Role::MenuItemRadio, &tr!("status-failed"));
    assert_eq!(driver.with(|app| app.service_filter), ServiceFilter::Failed);
}

#[test]
fn fallback_window_menu_avoids_duplicate_preferences_and_hides_folded_menus_when_active() {
    let mut driver = driven_menu_app(true);

    let before = driver.texts();
    driver.press("Window Menu");
    let after = driver.texts();
    for expected in [
        tr!("menu-actions"),
        tr!("menu-view"),
        tr!("menu-go"),
        tr!("preferences"),
    ] {
        let added = after
            .iter()
            .filter(|text| text.as_str() == expected.as_str())
            .count()
            - before
                .iter()
                .filter(|text| text.as_str() == expected.as_str())
                .count();
        assert_eq!(
            added, 1,
            "expected exactly one {expected:?} entry in fallback window menu"
        );
    }

    driver.press(&tr!("preferences"));
    assert!(driver.with(|app| app.preferences_open));
    driver.send(Message::ClosePreferences);

    driver.set_global_menu_active(true);
    driver.press("Window Menu");
    assert!(!driver.shows(&tr!("menu-actions")));
    assert!(!driver.shows(&tr!("menu-view")));
    assert!(!driver.shows(&tr!("menu-go")));
    assert!(!driver.shows(&tr!("preferences")));
}
