//! Global menu bar definition for Locus windows, published over
//! `meridian-app-menu-v1` and folded into the in-window menu when no panel
//! host is active.

use meridian_toolkit::{MenuItem, TopMenu};

use super::LocusApp;
use crate::sampler::LinkKind;
use crate::settings::{GraphRange, ProcessArrangement};
use crate::state::{Message, PageId, ProcessRow, ServiceFilter, ServiceRow};
use crate::systemd::{Action as ServiceAction, Scope as ServiceScope};
use crate::tr;
use crate::ui::{processes, services};

fn disabled_item(label: String) -> MenuItem<Message> {
    MenuItem::new(label, Message::ConfirmCancel).enabled(false)
}

pub(super) fn app_menu_preferences() -> MenuItem<Message> {
    MenuItem::new(tr!("preferences"), Message::OpenPreferences).shortcut("<Control>comma")
}

pub(super) fn build(app: &LocusApp) -> Vec<TopMenu<Message>> {
    vec![actions_menu(app), view_menu(app), go_menu(app)]
}

fn actions_menu(app: &LocusApp) -> TopMenu<Message> {
    let mut sections = if app.active_page == PageId::Services {
        service_action_sections(app.service_scope, app.selected_service_row())
    } else {
        let selected = (app.active_page == PageId::Processes)
            .then(|| app.selected_process_row())
            .flatten();
        process_action_sections(selected)
    };
    sections.push(vec![
        MenuItem::new(tr!("menu-add-startup-app"), Message::OpenAddAppDialog),
        search_menu_item(app),
    ]);
    sections.push(vec![MenuItem::new(tr!("menu-refresh"), Message::Refresh)]);
    TopMenu::new(tr!("menu-actions"), sections).mnemonic('a')
}

fn search_menu_item(app: &LocusApp) -> MenuItem<Message> {
    match app.active_page {
        PageId::Processes => MenuItem::new(tr!("search"), Message::ToggleProcessSearch)
            .checked(app.process_search_open)
            .shortcut("<Control>f"),
        PageId::Services => MenuItem::new(tr!("search"), Message::ToggleServiceSearch)
            .checked(app.service_search_open)
            .shortcut("<Control>f"),
        _ => disabled_item(tr!("search")).shortcut("<Control>f"),
    }
}

fn process_action_sections(selected: Option<&ProcessRow>) -> Vec<Vec<MenuItem<Message>>> {
    let Some(row) = selected else {
        return vec![
            vec![disabled_item(tr!("action-stop"))],
            vec![
                disabled_item(tr!("action-copy-pid")),
                disabled_item(tr!("action-copy-command")),
            ],
            vec![
                disabled_item(tr!("action-end-process")).destructive(),
                disabled_item(tr!("action-kill-process")).destructive(),
            ],
        ];
    };

    let copy_pid = match row.pid {
        Some(pid) => MenuItem::new(
            tr!("action-copy-pid"),
            Message::CopyText(pid.to_string(), tr!("toast-pid-copied")),
        ),
        None => disabled_item(tr!("action-copy-pid")),
    };
    let copy_cmd = if row.command.is_empty() {
        disabled_item(tr!("action-copy-command"))
    } else {
        MenuItem::new(
            tr!("action-copy-command"),
            Message::CopyText(row.command.to_string(), tr!("toast-command-copied")),
        )
    };

    vec![
        vec![processes::process_pause_item(row)],
        vec![copy_pid, copy_cmd],
        processes::process_destructive_items(row),
    ]
}

fn service_action_sections(
    scope: ServiceScope,
    selected: Option<&ServiceRow>,
) -> Vec<Vec<MenuItem<Message>>> {
    let Some(row) = selected else {
        return vec![
            vec![
                disabled_item(tr!("action-start")),
                disabled_item(tr!("action-restart")),
                disabled_item(tr!("action-stop")).destructive(),
            ],
            vec![disabled_item(tr!("action-enable-at-boot"))],
            vec![
                disabled_item(tr!("action-view-full-log")),
                disabled_item(tr!("action-copy-unit-name")),
            ],
        ];
    };

    let unit = &row.state.name;
    let is_active = row.state.active == "active";
    let lifecycle = vec![
        MenuItem::new(
            tr!("action-start"),
            Message::RunServiceAction(scope, unit.clone(), ServiceAction::Start),
        )
        .enabled(!is_active),
        MenuItem::new(
            tr!("action-restart"),
            Message::RunServiceAction(scope, unit.clone(), ServiceAction::Restart),
        )
        .enabled(is_active),
        MenuItem::new(
            tr!("action-stop"),
            Message::RunServiceAction(scope, unit.clone(), ServiceAction::Stop),
        )
        .destructive()
        .enabled(is_active),
    ];
    let boot = services::service_boot_item(scope, row)
        .unwrap_or_else(|| disabled_item(tr!("action-enable-at-boot")));
    vec![
        lifecycle,
        vec![boot],
        services::service_log_items(scope, unit),
    ]
}

fn view_menu(app: &LocusApp) -> TopMenu<Message> {
    let mut display_submenus = vec![processes_view_submenu(app)];
    if app.systemd_available {
        display_submenus.push(services_view_submenu(app));
    }

    let range = app.settings.graph_range;
    let history_submenu = MenuItem::submenu(
        tr!("prefs-graph-history"),
        [[
            MenuItem::new(
                tr!("range-1-minute"),
                Message::SetGraphRange(GraphRange::OneMinute),
            )
            .radio(range == GraphRange::OneMinute),
            MenuItem::new(
                tr!("range-2-minutes"),
                Message::SetGraphRange(GraphRange::TwoMinutes),
            )
            .radio(range == GraphRange::TwoMinutes),
            MenuItem::new(
                tr!("range-5-minutes"),
                Message::SetGraphRange(GraphRange::FiveMinutes),
            )
            .radio(range == GraphRange::FiveMinutes),
        ]],
    );

    TopMenu::new(
        tr!("menu-view"),
        [
            display_submenus,
            vec![
                history_submenu,
                MenuItem::new(
                    tr!("prefs-binary-units"),
                    Message::SetBinaryUnits(!app.settings.binary_units),
                )
                .checked(app.settings.binary_units),
            ],
            vec![
                MenuItem::new(tr!("action-details"), Message::ToggleDetails)
                    .checked(app.details_open)
                    .shortcut("F8"),
            ],
        ],
    )
    .mnemonic('v')
}

