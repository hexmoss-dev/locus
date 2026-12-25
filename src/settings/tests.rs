use super::*;
use std::sync::atomic::{AtomicU64, Ordering};

fn temp_settings_path(tag: &str) -> (PathBuf, PathBuf) {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = env::temp_dir().join(format!("locus-settings-{tag}-{}-{n}", std::process::id()));
    (dir.join("settings.conf"), dir)
}

#[test]
fn round_trips_settings() {
    let (path, dir) = temp_settings_path("roundtrip");
    let original = Settings {
        resources_interval: 1,
        processes_interval: 5,
        binary_units: false,
        show_all_processes: false,
        arrangement: ProcessArrangement::Tree,
        graph_range: GraphRange::FiveMinutes,
        window_width: 1200,
        window_height: 820,
        window_maximized: true,
    };
    original.save_to(&path);
    assert_eq!(Settings::load_from(&path), original);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn writer_coalesces_rapid_updates_off_thread() {
    let (path, dir) = temp_settings_path("coalesce");
    let mut writer = SettingsWriter::with_path(Some(path.clone()), Duration::from_millis(40));
    for width in 900..=920 {
        writer.schedule(Settings {
            window_width: width,
            window_height: 700,
            ..Settings::default()
        });
    }
    assert!(
        !path.exists(),
        "debounced schedule should not write synchronously on the caller thread"
    );
    let deadline = Instant::now() + Duration::from_secs(2);
    while !path.exists() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
    assert!(path.exists(), "debounced write should flush after settle");
    assert_eq!(Settings::load_from(&path).window_width, 920);
    drop(writer);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn writer_flushes_pending_geometry_on_drop() {
    let (path, dir) = temp_settings_path("drop-flush");
    let expected = Settings {
        window_width: 1440,
        window_height: 900,
        window_maximized: true,
        ..Settings::default()
    };
    {
        let mut writer = SettingsWriter::with_path(Some(path.clone()), Duration::from_secs(30));
        writer.schedule(expected.clone());
        assert!(!path.exists());
    }
    assert_eq!(Settings::load_from(&path), expected);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn writer_save_writes_promptly_without_debounce() {
    let (path, dir) = temp_settings_path("immediate");
    let mut writer = SettingsWriter::with_path(Some(path.clone()), Duration::from_secs(30));
    let expected = Settings {
        binary_units: false,
        ..Settings::default()
    };
    writer.save(expected.clone());
    let deadline = Instant::now() + Duration::from_secs(2);
    while !path.exists() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
    assert!(
        path.exists(),
        "discrete save should not wait for resize debounce"
    );
    assert_eq!(Settings::load_from(&path), expected);
    drop(writer);
    let _ = fs::remove_dir_all(dir);
}
