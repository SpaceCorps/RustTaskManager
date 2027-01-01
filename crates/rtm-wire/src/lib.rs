//! One reading of a computer as JSON: what `rtm reading` prints and what the web
//! view takes in. It holds the counters and not the rates, so the reader gets
//! the rates from two readings, as the desktop app does.

mod convert;

pub use convert::{Contents, decode, encode};
use serde::{Deserialize, Serialize};

/// Goes up when a reader of the old form would misread the new one.
pub const VERSION: u32 = 1;
/// Longer command lines are cut, to keep a reading small.
pub const COMMAND_LIMIT: usize = 2048;

#[derive(Serialize, Deserialize)]
pub(crate) struct Reading {
    pub version: u32,
    /// Milliseconds since 1970 on the computer that was read.
    pub at_ms: u64,
    pub os: String,
    pub cpu_name: String,
    pub cores: Option<u32>,
    pub base_mhz: Option<u32>,
    pub booted_ms: Option<u64>,
    pub processes: Vec<Process>,
    /// Busy and total ticks of each logical CPU.
    pub ticks: Vec<(u64, u64)>,
    pub memory: Memory,
    pub disks: Vec<Device>,
    pub networks: Vec<Device>,
    /// Missing in readings of an older rtm.
    #[serde(default)]
    pub gpus: Vec<Gpu>,
    pub volumes: Vec<(String, u64, u64)>,
    /// Missing when the sockets were not asked for.
    pub sockets: Option<Vec<Socket>>,
    pub sockets_error: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Process {
    pub pid: u32,
    pub start: u64,
    pub parent: u32,
    pub name: String,
    pub description: String,
    pub path: String,
    pub command: String,
    pub user: String,
    pub state: u8,
    pub threads: u32,
    pub cpu_ns: Option<u64>,
    pub memory: Option<u64>,
    pub io: Option<(u64, u64)>,
    pub priority: Option<u8>,
    pub kernel: bool,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Memory {
    pub total: u64,
    pub used: u64,
    pub swap_total: u64,
    pub swap_used: u64,
    pub cached: u64,
    pub committed: Option<(u64, u64)>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Device {
    pub name: String,
    pub input: u64,
    pub output: u64,
    pub busy_ns: Option<u64>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Gpu {
    pub id: String,
    pub name: String,
    pub driver: Option<String>,
    pub driver_version: Option<String>,
    pub busy: Option<f32>,
    pub vram_used: Option<u64>,
    pub vram_total: Option<u64>,
    pub shared_used: Option<u64>,
    pub shared_total: Option<u64>,
    pub temperature: Option<f32>,
    pub power: Option<f32>,
    pub clock_mhz: Option<u32>,
    pub link_speed: Option<String>,
    pub link_width: Option<u32>,
    pub vbios: Option<String>,
    pub bus: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Socket {
    pub udp: bool,
    pub local: std::net::SocketAddr,
    pub remote: Option<std::net::SocketAddr>,
    pub state: String,
    pub pid: Option<u32>,
}
