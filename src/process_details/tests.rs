use super::*;
use std::os::unix::fs::symlink;
use std::os::unix::process::ExitStatusExt;
use std::process::Command;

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
    let mut child = Command::new("sleep").arg("30").spawn().unwrap();
    let pid = child.id();
    let started = start_time(pid);

    let stale = set_nice(pid, started + 1, 5).unwrap_err();
    assert_eq!(stale.raw_os_error(), Some(libc::ESRCH));

    set_nice(pid, started, 5).unwrap();
    set_in_background(pid, started, true).unwrap();
    let details = read(&[(pid, started)], 100, Section::Overview);
    child.kill().unwrap();
    child.wait().unwrap();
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
    let mut child = Command::new("sleep").arg("30").spawn().unwrap();
    let pid = child.id();
    let started = start_time(pid);

    let stale = send_signal(pid, started + 1, libc::SIGTERM).unwrap_err();
    assert_eq!(stale.raw_os_error(), Some(libc::ESRCH));

    send_signal(pid, started, libc::SIGKILL).unwrap();
    let status = child.wait().unwrap();
    assert_eq!(status.signal(), Some(libc::SIGKILL));
}

struct RemovePathGuard(std::path::PathBuf);

impl Drop for RemovePathGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn read_files_deduplicates_identical_target_paths_before_fdinfo() {
    let pid = std::process::id();
    let path = std::env::temp_dir().join(format!("locus-dedup-fd-{pid}.tmp"));
    let _cleanup = RemovePathGuard(path.clone());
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
    let root = std::env::temp_dir().join(format!("locus-threads-cap-{}", std::process::id()));
    let _cleanup = RemovePathGuard(root.clone());
    fs::create_dir_all(&root).unwrap();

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
    add_threads_from(&root, &mut remaining, &mut threads);
    assert_eq!(remaining, 0);
    assert_eq!(threads.len(), 3);
}

#[test]
fn add_files_from_caps_scanned_fds_and_deduplicates_before_fdinfo() {
    let root = std::env::temp_dir().join(format!("locus-files-cap-{}", std::process::id()));
    let _cleanup = RemovePathGuard(root.clone());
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
    let root = std::env::temp_dir().join(format!("locus-sockets-cap-{}", std::process::id()));
    let _cleanup = RemovePathGuard(root.clone());
    fs::create_dir_all(&root).unwrap();

    for idx in 0..8_u64 {
        symlink(
            format!("socket:[{}]", 20_000 + idx),
            root.join(idx.to_string()),
        )
        .unwrap();
    }

    let mut remaining = 3;
    let mut inodes = HashSet::new();
    add_socket_inodes_from(&root, &mut remaining, &mut inodes).unwrap();
    assert_eq!(remaining, 0);
    assert_eq!(inodes.len(), 3);
}

#[test]
fn read_proc_text_stops_at_byte_limit_and_rejects_fifo() {
    let pid = std::process::id();
    let path = std::env::temp_dir().join(format!("locus-proc-huge-{pid}.txt"));
    let _cleanup = RemovePathGuard(path.clone());
    let limit = usize::try_from(MAX_PROC_TEXT_BYTES).unwrap();
    fs::write(&path, "a".repeat(limit + 4096)).unwrap();

    let text = read_proc_text(&path).unwrap();
    assert_eq!(
        text.len(),
        limit,
        "read_proc_text must stop at MAX_PROC_TEXT_BYTES"
    );

    let fifo = std::env::temp_dir().join(format!("locus-proc-fifo-{pid}"));
    let _fifo_cleanup = RemovePathGuard(fifo.clone());
    let _ = fs::remove_file(&fifo);
    let status = Command::new("mkfifo").arg(&fifo).status().unwrap();
    assert!(status.success(), "mkfifo failed");

    let (tx, rx) = std::sync::mpsc::channel();
    let fifo_for_thread = fifo.clone();
    let handle = std::thread::spawn(move || {
        let _ = tx.send(read_proc_text(&fifo_for_thread));
    });
    if let Ok(result) = rx.recv_timeout(std::time::Duration::from_millis(500)) {
        handle.join().unwrap();
        assert!(result.is_err(), "FIFO path must be rejected");
    } else {
        drop(fs::OpenOptions::new().write(true).open(&fifo));
        let _ = handle.join();
        panic!("read_proc_text blocked on FIFO");
    }
}

#[test]
fn collect_matching_sockets_stops_at_byte_budget_and_finds_early_entries() {
    let pid = std::process::id();
    let path = std::env::temp_dir().join(format!("locus-net-table-{pid}.txt"));
    let _cleanup = RemovePathGuard(path.clone());

    let mut table = String::from(
        "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n",
    );
    table.push_str(
        "   0: 0100007F:0050 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 1001 1 0000000000000000 100 0 0 10 0\n",
    );
    for idx in 1..40_u32 {
        use std::fmt::Write;
        let _ = writeln!(
            table,
            "{idx:4}: 0100007F:0400 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 {} 1 0000000000000000 100 0 0 10 0",
            3000 + u64::from(idx)
        );
    }
    table.push_str(
        "  40: 0100007F:01BB 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 2002 1 0000000000000000 100 0 0 10 0\n",
    );
    fs::write(&path, &table).unwrap();

    let inodes: HashSet<u64> = [1001, 2002].into_iter().collect();
    let mut found = HashMap::new();
    collect_matching_sockets(&path, &inodes, 1024, &mut found);

    assert!(
        found.contains_key(&1001),
        "socket within byte budget must be found"
    );
    assert!(
        !found.contains_key(&2002),
        "socket past byte budget must not be read"
    );
}
