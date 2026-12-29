//! Processes page: sortable table with Apps/Tree/All modes, heat-tinted numeric
//! cells, two-line live totals in headers, hover-freeze, and per-row context menus.

use crate::format;
use crate::sampler::System;
use crate::settings::ProcessArrangement;
use crate::state::{Message, ProcessRow, ProcessRowKey, ProcessSort, ProcessSortColumn};
use crate::tr;
use crate::ui::widgets::{app_icon, heat_cell};
use meridian_toolkit::{
    Align, Font, Insets, MenuItem, Page, Sorted, TableColumn, TreeRow, View, Widget, WidgetAccess,
    WidgetInput, WidgetLayout, WidgetLook, button, column, empty_state, icon_button, label, menu,
    row, search_bar, search_entry,
    style::{DIM, Style},
    table, view_switcher,
};
use std::rc::Rc;

/// Cap visual tree indentation so deeply nested fork chains keep names readable.
const MAX_TREE_DEPTH: usize = 8;

pub struct ProcessesProps<'a> {
    pub rows: &'a Rc<[ProcessRow]>,
    pub has_processes: bool,
    pub system: &'a System,
    pub arrangement: ProcessArrangement,
    pub search_open: bool,
    pub search_query: &'a str,
    pub sort: ProcessSort,
    pub selected: Option<&'a ProcessRowKey>,
    pub content_width: f32,
    pub narrow: bool,
    pub top_clearance: f32,
    pub bottom_clearance: f32,
    pub style: &'a Style,
}

pub fn page(props: &ProcessesProps<'_>) -> Page<Message> {
    let arr_index = match props.arrangement {
        ProcessArrangement::Apps => 0,
        ProcessArrangement::Tree => 1,
        ProcessArrangement::All => 2,
    };
    let table_top = if props.search_open {
        0.0
    } else {
        props.top_clearance
    };
    let body = build_body(props, table_top);
    let pinned_search = props.search_open.then(|| build_pinned_search(props));
    let content: View<Message> = column![..pinned_search, body.expand()].expand().into();
    let search_btn = icon_button("system-search-symbolic", tr!("search"))
        .active(props.search_open)
        .on_press(Message::ToggleProcessSearch);
    let mut page = Page::new(content)
        .under_toolbar()
        .key("processes")
        .title(tr!("page-processes"))
        .action(search_btn);
    if props.search_open {
        page = page.scrolled_past_top(false);
    }
    attach_arrangement_controls(page, props.narrow, arr_index)
}

fn build_body(props: &ProcessesProps<'_>, table_top: f32) -> View<Message> {
    if !props.rows.is_empty() {
        return build_table(props, table_top);
    }
    let (icon, title, desc) = if !props.search_query.trim().is_empty() {
        (
            "system-search-symbolic",
            tr!("processes-no-match-title"),
            tr!("processes-no-match-desc"),
        )
    } else if props.has_processes && props.arrangement == ProcessArrangement::Apps {
        (
            "application-x-executable-symbolic",
            tr!("processes-no-apps-title"),
            tr!("processes-no-apps-desc"),
        )
    } else {
        (
            "system-search-symbolic",
            tr!("processes-empty-title"),
            tr!("processes-empty-desc"),
        )
    };
    empty_state(icon, title)
        .description(desc)
        .margin(Insets {
            top: table_top,
            bottom: props.bottom_clearance,
            ..Insets::default()
        })
        .into()
}

fn build_pinned_search(props: &ProcessesProps<'_>) -> View<Message> {
    let field = search_entry(
        props.search_query,
        tr!("processes-search-placeholder"),
        Message::ProcessSearchChanged,
    )
    .autofocus();
    search_bar(true, field).margin(Insets {
        top: props.top_clearance,
        ..Insets::default()
    })
}

