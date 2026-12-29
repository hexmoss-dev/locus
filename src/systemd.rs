//! Asks systemd about services over D-Bus and tells it to start and stop them. The calls
//! block, so everything here runs on a worker; nothing touches a widget.

use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::io::{self, Read};
use std::os::fd::{AsRawFd, RawFd};
use std::path::Path;
use std::process::{ChildStderr, ChildStdout, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use zbus::proxy::MethodFlags;
use zbus::{Connection, OwnedObjectPath, OwnedVariant, Proxy};

const SERVICE: &str = "org.freedesktop.systemd1";
const PATH: &str = "/org/freedesktop/systemd1";
const MANAGER: &str = "org.freedesktop.systemd1.Manager";
const UNIT: &str = "org.freedesktop.systemd1.Unit";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

static SYSTEM_BUS: Mutex<Option<Connection>> = Mutex::new(None);
static SESSION_BUS: Mutex<Option<Connection>> = Mutex::new(None);

/// Failure communicating with systemd over D-Bus or reading its journal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SystemdError {
    Bus(String),
    Journal(String),
}

impl fmt::Display for SystemdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bus(detail) | Self::Journal(detail) => f.write_str(detail),
        }
    }
}

impl std::error::Error for SystemdError {}

impl From<zbus::Error> for SystemdError {
    fn from(error: zbus::Error) -> Self {
        Self::Bus(error.to_string())
    }
}

impl From<io::Error> for SystemdError {
    fn from(error: io::Error) -> Self {
        Self::Journal(error.to_string())
    }
}

/// Which instance of systemd: the machine's, or the one running the user's session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Scope {
    System,
    User,
}

impl Scope {
    pub fn connect(self) -> Result<Connection, SystemdError> {
        let slot = match self {
            Scope::System => &SYSTEM_BUS,
            Scope::User => &SESSION_BUS,
        };
        {
            let guard = slot
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some(conn) = guard.as_ref()
                && !conn.is_closed()
            {
                return Ok(conn.clone());
            }
        }
        let fresh = zbus::block_on(async {
            match self {
                Scope::System => Connection::system().await,
                Scope::User => Connection::session().await,
            }
        })?;
        let mut guard = slot
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *guard = Some(fresh.clone());
        Ok(fresh)
    }
}

/// Whether the machine runs on systemd; it leaves this directory for programs to look for.
pub fn is_running() -> bool {
    Path::new("/run/systemd/system").is_dir()
}

/// What systemd says of a service.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ServiceState {
    pub name: String,
    pub description: String,
    /// `active`, `failed`, `inactive`, `activating` or `deactivating`.
    pub active: String,
    /// What the service is doing within that, such as `running` or `exited`.
    pub sub: String,
    /// `enabled`, `disabled`, `static`, `masked` and so on; empty where it has no unit file.
    pub file_state: String,
}

/// Details of one service unit loaded from systemd.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ServiceDetails {
    pub fragment_path: String,
    pub main_pid: u32,
    pub memory_current: Option<u64>,
    pub start_time: Option<Duration>,
    pub active_since_usec: u64,
    pub triggered_by: Vec<String>,
    pub requires: Vec<String>,
    pub wants: Vec<String>,
}

type UnitFileTuple = (String, String);
type UnitTuple = (
    String,
    String,
    String,
    String,
    String,
    String,
    OwnedObjectPath,
    u32,
    String,
    OwnedObjectPath,
);

async fn proxy<'a>(
    connection: &'a Connection,
    path: &'a str,
    interface: &'a str,
) -> Result<Proxy<'a>, SystemdError> {
    Proxy::new(connection, SERVICE, path, interface)
        .await
        .map_err(SystemdError::from)
}

