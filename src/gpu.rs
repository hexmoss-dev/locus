//! Reads the graphics cards from /sys/class/drm. What there is to read depends on the
//! driver: amdgpu reports how busy a card is and its video memory, most drivers a
//! temperature, and some nothing at all.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// Marketing names of AMD cards, by device and revision, as libdrm installs them.
const AMDGPU_IDS: &str = "/usr/share/libdrm/amdgpu.ids";
/// Names of PCI devices, as hwdata or pciutils install them.
const PCI_IDS: [&str; 2] = ["/usr/share/hwdata/pci.ids", "/usr/share/misc/pci.ids"];
const AMD: u16 = 0x1002;

#[derive(Debug, Clone)]
pub struct Gpu {
    /// The PCI address of the card, which tells two of the same model apart.
    pub slot: Arc<str>,
    pub name: Option<Arc<str>>,
    /// Share of the last moment the card was busy, from 0 to 100.
    pub usage: Option<f64>,
    /// Video memory in use, and all there is, in bytes.
    pub memory: Option<(u64, u64)>,
    /// In degrees Celsius.
    pub temperature: Option<f64>,
    /// The card has powered down while idle, and was left alone.
    pub asleep: bool,
    /// Read only while its page is shown: watts drawn, the core clock in hertz, and how
    /// fast the fan turns.
    pub power: Option<f64>,
    pub clock: Option<f64>,
    pub fan: Option<u64>,
    /// What each kind of engine spent on the work of the processes that could be read, as
    /// a share of its time, by the name the driver gives it.
    pub engines: Vec<(String, f64)>,
}

struct HwmonPaths {
    temp: PathBuf,
    power_average: PathBuf,
    power_input: PathBuf,
    clock: PathBuf,
    fan: PathBuf,
    has_temp: AtomicBool,
    has_power_average: AtomicBool,
    has_power_input: AtomicBool,
    has_clock: AtomicBool,
    has_fan: AtomicBool,
}

impl HwmonPaths {
    fn new(hwmon: &Path) -> Self {
        Self {
            temp: hwmon.join("temp1_input"),
            power_average: hwmon.join("power1_average"),
            power_input: hwmon.join("power1_input"),
            clock: hwmon.join("freq1_input"),
            fan: hwmon.join("fan1_input"),
            has_temp: AtomicBool::new(true),
            has_power_average: AtomicBool::new(true),
            has_power_input: AtomicBool::new(true),
            has_clock: AtomicBool::new(true),
            has_fan: AtomicBool::new(true),
        }
    }
}

/// A card found when the sampler started.
pub struct Card {
    runtime_status: PathBuf,
    busy_percent: PathBuf,
    vram_used: PathBuf,
    vram_total: PathBuf,
    has_busy: AtomicBool,
    has_vram_used: AtomicBool,
    has_vram_total: AtomicBool,
    vram_total_cached: AtomicU64,
    slot: Arc<str>,
    name: Option<Arc<str>>,
    hwmon: Option<HwmonPaths>,
}

impl Card {
    fn from_device(
        device: &Path,
        slot: Arc<str>,
        name: Option<Arc<str>>,
        hwmon: Option<&Path>,
    ) -> Self {
        Self {
            runtime_status: device.join("power/runtime_status"),
            busy_percent: device.join("gpu_busy_percent"),
            vram_used: device.join("mem_info_vram_used"),
            vram_total: device.join("mem_info_vram_total"),
            has_busy: AtomicBool::new(true),
            has_vram_used: AtomicBool::new(true),
            has_vram_total: AtomicBool::new(true),
            vram_total_cached: AtomicU64::new(0),
            slot,
            name,
            hwmon: hwmon.map(HwmonPaths::new),
        }
    }
}

/// Firmware framebuffer drivers that expose a DRM card node without a real GPU.
const FRAMEBUFFER_DRIVERS: [&str; 4] = [
    "simple-framebuffer",
    "efi-framebuffer",
    "vesa-framebuffer",
    "ofdrm",
];

fn driver_name(device: &Path) -> Option<String> {
    let target = fs::read_link(device.join("device/driver"))
        .or_else(|_| fs::read_link(device.join("driver")))
        .ok()?;
    Some(target.file_name()?.to_str()?.to_owned())
}

