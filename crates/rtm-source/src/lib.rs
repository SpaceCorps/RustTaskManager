//! What the user interface asks of the computer it shows. The desktop app
//! answers for the computer it runs on, and the web view for one that is
//! somewhere else.

use rtm_history::History;
use rtm_model::{Action, ActionError, Connection, Pid, ProcessKey, Snapshot, SystemInfo, Volume};
use std::{
    io,
    sync::Arc,
    time::{Duration, SystemTime},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub interval: Duration,
    pub paused: bool,
    /// Whether somebody looks at the sockets. Listing them is slow.
    pub sockets: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            interval: Duration::from_secs(1),
            paused: false,
            sockets: false,
        }
    }
}

/// The answer to the latest socket listing.
#[derive(Clone, Debug, Default)]
pub struct Sockets {
    /// `None` until the first listing is done.
    pub list: Option<Arc<[Connection]>>,
    pub error: Option<String>,
}

/// The system of the computer that is shown, which is not always the system
/// that the interface runs on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Os {
    #[default]
    Linux,
    Windows,
    MacOs,
}

impl Os {
    /// The system that this program was built for.
    pub fn current() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::MacOs
        } else {
            Self::Linux
        }
    }
}

/// Changes the computer.
pub trait Control {
    /// Whether [`Control::act`] refuses to touch a process.
    fn is_protected(&self, pid: Pid, name: &str, kernel: bool) -> bool;
    fn act(
        &self,
        key: ProcessKey,
        name: &str,
        kernel: bool,
        action: Action,
    ) -> Result<(), ActionError>;
    fn start(&self, command: &str, elevated: bool) -> io::Result<()>;
}

/// Readings of one computer.
pub trait Source {
    fn settings(&self) -> Settings;
    fn set(&self, settings: Settings);
    /// Reads now instead of at the next interval.
    fn refresh(&self);
    fn snapshot(&self) -> Option<Arc<Snapshot>>;
    fn info(&self) -> Arc<SystemInfo>;
    fn volumes(&self) -> Arc<[Volume]>;
    fn sockets(&self) -> Sockets;
    fn has_ports(&self) -> bool {
        true
    }
    /// Why the latest reading failed, if it did.
    fn error(&self) -> Option<String>;
    /// Calls `read` once with the history.
    fn history(&self, read: &mut dyn FnMut(&History));
    fn os(&self) -> Os;
    /// The time of day on the computer that is shown.
    fn now(&self) -> SystemTime;
    /// `None` when the computer can only be looked at.
    fn control(&self) -> Option<&dyn Control>;
    /// The instruction set that searches and charts use, when the person can
    /// choose a computer by it.
    fn instructions(&self) -> Option<&'static str>;
}

impl<'a> dyn Source + 'a {
    /// Runs `read` on the history and returns its result.
    pub fn with_history<T>(&self, read: impl FnOnce(&History) -> T) -> T {
        let mut read = Some(read);
        let mut result = None;
        self.history(&mut |history| {
            if let Some(read) = read.take() {
                result = Some(read(history));
            }
        });
        result.expect("a source calls `read` once")
    }
}
