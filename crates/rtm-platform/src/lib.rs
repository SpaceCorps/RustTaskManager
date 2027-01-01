//! Picks the backend for the target operating system, and refuses actions that
//! would take the system down.

#[cfg(target_os = "linux")]
use rtm_linux::{LinuxBackend as System, act as system_act};
#[cfg(target_os = "macos")]
use rtm_macos::{MacBackend as System, act as system_act};
#[cfg(windows)]
use rtm_windows::{WindowsBackend as System, act as system_act};

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
compile_error!("RustTaskManager runs on Linux, macOS and Windows.");

mod start;

pub use start::start;

use rtm_model::{Action, ActionError, Backend, Pid, ProcessKey};
use std::io;

pub fn backend() -> io::Result<Box<dyn Backend>> {
    Ok(Box::new(System::new()?))
}

/// Whether [`act`] refuses to touch a process.
pub fn is_protected(pid: Pid, name: &str, kernel: bool) -> bool {
    pid == std::process::id() || rtm_vital::is_vital(std::env::consts::OS, pid, name, kernel)
}

pub fn act(key: ProcessKey, name: &str, kernel: bool, action: Action) -> Result<(), ActionError> {
    if is_protected(key.pid, name, kernel) {
        return Err(ActionError::Protected);
    }
    system_act(key, action)
}
