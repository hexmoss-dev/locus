//! Services page: systemd system and user services table with scope toggle,
//! status filter dropdown, failed-services banner, search bar, and context menus.

use crate::format;
use crate::state::{Message, ServiceFilter, ServiceRow, ServiceSort, ServiceSortColumn};
use crate::systemd::{Action as ServiceAction, Scope as ServiceScope};
use gettextrs::{gettext, ngettext};
use meridian_toolkit::{
    Align, BadgeKind, Font, Insets, MenuItem, Page, Sorted, TableColumn, View, WidgetAccess,
    WidgetInput, WidgetLayout, WidgetLook, badge, banner, button, column, dropdown, empty_state,
    icon_button, label, menu, search_bar, search_entry, style::DIM, table, view_switcher,
};
use std::rc::Rc;

pub struct ServicesProps<'a> {
    pub all_rows: &'a [ServiceRow],
    pub visible_rows: &'a [ServiceRow],
    pub scope: ServiceScope,
    pub filter: ServiceFilter,
    pub search_open: bool,
    pub search_query: &'a str,
    pub sort: ServiceSort,
    pub selected: Option<&'a str>,
    pub loading: bool,
    pub error: Option<&'a str>,
    pub content_width: f32,
    pub narrow: bool,
}

pub fn filter_and_sort(
    rows: &[ServiceRow],
    filter: ServiceFilter,
    query: &str,
    sort: ServiceSort,
) -> Vec<ServiceRow> {
    let needle = query.trim().to_lowercase();
    let mut out: Vec<ServiceRow> = rows
        .iter()
        .filter(|row| match filter {
            ServiceFilter::All => true,
            ServiceFilter::Running => row.state.active == "active",
            ServiceFilter::Failed => row.state.active == "failed",
            ServiceFilter::Inactive => row.state.active != "active" && row.state.active != "failed",
        })
        .filter(|row| {
            needle.is_empty()
                || row.state.name.to_lowercase().contains(&needle)
                || row.state.description.to_lowercase().contains(&needle)
                || row.state.active.to_lowercase().contains(&needle)
                || row.state.file_state.to_lowercase().contains(&needle)
        })
        .cloned()
        .collect();

    out.sort_by(|a, b| {
        let ord = match sort.column {
            ServiceSortColumn::Name => a
                .state
                .name
                .to_lowercase()
                .cmp(&b.state.name.to_lowercase()),
            ServiceSortColumn::State => a
                .state
                .active
                .cmp(&b.state.active)
                .then_with(|| a.state.sub.cmp(&b.state.sub)),
            ServiceSortColumn::Startup => a.state.file_state.cmp(&b.state.file_state),
            ServiceSortColumn::Memory => a.memory.cmp(&b.memory),
        };
        let ord = if sort.ascending { ord } else { ord.reverse() };
        ord.then_with(|| a.state.name.cmp(&b.state.name))
    });
    out
}

