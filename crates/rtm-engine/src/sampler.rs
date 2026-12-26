use rtm_model::{
    Backend, CoreTicks, Device, Process, ProcessKey, RawDevice, RawProcess, RawSnapshot, Snapshot,
    SystemInfo, Volume, percent,
};
use rustc_hash::FxHashMap;
use std::{
    io,
    sync::Arc,
    time::{Duration, Instant, SystemTime},
};

/// The counters of one process at the previous sample.
#[derive(Clone, Copy)]
struct Counters {
    cpu_ns: Option<u64>,
    io: Option<(u64, u64)>,
}

/// Reads the system, and compares each reading with the one before.
pub struct Sampler {
    backend: Box<dyn Backend>,
    raw: RawSnapshot,
    previous: Option<Previous>,
    number: u64,
}

struct Previous {
    at: Instant,
    processes: FxHashMap<ProcessKey, Counters>,
    cores: Vec<CoreTicks>,
    disks: Vec<RawDevice>,
    networks: Vec<RawDevice>,
}

impl Sampler {
    pub fn new(backend: Box<dyn Backend>) -> Self {
        Self {
            backend,
            raw: RawSnapshot::default(),
            previous: None,
            number: 0,
        }
    }

    /// All rates are zero in the first snapshot.
    pub fn sample(&mut self) -> io::Result<Snapshot> {
        self.backend.sample(&mut self.raw)?;
        Ok(self.compare(Instant::now()))
    }

    pub fn info(&mut self) -> SystemInfo {
        self.backend.info()
    }

    pub fn volumes(&mut self) -> Vec<Volume> {
        self.backend.volumes()
    }

    fn compare(&mut self, at: Instant) -> Snapshot {
        let raw = &self.raw;
        let previous = self.previous.as_ref();
        let elapsed = previous.map_or(Duration::ZERO, |previous| at - previous.at);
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
            at: SystemTime::now(),
            number: self.number,
            processes,
            cpu: percent(busy, all),
            cores: changes
                .iter()
                .map(|&(busy, all)| percent(busy, all))
                .collect(),
            memory: raw.memory,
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
        self.remember(at);
        snapshot
    }

    fn remember(&mut self, at: Instant) {
        let mut processes = self
            .previous
            .take()
            .map(|previous| previous.processes)
            .unwrap_or_default();
        processes.clear();
        processes.extend(self.raw.processes.iter().map(|process| {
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
            cores: self.raw.cores.clone(),
            disks: self.raw.disks.clone(),
            networks: self.raw.networks.clone(),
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

#[cfg(test)]
mod tests {
    use super::*;
    use rtm_model::{Connection, Memory};

    struct Nothing;

    impl Backend for Nothing {
        fn sample(&mut self, _: &mut RawSnapshot) -> io::Result<()> {
            Ok(())
        }
        fn info(&mut self) -> SystemInfo {
            SystemInfo::default()
        }
        fn volumes(&mut self) -> Vec<Volume> {
            Vec::new()
        }
        fn connections(&mut self) -> io::Result<Vec<Connection>> {
            Ok(Vec::new())
        }
    }

    fn process(pid: u32, start: u64, cpu_ms: u64, read: u64) -> RawProcess {
        RawProcess {
            key: ProcessKey { pid, start },
            cpu_ns: Some(cpu_ms * 1_000_000),
            io: Some((read, 0)),
            ..RawProcess::default()
        }
    }

    fn reading(processes: Vec<RawProcess>, busy: u64, total: u64, received: u64) -> RawSnapshot {
        RawSnapshot {
            processes,
            cores: vec![CoreTicks { busy, total }, CoreTicks { busy: 0, total }],
            memory: Memory::default(),
            disks: Vec::new(),
            networks: vec![RawDevice {
                name: "en0".into(),
                input: received,
                output: 0,
                busy_ns: Some(received * 100_000),
            }],
        }
    }

    #[test]
    fn rates_are_changes_over_time() {
        let mut sampler = Sampler::new(Box::new(Nothing));
        let start = Instant::now();
        sampler.raw = reading(
            vec![process(1, 10, 5000, 100), process(2, 10, 900, 0)],
            500,
            1000,
            4000,
        );
        let first = sampler.compare(start);
        assert_eq!(first.cpu, 0.0);
        assert_eq!(first.processes[0].cpu, Some(0.0));

        // Two seconds later. Process 2 exited, and a new one got its ID.
        sampler.raw = reading(
            vec![process(1, 10, 6000, 1100), process(2, 99, 400, 0)],
            600,
            1200,
            1000,
        );
        let second = sampler.compare(start + Duration::from_secs(2));
        // One second of CPU time, out of two seconds on two cores.
        assert_eq!(second.processes[0].cpu, Some(25.0));
        assert_eq!(second.processes[0].io, Some((500, 0)));
        assert_eq!(second.processes[1].cpu, Some(10.0));
        assert_eq!(second.cores, [50.0, 0.0]);
        assert_eq!(second.cpu, 25.0);
        // The network counter was reset.
        assert_eq!(second.networks[0].input, 0);
        assert_eq!(second.networks[0].active, Some(0.0));
        sampler.raw.networks[0].busy_ns = Some(600_000_000);
        let third = sampler.compare(start + Duration::from_secs(3));
        assert_eq!(third.networks[0].active, Some(50.0));
    }

    #[test]
    fn denied_values_stay_unknown() {
        let mut sampler = Sampler::new(Box::new(Nothing));
        let mut hidden = process(1, 1, 0, 0);
        (hidden.cpu_ns, hidden.io) = (None, None);
        sampler.raw = reading(vec![hidden], 0, 1, 0);
        let start = Instant::now();
        sampler.compare(start);
        let snapshot = sampler.compare(start + Duration::from_secs(1));
        assert_eq!(snapshot.processes[0].cpu, None);
        assert_eq!(snapshot.processes[0].io, None);
    }
}
