//! Trailing info sidebar (`Body::info`) for the selected Process or Service,
//! plus the full journalctl log modal dialog.

use crate::format;
use crate::process_details::{self, Loaded};
use crate::settings::GraphRange;
use crate::state::{
    DetailsTab, FullLogModal, History, Message, PageId, ProcessRow, ProcessRowKey, ServiceRow,
};
use crate::systemd::{Action as ServiceAction, Scope as ServiceScope, ServiceDetails};
use crate::tr;
use crate::ui::graph;
use crate::ui::palette::Palette;
use meridian_toolkit::{
    Align, Axis, BadgeKind, Density, Font, Insets, View, WidgetInput, WidgetLayout, WidgetLook,
    badge, button, card_list, column, dialog, empty_state, label, list_row, log_view, memo, row,
    scroll, search_entry, section,
    style::{DIM, Scheme},
    view_switcher, wrap_box,
};
use std::cell::RefCell;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

pub struct DetailsProps<'a> {
    pub open: bool,
    pub sample_gen: u64,
    pub active_page: &'a PageId,
    pub process_rows: &'a Rc<[ProcessRow]>,
    pub selected_process: Option<&'a ProcessRowKey>,
    pub process_details: Option<&'a process_details::Details>,
    pub details_tab: DetailsTab,
    pub service_rows: &'a Rc<[ServiceRow]>,
    pub selected_service: Option<&'a ServiceRow>,
    pub service_scope: ServiceScope,
    pub service_details: Option<&'a ServiceDetails>,
    pub service_log: &'a str,
    pub history: &'a Rc<RefCell<History>>,
    pub range: GraphRange,
    pub interval_secs: u32,
    pub binary_units: bool,
    pub scheme: Scheme,
    pub density: Density,
}

struct DetailsRender<'a> {
    active_page: &'a PageId,
    selected_process: Option<&'a ProcessRow>,
    process_details: Option<&'a process_details::Details>,
    details_tab: DetailsTab,
    selected_service: Option<&'a ServiceRow>,
    service_scope: ServiceScope,
    service_details: Option<&'a ServiceDetails>,
    service_log: &'a str,
    history: &'a History,
    range: GraphRange,
    interval_secs: u32,
    palette: &'a Palette,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct DetailsFingerprint {
    ptr: usize,
    hash: u64,
}

struct DetailsMemo {
    live_sample_gen: u64,
    active_page: PageId,
    details_tab: DetailsTab,
    selected_process: Option<ProcessRowKey>,
    selected_process_stopped: Option<bool>,
    selected_service: Option<String>,
    selected_service_sig: Option<u64>,
    service_scope: ServiceScope,
    proc_details_fp: Option<DetailsFingerprint>,
    svc_details_fp: Option<DetailsFingerprint>,
    service_log_fp: DetailsFingerprint,
    range: GraphRange,
    interval_secs: u32,
    binary_units: bool,
    scheme: Scheme,
    density: Density,
    process_rows: Rc<[ProcessRow]>,
    service_rows: Rc<[ServiceRow]>,
    history: Rc<RefCell<History>>,
    process_details: Option<Rc<process_details::Details>>,
    service_details: Option<Rc<ServiceDetails>>,
    service_log: Rc<str>,
}

impl PartialEq for DetailsMemo {
    fn eq(&self, other: &Self) -> bool {
        self.live_sample_gen == other.live_sample_gen
            && self.active_page == other.active_page
            && self.details_tab == other.details_tab
            && self.selected_process == other.selected_process
            && self.selected_process_stopped == other.selected_process_stopped
            && self.selected_service == other.selected_service
            && self.selected_service_sig == other.selected_service_sig
            && self.service_scope == other.service_scope
            && self.proc_details_fp == other.proc_details_fp
            && self.svc_details_fp == other.svc_details_fp
            && self.service_log_fp == other.service_log_fp
            && self.range == other.range
            && self.interval_secs == other.interval_secs
            && self.binary_units == other.binary_units
            && self.scheme == other.scheme
            && self.density == other.density
    }
}

fn loaded_tag<T>(loaded: &Loaded<Vec<T>>) -> (u8, usize) {
    match loaded {
        Loaded::Pending => (0, 0),
        Loaded::Denied => (1, 0),
        Loaded::Ready(items) => (2, items.len()),
    }
}

fn proc_details_fingerprint(details: &process_details::Details) -> DetailsFingerprint {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    details.overview_loaded.hash(&mut hasher);
    details.unit.hash(&mut hasher);
    details.nice.hash(&mut hasher);
    details.threads_count.hash(&mut hasher);
    details.in_background.hash(&mut hasher);
    details.running_for.hash(&mut hasher);
    loaded_tag(&details.threads).hash(&mut hasher);
    loaded_tag(&details.files).hash(&mut hasher);
    loaded_tag(&details.sockets).hash(&mut hasher);
    DetailsFingerprint {
        ptr: std::ptr::from_ref(details) as usize,
        hash: hasher.finish(),
    }
}

fn svc_details_fingerprint(details: &ServiceDetails) -> DetailsFingerprint {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    details.fragment_path.hash(&mut hasher);
    details.main_pid.hash(&mut hasher);
    details.memory_current.hash(&mut hasher);
    details.start_time.hash(&mut hasher);
    details.active_since_usec.hash(&mut hasher);
    details.triggered_by.hash(&mut hasher);
    details.requires.hash(&mut hasher);
    details.wants.hash(&mut hasher);
    DetailsFingerprint {
        ptr: std::ptr::from_ref(details) as usize,
        hash: hasher.finish(),
    }
}

