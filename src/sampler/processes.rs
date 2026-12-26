use super::io_read::{parse_pid, proc_file, proc_path, push_u32, read_text, set_proc_pid};
use super::{App, ProcessMetrics, ProcessSample, Sampler};
use crate::procfs;
use meridian_desktop::apps;
use std::collections::{HashMap, HashSet};
use std::ffi::CStr;
use std::fs::{self, File};
use std::io::{self, Read};
use std::mem::MaybeUninit;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How long the list of installed apps is kept before a process started from one it does
/// not have makes it read again.
const APPS_KEPT: Duration = Duration::from_secs(10);

/// Every how many readings a process's open files are looked through again for clients of
/// a graphics card, if their number has changed. Looking costs a system call per file, most
/// of what reading the processes would cost otherwise, so a client opened in between shows
/// up to this many readings late; one that closes is noticed at once.
const GPU_CLIENTS_RESCANNED: u64 = 5;

/// After how many readings the open files are looked through again even though their number
/// is the same, in case one was closed and a client opened in its place.
const GPU_CLIENTS_KEPT: u64 = 30;

/// Caps `/proc/<pid>/cmdline` and `/proc/<pid>/environ` reads so processes with
/// multi-megabyte arguments or environments cannot bloat the persistent scratch buffer.
pub(super) const MAX_PROC_BYTES: u64 = 64 * 1024;

/// Nanoseconds each kind of engine spent on a process's work, by card and engine, with how
/// many engines of the kind there are.
type Engines = HashMap<String, (u64, u64)>;

/// What is remembered of a process between readings.
pub(super) struct Tracked {
    start_time: u64,
    ticks: u64,
    io: Option<u64>,
    io_denied: bool,
    engines: Engines,
    /// The files the process has open as clients of a graphics card, when last looked.
    gpu_fds: Vec<u32>,
    /// How many files the process had open when last looked, and the reading that looked.
    fd_count: u64,
    fds_looked: u64,
    fds_denied: bool,
    name: Arc<str>,
    pub(super) command: Arc<str>,
    uid: u32,
    user: Arc<str>,
    app: Option<Arc<App>>,
    /// Whether the app has been looked for again since the process was first seen.
    app_settled: bool,
    generation: u64,
}

impl Tracked {
    /// Whether the process may have opened or closed files since they were last looked
    /// through, and if so, notes that they are being looked through now.
    fn files_changed(&mut self, prefix: usize, generation: u64, path: &mut String) -> bool {
        // Kernels before 6.2 count no files here, and give 0.
        let count = fs::metadata(proc_file(path, prefix, "fd")).map_or(0, |fds| fds.len());
        let changed = count == 0
            || count != self.fd_count
            || generation - self.fds_looked >= GPU_CLIENTS_KEPT;
        if changed {
            self.fd_count = count;
            self.fds_looked = generation;
        }
        changed
    }
}

