//! Shared UI building blocks: stat cards, heat cells, segment bars,
//! time-range switchers, top-process cards, and file-system rows.

use crate::format;
use crate::sampler::{FileSystem, ProcessSample};
use crate::settings::GraphRange;
use crate::state::Message;
use crate::tr;
use crate::ui::palette;
use meridian_toolkit::canvas::Color;
use meridian_toolkit::{
    Align, Font, Insets, Page, Paint, Section, View, WidgetInput, WidgetLayout, WidgetLook, button,
    column, desktop_icon, empty, icon, label, level_bar, list_row, overlay, paint, row, section,
    style::{DIM, Style, control_radius},
    view_switcher, wrap_box,
};

/// A compact HIG stat card with dimmed caption and tabular value (optionally selectable).
pub fn stat_card<M: 'static>(
    title: impl Into<String>,
    value: impl Into<String>,
    selectable: bool,
) -> View<M> {
    let val = label(value.into())
        .font(Font::HEADING.tabular())
        .ellipsize()
        .align(Align::Start, Align::Center);
    let val = if selectable { val.selectable() } else { val };
    column![
        label(title.into())
            .font(Font::SMALL)
            .opacity(DIM)
            .ellipsize()
            .align(Align::Start, Align::Center),
        val,
    ]
    .spacing(4.0)
    .padding(Insets::xy(14.0, 10.0))
    .background(paint::CARD)
    .border(1.0, Paint::Foreground(0.07))
    .radius(12.0)
    .into()
}

/// Full-bleed heat-tinted numeric cell for `TableColumn::full_bleed()`.
pub fn heat_cell<M: 'static>(text: String, share: f64, style: &Style) -> View<M> {
    let inner = label(text)
        .font(Font::BODY.tabular())
        .align(Align::End, Align::Center)
        .margin(Insets::x(8.0));
    let cell = overlay![inner].align(Align::Fill, Align::Fill);
    match palette::heat_paint(share, style) {
        Some(paint) => cell.background(paint).into(),
        None => cell.into(),
    }
}

/// Segmented horizontal composition bar (used for Memory breakdown).
pub fn segment_bar<M: 'static>(segments: &[(String, f64, Color)], total: f64) -> View<M> {
    let height = 10.0;
    let total = total.max(f64::EPSILON);
    let mut bars: Vec<View<M>> = Vec::new();
    let mut legend_items: Vec<View<M>> = Vec::new();
    let mut accumulated = 0.0_f64;

    for (name, value, color) in segments {
        let share = (*value / total).clamp(0.0, 1.0);
        if share > 0.002 {
            // Stack cumulative fills back-to-front or lay out proportional segments.
            accumulated = (accumulated + share).min(1.0);
            bars.push(
                empty()
                    .width_fraction(accumulated as f32)
                    .align(Align::Start, Align::Fill)
                    .background(Paint::Color(*color)),
            );
        }
        let dot = empty()
            .min_size(8.0, 8.0)
            .radius(4.0)
            .background(Paint::Color(*color))
            .align(Align::Center, Align::Center);
        legend_items.push(
            row![dot, label(name.clone()).font(Font::SMALL).opacity(DIM),]
                .spacing(6.0)
                .align(Align::Start, Align::Center)
                .into(),
        );
    }
    // Reverse so earlier (smaller cumulative) segments draw on top of later (wider) ones.
    bars.reverse();

    let track = overlay(bars)
        .min_size(0.0, height)
        .background(Paint::Foreground(palette::SEGMENT_FREE_ALPHA))
        .radius(control_radius(height))
        .clip();

    column![track, wrap_box(legend_items).grid_spacing(12.0, 6.0)]
        .spacing(8.0)
        .padding(Insets::all(12.0))
        .background(paint::CARD)
        .border(1.0, Paint::Foreground(0.07))
        .radius(14.0)
        .into()
}