/// The services loaded and those with a unit file, the name of each once.
pub fn list_services(scope: Scope) -> Result<Vec<ServiceState>, SystemdError> {
    let connection = scope.connect()?;
    zbus::block_on(async {
        let manager = proxy(&connection, PATH, MANAGER).await?;
        let files: Vec<UnitFileTuple> = manager.call("ListUnitFiles", &()).await?;
        let mut file_states: HashMap<String, String> = HashMap::new();
        for (path, state) in files {
            if let Some(name) = Path::new(&path).file_name().and_then(|name| name.to_str())
                && name.ends_with(".service")
            {
                file_states.insert(name.to_owned(), state);
            }
        }

        let units: Vec<UnitTuple> = manager.call("ListUnits", &()).await?;
        let mut services: HashMap<String, ServiceState> = HashMap::new();
        for (name, description, load, active, sub, ..) in units {
            if !name.ends_with(".service") || (load == "not-found" && active == "inactive") {
                continue;
            }
            let file_state = file_states
                .get(&name)
                .or_else(|| file_states.get(&template_of(&name)))
                .cloned()
                .unwrap_or_default();
            services.insert(
                name.clone(),
                ServiceState {
                    name,
                    description,
                    active,
                    sub,
                    file_state,
                },
            );
        }
        for (name, file_state) in file_states {
            // A template is not itself a service, only its instances are.
            if !name.ends_with("@.service") {
                services
                    .entry(name.clone())
                    .or_insert_with(|| ServiceState {
                        description: name.trim_end_matches(".service").to_owned(),
                        name,
                        active: "inactive".to_owned(),
                        sub: "dead".to_owned(),
                        file_state,
                    });
            }
        }
        Ok(services.into_values().collect())
    })
}

/// The template a unit is an instance of: `getty@.service` for `getty@tty1.service`.
fn template_of(name: &str) -> String {
    match name.split_once('@') {
        Some((template, _)) => format!("{template}@.service"),
        None => name.to_owned(),
    }
}

/// Bytes of memory each service currently uses, by unit name, from its control group.
pub fn read_usage(scope: Scope) -> HashMap<String, u64> {
    let mut usage = HashMap::new();
    add_usage(Path::new("/sys/fs/cgroup"), scope, false, 0, &mut usage);
    usage
}

#[expect(
    clippy::case_sensitive_file_extension_comparisons,
    reason = "systemd cgroup slice and service suffixes are always lowercase"
)]
fn add_usage(
    directory: &Path,
    scope: Scope,
    in_user_manager: bool,
    depth: usize,
    usage: &mut HashMap<String, u64>,
) {
    if depth > 6 {
        return;
    }
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        let path = entry.path();
        let is_manager = name.starts_with("user@") && name.ends_with(".service");
        if name.ends_with(".slice") {
            if scope == Scope::User && !in_user_manager && !name.starts_with("user") {
                continue;
            }
            add_usage(&path, scope, in_user_manager, depth + 1, usage);
        } else if is_manager && scope == Scope::User {
            add_usage(&path, scope, true, depth + 1, usage);
        }
        let ours = in_user_manager == (scope == Scope::User);
        if name.ends_with(".service") && ours {
            let memory = fs::read_to_string(path.join("memory.current"))
                .ok()
                .and_then(|text| text.trim().parse().ok())
                .unwrap_or(0);
            usage.insert(name.to_owned(), memory);
        }
    }
}

/// A change to make to a service.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Start,
    Stop,
    Restart,
    Enable,
    Disable,
}

type UnitFileChange = (String, String, String);
type EnableUnitReply = (bool, Vec<UnitFileChange>);

