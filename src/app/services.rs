use super::LocusApp;
use crate::state::{FullLogModal, Message, PageId, ServiceRow};
use crate::systemd;
use crate::tr;
use crate::ui::services;
use std::time::{Duration, Instant};

pub(super) const SERVICES_REFRESH_INTERVAL: Duration = Duration::from_secs(5);
pub(super) const SERVICE_LOG_REFRESH_INTERVAL: Duration = Duration::from_secs(30);

pub(super) fn services_due_at(refreshed_at: Option<Instant>, now: Instant) -> bool {
    refreshed_at.is_none_or(|at| now.saturating_duration_since(at) >= SERVICES_REFRESH_INTERVAL)
}

fn service_log_due_at(refreshed: Option<&(String, Instant)>, unit: &str, now: Instant) -> bool {
    refreshed.is_none_or(|(cached_unit, at)| {
        cached_unit != unit || now.saturating_duration_since(*at) >= SERVICE_LOG_REFRESH_INTERVAL
    })
}

impl LocusApp {
    pub(super) fn services_due(&self) -> bool {
        services_due_at(self.services_refreshed_at, Instant::now())
    }

    pub(super) fn refresh_services(&mut self) {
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

    pub(super) fn service_log_reuse_signature(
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

    pub(super) fn refresh_service_details(&mut self, force_log: bool) {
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

    pub(super) fn selected_service_row(&self) -> Option<&ServiceRow> {
        let name = self.selected_service.as_deref()?;
        self.service_rows.iter().find(|r| r.state.name == name)
    }

    fn rebuild_visible_services(&mut self) {
        self.service_visible = services::filter_and_sort(
            &self.service_rows,
            self.service_filter,
            &self.service_search_query,
            self.service_sort,
        );
    }

    pub(super) fn apply_service_message(&mut self, message: Message) -> bool {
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
                self.full_log_generation = self.full_log_generation.wrapping_add(1);
                self.log_task = None;
                self.full_log = None;
                self.refresh_services();
                true
            }
            Message::SetServiceFilter(filter) => {
                if self.service_filter == filter {
                    return false;
                }
                self.service_filter = filter;
                self.rebuild_visible_services();
                true
            }
            Message::ToggleServiceSearch => {
                self.service_search_open = !self.service_search_open;
                if !self.service_search_open && !self.service_search_query.is_empty() {
                    self.service_search_query.clear();
                    self.rebuild_visible_services();
                }
                true
            }
            Message::ServiceSearchChanged(query) => {
                if self.service_search_query == query {
                    return false;
                }
                self.service_search_query = query;
                self.rebuild_visible_services();
                true
            }
            Message::ServiceSortChanged(sort) => {
                if self.service_sort == sort {
                    return false;
                }
                self.service_sort = sort;
                self.rebuild_visible_services();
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
            other => self.apply_service_async_message(other),
        }
    }

    fn apply_service_async_message(&mut self, message: Message) -> bool {
        match message {
            Message::ServicesLoaded(scope, result) => {
                if scope != self.service_scope {
                    return false;
                }
                self.services_loading = false;
                match result {
                    Ok(rows) => {
                        self.services_error = None;
                        self.service_rows = rows;
                        self.rebuild_visible_services();
                    }
                    Err(err) => {
                        self.services_error = Some(err.to_string());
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
                self.full_log_generation = self.full_log_generation.wrapping_add(1);
                let generation = self.full_log_generation;
                self.log_task = Some(self.sender.spawn_blocking(move || {
                    let res = systemd::read_log(scope, &unit, 1000);
                    Message::FullLogLoaded(generation, unit, res)
                }));
                false
            }
            Message::FullLogLoaded(generation, unit, result) => {
                self.apply_full_log_loaded(generation, unit, result)
            }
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
            Message::CloseFullLog => {
                self.full_log_generation = self.full_log_generation.wrapping_add(1);
                self.log_task = None;
                self.full_log.take().is_some()
            }
            _ => unreachable!(),
        }
    }

    fn apply_full_log_loaded(
        &mut self,
        generation: u64,
        unit: String,
        result: Result<String, systemd::SystemdError>,
    ) -> bool {
        if generation != self.full_log_generation {
            return false;
        }
        self.log_task = None;
        match result {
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
                self.sender.toast(err.to_string());
                false
            }
        }
    }
}
