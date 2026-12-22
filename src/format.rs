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

pub fn percent(value: f64, decimals: usize) -> String {
    tr!("unit-percent", value = number(value, decimals))
}

/// The decimal separator of the locale.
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
    let decimals = if value >= 100.0 { 0 } else { 1 };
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
mod tests {
    use super::*;

    #[test]
    fn percentages() {
        assert_eq!(percent(12.345, 1), "12.3%");
        assert_eq!(percent(99.6, 0), "100%");
    }

    #[test]
    fn rates_and_amounts() {
        // Numbers and their units are joined by a no-break space so they wrap together.
        assert_eq!(rate(1_572_864.0), "1.5\u{a0}MiB/s");
        assert_eq!(
            used_of(5_583_457_485, 17_179_869_184),
            "5.2\u{a0}GiB of 16.0\u{a0}GiB"
        );
        assert_eq!(free_of(0, 1024), "0 bytes free of 1.0\u{a0}KiB");
        assert_eq!(size_in(1_500_000, false), "1.5\u{a0}MB");
        assert_eq!(temperature(44.6), "45 °C");
        assert_eq!(speed(3_840_000_000.0), "3.84 GHz");
        assert_eq!(speed(800_000_000.0), "800 MHz");
        assert_eq!(uptime(11_647), "3:14:07");
        assert_eq!(uptime(90_061), "1 day 1:01:01");
    }
}
