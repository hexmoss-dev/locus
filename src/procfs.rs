//! Parsers for the text files under /proc. They take the contents and never read anything
//! themselves, so the sampler decides when a file is read and the tests feed them fixtures.

/// Set in the flags of `/proc/<pid>/stat` for kernel threads.
const PF_KTHREAD: u64 = 0x0020_0000;

/// The fields of `/proc/<pid>/stat` the monitor uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stat<'a> {
    pub comm: &'a str,
    pub state: char,
    /// The parent's pid; 0 for what the kernel starts itself.
    pub ppid: u32,
    pub kernel_thread: bool,
    /// User plus system time, in clock ticks.
    pub ticks: u64,
    /// Clock ticks after boot at which the process started; with the pid, what tells one
    /// process from a later one given the same pid.
    pub start_time: u64,
}

pub fn parse_stat(text: &str) -> Option<Stat<'_>> {
    // The name sits in parentheses and may itself hold spaces and parentheses, so it ends
    // at the last closing one.
    let bytes = text.as_bytes();
    let open = bytes.iter().position(|&b| b == b'(')?;
    let close = bytes.iter().rposition(|&b| b == b')')?;
    let comm = text.get(open + 1..close)?;
    let mut fields = text.get(close + 1..)?.split_ascii_whitespace();
    let state = fields.next()?.chars().next()?;
    let ppid = fields.next()?.parse().ok()?;
    // After the ppid: pgrp, session, tty_nr, tpgid, then flags.
    let flags: u64 = fields.nth(4)?.parse().ok()?;
    // minflt, cminflt, majflt, cmajflt, then utime and stime.
    let utime: u64 = fields.nth(4)?.parse().ok()?;
    let stime: u64 = fields.next()?.parse().ok()?;
    // cutime, cstime, priority, nice, num_threads, itrealvalue, then starttime.
    let start_time = fields.nth(6)?.parse().ok()?;
    Some(Stat {
        comm,
        state,
        ppid,
        kernel_thread: flags & PF_KTHREAD != 0,
        ticks: utime + stime,
        start_time,
    })
}

/// Resident and shared pages from `/proc/<pid>/statm`.
pub fn parse_statm(text: &str) -> Option<(u64, u64)> {
    let mut fields = text.split_ascii_whitespace().skip(1);
    let resident = fields.next()?.parse().ok()?;
    let shared = fields.next()?.parse().ok()?;
    Some((resident, shared))
}

/// Bytes read from and written to storage, from `/proc/<pid>/io`.
pub fn parse_io(text: &str) -> Option<(u64, u64)> {
    let mut read = None;
    let mut written = None;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("read_bytes:") {
            read = first_u64(rest);
        } else if let Some(rest) = line.strip_prefix("write_bytes:") {
            written = first_u64(rest);
        }
        if read.is_some() && written.is_some() {
            break;
        }
    }
    Some((read?, written?))
}

/// The real user id from `/proc/<pid>/status`.
pub fn parse_status_uid(text: &str) -> Option<u32> {
    let line = text.lines().find_map(|l| l.strip_prefix("Uid:"))?;
    line.split_ascii_whitespace().next()?.parse().ok()
}

/// The name to show for a process: the program in its command line where that is the
/// same program as its (truncated to 15 bytes) `comm`, else `comm`.
pub fn display_name(comm: &str, cmdline: &[u8]) -> String {
    let mut args = cmdline.split(|&b| b == 0).filter(|a| !a.is_empty());
    let Some(first) = args.next() else {
        return comm.to_owned();
    };
    let first = String::from_utf8_lossy(first);
    // Programs that rewrite their title join their arguments into the first with spaces,
    // as Chromium's helpers do, or add what they are doing after a colon, as sshd does.
    let program = match first.split_once(' ') {
        Some((program, _)) if args.next().is_none() => program.trim_end_matches(':'),
        _ => &first,
    };
    let base = program.rsplit('/').next().unwrap_or(program);
    if !comm.is_empty() && base.starts_with(comm) {
        base.to_owned()
    } else {
        comm.to_owned()
    }
}

/// `/proc/<pid>/cmdline` with its arguments separated by spaces.
pub fn command_line(cmdline: &[u8]) -> String {
    let args: Vec<_> = cmdline
        .split(|&b| b == 0)
        .filter(|a| !a.is_empty())
        .map(String::from_utf8_lossy)
        .collect();
    args.join(" ")
}

