//! What the details pane shows of a process, read on a worker while the pane is open, and
//! changing how a process is scheduled or signaling it safely.

use crate::procfs::{self, Scheduling, Socket};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};

/// How many files and threads are listed at most, as a browser can have thousands.
pub const LISTED: usize = 200;

const SCHED_IDLE: u32 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Overview,
    Threads,
    Files,
    Network,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub enum Loaded<T> {
    #[default]
    Pending,
    Denied,
    Ready(T),
}

#[derive(Debug, Default, Clone)]
pub struct Details {
    pub overview_loaded: bool,
    /// The systemd unit holding the first process, where there is one.
    pub unit: Option<String>,
    pub nice: i32,
    pub threads_count: u64,
    pub in_background: bool,
    /// Seconds since the first process started.
    pub running_for: Option<u64>,
    pub threads: Loaded<Vec<ThreadInfo>>,
    pub files: Loaded<Vec<OpenFile>>,
    pub sockets: Loaded<Vec<Socket>>,
}

impl Details {
    pub fn merge(&mut self, section: Section, incoming: Self) {
        match section {
            Section::Overview => {
                self.overview_loaded = incoming.overview_loaded;
                self.unit = incoming.unit;
                self.nice = incoming.nice;
                self.threads_count = incoming.threads_count;
                self.in_background = incoming.in_background;
                self.running_for = incoming.running_for;
            }
            Section::Threads => self.threads = incoming.threads,
            Section::Files => self.files = incoming.files,
            Section::Network => self.sockets = incoming.sockets,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThreadInfo {
    pub id: u32,
    pub name: String,
    pub ticks: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenFile {
    pub path: String,
    /// 0 to read, 1 to write, 2 both.
    pub mode: u32,
}

/// Reads the requested `section` for `pids`, skipping `/proc` walks other tabs do not show.
pub fn read(pids: &[(u32, u64)], ticks_per_second: u64, section: Section) -> Details {
    let mut details = Details::default();
    let Some(&(first, start_time)) = pids.first() else {
        return details;
    };
    match section {
        Section::Overview => read_overview(pids, first, start_time, ticks_per_second, &mut details),
        Section::Threads => read_threads(pids, &mut details),
        Section::Files => read_files(pids, &mut details),
        Section::Network => read_network(pids, first, &mut details),
    }
    details
}

fn read_overview(
    pids: &[(u32, u64)],
    first: u32,
    start_time: u64,
    ticks_per_second: u64,
    details: &mut Details,
) {
    if let Some(unit) = fs::read_to_string(format!("/proc/{first}/cgroup"))
        .ok()
        .as_deref()
        .and_then(unit_of_cgroup)
    {
        details.unit = Some(unit.to_owned());
    }
    if let Ok(text) = fs::read_to_string(format!("/proc/{first}/stat"))
        && let Some(scheduling) = procfs::parse_scheduling(&text)
    {
        details.nice = scheduling.nice;
        details.in_background = scheduling.policy == SCHED_IDLE;
        details.threads_count += scheduling.threads;
    }
    for &(pid, _) in &pids[1..] {
        details.threads_count += fs::read_to_string(format!("/proc/{pid}/stat"))
            .ok()
            .as_deref()
            .and_then(procfs::parse_scheduling)
            .map_or(0, |s: Scheduling| s.threads);
    }
    let started = start_time as f64 / ticks_per_second.max(1) as f64;
    details.running_for = Some((time_since_boot() - started).max(0.0) as u64);
    details.overview_loaded = true;
}

fn read_threads(pids: &[(u32, u64)], details: &mut Details) {
    let mut threads = Vec::new();
    for &(pid, _) in pids {
        add_threads(pid, &mut threads);
    }
    threads.sort_by_key(|thread: &ThreadInfo| std::cmp::Reverse(thread.ticks));
    threads.truncate(LISTED);
    details.threads = Loaded::Ready(threads);
}

fn read_files(pids: &[(u32, u64)], details: &mut Details) {
    let mut files = Vec::new();
    let mut readable = false;
    for &(pid, _) in pids {
        readable |= add_files(pid, &mut files).is_ok();
    }
    if !readable {
        details.files = Loaded::Denied;
        return;
    }
    files.sort_by(|a: &OpenFile, b: &OpenFile| a.path.cmp(&b.path));
    files.dedup();
    files.truncate(LISTED);
    details.files = Loaded::Ready(files);
}

fn read_network(pids: &[(u32, u64)], first: u32, details: &mut Details) {
    let mut inodes = HashSet::new();
    let mut readable = false;
    for &(pid, _) in pids {
        readable |= add_socket_inodes(pid, &mut inodes).is_ok();
    }
    if !readable {
        details.sockets = Loaded::Denied;
        return;
    }
    let sockets = if inodes.is_empty() {
        Vec::new()
    } else {
        sockets_of(first, &inodes)
    };
    details.sockets = Loaded::Ready(sockets);
}

/// Seconds since the machine started, on the clock a process's start time is on, which
/// `/proc/uptime` in a container is not.
fn time_since_boot() -> f64 {
    let mut time = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: clock_gettime writes a timespec into `time`, which lives through the call.
    unsafe { libc::clock_gettime(libc::CLOCK_BOOTTIME, &mut time) };
    time.tv_sec as f64 + time.tv_nsec as f64 / 1e9
}

fn unit_of_cgroup(text: &str) -> Option<&str> {
    let path = text.lines().find_map(|line| line.strip_prefix("0::"))?;
    path.rsplit('/')
        .find(|part| part.ends_with(".service") || part.ends_with(".scope"))
}

fn add_threads(pid: u32, threads: &mut Vec<ThreadInfo>) {
    let Ok(tasks) = fs::read_dir(format!("/proc/{pid}/task")) else {
        return;
    };
    for task in tasks.flatten() {
        let Some(id) = task.file_name().to_str().and_then(|id| id.parse().ok()) else {
            continue;
        };
        let Ok(stat) = fs::read_to_string(task.path().join("stat")) else {
            continue;
        };
        let Some(parsed) = procfs::parse_stat(&stat) else {
            continue;
        };
        threads.push(ThreadInfo {
            id,
            name: parsed.comm.to_owned(),
            ticks: parsed.ticks,
        });
    }
}

/// Adds the regular/path files `pid` has open.
fn add_files(pid: u32, files: &mut Vec<OpenFile>) -> io::Result<()> {
    for entry in fs::read_dir(format!("/proc/{pid}/fd"))?.flatten() {
        let Ok(target) = fs::read_link(entry.path()) else {
            continue;
        };
        let target = target.to_string_lossy();
        if target.starts_with('/') {
            let info = format!("/proc/{pid}/fdinfo/{}", entry.file_name().to_string_lossy());
            let mode = fs::read_to_string(info)
                .ok()
                .as_deref()
                .and_then(procfs::parse_fd_mode)
                .unwrap_or(0);
            files.push(OpenFile {
                path: target.into_owned(),
                mode,
            });
        }
    }
    Ok(())
}

/// Collects the socket inodes `pid` has open without touching `/proc/{pid}/fdinfo`.
fn add_socket_inodes(pid: u32, inodes: &mut HashSet<u64>) -> io::Result<()> {
    for entry in fs::read_dir(format!("/proc/{pid}/fd"))?.flatten() {
        let Ok(target) = fs::read_link(entry.path()) else {
            continue;
        };
        let target = target.to_string_lossy();
        if let Some(inode) = target
            .strip_prefix("socket:[")
            .and_then(|rest| rest.strip_suffix(']'))
            .and_then(|inode| inode.parse().ok())
        {
            inodes.insert(inode);
        }
    }
    Ok(())
}

/// The network sockets among `inodes`, which are of a process in the network namespace of
/// `pid`. Other sockets, local to the machine, are in tables of their own.
fn sockets_of(pid: u32, inodes: &HashSet<u64>) -> Vec<Socket> {
    let mut found: HashMap<u64, Socket> = HashMap::new();
    for table in ["tcp", "tcp6", "udp", "udp6"] {
        if let Ok(text) = fs::read_to_string(format!("/proc/{pid}/net/{table}")) {
            for socket in procfs::parse_sockets(&text) {
                if inodes.contains(&socket.inode) {
                    found.insert(socket.inode, socket);
                }
            }
        }
    }
    let mut sockets: Vec<Socket> = found.into_values().collect();
    sockets.sort_by_key(|socket| socket.local);
    sockets
}

/// Calls `change` for each thread of `pid`, if it is still the process that started at
/// `start_time`, and returns the first failure. Scheduling is the threads', not the process's.
fn for_each_thread(
    pid: u32,
    start_time: u64,
    change: impl Fn(libc::pid_t) -> io::Result<()>,
) -> io::Result<()> {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat"))?;
    if procfs::parse_stat(&stat).map(|s| s.start_time) != Some(start_time) {
        return Err(io::Error::from_raw_os_error(libc::ESRCH));
    }
    let mut failure = None;
    for task in fs::read_dir(format!("/proc/{pid}/task"))?.flatten() {
        let Some(id) = task.file_name().to_str().and_then(|id| id.parse().ok()) else {
            continue;
        };
        if let Err(error) = change(id)
            && error.raw_os_error() != Some(libc::ESRCH)
        {
            failure.get_or_insert(error);
        }
    }
    failure.map_or(Ok(()), Err)
}

/// Sets the nice value of every thread of the process.
pub fn set_nice(pid: u32, start_time: u64, nice: i32) -> io::Result<()> {
    for_each_thread(pid, start_time, |thread| {
        let id = libc::id_t::try_from(thread).map_err(|_| io::ErrorKind::InvalidInput)?;
        // SAFETY: setpriority takes plain integers and touches no memory of ours.
        if unsafe { libc::setpriority(libc::PRIO_PROCESS, id, nice) } == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    })
}

/// Has every thread of the process run only when nothing else wants the processor, or
/// scheduled normally again.
pub fn set_in_background(pid: u32, start_time: u64, background: bool) -> io::Result<()> {
    let policy = if background {
        libc::SCHED_IDLE
    } else {
        libc::SCHED_OTHER
    };
    for_each_thread(pid, start_time, |thread| {
        let parameters = libc::sched_param { sched_priority: 0 };
        // SAFETY: `parameters` lives through the call, which only reads it.
        if unsafe { libc::sched_setscheduler(thread, policy, &parameters) } == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    })
}

/// Signals `pid` if it still matches `start_time`, avoiding PID-reuse races via a pidfd.
pub fn send_signal(pid: u32, start_time: u64, signal: i32) -> io::Result<()> {
    let pid = libc::pid_t::try_from(pid).map_err(|_| io::Error::from_raw_os_error(libc::ESRCH))?;
    // SAFETY: pidfd_open takes a pid and flags and returns a new descriptor or -1.
    let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    let fd = RawFd::try_from(fd).map_err(|_| io::Error::from_raw_os_error(libc::EBADF))?;
    // SAFETY: the descriptor was just returned by pidfd_open and nothing else owns it.
    let pidfd = unsafe { OwnedFd::from_raw_fd(fd) };

    // Checking start_time after opening the pidfd ensures the pinned process is still the target.
    let stat = fs::read_to_string(format!("/proc/{pid}/stat"))?;
    if procfs::parse_stat(&stat).map(|s| s.start_time) != Some(start_time) {
        return Err(io::Error::from_raw_os_error(libc::ESRCH));
    }

    // SAFETY: pidfd is open for the call; null siginfo makes the kernel fill it in as kill() does.
    let status = unsafe {
        libc::syscall(
            libc::SYS_pidfd_send_signal,
            pidfd.as_raw_fd(),
            signal,
            std::ptr::null::<libc::siginfo_t>(),
            0,
        )
    };
    if status < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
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
}
