//! Trailing info sidebar (`Body::info`) for the selected Process or Service,
//! plus the full journalctl log modal dialog.

use crate::format;
use crate::process_details::{self, Loaded};
use crate::settings::GraphRange;
use crate::state::{DetailsTab, FullLogModal, History, Message, PageId, ProcessRow, ServiceRow};
use crate::systemd::{Action as ServiceAction, Scope as ServiceScope, ServiceDetails};
use crate::tr;
use crate::ui::graph;
use crate::ui::palette::Palette;
use meridian_toolkit::{
    Align, Axis, BadgeKind, Font, Insets, View, WidgetInput, WidgetLayout, WidgetLook, badge,
    button, card_list, column, dialog, empty_state, label, list_row, log_view, row, scroll,
    search_entry, section, style::DIM, view_switcher, wrap_box,
};

pub struct DetailsProps<'a> {
    pub active_page: &'a PageId,
    pub selected_process: Option<&'a ProcessRow>,
    pub process_details: Option<&'a process_details::Details>,
    pub details_tab: DetailsTab,
    pub selected_service: Option<&'a ServiceRow>,
    pub service_scope: ServiceScope,
    pub service_details: Option<&'a ServiceDetails>,
    pub service_log: &'a str,
    pub history: &'a History,
    pub range: GraphRange,
    pub interval_secs: u32,
    pub palette: &'a Palette,
}

pub fn view(props: &DetailsProps<'_>) -> View<Message> {
    let body = match props.active_page {
        PageId::Services => service_panel(props),
        _ => process_panel(props),
    };
    scroll(Axis::Down, body).expand().into()
}

fn process_panel(props: &DetailsProps<'_>) -> View<Message> {
    let Some(proc) = props.selected_process else {
        return empty_state("view-list-symbolic", tr!("details-no-process-title"))
            .description(tr!("details-no-process-desc"))
            .margin(Insets::all(16.0))
            .into();
    };

    let tab_idx = match props.details_tab {
        DetailsTab::Overview => 0,
        DetailsTab::Threads => 1,
        DetailsTab::Files => 2,
        DetailsTab::Network => 3,
    };
    let tabs = view_switcher(
        [
            tr!("details-tab-overview"),
            tr!("details-tab-threads"),
            tr!("details-tab-files"),
            tr!("link-network"),
        ],
        tab_idx,
        |picked| {
            Message::SetDetailsTab(match picked {
                1 => DetailsTab::Threads,
                2 => DetailsTab::Files,
                3 => DetailsTab::Network,
                _ => DetailsTab::Overview,
            })
        },
    );

    let pids = proc.pids.clone();
    let proc_name = proc.name.to_string();
    let mut actions: Vec<View<Message>> = Vec::new();
    if proc.stopped {
        actions.push(
            button(tr!("action-continue"))
                .on_press(Message::SendSignalImmediate {
                    pids: pids.clone(),
                    name: proc_name.clone(),
                    signal: libc::SIGCONT,
                })
                .into(),
        );
    } else {
        actions.push(
            button(tr!("action-stop"))
                .on_press(Message::SendSignalImmediate {
                    pids: pids.clone(),
                    name: proc_name.clone(),
                    signal: libc::SIGSTOP,
                })
                .into(),
        );
    }
    actions.push(
        button(tr!("action-end"))
            .destructive()
            .on_press(Message::AskSignalProcess {
                pids: pids.clone(),
                name: proc_name.clone(),
                signal: libc::SIGTERM,
            })
            .into(),
    );
    actions.push(
        button(tr!("action-kill"))
            .destructive()
            .on_press(Message::AskSignalProcess {
                pids: pids.clone(),
                name: proc_name.clone(),
                signal: libc::SIGKILL,
            })
            .into(),
    );

    let header = column![
        label(proc_name)
            .font(Font::TITLE)
            .ellipsize()
            .align(Align::Start, Align::Center),
        label(proc.subtitle.to_string())
            .font(Font::SMALL)
            .opacity(DIM)
            .ellipsize()
            .align(Align::Start, Align::Center),
        wrap_box(actions).spacing(6.0),
        tabs.align(Align::Center, Align::Center),
    ]
    .spacing(8.0);

    let tab_body = match props.details_tab {
        DetailsTab::Overview => process_overview(proc, props),
        DetailsTab::Threads => process_threads(props.process_details),
        DetailsTab::Files => process_files(props.process_details),
        DetailsTab::Network => process_network(props.process_details),
    };

    column![header, tab_body]
        .spacing(12.0)
        .padding(Insets::xy(12.0, 14.0))
        .into()
}