/// Time a processor spent busy and in total, in clock ticks.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct CpuTimes {
    pub busy: u64,
    pub total: u64,
}

impl CpuTimes {
    /// Percentage of `self - earlier` spent busy.
    pub fn usage_since(self, earlier: CpuTimes) -> f64 {
        let total = self.total.saturating_sub(earlier.total);
        if total == 0 {
            return 0.0;
        }
        let busy = self.busy.saturating_sub(earlier.busy).min(total);
        busy as f64 * 100.0 / total as f64
    }
}

/// The processor times of `/proc/stat`: the whole machine first, then each online CPU.
pub fn parse_cpu_times(text: &str) -> Vec<CpuTimes> {
    text.lines()
        .take_while(|l| l.starts_with("cpu"))
        .filter_map(|line| {
            let mut total = 0u64;
            let mut idle = None;
            let mut iowait = 0u64;
            // user nice system idle iowait irq softirq steal; guest and guest_nice are
            // counted in user and nice already.
            for (idx, field) in line.split_ascii_whitespace().skip(1).take(8).enumerate() {
                let Ok(val) = field.parse::<u64>() else {
                    break;
                };
                total += val;
                if idx == 3 {
                    idle = Some(val);
                } else if idx == 4 {
                    iowait = val;
                }
            }
            let idle = idle? + iowait;
            Some(CpuTimes {
                busy: total.saturating_sub(idle),
                total,
            })
        })
        .collect()
}

/// Memory and swap, in bytes.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Memory {
    pub total: u64,
    pub used: u64,
    pub free: u64,
    pub buffers: u64,
    /// What can be reclaimed besides the free memory and the buffers, page cache mostly.
    pub cache: u64,
    pub available: u64,
    pub committed: u64,
    pub swap_total: u64,
    pub swap_used: u64,
}

pub fn parse_meminfo(text: &str) -> Memory {
    let (mut total, mut available, mut swap_total, mut swap_free) = (0, 0, 0, 0);
    let (mut free, mut buffers, mut committed) = (0, 0, 0);
    let mut found = 0u8;
    for line in text.lines() {
        let Some((key, rest)) = line.split_once(':') else {
            continue;
        };
        let target = match key {
            "MemTotal" => &mut total,
            "MemFree" => &mut free,
            "MemAvailable" => &mut available,
            "Buffers" => &mut buffers,
            "SwapTotal" => &mut swap_total,
            "SwapFree" => &mut swap_free,
            "Committed_AS" => &mut committed,
            _ => continue,
        };
        *target = first_u64(rest).unwrap_or(0) * 1024;
        found += 1;
        if found == 7 {
            break;
        }
    }
    Memory {
        total,
        used: total.saturating_sub(available),
        free,
        buffers,
        cache: available.saturating_sub(free).saturating_sub(buffers),
        available,
        committed,
        swap_total,
        swap_used: swap_total.saturating_sub(swap_free),
    }
}

/// Interface name, bytes received and bytes sent, from `/proc/net/dev`.
pub fn parse_net_dev(text: &str) -> Vec<(&str, u64, u64)> {
    text.lines()
        .skip(2)
        .filter_map(|line| {
            let (name, counters) = line.split_once(':')?;
            let mut counters = counters.split_ascii_whitespace();
            let received = counters.next()?.parse().ok()?;
            let sent = counters.nth(7)?.parse().ok()?;
            Some((name.trim(), received, sent))
        })
        .collect()
}

/// A device's counters in `/proc/diskstats`.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct DiskCounters {
    /// Sectors, which are 512 bytes here whatever the device's own are.
    pub sectors_read: u64,
    pub sectors_written: u64,
    /// Reads and writes completed.
    pub requests: u64,
    /// Milliseconds requests spent waiting and being served, added up.
    pub request_ms: u64,
    /// Milliseconds the device had requests in progress.
    pub active_ms: u64,
}

pub fn parse_diskstats(text: &str) -> Vec<(&str, DiskCounters)> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.split_ascii_whitespace().skip(2);
            let name = fields.next()?;
            let mut number = |skip: usize| fields.nth(skip)?.parse::<u64>().ok();
            let reads = number(0)?;
            let sectors_read = number(1)?;
            let read_ms = number(0)?;
            let writes = number(0)?;
            let sectors_written = number(1)?;
            let write_ms = number(0)?;
            let active_ms = number(1)?;
            Some((
                name,
                DiskCounters {
                    sectors_read,
                    sectors_written,
                    requests: reads + writes,
                    request_ms: read_ms + write_ms,
                    active_ms,
                },
            ))
        })
        .collect()
}

