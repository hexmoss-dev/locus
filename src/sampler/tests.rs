use super::devices::moved;
use super::io_read::{MAX_READ_BYTES, read_text, read_to_eof};
use super::processes::gpu_engines;
use super::*;
use crate::test_fixtures::TestDir;
use std::collections::HashSet;
use std::fs::File;
use std::io;
use std::os::fd::AsFd;

#[test]
fn a_device_that_comes_or_goes_moves_nothing() {
    let before = HashMap::from([
        ("eth0".to_owned(), (100, 10)),
        ("usb0".to_owned(), (5_000, 500)),
    ]);
    let now = HashMap::from([
        ("eth0".to_owned(), (150, 30)),
        ("wlan0".to_owned(), (9_000_000, 1)),
    ]);
    assert_eq!(moved(&now, &before), (50, 20));
}

#[test]
fn reading_the_running_machine() {
    let mut sampler = Sampler::new();
    let snapshot = sampler.sample(Scope {
        processes: true,
        process_details: false,
        filesystems: true,
        focus: None,
    });
    let system = &snapshot.system;
    assert!(!system.cores.is_empty(), "expected at least one cpu core");
    assert!((0.0..=100.0).contains(&system.cpu));
    assert!(system.memory.total > 0 && system.memory.used <= system.memory.total);

    let processes = snapshot.processes.expect("processes were asked for");
    let own = processes
        .iter()
        .find(|p| p.pid == std::process::id())
        .expect("the test's own process is listed");
    assert!(own.memory > 0);
    assert!(!own.name.is_empty());
    #[expect(unsafe_code, reason = "getuid is only reached through libc")]
    // SAFETY: getuid cannot fail and touches no memory.
    let uid = unsafe { libc::getuid() };
    assert_eq!(own.uid, uid);
    assert!(own.disk.is_some(), "a process may read its own io");
    assert!(system.filesystems.is_some(), "file systems were asked for");
}

#[test]
fn a_gpu_client_closed_between_looks_is_noticed() {
    use std::os::fd::AsRawFd;
    let Some(node) = fs::read_dir("/dev/dri")
        .into_iter()
        .flatten()
        .flatten()
        .find(|entry| entry.file_name().to_string_lossy().starts_with("renderD"))
    else {
        return;
    };
    let pid = std::process::id();
    let (mut path, mut text, mut fds) = (String::new(), String::new(), Vec::new());
    let client = File::options()
        .read(true)
        .write(true)
        .open(node.path())
        .expect("open the render node");
    let fd = u32::try_from(client.as_raw_fd()).expect("an open file's number");
    gpu_engines(
        pid,
        &mut fds,
        true,
        &mut path,
        &mut text,
        &mut HashSet::new(),
    )
    .expect("look through the test's own files");
    assert!(fds.contains(&fd));

    drop(client);
    // Likely given the same number, which is then no longer a client.
    let _other = File::open("/dev/null").expect("open /dev/null");
    gpu_engines(
        pid,
        &mut fds,
        false,
        &mut path,
        &mut text,
        &mut HashSet::new(),
    )
    .expect("look through the test's own files");
    assert!(!fds.contains(&fd));
}

#[test]
fn details_are_read_for_the_page_shown() {
    let mut sampler = Sampler::new();
    let plain = sampler.sample(Scope::default());
    assert!(plain.system.cpu_detail.is_none() && plain.system.memory_detail.is_none());
    let cpu = sampler.sample(Scope {
        focus: Some(Focus::Cpu),
        ..Scope::default()
    });
    assert!(cpu.system.cpu_detail.expect("asked for").processes > 0);
    let memory = sampler.sample(Scope {
        focus: Some(Focus::Memory),
        ..Scope::default()
    });
    assert!(memory.system.memory_detail.is_some());
}