fn process_overview(proc: &ProcessRow, props: &DetailsProps<'_>) -> View<Message> {
    let slots = History::slots(props.range, props.interval_secs);
    let pid_key = proc
        .pid
        .unwrap_or_else(|| proc.pids.first().map_or(0, |(p, _)| *p));
    let cpu_pts = props
        .history
        .process_cpu
        .get(&pid_key)
        .map(|s| s.recent(slots))
        .unwrap_or_default();
    let mem_pts = props
        .history
        .process_mem
        .get(&pid_key)
        .map(|s| s.recent(slots))
        .unwrap_or_default();

    let graphs = wrap_box([
        graph::mini_chart(
            tr!("device-cpu"),
            format::percent(proc.cpu, 1),
            cpu_pts,
            100.0,
            slots,
            56.0,
            props.palette.cpu,
        ),
        graph::mini_chart(
            tr!("device-memory"),
            format::size(proc.memory),
            mem_pts,
            100.0,
            slots,
            56.0,
            props.palette.memory,
        ),
    ])
    .grid_spacing(8.0, 8.0)
    .item_width(130.0, 200.0);

    let mut info_rows: Vec<View<Message>> = Vec::new();
    if let Some(pid) = proc.pid {
        info_rows.push(kv_row(tr!("column-pid"), pid.to_string(), true));
    } else {
        info_rows.push(kv_row(
            tr!("page-processes"),
            proc.pids.len().to_string(),
            false,
        ));
    }
    info_rows.push(kv_row(tr!("scope-user"), proc.user.to_string(), true));

    let overview_details = props.process_details.filter(|det| det.overview_loaded);
    if let Some(det) = overview_details {
        info_rows.push(kv_row(
            tr!("details-tab-threads"),
            det.threads_count.to_string(),
            false,
        ));
        if let Some(secs) = det.running_for {
            info_rows.push(kv_row(tr!("status-running"), format::uptime(secs), false));
        }
        info_rows.push(kv_row(tr!("details-nice"), det.nice.to_string(), false));
        if let Some(unit) = &det.unit {
            info_rows.push(kv_row(tr!("details-unit"), unit.clone(), true));
        }
    }

    let mut parts: Vec<View<Message>> = vec![graphs.into(), card_list(info_rows).into()];

    if !proc.command.is_empty() {
        let cmd_card = column![
            label(proc.command.to_string())
                .font(Font::MONOSPACE.size(12.0))
                .wrap()
                .selectable()
                .align(Align::Start, Align::Center),
        ]
        .align(Align::Fill, Align::Start)
        .padding(Insets::all(10.0));
        parts.push(section(tr!("details-command")).rows([cmd_card]).into());
    }

    // Quick scheduling priority controls.
    if let Some(det) = overview_details {
        parts.push(process_priority_section(
            proc.pids.clone(),
            det.in_background,
        ));
    }

    column(parts).spacing(12.0).into()
}

fn process_priority_section(pids: Vec<(u32, u64)>, in_background: bool) -> View<Message> {
    let prio_buttons: Vec<View<Message>> = vec![
        button(tr!("priority-high"))
            .on_press(Message::SetNice {
                pids: pids.clone(),
                nice: -5,
            })
            .into(),
        button(tr!("priority-normal"))
            .on_press(Message::SetNice {
                pids: pids.clone(),
                nice: 0,
            })
            .into(),
        button(tr!("priority-low"))
            .on_press(Message::SetNice {
                pids: pids.clone(),
                nice: 10,
            })
            .into(),
        button(if in_background {
            tr!("priority-foreground")
        } else {
            tr!("priority-background")
        })
        .on_press(Message::SetIdlePriority {
            pids,
            idle: !in_background,
        })
        .into(),
    ];
    section(tr!("details-priority"))
        .content(wrap_box(prio_buttons).spacing(6.0))
        .into()
}

fn process_threads(details: Option<&process_details::Details>) -> View<Message> {
    let Some(Loaded::Ready(threads)) = details.map(|det| &det.threads) else {
        return empty_state("system-run-symbolic", tr!("details-loading-threads")).into();
    };
    if threads.is_empty() {
        return empty_state("system-run-symbolic", tr!("details-no-threads")).into();
    }
    let rows: Vec<View<Message>> = threads
        .iter()
        .take(60)
        .map(|t| {
            list_row(t.name.clone())
                .subtitle(format!("TID {}", t.id))
                .into()
        })
        .collect();
    card_list(rows).into()
}

