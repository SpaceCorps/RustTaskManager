//! CPU, memory, disk and network counters of the whole system.

use crate::{parse, read_again};
use rtm_model::{CoreTicks, Memory, RawDevice, RawSnapshot, Volume};
use rustc_hash::FxHashMap;
use std::{ffi::CString, fs, fs::File, io, path::Path, sync::Arc};

pub struct System {
    stat: File,
    meminfo: File,
    /// Missing in some containers.
    diskstats: Option<File>,
    net: Option<File>,
    buffer: Vec<u8>,
    disks: Devices,
    networks: Devices,
}

impl System {
    pub fn new() -> io::Result<Self> {
        Ok(Self {
            stat: File::open("/proc/stat")?,
            meminfo: File::open("/proc/meminfo")?,
            diskstats: File::open("/proc/diskstats").ok(),
            net: File::open("/proc/net/dev").ok(),
            buffer: Vec::new(),
            disks: Devices::new(is_disk),
            networks: Devices::new(is_network_adapter),
        })
    }

    pub fn sample(&mut self, out: &mut RawSnapshot) -> io::Result<()> {
        out.cores.clear();
        for line in parse::lines(read_again(&self.stat, &mut self.buffer)?) {
            if !line.starts_with(b"cpu") {
                break;
            }
            // The first line is the sum of all cores.
            if !line.starts_with(b"cpu ") {
                out.cores.push(core_ticks(line));
            }
        }
        out.memory = memory(read_again(&self.meminfo, &mut self.buffer)?);

        out.disks.clear();
        if let Some(file) = &self.diskstats {
            for line in parse::lines(read_again(file, &mut self.buffer)?) {
                let mut fields = parse::fields(line);
                if let Some(name) = fields.nth(2)
                    && let Some(name) = self.disks.name(name)
                    && let Some(read) = fields.nth(2).and_then(parse::number)
                    && let Some(written) = fields.nth(3).and_then(parse::number)
                {
                    // The kernel counts in units of 512 bytes for every disk.
                    out.disks.push(RawDevice {
                        name,
                        input: read * 512,
                        output: written * 512,
                    });
                }
            }
        }

        out.networks.clear();
        if let Some(file) = &self.net {
            for line in parse::lines(read_again(file, &mut self.buffer)?).skip(2) {
                if let Some(colon) = line.iter().position(|&byte| byte == b':')
                    && let Some(name) = self.networks.name(line[..colon].trim_ascii())
                {
                    let mut fields = parse::fields(&line[colon + 1..]);
                    if let Some(received) = fields.next().and_then(parse::number)
                        && let Some(sent) = fields.nth(7).and_then(parse::number)
                    {
                        out.networks.push(RawDevice {
                            name,
                            input: received,
                            output: sent,
                        });
                    }
                }
            }
        }
        Ok(())
    }
}

/// Remembers which device names to show, so `/sys` is asked once per device.
struct Devices {
    wanted: fn(&str) -> bool,
    known: FxHashMap<Vec<u8>, Option<Arc<str>>>,
}

impl Devices {
    fn new(wanted: fn(&str) -> bool) -> Self {
        Self {
            wanted,
            known: FxHashMap::default(),
        }
    }

    fn name(&mut self, name: &[u8]) -> Option<Arc<str>> {
        if let Some(known) = self.known.get(name) {
            return known.clone();
        }
        let text = String::from_utf8_lossy(name);
        let shown = (self.wanted)(&text).then(|| Arc::from(&*text));
        self.known.insert(name.to_vec(), shown.clone());
        shown
    }
}

/// Whole disks only. Partitions, and devices that are built on top of a disk,
/// would count the same bytes twice.
fn is_disk(name: &str) -> bool {
    let virtual_prefixes = ["loop", "ram", "zram", "dm-", "md"];
    !virtual_prefixes
        .iter()
        .any(|prefix| name.starts_with(prefix))
        && Path::new("/sys/block").join(name).exists()
}

