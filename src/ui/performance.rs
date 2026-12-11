//! Performance pages: CPU, Memory, Disk, Network, and GPU.
//! All layouts adapt from phone to tablet to desktop via `WrapBox` and `Page::scrolled`.

use crate::format;
use crate::gpu::Gpu;
use crate::sampler::{Disk, Link, LinkKind, ProcessSample, System};
use crate::settings::GraphRange;
use crate::state::{History, Message};
use crate::ui::graph::{self, GraphSeries};
use crate::ui::palette::Palette;
use crate::ui::widgets::{
    file_systems_section, segment_bar, stat_card, top_processes_section, with_range_controls,
};
use gettextrs::{gettext, ngettext};
use meridian_toolkit::{Page, Section, View, empty_state, section, sections, wrap_box};

pub struct PerformanceContext<'a> {
    pub system: &'a System,
    pub history: &'a History,
    pub range: GraphRange,
    pub interval_secs: u32,
    pub narrow: bool,
    pub palette: &'a Palette,
}

pub fn cpu_page(ctx: &PerformanceContext<'_>, processes: &[ProcessSample]) -> Page<Message> {
    let system = ctx.system;
    let history = ctx.history;
    let range = ctx.range;
    let interval_secs = ctx.interval_secs;
    let narrow = ctx.narrow;
    let palette = ctx.palette;
    let slots = history.slots(range, interval_secs);
    let points = history.cpu.window(slots);
    let subtitle = system
        .cpu_model
        .as_deref()
        .map(str::to_owned)
        .unwrap_or_else(|| {
            let count = u32::try_from(system.cores.len()).unwrap_or(u32::MAX);
            ngettext("{n} core", "{n} cores", count).replace("{n}", &system.cores.len().to_string())
        });

    let main_chart = graph::chart(
        &[GraphSeries {
            values: &points,
            color: palette.cpu,
            fill: true,
        }],
        100.0,
        slots,
        190.0,
        "100%".to_owned(),
        vec![(
            format!(
                "{} {}",
                gettext("Utilization"),
                format::percent(system.cpu, 1)
            ),
            palette.cpu,
        )],
    );

    let mut page_sections: Vec<Section<Message>> = vec![section(subtitle).content(main_chart)];

    // Per-core responsive grid (adapts from 1 col on phone to 2-4 on tablet to 4-8 on desktop).
    if system.cores.len() > 1 {
        let core_cards: Vec<View<Message>> = system
            .cores
            .iter()
            .enumerate()
            .map(|(idx, &usage)| {
                let pts = history
                    .cores
                    .get(idx)
                    .map(|s| s.window(slots))
                    .unwrap_or_default();
                graph::mini_chart(
                    format!("{} {}", gettext("Core"), idx),
                    format::percent(usage, 0),
                    &pts,
                    100.0,
                    slots,
                    54.0,
                    palette.cpu,
                )
            })
            .collect();
        let grid = wrap_box(core_cards)
            .grid_spacing(10.0, 10.0)
            .item_width(140.0, 240.0);
        page_sections.push(section(gettext("Logical Processors")).content(grid));
    }

    // Stat cards
    let mut stats = vec![stat_card(
        gettext("Utilization"),
        format::percent(system.cpu, 1),
        false,
    )];
    if let Some(detail) = &system.cpu_detail {
        if let Some(hz) = detail.speed {
            stats.push(stat_card(gettext("Speed"), format::speed(hz), false));
        }
        if let Some(temp) = detail.temperature {
            stats.push(stat_card(
                gettext("Temperature"),
                format::temperature(temp),
                false,
            ));
        }
        if let Some(load) = detail.load {
            stats.push(stat_card(
                gettext("Load Average"),
                format::number(load, 2),
                false,
            ));
        }
        stats.push(stat_card(
            gettext("Processes"),
            detail.processes.to_string(),
            false,
        ));
        if let Some(threads) = detail.threads {
            stats.push(stat_card(gettext("Threads"), threads.to_string(), false));
        }
        if let Some(pressure) = detail.pressure {
            stats.push(stat_card(
                gettext("Wait Pressure"),
                format::percent(pressure, 1),
                false,
            ));
        }
        if let Some(up) = detail.uptime {
            stats.push(stat_card(gettext("Uptime"), format::uptime(up), false));
        }
    }
    let stats_grid = wrap_box(stats)
        .grid_spacing(10.0, 10.0)
        .item_width(150.0, 340.0);
    page_sections.push(section(gettext("Details")).content(stats_grid));

    // Top CPU processes
    if !processes.is_empty() {
        let mut sorted: Vec<&ProcessSample> = processes.iter().collect();
        sorted.sort_by(|a, b| b.cpu.total_cmp(&a.cpu));
        let top: Vec<(&ProcessSample, String)> = sorted
            .into_iter()
            .take(5)
            .filter(|p| p.cpu >= 0.1)
            .map(|p| (p, format::percent(p.cpu, 1)))
            .collect();
        if !top.is_empty() {
            page_sections.push(top_processes_section(gettext("Top Processes"), &top));
        }
    }

    with_range_controls(
        Page::scrolled(sections(page_sections))
            .key("cpu")
            .title(gettext("CPU")),
        range,
        narrow,
    )
}

