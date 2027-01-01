//! Readings with rates, as the engine hands them to the user interfaces.

use crate::{Gpu, Memory, Pid, Priority, ProcessKey, ProcessState, ProcessText};
use std::{sync::Arc, time::SystemTime};

/// One process, with rates since the previous sample. A value is `None` when
/// the system denies access to it.
#[derive(Clone, Debug)]
pub struct Process {
    pub key: ProcessKey,
    pub parent: Pid,
    pub text: Arc<ProcessText>,
    pub state: ProcessState,
    pub threads: u32,
    /// Percent of the whole machine, so all processes add up to at most 100.
    pub cpu: Option<f32>,
    pub memory: Option<u64>,
    /// Bytes read and written per second.
    pub io: Option<(u64, u64)>,
    pub priority: Option<Priority>,
    pub kernel: bool,
}

/// Bytes per second: read and written, or received and sent.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Device {
    pub name: Arc<str>,
    pub input: u64,
    pub output: u64,
    /// Percent of the time that a disk was busy.
    pub active: Option<f32>,
}

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub at: SystemTime,
    /// Goes up by one with every sample.
    pub number: u64,
    pub processes: Vec<Process>,
    /// Percent of the whole machine.
    pub cpu: f32,
    /// Percent of each logical CPU.
    pub cores: Vec<f32>,
    pub memory: Memory,
    pub disks: Vec<Device>,
    pub networks: Vec<Device>,
    pub gpus: Vec<Gpu>,
}

impl Snapshot {
    pub fn memory_percent(&self) -> f32 {
        percent(self.memory.used, self.memory.total)
    }

    pub fn find(&self, key: ProcessKey) -> Option<&Process> {
        self.processes.iter().find(|process| process.key == key)
    }
}

/// The sum over all devices.
pub fn total(devices: &[Device]) -> (u64, u64) {
    devices.iter().fold((0, 0), |(input, output), device| {
        (input + device.input, output + device.output)
    })
}

/// `part` of `whole`, from 0 to 100.
pub fn percent(part: u64, whole: u64) -> f32 {
    if whole == 0 {
        0.0
    } else {
        (part as f64 / whole as f64 * 100.0).min(100.0) as f32
    }
}
