//! The last hour: values for the charts, and what was running at each moment.

use rtm_model::{Device, Gpu, ProcessKey, ProcessText, Snapshot, percent};
use std::{collections::VecDeque, sync::Arc, time::SystemTime};

/// One hour at one sample per second.
const MOMENTS: usize = 3600;
/// The small chart of each logical CPU shows less.
const CORE_SAMPLES: usize = 300;
const BUSIEST: usize = 8;
const LARGEST: usize = 4;

/// The latest values of one number, oldest first, in one plain slice. Charts
/// scan it with vector instructions, which a wrapped ring would not allow.
#[derive(Debug, Default)]
pub struct Track {
    values: Vec<f32>,
    limit: usize,
}

impl Track {
    pub fn new(limit: usize) -> Self {
        Self {
            values: Vec::new(),
            limit,
        }
    }

    pub fn push(&mut self, value: f32) {
        // Dropping old values in large steps moves each value about once.
        if self.values.len() >= self.limit * 2 {
            self.values.drain(..self.limit);
        }
        self.values.push(value);
    }

    pub fn values(&self) -> &[f32] {
        &self.values[self.values.len().saturating_sub(self.limit)..]
    }
}

/// The past of one disk or network adapter, in bytes per second.
#[derive(Debug)]
pub struct DeviceTrack {
    pub name: Arc<str>,
    pub input: Track,
    pub output: Track,
    /// Percent. Stays empty for a device that does not tell it.
    pub active: Track,
}

/// The past of one GPU, in percent. A track stays empty for what the GPU does
/// not tell.
#[derive(Debug)]
pub struct GpuTrack {
    pub id: Arc<str>,
    pub busy: Track,
    /// Of the memory of the card.
    pub memory: Track,
}

/// What one process used at a past moment.
#[derive(Clone, Debug)]
pub struct Usage {
    pub key: ProcessKey,
    pub text: Arc<ProcessText>,
    pub cpu: f32,
    pub memory: u64,
}

/// The processes that used the most at one moment, busiest first.
#[derive(Clone, Debug)]
pub struct Moment {
    pub at: SystemTime,
    pub top: Box<[Usage]>,
}

/// The last hour. The newest values and the newest moment belong together. A
/// track can be shorter, for a device that was plugged in later.
#[derive(Debug)]
pub struct History {
    pub cpu: Track,
    pub memory: Track,
    pub disks: Vec<DeviceTrack>,
    pub networks: Vec<DeviceTrack>,
    pub gpus: Vec<GpuTrack>,
    pub cores: Vec<Track>,
    pub moments: VecDeque<Moment>,
}

impl Default for History {
    fn default() -> Self {
        let track = || Track::new(MOMENTS);
        Self {
            cpu: track(),
            memory: track(),
            disks: Vec::new(),
            networks: Vec::new(),
            gpus: Vec::new(),
            cores: Vec::new(),
            moments: VecDeque::new(),
        }
    }
}

impl History {
    pub fn push(&mut self, snapshot: &Snapshot) {
        self.cpu.push(snapshot.cpu);
        self.memory.push(snapshot.memory_percent());
        push_devices(&mut self.disks, &snapshot.disks);
        push_devices(&mut self.networks, &snapshot.networks);
        push_gpus(&mut self.gpus, &snapshot.gpus);
        self.cores
            .resize_with(snapshot.cores.len(), || Track::new(CORE_SAMPLES));
        for (track, &core) in self.cores.iter_mut().zip(&snapshot.cores) {
            track.push(core);
        }
        if self.moments.len() == MOMENTS {
            self.moments.pop_front();
        }
        self.moments.push_back(Moment {
            at: snapshot.at,
            top: top(snapshot),
        });
    }
}

fn push_devices(tracks: &mut Vec<DeviceTrack>, devices: &[Device]) {
    // A device that is gone takes its history along.
    tracks.retain(|track| devices.iter().any(|device| device.name == track.name));
    for device in devices {
        let index = match tracks.iter().position(|track| track.name == device.name) {
            Some(index) => index,
            None => {
                tracks.push(DeviceTrack {
                    name: Arc::clone(&device.name),
                    input: Track::new(MOMENTS),
                    output: Track::new(MOMENTS),
                    active: Track::new(MOMENTS),
                });
                tracks.len() - 1
            }
        };
        let track = &mut tracks[index];
        track.input.push(device.input as f32);
        track.output.push(device.output as f32);
        if let Some(active) = device.active {
            track.active.push(active);
        }
    }
}

fn push_gpus(tracks: &mut Vec<GpuTrack>, gpus: &[Gpu]) {
    tracks.retain(|track| gpus.iter().any(|gpu| gpu.id == track.id));
    for gpu in gpus {
        let index = match tracks.iter().position(|track| track.id == gpu.id) {
            Some(index) => index,
            None => {
                tracks.push(GpuTrack {
                    id: Arc::clone(&gpu.id),
                    busy: Track::new(MOMENTS),
                    memory: Track::new(MOMENTS),
                });
                tracks.len() - 1
            }
        };
        let track = &mut tracks[index];
        if let Some(busy) = gpu.busy {
            track.busy.push(busy);
        }
        if let Some((used, total)) = gpu.vram_used.zip(gpu.vram_total) {
            track.memory.push(percent(used, total));
        }
    }
}

fn top(snapshot: &Snapshot) -> Box<[Usage]> {
    let mut all: Vec<Usage> = snapshot
        .processes
        .iter()
        .map(|process| Usage {
            key: process.key,
            text: Arc::clone(&process.text),
            cpu: process.cpu.unwrap_or(0.0),
            memory: process.memory.unwrap_or(0),
        })
        // Idle parts of the kernel use nothing at all.
        .filter(|usage| usage.cpu > 0.0 || usage.memory > 0)
        .collect();
    // Partial sorts, because only a few of many hundred processes are kept.
    let busiest = BUSIEST.min(all.len());
    if busiest < all.len() {
        all.select_nth_unstable_by(busiest, |a, b| b.cpu.total_cmp(&a.cpu));
        let rest = &mut all[busiest..];
        let largest = LARGEST.min(rest.len());
        if largest < rest.len() {
            rest.select_nth_unstable_by_key(largest, |usage| std::cmp::Reverse(usage.memory));
        }
        all.truncate(busiest + largest);
    }
    all.sort_unstable_by(|a, b| b.cpu.total_cmp(&a.cpu).then(b.memory.cmp(&a.memory)));
    all.into_boxed_slice()
}
