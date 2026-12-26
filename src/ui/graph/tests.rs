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
        true,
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
        true,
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
            true,
        )
        .is_none()
    );
}

#[test]
fn trace_series_without_fill_skips_fill_allocation() {
    let samples = [10.0, 40.0, 25.0, 80.0, 60.0];
    let (line_with, _) = trace_series(
        SeriesWindow::from_slice(&samples),
        100.0,
        60,
        48.0,
        LINE_WIDTH,
        MAX_CHART_POINTS,
        true,
    )
    .expect("with fill");
    let (line_without, fill_without) = trace_series(
        SeriesWindow::from_slice(&samples),
        100.0,
        60,
        48.0,
        LINE_WIDTH,
        MAX_CHART_POINTS,
        false,
    )
    .expect("without fill");
    assert_eq!(fill_without.len(), 0);
    assert_eq!(fill_without.capacity(), 0);
    assert_eq!(line_without.len(), line_with.len());
}