#[test]
fn only_what_is_asked_for_is_read() {
    let mut sampler = Sampler::new();
    let totals = sampler.sample(Scope::default());
    assert!(totals.processes.is_none() && totals.system.filesystems.is_none());
    let processes = Scope {
        processes: true,
        ..Scope::default()
    };
    assert!(sampler.sample(processes).processes.is_some());

    let cpu = sampler.sample(Scope {
        processes: true,
        focus: Some(Focus::Cpu),
        ..Scope::default()
    });
    assert!(cpu.system.cpu_detail.expect("cpu detail").processes > 0);
    let own_cpu = cpu
        .processes
        .expect("cpu processes")
        .into_iter()
        .find(|p| p.pid == std::process::id())
        .expect("own process on cpu scope");
    assert_eq!(own_cpu.memory, 0);
    assert_eq!(own_cpu.disk, None);
    assert_eq!(own_cpu.gpu, None);

    let memory = sampler.sample(Scope {
        processes: true,
        focus: Some(Focus::Memory),
        ..Scope::default()
    });
    let own_mem = memory
        .processes
        .expect("memory processes")
        .into_iter()
        .find(|p| p.pid == std::process::id())
        .expect("own process on memory scope");
    assert!(own_mem.memory > 0);
    assert_eq!(own_mem.disk, None);
    assert_eq!(own_mem.gpu, None);
}

struct TempFile {
    _dir: crate::test_fixtures::TestDir,
    path: PathBuf,
}

impl TempFile {
    fn write(name: &str, contents: &[u8]) -> Self {
        let dir = crate::test_fixtures::TestDir::new(name);
        let path = dir.path().join(name);
        fs::write(&path, contents).expect("write test fixture");
        Self { _dir: dir, path }
    }
}

fn read_text_with_timeout(path: PathBuf, mut text: String) -> io::Result<String> {
    let (tx, rx) = std::sync::mpsc::channel();
    let handle = std::thread::spawn(move || {
        let outcome = read_text(&path, &mut text).map(|()| text);
        let _ = tx.send(outcome);
    });
    let outcome = rx
        .recv_timeout(Duration::from_secs(2))
        .expect("read_text must terminate without spinning");
    handle.join().expect("reader thread joined");
    outcome
}

#[test]
fn read_text_handles_exact_4096_bytes() {
    let expected = "a".repeat(4096);
    let file = TempFile::write("exact-4096", expected.as_bytes());
    let actual =
        read_text_with_timeout(file.path.clone(), String::new()).expect("read 4096-byte file");
    assert_eq!(actual, expected);

    let exact_cap = read_text_with_timeout(file.path.clone(), String::with_capacity(4096))
        .expect("read 4096-byte file into exact-capacity buffer");
    assert_eq!(exact_cap, expected);
}

#[test]
fn read_text_handles_over_4096_bytes_and_reuses_buffer() {
    let stat_like = "x".repeat(4620);
    let multi_page = "m".repeat(16_384 + 777);
    let small = "hello\n";
    let f_stat = TempFile::write("over-4096", stat_like.as_bytes());
    let f_multi = TempFile::write("multi-page", multi_page.as_bytes());
    let f_small = TempFile::write("small", small.as_bytes());
    let f_empty = TempFile::write("empty", b"");

    let mut text = String::new();
    text = read_text_with_timeout(f_empty.path.clone(), text).expect("read empty");
    assert_eq!(text, "");
    text = read_text_with_timeout(f_small.path.clone(), text).expect("read small");
    assert_eq!(text, small);
    text = read_text_with_timeout(f_stat.path.clone(), text).expect("read 4620 bytes");
    assert_eq!(text, stat_like);
    text = read_text_with_timeout(f_multi.path.clone(), text).expect("read >16 KiB");
    assert_eq!(text, multi_page);
    let cap_after_large = text.capacity();
    text = read_text_with_timeout(f_small.path.clone(), text).expect("reuse buffer for small");
    assert_eq!(text, small);
    assert_eq!(text.capacity(), cap_after_large);
    text = read_text_with_timeout(f_empty.path.clone(), text).expect("reuse buffer for empty");
    assert_eq!(text, "");
    assert_eq!(text.capacity(), cap_after_large);
}