/// Does `action` to `name`. A change to the machine's services may ask the user to
/// authenticate.
pub fn perform(scope: Scope, name: &str, action: Action) -> Result<(), SystemdError> {
    let connection = scope.connect()?;
    zbus::block_on(async {
        let manager = proxy(&connection, PATH, MANAGER).await?;
        let ask = MethodFlags::ALLOW_INTERACTIVE_AUTH;
        let method = match action {
            Action::Start => "StartUnit",
            Action::Stop => "StopUnit",
            Action::Restart => "RestartUnit",
            Action::Enable => {
                let _: Option<EnableUnitReply> = manager
                    .call_with_flags("EnableUnitFiles", ask, &(vec![name], false, true))
                    .await?;
                let _: Option<()> = manager.call_with_flags("Reload", ask, &()).await?;
                return Ok(());
            }
            Action::Disable => {
                let _: Option<Vec<UnitFileChange>> = manager
                    .call_with_flags("DisableUnitFiles", ask, &(vec![name], false))
                    .await?;
                let _: Option<()> = manager.call_with_flags("Reload", ask, &()).await?;
                return Ok(());
            }
        };
        let _: Option<OwnedObjectPath> = manager
            .call_with_flags(method, ask, &(name, "replace"))
            .await?;
        Ok(())
    })
}

async fn properties_of(
    connection: &Connection,
    path: &str,
    interface: &str,
) -> Result<HashMap<String, OwnedVariant>, SystemdError> {
    let props = proxy(connection, path, PROPERTIES).await?;
    props
        .call("GetAll", &(interface,))
        .await
        .map_err(SystemdError::from)
}

fn prop_u64(properties: &HashMap<String, OwnedVariant>, key: &str) -> u64 {
    properties
        .get(key)
        .and_then(|value| u64::try_from(value).ok())
        .unwrap_or(0)
}

fn prop_u32(properties: &HashMap<String, OwnedVariant>, key: &str) -> u32 {
    properties
        .get(key)
        .and_then(|value| u32::try_from(value).ok())
        .unwrap_or(0)
}

fn prop_str(properties: &HashMap<String, OwnedVariant>, key: &str) -> String {
    properties
        .get(key)
        .and_then(|value| <&str>::try_from(value).ok())
        .unwrap_or_default()
        .to_owned()
}

fn prop_strings(properties: &HashMap<String, OwnedVariant>, key: &str) -> Vec<String> {
    properties
        .get(key)
        .and_then(|value| Vec::<String>::try_from(value.try_clone().ok()?).ok())
        .unwrap_or_default()
}

/// How long a unit took to come up, where it has come up.
fn start_time(properties: &HashMap<String, OwnedVariant>) -> Option<Duration> {
    let began = prop_u64(properties, "InactiveExitTimestampMonotonic");
    let ended = prop_u64(properties, "ActiveEnterTimestampMonotonic");
    (began > 0 && ended > began).then(|| Duration::from_micros(ended - began))
}

/// Reads detailed unit + service properties for the details pane.
pub fn read_details(scope: Scope, name: &str) -> Result<ServiceDetails, SystemdError> {
    let connection = scope.connect()?;
    zbus::block_on(async {
        let manager = proxy(&connection, PATH, MANAGER).await?;
        let path: OwnedObjectPath = manager.call("LoadUnit", &(name,)).await?;
        let unit = properties_of(&connection, path.as_str(), UNIT).await?;
        let service = properties_of(
            &connection,
            path.as_str(),
            "org.freedesktop.systemd1.Service",
        )
        .await
        .unwrap_or_default();
        let raw_mem = prop_u64(&service, "MemoryCurrent");
        let memory_current = (raw_mem > 0 && raw_mem != u64::MAX).then_some(raw_mem);
        Ok(ServiceDetails {
            fragment_path: prop_str(&unit, "FragmentPath"),
            main_pid: prop_u32(&service, "MainPID"),
            memory_current,
            start_time: start_time(&unit),
            active_since_usec: prop_u64(&unit, "ActiveEnterTimestamp"),
            triggered_by: prop_strings(&unit, "TriggeredBy"),
            requires: prop_strings(&unit, "Requires"),
            wants: prop_strings(&unit, "Wants"),
        })
    })
}

