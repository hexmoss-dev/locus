//! GPU-drawn live line and area graphs using `meridian_toolkit::path`.

use crate::state::SeriesWindow;
use meridian_toolkit::canvas::{Cap, Color, Join};
use meridian_toolkit::{
    Align, Font, Insets, Paint, Segment, Trace, View, Widget, WidgetLayout, WidgetLook, column,
    empty, label, overlay, paint, path, row, style::DIM, wrap_box,
};
use std::hash::Hash;

const LINE_WIDTH: f32 = 1.75;
const SPARK_LINE_WIDTH: f32 = 1.5;
const FILL_ALPHA: f32 = 0.22;
const SPARK_FILL_ALPHA: f32 = 0.24;
const TRACK_ALPHA: f32 = 0.07;

/// Cap at ~1 sample per 2 logical pixels on 76 px sidebar sparklines.
const MAX_SPARKLINE_POINTS: usize = 38;
/// Cap at ~1 sample per 2.5-3.5 logical pixels on 130-240 px mini charts.
const MAX_MINI_CHART_POINTS: usize = 60;
/// Cap at ~1 sample per 3-4 logical pixels on full-width performance charts.
const MAX_CHART_POINTS: usize = 180;

#[derive(Clone, Copy)]
pub struct GraphSeries<'a> {
    pub values: SeriesWindow<'a>,
    pub color: Color,
    pub fill: bool,
}

fn guide_line<M: 'static>(align_y: Align, alpha: f32, key: impl Hash) -> View<M> {
    empty()
        .min_size(0.0, 1.0)
        .align(Align::Fill, align_y)
        .background(Paint::Foreground(alpha))
        .key(key)
}

fn stroke_path<M: 'static>(
    segments: Vec<Segment>,
    width: f32,
    color: Color,
    key: impl Hash,
) -> View<M> {
    path(segments, Trace::Line(width, Paint::Color(color)))
        .cap(Cap::Butt)
        .join(Join::Bevel)
        .key(key)
        .into()
}

fn fill_path<M: 'static>(
    segments: Vec<Segment>,
    color: Color,
    alpha: f32,
    key: impl Hash,
) -> View<M> {
    path(segments, Trace::Fill(Paint::Color(color).opacity(alpha)))
        .key(key)
        .into()
}