pub fn memory_page(ctx: &PerformanceContext<'_>, processes: &[ProcessSample]) -> Page<Message> {
    let system = ctx.system;
    let history = ctx.history;
    let range = ctx.range;
    let interval_secs = ctx.interval_secs;
    let narrow = ctx.narrow;
    let palette = ctx.palette;
    let mem = &system.memory;
    let slots = history.slots(range, interval_secs);
    let ram_pts = history.memory.window(slots);
    let swap_pts = history.swap.window(slots);
    let ram_pct = format::share(mem.used, mem.total);

    let mut series = vec![GraphSeries {
        values: &ram_pts,
        color: palette.memory,
        fill: true,
    }];
    let mut legend = vec![(
        format!("{} {}", gettext("Memory"), format::percent(ram_pct, 1)),
        palette.memory,
    )];
    if mem.swap_total > 0 {
        let swap_pct = format::share(mem.swap_used, mem.swap_total);
        series.push(GraphSeries {
            values: &swap_pts,
            color: palette.swap,
            fill: false,
        });
        legend.push((
            format!("{} {}", gettext("Swap"), format::percent(swap_pct, 1)),
            palette.swap,
        ));
    }

    let main_chart = graph::chart(&series, 100.0, slots, 190.0, "100%".to_owned(), legend);

    let free = mem.total.saturating_sub(mem.used).saturating_sub(mem.cache);
    let composition = segment_bar(
        &[
            (
                format!("{}: {}", gettext("In Use"), format::size(mem.used)),
                mem.used as f64,
                palette.segment_active,
            ),
            (
                format!("{}: {}", gettext("Cached"), format::size(mem.cache)),
                mem.cache as f64,
                palette.segment_cached,
            ),
            (
                format!("{}: {}", gettext("Free"), format::size(free)),
                0.0,
                [0.5, 0.5, 0.5, 0.4],
            ),
        ],
        mem.total as f64,
    );

    let mut stats = vec![
        stat_card(
            gettext("In Use"),
            format::used_of(mem.used, mem.total),
            false,
        ),
        stat_card(gettext("Available"), format::size(mem.available), false),
        stat_card(gettext("Cached"), format::size(mem.cache), false),
    ];
    if mem.swap_total > 0 {
        stats.push(stat_card(
            gettext("Swap"),
            format::used_of(mem.swap_used, mem.swap_total),
            false,
        ));
    }
    if let Some(detail) = &system.memory_detail {
        if let Some((orig, compr)) = detail.compressed_swap {
            stats.push(stat_card(
                gettext("Compressed Swap"),
                format!("{} → {}", format::size(orig), format::size(compr)),
                false,
            ));
        }
        if let Some(pressure) = detail.pressure {
            stats.push(stat_card(
                gettext("Memory Pressure"),
                format::percent(pressure, 1),
                false,
            ));
        }
    }

    let stats_grid = wrap_box(stats)
        .grid_spacing(10.0, 10.0)
        .item_width(170.0, 340.0);

    let mut page_sections: Vec<Section<Message>> = vec![
        section(format::used_of(mem.used, mem.total)).content(main_chart),
        section(gettext("Composition")).content(composition),
        section(gettext("Details")).content(stats_grid),
    ];

    if !processes.is_empty() {
        let mut sorted: Vec<&ProcessSample> = processes.iter().collect();
        sorted.sort_by_key(|p| std::cmp::Reverse(p.memory));
        let top: Vec<(&ProcessSample, String)> = sorted
            .into_iter()
            .take(5)
            .filter(|p| p.memory > 0)
            .map(|p| (p, format::size(p.memory)))
            .collect();
        if !top.is_empty() {
            page_sections.push(top_processes_section(gettext("Top Processes"), &top));
        }
    }

    with_range_controls(
        Page::scrolled(sections(page_sections))
            .key("memory")
            .title(gettext("Memory")),
        range,
        narrow,
    )
}

