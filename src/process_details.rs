//! What the details pane shows of a process, read on a worker while the pane is open, and
//! changing how a process is scheduled or signaling it safely.

use crate::procfs::{self, Scheduling, Socket};
use std::collections::{HashMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, Read};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

/// How many files and threads are listed at most, as a browser can have thousands.
pub const LISTED: usize = 200;

/// Caps scanned `/proc/<pid>/task` entries per refresh so thread-heavy process groups
/// cannot stall the details worker before truncating to [`LISTED`].
pub const MAX_SCANNED_THREADS: usize = 4_096;

/// Caps scanned `/proc/<pid>/fd` entries per refresh so processes with high `RLIMIT_NOFILE`
/// cannot stall the details worker.
pub const MAX_SCANNED_FDS: usize = 4_096;

/// Caps `/proc/<pid>/{cgroup,stat,fdinfo}` reads so unexpectedly large procfs files
/// cannot allocate unbounded heap memory in the details worker.
const MAX_PROC_TEXT_BYTES: u64 = 64 * 1024;

/// Caps streamed `/proc/<pid>/net/{tcp,tcp6,udp,udp6}` table reads per refresh so hosts
/// with tens of thousands of sockets cannot stall or bloat the details worker.
const MAX_NET_TABLE_BYTES: u64 = 4 * 1024 * 1024;

const SCHED_IDLE: u32 = 5;

fn open_proc_file(path: &Path) -> io::Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{} is not a regular file", path.display()),
        ));
    }
    Ok(file)
}

fn read_proc_text(path: impl AsRef<Path>) -> io::Result<String> {
    let file = open_proc_file(path.as_ref())?;
    let mut bytes = Vec::new();
    file.take(MAX_PROC_TEXT_BYTES).read_to_end(&mut bytes)?;
    Ok(String::from_utf8(bytes)
        .unwrap_or_else(|err| String::from_utf8_lossy(err.as_bytes()).into_owned()))
}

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
    if let Some(unit) = read_proc_text(format!("/proc/{first}/cgroup"))
        .ok()
        .as_deref()
        .and_then(unit_of_cgroup)
    {
        details.unit = Some(unit.to_owned());
    }
    if let Ok(text) = read_proc_text(format!("/proc/{first}/stat"))
        && let Some(scheduling) = procfs::parse_scheduling(&text)
    {
        details.nice = scheduling.nice;
        details.in_background = scheduling.policy == SCHED_IDLE;
        details.threads_count += scheduling.threads;
    }
    for &(pid, _) in &pids[1..] {
        details.threads_count += read_proc_text(format!("/proc/{pid}/stat"))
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
    let mut remaining = MAX_SCANNED_THREADS;
    for &(pid, _) in pids {
        if remaining == 0 {
            break;
        }
        add_threads(pid, &mut remaining, &mut threads);
    }
    threads.sort_by_key(|thread: &ThreadInfo| std::cmp::Reverse(thread.ticks));
    threads.truncate(LISTED);
    details.threads = Loaded::Ready(threads);
}

fn read_files(pids: &[(u32, u64)], details: &mut Details) {
    let mut files = Vec::new();
    let mut seen_paths = HashSet::new();
    let mut remaining = MAX_SCANNED_FDS;
    let mut readable = false;
    for &(pid, _) in pids {
        if remaining == 0 {
            break;
        }
        readable |= add_files(pid, &mut remaining, &mut seen_paths, &mut files).is_ok();
    }
    if !readable {
        details.files = Loaded::Denied;
        return;
    }
    files.sort_by(|a: &OpenFile, b: &OpenFile| a.path.cmp(&b.path));
    files.truncate(LISTED);
    details.files = Loaded::Ready(files);
}

fn read_network(pids: &[(u32, u64)], first: u32, details: &mut Details) {
    let mut inodes = HashSet::new();
    let mut remaining = MAX_SCANNED_FDS;
    let mut readable = false;
    for &(pid, _) in pids {
        if remaining == 0 {
            break;
        }
        readable |= add_socket_inodes(pid, &mut remaining, &mut inodes).is_ok();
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
#[expect(unsafe_code, reason = "clock_gettime is only reached through libc")]
fn time_since_boot() -> f64 {
    let mut time = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: clock_gettime writes a timespec into `time`, which lives through the call.
    unsafe { libc::clock_gettime(libc::CLOCK_BOOTTIME, &raw mut time) };
    time.tv_sec as f64 + time.tv_nsec as f64 / 1e9
}

#[expect(
    clippy::case_sensitive_file_extension_comparisons,
    reason = "systemd cgroup unit suffixes are always lowercase"
)]
fn unit_of_cgroup(text: &str) -> Option<&str> {
    let path = text.lines().find_map(|line| line.strip_prefix("0::"))?;
    path.rsplit('/')
        .find(|part| part.ends_with(".service") || part.ends_with(".scope"))
}

fn add_threads(pid: u32, remaining: &mut usize, threads: &mut Vec<ThreadInfo>) {
    let task_dir = format!("/proc/{pid}/task");
    add_threads_from(Path::new(&task_dir), remaining, threads);
}