impl Sampler {
    pub(super) fn read_processes(
        &mut self,
        now: Instant,
        metrics: ProcessMetrics,
    ) -> (Vec<ProcessSample>, u64) {
        let seconds = elapsed_seconds(&mut self.processes_at, now);
        let io_seconds = if metrics.disk {
            elapsed_seconds(&mut self.io_at, now)
        } else {
            self.io_at = None;
            None
        };
        let gpu_seconds = if metrics.gpu {
            elapsed_seconds(&mut self.gpu_at, now)
        } else {
            self.gpu_at = None;
            None
        };
        self.generation += 1;
        let cpus = self.cpu.len().saturating_sub(1).max(1) as f64;

        let Ok(entries) = fs::read_dir("/proc") else {
            return (Vec::new(), 0);
        };
        let mut samples = Vec::with_capacity(self.processes.len());
        let mut clients = HashSet::new();
        let mut total_pids = 0u64;
        self.engine_use.clear();
        for entry in entries.flatten() {
            let Some(pid) = parse_pid(entry.file_name().as_bytes()) else {
                continue;
            };
            total_pids += 1;
            if let Some(sample) = self.read_single_process(
                pid,
                seconds,
                io_seconds,
                gpu_seconds,
                cpus,
                metrics,
                &mut clients,
            ) {
                samples.push(sample);
            }
        }

        let generation = self.generation;
        self.processes.retain(|_, t| t.generation == generation);
        (samples, total_pids)
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "internal per-process sampler sharing precomputed intervals and scratch sets"
    )]
    fn read_single_process(
        &mut self,
        pid: u32,
        seconds: Option<f64>,
        io_seconds: Option<f64>,
        gpu_seconds: Option<f64>,
        cpus: f64,
        metrics: ProcessMetrics,
        clients: &mut HashSet<(String, u64)>,
    ) -> Option<ProcessSample> {
        let prefix = set_proc_pid(&mut self.path, pid);
        // Processes come and go between listing the directory and reading their files;
        // one that has gone is skipped.
        read_text(proc_file(&mut self.path, prefix, "stat"), &mut self.stat).ok()?;
        let stat = procfs::parse_stat(&self.stat)?;
        if stat.kernel_thread {
            return None;
        }

        let known = self
            .processes
            .get(&pid)
            .is_some_and(|t| t.start_time == stat.start_time);
        if !known {
            let tracked = track(
                prefix,
                &stat,
                &mut self.path,
                &mut self.text,
                &mut self.bytes,
                &mut self.users,
            )?;
            self.processes.insert(pid, tracked);
        }
        let tracked = self.processes.get_mut(&pid)?;
        tracked.generation = self.generation;
        if !tracked.app_settled {
            // A desktop moves an app it starts into a unit of its own once it has
            // started it, which the first look may come before.
            tracked.app_settled = known;
            let program = tracked.name.clone();
            tracked.app = app_of(
                prefix,
                &program,
                &mut self.path,
                &mut self.text,
                &mut self.bytes,
                &mut self.apps,
            );
        }

        let cpu = match seconds {
            Some(s) if known => {
                let ticks = stat.ticks.saturating_sub(tracked.ticks) as f64;
                (ticks / self.ticks_per_second / s / cpus * 100.0).min(100.0)
            }
            _ => 0.0,
        };
        tracked.ticks = stat.ticks;

        let memory = if metrics.memory {
            read_text(proc_file(&mut self.path, prefix, "statm"), &mut self.text)
                .ok()
                .and_then(|()| procfs::parse_statm(&self.text))
                .map_or(0, |(resident, shared)| {
                    resident.saturating_sub(shared) * self.page_size
                })
        } else {
            0
        };

        let disk = if metrics.disk {
            read_process_disk(tracked, prefix, io_seconds, &mut self.path, &mut self.text)
        } else {
            None
        };

        let gpu = if metrics.gpu {
            let mut ctx = GpuReadCtx {
                generation: self.generation,
                seconds: gpu_seconds,
                path: &mut self.path,
                text: &mut self.text,
                clients,
                engine_use: &mut self.engine_use,
            };
            read_process_gpu(tracked, pid, prefix, known, &mut ctx)
        } else {
            None
        };

        Some(ProcessSample {
            pid,
            ppid: stat.ppid,
            start_time: stat.start_time,
            app: tracked.app.clone(),
            name: tracked.name.clone(),
            command: tracked.command.clone(),
            uid: tracked.uid,
            user: tracked.user.clone(),
            cpu,
            memory,
            disk,
            gpu,
            stopped: matches!(stat.state, 'T' | 't'),
        })
    }
}

fn elapsed_seconds(slot: &mut Option<Instant>, now: Instant) -> Option<f64> {
    let seconds = slot
        .map(|at| now.duration_since(at).as_secs_f64())
        .filter(|s| *s > 0.0);
    *slot = Some(now);
    seconds
}

fn read_process_disk(
    tracked: &mut Tracked,
    prefix: usize,
    seconds: Option<f64>,
    path: &mut String,
    text: &mut String,
) -> Option<u64> {
    if tracked.io_denied {
        return None;
    }
    match read_text(proc_file(path, prefix, "io"), text) {
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
            tracked.io_denied = true;
            None
        }
        Err(_) => None,
        Ok(()) => procfs::parse_io(text).map(|(read, written)| {
            let total = read + written;
            let before = tracked.io.replace(total);
            match (before, seconds) {
                (Some(before), Some(s)) => (total.saturating_sub(before) as f64 / s) as u64,
                _ => 0,
            }
        }),
    }
}