pub fn disk_page(ctx: &PerformanceContext<'_>, disk_name: &str) -> Page<Message> {
    let Some(disk) = ctx
        .system
        .disks
        .iter()
        .find(|d| d.name.as_ref() == disk_name)
    else {
        return Page::new(
            empty_state("drive-harddisk-symbolic", gettext("Disk Disconnected"))
                .description(disk_name.to_owned()),
        )
        .key(format!("disk-{disk_name}"))
        .title(disk_name.to_owned());
    };
    disk_page_view(ctx, disk)
}

fn disk_page_view(ctx: &PerformanceContext<'_>, disk: &Disk) -> Page<Message> {
    let system = ctx.system;
    let history = ctx.history;
    let range = ctx.range;
    let interval_secs = ctx.interval_secs;
    let narrow = ctx.narrow;
    let palette = ctx.palette;
    let slots = history.slots(range, interval_secs);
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

    let main_chart = graph::chart(
        &[
            GraphSeries {
                values: &read_pts,
                color: palette.disk_read,
                fill: true,
            },
            GraphSeries {
                values: &write_pts,
                color: palette.disk_write,
                fill: false,
            },
        ],
        ceiling,
        slots,
        190.0,
        format::rate(ceiling),
        vec![
            (
                format!("{}: {}", gettext("Read"), format::rate(disk.read)),
                palette.disk_read,
            ),
            (
                format!("{}: {}", gettext("Write"), format::rate(disk.written)),
                palette.disk_write,
            ),
        ],
    );

    let mut stats = vec![
        stat_card(gettext("Read Speed"), format::rate(disk.read), false),
        stat_card(gettext("Write Speed"), format::rate(disk.written), false),
        stat_card(
            gettext("Active Time"),
            format::percent(disk.active, 0),
            false,
        ),
        stat_card(gettext("Capacity"), format::size(disk.size), false),
        stat_card(
            gettext("Type"),
            if disk.rotational {
                gettext("HDD")
            } else {
                gettext("SSD")
            },
            false,
        ),
    ];
    if let Some(resp) = disk.response {
        stats.push(stat_card(
            gettext("Response Time"),
            format::milliseconds(resp),
            false,
        ));
    }
    if let Some(temp) = disk.temperature {
        stats.push(stat_card(
            gettext("Temperature"),
            format::temperature(temp),
            false,
        ));
    }

    let stats_grid = wrap_box(stats)
        .grid_spacing(10.0, 10.0)
        .item_width(150.0, 340.0);

    let subtitle = disk
        .model
        .as_deref()
        .map(str::to_owned)
        .unwrap_or_else(|| format::size(disk.size));

    let mut page_sections: Vec<Section<Message>> = vec![
        section(subtitle).content(main_chart),
        section(gettext("Details")).content(stats_grid),
    ];

    if let Some(all_fs) = &system.filesystems {
        let matching: Vec<_> = all_fs
            .iter()
            .filter(|fs| fs.disks.iter().any(|d| d == &disk.name))
            .cloned()
            .collect();
        let shown = if matching.is_empty() {
            all_fs.clone()
        } else {
            matching
        };
        if !shown.is_empty() {
            page_sections.push(file_systems_section(&shown));
        }
    }

    with_range_controls(
        Page::scrolled(sections(page_sections))
            .key(format!("disk-{}", disk.name))
            .title(disk.name.to_string()),
        range,
        narrow,
    )
}

