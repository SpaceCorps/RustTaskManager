use crate::{COMMAND_LIMIT, Device, Gpu, Memory, Process, Reading, Socket, VERSION};
use rtm_model::{
    Connection, CoreTicks, Priority, ProcessKey, ProcessState, ProcessText, Protocol, RawDevice,
    RawProcess, RawSnapshot, SystemInfo, Volume,
};
use std::{
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// What a reading holds.
pub struct Contents {
    /// When it was read, on the clock of that computer.
    pub at: SystemTime,
    /// "linux", "windows" or "macos".
    pub os: String,
    pub info: SystemInfo,
    pub raw: RawSnapshot,
    pub volumes: Vec<Volume>,
    /// `None` when the sockets were not listed, `Err` when listing failed.
    pub sockets: Option<Result<Vec<Connection>, String>>,
}

const STATES: [ProcessState; 5] = [
    ProcessState::Running,
    ProcessState::Sleeping,
    ProcessState::Blocked,
    ProcessState::Stopped,
    ProcessState::Zombie,
];

/// The states of a socket that a backend can report. Others become empty.
const SOCKET_STATES: [&str; 7] = [
    "Listening",
    "Established",
    "Connecting",
    "Accepting",
    "Closing",
    "Time wait",
    "Closed",
];

fn millis(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_millis() as u64)
}

fn time(millis: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_millis(millis)
}

fn cut(text: &str) -> String {
    match text.char_indices().nth(COMMAND_LIMIT) {
        Some((at, _)) => text[..at].to_owned(),
        None => text.to_owned(),
    }
}

fn device(device: &RawDevice) -> Device {
    Device {
        name: device.name.to_string(),
        input: device.input,
        output: device.output,
        busy_ns: device.busy_ns,
    }
}

fn raw_device(device: Device) -> RawDevice {
    RawDevice {
        name: device.name.into(),
        input: device.input,
        output: device.output,
        busy_ns: device.busy_ns,
    }
}

fn gpu(gpu: &rtm_model::Gpu) -> Gpu {
    Gpu {
        id: gpu.id.to_string(),
        name: gpu.name.to_string(),
        driver: gpu.driver.clone(),
        driver_version: gpu.driver_version.clone(),
        busy: gpu.busy,
        vram_used: gpu.vram_used,
        vram_total: gpu.vram_total,
        shared_used: gpu.shared_used,
        shared_total: gpu.shared_total,
        temperature: gpu.temperature,
        power: gpu.power,
        clock_mhz: gpu.clock_mhz,
        link_speed: gpu.link_speed.clone(),
        link_width: gpu.link_width,
        vbios: gpu.vbios.clone(),
        bus: gpu.bus.clone(),
    }
}

fn raw_gpu(gpu: Gpu) -> rtm_model::Gpu {
    rtm_model::Gpu {
        id: gpu.id.into(),
        name: gpu.name.into(),
        driver: gpu.driver,
        driver_version: gpu.driver_version,
        busy: gpu.busy,
        vram_used: gpu.vram_used,
        vram_total: gpu.vram_total,
        shared_used: gpu.shared_used,
        shared_total: gpu.shared_total,
        temperature: gpu.temperature,
        power: gpu.power,
        clock_mhz: gpu.clock_mhz,
        link_speed: gpu.link_speed,
        link_width: gpu.link_width,
        vbios: gpu.vbios,
        bus: gpu.bus,
    }
}