fn process_files(details: Option<&process_details::Details>) -> View<Message> {
    let files = match details.map(|det| &det.files) {
        None | Some(Loaded::Pending) => {
            return empty_state("folder-symbolic", tr!("details-loading-files")).into();
        }
        Some(Loaded::Denied) => {
            return empty_state("dialog-password-symbolic", tr!("permission-denied"))
                .description(tr!("details-files-denied"))
                .into();
        }
        Some(Loaded::Ready(files)) => files,
    };
    if files.is_empty() {
        return empty_state("folder-symbolic", tr!("details-no-files")).into();
    }
    let rows: Vec<View<Message>> = files
        .iter()
        .take(80)
        .map(|f| {
            let mode = match f.mode {
                0 => "R",
                1 => "W",
                _ => "RW",
            };
            row![
                label(f.path.clone())
                    .font(Font::MONOSPACE.size(12.0))
                    .ellipsize_in_middle()
                    .selectable()
                    .align(Align::Start, Align::Center)
                    .expand_width(),
                badge(mode, BadgeKind::Neutral),
            ]
            .spacing(8.0)
            .padding(Insets::xy(12.0, 8.0))
            .align(Align::Fill, Align::Center)
            .into()
        })
        .collect();
    card_list(rows).into()
}

fn process_network(details: Option<&process_details::Details>) -> View<Message> {
    let sockets = match details.map(|det| &det.sockets) {
        None | Some(Loaded::Pending) => {
            return empty_state("network-wired-symbolic", tr!("details-loading-connections"))
                .into();
        }
        Some(Loaded::Denied) => {
            return empty_state("dialog-password-symbolic", tr!("permission-denied"))
                .description(tr!("details-sockets-denied"))
                .into();
        }
        Some(Loaded::Ready(sockets)) => sockets,
    };
    if sockets.is_empty() {
        return empty_state("network-wired-symbolic", tr!("details-no-sockets")).into();
    }
    let rows: Vec<View<Message>> = sockets
        .iter()
        .take(80)
        .map(|s| {
            let endpoint = format!("{} → {}", s.local, s.remote);
            let state_text = match s.state {
                1 => tr!("socket-established"),
                10 => tr!("socket-listening"),
                6 => tr!("socket-time-wait"),
                8 => tr!("socket-close-wait"),
                _ => format!("{} {}", tr!("column-state"), s.state),
            };
            column![
                label(endpoint)
                    .font(Font::MONOSPACE.size(12.0))
                    .ellipsize_in_middle()
                    .selectable()
                    .align(Align::Start, Align::Center),
                label(state_text)
                    .font(Font::SMALL)
                    .opacity(DIM)
                    .align(Align::Start, Align::Center),
            ]
            .spacing(2.0)
            .padding(Insets::xy(12.0, 8.0))
            .into()
        })
        .collect();
    card_list(rows).into()
}

fn service_action_buttons(scope: ServiceScope, unit: &str, svc: &ServiceRow) -> Vec<View<Message>> {
    let is_active = svc.state.active == "active";
    let is_enabled = svc.state.file_state == "enabled";
    let is_static = svc.state.file_state == "static" || svc.state.file_state.is_empty();
    let mut action_btns: Vec<View<Message>> = Vec::new();
    if is_active {
        action_btns.push(
            button(tr!("action-restart"))
                .on_press(Message::RunServiceAction(
                    scope,
                    unit.to_owned(),
                    ServiceAction::Restart,
                ))
                .into(),
        );
        action_btns.push(
            button(tr!("action-stop"))
                .destructive()
                .on_press(Message::RunServiceAction(
                    scope,
                    unit.to_owned(),
                    ServiceAction::Stop,
                ))
                .into(),
        );
    } else {
        action_btns.push(
            button(tr!("action-start"))
                .suggested()
                .on_press(Message::RunServiceAction(
                    scope,
                    unit.to_owned(),
                    ServiceAction::Start,
                ))
                .into(),
        );
    }
    if !is_static {
        let (lbl, act) = if is_enabled {
            (tr!("action-disable"), ServiceAction::Disable)
        } else {
            (tr!("action-enable"), ServiceAction::Enable)
        };
        action_btns.push(
            button(lbl)
                .on_press(Message::RunServiceAction(scope, unit.to_owned(), act))
                .into(),
        );
    }
    action_btns
}