fn is_gpu_device(device: &Path, render_devices: &[PathBuf]) -> bool {
    if read(&device.join("class")).is_some_and(|class| class.starts_with("0x03")) {
        return true;
    }
    if let Some(driver) = driver_name(device) {
        return !FRAMEBUFFER_DRIVERS.contains(&driver.as_str());
    }
    fs::canonicalize(device).is_ok_and(|canon| render_devices.contains(&canon))
}

#[derive(Default)]
enum LazyText {
    #[default]
    Unloaded,
    Missing,
    Loaded(String),
}

impl LazyText {
    fn get_or_load(&mut self, load: impl FnOnce() -> Option<String>) -> Option<&str> {
        if matches!(self, Self::Unloaded) {
            *self = load().map_or(Self::Missing, Self::Loaded);
        }
        match self {
            Self::Loaded(text) => Some(text.as_str()),
            Self::Unloaded | Self::Missing => None,
        }
    }
}

#[derive(Default)]
struct IdTables {
    amdgpu: LazyText,
    pci: LazyText,
}

impl IdTables {
    fn amdgpu(&mut self) -> Option<&str> {
        self.amdgpu
            .get_or_load(|| fs::read_to_string(AMDGPU_IDS).ok())
    }

    fn pci(&mut self) -> Option<&str> {
        self.pci.get_or_load(|| {
            PCI_IDS
                .iter()
                .find_map(|path| fs::read_to_string(path).ok())
        })
    }
}

/// The display controllers behind /sys/class/drm, in the order the kernel numbered them.
pub fn cards() -> Vec<Card> {
    cards_in(Path::new("/sys/class/drm"))
}

fn cards_in(drm_root: &Path) -> Vec<Card> {
    let Ok(entries) = fs::read_dir(drm_root) else {
        return Vec::new();
    };
    let mut numbered: Vec<(u32, PathBuf)> = Vec::new();
    let mut render_devices: Vec<PathBuf> = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if let Some(num) = name.strip_prefix("card").and_then(|s| s.parse().ok()) {
            numbered.push((num, entry.path().join("device")));
        } else if name
            .strip_prefix("renderD")
            .is_some_and(|s| s.parse::<u32>().is_ok())
            && let Ok(canon) = fs::canonicalize(entry.path().join("device"))
        {
            render_devices.push(canon);
        }
    }
    numbered.sort_unstable_by_key(|(number, _)| *number);

    let mut cards: Vec<Card> = Vec::new();
    let mut id_tables = IdTables::default();
    for (_, device) in numbered {
        if !is_gpu_device(&device, &render_devices) {
            continue;
        }
        let Some(slot) = fs::canonicalize(&device)
            .ok()
            .and_then(|path| Some(Arc::from(path.file_name()?.to_str()?)))
        else {
            continue;
        };
        if cards.iter().any(|card| card.slot == slot) {
            continue;
        }
        let hwmon = fs::read_dir(device.join("hwmon"))
            .ok()
            .and_then(|mut entries| entries.next()?.ok())
            .map(|entry| entry.path());
        cards.push(Card::from_device(
            &device,
            slot,
            card_name(&device, &mut id_tables).map(Arc::from),
            hwmon.as_deref(),
        ));
    }
    cards
}

impl Card {
    /// Reads the card into a reused `scratch` buffer; `detail` adds what only its page shows.
    pub fn read(&self, detail: bool, scratch: &mut String) -> Gpu {
        let mut gpu = Gpu {
            slot: self.slot.clone(),
            name: self.name.clone(),
            usage: None,
            memory: None,
            temperature: None,
            asleep: false,
            power: None,
            clock: None,
            fan: None,
            engines: Vec::new(),
        };
        // Reading the driver's files wakes a card that has powered down while idle, as
        // the second card of a laptop does, and keeps it from ever powering down again.
        if read_into(&self.runtime_status, scratch) == Some("suspended") {
            gpu.usage = Some(0.0);
            gpu.asleep = true;
            return gpu;
        }
        gpu.usage =
            number_into_cached(&self.busy_percent, &self.has_busy, scratch).map(|busy| busy as f64);
        let used = number_into_cached(&self.vram_used, &self.has_vram_used, scratch);
        let total = match self.vram_total_cached.load(Ordering::Relaxed) {
            0 => {
                number_into_cached(&self.vram_total, &self.has_vram_total, scratch).inspect(|&v| {
                    if v > 0 {
                        self.vram_total_cached.store(v, Ordering::Relaxed);
                    }
                })
            }
            cached => Some(cached),
        };
        gpu.memory = used.zip(total).filter(|(_, total)| *total > 0);
        gpu.temperature = self
            .hwmon
            .as_ref()
            .and_then(|hwmon| number_into_cached(&hwmon.temp, &hwmon.has_temp, scratch))
            .map(|millidegrees| millidegrees as f64 / 1000.0);
        if detail && let Some(hwmon) = &self.hwmon {
            gpu.power = number_into_cached(&hwmon.power_average, &hwmon.has_power_average, scratch)
                .or_else(|| number_into_cached(&hwmon.power_input, &hwmon.has_power_input, scratch))
                .map(|microwatts| microwatts as f64 / 1e6);
            gpu.clock = number_into_cached(&hwmon.clock, &hwmon.has_clock, scratch)
                .map(|hertz| hertz as f64);
            gpu.fan = number_into_cached(&hwmon.fan, &hwmon.has_fan, scratch);
        }
        gpu
    }
}

