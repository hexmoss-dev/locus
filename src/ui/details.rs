//! Trailing info sidebar (`Body::info`) for the selected Process or Service,
//! plus the full journalctl log modal dialog.

use crate::format;
use crate::process_details;
use crate::settings::GraphRange;
use crate::state::{DetailsTab, FullLogModal, History, Message, PageId, ProcessRow, ServiceRow};
use crate::systemd::{Action as ServiceAction, Scope as ServiceScope, ServiceDetails};
use crate::ui::graph;
use crate::ui::palette::Palette;
use gettextrs::gettext;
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

pub fn view(props: DetailsProps<'_>) -> View<Message> {
    let body = match props.active_page {
        PageId::Services => service_panel(&props),
        _ => process_panel(&props),
    };
    scroll(Axis::Down, body).expand().into()
}

fn process_panel(props: &DetailsProps<'_>) -> View<Message> {
    let Some(proc) = props.selected_process else {
        return empty_state("view-list-symbolic", gettext("No Process Selected"))
            .description(gettext(
                "Select a process to inspect its activity, threads, and files",
            ))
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
            gettext("Overview"),
            gettext("Threads"),
            gettext("Files"),
            gettext("Network"),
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
    let mut actions: Vec<View<Message>> = Vec::new();
    if proc.stopped {
        actions.push(
            button(gettext("Continue"))
                .on_press(Message::SendSignalImmediate {
                    pids: pids.clone(),
                    name: proc.name.clone(),
                    signal: libc::SIGCONT,
                })
                .into(),
        );
    } else {
        actions.push(
            button(gettext("Stop"))
                .on_press(Message::SendSignalImmediate {
                    pids: pids.clone(),
                    name: proc.name.clone(),
                    signal: libc::SIGSTOP,
                })
                .into(),
        );
    }
    actions.push(
        button(gettext("End"))
            .destructive()
            .on_press(Message::AskSignalProcess {
                pids: pids.clone(),
                name: proc.name.clone(),
                signal: libc::SIGTERM,
            })
            .into(),
    );
    actions.push(
        button(gettext("Kill"))
            .destructive()
            .on_press(Message::AskSignalProcess {
                pids: pids.clone(),
                name: proc.name.clone(),
                signal: libc::SIGKILL,
            })
            .into(),
    );

    let header = column![
        label(proc.name.clone())
            .font(Font::TITLE)
            .ellipsize()
            .align(Align::Start, Align::Center),
        label(proc.subtitle.clone())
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
    let slots = props.history.slots(props.range, props.interval_secs);
    let pid_key = proc
        .pid
        .unwrap_or_else(|| proc.pids.first().map_or(0, |(p, _)| *p));
    let cpu_pts = props
        .history
        .process_cpu
        .get(&pid_key)
        .map(|s| s.window(slots))
        .unwrap_or_default();
    let mem_pts = props
        .history
        .process_mem
        .get(&pid_key)
        .map(|s| s.window(slots))
        .unwrap_or_default();

    let graphs = wrap_box([
        graph::mini_chart(
            gettext("CPU"),
            format::percent(proc.cpu, 1),
            &cpu_pts,
            100.0,
            slots,
            56.0,
            props.palette.cpu,
        ),
        graph::mini_chart(
            gettext("Memory"),
            format::size(proc.memory),
            &mem_pts,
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
        info_rows.push(kv_row(gettext("PID"), pid.to_string(), true));
    } else {
        info_rows.push(kv_row(
            gettext("Processes"),
            proc.pids.len().to_string(),
            false,
        ));
    }
    info_rows.push(kv_row(gettext("User"), proc.user.clone(), true));

    if let Some(det) = props.process_details {
        info_rows.push(kv_row(
            gettext("Threads"),
            det.threads_count.to_string(),
            false,
        ));
        if let Some(secs) = det.running_for {
            info_rows.push(kv_row(gettext("Running"), format::uptime(secs), false));
        }
        info_rows.push(kv_row(gettext("Nice"), det.nice.to_string(), false));
        if let Some(unit) = &det.unit {
            info_rows.push(kv_row(gettext("Unit"), unit.clone(), true));
        }
    }

    let mut parts: Vec<View<Message>> = vec![graphs.into(), card_list(info_rows).into()];

    if !proc.command.is_empty() {
        let cmd_card = column![
            label(proc.command.clone())
                .font(Font::MONOSPACE.size(12.0))
                .wrap()
                .selectable()
                .align(Align::Start, Align::Center),
        ]
        .align(Align::Fill, Align::Start)
        .padding(Insets::all(10.0));
        parts.push(section(gettext("Command")).rows([cmd_card]).into());
    }

    // Quick scheduling priority controls.
    if let Some(det) = props.process_details {
        let pids = proc.pids.clone();
        let prio_buttons: Vec<View<Message>> = vec![
            button(gettext("High"))
                .on_press(Message::SetNice {
                    pids: pids.clone(),
                    nice: -5,
                })
                .into(),
            button(gettext("Normal"))
                .on_press(Message::SetNice {
                    pids: pids.clone(),
                    nice: 0,
                })
                .into(),
            button(gettext("Low"))
                .on_press(Message::SetNice {
                    pids: pids.clone(),
                    nice: 10,
                })
                .into(),
            button(if det.in_background {
                gettext("Foreground")
            } else {
                gettext("Background")
            })
            .on_press(Message::SetIdlePriority {
                pids,
                idle: !det.in_background,
            })
            .into(),
        ];
        parts.push(
            section(gettext("Priority"))
                .content(wrap_box(prio_buttons).spacing(6.0))
                .into(),
        );
    }

    column(parts).spacing(12.0).into()
}

fn process_threads(details: Option<&process_details::Details>) -> View<Message> {
    let Some(det) = details else {
        return empty_state("system-run-symbolic", gettext("Loading Threads…")).into();
    };
    if det.threads.is_empty() {
        return empty_state("system-run-symbolic", gettext("No Threads")).into();
    }
    let rows: Vec<View<Message>> = det
        .threads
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
    let Some(det) = details else {
        return empty_state("folder-symbolic", gettext("Loading Open Files…")).into();
    };
    let Some(files) = &det.files else {
        return empty_state("dialog-password-symbolic", gettext("Permission Denied"))
            .description(gettext("Cannot inspect open files for this process"))
            .into();
    };
    if files.is_empty() {
        return empty_state("folder-symbolic", gettext("No Open Files")).into();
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
    let Some(det) = details else {
        return empty_state("network-wired-symbolic", gettext("Loading Connections…")).into();
    };
    let Some(sockets) = &det.sockets else {
        return empty_state("dialog-password-symbolic", gettext("Permission Denied"))
            .description(gettext("Cannot inspect network sockets for this process"))
            .into();
    };
    if sockets.is_empty() {
        return empty_state("network-wired-symbolic", gettext("No Open Sockets")).into();
    }
    let rows: Vec<View<Message>> = sockets
        .iter()
        .take(80)
        .map(|s| {
            let endpoint = format!("{} → {}", s.local, s.remote);
            let state_text = match s.state {
                1 => gettext("Established"),
                10 => gettext("Listening"),
                6 => gettext("Time wait"),
                8 => gettext("Close wait"),
                _ => format!("{} {}", gettext("State"), s.state),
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

fn service_panel(props: &DetailsProps<'_>) -> View<Message> {
    let Some(svc) = props.selected_service else {
        return empty_state("system-run-symbolic", gettext("No Service Selected"))
            .description(gettext("Select a service to view its status and logs"))
            .margin(Insets::all(16.0))
            .into();
    };

    let unit = svc.state.name.clone();
    let scope = props.service_scope;
    let is_active = svc.state.active == "active";
    let is_enabled = svc.state.file_state == "enabled";
    let is_static = svc.state.file_state == "static" || svc.state.file_state.is_empty();

    let kind = match svc.state.active.as_str() {
        "active" => BadgeKind::Success,
        "failed" => BadgeKind::Error,
        "activating" | "deactivating" => BadgeKind::Warning,
        _ => BadgeKind::Neutral,
    };

    let mut action_btns: Vec<View<Message>> = Vec::new();
    if is_active {
        action_btns.push(
            button(gettext("Restart"))
                .on_press(Message::RunServiceAction(
                    scope,
                    unit.clone(),
                    ServiceAction::Restart,
                ))
                .into(),
        );
        action_btns.push(
            button(gettext("Stop"))
                .destructive()
                .on_press(Message::RunServiceAction(
                    scope,
                    unit.clone(),
                    ServiceAction::Stop,
                ))
                .into(),
        );
    } else {
        action_btns.push(
            button(gettext("Start"))
                .suggested()
                .on_press(Message::RunServiceAction(
                    scope,
                    unit.clone(),
                    ServiceAction::Start,
                ))
                .into(),
        );
    }
    if !is_static {
        let (lbl, act) = if is_enabled {
            (gettext("Disable"), ServiceAction::Disable)
        } else {
            (gettext("Enable"), ServiceAction::Enable)
        };
        action_btns.push(
            button(lbl)
                .on_press(Message::RunServiceAction(scope, unit.clone(), act))
                .into(),
        );
    }

    let state_display = if svc.state.sub.is_empty() || svc.state.sub == "dead" {
        svc.state.active.clone()
    } else {
        format!("{} ({})", svc.state.active, svc.state.sub)
    };
    let mut info_rows = vec![
        kv_row(gettext("Unit"), unit.clone(), true),
        kv_row(gettext("State"), state_display, false),
        kv_row(
            gettext("Startup"),
            if svc.state.file_state.is_empty() {
                "—".to_owned()
            } else {
                svc.state.file_state.clone()
            },
            false,
        ),
    ];

    if let Some(det) = props.service_details {
        if det.main_pid > 0 {
            info_rows.push(kv_row(gettext("Main PID"), det.main_pid.to_string(), true));
        }
        if let Some(mem) = det.memory_current {
            info_rows.push(kv_row(gettext("Memory"), format::size(mem), false));
        }
        if let Some(dur) = det.start_time {
            info_rows.push(kv_row(
                gettext("Start Time"),
                format::seconds(dur.as_secs_f64()),
                false,
            ));
        }
        if !det.fragment_path.is_empty() {
            info_rows.push(kv_row(
                gettext("Unit File"),
                det.fragment_path.clone(),
                true,
            ));
        }
    }

    let log_text = if props.service_log.trim().is_empty() {
        gettext("No recent log entries")
    } else {
        props.service_log.to_owned()
    };

    let recent_log = column![
        log_view::<Message>(&log_text)
            .min_height(140.0)
            .max_height(220.0),
        button(gettext("View Full Log…")).on_press(Message::OpenFullLog(scope, unit)),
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
        section(gettext("Recent Log")).content(recent_log),
    ]
    .spacing(12.0)
    .padding(Insets::xy(12.0, 14.0))
    .into()
}

/// Full 1000-line journalctl log modal dialog with search highlighting and copy.
pub fn full_log_dialog(modal: &FullLogModal) -> View<Message> {
    let field = search_entry(
        &modal.query,
        gettext("Find in log…"),
        Message::FullLogSearchChanged,
    );
    let copy_btn = button(gettext("Copy Log"))
        .on_press(Message::CopyText(modal.text.clone(), gettext("Log copied")));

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
        format!("{}: {}", modal.unit, gettext("Log")),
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