async fn prop_get_u64(
    connection: &Connection,
    path: &str,
    interface: &str,
    property: &str,
) -> Option<u64> {
    let reply = connection
        .call_method(
            Some(SERVICE),
            path,
            Some(PROPERTIES),
            "Get",
            &(interface, property),
        )
        .await
        .ok()?;
    let value: OwnedVariant = reply.body().deserialize().ok()?;
    u64::try_from(&value).ok()
}

async fn unit_boot_duration(connection: &Connection, path: &str, finish: u64) -> Option<Duration> {
    let ended = prop_get_u64(connection, path, UNIT, "ActiveEnterTimestampMonotonic").await?;
    if ended == 0 || (finish > 0 && ended > finish) {
        return None;
    }
    let began = prop_get_u64(connection, path, UNIT, "InactiveExitTimestampMonotonic").await?;
    (began > 0 && ended > began).then(|| Duration::from_micros(ended - began))
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct BootStamps {
    firmware: u64,
    loader: u64,
    userspace: u64,
    finish: u64,
}

/// How long the last boot took, each part where it was measured.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BootTimes {
    pub firmware: Duration,
    pub loader: Duration,
    pub kernel: Duration,
    pub system: Duration,
    pub session: Duration,
    /// When it happened, in microseconds since the epoch.
    pub at: u64,
}

impl BootTimes {
    pub fn total(&self) -> Duration {
        self.firmware + self.loader + self.kernel + self.system + self.session
    }
}

/// `None` while the machine is still starting. A container has no firmware or kernel of its
/// own, and its first stamp counts from when the machine it runs on started.
fn parts_of(stamps: BootStamps, in_container: bool) -> Option<BootTimes> {
    let micros = Duration::from_micros;
    if stamps.finish == 0 {
        return None;
    }
    let mut times = BootTimes {
        system: micros(stamps.finish.saturating_sub(stamps.userspace)),
        ..BootTimes::default()
    };
    if !in_container {
        times.firmware = micros(stamps.firmware.saturating_sub(stamps.loader));
        times.loader = micros(stamps.loader);
        times.kernel = micros(stamps.userspace);
    }
    Some(times)
}

/// Startup page telemetry fetched over reused system and user D-Bus connections.
#[derive(Debug, Default)]
pub struct StartupTelemetry {
    pub start_times: HashMap<String, Duration>,
    pub boot: Option<BootTimes>,
    pub slowest: Vec<(String, Duration)>,
}

/// Reads autostart unit durations, boot breakdown, and the slowest boot services in one pass,
/// sharing cached bus connections and a single system Manager `GetAll` call.
pub fn read_startup_telemetry(
    autostart_units: &[(String, String)],
    slowest_count: usize,
) -> StartupTelemetry {
    let mut telemetry = StartupTelemetry::default();
    let user_conn = Scope::User.connect().ok();

    if let Some(conn) = &user_conn {
        zbus::block_on(async {
            if let Ok(manager) = proxy(conn, PATH, MANAGER).await {
                for (entry_id, unit) in autostart_units {
                    let Ok(path) = manager
                        .call::<_, _, OwnedObjectPath>("LoadUnit", &(unit.as_str(),))
                        .await
                    else {
                        continue;
                    };
                    if let Some(dur) = unit_boot_duration(conn, path.as_str(), 0).await {
                        telemetry.start_times.insert(entry_id.clone(), dur);
                    }
                }
            }
        });
    }

    let Ok(sys_conn) = Scope::System.connect() else {
        return telemetry;
    };
    zbus::block_on(async {
        let Ok(system_props) = properties_of(&sys_conn, PATH, MANAGER).await else {
            return;
        };
        let finish = prop_u64(&system_props, "FinishTimestampMonotonic");
        let stamps = BootStamps {
            firmware: prop_u64(&system_props, "FirmwareTimestampMonotonic"),
            loader: prop_u64(&system_props, "LoaderTimestampMonotonic"),
            userspace: prop_u64(&system_props, "UserspaceTimestampMonotonic"),
            finish,
        };
        if let Some(mut times) = parts_of(stamps, Path::new("/run/systemd/container").exists()) {
            times.at = prop_u64(&system_props, "UserspaceTimestamp");
            if let Some(conn) = &user_conn
                && let Some(began) =
                    prop_get_u64(conn, PATH, MANAGER, "UserspaceTimestampMonotonic").await
                && let Some(ended) =
                    prop_get_u64(conn, PATH, MANAGER, "FinishTimestampMonotonic").await
            {
                times.session = Duration::from_micros(ended.saturating_sub(began));
            }
            telemetry.boot = Some(times);
        }

        if let Ok(manager) = proxy(&sys_conn, PATH, MANAGER).await
            && let Ok(units) = manager.call::<_, _, Vec<UnitTuple>>("ListUnits", &()).await
        {
            let mut times = Vec::new();
            for (name, _, load, _, _, _, path, ..) in units {
                if !name.ends_with(".service") || load != "loaded" {
                    continue;
                }
                if let Some(time) = unit_boot_duration(&sys_conn, path.as_str(), finish).await {
                    times.push((name, time));
                }
            }
            times.sort_by_key(|(_, time)| std::cmp::Reverse(*time));
            times.truncate(slowest_count);
            telemetry.slowest = times;
        }
    });

    telemetry
}

