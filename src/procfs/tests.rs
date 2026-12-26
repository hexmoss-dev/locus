use super::*;

#[test]
fn graphics_card_clients() {
    let amdgpu = "pos:\t0\nflags:\t02100002\ndrm-driver:\tamdgpu\n\
                  drm-client-id:\t5805\ndrm-pdev:\t0000:2d:00.0\n\
                  drm-memory-vram:\t81756 KiB\ndrm-engine-gfx:\t56860464 ns\n\
                  drm-engine-compute:\t848216 ns\n";
    assert_eq!(
        parse_drm_fdinfo(amdgpu),
        Some(DrmClient {
            pdev: "0000:2d:00.0",
            id: 5805,
            engines: vec![("gfx", 56_860_464, 1), ("compute", 848_216, 1)],
        })
    );
    // i915 counts the time of all engines of a kind, and says how many there are.
    let i915 = "drm-driver:\ti915\ndrm-pdev:\t0000:00:02.0\ndrm-client-id:\t7\n\
                drm-engine-video:\t4000 ns\ndrm-engine-capacity-video:\t2\n";
    assert_eq!(
        parse_drm_fdinfo(i915).unwrap().engines,
        vec![("video", 4000, 2)]
    );
    assert_eq!(
        parse_drm_fdinfo("pos:\t0\nflags:\t0100002\nmnt_id:\t27\n"),
        None
    );
}

#[test]
fn stat_with_parentheses_and_spaces_in_the_name() {
    let text = "4242 (Web Content (x)) S 1 4242 4242 0 -1 4194560 100 0 0 0 \
                250 50 0 0 20 0 30 0 987654 123 456";
    let stat = parse_stat(text).unwrap();
    assert_eq!(stat.comm, "Web Content (x)");
    assert_eq!(stat.state, 'S');
    assert_eq!(stat.ppid, 1);
    assert!(!stat.kernel_thread);
    assert_eq!(stat.ticks, 300);
    assert_eq!(stat.start_time, 987_654);
}

#[test]
fn apps_by_the_units_desktops_start_them_in() {
    let scope = "0::/user.slice/user-1000.slice/user@1000.service/app.slice/\
                 app-launcher-org.example.TextEditor-4242.scope\n";
    assert_eq!(
        cgroup_app_ids(scope),
        ["launcher-org.example.TextEditor", "org.example.TextEditor"]
    );
    let flatpak = "0::/user.slice/app-flatpak-org.mozilla.firefox-1234.scope\n";
    assert_eq!(cgroup_app_ids(flatpak)[1], "org.mozilla.firefox");
    let escaped = "0::/app.slice/app-org.example.Two\\x2dWords@autostart.service\n";
    assert_eq!(cgroup_app_ids(escaped), ["org.example.Two-Words"]);
    let activated = "0::/app.slice/dbus-:1.2-org.example.Files@0.service\n";
    assert_eq!(cgroup_app_ids(activated), ["org.example.Files"]);
    let pid_seq_scope = "0::/user.slice/user-1000.slice/user@1000.service/app.slice/\
                         app-launcher-org.example.App-12345-1.scope\n";
    assert!(
        cgroup_app_ids(pid_seq_scope)
            .iter()
            .any(|id| id == "org.example.App"),
        "got {:?}",
        cgroup_app_ids(pid_seq_scope)
    );
    let escaped_pid_seq = "0::/user.slice/user-1000.slice/user@1000.service/app.slice/\
                           app-launcher-org.example.Two\\x2dWords-12345-2.scope\n";
    assert!(
        cgroup_app_ids(escaped_pid_seq)
            .iter()
            .any(|id| id == "org.example.Two-Words"),
        "got {:?}",
        cgroup_app_ids(escaped_pid_seq)
    );
    let uuid_scope = "0::/user.slice/user-1000.slice/user@1000.service/app.slice/\
                      app-launcher-org.example.App-550e8400-e29b-41d4-a716-446655440000.scope\n";
    assert!(
        cgroup_app_ids(uuid_scope)
            .iter()
            .any(|id| id == "org.example.App"),
        "got {:?}",
        cgroup_app_ids(uuid_scope)
    );
    assert_eq!(
        cgroup_app_ids("0::/system.slice/sshd.service\n"),
        Vec::<String>::new()
    );
    assert_eq!(
        cgroup_app_ids("0::/user.slice/user-1000.slice/session-2.scope\n"),
        Vec::<String>::new()
    );
    assert!(is_system_cgroup("0::/init.scope\n"));
    assert!(is_system_cgroup("0::/system.slice/sshd.service\n"));
    assert!(!is_system_cgroup(
        "0::/user.slice/user-1000.slice/session-2.scope\n"
    ));
    assert!(!is_system_cgroup("0::/.lxc\n"));
}