fn add_threads_from(task_dir: &Path, remaining: &mut usize, threads: &mut Vec<ThreadInfo>) {
    let Ok(tasks) = fs::read_dir(task_dir) else {
        return;
    };
    for task in tasks.flatten() {
        if *remaining == 0 {
            break;
        }
        *remaining -= 1;
        let Some(id) = task.file_name().to_str().and_then(|id| id.parse().ok()) else {
            continue;
        };
        let Ok(stat) = read_proc_text(task.path().join("stat")) else {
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
fn add_files(
    pid: u32,
    remaining: &mut usize,
    seen_paths: &mut HashSet<String>,
    files: &mut Vec<OpenFile>,
) -> io::Result<()> {
    let fd_dir = format!("/proc/{pid}/fd");
    let fdinfo_dir = format!("/proc/{pid}/fdinfo");
    add_files_from(
        Path::new(&fd_dir),
        Path::new(&fdinfo_dir),
        remaining,
        seen_paths,
        files,
    )
}

fn add_files_from(
    fd_dir: &Path,
    fdinfo_dir: &Path,
    remaining: &mut usize,
    seen_paths: &mut HashSet<String>,
    files: &mut Vec<OpenFile>,
) -> io::Result<()> {
    for entry in fs::read_dir(fd_dir)?.flatten() {
        if *remaining == 0 {
            break;
        }
        *remaining -= 1;
        let Ok(target) = fs::read_link(entry.path()) else {
            continue;
        };
        let target = target.to_string_lossy();
        if !target.starts_with('/') || seen_paths.contains(target.as_ref()) {
            continue;
        }
        let path = target.into_owned();
        seen_paths.insert(path.clone());
        let mode = read_proc_text(fdinfo_dir.join(entry.file_name()))
            .ok()
            .as_deref()
            .and_then(procfs::parse_fd_mode)
            .unwrap_or(0);
        files.push(OpenFile { path, mode });
    }
    Ok(())
}

/// Collects the socket inodes `pid` has open without touching `/proc/{pid}/fdinfo`.
fn add_socket_inodes(pid: u32, remaining: &mut usize, inodes: &mut HashSet<u64>) -> io::Result<()> {
    let fd_dir = format!("/proc/{pid}/fd");
    add_socket_inodes_from(Path::new(&fd_dir), remaining, inodes)
}

fn add_socket_inodes_from(
    fd_dir: &Path,
    remaining: &mut usize,
    inodes: &mut HashSet<u64>,
) -> io::Result<()> {
    for entry in fs::read_dir(fd_dir)?.flatten() {
        if *remaining == 0 {
            break;
        }
        *remaining -= 1;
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
        let path = format!("/proc/{pid}/net/{table}");
        collect_matching_sockets(Path::new(&path), inodes, MAX_NET_TABLE_BYTES, &mut found);
        if found.len() == inodes.len() {
            break;
        }
    }
    let mut sockets: Vec<Socket> = found.into_values().collect();
    sockets.sort_by_key(|socket| socket.local);
    sockets
}

fn collect_matching_sockets(
    path: &Path,
    inodes: &HashSet<u64>,
    max_bytes: u64,
    found: &mut HashMap<u64, Socket>,
) {
    let Ok(file) = open_proc_file(path) else {
        return;
    };
    let mut reader = io::BufReader::new(file.take(max_bytes));
    let mut line = String::new();
    if !matches!(reader.read_line(&mut line), Ok(n) if n > 0) {
        return;
    }
    loop {
        line.clear();
        let Ok(read) = reader.read_line(&mut line) else {
            break;
        };
        if read == 0 {
            break;
        }
        if !line.ends_with('\n') && reader.get_ref().limit() == 0 {
            break;
        }
        if let Some(socket) = procfs::parse_socket_line(&line)
            && inodes.contains(&socket.inode)
        {
            found.insert(socket.inode, socket);
            if found.len() == inodes.len() {
                break;
            }
        }
    }
}

/// Calls `change` for each thread of `pid`, if it is still the process that started at
/// `start_time`, and returns the first failure. Scheduling is the threads', not the process's.
fn for_each_thread(
    pid: u32,
    start_time: u64,
    change: impl Fn(libc::pid_t) -> io::Result<()>,
) -> io::Result<()> {
    let stat = read_proc_text(format!("/proc/{pid}/stat"))?;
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
#[expect(unsafe_code, reason = "setpriority is only reached through libc")]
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
#[expect(
    unsafe_code,
    reason = "sched_setscheduler is only reached through libc"
)]
pub fn set_in_background(pid: u32, start_time: u64, background: bool) -> io::Result<()> {
    let policy = if background {
        libc::SCHED_IDLE
    } else {
        libc::SCHED_OTHER
    };
    for_each_thread(pid, start_time, |thread| {
        let parameters = libc::sched_param { sched_priority: 0 };
        // SAFETY: `parameters` lives through the call, which only reads it.
        if unsafe { libc::sched_setscheduler(thread, policy, &raw const parameters) } == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    })
}

/// Signals `pid` if it still matches `start_time`, avoiding PID-reuse races via a pidfd.
#[expect(unsafe_code, reason = "pidfd syscalls are only reached through libc")]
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
    let stat = read_proc_text(format!("/proc/{pid}/stat"))?;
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
mod tests;