struct GpuReadCtx<'a> {
    generation: u64,
    seconds: Option<f64>,
    path: &'a mut String,
    text: &'a mut String,
    clients: &'a mut HashSet<(String, u64)>,
    engine_use: &'a mut HashMap<String, f64>,
}

fn read_process_gpu(
    tracked: &mut Tracked,
    pid: u32,
    prefix: usize,
    known: bool,
    ctx: &mut GpuReadCtx<'_>,
) -> Option<f64> {
    if tracked.fds_denied {
        return None;
    }
    // Staggered by pid, so each reading looks through a share of the processes.
    let turn = !known || (ctx.generation + u64::from(pid)).is_multiple_of(GPU_CLIENTS_RESCANNED);
    let rescan = turn && tracked.files_changed(prefix, ctx.generation, ctx.path);
    match gpu_engines(
        pid,
        &mut tracked.gpu_fds,
        rescan,
        ctx.path,
        ctx.text,
        ctx.clients,
    ) {
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
            tracked.fds_denied = true;
            None
        }
        Err(_) => Some(0.0),
        Ok(engines) => {
            let mut busiest: f64 = 0.0;
            if let Some(s) = ctx.seconds.filter(|_| known) {
                for (key, &(ns, capacity)) in &engines {
                    let before = tracked.engines.get(key).map_or(ns, |b| b.0);
                    let share = ns.saturating_sub(before) as f64 / (s * 1e7 * capacity as f64);
                    busiest = busiest.max(share);
                    if share > 0.0 {
                        *ctx.engine_use.entry(key.clone()).or_insert(0.0) += share;
                    }
                }
            }
            let busiest = busiest.min(100.0);
            tracked.engines = engines;
            Some(busiest)
        }
    }
}

fn read_proc_bytes(path: &str, bytes: &mut Vec<u8>) -> io::Result<()> {
    bytes.clear();
    let result = File::open(path).and_then(|file| {
        file.take(MAX_PROC_BYTES).read_to_end(bytes)?;
        Ok(())
    });
    if result.is_err() {
        bytes.clear();
    }
    result
}

/// What stays the same for the life of a process, read when it is first seen.
pub(super) fn track(
    prefix: usize,
    stat: &procfs::Stat<'_>,
    path: &mut String,
    text: &mut String,
    bytes: &mut Vec<u8>,
    users: &mut HashMap<u32, Arc<str>>,
) -> Option<Tracked> {
    read_text(proc_file(path, prefix, "status"), text).ok()?;
    let uid = procfs::parse_status_uid(text)?;
    if read_proc_bytes(proc_file(path, prefix, "cmdline"), bytes).is_err() {
        bytes.clear();
    }
    let user = users
        .entry(uid)
        .or_insert_with(|| user_name(uid).unwrap_or_else(|| uid.to_string()).into())
        .clone();
    Some(Tracked {
        start_time: stat.start_time,
        ticks: stat.ticks,
        io: None,
        io_denied: false,
        engines: HashMap::new(),
        gpu_fds: Vec::new(),
        fd_count: 0,
        fds_looked: 0,
        fds_denied: false,
        name: procfs::display_name(stat.comm, bytes).into(),
        command: procfs::command_line(bytes).into(),
        uid,
        user,
        app: None,
        app_settled: false,
        generation: 0,
    })
}

/// Upper bound on `/proc/<pid>/fd` entries inspected per process during a GPU
/// client rescan so high-fd processes cannot stall a sampler tick.
pub(super) const MAX_GPU_FD_SCAN: usize = 4096;

