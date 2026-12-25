use super::LocusApp;
use crate::autostart;
use crate::state::{AddAppEntry, ConfirmAction, Message};
use crate::systemd;
use meridian_desktop::apps;
use std::collections::HashSet;

impl LocusApp {
    pub(super) fn refresh_startup(&mut self) {
        if self.is_demo() {
            return;
        }
        self.startup_loaded = true;
        let has_systemd = self.systemd_available;
        self.startup_task = Some(self.sender.spawn_blocking(move || {
            let entries = autostart::list();
            let telemetry = if has_systemd {
                let units: Vec<(String, String)> = entries
                    .iter()
                    .map(|entry| (entry.id.clone(), autostart::unit_of(&entry.id)))
                    .collect();
                systemd::read_startup_telemetry(&units, 6)
            } else {
                systemd::StartupTelemetry::default()
            };
            Message::StartupLoaded {
                entries,
                start_times: telemetry.start_times,
                boot: telemetry.boot,
                slowest: telemetry.slowest,
            }
        }));
    }

    pub(super) fn apply_startup_message(&mut self, message: Message) -> bool {
        match message {
            Message::StartupLoaded {
                entries,
                start_times,
                boot,
                slowest,
            } => {
                self.startup_entries = entries;
                self.startup_times = start_times;
                self.boot_times = boot;
                self.slowest_services = slowest;
                true
            }
            Message::ToggleStartupEntry(entry, enabled) => {
                if self.is_demo() {
                    if let Some(target) = self.startup_entries.iter_mut().find(|e| e.id == entry.id)
                    {
                        target.enabled = enabled;
                    }
                    return true;
                }
                self.sender
                    .spawn_blocking(move || {
                        Message::StartupChanged(
                            autostart::set_enabled(&entry, enabled)
                                .map_err(autostart::AutostartError::from),
                        )
                    })
                    .detach();
                false
            }
            Message::AskRemoveStartup(entry) => {
                self.confirm = Some(ConfirmAction::RemoveStartup(entry));
                true
            }
            Message::OpenAddAppDialog => {
                self.add_app_query.clear();
                self.add_app_open = true;
                #[cfg(feature = "demo")]
                if self.is_demo() {
                    let existing: HashSet<&str> =
                        self.startup_entries.iter().map(|e| e.id.as_str()).collect();
                    self.installed_apps = crate::demo::addable_apps(&existing);
                    self.add_app_loading = false;
                    return true;
                }
                let existing: HashSet<String> =
                    self.startup_entries.iter().map(|e| e.id.clone()).collect();
                self.installed_apps.clear();
                self.add_app_loading = true;
                self.add_app_task = Some(self.sender.spawn_blocking(move || {
                    Message::InstalledAppsLoaded(Self::collect_installed_apps(&existing))
                }));
                true
            }
            Message::InstalledAppsLoaded(list) => {
                self.add_app_loading = false;
                self.installed_apps = list;
                self.add_app_open
            }
            Message::AddAppSearchChanged(query) => {
                if self.add_app_query == query {
                    return false;
                }
                self.add_app_query = query;
                true
            }
            Message::AddStartupApp(desktop_id) => {
                self.add_app_open = false;
                self.add_app_loading = false;
                self.add_app_task = None;
                if self.is_demo() {
                    return true;
                }
                self.sender
                    .spawn_blocking(move || {
                        Message::StartupChanged(
                            autostart::add(&desktop_id).map_err(autostart::AutostartError::from),
                        )
                    })
                    .detach();
                true
            }
            Message::CloseAddAppDialog => {
                if !self.add_app_open {
                    return false;
                }
                self.add_app_open = false;
                self.add_app_loading = false;
                self.add_app_task = None;
                true
            }
            Message::StartupChanged(result) => {
                if let Err(err) = result {
                    self.sender.toast(err.to_string());
                }
                self.refresh_startup();
                false
            }
            _ => unreachable!(),
        }
    }

    fn collect_installed_apps(existing: &HashSet<String>) -> Vec<AddAppEntry> {
        let mut list: Vec<AddAppEntry> = apps::all()
            .into_iter()
            .filter(|entry| entry.shows() && !existing.contains(entry.app_id()))
            .map(|entry| AddAppEntry {
                desktop_id: entry.id().to_owned(),
                name: entry.name(),
                comment: entry.comment().unwrap_or_default(),
                icon: entry.string("Icon").filter(|i| !i.is_empty()),
            })
            .collect();
        list.sort_by_key(|a| a.name.to_lowercase());
        list
    }
}