fn attach_arrangement_controls(
    mut page: Page<Message>,
    narrow: bool,
    arr_index: usize,
) -> Page<Message> {
    if narrow {
        let switcher = view_switcher(
            [
                tr!("arrangement-apps"),
                tr!("arrangement-tree"),
                tr!("filter-all"),
            ],
            arr_index,
            |picked| match picked {
                1 => Message::SetArrangement(ProcessArrangement::Tree),
                2 => Message::SetArrangement(ProcessArrangement::All),
                _ => Message::SetArrangement(ProcessArrangement::Apps),
            },
        );
        return page.bottom_bar(switcher);
    }
    for (idx, (name, arr)) in [
        (tr!("arrangement-apps"), ProcessArrangement::Apps),
        (tr!("arrangement-tree"), ProcessArrangement::Tree),
        (tr!("filter-all"), ProcessArrangement::All),
    ]
    .into_iter()
    .enumerate()
    {
        page = page.leading(
            button(name)
                .small()
                .active(idx == arr_index)
                .on_press(Message::SetArrangement(arr)),
        );
    }
    page
}

fn header_with_total(total: String, title: String) -> View<Message> {
    column![
        label(total)
            .font(Font::BODY.size(10.0).tabular())
            .opacity(DIM)
            .align(Align::End, Align::Center),
        label(title)
            .font(Font::HEADING.size(12.0))
            .align(Align::End, Align::Center),
    ]
    .spacing(0.0)
    .align(Align::End, Align::Center)
    .into()
}

#[derive(Clone, Copy)]
struct ProcessColumns {
    cols: [ProcessSortColumn; 6],
    len: usize,
}

impl ProcessColumns {
    fn as_slice(&self) -> &[ProcessSortColumn] {
        &self.cols[..self.len]
    }
}

impl std::ops::Deref for ProcessColumns {
    type Target = [ProcessSortColumn];

    fn deref(&self) -> &Self::Target {
        self.as_slice()
    }
}

fn visible_columns(content_width: f32, has_gpu: bool) -> ProcessColumns {
    let mut cols = [ProcessSortColumn::Name; 6];
    cols[0] = ProcessSortColumn::Name;
    cols[1] = ProcessSortColumn::Cpu;
    cols[2] = ProcessSortColumn::Memory;
    let mut len = 3;
    if content_width >= 600.0 {
        cols[len] = ProcessSortColumn::Disk;
        len += 1;
    }
    if has_gpu && content_width >= 680.0 {
        cols[len] = ProcessSortColumn::Gpu;
        len += 1;
    }
    if content_width >= 760.0 {
        cols[len] = ProcessSortColumn::Pid;
        len += 1;
    }
    ProcessColumns { cols, len }
}

fn process_table_columns(
    col_kinds: &[ProcessSortColumn],
    system: &System,
    mem_total: u64,
) -> Vec<TableColumn<Message>> {
    let cpu_total = format::percent(system.cpu, 1);
    let mem_total_str = format::percent(format::share(system.memory.used, mem_total), 0);
    let disk_total = format::rate(system.read + system.written);
    let gpu_top = system
        .gpus
        .iter()
        .filter_map(|g| g.usage)
        .fold(0.0_f64, f64::max);

    col_kinds
        .iter()
        .map(|&kind| match kind {
            ProcessSortColumn::Name => TableColumn::new(tr!("column-name")).fill(),
            ProcessSortColumn::Cpu => TableColumn::new(tr!("device-cpu"))
                .width(84.0)
                .align(Align::End)
                .sort_desc_first()
                .full_bleed()
                .header(header_with_total(cpu_total.clone(), tr!("device-cpu"))),
            ProcessSortColumn::Memory => TableColumn::new(tr!("device-memory"))
                .width(96.0)
                .align(Align::End)
                .sort_desc_first()
                .full_bleed()
                .header(header_with_total(
                    mem_total_str.clone(),
                    tr!("device-memory"),
                )),
            ProcessSortColumn::Disk => TableColumn::new(tr!("device-disk"))
                .width(96.0)
                .align(Align::End)
                .sort_desc_first()
                .full_bleed()
                .header(header_with_total(disk_total.clone(), tr!("device-disk"))),
            ProcessSortColumn::Gpu => TableColumn::new(tr!("device-gpu"))
                .width(72.0)
                .align(Align::End)
                .sort_desc_first()
                .full_bleed()
                .header(header_with_total(
                    format::percent(gpu_top, 0),
                    tr!("device-gpu"),
                )),
            ProcessSortColumn::Pid => TableColumn::new(tr!("column-pid"))
                .width(70.0)
                .align(Align::End),
        })
        .collect()
}