pub(super) fn scan_drm_fds_in(
    fd_dir: &Path,
    limit: usize,
    mut on_drm_fd: impl FnMut(u32),
) -> io::Result<usize> {
    let mut scanned = 0;
    for entry in fs::read_dir(fd_dir)?.flatten().take(limit) {
        scanned += 1;
        let Ok(target) = fs::read_link(entry.path()) else {
            continue;
        };
        if !target.as_os_str().as_bytes().starts_with(b"/dev/dri/") {
            continue;
        }
        let Some(fd) = entry.file_name().to_str().and_then(|n| n.parse().ok()) else {
            continue;
        };
        on_drm_fd(fd);
    }
    Ok(scanned)
}

/// The time each kind of engine of each card has spent on the work of the process, by card
/// and engine. A client of a card that an earlier process shares, having started this one
/// or been started by it, is left to that process, which then has all of its time.
///
/// Reads only the clients in `fds` unless told to `rescan`, or one of them is no longer a
/// client; then it looks through open files of the process up to `MAX_GPU_FD_SCAN` and
/// puts the clients found in `fds`.
pub(super) fn gpu_engines(
    pid: u32,
    fds: &mut Vec<u32>,
    rescan: bool,
    path: &mut String,
    text: &mut String,
    clients: &mut HashSet<(String, u64)>,
) -> io::Result<Engines> {
    if !rescan && let Some(engines) = client_engines(pid, fds, path, text, clients) {
        return Ok(engines);
    }
    fds.clear();
    let mut engines = Engines::new();
    let fd_dir = PathBuf::from(proc_path(path, pid, "fd"));
    scan_drm_fds_in(&fd_dir, MAX_GPU_FD_SCAN, |fd| {
        if add_client(pid, fd, &mut engines, &mut Vec::new(), path, text, clients).is_some() {
            fds.push(fd);
        }
    })?;
    Ok(engines)
}

/// The engines of the clients open as `fds`, or `None`, claiming none of them, when one is
/// no longer a client.
fn client_engines(
    pid: u32,
    fds: &[u32],
    path: &mut String,
    text: &mut String,
    clients: &mut HashSet<(String, u64)>,
) -> Option<Engines> {
    let mut engines = Engines::new();
    let mut claimed = Vec::new();
    for &fd in fds {
        if add_client(pid, fd, &mut engines, &mut claimed, path, text, clients).is_none() {
            for client in &claimed {
                clients.remove(client);
            }
            return None;
        }
    }
    Some(engines)
}

/// Adds the time of the client open as `fd` to `engines`, unless an earlier process has
/// claimed the client, and notes it in `claimed` if not. `None` if `fd` is not a client.
fn add_client(
    pid: u32,
    fd: u32,
    engines: &mut Engines,
    claimed: &mut Vec<(String, u64)>,
    path: &mut String,
    text: &mut String,
    clients: &mut HashSet<(String, u64)>,
) -> Option<()> {
    path.clear();
    path.push_str("/proc/");
    push_u32(path, pid);
    path.push_str("/fdinfo/");
    push_u32(path, fd);
    read_text(&*path, text).ok()?;
    let client = procfs::parse_drm_fdinfo(text)?;
    let key = (client.pdev.to_owned(), client.id);
    if clients.contains(&key) {
        return Some(());
    }
    for (engine, ns, capacity) in client.engines {
        let total = engines
            .entry(format!("{} {engine}", client.pdev))
            .or_insert((0, capacity));
        total.0 += ns;
    }
    clients.insert(key.clone());
    claimed.push(key);
    Some(())
}

/// The app a process is part of: the one its unit is named after, else the desktop file
/// recorded in `GIO_LAUNCHED_DESKTOP_FILE`, else a visible desktop entry matching its program.
pub(super) fn app_of(
    prefix: usize,
    program: &str,
    path: &mut String,
    text: &mut String,
    bytes: &mut Vec<u8>,
    apps: &mut AppIndex,
) -> Option<Arc<App>> {
    if read_text(proc_file(path, prefix, "cgroup"), text).is_ok() {
        if let Some(app) = procfs::cgroup_app_ids(text)
            .iter()
            .find_map(|id| apps.find(id, false))
        {
            return Some(app);
        }
        if procfs::is_system_cgroup(text) {
            return None;
        }
    }
    // Only its owner, and root, may read the environment of a process.
    read_proc_bytes(proc_file(path, prefix, "environ"), bytes).ok()?;
    if let Some(file) = procfs::launched_desktop_file(bytes) {
        let id = Path::new(file).file_stem()?.to_str()?;
        if let Some(app) = apps.find(id, true) {
            return Some(app);
        }
    }
    apps.find_program(program)
}