#[test]
fn desktop_file_from_launch_env() {
    let environ = b"HOME=/home/me\0GIO_LAUNCHED_DESKTOP_FILE=/usr/share/applications/foot.desktop\0GIO_LAUNCHED_DESKTOP_FILE_PID=12\0";
    assert_eq!(
        launched_desktop_file(environ),
        Some("/usr/share/applications/foot.desktop")
    );
    assert_eq!(launched_desktop_file(b"HOME=/home/me\0"), None);
}

#[test]
fn kernel_threads_are_flagged() {
    let text = "2 (kthreadd) S 0 0 0 0 -1 2129984 0 0 0 0 0 1 0 0 20 0 1 0 1 0 0";
    assert!(parse_stat(text).unwrap().kernel_thread);
}

#[test]
fn truncated_stat_is_refused() {
    assert_eq!(parse_stat("12 (sh) S 1 12"), None);
}

#[test]
fn statm_resident_and_shared() {
    assert_eq!(parse_statm("5000 1200 300 10 0 800 0\n"), Some((1200, 300)));
}

#[test]
fn io_counts_storage_bytes() {
    let text = "rchar: 99\nwchar: 98\nsyscr: 1\nsyscw: 1\nread_bytes: 4096\n\
                write_bytes: 8192\ncancelled_write_bytes: 0\n";
    assert_eq!(parse_io(text), Some((4096, 8192)));
}

#[test]
fn real_uid_from_status() {
    let text = "Name:\tsu\nUmask:\t0022\nUid:\t1000\t0\t0\t0\nGid:\t1000\t1000\t1000\t1000\n";
    assert_eq!(parse_status_uid(text), Some(1000));
}

#[test]
fn name_from_the_command_line_when_comm_is_cut_short() {
    let cmdline = b"/usr/libexec/example-software-service\0--flag\0";
    assert_eq!(
        display_name("example-softwar", cmdline),
        "example-software-service"
    );
}

#[test]
fn name_of_a_retitled_process() {
    let cmdline = b"/opt/chromium/chrome --type=renderer --lang=en-US\0";
    assert_eq!(display_name("chrome", cmdline), "chrome");
}

#[test]
fn name_of_a_process_that_reports_its_state() {
    let cmdline = b"systemd-userwork: waiting...\0";
    assert_eq!(display_name("systemd-userwor", cmdline), "systemd-userwork");
}

#[test]
fn name_of_a_script_is_its_comm() {
    let cmdline = b"/usr/bin/python3\0/usr/bin/backup.py\0";
    assert_eq!(display_name("backup.py", cmdline), "backup.py");
}

#[test]
fn name_without_a_command_line() {
    assert_eq!(display_name("kworker/0:1", b""), "kworker/0:1");
}

#[test]
fn command_line_joins_arguments() {
    assert_eq!(command_line(b"sleep\x00100\x00"), "sleep 100");
}

#[test]
fn cpu_times_whole_and_per_core() {
    let text = "cpu  100 0 50 800 50 0 0 0 20 0\n\
                cpu0 60 0 20 400 20 0 0 0 10 0\n\
                cpu1 40 0 30 400 30 0 0 0 10 0\n\
                intr 1 2 3\n";
    let times = parse_cpu_times(text);
    assert_eq!(times.len(), 3);
    assert_eq!(
        times[0],
        CpuTimes {
            busy: 150,
            total: 1000
        }
    );
    assert_eq!(
        times[1],
        CpuTimes {
            busy: 80,
            total: 500
        }
    );
}

#[test]
fn usage_between_two_readings() {
    let earlier = CpuTimes {
        busy: 100,
        total: 1000,
    };
    let later = CpuTimes {
        busy: 150,
        total: 1200,
    };
    assert!((later.usage_since(earlier) - 25.0).abs() < 1e-9);
    assert_eq!(earlier.usage_since(earlier), 0.0);
}

#[test]
fn meminfo_counts_available_as_free() {
    let text = "MemTotal:       16000000 kB\nMemFree:         1000000 kB\n\
                MemAvailable:    6000000 kB\nSwapTotal:       8000000 kB\n\
                SwapFree:        7000000 kB\n";
    let memory = parse_meminfo(text);
    assert_eq!(memory.total, 16_000_000 * 1024);
    assert_eq!(memory.used, 10_000_000 * 1024);
    assert_eq!(memory.swap_used, 1_000_000 * 1024);
    assert_eq!(memory.free, 1_000_000 * 1024);
    assert_eq!(memory.cache, 5_000_000 * 1024);
}

