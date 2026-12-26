use super::LocusApp;
use crate::process_details;
use crate::sampler::ProcessSample;
use crate::settings::ProcessArrangement;
use crate::state::{
    ConfirmAction, DetailsTab, Message, PageId, ProcessRow, ProcessRowKey, build_process_rows,
};
use crate::tr;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Heavy detail tabs (`/proc/{pid}/task`, `/proc/{pid}/fd`, `/proc/{pid}/net`) refresh on a
/// slower cadence on background ticks; tab switches and selection changes still read immediately.
const HEAVY_DETAILS_REFRESH_INTERVAL: Duration = Duration::from_secs(5);

impl LocusApp {
    pub(super) fn refresh_process_rows_for_snapshot(&mut self) {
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
                    let mut count = 0usize;
                    let mut cpu = 0.0;
                    let mut memory = 0u64;
                    let mut disk: Option<u64> = None;
                    let mut gpu: Option<f64> = None;
                    let mut stopped = true;
                    for sample in row
                        .pids
                        .iter()
                        .filter_map(|(pid, _)| by_pid.get(pid).copied())
                    {
                        count += 1;
                        cpu += sample.cpu;
                        memory += sample.memory;
                        if let Some(d) = sample.disk {
                            disk = Some(disk.map_or(d, |cur| cur + d));
                        }
                        if let Some(g) = sample.gpu {
                            gpu = Some(gpu.map_or(g, |cur| cur.max(g)));
                        }
                        stopped &= sample.stopped;
                    }
                    if count > 0 {
                        row.cpu = cpu;
                        row.memory = memory;
                        row.disk = disk;
                        row.gpu = gpu;
                        row.stopped = stopped;
                    }
                }
            }
            self.process_rows = Rc::from(updated);
            return;
        }
        self.rebuild_process_rows();
    }

    pub(super) fn rebuild_process_rows(&mut self) {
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

    pub(super) fn refresh_process_details(&mut self) {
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
        #[expect(unsafe_code, reason = "sysconf is only reached through libc")]
        // SAFETY: sysconf(_SC_CLK_TCK) is a read-only POSIX query.
        let ticks = unsafe { libc::sysconf(libc::_SC_CLK_TCK) }.max(1) as u64;
        self.details_task = Some(self.sender.spawn_blocking(move || {
            let details = process_details::read(&pids, ticks, section);
            Message::ProcessDetailsLoaded(key_owned, section, Box::new(details))
        }));
    }

    pub(super) fn refresh_process_details_if_due(&mut self) {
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

    pub(super) fn send_signal(&self, pids: Vec<(u32, u64)>, name: String, signal: i32) {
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

    pub(super) fn selected_process_row(&self) -> Option<&ProcessRow> {
        let key = self.selected_process.as_ref()?;
        self.process_rows.iter().find(|r| &r.key == key)
    }

    pub(super) fn apply_process_message(&mut self, message: Message) -> bool {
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
            Message::AskSignalProcess { .. }
            | Message::SendSignalImmediate { .. }
            | Message::SetNice { .. }
            | Message::SetIdlePriority { .. }
            | Message::ProcessSignaled { .. }
            | Message::ProcessPriorityDone { .. }
            | Message::ProcessDetailsLoaded(_, _, _)
            | Message::CopyText(_, _) => self.apply_process_action_message(message),
            _ => unreachable!(),
        }
    }

    fn apply_process_action_message(&mut self, message: Message) -> bool {
        match message {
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
                self.handle_process_signaled(&name, signal, sent, vanished, denied);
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

    fn handle_process_signaled(
        &mut self,
        name: &str,
        signal: i32,
        sent: usize,
        vanished: usize,
        denied: bool,
    ) {
        let toast = if denied {
            tr!("signal-permission-denied", name = name)
        } else if sent == 0 && vanished > 0 {
            tr!("signal-not-running", name = name)
        } else {
            match signal {
                libc::SIGKILL => tr!("signal-killed", name = name),
                libc::SIGTERM => tr!("signal-ended", name = name),
                libc::SIGSTOP => tr!("signal-stopped", name = name),
                libc::SIGCONT => tr!("signal-continued", name = name),
                _ => tr!("signal-sent", name = name),
            }
        };
        self.sender.toast(toast);
        self.trigger_sample();
    }
}
