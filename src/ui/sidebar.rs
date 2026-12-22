//! Application sidebar: system pages plus live framed-graph device rows.

use crate::format;
use crate::sampler::{LinkKind, System};
use crate::settings::GraphRange;
use crate::state::{History, Message, PageId};
use crate::tr;
use crate::ui::graph;
use crate::ui::palette::Palette;
use meridian_toolkit::canvas::Color;
use meridian_toolkit::{
    Align, Density, Font, Insets, Paint, Spring, View, WidgetInput, WidgetLayout, WidgetLook,
    WidgetMotion, column, empty, label, memo, row, sidebar, sidebar_item, sidebar_title,
    style::{DIM, Scheme},
};
use std::cell::RefCell;
use std::rc::Rc;

enum SidebarMemo {
    Closed,
    Open {
        sample_gen: u64,
        active: PageId,
        range: GraphRange,
        interval_secs: u32,
        systemd_available: bool,
        binary_units: bool,
        scheme: Scheme,
        density: Density,
        system: Rc<System>,
        history: Rc<RefCell<History>>,
    },
}

impl PartialEq for SidebarMemo {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Closed, Self::Closed) => true,
            (
                Self::Open {
                    sample_gen: a_gen,
                    active: a_active,
                    range: a_range,
                    interval_secs: a_int,
                    systemd_available: a_sysd,
                    binary_units: a_bin,
                    scheme: a_scheme,
                    density: a_density,
                    ..
                },
                Self::Open {
                    sample_gen: b_gen,
                    active: b_active,
                    range: b_range,
                    interval_secs: b_int,
                    systemd_available: b_sysd,
                    binary_units: b_bin,
                    scheme: b_scheme,
                    density: b_density,
                    ..
                },
            ) => {
                a_gen == b_gen
                    && a_active == b_active
                    && a_range == b_range
                    && a_int == b_int
                    && a_sysd == b_sysd
                    && a_bin == b_bin
                    && a_scheme == b_scheme
                    && a_density == b_density
            }
            _ => false,
        }
    }
}

pub struct SidebarProps<'a> {
    pub open: bool,
    pub sample_gen: u64,
    pub system: &'a Rc<System>,
    pub history: &'a Rc<RefCell<History>>,
    pub active: &'a PageId,
    pub range: GraphRange,
    pub interval_secs: u32,
    pub systemd_available: bool,
    pub binary_units: bool,
    pub scheme: Scheme,
    pub density: Density,
}

pub fn view(props: SidebarProps<'_>) -> View<Message> {
    let key = if props.open {
        SidebarMemo::Open {
            sample_gen: props.sample_gen,
            active: props.active.clone(),
            range: props.range,
            interval_secs: props.interval_secs,
            systemd_available: props.systemd_available,
            binary_units: props.binary_units,
            scheme: props.scheme,
            density: props.density,
            system: Rc::clone(props.system),
            history: Rc::clone(props.history),
        }
    } else {
        SidebarMemo::Closed
    };
    memo(key, build_memo)
}

fn build_memo(key: &SidebarMemo) -> View<Message> {
    match key {
        SidebarMemo::Closed => empty(),
        SidebarMemo::Open {
            active,
            range,
            interval_secs,
            systemd_available,
            scheme,
            system,
            history,
            ..
        } => {
            let palette = Palette::for_scheme(*scheme);
            let history = history.borrow();
            build_sidebar(
                system,
                &history,
                active,
                *range,
                *interval_secs,
                *systemd_available,
                &palette,
            )
        }
    }
}