#[test]
fn net_dev_counters() {
    let text = "Inter-|   Receive |  Transmit\n face |bytes packets|bytes packets\n\
                \x20   lo: 500 5 0 0 0 0 0 0 500 5 0 0 0 0 0 0\n\
                wlp3s0:1000 10 0 0 0 0 0 0 2000 20 0 0 0 0 0 0\n";
    assert_eq!(
        parse_net_dev(text),
        vec![("lo", 500, 500), ("wlp3s0", 1000, 2000)]
    );
}

#[test]
fn diskstats_sectors() {
    let text = " 259       0 nvme0n1 100 0 2048 10 50 0 4096 20 0 30 30 0 0 0 0 0 0\n";
    assert_eq!(
        parse_diskstats(text),
        vec![(
            "nvme0n1",
            DiskCounters {
                sectors_read: 2048,
                sectors_written: 4096,
                requests: 150,
                request_ms: 30,
                active_ms: 30,
            }
        )]
    );
}

#[test]
fn pressure_load_and_compressed_swap() {
    let pressure = "some avg10=2.40 avg60=1.00 avg300=0.50 total=123\n\
                    full avg10=0.00 avg60=0.00 avg300=0.00 total=0\n";
    assert_eq!(parse_pressure(pressure), Some(2.4));
    assert_eq!(
        parse_loadavg("4.21 3.87 3.02 2/1804 12345\n"),
        Some((4.21, 1804))
    );
    assert_eq!(
        parse_zram_stat("1540747264 512596811 551411712 0 2589933568 3298\n"),
        Some((1_540_747_264, 512_596_811))
    );
}

#[test]
fn mountinfo_keeps_block_devices_once() {
    let text = "\
22 1 0:21 / /proc rw - proc proc rw
35 1 0:35 /root / rw,relatime shared:1 - btrfs /dev/nvme0n1p3 rw
36 35 0:35 /home /home rw,relatime shared:2 - btrfs /dev/nvme0n1p3 rw
37 35 259:1 / /boot/efi rw - vfat /dev/nvme0n1p1 rw
38 35 7:0 / /snap/core/1 ro - squashfs /dev/loop0 ro
39 35 8:17 / /run/media/me/My\\040Disk rw - ext4 /dev/sdb1 rw
";
    let mounts = parse_mountinfo(text);
    let points: Vec<_> = mounts.iter().map(|m| m.mount_point.as_str()).collect();
    assert_eq!(points, ["/", "/boot/efi", "/run/media/me/My Disk"]);
    assert_eq!(mounts[0].fs_type, "btrfs");
    assert_eq!(mounts[0].source, "/dev/nvme0n1p3");
}

#[test]
fn scheduling_of_a_process() {
    let text = "4242 (Web (x)) S 1 4242 4242 0 -1 4194560 100 0 0 0 250 50 0 0 20 5 30 0 \
                987654 123 456 18446744073709551615 1 1 0 0 0 0 0 0 0 0 0 0 17 3 0 3 0 0 0";
    assert_eq!(
        parse_scheduling(text),
        Some(Scheduling {
            nice: 5,
            threads: 30,
            policy: 3,
            ticks: 300,
        })
    );
}

#[test]
fn sockets_in_either_family() {
    let text = "  sl  local_address rem_address   st tx:rx rt:t re uid timeout inode\n\
                \x20  0: 0100007F:1F90 00000000:0000 0A 0:0 0:0 0 1000 0 12345 1\n";
    let sockets: Vec<Socket> = text.lines().skip(1).filter_map(parse_socket_line).collect();
    assert_eq!(sockets[0].inode, 12345);
    assert_eq!(sockets[0].state, 10);
    if cfg!(target_endian = "little") {
        assert_eq!(sockets[0].local.to_string(), "127.0.0.1:8080");
    }
    let six = parse_socket_address("00000000000000000000000001000000:0050").unwrap();
    if cfg!(target_endian = "little") {
        assert_eq!(six.to_string(), "[::1]:80");
    }
}

#[test]
fn access_mode_of_a_file() {
    assert_eq!(parse_fd_mode("pos:\t0\nflags:\t0100002\n"), Some(2));
    assert_eq!(parse_fd_mode("pos:\t0\nflags:\t0100000\n"), Some(0));
}

#[test]
fn cpu_model_name() {
    let text = "processor\t: 0\nvendor_id\t: AuthenticAMD\nmodel name\t: AMD Ryzen 7 7840U\n";
    assert_eq!(parse_cpu_model(text).as_deref(), Some("AMD Ryzen 7 7840U"));
    assert_eq!(parse_cpu_model("processor\t: 0\n"), None);
}
