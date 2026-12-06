//! Asks systemd about services over D-Bus and tells it to start and stop them. The calls
//! block, so everything here runs on a worker; nothing touches a widget.

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;
use zbus::blocking::{Connection, Proxy};
use zbus::proxy::MethodFlags;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

const SERVICE: &str = "org.freedesktop.systemd1";
const PATH: &str = "/org/freedesktop/systemd1";
const MANAGER: &str = "org.freedesktop.systemd1.Manager";
const UNIT: &str = "org.freedesktop.systemd1.Unit";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

/// Which instance of systemd: the machine's, or the one running the user's session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Scope {
    System,
    User,
}

impl Scope {
    pub fn connect(self) -> Result<Connection, String> {
        let result = match self {
            Scope::System => Connection::system(),
            Scope::User => Connection::session(),
        };
        result.map_err(|error| error.to_string())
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

fn proxy<'a>(
    connection: &'a Connection,
    path: &'a str,
    interface: &'a str,
) -> Result<Proxy<'a>, String> {
    Proxy::new(connection, SERVICE, path, interface).map_err(|error| error.to_string())
}

/// The services loaded and those with a unit file, the name of each once.
pub fn list_services(scope: Scope) -> Result<Vec<ServiceState>, String> {
    let connection = scope.connect()?;
    let manager = proxy(&connection, PATH, MANAGER)?;
    let files: Vec<UnitFileTuple> = manager
        .call("ListUnitFiles", &())
        .map_err(|error| error.to_string())?;
    let mut file_states: HashMap<String, String> = HashMap::new();
    for (path, state) in files {
        if let Some(name) = Path::new(&path).file_name().and_then(|name| name.to_str())
            && name.ends_with(".service")
        {
            file_states.insert(name.to_owned(), state);
        }
    }

    let units: Vec<UnitTuple> = manager
        .call("ListUnits", &())
        .map_err(|error| error.to_string())?;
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
                description,
                sub,
                name,
                active,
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
}

/// The template a unit is an instance of: `getty@.service` for `getty@tty1.service`.
fn template_of(name: &str) -> String {
    match name.split_once('@') {
        Some((template, _)) => format!("{template}@.service"),
        None => name.to_owned(),
    }
}

/// What a service used, by name, from its control group: bytes of memory now, and microseconds
/// on a processor so far.
pub fn read_usage(scope: Scope) -> HashMap<String, (u64, u64)> {
    let mut usage = HashMap::new();
    add_usage(Path::new("/sys/fs/cgroup"), scope, false, 0, &mut usage);
    usage
}

fn add_usage(
    directory: &Path,
    scope: Scope,
    in_user_manager: bool,
    depth: usize,
    usage: &mut HashMap<String, (u64, u64)>,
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
            add_usage(&path, scope, in_user_manager, depth + 1, usage);
        } else if is_manager {
            add_usage(&path, scope, true, depth + 1, usage);
        }
        let ours = in_user_manager == (scope == Scope::User);
        if name.ends_with(".service") && ours {
            let memory = fs::read_to_string(path.join("memory.current"))
                .ok()
                .and_then(|text| text.trim().parse().ok())
                .unwrap_or(0);
            let cpu = fs::read_to_string(path.join("cpu.stat"))
                .ok()
                .as_deref()
                .and_then(parse_cpu_usage)
                .unwrap_or(0);
            usage.insert(name.to_owned(), (memory, cpu));
        }
    }
}

