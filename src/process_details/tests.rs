use super::*;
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