fn card_name(device: &Path, id_tables: &mut IdTables) -> Option<String> {
    let id = |file: &str| {
        let text = read(&device.join(file))?;
        u16::from_str_radix(text.trim_start_matches("0x"), 16).ok()
    };
    if let (Some(vendor), Some(product)) = (id("vendor"), id("device")) {
        if vendor == AMD
            && let Some(revision) = id("revision")
            && let Some(name) = id_tables
                .amdgpu()
                .and_then(|ids| amdgpu_name(ids, product, revision))
        {
            return Some(name);
        }
        if let Some(name) = id_tables
            .pci()
            .and_then(|ids| pci_name(ids, vendor, product))
        {
            return Some(name);
        }
    }
    of_compatible_name(device).or_else(|| driver_name(device))
}

fn of_compatible_name(device: &Path) -> Option<String> {
    let raw = fs::read(device.join("of_node/compatible")).ok()?;
    let first = raw.split(|&b| b == 0).find(|part| !part.is_empty())?;
    let text = std::str::from_utf8(first).ok()?.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// The name libdrm gives the AMD card with this device and revision.
fn amdgpu_name(ids: &str, device: u16, revision: u16) -> Option<String> {
    ids.lines().find_map(|line| {
        let mut fields = line.split(',').map(str::trim);
        let matches = u16::from_str_radix(fields.next()?, 16).ok()? == device
            && u16::from_str_radix(fields.next()?, 16).ok()? == revision;
        matches.then(|| fields.next().map(str::to_owned)).flatten()
    })
}

/// The name pci.ids gives the device: the product name in its brackets where it has one,
/// "Radeon RX 5700" of "Navi 10 [Radeon RX 5700]", as the rest is the chip's.
fn pci_name(ids: &str, vendor: u16, device: u16) -> Option<String> {
    let vendor = format!("{vendor:04x} ");
    let device = format!("\t{device:04x} ");
    let mut lines = ids.lines().skip_while(|line| !line.starts_with(&vendor));
    lines.next()?;
    let name = lines
        .take_while(|line| line.starts_with('\t') || line.starts_with('#'))
        .find_map(|line| line.strip_prefix(&device))?
        .trim();
    let product = name
        .rfind('[')
        .zip(name.strip_suffix(']'))
        .map(|(open, name)| &name[open + 1..]);
    Some(product.unwrap_or(name).to_owned())
}

fn read(path: &Path) -> Option<String> {
    let mut text = fs::read_to_string(path).ok()?;
    text.truncate(text.trim_end().len());
    Some(text)
}

fn read_into<'a>(path: &Path, scratch: &'a mut String) -> Option<&'a str> {
    scratch.clear();
    File::open(path).ok()?.read_to_string(scratch).ok()?;
    Some(scratch.trim_end())
}

fn number_into_cached(path: &Path, available: &AtomicBool, scratch: &mut String) -> Option<u64> {
    if !available.load(Ordering::Relaxed) {
        return None;
    }
    scratch.clear();
    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            available.store(false, Ordering::Relaxed);
            return None;
        }
        Err(_) => return None,
    };
    file.read_to_string(scratch).ok()?;
    scratch.trim_end().parse().ok()
}

#[cfg(test)]
mod tests;
