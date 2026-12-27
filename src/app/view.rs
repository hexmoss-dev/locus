use super::LocusApp;
use crate::state::{ConfirmAction, Message, PageId};
use crate::tr;
use crate::ui::palette::Palette;
use crate::ui::{details, performance, preferences, processes, services, sidebar, startup};
use meridian_toolkit::{Answer, Body, Context, MenuItem, ShortcutSection, View, alert};

impl LocusApp {
    fn shortcut_sections(&self) -> Vec<ShortcutSection> {
        let search_label = if self.systemd_available {
            tr!("shortcuts-search-processes-or-services")
        } else {
            tr!("shortcuts-search-processes")
        };
        vec![ShortcutSection {
            title: tr!("shortcuts-navigation"),
            shortcuts: vec![
                (tr!("shortcuts-switch-pages"), vec!["<Alt>1..5".to_owned()]),
                (search_label, vec!["<Control>f".to_owned()]),
                (tr!("preferences"), vec!["<Control>comma".to_owned()]),
            ],
        }]
    }

    fn render_confirm(action: &ConfirmAction) -> View<Message> {
        match action {
            ConfirmAction::SignalProcess { name, signal, .. } => {
                let (title, body, confirm_label) = if *signal == libc::SIGKILL {
                    (
                        tr!("confirm-kill-process-title"),
                        tr!("confirm-kill-process-body", name = name),
                        tr!("action-kill"),
                    )
                } else {
                    (
                        tr!("confirm-end-process-title"),
                        tr!("confirm-end-process-body", name = name),
                        tr!("action-end"),
                    )
                };
                alert(title)
                    .body(body)
                    .answer(tr!("action-cancel"), Answer::Plain, Message::ConfirmCancel)
                    .answer(confirm_label, Answer::Destructive, Message::ConfirmProceed)
                    .into()
            }
            ConfirmAction::RemoveStartup(entry) => alert(tr!("confirm-remove-startup-title"))
                .body(tr!("confirm-remove-startup-body", name = &entry.name))
                .answer(tr!("action-cancel"), Answer::Plain, Message::ConfirmCancel)
                .answer(
                    tr!("action-remove"),
                    Answer::Destructive,
                    Message::ConfirmProceed,
                )
                .into(),
        }
    }

    fn build_active_page(
        &self,
        cx: &Context,
        history: &crate::state::History,
        palette: &Palette,
        content_width: f32,
    ) -> meridian_toolkit::Page<Message> {
        let interval_secs = self.settings.resources_interval;
        let narrow = cx.narrow();
        let top_clearance = meridian_toolkit::toolbar_height(cx.style().corner_scale);
        let bottom_clearance = cx.bottom_clearance();
        let perf_ctx = performance::PerformanceContext {
            system: &self.system,
            history,
            range: self.settings.graph_range,
            interval_secs,
            narrow,
            palette,
        };

        match &self.active_page {
            PageId::Processes => processes::page(&processes::ProcessesProps {
                rows: &self.process_rows,
                has_processes: !self.processes.is_empty(),
                system: &self.system,
                arrangement: self.settings.arrangement,
                search_open: self.process_search_open,
                search_query: &self.process_search_query,
                sort: self.process_sort,
                selected: self.selected_process.as_ref(),
                content_width,
                narrow,
                top_clearance,
                bottom_clearance,
                style: cx.style(),
            }),
            PageId::Services => services::page(&services::ServicesProps {
                all_rows: &self.service_rows,
                visible_rows: &self.service_visible,
                scope: self.service_scope,
                filter: self.service_filter,
                search_open: self.service_search_open,
                search_query: &self.service_search_query,
                sort: self.service_sort,
                selected: self.selected_service.as_deref(),
                loading: self.services_loading,
                error: self.services_error.as_deref(),
                content_width,
                narrow,
                top_clearance,
                bottom_clearance,
            }),
            PageId::Startup => startup::page(&startup::StartupProps {
                entries: &self.startup_entries,
                start_times: &self.startup_times,
                boot: self.boot_times.as_ref(),
                slowest: &self.slowest_services,
            }),
            PageId::Cpu => performance::cpu_page(&perf_ctx, &self.processes),
            PageId::Memory => performance::memory_page(&perf_ctx, &self.processes),
            PageId::Disk(name) => performance::disk_page(&perf_ctx, name),
            PageId::Network(name) => performance::network_page(&perf_ctx, name),
            PageId::Gpu(slot) => performance::gpu_page(&perf_ctx, slot, &self.processes),
        }
    }

