//! Compares each reading of the counters with the one before. It does not read
//! anything itself, so it works for a computer that is somewhere else too.

use rtm_model::{
    CoreTicks, Device, Process, ProcessKey, RawDevice, RawProcess, RawSnapshot, Snapshot, percent,
};
use rustc_hash::FxHashMap;
use std::{
    sync::Arc,
    time::{Duration, SystemTime},
};

/// The counters of one process at the previous sample.
#[derive(Clone, Copy)]
struct Counters {
    cpu_ns: Option<u64>,
    io: Option<(u64, u64)>,
}

struct Previous {
    at: Duration,
    processes: FxHashMap<ProcessKey, Counters>,
    cores: Vec<CoreTicks>,
    disks: Vec<RawDevice>,
    networks: Vec<RawDevice>,
}

#[derive(Default)]
pub struct Rates {
    previous: Option<Previous>,
    number: u64,
}

impl Rates {
    /// `at` is when the counters were read, on a clock that never goes back,
    /// counted from any fixed moment. `wall` is the time of day then. All rates
    /// are zero in the first snapshot.
    pub fn compare(&mut self, raw: &RawSnapshot, at: Duration, wall: SystemTime) -> Snapshot {
        let previous = self.previous.as_ref();
        let elapsed = previous.map_or(Duration::ZERO, |previous| at.saturating_sub(previous.at));
        // The processor time that the whole machine had since then.
        let capacity = elapsed.as_nanos() as f64 * raw.cores.len().max(1) as f64;

        let processes = raw
            .processes
            .iter()
            .map(|process| {
                let before = previous.map(|previous| {
                    // A process that was not there before started from zero.
                    previous
                        .processes
                        .get(&process.key)
                        .copied()
                        .unwrap_or(Counters {
                            cpu_ns: Some(0),
                            io: Some((0, 0)),
                        })
                });
                convert(process, before, elapsed, capacity)
            })
            .collect();

        let core_change = |index: usize, now: &CoreTicks| {
            let before = previous.and_then(|previous| previous.cores.get(index));
            before.map_or((0, 0), |before| {
                (
                    now.busy.saturating_sub(before.busy),
                    now.total.saturating_sub(before.total),
                )
            })
        };
        let changes: Vec<(u64, u64)> = raw
            .cores
            .iter()
            .enumerate()
            .map(|(index, now)| core_change(index, now))
            .collect();
        let (busy, all) = changes
            .iter()
            .fold((0, 0), |sum, change| (sum.0 + change.0, sum.1 + change.1));

        self.number += 1;
        let snapshot = Snapshot {
            at: wall,
            number: self.number,
            processes,
            cpu: percent(busy, all),
            cores: changes
                .iter()
                .map(|&(busy, all)| percent(busy, all))
                .collect(),
            memory: raw.memory,
            gpus: raw.gpus.clone(),
            disks: devices(
                &raw.disks,
                previous.map(|previous| &*previous.disks),
                elapsed,
            ),
            networks: devices(
                &raw.networks,
                previous.map(|previous| &*previous.networks),
                elapsed,
            ),
        };
        self.remember(raw, at);
        snapshot
    }

    fn remember(&mut self, raw: &RawSnapshot, at: Duration) {
        let mut processes = self
            .previous
            .take()
            .map(|previous| previous.processes)
            .unwrap_or_default();
        processes.clear();
        processes.extend(raw.processes.iter().map(|process| {
            (
                process.key,
                Counters {
                    cpu_ns: process.cpu_ns,
                    io: process.io,
                },
            )
        }));
        self.previous = Some(Previous {
            at,
            processes,
            cores: raw.cores.clone(),
            disks: raw.disks.clone(),
            networks: raw.networks.clone(),
        });
    }
}

fn convert(
    process: &RawProcess,
    before: Option<Counters>,
    elapsed: Duration,
    capacity: f64,
) -> Process {
    let cpu = process.cpu_ns.map(|now| {
        let before = before.and_then(|before| before.cpu_ns).unwrap_or(now);
        if capacity > 0.0 {
            (now.saturating_sub(before) as f64 / capacity * 100.0).min(100.0) as f32
        } else {
            0.0
        }
    });
    let io = process.io.map(|now| {
        let before = before.and_then(|before| before.io).unwrap_or(now);
        (
            per_second(now.0, before.0, elapsed),
            per_second(now.1, before.1, elapsed),
        )
    });
    Process {
        key: process.key,
        parent: process.parent,
        text: Arc::clone(&process.text),
        state: process.state,
        threads: process.threads,
        cpu,
        memory: process.memory,
        io,
        priority: process.priority,
        kernel: process.kernel,
    }
}

fn devices(now: &[RawDevice], before: Option<&[RawDevice]>, elapsed: Duration) -> Vec<Device> {
    now.iter()
        .map(|device| {
            // A device that was just plugged in has no rate yet.
            let old = before
                .and_then(|before| before.iter().find(|old| old.name == device.name))
                .unwrap_or(device);
            Device {
                name: Arc::clone(&device.name),
                input: per_second(device.input, old.input, elapsed),
                output: per_second(device.output, old.output, elapsed),
                active: device.busy_ns.zip(old.busy_ns).map(|(now, before)| {
                    percent(now.saturating_sub(before), elapsed.as_nanos() as u64)
                }),
            }
        })
        .collect()
}

/// A counter that went down was reset, which counts as no traffic.
fn per_second(now: u64, before: u64, elapsed: Duration) -> u64 {
    if elapsed.is_zero() {
        return 0;
    }
    (now.saturating_sub(before) as f64 / elapsed.as_secs_f64()) as u64
}
