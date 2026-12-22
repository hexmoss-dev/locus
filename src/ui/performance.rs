//! Performance pages: CPU, Memory, Disk, Network, and GPU.
//! All layouts adapt from phone to tablet to desktop via `WrapBox` and `Page::scrolled`.

use crate::format;
use crate::gpu::Gpu;
use crate::sampler::{Disk, Link, LinkKind, ProcessSample, System};
use crate::settings::GraphRange;
use crate::state::{History, Message};
use crate::tr;
use crate::ui::graph::{self, GraphSeries};
use crate::ui::palette::Palette;
use crate::ui::widgets::{
    file_systems_section, segment_bar, stat_card, top_processes_section, with_range_controls,
};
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
    let points = history.cpu.recent(slots);
    let subtitle = system
        .cpu_model
        .as_deref()
        .map(str::to_owned)
        .unwrap_or_else(|| tr!("cpu-cores", count = system.cores.len()));

    let main_chart = graph::chart(
        &[GraphSeries {
            values: points,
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
                tr!("perf-utilization"),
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
                    .map(|s| s.recent(slots))
                    .unwrap_or_default();
                graph::mini_chart(
                    format!("{} {}", tr!("perf-core"), idx),
                    format::percent(usage, 0),
                    pts,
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
        page_sections.push(section(tr!("perf-logical-processors")).content(grid));
    }

    // Stat cards
    let mut stats = vec![stat_card(
        tr!("perf-utilization"),
        format::percent(system.cpu, 1),
        false,
    )];
    if let Some(detail) = &system.cpu_detail {
        if let Some(hz) = detail.speed {
            stats.push(stat_card(tr!("perf-speed"), format::speed(hz), false));
        }
        if let Some(temp) = detail.temperature {
            stats.push(stat_card(
                tr!("perf-temperature"),
                format::temperature(temp),
                false,
            ));
        }
        if let Some(load) = detail.load {
            stats.push(stat_card(
                tr!("perf-load-average"),
                format::number(load, 2),
                false,
            ));
        }
        stats.push(stat_card(
            tr!("page-processes"),
            detail.processes.to_string(),
            false,
        ));
        if let Some(threads) = detail.threads {
            stats.push(stat_card(
                tr!("details-tab-threads"),
                threads.to_string(),
                false,
            ));
        }
        if let Some(pressure) = detail.pressure {
            stats.push(stat_card(
                tr!("perf-wait-pressure"),
                format::percent(pressure, 1),
                false,
            ));
        }
        if let Some(up) = detail.uptime {
            stats.push(stat_card(tr!("perf-uptime"), format::uptime(up), false));
        }
    }
    let stats_grid = wrap_box(stats)
        .grid_spacing(10.0, 10.0)
        .item_width(150.0, 340.0);
    page_sections.push(section(tr!("action-details")).content(stats_grid));

    // Top CPU processes
    if !processes.is_empty() {
        let top: Vec<(&ProcessSample, String)> = top_five(
            processes,
            |p| (p.cpu >= 0.1).then_some(p.cpu),
            f64::total_cmp,
        )
        .into_iter()
        .map(|(p, cpu)| (p, format::percent(cpu, 1)))
        .collect();
        if !top.is_empty() {
            page_sections.push(top_processes_section(tr!("perf-top-processes"), &top));
        }
    }

    with_range_controls(
        Page::scrolled(sections(page_sections))
            .key("cpu")
            .title(tr!("device-cpu")),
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
    let ram_pts = history.memory.recent(slots);
    let swap_pts = history.swap.recent(slots);
    let ram_pct = format::share(mem.used, mem.total);

    let mut series = vec![GraphSeries {
        values: ram_pts,
        color: palette.memory,
        fill: true,
    }];
    let mut legend = vec![(
        format!("{} {}", tr!("device-memory"), format::percent(ram_pct, 1)),
        palette.memory,
    )];
    if mem.swap_total > 0 {
        let swap_pct = format::share(mem.swap_used, mem.swap_total);
        series.push(GraphSeries {
            values: swap_pts,
            color: palette.swap,
            fill: false,
        });
        legend.push((
            format!("{} {}", tr!("perf-swap"), format::percent(swap_pct, 1)),
            palette.swap,
        ));
    }

    let main_chart = graph::chart(&series, 100.0, slots, 190.0, "100%".to_owned(), legend);

    let free = mem.total.saturating_sub(mem.used).saturating_sub(mem.cache);
    let composition = segment_bar(
        &[
            (
                format!("{}: {}", tr!("perf-in-use"), format::size(mem.used)),
                mem.used as f64,
                palette.segment_active,
            ),
            (
                format!("{}: {}", tr!("perf-cached"), format::size(mem.cache)),
                mem.cache as f64,
                palette.segment_cached,
            ),
            (
                format!("{}: {}", tr!("perf-free"), format::size(free)),
                0.0,
                [0.5, 0.5, 0.5, 0.4],
            ),
        ],
        mem.total as f64,
    );

    let mut stats = vec![
        stat_card(
            tr!("perf-in-use"),
            format::used_of(mem.used, mem.total),
            false,
        ),
        stat_card(tr!("perf-available"), format::size(mem.available), false),
        stat_card(tr!("perf-cached"), format::size(mem.cache), false),
    ];
    if mem.swap_total > 0 {
        stats.push(stat_card(
            tr!("perf-swap"),
            format::used_of(mem.swap_used, mem.swap_total),
            false,
        ));
    }
    if let Some(detail) = &system.memory_detail {
        if let Some((orig, compr)) = detail.compressed_swap {
            stats.push(stat_card(
                tr!("perf-compressed-swap"),
                format!("{} → {}", format::size(orig), format::size(compr)),
                false,
            ));
        }
        if let Some(pressure) = detail.pressure {
            stats.push(stat_card(
                tr!("perf-memory-pressure"),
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
        section(tr!("perf-composition")).content(composition),
        section(tr!("action-details")).content(stats_grid),
    ];

    if !processes.is_empty() {
        let top: Vec<(&ProcessSample, String)> =
            top_five(processes, |p| (p.memory > 0).then_some(p.memory), Ord::cmp)
                .into_iter()
                .map(|(p, mem)| (p, format::size(mem)))
                .collect();
        if !top.is_empty() {
            page_sections.push(top_processes_section(tr!("perf-top-processes"), &top));
        }
    }

    with_range_controls(
        Page::scrolled(sections(page_sections))
            .key("memory")
            .title(tr!("device-memory")),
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
            empty_state("drive-harddisk-symbolic", tr!("disk-disconnected"))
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
        .map(|s| s.recent(slots))
        .unwrap_or_default();
    let write_pts = history
        .disk_write
        .get(&disk.name)
        .map(|s| s.recent(slots))
        .unwrap_or_default();
    let ceiling = graph::rate_ceiling(&[read_pts, write_pts], 1_048_576.0);

    let main_chart = graph::chart(
        &[
            GraphSeries {
                values: read_pts,
                color: palette.disk_read,
                fill: true,
            },
            GraphSeries {
                values: write_pts,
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
                format!("{}: {}", tr!("disk-read"), format::rate(disk.read)),
                palette.disk_read,
            ),
            (
                format!("{}: {}", tr!("disk-write"), format::rate(disk.written)),
                palette.disk_write,
            ),
        ],
    );

    let mut stats = vec![
        stat_card(tr!("disk-read-speed"), format::rate(disk.read), false),
        stat_card(tr!("disk-write-speed"), format::rate(disk.written), false),
        stat_card(
            tr!("disk-active-time"),
            format::percent(disk.active, 0),
            false,
        ),
        stat_card(tr!("disk-capacity"), format::size(disk.size), false),
        stat_card(
            tr!("disk-type"),
            if disk.rotational {
                tr!("disk-type-hdd")
            } else {
                tr!("disk-type-ssd")
            },
            false,
        ),
    ];
    if let Some(resp) = disk.response {
        stats.push(stat_card(
            tr!("disk-response-time"),
            format::milliseconds(resp),
            false,
        ));
    }
    if let Some(temp) = disk.temperature {
        stats.push(stat_card(
            tr!("perf-temperature"),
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
        section(tr!("action-details")).content(stats_grid),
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
            empty_state("network-offline-symbolic", tr!("net-disconnected"))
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
        .map(|s| s.recent(slots))
        .unwrap_or_default();
    let up_pts = history
        .net_up
        .get(&link.name)
        .map(|s| s.recent(slots))
        .unwrap_or_default();
    let ceiling = graph::rate_ceiling(&[down_pts, up_pts], 131_072.0);

    let main_chart = graph::chart(
        &[
            GraphSeries {
                values: down_pts,
                color: palette.net_down,
                fill: true,
            },
            GraphSeries {
                values: up_pts,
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
                format!("{}: {}", tr!("net-receiving"), format::rate(link.received)),
                palette.net_down,
            ),
            (
                format!("{}: {}", tr!("net-sending"), format::rate(link.sent)),
                palette.net_up,
            ),
        ],
    );

    let mut stats = vec![
        stat_card(tr!("net-receiving"), format::rate(link.received), false),
        stat_card(tr!("net-sending"), format::rate(link.sent), false),
        stat_card(
            tr!("net-total-received"),
            format::size(link.total_received),
            false,
        ),
        stat_card(tr!("net-total-sent"), format::size(link.total_sent), false),
    ];

    if let Some(detail) = &link.detail {
        if let Some(mbps) = detail.speed {
            stats.push(stat_card(
                tr!("net-link-speed"),
                tr!("unit-mbps", value = mbps.to_string()),
                false,
            ));
        }
        if let Some(driver) = &detail.driver {
            stats.push(stat_card(tr!("net-driver"), driver.clone(), true));
        }
        if let Some(mac) = &detail.hardware_address {
            stats.push(stat_card(tr!("net-hardware-address"), mac.clone(), true));
        }
        if !detail.ipv4.is_empty() {
            stats.push(stat_card(tr!("net-ipv4"), detail.ipv4.join(", "), true));
        }
        if !detail.ipv6.is_empty() {
            stats.push(stat_card(tr!("net-ipv6"), detail.ipv6.join(", "), true));
        }
    }

    let stats_grid = wrap_box(stats)
        .grid_spacing(10.0, 10.0)
        .item_width(170.0, 340.0);

    let title = match link.kind {
        LinkKind::Wireless => tr!("link-wifi"),
        LinkKind::Ethernet => tr!("link-ethernet"),
        LinkKind::Virtual => tr!("link-network"),
    };

    with_range_controls(
        Page::scrolled(sections([
            section(link.name.to_string()).content(main_chart),
            section(tr!("action-details")).content(stats_grid),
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
            empty_state("video-display-symbolic", tr!("gpu-unavailable"))
                .description(slot.to_owned()),
        )
        .key(format!("gpu-{slot}"))
        .title(tr!("device-gpu"));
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
        .map(|s| s.recent(slots))
        .unwrap_or_default();
    let vram_pts = history
        .gpu_vram
        .get(&gpu.slot)
        .map(|s| s.recent(slots))
        .unwrap_or_default();

    let mut series = vec![GraphSeries {
        values: usage_pts,
        color: palette.gpu,
        fill: true,
    }];
    let mut legend = vec![(
        format!(
            "{}: {}",
            tr!("perf-utilization"),
            gpu.usage
                .map_or_else(|| "—".to_owned(), |u| format::percent(u, 0))
        ),
        palette.gpu,
    )];
    if let Some((used, total)) = gpu.memory {
        series.push(GraphSeries {
            values: vram_pts,
            color: palette.gpu_vram,
            fill: false,
        });
        legend.push((
            format!("{}: {}", tr!("device-memory"), format::used_of(used, total)),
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
        page_sections.push(section(tr!("gpu-engines")).content(grid));
    }

    let mut stats = Vec::new();
    if let Some((used, total)) = gpu.memory {
        stats.push(stat_card(
            tr!("gpu-video-memory"),
            format::used_of(used, total),
            false,
        ));
    }
    if let Some(temp) = gpu.temperature {
        stats.push(stat_card(
            tr!("perf-temperature"),
            format::temperature(temp),
            false,
        ));
    }
    if let Some(w) = gpu.power {
        stats.push(stat_card(tr!("gpu-power"), format::watts(w), false));
    }
    if let Some(hz) = gpu.clock {
        stats.push(stat_card(tr!("gpu-clock"), format::speed(hz), false));
    }
    if let Some(rpm) = gpu.fan {
        stats.push(stat_card(tr!("gpu-fan"), format::rpm(rpm), false));
    }
    stats.push(stat_card(tr!("gpu-pci-slot"), gpu.slot.to_string(), true));

    let stats_grid = wrap_box(stats)
        .grid_spacing(10.0, 10.0)
        .item_width(160.0, 340.0);
    page_sections.push(section(tr!("action-details")).content(stats_grid));

    if !processes.is_empty() {
        let top: Vec<(&ProcessSample, String)> =
            top_five(processes, |p| p.gpu.filter(|&g| g >= 0.1), f64::total_cmp)
                .into_iter()
                .map(|(p, gpu)| (p, format::percent(gpu, 0)))
                .collect();
        if !top.is_empty() {
            page_sections.push(top_processes_section(tr!("perf-top-processes"), &top));
        }
    }

    with_range_controls(
        Page::scrolled(sections(page_sections))
            .key(format!("gpu-{}", gpu.slot))
            .title(tr!("device-gpu")),
        range,
        narrow,
    )
}

const TOP_PROCESS_LIMIT: usize = 5;

fn top_five<'a, K>(
    processes: &'a [ProcessSample],
    mut key: impl FnMut(&ProcessSample) -> Option<K>,
    cmp: impl Fn(&K, &K) -> std::cmp::Ordering,
) -> Vec<(&'a ProcessSample, K)> {
    let mut best: Vec<(&'a ProcessSample, K)> = Vec::with_capacity(TOP_PROCESS_LIMIT);
    for proc in processes {
        let Some(metric) = key(proc) else {
            continue;
        };
        if best.len() == TOP_PROCESS_LIMIT && cmp(&metric, &best[TOP_PROCESS_LIMIT - 1].1).is_le() {
            continue;
        }
        let pos = best
            .iter()
            .position(|(_, existing)| cmp(&metric, existing).is_gt())
            .unwrap_or(best.len());
        if best.len() == TOP_PROCESS_LIMIT {
            best.pop();
        }
        best.insert(pos, (proc, metric));
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn top_five_matches_descending_sort_without_full_sort() {
        let samples: Vec<ProcessSample> = [0.0, 12.5, 4.0, 88.0, 0.05, 33.2, 19.0, 51.4, 7.2]
            .into_iter()
            .enumerate()
            .map(|(i, cpu)| ProcessSample {
                pid: i as u32 + 1,
                ppid: 1,
                start_time: 10,
                app: None,
                name: Arc::from("proc"),
                command: Arc::from("proc"),
                uid: 1000,
                user: Arc::from("alice"),
                cpu,
                memory: (i as u64 + 1) * 100,
                disk: None,
                gpu: None,
                stopped: false,
            })
            .collect();
        let top = top_five(
            &samples,
            |p| (p.cpu >= 0.1).then_some(p.cpu),
            f64::total_cmp,
        );
        let cpus: Vec<f64> = top.into_iter().map(|(_, cpu)| cpu).collect();
        assert_eq!(cpus, vec![88.0, 51.4, 33.2, 19.0, 12.5]);
    }
}
