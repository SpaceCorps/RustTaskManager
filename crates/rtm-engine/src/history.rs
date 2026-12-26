use rtm_model::{ProcessKey, ProcessText, Snapshot, total};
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

/// The last hour. The values of every track and the moments line up, except for
/// `cores`, which is shorter.
#[derive(Debug)]
pub struct History {
    pub cpu: Track,
    pub memory: Track,
    pub disk_read: Track,
    pub disk_write: Track,
    pub net_in: Track,
    pub net_out: Track,
    pub cores: Vec<Track>,
    pub moments: VecDeque<Moment>,
}

impl Default for History {
    fn default() -> Self {
        let track = || Track::new(MOMENTS);
        Self {
            cpu: track(),
            memory: track(),
            disk_read: track(),
            disk_write: track(),
            net_in: track(),
            net_out: track(),
            cores: Vec::new(),
            moments: VecDeque::new(),
        }
    }
}

impl History {
    pub fn push(&mut self, snapshot: &Snapshot) {
        self.cpu.push(snapshot.cpu);
        self.memory.push(snapshot.memory_percent());
        let (read, write) = total(&snapshot.disks);
        self.disk_read.push(read as f32);
        self.disk_write.push(write as f32);
        let (received, sent) = total(&snapshot.networks);
        self.net_in.push(received as f32);
        self.net_out.push(sent as f32);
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

#[cfg(test)]
mod tests {
    use super::*;
    use rtm_model::{Memory, Process, ProcessState};

    #[test]
    fn a_track_keeps_the_latest_values() {
        let mut track = Track::new(3);
        for value in 0..20 {
            track.push(value as f32);
            let newest = value as f32;
            assert_eq!(track.values().last(), Some(&newest));
            assert_eq!(track.values().len(), (value + 1).min(3));
        }
        assert_eq!(track.values(), [17.0, 18.0, 19.0]);
    }

    #[test]
    fn a_moment_holds_the_busiest_and_the_largest() {
        let processes = (0..100u32)
            .map(|pid| Process {
                key: ProcessKey { pid, start: 1 },
                parent: 0,
                text: Arc::default(),
                state: ProcessState::Sleeping,
                threads: 1,
                cpu: Some(pid as f32 / 10.0),
                // The largest processes are the idle ones.
                memory: Some(u64::from(1000 - pid)),
                io: None,
                priority: None,
                kernel: false,
            })
            .collect();
        let mut history = History::default();
        history.push(&Snapshot {
            at: SystemTime::now(),
            number: 1,
            processes,
            cpu: 50.0,
            cores: vec![50.0],
            memory: Memory::default(),
            disks: Vec::new(),
            networks: Vec::new(),
        });
        let pids: Vec<u32> = history.moments[0]
            .top
            .iter()
            .map(|top| top.key.pid)
            .collect();
        assert_eq!(pids, [99, 98, 97, 96, 95, 94, 93, 92, 3, 2, 1, 0]);
    }
}
