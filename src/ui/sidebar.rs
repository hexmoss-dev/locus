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
    Align, Font, Insets, Paint, Spring, View, WidgetInput, WidgetLayout, WidgetLook, WidgetMotion,
    column, label, row, sidebar, sidebar_item, sidebar_title, style::DIM,
};

pub fn view(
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
    let cpu_points = history.cpu.window(slots);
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
        graph::sparkline(&cpu_points, None, 100.0, slots, palette.cpu, None),
        palette.cpu,
        *active == PageId::Cpu,
        Message::SelectPage(PageId::Cpu),
    ));

    // Memory
    let mem_points = history.memory.window(slots);
    let mem_pct = format::share(system.memory.used, system.memory.total);
    let mem_sub = format::used_of(system.memory.used, system.memory.total);
    let mem_live = format::percent(mem_pct, 0);
    items.push(device_row(
        tr!("device-memory"),
        mem_sub,
        mem_live,
        graph::sparkline(&mem_points, None, 100.0, slots, palette.memory, None),
        palette.memory,
        *active == PageId::Memory,
        Message::SelectPage(PageId::Memory),
    ));

    // Disks
    for disk in &system.disks {
        let read_pts = history
            .disk_read
            .get(&disk.name)
            .map(|s| s.window(slots))
            .unwrap_or_default();
        let write_pts = history
            .disk_write
            .get(&disk.name)
            .map(|s| s.window(slots))
            .unwrap_or_default();
        let ceiling = graph::rate_ceiling(&[&read_pts, &write_pts], 1_048_576.0);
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
                &read_pts,
                Some(&write_pts),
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
            .map(|s| s.window(slots))
            .unwrap_or_default();
        let up_pts = history
            .net_up
            .get(&link.name)
            .map(|s| s.window(slots))
            .unwrap_or_default();
        let ceiling = graph::rate_ceiling(&[&down_pts, &up_pts], 131_072.0);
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
                &down_pts,
                Some(&up_pts),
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
            .map(|s| s.window(slots))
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
            graph::sparkline(&usage_pts, None, 100.0, slots, palette.gpu, None),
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
    model
        .replace("(R)", "")
        .replace("(TM)", "")
        .replace("Processor", "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
