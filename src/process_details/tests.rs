use super::*;
use crate::test_fixtures::{ChildGuard, TestDir};
use std::os::unix::fs::symlink;
use std::os::unix::process::ExitStatusExt;

fn start_time(pid: u32) -> u64 {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
    procfs::parse_stat(&stat).unwrap().start_time
}

#[test]
fn details_of_this_process() {
    let pid = std::process::id();
    let pids = [(pid, start_time(pid))];
    let open = fs::File::open("/proc/self/stat").unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();

    let overview = read(&pids, 100, Section::Overview);
    assert!(overview.overview_loaded);
    assert!(overview.threads_count >= 1);
    assert_eq!(overview.threads, Loaded::Pending);
    assert_eq!(overview.files, Loaded::Pending);
    assert_eq!(overview.sockets, Loaded::Pending);

    let threads = read(&pids, 100, Section::Threads);
    assert!(!threads.overview_loaded);
    assert!(matches!(
        threads.threads,
        Loaded::Ready(ref list) if list.iter().any(|t| t.id == pid)
    ));
    assert_eq!(threads.files, Loaded::Pending);
    assert_eq!(threads.sockets, Loaded::Pending);

    let files = read(&pids, 100, Section::Files);
    assert!(matches!(files.files, Loaded::Ready(ref list) if !list.is_empty()));
    assert_eq!(files.threads, Loaded::Pending);
    assert_eq!(files.sockets, Loaded::Pending);

    let network = read(&pids, 100, Section::Network);
    assert!(matches!(
        network.sockets,
        Loaded::Ready(ref list) if list.iter().any(|s| s.local.port() == port)
    ));
    assert_eq!(network.threads, Loaded::Pending);
    assert_eq!(network.files, Loaded::Pending);

    let mut merged = overview;
    merged.merge(Section::Threads, threads);
    merged.merge(Section::Files, files);
    merged.merge(Section::Network, network);
    assert!(merged.overview_loaded);
    assert!(matches!(merged.threads, Loaded::Ready(_)));
    assert!(matches!(merged.files, Loaded::Ready(_)));
    assert!(matches!(merged.sockets, Loaded::Ready(_)));

    drop(listener);
    drop(open);
}

#[test]
fn a_process_can_be_niced_and_sent_to_the_background() {
    let child = ChildGuard::spawn_sleep("30");
    let pid = child.id();
    let started = start_time(pid);

    let stale = set_nice(pid, started + 1, 5).unwrap_err();
    assert_eq!(stale.raw_os_error(), Some(libc::ESRCH));

    set_nice(pid, started, 5).unwrap();
    set_in_background(pid, started, true).unwrap();
    let details = read(&[(pid, started)], 100, Section::Overview);
    drop(child);
    assert_eq!(details.nice, 5);
    assert!(details.in_background);
}

#[test]
fn unit_from_the_cgroup() {
    let text = "0::/user.slice/user-1000.slice/user@1000.service/app.slice/app-foot-12.scope\n";
    assert_eq!(unit_of_cgroup(text), Some("app-foot-12.scope"));
    assert_eq!(unit_of_cgroup("0::/init.slice\n"), None);
}

#[test]
fn signals_reach_only_matching_start_time() {
    let child = ChildGuard::spawn_sleep("30");
    let pid = child.id();
    let started = start_time(pid);

    let stale = send_signal(pid, started + 1, libc::SIGTERM).unwrap_err();
    assert_eq!(stale.raw_os_error(), Some(libc::ESRCH));

    send_signal(pid, started, libc::SIGKILL).unwrap();
    let status = child.wait().unwrap();
    assert_eq!(status.signal(), Some(libc::SIGKILL));
}