/// Caps journalctl stdout so multi-megabyte log lines cannot exhaust worker memory.
const MAX_JOURNAL_LOG_BYTES: usize = 2 * 1024 * 1024;
/// Caps journalctl stderr captured for error reporting.
const MAX_JOURNAL_STDERR_BYTES: usize = 16 * 1024;
/// Bounds how long a stalled journalctl invocation can occupy a blocking worker.
const JOURNAL_LOG_TIMEOUT: Duration = Duration::from_secs(5);

#[expect(unsafe_code, reason = "O_NONBLOCK on child pipes requires libc::fcntl")]
fn set_nonblocking(fd: RawFd) -> io::Result<()> {
    // SAFETY: `fd` is an open pipe descriptor owned by the spawned child process.
    let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
    if flags < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: adding O_NONBLOCK preserves the existing status flags on the open pipe.
    if unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[expect(
    unsafe_code,
    reason = "polling child pipes with a deadline requires libc::poll"
)]
fn poll_pipes(
    stdout_fd: Option<RawFd>,
    stderr_fd: Option<RawFd>,
    remaining: Duration,
) -> io::Result<i32> {
    let mut fds = [
        libc::pollfd {
            fd: stdout_fd.unwrap_or(-1),
            events: libc::POLLIN,
            revents: 0,
        },
        libc::pollfd {
            fd: stderr_fd.unwrap_or(-1),
            events: libc::POLLIN,
            revents: 0,
        },
    ];
    let timeout_ms = i32::try_from(remaining.as_millis())
        .unwrap_or(i32::MAX)
        .max(1);
    // SAFETY: `fds` holds 2 initialized `pollfd` structs valid for the call.
    let ready = unsafe { libc::poll(fds.as_mut_ptr(), 2, timeout_ms) };
    if ready < 0 {
        let err = io::Error::last_os_error();
        if err.kind() == io::ErrorKind::Interrupted {
            return Ok(1);
        }
        return Err(err);
    }
    Ok(ready)
}

fn drain_pipe(pipe: &mut impl Read, out: &mut Vec<u8>, limit: usize) -> (bool, bool) {
    let mut chunk = [0_u8; 4096];
    loop {
        match pipe.read(&mut chunk) {
            Ok(0) => return (true, false),
            Ok(read) => {
                let room = limit.saturating_sub(out.len());
                let keep = read.min(room);
                out.extend_from_slice(&chunk[..keep]);
                if read > room {
                    return (false, true);
                }
            }
            Err(err) if err.kind() == io::ErrorKind::Interrupted => {}
            Err(err) if err.kind() == io::ErrorKind::WouldBlock => return (false, false),
            Err(_) => return (true, false),
        }
    }
}

struct PipeCapture {
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    truncated: bool,
    timed_out: bool,
}

fn read_child_pipes(
    mut stdout: Option<ChildStdout>,
    mut stderr: Option<ChildStderr>,
    max_stdout: usize,
    deadline: Instant,
) -> io::Result<PipeCapture> {
    let mut out_bytes = Vec::new();
    let mut err_bytes = Vec::new();
    let mut truncated = false;
    let mut timed_out = false;

    while stdout.is_some() || stderr.is_some() {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            timed_out = true;
            break;
        }
        let ready = poll_pipes(
            stdout.as_ref().map(AsRawFd::as_raw_fd),
            stderr.as_ref().map(AsRawFd::as_raw_fd),
            remaining,
        )?;
        if ready == 0 {
            timed_out = true;
            break;
        }
        if let Some(pipe) = stdout.as_mut() {
            let (eof, overflowed) = drain_pipe(pipe, &mut out_bytes, max_stdout);
            if overflowed {
                truncated = true;
                break;
            }
            if eof {
                stdout = None;
            }
        }
        if let Some(pipe) = stderr.as_mut() {
            let (eof, _) = drain_pipe(pipe, &mut err_bytes, MAX_JOURNAL_STDERR_BYTES);
            if eof {
                stderr = None;
            }
        }
    }

    Ok(PipeCapture {
        stdout: out_bytes,
        stderr: err_bytes,
        truncated,
        timed_out,
    })
}