fn process_cell(
    item: &ProcessRow,
    col: ProcessSortColumn,
    mem_total: u64,
    style: &Style,
) -> View<Message> {
    match col {
        ProcessSortColumn::Name => name_cell(item),
        ProcessSortColumn::Cpu => heat_cell(format::percent(item.cpu, 1), item.cpu / 100.0, style),
        ProcessSortColumn::Memory => heat_cell(
            format::size(item.memory),
            item.memory as f64 / mem_total as f64,
            style,
        ),
        ProcessSortColumn::Disk => {
            let bytes = item.disk.unwrap_or(0);
            let text = if item.disk.is_none() || bytes == 0 {
                "—".to_owned()
            } else {
                format::rate(bytes as f64)
            };
            let share = (bytes as f64 / (50.0 * 1024.0 * 1024.0)).clamp(0.0, 1.0);
            heat_cell(text, share, style)
        }
        ProcessSortColumn::Gpu => {
            let val = item.gpu.unwrap_or(0.0);
            let text = if item.gpu.is_none() || val < 0.05 {
                "—".to_owned()
            } else {
                format::percent(val, 0)
            };
            heat_cell(text, val / 100.0, style)
        }
        ProcessSortColumn::Pid => {
            let text = item.pid.map_or_else(|| "—".to_owned(), |p| p.to_string());
            label(text)
                .font(Font::BODY.tabular())
                .opacity(DIM)
                .align(Align::End, Align::Center)
                .into()
        }
    }
}

fn build_table(props: &ProcessesProps<'_>, top_clearance: f32) -> View<Message> {
    let mem_total = props.system.memory.total.max(1);
    let has_gpu = !props.system.gpus.is_empty();
    let col_kinds = visible_columns(props.content_width, has_gpu);
    let columns = process_table_columns(col_kinds.as_slice(), props.system, mem_total);

    let rows = Rc::clone(props.rows);
    let selected_index = props
        .selected
        .and_then(|key| rows.iter().position(|r| &r.key == key));
    let style = *props.style;
    let is_tree = props.arrangement != ProcessArrangement::All
        && rows.iter().any(|r| r.expanded.is_some() || r.depth > 0);

    let visual_sort = col_kinds
        .as_slice()
        .iter()
        .position(|&c| c == props.sort.column)
        .map(|column| Sorted {
            column,
            ascending: props.sort.ascending,
        });

    let rows_for_cells = Rc::clone(&rows);
    let rows_for_tree = Rc::clone(&rows);
    let rows_for_menu = Rc::clone(&rows);

    let mut tbl = table(columns, rows.len(), move |row_idx, col_idx| {
        let Some(item) = rows_for_cells.get(row_idx) else {
            return label("").into();
        };
        let col = col_kinds
            .as_slice()
            .get(col_idx)
            .copied()
            .unwrap_or(ProcessSortColumn::Name);
        process_cell(item, col, mem_total, &style)
    })
    .row_height(40.0)
    .sorted(visual_sort, move |sorted| {
        let column = col_kinds
            .as_slice()
            .get(sorted.column)
            .copied()
            .unwrap_or(ProcessSortColumn::Cpu);
        Message::ProcessSortChanged(ProcessSort {
            column,
            ascending: sorted.ascending,
        })
    })
    .row_selected(move |idx| selected_index == Some(idx))
    .washed()
    .top_clearance(top_clearance)
    .scroll_insets(0.0, props.bottom_clearance)
    .on_press(|idx, _| Message::ProcessRowPressed(idx))
    .on_step(selected_index, |idx, _| Message::ProcessRowStepped(idx))
    .each_row(move |idx, row_view| {
        let Some(item) = rows_for_menu.get(idx) else {
            return row_view;
        };
        let name = item.name.to_string();
        let menu_rows = Rc::clone(&rows_for_menu);
        row_view
            .context_menu(move || {
                menu_rows
                    .get(idx)
                    .map_or_else(meridian_toolkit::empty, row_context_menu)
            })
            .accessible_name(name)
    });

    if is_tree {
        tbl = tbl.tree(move |idx| {
            let Some(item) = rows_for_tree.get(idx) else {
                return TreeRow::leaf(0);
            };
            let depth = item.depth.min(MAX_TREE_DEPTH);
            match item.expanded {
                Some(open) => {
                    TreeRow::branch(depth, open, Message::ProcessToggleExpand(item.key.clone()))
                }
                None => TreeRow::leaf(depth),
            }
        });
    }

    tbl.key(props.arrangement)
        .expand()
        .on_hover(Message::ProcessTableHovered)
        .into()
}

