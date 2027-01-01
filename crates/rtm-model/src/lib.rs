//! Plain data types shared by every crate. Nothing here talks to the system.

mod gpu;
mod snapshot;

pub use gpu::Gpu;
pub use snapshot::{Device, Process, Snapshot, percent, total};

use std::{fmt, io, net::SocketAddr, sync::Arc, time::SystemTime};

pub type Pid = u32;

/// Identifies one process for its whole life. The operating system reuses
/// process IDs, so the start time is part of the identity.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ProcessKey {
    pub pid: Pid,
    /// Start time in the backend's own unit. Only compare it for equality or order.
    pub start: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ProcessState {
    Running,
    #[default]
    Sleeping,
    /// Waiting on a disk or a driver.
    Blocked,
    Stopped,
    Zombie,
}

impl ProcessState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Running => "Running",
            Self::Sleeping => "Idle",
            Self::Blocked => "Waiting on I/O",
            Self::Stopped => "Suspended",
            Self::Zombie => "Zombie",
        }
    }
}

/// Text that stays the same while a process lives, read once and shared.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct ProcessText {
    /// The name of the program file.
    pub name: String,
    /// What the program calls itself, such as "Microsoft Edge". Often empty.
    pub description: String,
    /// The program file. Empty when access is denied.
    pub path: String,
    /// Command line, or the executable path when the command line is hidden.
    pub command: String,
    pub user: String,
}

impl ProcessText {
    /// The friendliest name there is.
    pub fn title(&self) -> &str {
        if self.description.is_empty() {
            &self.name
        } else {
            &self.description
        }
    }
}

/// Counters for one process, as the operating system reports them.
#[derive(Clone, Debug, Default)]
pub struct RawProcess {
    pub key: ProcessKey,
    pub parent: Pid,
    pub text: Arc<ProcessText>,
    pub state: ProcessState,
    pub threads: u32,
    /// CPU time used since the process started. `None` when access is denied.
    pub cpu_ns: Option<u64>,
    pub memory: Option<u64>,
    /// Bytes read and written since the process started.
    pub io: Option<(u64, u64)>,
    pub priority: Option<Priority>,
    /// Part of the operating system kernel.
    pub kernel: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct CoreTicks {
    pub busy: u64,
    pub total: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Memory {
    pub total: u64,
    pub used: u64,
    pub swap_total: u64,
    pub swap_used: u64,
    /// Files that the system keeps in memory, and drops when apps need room.
    pub cached: u64,
    /// Memory promised to programs, and the most that can be promised.
    pub committed: Option<(u64, u64)>,
}

/// A device with two byte counters: read and write, or received and sent.
#[derive(Clone, Debug, Default)]
pub struct RawDevice {
    pub name: Arc<str>,
    pub input: u64,
    pub output: u64,
    /// Time with at least one request running. Only disks tell this.
    pub busy_ns: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Volume {
    pub mount: String,
    pub total: u64,
    pub free: u64,
}

/// Facts about the computer that stay the same while it runs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SystemInfo {
    pub cpu_name: String,
    /// Physical cores. A core can have several logical CPUs.
    pub cores: Option<u32>,
    pub base_mhz: Option<u32>,
    pub booted: Option<SystemTime>,
}

/// One reading of the whole system. Backends refill the same value, so its
/// buffers are reused.
#[derive(Clone, Debug, Default)]
pub struct RawSnapshot {
    pub processes: Vec<RawProcess>,
    pub cores: Vec<CoreTicks>,
    pub memory: Memory,
    pub disks: Vec<RawDevice>,
    pub networks: Vec<RawDevice>,
    /// Empty where the backend does not read them.
    pub gpus: Vec<Gpu>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Protocol {
    Tcp,
    Udp,
}

impl Protocol {
    pub fn label(self) -> &'static str {
        match self {
            Self::Tcp => "TCP",
            Self::Udp => "UDP",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Connection {
    pub protocol: Protocol,
    pub local: SocketAddr,
    pub remote: Option<SocketAddr>,
    pub state: &'static str,
    /// `None` when the owner belongs to another user and access is denied.
    pub pid: Option<Pid>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Priority {
    Idle,
    Low,
    Normal,
    High,
    Highest,
}

impl Priority {
    pub const ALL: [Self; 5] = [
        Self::Idle,
        Self::Low,
        Self::Normal,
        Self::High,
        Self::Highest,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Idle => "Idle",
            Self::Low => "Low",
            Self::Normal => "Normal",
            Self::High => "High",
            Self::Highest => "Highest",
        }
    }

    /// The level closest to a Unix nice value.
    pub fn from_nice(nice: i32) -> Self {
        match nice {
            ..=-10 => Self::Highest,
            -9..0 => Self::High,
            0..=4 => Self::Normal,
            5..=14 => Self::Low,
            15.. => Self::Idle,
        }
    }

    /// The Unix nice value.
    pub fn nice(self) -> i32 {
        match self {
            Self::Idle => 19,
            Self::Low => 10,
            Self::Normal => 0,
            Self::High => -5,
            Self::Highest => -10,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Ask the process to exit, so it can save its work.
    /// Windows has no such request, so there it ends the process at once.
    End,
    /// End the process at once.
    Kill,
    Suspend,
    Resume,
    SetPriority(Priority),
}

#[derive(Debug)]
pub enum ActionError {
    /// The process has exited, and its ID may belong to another process now.
    Gone,
    Denied,
    /// The process is one the system needs, or this program itself.
    Protected,
    Os(io::Error),
    /// Whoever was asked to do it says why it did not, in its own words.
    Refused(String),
}

impl fmt::Display for ActionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Gone => f.write_str("The process has already exited."),
            Self::Denied => {
                f.write_str("The system denied access. Try again as an administrator or root.")
            }
            Self::Protected => {
                f.write_str("This process is protected, because the system or this app needs it.")
            }
            Self::Os(error) => write!(f, "The system reported an error: {error}"),
            Self::Refused(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for ActionError {}

impl From<io::Error> for ActionError {
    fn from(error: io::Error) -> Self {
        // ESRCH is 3 on Linux and macOS.
        if cfg!(unix) && error.raw_os_error() == Some(3) {
            Self::Gone
        } else if error.kind() == io::ErrorKind::PermissionDenied {
            Self::Denied
        } else {
            Self::Os(error)
        }
    }
}

/// What each operating system implements.
pub trait Backend: Send {
    /// Refills `out` with the current counters.
    fn sample(&mut self, out: &mut RawSnapshot) -> io::Result<()>;
    fn info(&mut self) -> SystemInfo;
    /// Local file systems. Slower than `sample`, so call it rarely.
    fn volumes(&mut self) -> Vec<Volume>;
    /// Open TCP and UDP sockets. Slower than `sample`, so call it on demand.
    fn connections(&mut self) -> io::Result<Vec<Connection>>;
}
