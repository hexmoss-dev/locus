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