/// Attaches the 1 min / 2 min / 5 min graph range controls to a performance page.
/// Narrow windows pin a centered view switcher under the toolbar so the header stays unclipped.
pub fn with_range_controls(page: Page<Message>, active: GraphRange, narrow: bool) -> Page<Message> {
    if narrow {
        let index = match active {
            GraphRange::OneMinute => 0,
            GraphRange::TwoMinutes => 1,
            GraphRange::FiveMinutes => 2,
        };
        let switcher = view_switcher(
            [tr!("range-1-min"), tr!("range-2-min"), tr!("range-5-min")],
            index,
            |picked| {
                Message::SetGraphRange(match picked {
                    1 => GraphRange::TwoMinutes,
                    2 => GraphRange::FiveMinutes,
                    _ => GraphRange::OneMinute,
                })
            },
        );
        return page.pinned(
            switcher
                .align(Align::Center, Align::Center)
                .margin(Insets::xy(12.0, 4.0)),
        );
    }
    let [r1, r2, r3] = range_buttons(active);
    page.action(r1).action(r2).action(r3)
}

fn range_buttons(active: GraphRange) -> [View<Message>; 3] {
    let make = |text: String, range: GraphRange| -> View<Message> {
        let btn = button(text).small().on_press(Message::SetGraphRange(range));
        if range == active {
            btn.into()
        } else {
            btn.flat().into()
        }
    };
    [
        make(tr!("range-1-min"), GraphRange::OneMinute),
        make(tr!("range-2-min"), GraphRange::TwoMinutes),
        make(tr!("range-5-min"), GraphRange::FiveMinutes),
    ]
}

/// Renders an app icon by desktop icon name, falling back to a clean symbolic icon.
pub fn app_icon<M: 'static>(icon_name: Option<&str>, size: f32) -> View<M> {
    match icon_name {
        Some(name) if !name.is_empty() => desktop_icon(&meridian_desktop::Icon::of(name), size)
            .align(Align::Center, Align::Center),
        _ => icon("application-x-executable-symbolic", (size * 0.85).max(16.0))
            .opacity(DIM)
            .align(Align::Center, Align::Center)
            .into(),
    }
}

/// Top-N processes card list (clicking a row jumps to Processes and selects it).
pub fn top_processes_section(
    title: String,
    items: &[(&ProcessSample, String)],
) -> Section<Message> {
    let rows: Vec<View<Message>> = items
        .iter()
        .map(|(proc, metric)| {
            let leading = app_icon(proc.app.as_ref().and_then(|a| a.icon.as_deref()), 24.0);
            let name = proc
                .app
                .as_ref()
                .map_or_else(|| proc.name.to_string(), |a| a.name.to_string());
            let subtitle = format!("PID {} · {}", proc.pid, proc.user);
            let value = label(metric.clone())
                .font(Font::BODY.bold().tabular())
                .align(Align::End, Align::Center);
            list_row(name)
                .subtitle(subtitle)
                .prefix(leading)
                .suffix(value)
                .on_press(Message::JumpToPid(proc.pid))
                .into()
        })
        .collect();
    section(title).rows(rows)
}

/// Mounted file systems card list using `LevelBar::warn_at(0.8).danger_at(0.9)`.
pub fn file_systems_section(filesystems: &[FileSystem]) -> Section<Message> {
    let rows: Vec<View<Message>> = filesystems
        .iter()
        .map(|fs| {
            let share = if fs.size > 0 {
                (fs.used as f64 / fs.size as f64).clamp(0.0, 1.0) as f32
            } else {
                0.0
            };
            let bar = level_bar::<Message>(share, 1.0)
                .warn_at(0.80)
                .danger_at(0.90);
            let subtitle = format!(
                "{} · {} · {}",
                fs.source,
                fs.fs_type,
                format::free_of(fs.available, fs.size)
            );
            let pct = label(format::percent(f64::from(share) * 100.0, 0))
                .font(Font::BODY.bold().tabular());
            let body = column![
                row![
                    column![
                        label(fs.mount_point.clone())
                            .font(Font::HEADING)
                            .ellipsize()
                            .align(Align::Start, Align::Center),
                        label(subtitle)
                            .font(Font::SMALL)
                            .opacity(DIM)
                            .ellipsize()
                            .align(Align::Start, Align::Center),
                    ]
                    .spacing(2.0)
                    .expand_width(),
                    pct,
                ]
                .spacing(12.0)
                .align(Align::Fill, Align::Center),
                bar,
            ]
            .spacing(8.0)
            .padding(Insets::xy(14.0, 10.0));
            body.into()
        })
        .collect();
    section(tr!("disk-file-systems")).rows(rows)
}