/// The share of the last ten seconds some task waited on a resource, from a file under
/// `/proc/pressure`.
pub fn parse_pressure(text: &str) -> Option<f64> {
    let some = text.lines().find_map(|line| line.strip_prefix("some "))?;
    let value = some
        .split_ascii_whitespace()
        .next()?
        .strip_prefix("avg10=")?;
    value.parse().ok()
}

/// The load average of the last minute and how many threads there are, from `/proc/loadavg`.
pub fn parse_loadavg(text: &str) -> Option<(f64, u64)> {
    let mut fields = text.split_ascii_whitespace();
    let load = fields.next()?.parse().ok()?;
    let (_, threads) = fields.nth(2)?.split_once('/')?;
    Some((load, threads.parse().ok()?))
}

/// Bytes stored in a compressed swap device and what they take up, from its `mm_stat`.
pub fn parse_zram_stat(text: &str) -> Option<(u64, u64)> {
    let mut fields = text.split_ascii_whitespace();
    let stored = fields.next()?.parse().ok()?;
    let compressed = fields.next()?.parse().ok()?;
    Some((stored, compressed))
}

/// A mounted file system from `/proc/self/mountinfo`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::struct_field_names,
    reason = "mount_point is the standard term for a mount's target path"
)]
pub struct Mount {
    pub device: (u32, u32),
    pub mount_point: String,
    pub fs_type: String,
    pub source: String,
}

/// The file systems on block devices, each once: a device mounted in several places (btrfs
/// subvolumes, bind mounts) is listed at its shortest mount point.
pub fn parse_mountinfo(text: &str) -> Vec<Mount> {
    let mut mounts: Vec<Mount> = Vec::new();
    for line in text.lines() {
        let Some(mount) = parse_mount(line) else {
            continue;
        };
        if !mount.source.starts_with("/dev/") || mount.fs_type == "squashfs" {
            continue;
        }
        match mounts.iter_mut().find(|m| m.device == mount.device) {
            Some(known) if mount.mount_point.len() < known.mount_point.len() => *known = mount,
            Some(_) => {}
            None => mounts.push(mount),
        }
    }
    mounts.sort_by(|a, b| a.mount_point.cmp(&b.mount_point));
    mounts
}

fn parse_mount(line: &str) -> Option<Mount> {
    let (mount, filesystem) = line.split_once(" - ")?;
    let mut fields = mount.split(' ');
    let (major, minor) = fields.nth(2)?.split_once(':')?;
    let mount_point = unescape(fields.nth(1)?);
    let mut filesystem = filesystem.split(' ');
    let fs_type = filesystem.next()?.to_owned();
    let source = unescape(filesystem.next()?);
    Some(Mount {
        device: (major.parse().ok()?, minor.parse().ok()?),
        mount_point,
        fs_type,
        source,
    })
}