fn build_sidebar(
    system: &System,
    history: &History,
    active: &PageId,
    range: GraphRange,
    interval_secs: u32,
    systemd_available: bool,
    palette: &Palette,
) -> View<Message> {
    let slots = history.slots(range, interval_secs);
    let mut system_items: Vec<View<Message>> = vec![sidebar_item(
        "view-list-symbolic",
        tr!("page-processes"),
        *active == PageId::Processes,
        Message::SelectPage(PageId::Processes),
    )];
    if systemd_available {
        system_items.push(sidebar_item(
            "system-run-symbolic",
            tr!("page-services"),
            *active == PageId::Services,
            Message::SelectPage(PageId::Services),
        ));
    }
    system_items.push(sidebar_item(
        "media-playback-start-symbolic",
        tr!("page-startup"),
        *active == PageId::Startup,
        Message::SelectPage(PageId::Startup),
    ));

    let mut items: Vec<View<Message>> = Vec::new();

    // CPU
    let cpu_points = history.cpu.recent(slots);
    let cpu_model = system
        .cpu_model
        .as_deref()
        .map(short_model)
        .unwrap_or_default();
    let cpu_live = format::percent(system.cpu, 0);
    items.push(device_row(
        tr!("device-cpu"),
        cpu_model,
        cpu_live,
        graph::sparkline(cpu_points, None, 100.0, slots, palette.cpu, None),
        palette.cpu,
        *active == PageId::Cpu,
        Message::SelectPage(PageId::Cpu),
    ));

    // Memory
    let mem_points = history.memory.recent(slots);
    let mem_pct = format::share(system.memory.used, system.memory.total);
    let mem_sub = format::used_of(system.memory.used, system.memory.total);
    let mem_live = format::percent(mem_pct, 0);
    items.push(device_row(
        tr!("device-memory"),
        mem_sub,
        mem_live,
        graph::sparkline(mem_points, None, 100.0, slots, palette.memory, None),
        palette.memory,
        *active == PageId::Memory,
        Message::SelectPage(PageId::Memory),
    ));

    // Disks
    for disk in &system.disks {
        let read_pts = history
            .disk_read
            .get(&disk.name)
            .map(|s| s.recent(slots))
            .unwrap_or_default();
        let write_pts = history
            .disk_write
            .get(&disk.name)
            .map(|s| s.recent(slots))
            .unwrap_or_default();
        let ceiling = graph::rate_ceiling(&[read_pts, write_pts], 1_048_576.0);
        let subtitle = disk
            .model
            .as_deref()
            .map(short_model)
            .unwrap_or_else(|| format::size(disk.size));
        let live = format::percent(disk.active, 0);
        let page = PageId::Disk(disk.name.clone());
        items.push(device_row(
            disk.name.to_string(),
            subtitle,
            live,
            graph::sparkline(
                read_pts,
                Some(write_pts),
                ceiling,
                slots,
                palette.disk_read,
                Some(palette.disk_write),
            ),
            palette.disk_read,
            *active == page,
            Message::SelectPage(page),
        ));
    }

    // Network interfaces
    for link in &system.links {
        let down_pts = history
            .net_down
            .get(&link.name)
            .map(|s| s.recent(slots))
            .unwrap_or_default();
        let up_pts = history
            .net_up
            .get(&link.name)
            .map(|s| s.recent(slots))
            .unwrap_or_default();
        let ceiling = graph::rate_ceiling(&[down_pts, up_pts], 131_072.0);
        let kind = match link.kind {
            LinkKind::Wireless => tr!("link-wifi"),
            LinkKind::Ethernet => tr!("link-ethernet"),
            LinkKind::Virtual => tr!("link-network"),
        };
        let live = format!(
            "↓ {}  ↑ {}",
            format::rate(link.received),
            format::rate(link.sent)
        );
        let page = PageId::Network(link.name.clone());
        items.push(device_row(
            kind,
            link.name.to_string(),
            live,
            graph::sparkline(
                down_pts,
                Some(up_pts),
                ceiling,
                slots,
                palette.net_down,
                Some(palette.net_up),
            ),
            palette.net_down,
            *active == page,
            Message::SelectPage(page),
        ));
    }

    // GPUs
    for gpu in &system.gpus {
        let usage_pts = history
            .gpu_usage
            .get(&gpu.slot)
            .map(|s| s.recent(slots))
            .unwrap_or_default();
        let model = gpu
            .name
            .as_deref()
            .map(short_model)
            .unwrap_or_else(|| gpu.slot.to_string());
        let live = if gpu.asleep {
            tr!("gpu-asleep")
        } else if let Some(usage) = gpu.usage {
            format::percent(usage, 0)
        } else if let Some(temp) = gpu.temperature {
            format::temperature(temp)
        } else {
            "—".to_owned()
        };
        let page = PageId::Gpu(gpu.slot.clone());
        items.push(device_row(
            tr!("device-gpu"),
            model,
            live,
            graph::sparkline(usage_pts, None, 100.0, slots, palette.gpu, None),
            palette.gpu,
            *active == page,
            Message::SelectPage(page),
        ));
    }

    sidebar([
        (sidebar_title(tr!("nav-system")), system_items),
        (sidebar_title(tr!("nav-performance")), items),
    ])
    .into()
}