fn str_fingerprint(text: &str) -> DetailsFingerprint {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.len().hash(&mut hasher);
    text.hash(&mut hasher);
    DetailsFingerprint {
        ptr: text.as_ptr() as usize,
        hash: hasher.finish(),
    }
}

fn cached_proc_details(
    details: Option<&process_details::Details>,
    fp: Option<DetailsFingerprint>,
) -> Option<Rc<process_details::Details>> {
    thread_local! {
        static CACHE: RefCell<Option<(DetailsFingerprint, Rc<process_details::Details>)>> =
            const { RefCell::new(None) };
    }
    let (det, fp) = (details?, fp?);
    CACHE.with(|slot| {
        let mut slot = slot.borrow_mut();
        if let Some((cached_fp, cached)) = slot.as_ref()
            && *cached_fp == fp
        {
            return Some(Rc::clone(cached));
        }
        let cloned = Rc::new(det.clone());
        *slot = Some((fp, Rc::clone(&cloned)));
        Some(cloned)
    })
}

fn cached_svc_details(
    details: Option<&ServiceDetails>,
    fp: Option<DetailsFingerprint>,
) -> Option<Rc<ServiceDetails>> {
    thread_local! {
        static CACHE: RefCell<Option<(DetailsFingerprint, Rc<ServiceDetails>)>> =
            const { RefCell::new(None) };
    }
    let (det, fp) = (details?, fp?);
    CACHE.with(|slot| {
        let mut slot = slot.borrow_mut();
        if let Some((cached_fp, cached)) = slot.as_ref()
            && *cached_fp == fp
        {
            return Some(Rc::clone(cached));
        }
        let cloned = Rc::new(det.clone());
        *slot = Some((fp, Rc::clone(&cloned)));
        Some(cloned)
    })
}

fn cached_log_str(text: &str, fp: DetailsFingerprint) -> Rc<str> {
    thread_local! {
        static CACHE: RefCell<Option<(DetailsFingerprint, Rc<str>)>> = const { RefCell::new(None) };
    }
    CACHE.with(|slot| {
        let mut slot = slot.borrow_mut();
        if let Some((cached_fp, cached)) = slot.as_ref()
            && *cached_fp == fp
        {
            return Rc::clone(cached);
        }
        let owned: Rc<str> = Rc::from(text);
        *slot = Some((fp, Rc::clone(&owned)));
        owned
    })
}

pub fn view(props: &DetailsProps<'_>) -> View<Message> {
    let live_overview = props.open
        && *props.active_page != PageId::Services
        && props.details_tab == DetailsTab::Overview
        && props.selected_process.is_some();
    let proc_details_fp = props.process_details.map(proc_details_fingerprint);
    let svc_details_fp = props.service_details.map(svc_details_fingerprint);
    let service_log_fp = str_fingerprint(props.service_log);
    let selected_process_stopped = props.selected_process.and_then(|key| {
        props
            .process_rows
            .iter()
            .find(|r| &r.key == key)
            .map(|r| r.stopped)
    });
    let selected_service_sig = props.selected_service.map(|row| {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        row.state.name.hash(&mut hasher);
        row.state.active.hash(&mut hasher);
        row.state.sub.hash(&mut hasher);
        row.state.file_state.hash(&mut hasher);
        row.memory.hash(&mut hasher);
        hasher.finish()
    });
    let key = DetailsMemo {
        live_sample_gen: if live_overview { props.sample_gen } else { 0 },
        active_page: props.active_page.clone(),
        details_tab: props.details_tab,
        selected_process: props.selected_process.cloned(),
        selected_process_stopped,
        selected_service: props.selected_service.map(|row| row.state.name.clone()),
        selected_service_sig,
        service_scope: props.service_scope,
        proc_details_fp,
        svc_details_fp,
        service_log_fp,
        range: props.range,
        interval_secs: props.interval_secs,
        binary_units: props.binary_units,
        scheme: props.scheme,
        density: props.density,
        process_rows: Rc::clone(props.process_rows),
        service_rows: Rc::clone(props.service_rows),
        history: Rc::clone(props.history),
        process_details: cached_proc_details(props.process_details, proc_details_fp),
        service_details: cached_svc_details(props.service_details, svc_details_fp),
        service_log: cached_log_str(props.service_log, service_log_fp),
    };
    memo(key, build_memo)
}

fn build_memo(key: &DetailsMemo) -> View<Message> {
    let palette = Palette::for_scheme(key.scheme);
    let history = key.history.borrow();
    let selected_process = key
        .selected_process
        .as_ref()
        .and_then(|wanted| key.process_rows.iter().find(|r| &r.key == wanted));
    let selected_service = key
        .selected_service
        .as_deref()
        .and_then(|wanted| key.service_rows.iter().find(|r| r.state.name == wanted));
    let props = DetailsRender {
        active_page: &key.active_page,
        selected_process,
        process_details: key.process_details.as_deref(),
        details_tab: key.details_tab,
        selected_service,
        service_scope: key.service_scope,
        service_details: key.service_details.as_deref(),
        service_log: &key.service_log,
        history: &history,
        range: key.range,
        interval_secs: key.interval_secs,
        palette: &palette,
    };
    let body = match props.active_page {
        PageId::Services => service_panel(&props),
        _ => process_panel(&props),
    };
    scroll(Axis::Down, body).expand().into()
}

fn process_panel(props: &DetailsRender<'_>) -> View<Message> {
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

fn process_overview(proc: &ProcessRow, props: &DetailsRender<'_>) -> View<Message> {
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

fn service_panel(props: &DetailsRender<'_>) -> View<Message> {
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