/// Adapters with a device behind them. Bridges and tunnels would count the same
/// bytes twice.
fn is_network_adapter(name: &str) -> bool {
    let adapters = Path::new("/sys/class/net");
    let is_real = |name: &str| adapters.join(name).join("device").exists();
    if is_real(name) {
        return true;
    }
    // Inside a container no adapter has a device, so show all but loopback.
    name != "lo"
        && !fs::read_dir(adapters)
            .into_iter()
            .flatten()
            .flatten()
            .any(|entry| is_real(&entry.file_name().to_string_lossy()))
}

fn core_ticks(line: &[u8]) -> CoreTicks {
    // user, nice, system, idle, iowait, irq, softirq, steal. The guest times that
    // follow are part of user and nice already.
    let mut ticks = [0; 8];
    for (slot, field) in ticks.iter_mut().zip(parse::fields(line).skip(1)) {
        *slot = parse::number(field).unwrap_or(0);
    }
    let total = ticks.iter().sum();
    CoreTicks {
        busy: total - ticks[3] - ticks[4],
        total,
    }
}

fn memory(text: &[u8]) -> Memory {
    let value = |key: &[u8]| {
        parse::lines(text)
            .find_map(|line| line.strip_prefix(key))
            .and_then(|rest| parse::fields(rest).next())
            .and_then(parse::number)
            .unwrap_or(0)
            * 1024
    };
    let (total, swap_total) = (value(b"MemTotal:"), value(b"SwapTotal:"));
    Memory {
        total,
        used: total.saturating_sub(value(b"MemAvailable:")),
        swap_total,
        swap_used: swap_total.saturating_sub(value(b"SwapFree:")),
    }
}

/// File systems on local disks. A network share is left out, because asking an
/// unreachable server for its size blocks for minutes.
pub fn volumes() -> Vec<Volume> {
    let mounts = fs::read_to_string("/proc/self/mounts").unwrap_or_default();
    let mut seen = Vec::new();
    let mut volumes = Vec::new();
    for line in mounts.lines() {
        let mut fields = line.split(' ');
        let (Some(device), Some(mount), Some(kind)) = (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        let local = device.starts_with("/dev/") || kind == "zfs" || kind == "btrfs";
        // Snaps are read-only images, and always full.
        if !local || kind == "squashfs" || device.starts_with("/dev/loop") || seen.contains(&device)
        {
            continue;
        }
        seen.push(device);
        let mount = unescape(mount);
        if let Some((total, free)) = space(&mount) {
            volumes.push(Volume { mount, total, free });
        }
    }
    volumes
}

/// Undoes the octal escapes of `/proc/self/mounts`.
fn unescape(text: &str) -> String {
    text.replace("\\040", " ")
        .replace("\\011", "\t")
        .replace("\\012", "\n")
        .replace("\\134", "\\")
}

fn space(mount: &str) -> Option<(u64, u64)> {
    let path = CString::new(mount).ok()?;
    // SAFETY: `statvfs` only holds numbers, for which zero is valid.
    let mut answer: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: the path is a C string and `answer` is valid for the write.
    if unsafe { libc::statvfs(path.as_ptr(), &mut answer) } != 0 || answer.f_blocks == 0 {
        return None;
    }
    // These fields are 32 bits wide on some targets.
    #[allow(clippy::unnecessary_cast)]
    let (unit, total, free) = (
        answer.f_frsize as u64,
        answer.f_blocks as u64,
        answer.f_bavail as u64,
    );
    Some((total * unit, free * unit))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iowait_counts_as_idle() {
        let ticks = core_ticks(b"cpu0 10 1 5 100 20 2 3 4 50 60");
        assert_eq!((ticks.busy, ticks.total), (25, 145));
    }

    #[test]
    fn used_memory_leaves_out_the_cache() {
        let text = b"MemTotal: 1000 kB\nMemFree: 100 kB\nMemAvailable: 600 kB\nSwapTotal: 50 kB\nSwapFree: 20 kB\n";
        assert_eq!(
            memory(text),
            Memory {
                total: 1000 * 1024,
                used: 400 * 1024,
                swap_total: 50 * 1024,
                swap_used: 30 * 1024,
            }
        );
    }
}