pub fn network_page(ctx: &PerformanceContext<'_>, link_name: &str) -> Page<Message> {
    let Some(link) = ctx
        .system
        .links
        .iter()
        .find(|l| l.name.as_ref() == link_name)
    else {
        return Page::new(
            empty_state(
                "network-offline-symbolic",
                gettext("Interface Disconnected"),
            )
            .description(link_name.to_owned()),
        )
        .key(format!("net-{link_name}"))
        .title(link_name.to_owned());
    };
    network_page_view(ctx, link)
}

fn network_page_view(ctx: &PerformanceContext<'_>, link: &Link) -> Page<Message> {
    let history = ctx.history;
    let range = ctx.range;
    let interval_secs = ctx.interval_secs;
    let narrow = ctx.narrow;
    let palette = ctx.palette;
    let slots = history.slots(range, interval_secs);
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

    let main_chart = graph::chart(
        &[
            GraphSeries {
                values: &down_pts,
                color: palette.net_down,
                fill: true,
            },
            GraphSeries {
                values: &up_pts,
                color: palette.net_up,
                fill: false,
            },
        ],
        ceiling,
        slots,
        190.0,
        format::rate(ceiling),
        vec![
            (
                format!("{}: {}", gettext("Receiving"), format::rate(link.received)),
                palette.net_down,
            ),
            (
                format!("{}: {}", gettext("Sending"), format::rate(link.sent)),
                palette.net_up,
            ),
        ],
    );

    let mut stats = vec![
        stat_card(gettext("Receiving"), format::rate(link.received), false),
        stat_card(gettext("Sending"), format::rate(link.sent), false),
        stat_card(
            gettext("Total Received"),
            format::size(link.total_received),
            false,
        ),
        stat_card(gettext("Total Sent"), format::size(link.total_sent), false),
    ];

    if let Some(detail) = &link.detail {
        if let Some(mbps) = detail.speed {
            stats.push(stat_card(
                gettext("Link Speed"),
                gettext("{value} Mb/s").replace("{value}", &mbps.to_string()),
                false,
            ));
        }
        if let Some(driver) = &detail.driver {
            stats.push(stat_card(gettext("Driver"), driver.clone(), true));
        }
        if let Some(mac) = &detail.hardware_address {
            stats.push(stat_card(gettext("Hardware Address"), mac.clone(), true));
        }
        if !detail.ipv4.is_empty() {
            stats.push(stat_card(gettext("IPv4"), detail.ipv4.join(", "), true));
        }
        if !detail.ipv6.is_empty() {
            stats.push(stat_card(gettext("IPv6"), detail.ipv6.join(", "), true));
        }
    }

    let stats_grid = wrap_box(stats)
        .grid_spacing(10.0, 10.0)
        .item_width(170.0, 340.0);

    let title = match link.kind {
        LinkKind::Wireless => gettext("Wi-Fi"),
        LinkKind::Ethernet => gettext("Ethernet"),
        LinkKind::Virtual => gettext("Network"),
    };

    with_range_controls(
        Page::scrolled(sections([
            section(link.name.to_string()).content(main_chart),
            section(gettext("Details")).content(stats_grid),
        ]))
        .key(format!("net-{}", link.name))
        .title(title),
        range,
        narrow,
    )
}

pub fn gpu_page(
    ctx: &PerformanceContext<'_>,
    slot: &str,
    processes: &[ProcessSample],
) -> Page<Message> {
    let Some(gpu) = ctx.system.gpus.iter().find(|g| g.slot.as_ref() == slot) else {
        return Page::new(
            empty_state("video-display-symbolic", gettext("GPU Unavailable"))
                .description(slot.to_owned()),
        )
        .key(format!("gpu-{slot}"))
        .title(gettext("GPU"));
    };
    gpu_page_view(ctx, gpu, processes)
}

