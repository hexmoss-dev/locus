//! GPU-drawn live line and area graphs using `meridian_toolkit::path`.

use meridian_toolkit::canvas::Color;
use meridian_toolkit::{
    Align, Font, Insets, Paint, Path, Segment, Trace, View, WidgetLayout, WidgetLook, column,
    empty, label, overlay, paint, path, row, style::DIM, wrap_box,
};

const LINE_WIDTH: f32 = 1.75;
const SPARK_LINE_WIDTH: f32 = 1.5;
const FILL_ALPHA: f32 = 0.22;
const SPARK_FILL_ALPHA: f32 = 0.24;
const TRACK_ALPHA: f32 = 0.07;

#[derive(Clone)]
pub struct GraphSeries<'a> {
    pub values: &'a [f64],
    pub color: Color,
    pub fill: bool,
}

/// Compact framed sparkline for sidebar device rows (76x50).
pub fn sparkline<M: 'static>(
    primary: &[f64],
    secondary: Option<&[f64]>,
    ceiling: f64,
    slots: usize,
    color: Color,
    secondary_color: Option<Color>,
) -> View<M> {
    let height = 48.0;
    let width = 76.0;
    let mut layers: Vec<Path<M>> = Vec::new();
    if let Some((line, fill)) = trace_series(primary, ceiling, slots, height, SPARK_LINE_WIDTH) {
        layers.push(path(
            fill,
            Trace::Fill(Paint::Color(color).opacity(SPARK_FILL_ALPHA)),
        ));
        layers.push(path(
            line,
            Trace::Line(SPARK_LINE_WIDTH, Paint::Color(color)),
        ));
    }
    if let (Some(sec), Some(sec_color)) = (secondary, secondary_color)
        && let Some((line, _)) = trace_series(sec, ceiling, slots, height, SPARK_LINE_WIDTH)
    {
        layers.push(path(line, Trace::Line(1.25, Paint::Color(sec_color))));
    }
    overlay(layers)
        .min_size(width, height)
        .background(Paint::Color(color).opacity(TRACK_ALPHA))
        .border(1.0, Paint::Color(color).opacity(0.28))
        .radius(8.0)
        .clip()
        .into()
}

/// Framed live chart card for performance pages with horizontal grid lines and top-right scale.
pub fn chart<M: 'static>(
    series: &[GraphSeries<'_>],
    ceiling: f64,
    slots: usize,
    height: f32,
    scale_label: String,
    legend: Vec<(String, Color)>,
) -> View<M> {
    let mut layers: Vec<Path<M>> = Vec::new();
    // Subtle 25%, 50%, 75% horizontal guide lines.
    for frac in [0.25_f32, 0.50, 0.75] {
        layers.push(path(
            vec![Segment::Move(0.0, frac), Segment::Line(1.0, frac)],
            Trace::Line(1.0, Paint::Foreground(0.06)),
        ));
    }
    for entry in series {
        if let Some((line, fill)) = trace_series(entry.values, ceiling, slots, height, LINE_WIDTH) {
            if entry.fill {
                layers.push(path(
                    fill,
                    Trace::Fill(Paint::Color(entry.color).opacity(FILL_ALPHA)),
                ));
            }
            layers.push(path(
                line,
                Trace::Line(LINE_WIDTH, Paint::Color(entry.color)),
            ));
        }
    }

    let canvas = overlay(layers)
        .min_size(0.0, height)
        .background(Paint::Foreground(0.03))
        .border(1.0, Paint::Foreground(0.08))
        .radius(10.0)
        .clip();

    let mut header_items: Vec<View<M>> = Vec::new();
    for (name, color) in legend {
        let dot = empty()
            .min_size(8.0, 8.0)
            .radius(4.0)
            .background(Paint::Color(color))
            .align(Align::Center, Align::Center);
        let item = row![dot, label(name).font(Font::SMALL).opacity(DIM)]
            .spacing(6.0)
            .align(Align::Start, Align::Center);
        header_items.push(item.into());
    }

    let header = row![
        wrap_box(header_items)
            .grid_spacing(12.0, 4.0)
            .expand_width(),
        label(scale_label)
            .font(Font::SMALL.tabular())
            .opacity(DIM)
            .align(Align::End, Align::Start),
    ]
    .spacing(8.0)
    .align(Align::Fill, Align::Start);

    column![header, canvas]
        .spacing(6.0)
        .padding(Insets::all(12.0))
        .background(paint::CARD)
        .border(1.0, Paint::Foreground(0.07))
        .radius(14.0)
        .into()
}

