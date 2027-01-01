//! Reads GPUs from `/sys/class/drm`. It only reads files below a root folder, so
//! it can be tried on a folder that is made up.
//!
//! The values are those of `amdgpu`. A card of another driver is listed too, and
//! what its driver does not put in the same files stays unknown.

mod names;

use rtm_model::Gpu;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

/// The GPUs below one root, which is `/` on a real computer.
pub struct Gpus {
    root: PathBuf,
    /// What does not change while a card is there, read once.
    known: Vec<(PathBuf, Gpu)>,
}

impl Gpus {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            known: Vec::new(),
        }
    }

    /// Refills `out` with every card, in the order of their numbers.
    pub fn sample(&mut self, out: &mut Vec<Gpu>) {
        out.clear();
        let cards = cards(&self.root.join("sys/class/drm"));
        self.known.retain(|(device, _)| cards.contains(device));
        for device in cards {
            let index = match self.known.iter().position(|(known, _)| *known == device) {
                Some(index) => index,
                None => {
                    let Some(gpu) = identify(&self.root, &device) else {
                        continue;
                    };
                    self.known.push((device.clone(), gpu));
                    self.known.len() - 1
                }
            };
            let mut gpu = self.known[index].1.clone();
            measure(&device, &mut gpu);
            out.push(gpu);
        }
    }
}

/// The `device` folder of each card. Entries such as `card1-DP-1` are its
/// sockets for screens, and `renderD128` is the same card again.
fn cards(class: &Path) -> Vec<PathBuf> {
    let mut cards: Vec<(u32, PathBuf)> = fs::read_dir(class)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name();
            let number = name.to_str()?.strip_prefix("card")?.parse().ok()?;
            Some((number, entry.path().join("device")))
        })
        .collect();
    cards.sort();
    cards.into_iter().map(|(_, device)| device).collect()
}

fn text(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

fn number(path: &Path) -> Option<u64> {
    text(path)?.parse().ok()
}

/// `None` for something without a PCI vendor, such as the plain frame buffer
/// that the system shows before a driver is loaded.
fn identify(root: &Path, device: &Path) -> Option<Gpu> {
    let hex = |file: &str| {
        let text = text(&device.join(file))?;
        u16::from_str_radix(text.trim_start_matches("0x"), 16).ok()
    };
    let vendor = hex("vendor")?;
    let uevent = text(&device.join("uevent")).unwrap_or_default();
    let field = |name: &str| {
        uevent
            .lines()
            .find_map(|line| line.strip_prefix(name)?.strip_prefix('='))
            .map(str::to_owned)
    };
    let bus = field("PCI_SLOT_NAME");
    let driver = field("DRIVER");
    let card = device.parent().and_then(Path::file_name);
    let id = bus.clone().or_else(|| Some(card?.to_str()?.to_owned()))?;
    let name = text(&device.join("product_name"))
        .unwrap_or_else(|| names::of(root, vendor, hex("device"), hex("revision")));
    Some(Gpu {
        id: id.into(),
        name: Arc::from(name),
        driver_version: driver.as_deref().and_then(|driver| version(root, driver)),
        driver,
        vbios: text(&device.join("vbios_version")),
        bus,
        ..Gpu::default()
    })
}

/// A driver that is part of the kernel has the version of the kernel. One from
/// elsewhere tells its own, or none.
fn version(root: &Path, driver: &str) -> Option<String> {
    let module = root.join("sys/module").join(driver);
    if let Some(version) = text(&module.join("version")) {
        return Some(version);
    }
    let taint = fs::read_to_string(module.join("taint")).ok()?;
    if taint.contains('O') {
        return None;
    }
    let release = text(&root.join("proc/sys/kernel/osrelease"))?;
    Some(format!("Linux {release}"))
}

/// The values that change.
fn measure(device: &Path, gpu: &mut Gpu) {
    let file = |name: &str| number(&device.join(name));
    gpu.busy = file("gpu_busy_percent").map(|busy| busy.min(100) as f32);
    gpu.vram_used = file("mem_info_vram_used");
    gpu.vram_total = file("mem_info_vram_total");
    gpu.shared_used = file("mem_info_gtt_used");
    gpu.shared_total = file("mem_info_gtt_total");
    // A link that is down or not there reads as "Unknown", 0 or 255.
    gpu.link_speed =
        text(&device.join("current_link_speed")).filter(|speed| !speed.starts_with("Unknown"));
    gpu.link_width = file("current_link_width")
        .filter(|&width| width > 0 && width < 255)
        .map(|width| width as u32);
    for entry in fs::read_dir(device.join("hwmon"))
        .into_iter()
        .flatten()
        .flatten()
    {
        let sensor = |name: &str| number(&entry.path().join(name));
        // Thousandths of a degree, millionths of a watt, and hertz.
        gpu.temperature = sensor("temp1_input").map(|value| value as f32 / 1000.0);
        gpu.power = sensor("power1_average")
            .or_else(|| sensor("power1_input"))
            .map(|value| value as f32 / 1_000_000.0);
        gpu.clock_mhz = sensor("freq1_input").map(|value| (value / 1_000_000) as u32);
    }
}