#[test]
#[expect(unsafe_code, reason = "socketpair is only reached through libc")]
fn read_to_eof_does_not_truncate_multi_chunk_short_reads() {
    use std::io::Write;
    use std::os::fd::{FromRawFd, OwnedFd};

    let mut fds = [-1; 2];
    // SAFETY: `fds` is a valid 2-element array for socketpair output.
    let rc = unsafe { libc::socketpair(libc::AF_UNIX, libc::SOCK_SEQPACKET, 0, fds.as_mut_ptr()) };
    assert_eq!(rc, 0);
    // SAFETY: socketpair returned 0, yielding two live owned file descriptors.
    let (reader, mut writer) = unsafe {
        (
            File::from(OwnedFd::from_raw_fd(fds[0])),
            File::from(OwnedFd::from_raw_fd(fds[1])),
        )
    };

    let chunk_sizes = [3983usize, 4018, 3906, 3997, 4089];
    let expected: Vec<u8> = chunk_sizes
        .iter()
        .enumerate()
        .flat_map(|(i, &len)| std::iter::repeat_n(b'a' + (i as u8), len))
        .collect();

    let writer_chunks: Vec<Vec<u8>> = chunk_sizes
        .iter()
        .enumerate()
        .map(|(i, &len)| vec![b'a' + (i as u8); len])
        .collect();

    let bytes = std::thread::scope(|scope| {
        scope.spawn(move || {
            for chunk in writer_chunks {
                writer.write_all(&chunk).expect("write seqpacket chunk");
            }
            drop(writer);
        });
        let mut output = Vec::new();
        read_to_eof(reader.as_fd(), &mut output, MAX_READ_BYTES).expect("read all chunks");
        output
    });
    assert_eq!(bytes, expected);
}

#[test]
fn read_text_rejects_invalid_utf8_and_clears_buffer() {
    let file = TempFile::write("invalid-utf8", &[0xff, 0xfe, b'a']);
    let mut text = String::from("prior content");
    let err = read_text(&file.path, &mut text).expect_err("invalid UTF-8 must fail");
    assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    assert_eq!(text, "");
}

#[test]
fn read_to_eof_enforces_max_bytes() {
    let exact = vec![b'z'; 4096];
    let f_exact = TempFile::write("max-exact", &exact);
    let file = File::open(&f_exact.path).expect("open exact-limit fixture");
    let mut bytes = Vec::new();
    read_to_eof(file.as_fd(), &mut bytes, 4096).expect("exact limit succeeds");
    assert_eq!(bytes, exact);

    let oversized = vec![b'z'; 4097];
    let f_over = TempFile::write("max-over", &oversized);
    let file = File::open(&f_over.path).expect("open oversized fixture");
    bytes.clear();
    let err =
        read_to_eof(file.as_fd(), &mut bytes, 4096).expect_err("exceeding max_bytes must fail");
    assert_eq!(err.kind(), io::ErrorKind::FileTooLarge);
}

#[test]
fn proc_cmdline_and_environ_reads_are_bounded() {
    let dir = crate::test_fixtures::TestDir::new("proc-bounds");
    fs::write(dir.path().join("status"), "Uid:\t1000\t1000\t1000\t1000\n")
        .expect("write status fixture");

    let mut huge_cmdline = b"/usr/bin/demo\0".to_vec();
    huge_cmdline.resize(256 * 1024, b'a');
    fs::write(dir.path().join("cmdline"), &huge_cmdline).expect("write cmdline fixture");

    let mut huge_environ = b"GIO_LAUNCHED_DESKTOP_FILE=/nonexistent/demo.desktop\0BIG=".to_vec();
    huge_environ.resize(256 * 1024, b'e');
    fs::write(dir.path().join("environ"), &huge_environ).expect("write environ fixture");

    let mut path = format!("{}/", dir.path().display());
    let prefix = path.len();
    let mut text = String::new();
    let mut bytes = Vec::new();
    let mut users = HashMap::new();
    let stat = procfs::Stat {
        comm: "demo",
        state: 'S',
        ppid: 1,
        kernel_thread: false,
        ticks: 0,
        start_time: 1,
    };

    let limit = usize::try_from(processes::MAX_PROC_BYTES).expect("MAX_PROC_BYTES fits in usize");
    let tracked = processes::track(prefix, &stat, &mut path, &mut text, &mut bytes, &mut users)
        .expect("track process with oversized cmdline");
    assert_eq!(bytes.len(), limit);
    assert!(bytes.capacity() < 256 * 1024);
    assert!(tracked.command.len() <= limit);
    assert!(tracked.command.starts_with("/usr/bin/demo "));

    let mut apps = AppIndex::default();
    let _ = processes::app_of(prefix, "demo", &mut path, &mut text, &mut bytes, &mut apps);
    assert_eq!(bytes.len(), limit);
    assert!(bytes.capacity() < 256 * 1024);
    assert!(bytes.starts_with(b"GIO_LAUNCHED_DESKTOP_FILE="));
}