fn gpu_page_view(
    ctx: &PerformanceContext<'_>,
    gpu: &Gpu,
    processes: &[ProcessSample],
) -> Page<Message> {
    let history = ctx.history;
    let range = ctx.range;
    let interval_secs = ctx.interval_secs;
    let narrow = ctx.narrow;
    let palette = ctx.palette;
    let slots = history.slots(range, interval_secs);
    let usage_pts = history
        .gpu_usage
        .get(&gpu.slot)
        .map(|s| s.window(slots))
        .unwrap_or_default();
    let vram_pts = history
        .gpu_vram
        .get(&gpu.slot)
        .map(|s| s.window(slots))
        .unwrap_or_default();

    let mut series = vec![GraphSeries {
        values: &usage_pts,
        color: palette.gpu,
        fill: true,
    }];
    let mut legend = vec![(
        format!(
            "{}: {}",
            gettext("Utilization"),
            gpu.usage
                .map_or_else(|| "—".to_owned(), |u| format::percent(u, 0))
        ),
        palette.gpu,
    )];
    if let Some((used, total)) = gpu.memory {
        series.push(GraphSeries {
            values: &vram_pts,
            color: palette.gpu_vram,
            fill: false,
        });
        legend.push((
            format!("{}: {}", gettext("Memory"), format::used_of(used, total)),
            palette.gpu_vram,
        ));
    }

    let main_chart = graph::chart(&series, 100.0, slots, 190.0, "100%".to_owned(), legend);

    let subtitle = gpu
        .name
        .as_deref()
        .map(str::to_owned)
        .unwrap_or_else(|| gpu.slot.to_string());

    let mut page_sections: Vec<Section<Message>> = vec![section(subtitle).content(main_chart)];

    if !gpu.engines.is_empty() {
        let engine_cards: Vec<View<Message>> = gpu
            .engines
            .iter()
            .map(|(name, pct)| stat_card(name.clone(), format::percent(*pct, 0), false))
            .collect();
        let grid = wrap_box(engine_cards)
            .grid_spacing(10.0, 10.0)
            .item_width(140.0, 220.0);
        page_sections.push(section(gettext("Engines")).content(grid));
    }

    let mut stats = Vec::new();
    if let Some((used, total)) = gpu.memory {
        stats.push(stat_card(
            gettext("Video Memory"),
            format::used_of(used, total),
            false,
        ));
    }
    if let Some(temp) = gpu.temperature {
        stats.push(stat_card(
            gettext("Temperature"),
            format::temperature(temp),
            false,
        ));
    }
    if let Some(w) = gpu.power {
        stats.push(stat_card(gettext("Power"), format::watts(w), false));
    }
    if let Some(hz) = gpu.clock {
        stats.push(stat_card(gettext("Clock"), format::speed(hz), false));
    }
    if let Some(rpm) = gpu.fan {
        stats.push(stat_card(gettext("Fan"), format::rpm(rpm), false));
    }
    stats.push(stat_card(gettext("PCI Slot"), gpu.slot.to_string(), true));

    let stats_grid = wrap_box(stats)
        .grid_spacing(10.0, 10.0)
        .item_width(160.0, 340.0);
    page_sections.push(section(gettext("Details")).content(stats_grid));

    if !processes.is_empty() {
        let mut sorted: Vec<&ProcessSample> =
            processes.iter().filter(|p| p.gpu.is_some()).collect();
        sorted.sort_by(|a, b| b.gpu.unwrap_or(0.0).total_cmp(&a.gpu.unwrap_or(0.0)));
        let top: Vec<(&ProcessSample, String)> = sorted
            .into_iter()
            .take(5)
            .filter(|p| p.gpu.unwrap_or(0.0) >= 0.1)
            .map(|p| (p, format::percent(p.gpu.unwrap_or(0.0), 0)))
            .collect();
        if !top.is_empty() {
            page_sections.push(top_processes_section(gettext("Top Processes"), &top));
        }
    }

    with_range_controls(
        Page::scrolled(sections(page_sections))
            .key(format!("gpu-{}", gpu.slot))
            .title(gettext("GPU")),
        range,
        narrow,
    )
}
