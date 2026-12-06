//! Processes page: sortable table with Apps/Tree/All modes, heat-tinted numeric
//! cells, two-line live totals in headers, hover-freeze, and per-row context menus.

use crate::format;
use crate::sampler::System;
use crate::settings::ProcessArrangement;
use crate::state::{Message, ProcessRow, ProcessRowKey};
use crate::ui::widgets::{app_icon, heat_cell};
use gettextrs::gettext;
use meridian_toolkit::{
    Align, Font, Insets, MenuItem, Page, Sorted, TableColumn, TreeRow, View, WidgetAccess,
    WidgetInput, WidgetLayout, WidgetLook, button, column, empty_state, icon_button, label, menu,
    row, search_bar, search_entry,
    style::{DIM, Style},
    table, view_switcher,
};
use std::rc::Rc;

pub struct ProcessesProps<'a> {
    pub rows: &'a [ProcessRow],
    pub system: &'a System,
    pub arrangement: ProcessArrangement,
    pub search_open: bool,
    pub search_query: &'a str,
    pub sort: Sorted,
    pub selected: Option<&'a ProcessRowKey>,
    pub content_width: f32,
    pub narrow: bool,
    pub style: &'a Style,
}

pub fn page(props: ProcessesProps<'_>) -> Page<Message> {
    let arr_index = match props.arrangement {
        ProcessArrangement::Apps => 0,
        ProcessArrangement::Tree => 1,
        ProcessArrangement::All => 2,
    };

    let search_btn = icon_button("system-search-symbolic", gettext("Search"))
        .on_press(Message::ToggleProcessSearch);

    let content: View<Message> = if props.rows.is_empty() {
        let title = if props.search_query.trim().is_empty() {
            gettext("No Processes")
        } else {
            gettext("No Matching Processes")
        };
        let desc = if props.search_query.trim().is_empty() {
            gettext("Waiting for system readings")
        } else {
            gettext("Try a different name, command, or PID")
        };
        empty_state("system-search-symbolic", title)
            .description(desc)
            .into()
    } else {
        build_table(&props)
    };

    let mut page = Page::new(content)
        .key("processes")
        .title(gettext("Processes"))
        .action(search_btn);

    let mut pinned_items: Vec<View<Message>> = Vec::new();
    if props.narrow {
        let switcher = view_switcher(
            [gettext("Apps"), gettext("Tree"), gettext("All")],
            arr_index,
            |picked| match picked {
                1 => Message::SetArrangement(ProcessArrangement::Tree),
                2 => Message::SetArrangement(ProcessArrangement::All),
                _ => Message::SetArrangement(ProcessArrangement::Apps),
            },
        );
        pinned_items.push(
            switcher
                .align(Align::Center, Align::Center)
                .margin(Insets::xy(12.0, 4.0)),
        );
    } else {
        for (idx, (name, arr)) in [
            (gettext("Apps"), ProcessArrangement::Apps),
            (gettext("Tree"), ProcessArrangement::Tree),
            (gettext("All"), ProcessArrangement::All),
        ]
        .into_iter()
        .enumerate()
        {
            let btn = button(name).small().on_press(Message::SetArrangement(arr));
            let view: View<Message> = if idx == arr_index {
                btn.into()
            } else {
                btn.flat().into()
            };
            page = page.leading(view);
        }
    }

    if props.search_open {
        let field = search_entry(
            props.search_query,
            gettext("Filter by name, command, user, or PID…"),
            Message::ProcessSearchChanged,
        )
        .autofocus();
        pinned_items.push(search_bar(true, field));
    }

    if !pinned_items.is_empty() {
        page = page.pinned(Some(column(pinned_items).into()));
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

fn build_table(props: &ProcessesProps<'_>) -> View<Message> {
    let mem_total = props.system.memory.total.max(1);
    let has_gpu = !props.system.gpus.is_empty();
    let show_disk = props.content_width >= 600.0;
    let show_gpu = has_gpu && props.content_width >= 680.0;
    let show_pid = props.content_width >= 760.0;

    let cpu_total = format::percent(props.system.cpu, 1);
    let mem_total_str = format::percent(format::share(props.system.memory.used, mem_total), 0);
    let disk_total = format::rate(props.system.read + props.system.written);

    #[derive(Clone, Copy)]
    enum Col {
        Name,
        Cpu,
        Memory,
        Disk,
        Gpu,
        Pid,
    }

    let mut col_kinds = vec![Col::Name, Col::Cpu, Col::Memory];
    let mut columns = vec![
        TableColumn::new(gettext("Name")).fill(),
        TableColumn::new(gettext("CPU"))
            .width(84.0)
            .align(Align::End)
            .sort_desc_first()
            .full_bleed()
            .header(header_with_total(cpu_total, gettext("CPU"))),
        TableColumn::new(gettext("Memory"))
            .width(96.0)
            .align(Align::End)
            .sort_desc_first()
            .full_bleed()
            .header(header_with_total(mem_total_str, gettext("Memory"))),
    ];

    if show_disk {
        col_kinds.push(Col::Disk);
        columns.push(
            TableColumn::new(gettext("Disk"))
                .width(96.0)
                .align(Align::End)
                .sort_desc_first()
                .full_bleed()
                .header(header_with_total(disk_total, gettext("Disk"))),
        );
    }
    if show_gpu {
        let gpu_top = props
            .system
            .gpus
            .iter()
            .filter_map(|g| g.usage)
            .fold(0.0_f64, f64::max);
        col_kinds.push(Col::Gpu);
        columns.push(
            TableColumn::new(gettext("GPU"))
                .width(72.0)
                .align(Align::End)
                .sort_desc_first()
                .full_bleed()
                .header(header_with_total(
                    format::percent(gpu_top, 0),
                    gettext("GPU"),
                )),
        );
    }
    if show_pid {
        col_kinds.push(Col::Pid);
        columns.push(
            TableColumn::new(gettext("PID"))
                .width(70.0)
                .align(Align::End),
        );
    }

    let rows: Rc<[ProcessRow]> = Rc::from(props.rows.to_vec());
    let selected_index = props
        .selected
        .and_then(|key| rows.iter().position(|r| &r.key == key));
    let style = *props.style;
    let is_tree = props.search_query.trim().is_empty()
        && props.arrangement != ProcessArrangement::All
        && rows.iter().any(|r| r.expanded.is_some());

    let rows_for_cells = Rc::clone(&rows);
    let rows_for_tree = Rc::clone(&rows);
    let rows_for_menu = Rc::clone(&rows);

    let mut tbl = table(columns, rows.len(), move |row_idx, col_idx| {
        let Some(item) = rows_for_cells.get(row_idx) else {
            return label("").into();
        };
        match col_kinds.get(col_idx).copied().unwrap_or(Col::Name) {
            Col::Name => name_cell(item),
            Col::Cpu => heat_cell(format::percent(item.cpu, 1), item.cpu / 100.0, &style),
            Col::Memory => heat_cell(
                format::size(item.memory),
                item.memory as f64 / mem_total as f64,
                &style,
            ),
            Col::Disk => {
                let bytes = item.disk.unwrap_or(0);
                let text = if item.disk.is_none() || bytes == 0 {
                    "—".to_owned()
                } else {
                    format::rate(bytes as f64)
                };
                let share = (bytes as f64 / (50.0 * 1024.0 * 1024.0)).clamp(0.0, 1.0);
                heat_cell(text, share, &style)
            }
            Col::Gpu => {
                let val = item.gpu.unwrap_or(0.0);
                let text = if item.gpu.is_none() || val < 0.05 {
                    "—".to_owned()
                } else {
                    format::percent(val, 0)
                };
                heat_cell(text, val / 100.0, &style)
            }
            Col::Pid => {
                let text = item.pid.map_or_else(|| "—".to_owned(), |p| p.to_string());
                label(text)
                    .font(Font::BODY.tabular())
                    .opacity(DIM)
                    .align(Align::End, Align::Center)
                    .into()
            }
        }
    })
    .row_height(40.0)
    .sorted(Some(props.sort), Message::ProcessSortChanged)
    .selected(move |idx| selected_index == Some(idx))
    .on_press(|idx, _| Message::ProcessRowPressed(idx))
    .on_step(selected_index, |idx, _| Message::ProcessRowStepped(idx))
    .each_row(move |idx, row_view| {
        let Some(item) = rows_for_menu.get(idx).cloned() else {
            return row_view;
        };
        let name = item.name.clone();
        row_view
            .context_menu(move || row_context_menu(&item))
            .accessible_name(name)
    });

    if is_tree {
        tbl = tbl.tree(move |idx| {
            let Some(item) = rows_for_tree.get(idx) else {
                return TreeRow::leaf(0);
            };
            match item.expanded {
                Some(open) => TreeRow::branch(
                    item.depth,
                    open,
                    Message::ProcessToggleExpand(item.key.clone()),
                ),
                None => TreeRow::leaf(item.depth),
            }
        });
    }

    column![
        View::from(tbl)
            .expand()
            .on_hover(Message::ProcessTableHovered)
    ]
    .padding(Insets::x(12.0))
    .into()
}

fn name_cell(item: &ProcessRow) -> View<Message> {
    let name_text = if item.stopped {
        format!("{} ({})", item.name, gettext("Stopped"))
    } else {
        item.name.clone()
    };
    let text = column![
        label(name_text)
            .font(Font::BODY)
            .ellipsize()
            .align(Align::Start, Align::Center),
        label(item.subtitle.clone())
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

fn row_context_menu(item: &ProcessRow) -> View<Message> {
    let pids: Vec<u32> = item.pids.iter().map(|(pid, _)| *pid).collect();
    let name = item.name.clone();

    let mut primary = vec![MenuItem::new(gettext("Details"), Message::OpenDetails)];
    if item.stopped {
        primary.push(MenuItem::new(
            gettext("Continue"),
            Message::SendSignalImmediate {
                pids: pids.clone(),
                name: name.clone(),
                signal: libc::SIGCONT,
            },
        ));
    } else {
        primary.push(MenuItem::new(
            gettext("Stop"),
            Message::SendSignalImmediate {
                pids: pids.clone(),
                name: name.clone(),
                signal: libc::SIGSTOP,
            },
        ));
    }

    let mut copy_section = Vec::new();
    if let Some(pid) = item.pid {
        copy_section.push(MenuItem::new(
            gettext("Copy PID"),
            Message::CopyText(pid.to_string(), gettext("PID copied")),
        ));
    }
    if !item.command.is_empty() {
        copy_section.push(MenuItem::new(
            gettext("Copy Command"),
            Message::CopyText(item.command.clone(), gettext("Command copied")),
        ));
    }

    let destructive = vec![
        MenuItem::new(
            gettext("End Process"),
            Message::AskSignalProcess {
                pids: pids.clone(),
                name: name.clone(),
                signal: libc::SIGTERM,
            },
        )
        .destructive(),
        MenuItem::new(
            gettext("Kill Process"),
            Message::AskSignalProcess {
                pids,
                name,
                signal: libc::SIGKILL,
            },
        )
        .destructive(),
    ];

    menu([primary, copy_section, destructive])
}
