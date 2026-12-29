//! Services page: systemd system and user services table with scope toggle,
//! status filter dropdown, failed-services banner, search bar, and context menus.

use crate::format;
use crate::state::{
    Message, ServiceFilter, ServiceRow, ServiceSort, ServiceSortColumn, cmp_ignore_case,
    contains_ignore_case,
};
use crate::systemd::{Action as ServiceAction, Scope as ServiceScope};
use crate::tr;
use meridian_toolkit::{
    Align, BadgeKind, Font, Insets, MenuItem, Page, Sorted, TableColumn, View, Widget,
    WidgetAccess, WidgetInput, WidgetLayout, WidgetLook, badge, banner, button, capsule, column,
    dropdown, empty_state, icon_button, label, menu, search_bar, search_entry, style::DIM, table,
    view_switcher,
};
use std::rc::Rc;

pub struct ServicesProps<'a> {
    pub all_rows: &'a [ServiceRow],
    pub visible_rows: &'a Rc<[ServiceRow]>,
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
    pub top_clearance: f32,
    pub bottom_clearance: f32,
}

pub fn filter_and_sort(
    rows: &[ServiceRow],
    filter: ServiceFilter,
    query: &str,
    sort: ServiceSort,
) -> Rc<[ServiceRow]> {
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
                || contains_ignore_case(&row.state.name, &needle)
                || contains_ignore_case(&row.state.description, &needle)
                || contains_ignore_case(&row.state.active, &needle)
                || contains_ignore_case(&row.state.file_state, &needle)
        })
        .cloned()
        .collect();

    out.sort_by(|a, b| {
        let ord = match sort.column {
            ServiceSortColumn::Name => cmp_ignore_case(&a.state.name, &b.state.name),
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
    Rc::from(out)
}

pub fn page(props: &ServicesProps<'_>) -> Page<Message> {
    let pinned_block = build_pinned_block(props);
    let has_pinned = pinned_block.is_some();
    let table_top = if has_pinned { 0.0 } else { props.top_clearance };
    let body = build_body(props, table_top);
    let content: View<Message> = column![..pinned_block, body.expand()].expand().into();

    let mut page = Page::new(content)
        .under_toolbar()
        .key("services")
        .title(tr!("page-services"));
    if has_pinned {
        page = page.scrolled_past_top(false);
    }
    attach_controls(page, props)
}

fn build_pinned_block(props: &ServicesProps<'_>) -> Option<View<Message>> {
    let mut items: Vec<View<Message>> = Vec::new();
    if props.filter != ServiceFilter::Failed {
        let failed = props
            .all_rows
            .iter()
            .filter(|r| r.state.active == "failed")
            .count();
        if failed > 0 {
            let msg = tr!("services-failed", count = failed);
            items.push(
                banner(msg)
                    .action(
                        tr!("services-show-failed"),
                        Message::SetServiceFilter(ServiceFilter::Failed),
                    )
                    .into(),
            );
        }
    }
    if props.search_open {
        let field = search_entry(
            props.search_query,
            tr!("services-search-placeholder"),
            Message::ServiceSearchChanged,
        )
        .autofocus();
        items.push(search_bar(true, field));
    }
    (!items.is_empty()).then(|| {
        column(items)
            .margin(Insets {
                top: props.top_clearance,
                ..Insets::default()
            })
            .into()
    })
}

fn build_body(props: &ServicesProps<'_>, table_top: f32) -> View<Message> {
    let empty_margin = Insets {
        top: table_top,
        bottom: props.bottom_clearance,
        ..Insets::default()
    };
    if let Some(err) = props.error {
        empty_state("dialog-error-symbolic", tr!("services-unavailable"))
            .description(err.to_owned())
            .margin(empty_margin)
            .into()
    } else if props.loading && props.all_rows.is_empty() {
        empty_state("system-run-symbolic", tr!("services-loading"))
            .margin(empty_margin)
            .into()
    } else if props.visible_rows.is_empty() {
        empty_state("system-search-symbolic", tr!("services-no-match-title"))
            .description(tr!("services-no-match-desc"))
            .margin(empty_margin)
            .into()
    } else {
        build_table(props, table_top)
    }
}

fn attach_controls(mut page: Page<Message>, props: &ServicesProps<'_>) -> Page<Message> {
    let scope_idx = usize::from(props.scope == ServiceScope::User);
    let filter_choices = vec![
        tr!("filter-all"),
        tr!("status-running"),
        tr!("status-failed"),
        tr!("status-inactive"),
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
    let search_btn = icon_button("system-search-symbolic", tr!("search"))
        .active(props.search_open)
        .on_press(Message::ToggleServiceSearch);
    if props.narrow {
        let switcher = view_switcher(
            [tr!("nav-system"), tr!("scope-user")],
            scope_idx,
            |picked| {
                Message::SetServiceScope(if picked == 1 {
                    ServiceScope::User
                } else {
                    ServiceScope::System
                })
            },
        );
        return page
            .bottom_bar(
                meridian_toolkit::row![switcher, capsule([filter_dd])]
                    .spacing(8.0)
                    .align(Align::Center, Align::Center),
            )
            .action(search_btn);
    }
    for (idx, (name, sc)) in [
        (tr!("nav-system"), ServiceScope::System),
        (tr!("scope-user"), ServiceScope::User),
    ]
    .into_iter()
    .enumerate()
    {
        page = page.leading(
            button(name)
                .small()
                .active(idx == scope_idx)
                .on_press(Message::SetServiceScope(sc)),
        );
    }
    page.action(filter_dd).action(search_btn)
}

fn service_cell(item: &ServiceRow, col: ServiceSortColumn) -> View<Message> {
    match col {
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
}

#[derive(Clone, Copy)]
struct ServiceColumns {
    cols: [ServiceSortColumn; 4],
    len: usize,
}

impl ServiceColumns {
    fn as_slice(&self) -> &[ServiceSortColumn] {
        &self.cols[..self.len]
    }
}

fn build_table(props: &ServicesProps<'_>, top_clearance: f32) -> View<Message> {
    let mut cols = [ServiceSortColumn::Name; 4];
    cols[0] = ServiceSortColumn::Name;
    cols[1] = ServiceSortColumn::State;
    let mut len = 2;
    let mut columns = vec![
        TableColumn::new(tr!("column-service")).fill(),
        TableColumn::new(tr!("column-state")).width(116.0),
    ];
    if props.content_width >= 560.0 {
        cols[len] = ServiceSortColumn::Startup;
        len += 1;
        columns.push(TableColumn::new(tr!("page-startup")).width(96.0));
    }
    if props.content_width >= 660.0 {
        cols[len] = ServiceSortColumn::Memory;
        len += 1;
        columns.push(
            TableColumn::new(tr!("device-memory"))
                .width(92.0)
                .align(Align::End)
                .sort_desc_first(),
        );
    }
    let col_kinds = ServiceColumns { cols, len };

    let rows = Rc::clone(props.visible_rows);
    let selected_idx = props
        .selected
        .and_then(|name| rows.iter().position(|r| r.state.name == name));
    let scope = props.scope;
    let visual_sort = col_kinds
        .as_slice()
        .iter()
        .position(|&c| c == props.sort.column)
        .map(|column| Sorted {
            column,
            ascending: props.sort.ascending,
        });

    let rows_cells = Rc::clone(&rows);
    let rows_menu = Rc::clone(&rows);

    table(columns, rows.len(), move |row_idx, col_idx| {
        let Some(item) = rows_cells.get(row_idx) else {
            return label("").into();
        };
        let col = col_kinds
            .as_slice()
            .get(col_idx)
            .copied()
            .unwrap_or(ServiceSortColumn::Name);
        service_cell(item, col)
    })
    .row_height(42.0)
    .sorted(visual_sort, move |sorted| {
        let column = col_kinds
            .as_slice()
            .get(sorted.column)
            .copied()
            .unwrap_or(ServiceSortColumn::Name);
        Message::ServiceSortChanged(ServiceSort {
            column,
            ascending: sorted.ascending,
        })
    })
    .row_selected(move |idx| selected_idx == Some(idx))
    .washed()
    .top_clearance(top_clearance)
    .scroll_insets(0.0, props.bottom_clearance)
    .key("services-table")
    .on_press(|idx, _| Message::ServiceRowPressed(idx))
    .on_step(selected_idx, |idx, _| Message::ServiceRowStepped(idx))
    .each_row(move |idx, row_view| {
        let Some(item) = rows_menu.get(idx) else {
            return row_view;
        };
        let unit_name = item.state.name.clone();
        let menu_rows = Rc::clone(&rows_menu);
        row_view
            .context_menu(move || {
                menu_rows
                    .get(idx)
                    .map_or_else(meridian_toolkit::empty, |row| {
                        service_context_menu(scope, row)
                    })
            })
            .accessible_name(unit_name)
    })
    .expand()
    .into()
}

pub(crate) fn service_boot_item(
    scope: ServiceScope,
    item: &ServiceRow,
) -> Option<MenuItem<Message>> {
    let is_static = item.state.file_state == "static" || item.state.file_state.is_empty();
    if is_static {
        return None;
    }
    let unit = item.state.name.clone();
    if item.state.file_state == "enabled" {
        Some(MenuItem::new(
            tr!("action-disable-at-boot"),
            Message::RunServiceAction(scope, unit, ServiceAction::Disable),
        ))
    } else {
        Some(MenuItem::new(
            tr!("action-enable-at-boot"),
            Message::RunServiceAction(scope, unit, ServiceAction::Enable),
        ))
    }
}

pub(crate) fn service_log_items(scope: ServiceScope, unit: &str) -> Vec<MenuItem<Message>> {
    vec![
        MenuItem::new(
            tr!("action-view-full-log"),
            Message::OpenFullLog(scope, unit.to_owned()),
        ),
        MenuItem::new(
            tr!("action-copy-unit-name"),
            Message::CopyText(unit.to_owned(), tr!("toast-unit-name-copied")),
        ),
    ]
}

fn service_context_menu(scope: ServiceScope, item: &ServiceRow) -> View<Message> {
    let unit = item.state.name.clone();
    let is_active = item.state.active == "active";

    let mut lifecycle = vec![MenuItem::new(
        tr!("action-details"),
        Message::OpenServiceDetails(unit.clone()),
    )];
    if is_active {
        lifecycle.push(MenuItem::new(
            tr!("action-restart"),
            Message::RunServiceAction(scope, unit.clone(), ServiceAction::Restart),
        ));
        lifecycle.push(
            MenuItem::new(
                tr!("action-stop"),
                Message::RunServiceAction(scope, unit.clone(), ServiceAction::Stop),
            )
            .destructive(),
        );
    } else {
        lifecycle.push(MenuItem::new(
            tr!("action-start"),
            Message::RunServiceAction(scope, unit.clone(), ServiceAction::Start),
        ));
    }

    let boot_items: Vec<MenuItem<Message>> = service_boot_item(scope, item).into_iter().collect();
    menu([lifecycle, boot_items, service_log_items(scope, &unit)])
}