fn device_row(
    title: String,
    subtitle: String,
    live: String,
    sparkline: View<Message>,
    accent: Color,
    selected: bool,
    on_select: Message,
) -> View<Message> {
    let text = column![
        label(title)
            .font(Font::HEADING)
            .ellipsize()
            .align(Align::Start, Align::Center),
        label(subtitle)
            .font(Font::SMALL)
            .opacity(DIM)
            .ellipsize()
            .align(Align::Start, Align::Center),
        label(live)
            .font(Font::SMALL.tabular())
            .opacity(0.85)
            .ellipsize()
            .align(Align::Start, Align::Center),
    ]
    .spacing(2.0)
    .expand_width()
    .align(Align::Fill, Align::Center);

    let bg = if selected {
        Paint::Color(accent).opacity(0.16)
    } else {
        Paint::Color([0.0, 0.0, 0.0, 0.0])
    };
    let hover = if selected {
        Paint::Color(accent).opacity(0.20)
    } else {
        Paint::Foreground(0.06)
    };

    row![sparkline, text]
        .spacing(10.0)
        .padding(Insets::xy(8.0, 6.0))
        .align(Align::Fill, Align::Center)
        .background(bg)
        .hover_background(hover)
        .pressed_background(Paint::Foreground(0.12))
        .color_transition(Spring::QUICK)
        .radius(10.0)
        .on_press(on_select)
        .into()
}

fn short_model(model: &str) -> String {
    let mut out = String::with_capacity(model.len());
    let mut need_space = false;
    let mut rest = model;
    while !rest.is_empty() {
        let trimmed = rest.trim_start();
        if trimmed.len() != rest.len() && !out.is_empty() {
            need_space = true;
        }
        rest = trimmed;
        if rest.is_empty() {
            break;
        }
        if let Some(after) = rest
            .strip_prefix("(R)")
            .or_else(|| rest.strip_prefix("(TM)"))
            .or_else(|| rest.strip_prefix("Processor"))
        {
            rest = after;
            continue;
        }
        if need_space {
            out.push(' ');
            need_space = false;
        }
        let next = rest.chars().next().expect("non-empty slice");
        out.push(next);
        rest = &rest[next.len_utf8()..];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_model_strips_trademarks_and_collapses_whitespace() {
        assert_eq!(
            short_model("Intel(R) Core(TM) i7-12700K Processor"),
            "Intel Core i7-12700K"
        );
        assert_eq!(
            short_model("  AMD   Ryzen(TM)  7  Processor  "),
            "AMD Ryzen 7"
        );
    }

    #[test]
    fn sidebar_memo_invalidates_when_density_changes() {
        let system = Rc::new(System::default());
        let history = Rc::new(RefCell::new(History::default()));
        let make = |density| SidebarMemo::Open {
            sample_gen: 1,
            active: PageId::Processes,
            range: GraphRange::OneMinute,
            interval_secs: 1,
            systemd_available: true,
            binary_units: false,
            scheme: Scheme::Dark,
            density,
            system: Rc::clone(&system),
            history: Rc::clone(&history),
        };
        assert!(make(Density::Default) == make(Density::Default));
        assert!(make(Density::Default) != make(Density::Compact));
        assert!(make(Density::Default) != make(Density::Comfortable));
    }
}
