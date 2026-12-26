use super::*;

const PCI_IDS_EXCERPT: &str = "\
# List of PCI ID's
1002  Advanced Micro Devices, Inc. [AMD/ATI]
\t67df  Ellesmere [Radeon RX 470/480/570/570X/580/580X/590]
\t\t1462 341b  Radeon RX 570 Armor 8G OC
# a comment within a vendor
\t731f  Navi 10 [Radeon RX 5600 OEM/5600 XT / 5700/5700 XT]
1003  ULSI Systems
\t0201  US201
8086  Intel Corporation
\t46a6  Alder Lake-P GT2 [Iris Xe Graphics]
\t0201  Arctic Sound
";

#[test]
fn cards_named_from_pci_ids() {
    assert_eq!(
        pci_name(PCI_IDS_EXCERPT, 0x1002, 0x731f).as_deref(),
        Some("Radeon RX 5600 OEM/5600 XT / 5700/5700 XT")
    );
    assert_eq!(
        pci_name(PCI_IDS_EXCERPT, 0x8086, 0x46a6).as_deref(),
        Some("Iris Xe Graphics")
    );
    // The same device number under another vendor is another device.
    assert_eq!(
        pci_name(PCI_IDS_EXCERPT, 0x8086, 0x0201).as_deref(),
        Some("Arctic Sound")
    );
    assert_eq!(pci_name(PCI_IDS_EXCERPT, 0x1002, 0x0201), None);
}

#[test]
fn a_card_asleep_is_left_asleep() {
    let dir = crate::test_fixtures::TestDir::new("gpu");
    let device = dir.path();
    let hwmon = device.join("hwmon/hwmon3");
    fs::create_dir_all(device.join("power")).unwrap();
    fs::create_dir_all(&hwmon).unwrap();
    for (file, value) in [
        ("power/runtime_status", "active\n"),
        ("gpu_busy_percent", "37\n"),
        ("mem_info_vram_used", "20725760\n"),
        ("mem_info_vram_total", "8589934592\n"),
        ("hwmon/hwmon3/temp1_input", "44500\n"),
    ] {
        fs::write(device.join(file), value).unwrap();
    }
    let card = Card::from_device(
        device,
        Arc::from("0000:2d:00.0"),
        None,
        Some(hwmon.as_path()),
    );
    let mut scratch = String::new();

    let awake = card.read(false, &mut scratch);
    assert_eq!(awake.usage, Some(37.0));
    assert_eq!(awake.memory, Some((20_725_760, 8_589_934_592)));
    assert_eq!(awake.temperature, Some(44.5));

    fs::write(device.join("power/runtime_status"), "suspended\n").unwrap();
    let asleep = card.read(false, &mut scratch);
    assert_eq!(asleep.usage, Some(0.0));
    assert!(asleep.asleep && !awake.asleep);
    assert_eq!((asleep.memory, asleep.temperature), (None, None));
}

#[test]
fn amd_cards_named_by_revision() {
    let ids = "\
# device_id,\trevision_id,\tproduct_name
1.0.0
67DF,\tC7,\tAMD Radeon RX 480 Graphics
67DF,\tEF,\tAMD Radeon RX 570 Series
";
    assert_eq!(
        amdgpu_name(ids, 0x67df, 0xef).as_deref(),
        Some("AMD Radeon RX 570 Series")
    );
    assert_eq!(amdgpu_name(ids, 0x67df, 0xc0), None);
}

#[test]
fn non_pci_platform_gpu_is_detected_and_firmware_framebuffer_is_skipped() {
    let root = std::env::temp_dir().join(format!("locus-gpu-platform-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let drm = root.join("drm");
    let platform_dev = root.join("devices/gpu-msm");
    let fb_dev = root.join("devices/simple-fb");
    let drivers = root.join("drivers");
    fs::create_dir_all(platform_dev.join("of_node")).unwrap();
    fs::create_dir_all(&fb_dev).unwrap();
    fs::create_dir_all(drivers.join("msm")).unwrap();
    fs::create_dir_all(drivers.join("simple-framebuffer")).unwrap();
    fs::create_dir_all(drm.join("card0")).unwrap();
    fs::create_dir_all(drm.join("card1")).unwrap();
    fs::write(
        platform_dev.join("of_node/compatible"),
        b"qcom,adreno-650.0\0qcom,adreno\0",
    )
    .unwrap();
    std::os::unix::fs::symlink(drivers.join("msm"), platform_dev.join("driver")).unwrap();
    std::os::unix::fs::symlink(drivers.join("simple-framebuffer"), fb_dev.join("driver")).unwrap();
    std::os::unix::fs::symlink(&platform_dev, drm.join("card0/device")).unwrap();
    std::os::unix::fs::symlink(&fb_dev, drm.join("card1/device")).unwrap();

    let found = cards_in(&drm);
    let _ = fs::remove_dir_all(&root);

    assert_eq!(found.len(), 1);
    assert_eq!(found[0].slot.as_ref(), "gpu-msm");
    assert_eq!(found[0].name.as_deref(), Some("qcom,adreno-650.0"));
}

#[test]
fn card_caches_vram_total_and_skips_missing_sensors_only_when_awake() {
    let dir = std::env::temp_dir().join(format!("locus-gpu-cache-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let hwmon = dir.join("hwmon/hwmon0");
    fs::create_dir_all(dir.join("power")).unwrap();
    fs::create_dir_all(&hwmon).unwrap();
    fs::write(dir.join("power/runtime_status"), "suspended\n").unwrap();
    fs::write(dir.join("mem_info_vram_used"), "1048576\n").unwrap();
    fs::write(dir.join("mem_info_vram_total"), "4294967296\n").unwrap();

    let card = Card::from_device(&dir, Arc::from("0000:01:00.0"), None, Some(&hwmon));
    let mut scratch = String::new();

    // Suspended reads must never flip sensor availability flags to false.
    let asleep = card.read(true, &mut scratch);
    assert!(asleep.asleep);
    assert!(card.has_busy.load(Ordering::Relaxed));
    assert!(
        card.hwmon
            .as_ref()
            .unwrap()
            .has_temp
            .load(Ordering::Relaxed)
    );

    // First awake read caches vram_total and marks missing sensors absent.
    fs::write(dir.join("power/runtime_status"), "active\n").unwrap();
    let awake = card.read(true, &mut scratch);
    assert_eq!(awake.usage, None);
    assert_eq!(awake.memory, Some((1_048_576, 4_294_967_296)));
    assert!(!card.has_busy.load(Ordering::Relaxed));
    assert!(
        !card
            .hwmon
            .as_ref()
            .unwrap()
            .has_temp
            .load(Ordering::Relaxed)
    );

    // Removing mem_info_vram_total still returns the cached total without re-opening it.
    fs::remove_file(dir.join("mem_info_vram_total")).unwrap();
    let second = card.read(true, &mut scratch);
    assert_eq!(second.memory, Some((1_048_576, 4_294_967_296)));

    let _ = fs::remove_dir_all(&dir);
}