/// Undoes the octal escapes mountinfo writes for space, tab, newline and backslash.
fn unescape(field: &str) -> String {
    let bytes = field.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\'
            && let Some(code) = field.get(i + 1..i + 4)
            && let Ok(byte) = u8::from_str_radix(code, 8)
        {
            out.push(byte);
            i += 4;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The desktop file ids, without ".desktop", that the unit holding a process may be named
/// after, from `/proc/<pid>/cgroup`, likeliest first. Desktops start an app in a unit of its
/// own, `app-[<launcher>-]<id>[@<instance>].service` or `app-[<launcher>-]<id>-<n>.scope`,
/// and D-Bus starts the apps it activates as `dbus-:<connection>-<id>@<instance>.service`.
pub fn cgroup_app_ids(text: &str) -> Vec<String> {
    let Some(path) = cgroup_path(text) else {
        return Vec::new();
    };
    let unit = path.rsplit('/').next().unwrap_or_default();
    if let Some(scope) = unit.strip_suffix(".scope") {
        let Some(rest) = scope.strip_prefix("app-") else {
            return Vec::new();
        };
        let mut ids = Vec::new();
        for base in scope_bases(rest) {
            push_app_candidates(base, &mut ids);
        }
        return ids;
    }
    let Some(service) = unit.strip_suffix(".service") else {
        return Vec::new();
    };
    let name = service.split_once('@').map_or(service, |(name, _)| name);
    if let Some(rest) = name.strip_prefix("app-") {
        let mut ids = Vec::new();
        push_app_candidates(rest, &mut ids);
        ids
    } else if let Some(rest) = name.strip_prefix("dbus-:") {
        rest.split_once('-')
            .map(|(_, id)| vec![unescape_unit(id)])
            .unwrap_or_default()
    } else {
        Vec::new()
    }
}

/// Whether the process runs in `/init.scope` or `/system.slice`.
pub fn is_system_cgroup(text: &str) -> bool {
    cgroup_path(text).is_some_and(|path| {
        path == "/init.scope" || path == "/system.slice" || path.starts_with("/system.slice/")
    })
}

fn cgroup_path(text: &str) -> Option<&str> {
    text.lines().find_map(|line| line.strip_prefix("0::"))
}

fn push_app_candidates(rest: &str, ids: &mut Vec<String>) {
    let full = unescape_unit(rest);
    if !ids.contains(&full) {
        ids.push(full);
    }
    // Dashes inside the id are escaped, so the first bare one ends the launcher's name.
    if let Some((_, id)) = rest.split_once('-') {
        let unescaped = unescape_unit(id);
        if !ids.contains(&unescaped) {
            ids.push(unescaped);
        }
    }
}

fn scope_bases(rest: &str) -> Vec<&str> {
    let mut bases = Vec::new();
    if let Some(without_uuid) = strip_uuid_suffix(rest) {
        bases.push(without_uuid);
    }
    if let Some((head, tail)) = rest.rsplit_once('-') {
        if !bases.contains(&head) {
            bases.push(head);
        }
        // Scopes named `app-<launcher>-<id>-<pid>-<seq>.scope` carry two numeric tail segments.
        if !tail.is_empty()
            && tail.bytes().all(|b| b.is_ascii_digit())
            && let Some((prefix, pid)) = head.rsplit_once('-')
            && !pid.is_empty()
            && pid.bytes().all(|b| b.is_ascii_digit())
            && !bases.contains(&prefix)
        {
            bases.push(prefix);
        }
    } else if bases.is_empty() {
        bases.push(rest);
    }
    bases
}

fn strip_uuid_suffix(rest: &str) -> Option<&str> {
    let split_at = rest.len().checked_sub(37)?;
    if rest.as_bytes().get(split_at) != Some(&b'-') {
        return None;
    }
    let uuid = &rest[split_at + 1..];
    let mut parts = uuid.split('-');
    let valid = [8, 4, 4, 4, 12].into_iter().all(|len| {
        parts
            .next()
            .is_some_and(|p| p.len() == len && p.bytes().all(|b| b.is_ascii_hexdigit()))
    }) && parts.next().is_none();
    valid.then_some(&rest[..split_at])
}

/// Undoes systemd's escaping in a unit name, which writes a dash as `\x2d`.
fn unescape_unit(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut rest = name;
    while let Some(at) = rest.find("\\x") {
        out.push_str(&rest[..at]);
        let code = rest
            .get(at + 2..at + 4)
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        if let Some(byte) = code {
            out.push(char::from(byte));
            rest = &rest[at + 4..];
        } else {
            out.push('\\');
            rest = &rest[at + 1..];
        }
    }
    out.push_str(rest);
    out
}

/// The value of the variable `name` in `/proc/<pid>/environ`.
pub fn environment_variable<'a>(environ: &'a [u8], name: &str) -> Option<&'a str> {
    environ
        .split(|&b| b == 0)
        .find_map(|variable| variable.strip_prefix(name.as_bytes())?.strip_prefix(b"="))
        .and_then(|value| std::str::from_utf8(value).ok())
}

/// The desktop file recorded in `GIO_LAUNCHED_DESKTOP_FILE` for the process or an ancestor.
pub fn launched_desktop_file(environ: &[u8]) -> Option<&str> {
    environment_variable(environ, "GIO_LAUNCHED_DESKTOP_FILE").filter(|path| !path.is_empty())
}

/// The processor's name from `/proc/cpuinfo`, where it gives one.
pub fn parse_cpu_model(text: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let (key, value) = line.split_once(':')?;
        (key.trim() == "model name")
            .then(|| value.trim().to_owned())
            .filter(|v| !v.is_empty())
    })
}

/// What `/proc/<pid>/fdinfo/<fd>` tells of a file open on a graphics card.
#[derive(Debug, PartialEq, Eq)]
pub struct DrmClient<'a> {
    /// The PCI address of the card.
    pub pdev: &'a str,
    /// The client the file is to the card's driver, which a file shared between
    /// descriptors or processes stays.
    pub id: u64,
    /// For each kind of engine: its name, the nanoseconds its engines spent on the
    /// client's work, and how many engines of the kind there are.
    pub engines: Vec<(&'a str, u64, u64)>,
}