#[test]
fn cpu_sensor_prefers_labeled_hwmon_and_falls_back_to_arm_thermal_zone() {
    let dir = TestDir::new("cpu-sensor-probe");
    let hwmon = dir.path().join("hwmon");
    let thermal = dir.path().join("thermal");
    fs::create_dir_all(thermal.join("thermal_zone0")).unwrap();
    fs::write(thermal.join("thermal_zone0/type"), "cpu0-thermal\n").unwrap();
    fs::write(thermal.join("thermal_zone0/temp"), "45000\n").unwrap();

    let zone_sensor = devices::cpu_sensor_in(&hwmon, &thermal).expect("thermal zone fallback");
    assert_eq!(devices::millidegrees(&zone_sensor), Some(45.0));

    let acpi = hwmon.join("hwmon0");
    let k10 = hwmon.join("hwmon1");
    fs::create_dir_all(&acpi).unwrap();
    fs::create_dir_all(&k10).unwrap();
    fs::write(acpi.join("name"), "acpitz\n").unwrap();
    fs::write(acpi.join("temp1_input"), "30000\n").unwrap();
    fs::write(k10.join("name"), "k10temp\n").unwrap();
    fs::write(k10.join("temp1_input"), "35000\n").unwrap();
    fs::write(k10.join("temp2_label"), "Tctl\n").unwrap();
    fs::write(k10.join("temp2_input"), "52500\n").unwrap();

    let hwmon_sensor = devices::cpu_sensor_in(&hwmon, &thermal).expect("preferred hwmon channel");
    assert_eq!(hwmon_sensor, k10.join("temp2_input"));
    assert_eq!(devices::millidegrees(&hwmon_sensor), Some(52.5));
}

#[test]
fn sampler_prunes_removed_disk_and_link_caches() {
    let mut sampler = Sampler::new();
    sampler
        .physical_links
        .insert("__stale_veth99".to_owned(), false);
    sampler
        .physical_disks
        .insert("__stale_disk99".to_owned(), true);
    sampler.disk_facts.insert(
        "__stale_disk99".to_owned(),
        devices::DiskFacts {
            model: None,
            rotational: false,
            size: 512,
            sensor: None,
        },
    );
    sampler
        .disks_of_source
        .insert("/dev/__stale_src99".to_owned(), Vec::new());

    let _ = sampler.sample(Scope {
        filesystems: true,
        focus: Some(Focus::Disk),
        ..Scope::default()
    });

    assert!(!sampler.physical_links.contains_key("__stale_veth99"));
    assert!(!sampler.physical_disks.contains_key("__stale_disk99"));
    assert!(!sampler.disk_facts.contains_key("__stale_disk99"));
    assert!(!sampler.disks_of_source.contains_key("/dev/__stale_src99"));
}

#[test]
fn usage_mul_saturates_on_large_statvfs_counts() {
    let (size, used, available) = devices::scale_statvfs_bytes(4096, u64::MAX, 10, u64::MAX);
    assert_eq!(size, u64::MAX);
    assert_eq!(used, u64::MAX - 40_960);
    assert_eq!(available, u64::MAX);
}

#[test]
fn gpu_engines_fd_scan_respects_max_gpu_fd_scan() {
    let dir = TestDir::new("gpu-fd-cap");
    for fd in 0..(processes::MAX_GPU_FD_SCAN + 64) {
        let _ = std::os::unix::fs::symlink("/dev/null", dir.path().join(fd.to_string()));
    }
    let mut drm_hits = 0;
    let scanned = processes::scan_drm_fds_in(dir.path(), processes::MAX_GPU_FD_SCAN, |_| {
        drm_hits += 1;
    })
    .expect("scan fd directory");
    assert_eq!(scanned, processes::MAX_GPU_FD_SCAN);
    assert_eq!(drm_hits, 0);
}