/// The installed apps by desktop file name, `None` for those a launcher does not show.
#[derive(Default)]
pub(super) struct AppIndex {
    apps: HashMap<String, Option<Arc<App>>>,
    /// The apps by the name of the program they run, where that program is theirs alone.
    programs: HashMap<String, Arc<App>>,
    read_at: Option<Instant>,
}

impl AppIndex {
    /// The app of the desktop file `id` names, without ".desktop". A process `launched`
    /// from a desktop file the index does not have may be from an app installed since it
    /// was read, so it is read again, though not more often than every [`APPS_KEPT`].
    fn find(&mut self, id: &str, launched: bool) -> Option<Arc<App>> {
        let file = format!("{id}.desktop");
        let stale = self.read_at.is_none_or(|at| {
            launched && !self.apps.contains_key(&file) && at.elapsed() > APPS_KEPT
        });
        if stale {
            self.read();
        }
        self.apps.get(&file).cloned().flatten()
    }

    fn find_program(&mut self, program: &str) -> Option<Arc<App>> {
        if self.read_at.is_none() {
            self.read();
        }
        self.programs.get(program).cloned()
    }

    fn read(&mut self) {
        // Shells, interpreters, and launchers run many apps and name none of them.
        const SHARED: [&str; 15] = [
            "sh", "bash", "dash", "zsh", "fish", "env", "python", "python3", "perl", "ruby",
            "node", "gjs", "java", "flatpak", "wine",
        ];
        self.apps.clear();
        self.programs.clear();
        let mut entries = apps::all();
        entries.sort_by(|a, b| a.id().cmp(b.id()));
        for entry in entries {
            let file = entry.id();
            let app = entry.shows().then(|| {
                let name = entry.name();
                let icon = entry
                    .string("Icon")
                    .filter(|icon| !icon.is_empty())
                    .map(|icon| Arc::from(icon.as_str()));
                Arc::new(App {
                    id: Arc::from(entry.app_id()),
                    name: Arc::from(if name.is_empty() {
                        entry.app_id()
                    } else {
                        name.as_str()
                    }),
                    icon,
                })
            });
            let program = entry
                .program()
                .map(|p| p.rsplit('/').next().unwrap_or(&p).to_owned());
            if let Some(app) = &app
                && let Some(program) = program.as_deref()
                && !SHARED.contains(&program)
            {
                self.programs
                    .entry(program.to_owned())
                    .or_insert_with(|| app.clone());
            }
            self.apps.insert(file.to_owned(), app);
        }
        self.read_at = Some(Instant::now());
    }
}

/// The login name of `uid`, through NSS, so users from systemd-homed or a directory
/// service are named too.
#[expect(unsafe_code, reason = "getpwuid_r is only reached through libc")]
fn user_name(uid: u32) -> Option<String> {
    let mut buffer = vec![0u8; 1024];
    loop {
        let mut entry = MaybeUninit::<libc::passwd>::uninit();
        let mut found: *mut libc::passwd = std::ptr::null_mut();
        // SAFETY: every pointer is to memory of the given size that lives through the
        // call; getpwuid_r stores strings in `buffer` and points `found` at `entry`.
        let status = unsafe {
            libc::getpwuid_r(
                uid,
                entry.as_mut_ptr(),
                buffer.as_mut_ptr().cast(),
                buffer.len(),
                &raw mut found,
            )
        };
        if status == libc::ERANGE && buffer.len() < 1 << 20 {
            buffer.resize(buffer.len() * 2, 0);
            continue;
        }
        if status != 0 || found.is_null() {
            return None;
        }
        // SAFETY: `found` points at `entry`, filled in, whose name points into `buffer`;
        // both are alive here.
        let name = unsafe { CStr::from_ptr((*found).pw_name) };
        return Some(name.to_string_lossy().into_owned());
    }
}
