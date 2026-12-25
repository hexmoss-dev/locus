use super::*;
use crate::format;

#[test]
fn seed_history_populates_60_seconds_with_expected_demo_hardware() {
    format::set_binary(true);
    let mut sampler = DemoSampler::new();
    let (history, snap) = sampler.seed_history();

    assert_eq!(history.cpu.window(60).len(), 60);
    assert_eq!(history.cores.len(), 8);
    for core_series in &history.cores {
        assert_eq!(core_series.window(60).len(), 60);
    }
    assert_eq!(snap.system.cpu_model.as_deref(), Some("Demo CPU"));
    assert_eq!(snap.system.cores.len(), 8);
    assert!(
        snap.system
            .cores
            .iter()
            .all(|&v| (20.0..=38.0).contains(&v))
    );

    let mem = snap.system.memory;
    assert_eq!(
        format::used_of(mem.used, mem.total),
        "3.9\u{a0}GiB of 16.0\u{a0}GiB"
    );
    assert_eq!(format::size(mem.cache), "3.4\u{a0}GiB");
    let free = mem.total.saturating_sub(mem.used).saturating_sub(mem.cache);
    assert_eq!(format::size(free), "8.7\u{a0}GiB");
    assert_eq!(
        format::used_of(mem.swap_used, mem.swap_total),
        "0 bytes of 7.8\u{a0}GiB"
    );
    assert_eq!(
        snap.system.memory_detail.as_ref().and_then(|d| d.pressure),
        Some(0.2)
    );

    assert_eq!(snap.system.disks.len(), 1);
    assert_eq!(snap.system.disks[0].name.as_ref(), "nvme0n1");
    assert_eq!(snap.system.disks[0].model.as_deref(), Some("NVMe SSD 1 TB"));
    assert_eq!(
        history.disk_read[&Arc::from("nvme0n1")].window(60).len(),
        60
    );

    assert_eq!(snap.system.gpus.len(), 1);
    let gpu = &snap.system.gpus[0];
    assert_eq!(gpu.slot.as_ref(), "0000:00:02.0");
    assert_eq!(gpu.name.as_deref(), Some("Integrated Graphics"));
    let (vram_used, vram_total) = gpu.memory.expect("demo GPU has VRAM");
    assert_eq!(
        format::used_of(vram_used, vram_total),
        "1.8\u{a0}GiB of 8.0\u{a0}GiB"
    );
    assert_eq!(gpu.temperature, Some(46.0));
    assert_eq!(gpu.power, Some(18.0));
    assert_eq!(gpu.clock, Some(1_150_000_000.0));
    assert_eq!(gpu.fan, Some(820));
    assert_eq!(history.gpu_usage[&gpu.slot].window(60).len(), 60);

    let procs = snap.processes.expect("demo seed includes processes");
    assert!(
        procs
            .iter()
            .all(|p| p.user.as_ref() == "alex" && p.app.is_some())
    );
    let app_names: HashSet<&str> = procs
        .iter()
        .filter_map(|p| p.app.as_ref().map(|a| a.name.as_ref()))
        .collect();
    for expected in [
        "Photos", "Music", "Files", "Notes", "Settings", "Editor", "Terminal", "Browser",
    ] {
        assert!(app_names.contains(expected), "missing app {expected}");
    }
}

#[test]
fn startup_entries_are_only_clean_user_apps() {
    let data = startup_data();
    let names: Vec<&str> = data.entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(
        names,
        vec!["Backup Monitor", "Chat", "File Sync", "Weather Sync"]
    );
    assert!(
        data.entries
            .iter()
            .all(|e| e.in_user_folder && !e.in_system_folder)
    );
}