pub fn page(props: ServicesProps<'_>) -> Page<Message> {
    let failed = props
        .all_rows
        .iter()
        .filter(|r| r.state.active == "failed")
        .count();

    let scope_idx = usize::from(props.scope == ServiceScope::User);

    let filter_choices = vec![
        gettext("All"),
        gettext("Running"),
        gettext("Failed"),
        gettext("Inactive"),
    ];
    let filter_idx = match props.filter {
        ServiceFilter::All => 0,
        ServiceFilter::Running => 1,
        ServiceFilter::Failed => 2,
        ServiceFilter::Inactive => 3,
    };
    let filter_dd = dropdown(&filter_choices, filter_idx, |picked| {
        Message::SetServiceFilter(match picked {
            1 => ServiceFilter::Running,
            2 => ServiceFilter::Failed,
            3 => ServiceFilter::Inactive,
            _ => ServiceFilter::All,
        })
    })
    .flat();

    let search_btn = icon_button("system-search-symbolic", gettext("Search"))
        .on_press(Message::ToggleServiceSearch);

    let content: View<Message> = if let Some(err) = props.error {
        empty_state("dialog-error-symbolic", gettext("Services Unavailable"))
            .description(err.to_owned())
            .into()
    } else if props.loading && props.all_rows.is_empty() {
        empty_state("system-run-symbolic", gettext("Loading Services…")).into()
    } else if props.visible_rows.is_empty() {
        empty_state("system-search-symbolic", gettext("No Matching Services"))
            .description(gettext("Try clearing the filter or search query"))
            .into()
    } else {
        build_table(&props)
    };

    let mut page = Page::new(content)
        .key("services")
        .title(gettext("Services"))
        .action(filter_dd)
        .action(search_btn);

    let mut pinned_items: Vec<View<Message>> = Vec::new();
    if props.narrow {
        let switcher = view_switcher([gettext("System"), gettext("User")], scope_idx, |picked| {
            Message::SetServiceScope(if picked == 1 {
                ServiceScope::User
            } else {
                ServiceScope::System
            })
        });
        pinned_items.push(
            switcher
                .align(Align::Center, Align::Center)
                .margin(Insets::xy(12.0, 4.0)),
        );
    } else {
        for (idx, (name, sc)) in [
            (gettext("System"), ServiceScope::System),
            (gettext("User"), ServiceScope::User),
        ]
        .into_iter()
        .enumerate()
        {
            let btn = button(name).small().on_press(Message::SetServiceScope(sc));
            let view: View<Message> = if idx == scope_idx {
                btn.into()
            } else {
                btn.flat().into()
            };
            page = page.leading(view);
        }
    }
    if failed > 0 && props.filter != ServiceFilter::Failed {
        let msg = ngettext(
            "{n} service failed",
            "{n} services failed",
            u32::try_from(failed).unwrap_or(u32::MAX),
        )
        .replace("{n}", &failed.to_string());
        pinned_items.push(
            banner(msg)
                .action(
                    gettext("Show Failed"),
                    Message::SetServiceFilter(ServiceFilter::Failed),
                )
                .into(),
        );
    }
    if props.search_open {
        let field = search_entry(
            props.search_query,
            gettext("Filter services by unit or description…"),
            Message::ServiceSearchChanged,
        )
        .autofocus();
        pinned_items.push(search_bar(true, field));
    }
    if !pinned_items.is_empty() {
        page = page.pinned(Some(column(pinned_items).into()));
    }

    page
}

