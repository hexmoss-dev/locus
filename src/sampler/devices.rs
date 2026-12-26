use super::{LinkDetail, LinkKind};
use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::fs;
use std::mem::MaybeUninit;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The bytes moved since the last reading, over the devices counted in both: one that
/// has only now appeared, or is no longer counted, moves nothing.
pub(super) fn moved(
    now: &HashMap<String, (u64, u64)>,
    before: &HashMap<String, (u64, u64)>,
) -> (u64, u64) {
    now.iter()
        .filter_map(|(name, (a, b))| {
            let (a_before, b_before) = before.get(name)?;
            Some((a.saturating_sub(*a_before), b.saturating_sub(*b_before)))
        })
        .fold((0, 0), |(a, b), (da, db)| (a + da, b + db))
}

/// Whether `name` under `class` is backed by a device, remembered once asked.
pub(super) fn is_physical(known: &mut HashMap<String, bool>, class: &str, name: &str) -> bool {
    if let Some(&physical) = known.get(name) {
        return physical;
    }
    let physical = Path::new(class).join(name).join("device").exists();
    known.insert(name.to_owned(), physical);
    physical
}

/// What stays the same about a disk.
pub(super) struct DiskFacts {
    pub(super) model: Option<Arc<str>>,
    pub(super) rotational: bool,
    pub(super) size: u64,
    pub(super) sensor: Option<PathBuf>,
}

impl DiskFacts {
    pub(super) fn read(name: &str) -> Self {
        let block = Path::new("/sys/block").join(name);
        let text = |path: PathBuf| {
            fs::read_to_string(path)
                .ok()
                .map(|text| text.trim().to_owned())
                .filter(|text| !text.is_empty())
        };
        // A sector is 512 bytes in this file whatever the device's own are.
        let sectors = text(block.join("size")).and_then(|size| size.parse::<u64>().ok());
        let hwmon = |under: &Path| {
            fs::read_dir(under)
                .ok()?
                .flatten()
                .find(|entry| entry.file_name().as_bytes().starts_with(b"hwmon"))
                .map(|entry| entry.path().join("temp1_input"))
        };
        Self {
            model: text(block.join("device/model")).map(Arc::from),
            rotational: text(block.join("queue/rotational")).as_deref() == Some("1"),
            size: sectors.unwrap_or(0) * 512,
            sensor: hwmon(&block.join("device/hwmon")).or_else(|| hwmon(&block.join("device"))),
        }
    }
}

/// The disks a mounted device lies on: the disk of a partition, and what a device mapper or
/// RAID device is made of, down to the disks. Empty for a device that leads to no disk.
pub(super) fn disks_of_source(source: &str) -> Vec<Arc<str>> {
    let device = fs::canonicalize(source).unwrap_or_else(|_| PathBuf::from(source));
    let Some(name) = device.file_name().and_then(|name| name.to_str()) else {
        return Vec::new();
    };
    // In a container /dev may not have the device, though /sys still says what it is.
    let mapped = source
        .strip_prefix("/dev/mapper/")
        .filter(|_| !device.exists())
        .and_then(mapped_device);
    let mut disks = Vec::new();
    add_disks_under(mapped.as_deref().unwrap_or(name), 0, &mut disks);
    disks
}

/// The kernel's name for the device mapper device called `name`.
fn mapped_device(name: &str) -> Option<String> {
    fs::read_dir("/sys/block")
        .ok()?
        .flatten()
        .find_map(|entry| {
            let mapped = fs::read_to_string(entry.path().join("dm/name")).ok()?;
            (mapped.trim() == name).then(|| entry.file_name().into_string().ok())?
        })
}