fn utf8_truncated(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_owned(),
        Err(err) if err.error_len().is_none() => {
            String::from_utf8_lossy(&bytes[..err.valid_up_to()]).into_owned()
        }
        Err(_) => String::from_utf8_lossy(bytes).into_owned(),
    }
}

fn run_command_bounded(
    command: &mut Command,
    max_stdout: usize,
    timeout: Duration,
) -> Result<String, SystemdError> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let capture = (|| {
        if let Some(ref pipe) = stdout {
            set_nonblocking(pipe.as_raw_fd())?;
        }
        if let Some(ref pipe) = stderr {
            set_nonblocking(pipe.as_raw_fd())?;
        }
        read_child_pipes(stdout, stderr, max_stdout, Instant::now() + timeout)
    })();
    let capture = match capture {
        Ok(capture) => capture,
        Err(err) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(err.into());
        }
    };
    if capture.timed_out || capture.truncated {
        let _ = child.kill();
        let _ = child.wait();
        if capture.timed_out {
            return Err(SystemdError::Journal("journalctl timed out".to_owned()));
        }
        return Ok(utf8_truncated(&capture.stdout));
    }

    let status = child.wait()?;
    if !status.success() {
        let detail = String::from_utf8_lossy(&capture.stderr).trim().to_owned();
        let message = if detail.is_empty() {
            format!("journalctl exited with {status}")
        } else {
            detail
        };
        return Err(SystemdError::Journal(message));
    }
    Ok(String::from_utf8_lossy(&capture.stdout).into_owned())
}

/// The last lines the journal has of a service.
pub fn read_log(scope: Scope, name: &str, lines: u32) -> Result<String, SystemdError> {
    let lines = lines.to_string();
    let unit = match scope {
        Scope::System => format!("--unit={name}"),
        Scope::User => format!("--user-unit={name}"),
    };
    let mut command = Command::new("journalctl");
    command.args([
        &unit,
        "--lines",
        &lines,
        "--no-pager",
        "--output=short",
        "--quiet",
    ]);
    run_command_bounded(&mut command, MAX_JOURNAL_LOG_BYTES, JOURNAL_LOG_TIMEOUT)
}

#[cfg(test)]
mod tests;