#[test]
fn read_files_deduplicates_identical_target_paths_before_fdinfo() {
    let pid = std::process::id();
    let dir = TestDir::new("dedup-fd");
    let path = dir.path().join("probe.tmp");
    fs::write(&path, b"probe").unwrap();
    let canonical = fs::canonicalize(&path).unwrap();
    let canonical_str = canonical.to_string_lossy().into_owned();

    let ro = fs::OpenOptions::new().read(true).open(&path).unwrap();
    let rw = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&path)
        .unwrap();

    let details = read(&[(pid, start_time(pid))], 100, Section::Files);
    drop(rw);
    drop(ro);

    let Loaded::Ready(files) = details.files else {
        panic!("expected Ready files for current process");
    };
    let matches: Vec<&OpenFile> = files.iter().filter(|f| f.path == canonical_str).collect();
    assert_eq!(
        matches.len(),
        1,
        "duplicate FDs to the same path must be deduplicated before reading fdinfo: {matches:?}"
    );
}

#[test]
fn add_threads_from_stops_at_scan_cap() {
    let dir = TestDir::new("threads-cap");
    let root = dir.path();

    for tid in 100..108_u32 {
        let dir = root.join(tid.to_string());
        fs::create_dir(&dir).unwrap();
        fs::write(
            dir.join("stat"),
            format!("{tid} (worker-{tid}) S 1 1 1 0 0 0 0 0 0 0 10 5 0 0 20 0 1 0 100\n"),
        )
        .unwrap();
    }

    let mut remaining = 3;
    let mut threads = Vec::new();
    add_threads_from(root, &mut remaining, &mut threads);
    assert_eq!(remaining, 0);
    assert_eq!(threads.len(), 3);
}

#[test]
fn add_files_from_caps_scanned_fds_and_deduplicates_before_fdinfo() {
    let dir = TestDir::new("files-cap");
    let root = dir.path();
    let fd_dir = root.join("fd");
    let fdinfo_dir = root.join("fdinfo");
    fs::create_dir_all(&fd_dir).unwrap();
    fs::create_dir_all(&fdinfo_dir).unwrap();

    for fd in 0..4_u32 {
        symlink("/tmp/locus-shared-file", fd_dir.join(fd.to_string())).unwrap();
        let flags = if fd % 2 == 0 { "0100000" } else { "0100002" };
        fs::write(
            fdinfo_dir.join(fd.to_string()),
            format!("flags:\t{flags}\n"),
        )
        .unwrap();
    }
    for fd in 4..8_u32 {
        symlink(
            format!("/tmp/locus-unique-{fd}"),
            fd_dir.join(fd.to_string()),
        )
        .unwrap();
        fs::write(fdinfo_dir.join(fd.to_string()), "flags:\t0100000\n").unwrap();
    }

    let mut seen_all = HashSet::new();
    let mut remaining_all = MAX_SCANNED_FDS;
    let mut all_files = Vec::new();
    add_files_from(
        &fd_dir,
        &fdinfo_dir,
        &mut remaining_all,
        &mut seen_all,
        &mut all_files,
    )
    .unwrap();
    assert_eq!(remaining_all, MAX_SCANNED_FDS - 8);
    assert_eq!(
        all_files
            .iter()
            .filter(|f| f.path == "/tmp/locus-shared-file")
            .count(),
        1
    );
    assert_eq!(all_files.len(), 5);

    let mut seen_capped = HashSet::new();
    let mut remaining_capped = 3;
    let mut capped_files = Vec::new();
    add_files_from(
        &fd_dir,
        &fdinfo_dir,
        &mut remaining_capped,
        &mut seen_capped,
        &mut capped_files,
    )
    .unwrap();
    assert_eq!(remaining_capped, 0);
    assert!(capped_files.len() <= 3);
}

#[test]
fn add_socket_inodes_from_stops_at_scan_cap() {
    let dir = TestDir::new("sockets-cap");
    let root = dir.path();

    for idx in 0..8_u64 {
        symlink(
            format!("socket:[{}]", 20_000 + idx),
            root.join(idx.to_string()),
        )
        .unwrap();
    }

    let mut remaining = 3;
    let mut inodes = HashSet::new();
    add_socket_inodes_from(root, &mut remaining, &mut inodes).unwrap();
    assert_eq!(remaining, 0);
    assert_eq!(inodes.len(), 3);
}