/// Writes a reading as one line of JSON.
pub fn encode(contents: &Contents) -> serde_json::Result<String> {
    let raw = &contents.raw;
    let (sockets, sockets_error) = match &contents.sockets {
        Some(Ok(list)) => (
            Some(
                list.iter()
                    .map(|socket| Socket {
                        udp: socket.protocol == Protocol::Udp,
                        local: socket.local,
                        remote: socket.remote,
                        state: socket.state.to_owned(),
                        pid: socket.pid,
                    })
                    .collect(),
            ),
            None,
        ),
        Some(Err(error)) => (None, Some(error.clone())),
        None => (None, None),
    };
    serde_json::to_string(&Reading {
        version: VERSION,
        at_ms: millis(contents.at),
        os: contents.os.clone(),
        cpu_name: contents.info.cpu_name.clone(),
        cores: contents.info.cores,
        base_mhz: contents.info.base_mhz,
        booted_ms: contents.info.booted.map(millis),
        processes: raw
            .processes
            .iter()
            .map(|process| Process {
                pid: process.key.pid,
                start: process.key.start,
                parent: process.parent,
                name: process.text.name.clone(),
                description: process.text.description.clone(),
                path: process.text.path.clone(),
                command: cut(&process.text.command),
                user: process.text.user.clone(),
                state: STATES
                    .iter()
                    .position(|&state| state == process.state)
                    .unwrap_or(1) as u8,
                threads: process.threads,
                cpu_ns: process.cpu_ns,
                memory: process.memory,
                io: process.io,
                priority: process.priority.and_then(|priority| {
                    let at = Priority::ALL.iter().position(|&one| one == priority)?;
                    Some(at as u8)
                }),
                kernel: process.kernel,
            })
            .collect(),
        ticks: raw
            .cores
            .iter()
            .map(|core| (core.busy, core.total))
            .collect(),
        memory: Memory {
            total: raw.memory.total,
            used: raw.memory.used,
            swap_total: raw.memory.swap_total,
            swap_used: raw.memory.swap_used,
            cached: raw.memory.cached,
            committed: raw.memory.committed,
        },
        disks: raw.disks.iter().map(device).collect(),
        networks: raw.networks.iter().map(device).collect(),
        gpus: raw.gpus.iter().map(gpu).collect(),
        volumes: contents
            .volumes
            .iter()
            .map(|volume| (volume.mount.clone(), volume.total, volume.free))
            .collect(),
        sockets,
        sockets_error,
    })
}

/// Reads what [`encode`] wrote.
pub fn decode(text: &str) -> Result<Contents, String> {
    let reading: Reading =
        serde_json::from_str(text).map_err(|error| format!("Not a reading: {error}"))?;
    if reading.version != VERSION {
        return Err(format!(
            "rtm on that computer writes version {} of a reading, and this page reads version {VERSION}.",
            reading.version
        ));
    }
    let processes = reading
        .processes
        .into_iter()
        .map(|process| RawProcess {
            key: ProcessKey {
                pid: process.pid,
                start: process.start,
            },
            parent: process.parent,
            text: Arc::new(ProcessText {
                name: process.name,
                description: process.description,
                path: process.path,
                command: process.command,
                user: process.user,
            }),
            state: STATES
                .get(usize::from(process.state))
                .copied()
                .unwrap_or_default(),
            threads: process.threads,
            cpu_ns: process.cpu_ns,
            memory: process.memory,
            io: process.io,
            priority: process
                .priority
                .and_then(|at| Priority::ALL.get(usize::from(at)).copied()),
            kernel: process.kernel,
        })
        .collect();
    let memory = reading.memory;
    let sockets = match (reading.sockets, reading.sockets_error) {
        (Some(list), _) => Some(Ok(list
            .into_iter()
            .map(|socket| Connection {
                protocol: if socket.udp {
                    Protocol::Udp
                } else {
                    Protocol::Tcp
                },
                local: socket.local,
                remote: socket.remote,
                state: SOCKET_STATES
                    .into_iter()
                    .find(|&state| state == socket.state)
                    .unwrap_or(""),
                pid: socket.pid,
            })
            .collect())),
        (None, Some(error)) => Some(Err(error)),
        (None, None) => None,
    };
    Ok(Contents {
        at: time(reading.at_ms),
        os: reading.os,
        info: SystemInfo {
            cpu_name: reading.cpu_name,
            cores: reading.cores,
            base_mhz: reading.base_mhz,
            booted: reading.booted_ms.map(time),
        },
        raw: RawSnapshot {
            processes,
            cores: reading
                .ticks
                .into_iter()
                .map(|(busy, total)| CoreTicks { busy, total })
                .collect(),
            memory: rtm_model::Memory {
                total: memory.total,
                used: memory.used,
                swap_total: memory.swap_total,
                swap_used: memory.swap_used,
                cached: memory.cached,
                committed: memory.committed,
            },
            disks: reading.disks.into_iter().map(raw_device).collect(),
            networks: reading.networks.into_iter().map(raw_device).collect(),
            gpus: reading.gpus.into_iter().map(raw_gpu).collect(),
        },
        volumes: reading
            .volumes
            .into_iter()
            .map(|(mount, total, free)| Volume { mount, total, free })
            .collect(),
        sockets,
    })
}