    fn attach_overlays(&self, mut body: Body<Message>) -> Body<Message> {
        if self.preferences_open {
            body = body.over([preferences::dialog(&self.settings)]);
        }
        if self.add_app_open {
            body = body.over([startup::add_app_dialog(
                &self.installed_apps,
                &self.add_app_query,
                self.add_app_loading,
            )]);
        }
        if let Some(modal) = &self.full_log {
            body = body.over([details::full_log_dialog(modal)]);
        }
        if let Some(action) = &self.confirm {
            body = body.over([Self::render_confirm(action)]);
        }
        body
    }

    pub(super) fn build_body(&self, cx: &Context) -> Body<Message> {
        let interval_secs = self.settings.resources_interval;
        let palette = Palette::for_style(cx.style());
        let side = sidebar::view(&sidebar::SidebarProps {
            open: cx.sidebar_open(),
            sample_gen: self.sample_gen,
            system: &self.system,
            history: &self.history,
            active: &self.active_page,
            range: self.settings.graph_range,
            interval_secs,
            systemd_available: self.systemd_available,
            binary_units: self.settings.binary_units,
            scheme: cx.style().scheme,
            density: cx.style().density,
        });

        let win_w = cx
            .size()
            .map_or(self.settings.window_width as f32, |(w, _)| w);
        let docked_side = if cx.sidebar_open() && !cx.sidebar_floating() {
            280.0
        } else {
            0.0
        };
        let docked_info = if self.details_open && !cx.info_floating() {
            360.0
        } else {
            0.0
        };
        let content_width = (win_w - docked_side - docked_info).max(320.0);

        let history = self.history.borrow();
        let page = self.build_active_page(cx, &history, &palette, content_width);
        drop(history);

        let proc_det = self
            .process_details_cache
            .as_ref()
            .filter(|(k, _)| self.selected_process.as_ref() == Some(k))
            .map(|(_, d)| d);
        let svc_det = self
            .service_details_cache
            .as_ref()
            .filter(|(u, _)| self.selected_service.as_deref() == Some(u.as_str()))
            .map(|(_, d)| d);

        let info_panel = details::view(&details::DetailsProps {
            open: self.details_open,
            sample_gen: self.sample_gen,
            active_page: &self.active_page,
            process_rows: &self.process_rows,
            selected_process: self.selected_process.as_ref(),
            process_details: proc_det,
            details_tab: self.details_tab,
            service_rows: &self.service_visible,
            selected_service: self.selected_service_row(),
            service_scope: self.service_scope,
            service_details: svc_det,
            service_log: &self.service_log_snippet,
            history: &self.history,
            range: self.settings.graph_range,
            interval_secs,
            binary_units: self.settings.binary_units,
            scheme: cx.style().scheme,
            density: cx.style().density,
        });

        let mut body = Body::sidebar(side, page)
            .window_title(tr!("window-title"))
            .sidebar_width(256.0, 296.0)
            .sidebar_proportional()
            .info(info_panel)
            .info_width(360.0, 400.0)
            .info_open(self.details_open, Message::ToggleDetails)
            .on_window_change(Message::WindowChanged)
            .menu(vec![vec![MenuItem::new(
                tr!("preferences"),
                Message::OpenPreferences,
            )]])
            .shortcuts(self.shortcut_sections())
            .shortcut("<Control>comma", Message::OpenPreferences)
            .shortcut("<Alt>1", Message::SelectPage(PageId::Processes))
            .shortcut("<Alt>3", Message::SelectPage(PageId::Startup))
            .shortcut("<Alt>4", Message::SelectPage(PageId::Cpu))
            .shortcut("<Alt>5", Message::SelectPage(PageId::Memory));

        if self.systemd_available {
            body = body.shortcut("<Alt>2", Message::SelectPage(PageId::Services));
        }
        body = self.attach_search_shortcuts(body);

        self.attach_overlays(body)
    }

    fn attach_search_shortcuts(&self, mut body: Body<Message>) -> Body<Message> {
        let no_modal = !self.preferences_open
            && !self.add_app_open
            && self.full_log.is_none()
            && self.confirm.is_none();
        match self.active_page {
            PageId::Processes => {
                body = body.shortcut("<Control>f", Message::ToggleProcessSearch);
                if no_modal && self.process_search_open {
                    body = body.shortcut("Escape", Message::ToggleProcessSearch);
                }
            }
            PageId::Services => {
                body = body.shortcut("<Control>f", Message::ToggleServiceSearch);
                if no_modal && self.service_search_open {
                    body = body.shortcut("Escape", Message::ToggleServiceSearch);
                }
            }
            _ => {}
        }
        body
    }
}