fn parse_cpu_usage(text: &str) -> Option<u64> {
    let line = text
        .lines()
        .find_map(|line| line.strip_prefix("usage_usec "))?;
    line.trim().parse().ok()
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
pub fn perform(scope: Scope, name: &str, action: Action) -> Result<(), String> {
    let connection = scope.connect()?;
    let manager = proxy(&connection, PATH, MANAGER)?;
    let ask = MethodFlags::AllowInteractiveAuth.into();
    let job = |method: &str| -> Result<(), String> {
        let _: Option<OwnedObjectPath> = manager
            .call_with_flags(method, ask, &(name, "replace"))
            .map_err(|error| error.to_string())?;
        Ok(())
    };
    match action {
        Action::Start => job("StartUnit"),
        Action::Stop => job("StopUnit"),
        Action::Restart => job("RestartUnit"),
        Action::Enable => {
            let _: Option<EnableUnitReply> = manager
                .call_with_flags("EnableUnitFiles", ask, &(vec![name], false, true))
                .map_err(|error| error.to_string())?;
            let _: Option<()> = manager
                .call_with_flags("Reload", ask, &())
                .map_err(|error| error.to_string())?;
            Ok(())
        }
        Action::Disable => {
            let _: Option<Vec<UnitFileChange>> = manager
                .call_with_flags("DisableUnitFiles", ask, &(vec![name], false))
                .map_err(|error| error.to_string())?;
            let _: Option<()> = manager
                .call_with_flags("Reload", ask, &())
                .map_err(|error| error.to_string())?;
            Ok(())
        }
    }
}

fn properties_of(
    connection: &Connection,
    path: &str,
    interface: &str,
) -> Result<HashMap<String, OwnedValue>, String> {
    let props = proxy(connection, path, PROPERTIES)?;
    props
        .call("GetAll", &(interface,))
        .map_err(|error| error.to_string())
}

fn prop_u64(properties: &HashMap<String, OwnedValue>, key: &str) -> u64 {
    properties
        .get(key)
        .and_then(|value| u64::try_from(value).ok())
        .unwrap_or(0)
}

fn prop_u32(properties: &HashMap<String, OwnedValue>, key: &str) -> u32 {
    properties
        .get(key)
        .and_then(|value| u32::try_from(value).ok())
        .unwrap_or(0)
}

fn prop_str(properties: &HashMap<String, OwnedValue>, key: &str) -> String {
    properties
        .get(key)
        .and_then(|value| <&str>::try_from(value).ok())
        .unwrap_or_default()
        .to_owned()
}

fn prop_strings(properties: &HashMap<String, OwnedValue>, key: &str) -> Vec<String> {
    properties
        .get(key)
        .and_then(|value| Vec::<String>::try_from(value.try_clone().ok()?).ok())
        .unwrap_or_default()
}

/// How long a unit took to come up, where it has come up.
fn start_time(properties: &HashMap<String, OwnedValue>) -> Option<Duration> {
    let began = prop_u64(properties, "InactiveExitTimestampMonotonic");
    let ended = prop_u64(properties, "ActiveEnterTimestampMonotonic");
    (began > 0 && ended > began).then(|| Duration::from_micros(ended - began))
}

/// Reads detailed unit + service properties for the details pane.
pub fn read_details(scope: Scope, name: &str) -> Result<ServiceDetails, String> {
    let connection = scope.connect()?;
    let manager = proxy(&connection, PATH, MANAGER)?;
    let path: OwnedObjectPath = manager
        .call("LoadUnit", &(name,))
        .map_err(|error| error.to_string())?;
    let unit = properties_of(&connection, path.as_str(), UNIT)?;
    let service = properties_of(
        &connection,
        path.as_str(),
        "org.freedesktop.systemd1.Service",
    )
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
}

/// How long an app started by the user's systemd took to start, where it was.
pub fn unit_start_time(scope: Scope, name: &str) -> Option<Duration> {
    let connection = scope.connect().ok()?;
    let manager = proxy(&connection, PATH, MANAGER).ok()?;
    let path: OwnedObjectPath = manager.call("LoadUnit", &(name,)).ok()?;
    let unit = properties_of(&connection, path.as_str(), UNIT).ok()?;
    start_time(&unit)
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

pub fn read_boot_times() -> Result<Option<BootTimes>, String> {
    let connection = Scope::System.connect()?;
    let system = properties_of(&connection, PATH, MANAGER)?;
    let stamps = BootStamps {
        firmware: prop_u64(&system, "FirmwareTimestampMonotonic"),
        loader: prop_u64(&system, "LoaderTimestampMonotonic"),
        userspace: prop_u64(&system, "UserspaceTimestampMonotonic"),
        finish: prop_u64(&system, "FinishTimestampMonotonic"),
    };
    let Some(mut times) = parts_of(stamps, Path::new("/run/systemd/container").exists()) else {
        return Ok(None);
    };
    times.at = prop_u64(&system, "UserspaceTimestamp");
    if let Ok(connection) = Scope::User.connect()
        && let Ok(user) = properties_of(&connection, PATH, MANAGER)
    {
        let began = prop_u64(&user, "UserspaceTimestampMonotonic");
        let ended = prop_u64(&user, "FinishTimestampMonotonic");
        times.session = Duration::from_micros(ended.saturating_sub(began));
    }
    Ok(Some(times))
}

/// The services of the machine that took the longest to come up during boot, the slowest first.
pub fn slowest_services(count: usize) -> Result<Vec<(String, Duration)>, String> {
    let connection = Scope::System.connect()?;
    let manager = proxy(&connection, PATH, MANAGER)?;
    let finish = prop_u64(
        &properties_of(&connection, PATH, MANAGER)?,
        "FinishTimestampMonotonic",
    );
    let units: Vec<UnitTuple> = manager
        .call("ListUnits", &())
        .map_err(|error| error.to_string())?;
    let mut times = Vec::new();
    for (name, _, _, _, _, _, path, ..) in units {
        if !name.ends_with(".service") {
            continue;
        }
        let Ok(properties) = properties_of(&connection, path.as_str(), UNIT) else {
            continue;
        };
        // One restarted since says nothing about the boot.
        if finish > 0 && prop_u64(&properties, "ActiveEnterTimestampMonotonic") > finish {
            continue;
        }
        if let Some(time) = start_time(&properties) {
            times.push((name, time));
        }
    }
    times.sort_by_key(|(_, time)| std::cmp::Reverse(*time));
    times.truncate(count);
    Ok(times)
}

/// The last lines the journal has of a service.
pub fn read_log(scope: Scope, name: &str, lines: u32) -> Result<String, String> {
    let lines = lines.to_string();
    let unit = match scope {
        Scope::System => format!("--unit={name}"),
        Scope::User => format!("--user-unit={name}"),
    };
    let output = Command::new("journalctl")
        .args([
            &unit,
            "--lines",
            &lines,
            "--no-pager",
            "--output=short",
            "--quiet",
        ])
        .stderr(Stdio::null())
        .output()
        .map_err(|error| error.to_string())?;
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn templates_of_instances() {
        assert_eq!(template_of("getty@tty1.service"), "getty@.service");
        assert_eq!(template_of("sshd.service"), "sshd.service");
    }

    #[test]
    fn processor_time_of_a_group() {
        assert_eq!(
            parse_cpu_usage("usage_usec 123456\nuser_usec 100000\n"),
            Some(123_456)
        );
        assert_eq!(parse_cpu_usage("user_usec 100000\n"), None);
    }

    #[test]
    fn boot_parts_on_bare_metal_and_container() {
        let stamps = BootStamps {
            firmware: 5_000_000,
            loader: 2_000_000,
            userspace: 3_000_000,
            finish: 8_000_000,
        };
        let host = parts_of(stamps, false).unwrap();
        assert_eq!(host.firmware, Duration::from_secs(3));
        assert_eq!(host.loader, Duration::from_secs(2));
        assert_eq!(host.kernel, Duration::from_secs(3));
        assert_eq!(host.system, Duration::from_secs(5));

        let container = parts_of(stamps, true).unwrap();
        assert_eq!(container.firmware, Duration::ZERO);
        assert_eq!(container.kernel, Duration::ZERO);
        assert_eq!(container.system, Duration::from_secs(5));
    }
}
