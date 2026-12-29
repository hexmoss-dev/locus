use crate::tr;
use std::ffi::CStr;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

/// Whether sizes are counted in 1024s, as KiB, MiB and GiB, rather than in 1000s.
static BINARY: AtomicBool = AtomicBool::new(true);

pub fn set_binary(binary: bool) {
    BINARY.store(binary, Ordering::Relaxed);
}

pub fn is_binary() -> bool {
    BINARY.load(Ordering::Relaxed)
}

#[cfg(test)]
pub(crate) struct BinaryUnitGuard {
    _lock: std::sync::MutexGuard<'static, ()>,
}

#[cfg(test)]
impl Drop for BinaryUnitGuard {
    fn drop(&mut self) {
        set_binary(true);
    }
}

#[cfg(test)]
pub(crate) fn lock_binary_for_test() -> BinaryUnitGuard {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let lock = LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    set_binary(true);
    BinaryUnitGuard { _lock: lock }
}

pub fn percent(value: f64, decimals: usize) -> String {
    tr!("unit-percent", value = number(value, decimals))
}

/// The decimal separator of the locale.
#[expect(unsafe_code, reason = "localeconv is only reached through libc")]
fn decimal_point() -> &'static str {
    static POINT: OnceLock<String> = OnceLock::new();
    POINT.get_or_init(|| {
        // SAFETY: localeconv returns a struct owned by the C library, whose decimal_point
        // is a NUL-terminated string; the locale is set once, before any number is shown.
        let point = unsafe { CStr::from_ptr((*libc::localeconv()).decimal_point) };
        point.to_string_lossy().into_owned()
    })
}

/// `used` as a percentage of `total`.
pub fn share(used: u64, total: u64) -> f64 {
    if total == 0 {
        0.0
    } else {
        used as f64 * 100.0 / total as f64
    }
}

pub fn size(bytes: u64) -> String {
    size_in(bytes, is_binary())
}

fn size_in(bytes: u64, binary: bool) -> String {
    let base: f64 = if binary { 1024.0 } else { 1000.0 };
    if (bytes as f64) < base {
        return tr!("size-bytes", count = bytes);
    }
    let units: [&str; 6] = if binary {
        ["KiB", "MiB", "GiB", "TiB", "PiB", "EiB"]
    } else {
        ["kB", "MB", "GB", "TB", "PB", "EB"]
    };
    let mut value = bytes as f64 / base;
    let mut unit = units[0];
    for next in &units[1..] {
        if value < base {
            break;
        }
        value /= base;
        unit = next;
    }
    let decimals = usize::from(value < 100.0);
    format!("{}\u{a0}{unit}", number(value, decimals))
}

pub fn rate(bytes_per_second: f64) -> String {
    tr!("unit-rate", size = size(bytes_per_second as u64))
}

pub fn used_of(used: u64, total: u64) -> String {
    tr!("usage-of", used = size(used), total = size(total))
}

pub fn free_of(available: u64, total: u64) -> String {
    tr!("free-of", available = size(available), total = size(total))
}

pub fn temperature(celsius: f64) -> String {
    tr!("unit-celsius", value = format!("{celsius:.0}"))
}

/// A clock speed, in the unit that fits it.
pub fn speed(hertz: f64) -> String {
    if hertz >= 1e9 {
        tr!("unit-ghz", value = number(hertz / 1e9, 2))
    } else {
        tr!("unit-mhz", value = number(hertz / 1e6, 0))
    }
}

pub fn watts(watts: f64) -> String {
    tr!("unit-watts", value = number(watts, 0))
}

pub fn rpm(rpm: u64) -> String {
    tr!("unit-rpm", value = rpm.to_string())
}

pub fn milliseconds(ms: f64) -> String {
    tr!("unit-ms", value = number(ms, 1))
}

pub fn seconds(seconds: f64) -> String {
    tr!("unit-seconds", value = number(seconds, 1))
}

/// How long something has been running, as hours, minutes and seconds, with days before them
/// once there are any.
pub fn uptime(seconds: u64) -> String {
    let (minutes, secs) = (seconds / 60, seconds % 60);
    let (hours, minutes) = (minutes / 60, minutes % 60);
    let (days, hours) = (hours / 24, hours % 24);
    if days == 0 {
        format!("{hours}:{minutes:02}:{secs:02}")
    } else {
        tr!(
            "uptime-days",
            count = days,
            time = format!("{hours}:{minutes:02}:{secs:02}")
        )
    }
}

pub fn number(value: f64, decimals: usize) -> String {
    let formatted = format!("{value:.decimals$}");
    let point = decimal_point();
    if point == "." {
        formatted
    } else {
        formatted.replace('.', point)
    }
}

#[cfg(test)]
mod tests;