fn build_table(props: &ServicesProps<'_>) -> View<Message> {
    let mut col_kinds = vec![ServiceSortColumn::Name, ServiceSortColumn::State];
    let mut columns = vec![
        TableColumn::new(gettext("Service")).fill(),
        TableColumn::new(gettext("State")).width(116.0),
    ];
    if props.content_width >= 560.0 {
        col_kinds.push(ServiceSortColumn::Startup);
        columns.push(TableColumn::new(gettext("Startup")).width(96.0));
    }
    if props.content_width >= 660.0 {
        col_kinds.push(ServiceSortColumn::Memory);
        columns.push(
            TableColumn::new(gettext("Memory"))
                .width(92.0)
                .align(Align::End)
                .sort_desc_first(),
        );
    }

    let rows: Rc<[ServiceRow]> = Rc::from(props.visible_rows.to_vec());
    let selected_idx = props
        .selected
        .and_then(|name| rows.iter().position(|r| r.state.name == name));
    let scope = props.scope;
    let visual_sort = col_kinds
        .iter()
        .position(|&c| c == props.sort.column)
        .map(|column| Sorted {
            column,
            ascending: props.sort.ascending,
        });

    let rows_cells = Rc::clone(&rows);
    let rows_menu = Rc::clone(&rows);
    let col_kinds_for_cells = col_kinds.clone();

    column![
        View::from(
            table(columns, rows.len(), move |row_idx, col_idx| {
                let Some(item) = rows_cells.get(row_idx) else {
                    return label("").into();
                };
                match col_kinds_for_cells
                    .get(col_idx)
                    .copied()
                    .unwrap_or(ServiceSortColumn::Name)
                {
                    ServiceSortColumn::Name => column![
                        label(item.state.name.trim_end_matches(".service"))
                            .font(Font::BODY)
                            .ellipsize()
                            .align(Align::Start, Align::Center),
                        label(item.state.description.clone())
                            .font(Font::SMALL)
                            .opacity(DIM)
                            .ellipsize()
                            .align(Align::Start, Align::Center),
                    ]
                    .spacing(1.0)
                    .align(Align::Fill, Align::Center)
                    .into(),
                    ServiceSortColumn::State => {
                        let kind = match item.state.active.as_str() {
                            "active" => BadgeKind::Success,
                            "failed" => BadgeKind::Error,
                            "activating" | "deactivating" => BadgeKind::Warning,
                            _ => BadgeKind::Neutral,
                        };
                        let text = if item.state.sub.is_empty() || item.state.sub == "dead" {
                            item.state.active.clone()
                        } else {
                            format!("{} ({})", item.state.active, item.state.sub)
                        };
                        badge(text, kind).align(Align::Start, Align::Center)
                    }
                    ServiceSortColumn::Startup => label(if item.state.file_state.is_empty() {
                        "—".to_owned()
                    } else {
                        item.state.file_state.clone()
                    })
                    .font(Font::SMALL)
                    .opacity(DIM)
                    .ellipsize()
                    .align(Align::Start, Align::Center)
                    .into(),
                    ServiceSortColumn::Memory => {
                        let text = if item.memory == 0 {
                            "—".to_owned()
                        } else {
                            format::size(item.memory)
                        };
                        label(text)
                            .font(Font::BODY.tabular())
                            .align(Align::End, Align::Center)
                            .into()
                    }
                }
            })
            .row_height(42.0)
            .sorted(visual_sort, move |sorted| {
                let column = col_kinds
                    .get(sorted.column)
                    .copied()
                    .unwrap_or(ServiceSortColumn::Name);
                Message::ServiceSortChanged(ServiceSort {
                    column,
                    ascending: sorted.ascending,
                })
            })
            .selected(move |idx| selected_idx == Some(idx))
            .on_press(|idx, _| Message::ServiceRowPressed(idx))
            .on_step(selected_idx, |idx, _| Message::ServiceRowStepped(idx))
            .each_row(move |idx, row_view| {
                let Some(item) = rows_menu.get(idx).cloned() else {
                    return row_view;
                };
                let unit_name = item.state.name.clone();
                row_view
                    .context_menu(move || service_context_menu(scope, &item))
                    .accessible_name(unit_name)
            }),
        )
        .expand()
    ]
    .padding(Insets::x(6.0))
    .into()
}

fn service_context_menu(scope: ServiceScope, item: &ServiceRow) -> View<Message> {
    let unit = item.state.name.clone();
    let is_active = item.state.active == "active";
    let is_enabled = item.state.file_state == "enabled";
    let is_static = item.state.file_state == "static" || item.state.file_state.is_empty();

    let mut lifecycle = vec![MenuItem::new(
        gettext("Details"),
        Message::OpenServiceDetails(unit.clone()),
    )];
    if is_active {
        lifecycle.push(MenuItem::new(
            gettext("Restart"),
            Message::RunServiceAction(scope, unit.clone(), ServiceAction::Restart),
        ));
        lifecycle.push(
            MenuItem::new(
                gettext("Stop"),
                Message::RunServiceAction(scope, unit.clone(), ServiceAction::Stop),
            )
            .destructive(),
        );
    } else {
        lifecycle.push(MenuItem::new(
            gettext("Start"),
            Message::RunServiceAction(scope, unit.clone(), ServiceAction::Start),
        ));
    }

    let mut boot_items = Vec::new();
    if !is_static {
        if is_enabled {
            boot_items.push(MenuItem::new(
                gettext("Disable at Boot"),
                Message::RunServiceAction(scope, unit.clone(), ServiceAction::Disable),
            ));
        } else {
            boot_items.push(MenuItem::new(
                gettext("Enable at Boot"),
                Message::RunServiceAction(scope, unit.clone(), ServiceAction::Enable),
            ));
        }
    }

    let logs = vec![
        MenuItem::new(
            gettext("View Full Log…"),
            Message::OpenFullLog(scope, unit.clone()),
        ),
        MenuItem::new(
            gettext("Copy Unit Name"),
            Message::CopyText(unit, gettext("Unit name copied")),
        ),
    ];

    menu([lifecycle, boot_items, logs])
}