fn add_disks_under(name: &str, depth: usize, disks: &mut Vec<Arc<str>>) {
    // Only a loop in what sysfs says could go this deep.
    if depth > 8 {
        return;
    }
    let block = Path::new("/sys/class/block").join(name);
    if block.join("partition").exists() {
        if let Some(parent) = fs::canonicalize(&block)
            .ok()
            .and_then(|path| Some(path.parent()?.file_name()?.to_str()?.to_owned()))
        {
            add_disks_under(&parent, depth + 1, disks);
        }
        return;
    }
    let slaves: Vec<String> = fs::read_dir(block.join("slaves"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    if !slaves.is_empty() {
        for slave in &slaves {
            add_disks_under(slave, depth + 1, disks);
        }
    } else if block.join("device").exists() && !disks.iter().any(|disk| &**disk == name) {
        disks.push(Arc::from(name));
    }
}

pub(super) fn link_kind(name: &str, hardware: bool) -> LinkKind {
    if !hardware {
        LinkKind::Virtual
    } else if Path::new("/sys/class/net")
        .join(name)
        .join("wireless")
        .exists()
    {
        LinkKind::Wireless
    } else {
        LinkKind::Ethernet
    }
}

pub(super) fn link_detail(
    name: &str,
    addresses: Option<&(Vec<String>, Vec<String>)>,
) -> LinkDetail {
    let class = Path::new("/sys/class/net").join(name);
    let (ipv4, ipv6) = addresses.cloned().unwrap_or_default();
    LinkDetail {
        // A link that is down reports -1, or fails to read at all.
        speed: fs::read_to_string(class.join("speed"))
            .ok()
            .and_then(|speed| speed.trim().parse().ok()),
        ipv4,
        ipv6,
        hardware_address: fs::read_to_string(class.join("address"))
            .ok()
            .map(|address| address.trim().to_owned())
            .filter(|address| !address.is_empty() && address != "00:00:00:00:00:00"),
        driver: fs::read_link(class.join("device/driver"))
            .ok()
            .and_then(|driver| Some(driver.file_name()?.to_str()?.to_owned())),
    }
}

struct IfAddrs(*mut libc::ifaddrs);

impl Drop for IfAddrs {
    #[expect(unsafe_code, reason = "freeifaddrs is only reached through libc")]
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` was allocated by `libc::getifaddrs` and is freed once on drop.
            unsafe { libc::freeifaddrs(self.0) };
        }
    }
}

#[expect(unsafe_code, reason = "getifaddrs entries carry raw C pointers")]
pub(super) unsafe fn parse_ifaddr_entry(
    name: *const libc::c_char,
    address: *const libc::sockaddr,
) -> Option<(String, std::net::IpAddr)> {
    if name.is_null() || address.is_null() {
        return None;
    }
    // SAFETY: caller provides a valid entry from getifaddrs with non-null NUL-terminated `name`
    // and `address` backing its `sa_family` payload; unaligned reads avoid strict-alignment UB
    // when `sockaddr` is only 2-byte aligned.
    unsafe {
        let iface = CStr::from_ptr(name).to_string_lossy().into_owned();
        match i32::from((*address).sa_family) {
            libc::AF_INET => {
                let ip = address
                    .cast::<libc::sockaddr_in>()
                    .read_unaligned()
                    .sin_addr
                    .s_addr;
                Some((
                    iface,
                    std::net::IpAddr::V4(std::net::Ipv4Addr::from(u32::from_be(ip))),
                ))
            }
            libc::AF_INET6 => {
                let ip = address
                    .cast::<libc::sockaddr_in6>()
                    .read_unaligned()
                    .sin6_addr
                    .s6_addr;
                Some((iface, std::net::IpAddr::V6(std::net::Ipv6Addr::from(ip))))
            }
            _ => None,
        }
    }
}

/// The IPv4 and IPv6 addresses of each interface.
#[expect(unsafe_code, reason = "getifaddrs is only reached through libc")]
pub(super) fn interface_addresses() -> HashMap<String, (Vec<String>, Vec<String>)> {
    let mut addresses: HashMap<String, (Vec<String>, Vec<String>)> = HashMap::new();
    let mut list: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: getifaddrs points `list` at a list it allocates when it returns 0.
    if unsafe { libc::getifaddrs(&raw mut list) } != 0 {
        return addresses;
    }
    let guard = IfAddrs(list);
    let mut entry = guard.0;
    while !entry.is_null() {
        // SAFETY: `entry` is a node of `guard.0`, alive until `guard` drops.
        unsafe {
            if let Some((name, ip)) = parse_ifaddr_entry((*entry).ifa_name, (*entry).ifa_addr) {
                let found = addresses.entry(name).or_default();
                match ip {
                    std::net::IpAddr::V4(v4) => found.0.push(v4.to_string()),
                    std::net::IpAddr::V6(v6) => found.1.push(v6.to_string()),
                }
            }
            entry = (*entry).ifa_next;
        }
    }
    addresses
}

/// The sensor of the processor package, among those the kernel lists.
pub(super) fn cpu_sensor() -> Option<PathBuf> {
    cpu_sensor_in(
        Path::new("/sys/class/hwmon"),
        Path::new("/sys/class/thermal"),
    )
}

pub(super) fn cpu_sensor_in(hwmon_root: &Path, thermal_root: &Path) -> Option<PathBuf> {
    const NAMES: [&str; 7] = [
        "k10temp",
        "coretemp",
        "zenpower",
        "cpu_thermal",
        "cpu-thermal",
        "macsmc_hwmon",
        "acpitz",
    ];
    let mut best: Option<(usize, PathBuf)> = None;
    if let Ok(entries) = fs::read_dir(hwmon_root) {
        for entry in entries.flatten() {
            let Ok(name) = fs::read_to_string(entry.path().join("name")) else {
                continue;
            };
            let Some(rank) = NAMES.iter().position(|&known| known == name.trim()) else {
                continue;
            };
            let Some(sensor) = pick_hwmon_temp(&entry.path()) else {
                continue;
            };
            if best.as_ref().is_none_or(|(best_rank, _)| rank < *best_rank) {
                best = Some((rank, sensor));
            }
        }
    }
    if let Some((_, sensor)) = best {
        return Some(sensor);
    }
    cpu_thermal_zone_in(thermal_root)
}

fn pick_hwmon_temp(dir: &Path) -> Option<PathBuf> {
    const PREFERRED_LABELS: [&str; 6] = ["Tctl", "Package id 0", "Tdie", "CPU", "cpu", "Core 0"];
    let mut labeled: Option<(usize, PathBuf)> = None;
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(stem) = name.to_str().and_then(|s| s.strip_suffix("_label")) else {
                continue;
            };
            if !stem.starts_with("temp") {
                continue;
            }
            let Ok(label) = fs::read_to_string(entry.path()) else {
                continue;
            };
            let Some(rank) = PREFERRED_LABELS
                .iter()
                .position(|&wanted| wanted.eq_ignore_ascii_case(label.trim()))
            else {
                continue;
            };
            let input = dir.join(format!("{stem}_input"));
            if input.is_file() && labeled.as_ref().is_none_or(|(r, _)| rank < *r) {
                labeled = Some((rank, input));
            }
        }
    }
    if let Some((_, input)) = labeled {
        return Some(input);
    }
    let fallback = dir.join("temp1_input");
    fallback.is_file().then_some(fallback)
}

fn cpu_thermal_zone_in(thermal_root: &Path) -> Option<PathBuf> {
    let mut zones: Vec<PathBuf> = fs::read_dir(thermal_root)
        .ok()?
        .flatten()
        .filter(|entry| entry.file_name().as_bytes().starts_with(b"thermal_zone"))
        .map(|entry| entry.path())
        .collect();
    zones.sort();
    for zone in zones {
        let Ok(kind) = fs::read_to_string(zone.join("type")) else {
            continue;
        };
        let lower = kind.trim().to_ascii_lowercase();
        if (lower.contains("cpu") || lower.contains("soc")) && zone.join("temp").is_file() {
            return Some(zone.join("temp"));
        }
    }
    None
}

pub(super) fn millidegrees(sensor: &Path) -> Option<f64> {
    let text = fs::read_to_string(sensor).ok()?;
    Some(text.trim().parse::<f64>().ok()? / 1000.0)
}

pub(super) fn scale_statvfs_bytes(
    block: u64,
    blocks: u64,
    free: u64,
    available: u64,
) -> (u64, u64, u64) {
    let size = blocks.saturating_mul(block);
    let free_bytes = free.saturating_mul(block);
    let available_bytes = available.saturating_mul(block);
    (size, size.saturating_sub(free_bytes), available_bytes)
}

/// Size, used and available bytes of the file system mounted at `path`.
#[expect(unsafe_code, reason = "statvfs is only reached through libc")]
pub(super) fn usage(path: &str) -> Option<(u64, u64, u64)> {
    let path = CString::new(path).ok()?;
    let mut stat = MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: `path` is NUL-terminated and outlives the call; statvfs writes a whole
    // `struct statvfs` into `stat` when it returns 0.
    if unsafe { libc::statvfs(path.as_ptr(), stat.as_mut_ptr()) } != 0 {
        return None;
    }
    // SAFETY: statvfs returned 0, so it filled `stat` in.
    let stat = unsafe { stat.assume_init() };
    #[expect(
        clippy::useless_conversion,
        reason = "statvfs fields are 32-bit on 32-bit targets without large file support"
    )]
    let (block, blocks, free, available) = (
        u64::from(stat.f_frsize),
        u64::from(stat.f_blocks),
        u64::from(stat.f_bfree),
        u64::from(stat.f_bavail),
    );
    Some(scale_statvfs_bytes(block, blocks, free, available))
}