fn service_info_rows(
    unit: &str,
    svc: &ServiceRow,
    details: Option<&ServiceDetails>,
) -> Vec<View<Message>> {
    let state_display = if svc.state.sub.is_empty() || svc.state.sub == "dead" {
        svc.state.active.clone()
    } else {
        format!("{} ({})", svc.state.active, svc.state.sub)
    };
    let mut info_rows = vec![
        kv_row(tr!("details-unit"), unit.to_owned(), true),
        kv_row(tr!("column-state"), state_display, false),
        kv_row(
            tr!("page-startup"),
            if svc.state.file_state.is_empty() {
                "—".to_owned()
            } else {
                svc.state.file_state.clone()
            },
            false,
        ),
    ];

    if let Some(det) = details {
        if det.main_pid > 0 {
            info_rows.push(kv_row(
                tr!("details-main-pid"),
                det.main_pid.to_string(),
                true,
            ));
        }
        if let Some(mem) = det.memory_current {
            info_rows.push(kv_row(tr!("device-memory"), format::size(mem), false));
        }
        if let Some(dur) = det.start_time {
            info_rows.push(kv_row(
                tr!("details-start-time"),
                format::seconds(dur.as_secs_f64()),
                false,
            ));
        }
        if !det.fragment_path.is_empty() {
            info_rows.push(kv_row(
                tr!("details-unit-file"),
                det.fragment_path.clone(),
                true,
            ));
        }
    }
    info_rows
}

fn service_panel(props: &DetailsProps<'_>) -> View<Message> {
    let Some(svc) = props.selected_service else {
        return empty_state("system-run-symbolic", tr!("details-no-service-title"))
            .description(tr!("details-no-service-desc"))
            .margin(Insets::all(16.0))
            .into();
    };

    let unit = svc.state.name.clone();
    let scope = props.service_scope;
    let kind = match svc.state.active.as_str() {
        "active" => BadgeKind::Success,
        "failed" => BadgeKind::Error,
        "activating" | "deactivating" => BadgeKind::Warning,
        _ => BadgeKind::Neutral,
    };

    let action_btns = service_action_buttons(scope, &unit, svc);
    let info_rows = service_info_rows(&unit, svc, props.service_details);

    let log_text = if props.service_log.trim().is_empty() {
        tr!("details-no-recent-logs")
    } else {
        props.service_log.to_owned()
    };

    let recent_log = column![
        log_view::<Message>(&log_text)
            .min_height(140.0)
            .max_height(220.0),
        button(tr!("action-view-full-log")).on_press(Message::OpenFullLog(scope, unit)),
    ]
    .spacing(8.0);

    column![
        row![
            label(svc.state.name.trim_end_matches(".service"))
                .font(Font::TITLE)
                .ellipsize()
                .align(Align::Start, Align::Center)
                .expand_width(),
            badge(svc.state.active.clone(), kind),
        ]
        .spacing(8.0)
        .align(Align::Fill, Align::Center),
        label(svc.state.description.clone())
            .font(Font::SMALL)
            .opacity(DIM)
            .wrap()
            .align(Align::Start, Align::Center),
        wrap_box(action_btns).spacing(6.0),
        card_list(info_rows),
        section(tr!("details-recent-log")).content(recent_log),
    ]
    .spacing(12.0)
    .padding(Insets::xy(12.0, 14.0))
    .into()
}

/// Full 1000-line journalctl log modal dialog with search highlighting and copy.
pub fn full_log_dialog(modal: &FullLogModal) -> View<Message> {
    let field = search_entry(
        &modal.query,
        tr!("log-find-placeholder"),
        Message::FullLogSearchChanged,
    );
    let copy_btn = button(tr!("action-copy-log")).on_press(Message::CopyText(
        modal.text.clone(),
        tr!("toast-log-copied"),
    ));

    let mut viewer = log_view::<Message>(&modal.text)
        .line_numbers()
        .min_height(380.0);
    if !modal.query.trim().is_empty() {
        viewer = viewer.find(&modal.query, None);
    }

    let body = column![
        row![View::from(field).expand_width(), copy_btn]
            .spacing(8.0)
            .align(Align::Fill, Align::Center),
        viewer,
    ]
    .spacing(10.0)
    .padding(Insets::all(16.0));

    dialog(
        format!("{}: {}", modal.unit, tr!("log-title")),
        Message::CloseFullLog,
        body,
    )
    .width(680.0)
    .max_height(600.0)
    .into()
}

fn kv_row(key: String, value: String, selectable: bool) -> View<Message> {
    let val = label(value)
        .font(Font::BODY.tabular())
        .ellipsize_in_middle()
        .align(Align::End, Align::Center);
    let val = if selectable { val.selectable() } else { val };
    row![
        label(key)
            .font(Font::SMALL)
            .opacity(DIM)
            .align(Align::Start, Align::Center),
        val.expand_width(),
    ]
    .spacing(10.0)
    .padding(Insets::xy(12.0, 8.0))
    .align(Align::Fill, Align::Center)
    .into()
}