fn name_cell(item: &ProcessRow) -> View<Message> {
    let name_text = if item.stopped {
        format!("{} ({})", item.name, tr!("process-stopped"))
    } else {
        item.name.to_string()
    };
    let text = column![
        label(name_text)
            .font(Font::BODY)
            .ellipsize()
            .align(Align::Start, Align::Center),
        label(item.subtitle.to_string())
            .font(Font::SMALL)
            .opacity(DIM)
            .ellipsize()
            .align(Align::Start, Align::Center),
    ]
    .spacing(1.0)
    .expand_width()
    .align(Align::Fill, Align::Center);

    row![app_icon(item.icon.as_deref(), 22.0), text]
        .spacing(8.0)
        .align(Align::Fill, Align::Center)
        .into()
}

pub(crate) fn process_pause_item(item: &ProcessRow) -> MenuItem<Message> {
    let pids = item.pids.clone();
    let name = item.name.to_string();
    if item.stopped {
        MenuItem::new(
            tr!("action-continue"),
            Message::SendSignalImmediate {
                pids,
                name,
                signal: libc::SIGCONT,
            },
        )
    } else {
        MenuItem::new(
            tr!("action-stop"),
            Message::SendSignalImmediate {
                pids,
                name,
                signal: libc::SIGSTOP,
            },
        )
    }
}

pub(crate) fn process_destructive_items(item: &ProcessRow) -> Vec<MenuItem<Message>> {
    let pids = item.pids.clone();
    let name = item.name.to_string();
    vec![
        MenuItem::new(
            tr!("action-end-process"),
            Message::AskSignalProcess {
                pids: pids.clone(),
                name: name.clone(),
                signal: libc::SIGTERM,
            },
        )
        .destructive(),
        MenuItem::new(
            tr!("action-kill-process"),
            Message::AskSignalProcess {
                pids,
                name,
                signal: libc::SIGKILL,
            },
        )
        .destructive(),
    ]
}

fn row_context_menu(item: &ProcessRow) -> View<Message> {
    let primary = vec![
        MenuItem::new(
            tr!("action-details"),
            Message::OpenProcessDetails(item.key.clone()),
        ),
        process_pause_item(item),
    ];

    let mut copy_section = Vec::new();
    if let Some(pid) = item.pid {
        copy_section.push(MenuItem::new(
            tr!("action-copy-pid"),
            Message::CopyText(pid.to_string(), tr!("toast-pid-copied")),
        ));
    }
    if !item.command.is_empty() {
        copy_section.push(MenuItem::new(
            tr!("action-copy-command"),
            Message::CopyText(item.command.to_string(), tr!("toast-command-copied")),
        ));
    }

    menu([primary, copy_section, process_destructive_items(item)])
}

#[cfg(test)]
mod tests;