fn processes_view_submenu(app: &LocusApp) -> MenuItem<Message> {
    let arr = app.settings.arrangement;
    MenuItem::submenu(
        tr!("page-processes"),
        [
            vec![
                MenuItem::new(
                    tr!("arrangement-apps"),
                    Message::SetArrangement(ProcessArrangement::Apps),
                )
                .radio(arr == ProcessArrangement::Apps),
                MenuItem::new(
                    tr!("arrangement-tree"),
                    Message::SetArrangement(ProcessArrangement::Tree),
                )
                .radio(arr == ProcessArrangement::Tree),
                MenuItem::new(
                    tr!("filter-all"),
                    Message::SetArrangement(ProcessArrangement::All),
                )
                .radio(arr == ProcessArrangement::All),
            ],
            vec![
                MenuItem::new(
                    tr!("prefs-all-users"),
                    Message::SetShowAllProcesses(!app.settings.show_all_processes),
                )
                .checked(app.settings.show_all_processes),
            ],
        ],
    )
}

fn services_view_submenu(app: &LocusApp) -> MenuItem<Message> {
    let on_services = app.active_page == PageId::Services;
    let scope = app.service_scope;
    let filter = app.service_filter;
    MenuItem::submenu(
        tr!("page-services"),
        [
            vec![
                MenuItem::new(
                    tr!("nav-system"),
                    Message::SetServiceScope(ServiceScope::System),
                )
                .radio(scope == ServiceScope::System),
                MenuItem::new(
                    tr!("scope-user"),
                    Message::SetServiceScope(ServiceScope::User),
                )
                .radio(scope == ServiceScope::User),
            ],
            vec![
                MenuItem::new(
                    tr!("filter-all"),
                    Message::SetServiceFilter(ServiceFilter::All),
                )
                .radio(filter == ServiceFilter::All),
                MenuItem::new(
                    tr!("status-running"),
                    Message::SetServiceFilter(ServiceFilter::Running),
                )
                .radio(filter == ServiceFilter::Running),
                MenuItem::new(
                    tr!("status-failed"),
                    Message::SetServiceFilter(ServiceFilter::Failed),
                )
                .radio(filter == ServiceFilter::Failed),
                MenuItem::new(
                    tr!("status-inactive"),
                    Message::SetServiceFilter(ServiceFilter::Inactive),
                )
                .radio(filter == ServiceFilter::Inactive),
            ],
        ],
    )
    .enabled(on_services)
}

fn go_menu(app: &LocusApp) -> TopMenu<Message> {
    let active = &app.active_page;
    let mut system_pages = vec![
        MenuItem::new(
            tr!("page-processes"),
            Message::SelectPage(PageId::Processes),
        )
        .radio(*active == PageId::Processes)
        .shortcut("<Alt>1"),
    ];
    if app.systemd_available {
        system_pages.push(
            MenuItem::new(tr!("page-services"), Message::SelectPage(PageId::Services))
                .radio(*active == PageId::Services)
                .shortcut("<Alt>2"),
        );
    }
    system_pages.push(
        MenuItem::new(tr!("page-startup"), Message::SelectPage(PageId::Startup))
            .radio(*active == PageId::Startup)
            .shortcut("<Alt>3"),
    );

    let mut perf_pages = vec![
        MenuItem::new(tr!("device-cpu"), Message::SelectPage(PageId::Cpu))
            .radio(*active == PageId::Cpu)
            .shortcut("<Alt>4"),
        MenuItem::new(tr!("device-memory"), Message::SelectPage(PageId::Memory))
            .radio(*active == PageId::Memory)
            .shortcut("<Alt>5"),
    ];
    push_device_go_items(app, &mut perf_pages);

    TopMenu::new(tr!("menu-go"), [system_pages, perf_pages]).mnemonic('g')
}

fn push_device_go_items(app: &LocusApp, out: &mut Vec<MenuItem<Message>>) {
    let active = &app.active_page;
    for disk in &app.system.disks {
        let page = PageId::Disk(disk.name.clone());
        let selected = *active == page;
        out.push(MenuItem::new(disk.name.to_string(), Message::SelectPage(page)).radio(selected));
    }
    for link in &app.system.links {
        let kind = match link.kind {
            LinkKind::Wireless => tr!("link-wifi"),
            LinkKind::Ethernet => tr!("link-ethernet"),
            LinkKind::Virtual => tr!("link-network"),
        };
        let label = format!("{kind} ({})", link.name);
        let page = PageId::Network(link.name.clone());
        let selected = *active == page;
        out.push(MenuItem::new(label, Message::SelectPage(page)).radio(selected));
    }
    for gpu in &app.system.gpus {
        let label = gpu
            .name
            .as_deref()
            .filter(|name| !name.is_empty())
            .map_or_else(
                || format!("{} ({})", tr!("device-gpu"), gpu.slot),
                str::to_owned,
            );
        let page = PageId::Gpu(gpu.slot.clone());
        let selected = *active == page;
        out.push(MenuItem::new(label, Message::SelectPage(page)).radio(selected));
    }
}

#[cfg(test)]
mod tests;