/// Compact per-core or details-pane mini graph card.
pub fn mini_chart<M: 'static>(
    title: String,
    value: String,
    points: &[f64],
    ceiling: f64,
    slots: usize,
    height: f32,
    color: Color,
) -> View<M> {
    let mut layers: Vec<Path<M>> = Vec::new();
    layers.push(path(
        vec![Segment::Move(0.0, 0.5), Segment::Line(1.0, 0.5)],
        Trace::Line(1.0, Paint::Foreground(0.05)),
    ));
    if let Some((line, fill)) = trace_series(points, ceiling, slots, height, SPARK_LINE_WIDTH) {
        layers.push(path(
            fill,
            Trace::Fill(Paint::Color(color).opacity(FILL_ALPHA)),
        ));
        layers.push(path(
            line,
            Trace::Line(SPARK_LINE_WIDTH, Paint::Color(color)),
        ));
    }
    let canvas = overlay(layers)
        .min_size(0.0, height)
        .background(Paint::Color(color).opacity(TRACK_ALPHA))
        .border(1.0, Paint::Color(color).opacity(0.22))
        .radius(8.0)
        .clip();

    let header = row![
        label(title)
            .font(Font::SMALL)
            .opacity(DIM)
            .align(Align::Start, Align::Center)
            .expand_width(),
        label(value).font(Font::SMALL.bold().tabular()),
    ]
    .align(Align::Fill, Align::Center);

    column![header, canvas]
        .spacing(4.0)
        .padding(Insets::all(10.0))
        .background(paint::CARD)
        .border(1.0, Paint::Foreground(0.07))
        .radius(12.0)
        .into()
}

/// Computes a rounded chart ceiling for throughput graphs (rates in bytes/sec).
pub fn rate_ceiling(series: &[&[f64]], minimum: f64) -> f64 {
    let peak = series
        .iter()
        .flat_map(|values| values.iter().copied())
        .fold(0.0_f64, f64::max);
    let target = (peak * 1.15).max(minimum);
    // Round up to a clean 1 / 2 / 5 * 10^k step.
    let exp = target.log10().floor();
    let mag = 10_f64.powf(exp);
    let norm = target / mag;
    let step = if norm <= 1.0 {
        1.0
    } else if norm <= 2.0 {
        2.0
    } else if norm <= 5.0 {
        5.0
    } else {
        10.0
    };
    step * mag
}

fn trace_series(
    values: &[f64],
    ceiling: f64,
    slots: usize,
    height: f32,
    line_width: f32,
) -> Option<(Vec<Segment>, Vec<Segment>)> {
    let count = values.len();
    if count == 0 || ceiling <= 0.0 || height <= 0.0 {
        return None;
    }
    let step = 1.0 / slots.saturating_sub(1).max(1) as f32;
    let room = (height - line_width).max(0.0);
    let at = |index: usize, value: f64| {
        let share = (value / ceiling).clamp(0.0, 1.0) as f32;
        (
            1.0 - (count - 1 - index) as f32 * step,
            (line_width / 2.0 + room * (1.0 - share)) / height,
        )
    };
    let mut line = Vec::with_capacity(count + 1);
    let mut fill = Vec::with_capacity(count + 3);
    for (index, &value) in values.iter().enumerate() {
        let (x, y) = at(index, value);
        if index == 0 {
            line.push(Segment::Move(x, y));
            fill.push(Segment::Move(x, 1.0));
        }
        line.push(Segment::Line(x, y));
        fill.push(Segment::Line(x, y));
    }
    fill.extend([Segment::Line(1.0, 1.0), Segment::Close]);
    Some((line, fill))
}