#[test]
#[expect(
    unsafe_code,
    reason = "tests getifaddrs sockaddr pointer alignment handling"
)]
fn parse_ifaddr_entry_handles_misaligned_ipv4_and_ipv6_addresses() {
    use std::ffi::CString;
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

    let name = CString::new("eth0").expect("valid iface name");

    // Place sockaddr_in at a 2-byte offset so it is 2-byte aligned (valid sockaddr,
    // misaligned for 4-byte sockaddr_in).
    let mut v4_storage = [0_u64; 8];
    // SAFETY: `libc::sockaddr_in` is a plain C struct where all-zero bytes are valid.
    let mut v4: libc::sockaddr_in = unsafe { std::mem::zeroed() };
    v4.sin_family = libc::AF_INET as libc::sa_family_t;
    v4.sin_addr.s_addr = u32::from(Ipv4Addr::new(10, 20, 30, 40)).to_be();
    // SAFETY: v4_storage is 64 bytes and offset 2 leaves 62 bytes >= size_of::<sockaddr_in>().
    let v4_ptr = unsafe {
        let ptr = v4_storage.as_mut_ptr().cast::<u8>().add(2);
        std::ptr::copy_nonoverlapping(
            (&raw const v4).cast::<u8>(),
            ptr,
            std::mem::size_of::<libc::sockaddr_in>(),
        );
        ptr.cast::<libc::sockaddr>()
    };
    // SAFETY: name is a valid C string and v4_ptr holds a valid AF_INET sockaddr at offset 2.
    let parsed_v4 = unsafe { devices::parse_ifaddr_entry(name.as_ptr(), v4_ptr) };
    assert_eq!(
        parsed_v4,
        Some(("eth0".to_owned(), IpAddr::V4(Ipv4Addr::new(10, 20, 30, 40))))
    );

    let mut v6_storage = [0_u64; 8];
    // SAFETY: `libc::sockaddr_in6` is a plain C struct where all-zero bytes are valid.
    let mut v6: libc::sockaddr_in6 = unsafe { std::mem::zeroed() };
    v6.sin6_family = libc::AF_INET6 as libc::sa_family_t;
    v6.sin6_addr.s6_addr = Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 1).octets();
    // SAFETY: v6_storage is 64 bytes and offset 2 leaves 62 bytes >= size_of::<sockaddr_in6>().
    let v6_ptr = unsafe {
        let ptr = v6_storage.as_mut_ptr().cast::<u8>().add(2);
        std::ptr::copy_nonoverlapping(
            (&raw const v6).cast::<u8>(),
            ptr,
            std::mem::size_of::<libc::sockaddr_in6>(),
        );
        ptr.cast::<libc::sockaddr>()
    };
    // SAFETY: name is a valid C string and v6_ptr holds a valid AF_INET6 sockaddr at offset 2.
    let parsed_v6 = unsafe { devices::parse_ifaddr_entry(name.as_ptr(), v6_ptr) };
    assert_eq!(
        parsed_v6,
        Some((
            "eth0".to_owned(),
            IpAddr::V6(Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 1))
        ))
    );
}

#[test]
#[expect(
    unsafe_code,
    reason = "tests null ifa_name guard on getifaddrs entries"
)]
fn parse_ifaddr_entry_skips_null_interface_name() {
    // SAFETY: `libc::sockaddr_in` is a plain C struct where all-zero bytes are valid.
    let mut v4: libc::sockaddr_in = unsafe { std::mem::zeroed() };
    v4.sin_family = libc::AF_INET as libc::sa_family_t;
    // SAFETY: parse_ifaddr_entry must handle a null ifa_name safely by returning None.
    let parsed = unsafe {
        devices::parse_ifaddr_entry(std::ptr::null(), (&raw const v4).cast::<libc::sockaddr>())
    };
    assert_eq!(parsed, None);
}