/// The client of a card a file is, or `None` for a file that is not one.
pub fn parse_drm_fdinfo(text: &str) -> Option<DrmClient<'_>> {
    let mut pdev = "";
    let mut id = None;
    let mut engines: Vec<(&str, u64, u64)> = Vec::new();
    let mut capacities: Vec<(&str, u64)> = Vec::new();
    for line in text.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        let number = || value.split_ascii_whitespace().next()?.parse().ok();
        if key == "drm-pdev" {
            pdev = value;
        } else if key == "drm-client-id" {
            id = number();
        } else if let Some(engine) = key.strip_prefix("drm-engine-capacity-") {
            capacities.extend(number().map(|capacity| (engine, capacity)));
        } else if let Some(engine) = key.strip_prefix("drm-engine-") {
            engines.extend(number().map(|ns| (engine, ns, 1)));
        }
    }
    for (engine, capacity) in capacities {
        if let Some(entry) = engines.iter_mut().find(|entry| entry.0 == engine) {
            entry.2 = capacity.max(1);
        }
    }
    Some(DrmClient {
        pdev,
        id: id?,
        engines,
    })
}

/// How a process or thread is scheduled, from its `stat` file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scheduling {
    pub nice: i32,
    pub threads: u64,
    /// The kernel's number for the scheduling policy.
    pub policy: u32,
    /// User plus system time, in clock ticks.
    pub ticks: u64,
}

pub fn parse_scheduling(text: &str) -> Option<Scheduling> {
    let close = text.rfind(')')?;
    let fields: Vec<&str> = text.get(close + 1..)?.split_ascii_whitespace().collect();
    let number = |index: usize| fields.get(index)?.parse::<u64>().ok();
    Some(Scheduling {
        nice: fields.get(16)?.parse().ok()?,
        threads: number(17)?,
        policy: fields.get(38)?.parse().ok()?,
        ticks: number(11)? + number(12)?,
    })
}

/// A socket from a table under `/proc/net`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Socket {
    pub inode: u64,
    pub local: std::net::SocketAddr,
    pub remote: std::net::SocketAddr,
    /// The kernel's number for its state; 10 is listening, on TCP.
    pub state: u8,
}

/// The sockets of a table, which `/proc/net/tcp`, `tcp6`, `udp` and `udp6` all write alike.
pub fn parse_sockets(text: &str) -> Vec<Socket> {
    text.lines()
        .skip(1)
        .filter_map(|line| {
            let fields: Vec<&str> = line.split_ascii_whitespace().collect();
            Some(Socket {
                local: parse_socket_address(fields.get(1)?)?,
                remote: parse_socket_address(fields.get(2)?)?,
                state: u8::from_str_radix(fields.get(3)?, 16).ok()?,
                inode: fields.get(9)?.parse().ok()?,
            })
        })
        .collect()
}

/// An address in hexadecimal, in 32-bit words in the machine's order, then the port.
fn parse_socket_address(text: &str) -> Option<std::net::SocketAddr> {
    let (address, port) = text.split_once(':')?;
    let port = u16::from_str_radix(port, 16).ok()?;
    let word = |at: usize| {
        let word = u32::from_str_radix(address.get(at..at + 8)?, 16).ok()?;
        Some(word.to_ne_bytes())
    };
    let ip = match address.len() {
        8 => std::net::IpAddr::from(word(0)?),
        32 => {
            let mut bytes = [0; 16];
            for (index, chunk) in bytes.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                *chunk = word(index * 8)?;
            }
            std::net::IpAddr::from(bytes)
        }
        _ => return None,
    };
    Some(std::net::SocketAddr::new(ip, port))
}

/// The access mode a file is open with, from its `fdinfo`: 0 to read, 1 to write, 2 both.
pub fn parse_fd_mode(text: &str) -> Option<u32> {
    let flags = text.lines().find_map(|line| line.strip_prefix("flags:"))?;
    Some(u32::from_str_radix(flags.trim(), 8).ok()? & 3)
}

/// The first ASCII unsigned integer token in `rest`.
fn first_u64(rest: &str) -> Option<u64> {
    rest.split_ascii_whitespace().next()?.parse().ok()
}

#[cfg(test)]
mod tests;