/// Compact framed sparkline for sidebar device rows (76x50).
pub fn sparkline<M: 'static>(
    primary: SeriesWindow<'_>,
    secondary: Option<SeriesWindow<'_>>,
    ceiling: f64,
    slots: usize,
    color: Color,
    secondary_color: Option<Color>,
) -> View<M> {
    let height = 48.0;
    let width = 76.0;
    let mut layers: Vec<View<M>> = Vec::with_capacity(3);
    if let Some((line, fill)) = trace_series(
        primary,
        ceiling,
        slots,
        height,
        SPARK_LINE_WIDTH,
        MAX_SPARKLINE_POINTS,
    ) {
        layers.push(fill_path(fill, color, SPARK_FILL_ALPHA, "primary-fill"));
        layers.push(stroke_path(line, SPARK_LINE_WIDTH, color, "primary-line"));
    }
    if let (Some(sec), Some(sec_color)) = (secondary, secondary_color)
        && let Some((line, _)) = trace_series(
            sec,
            ceiling,
            slots,
            height,
            SPARK_LINE_WIDTH,
            MAX_SPARKLINE_POINTS,
        )
    {
        layers.push(stroke_path(line, 1.25, sec_color, "secondary-line"));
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
    let mut layers: Vec<View<M>> = Vec::with_capacity(3 + series.len() * 2);
    for (idx, frac) in [0.25_f32, 0.50, 0.75].into_iter().enumerate() {
        layers.push(guide_line(
            Align::Fraction(frac),
            0.06,
            ("chart-guide", idx),
        ));
    }
    for (idx, entry) in series.iter().enumerate() {
        if let Some((line, fill)) = trace_series(
            entry.values,
            ceiling,
            slots,
            height,
            LINE_WIDTH,
            MAX_CHART_POINTS,
        ) {
            if entry.fill {
                layers.push(fill_path(fill, entry.color, FILL_ALPHA, ("fill", idx)));
            }
            layers.push(stroke_path(line, LINE_WIDTH, entry.color, ("line", idx)));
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
    points: SeriesWindow<'_>,
    ceiling: f64,
    slots: usize,
    height: f32,
    color: Color,
) -> View<M> {
    let mut layers: Vec<View<M>> = Vec::with_capacity(3);
    layers.push(guide_line(Align::Center, 0.05, "guide"));
    if let Some((line, fill)) = trace_series(
        points,
        ceiling,
        slots,
        height,
        SPARK_LINE_WIDTH,
        MAX_MINI_CHART_POINTS,
    ) {
        layers.push(fill_path(fill, color, FILL_ALPHA, "fill"));
        layers.push(stroke_path(line, SPARK_LINE_WIDTH, color, "line"));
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
pub fn rate_ceiling(series: &[SeriesWindow<'_>], minimum: f64) -> f64 {
    let peak = series
        .iter()
        .flat_map(|values| values.iter())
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

fn decimate_points(
    values: SeriesWindow<'_>,
    ceiling: f64,
    slots: usize,
    height: f32,
    line_width: f32,
    max_points: usize,
) -> Vec<(f32, f32)> {
    let count = values.len();
    let step = 1.0 / slots.saturating_sub(1).max(1) as f32;
    let room = (height - line_width).max(0.0);
    let point_at = |index: usize, value: f64| {
        let share = (value / ceiling).clamp(0.0, 1.0) as f32;
        (
            1.0 - (count - 1 - index) as f32 * step,
            (line_width / 2.0 + room * (1.0 - share)) / height,
        )
    };

    let budget = max_points.max(2);
    let interior_budget = (budget - 2).max(1);
    let stride = if count > budget {
        slots.saturating_sub(2).div_ceil(interior_budget).max(1)
    } else {
        1
    };

    let mut points = Vec::with_capacity(count.min(budget));
    if stride <= 1 || count <= budget {
        for (index, value) in values.iter().enumerate() {
            points.push(point_at(index, value));
        }
    } else {
        points.push(point_at(0, values.get(0).unwrap_or(0.0)));
        let interior_end = count - 1;
        let mut start = 1;
        while start < interior_end {
            let end = (start + stride).min(interior_end);
            let mut peak_idx = start;
            let mut peak_val = values.get(start).unwrap_or(0.0);
            for idx in (start + 1)..end {
                let candidate = values.get(idx).unwrap_or(0.0);
                if candidate > peak_val {
                    peak_idx = idx;
                    peak_val = candidate;
                }
            }
            points.push(point_at(peak_idx, peak_val));
            start = end;
        }
        points.push(point_at(count - 1, values.get(count - 1).unwrap_or(0.0)));
    }

    collapse_horizontal_runs(&mut points);
    points
}

fn collapse_horizontal_runs(points: &mut Vec<(f32, f32)>) {
    if points.len() < 3 {
        return;
    }
    let mut write = 1usize;
    for read in 1..points.len() - 1 {
        let prev_y = points[write - 1].1;
        let curr_y = points[read].1;
        let next_y = points[read + 1].1;
        if (curr_y - prev_y).abs() <= 1e-5 && (next_y - curr_y).abs() <= 1e-5 {
            continue;
        }
        points[write] = points[read];
        write += 1;
    }
    points[write] = points[points.len() - 1];
    points.truncate(write + 1);
}

fn trace_series(
    values: SeriesWindow<'_>,
    ceiling: f64,
    slots: usize,
    height: f32,
    line_width: f32,
    max_points: usize,
) -> Option<(Vec<Segment>, Vec<Segment>)> {
    if values.len() < 2 || ceiling <= 0.0 || height <= 0.0 {
        return None;
    }
    let points = decimate_points(values, ceiling, slots, height, line_width, max_points);
    if points.len() < 2 {
        return None;
    }
    let mut line = Vec::with_capacity(points.len());
    let mut fill = Vec::with_capacity(points.len() + 3);
    let (first_x, first_y) = points[0];
    line.push(Segment::Move(first_x, first_y));
    fill.push(Segment::Move(first_x, 1.0));
    fill.push(Segment::Line(first_x, first_y));
    for &(x, y) in &points[1..] {
        line.push(Segment::Line(x, y));
        fill.push(Segment::Line(x, y));
    }
    fill.extend([Segment::Line(1.0, 1.0), Segment::Close]);
    Some((line, fill))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sparkline_decimates_300_samples_and_preserves_peaks() {
        let mut samples = vec![10.0; 300];
        for (i, val) in samples.iter_mut().enumerate() {
            *val = 10.0 + (i % 7) as f64;
        }
        samples[123] = 98.0;
        let (line, fill) = trace_series(
            SeriesWindow::from_slice(&samples),
            100.0,
            300,
            48.0,
            SPARK_LINE_WIDTH,
            MAX_SPARKLINE_POINTS,
        )
        .expect("series with 300 samples traces");
        assert!(
            line.len() <= MAX_SPARKLINE_POINTS,
            "expected <= {MAX_SPARKLINE_POINTS} segments, got {}",
            line.len()
        );
        // Starts with Move followed by strictly Line segments (no duplicate zero-length Move+Line).
        assert!(matches!(line[0], Segment::Move(_, _)));
        assert!(matches!(line[1], Segment::Line(x, _) if x > 0.0));
        // The 98% peak must survive decimation near the top of the chart.
        let min_y = line
            .iter()
            .filter_map(|seg| match *seg {
                Segment::Move(_, y) | Segment::Line(_, y) => Some(y),
                _ => None,
            })
            .fold(f32::INFINITY, f32::min);
        assert!(
            min_y < 0.08,
            "expected peak near top of chart, got y={min_y}"
        );
        assert_eq!(fill.len(), line.len() + 3);
    }

    #[test]
    fn flat_series_collapses_to_two_segments() {
        let flat = vec![0.0; 300];
        let (line, fill) = trace_series(
            SeriesWindow::from_slice(&flat),
            100.0,
            300,
            48.0,
            SPARK_LINE_WIDTH,
            MAX_SPARKLINE_POINTS,
        )
        .expect("flat series traces");
        assert_eq!(line.len(), 2);
        assert_eq!(fill.len(), 5);
    }

    #[test]
    fn single_sample_returns_none_without_degenerate_path() {
        assert!(
            trace_series(
                SeriesWindow::from_slice(&[42.0]),
                100.0,
                60,
                48.0,
                SPARK_LINE_WIDTH,
                MAX_SPARKLINE_POINTS,
            )
            .is_none()
        );
    }
}
