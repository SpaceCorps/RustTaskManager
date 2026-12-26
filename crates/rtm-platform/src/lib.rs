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

/// Processes whose end takes the whole session or the machine down.
#[cfg(target_os = "linux")]
const VITAL: &[&str] = &[];
#[cfg(target_os = "macos")]
const VITAL: &[&str] = &["launchd", "WindowServer", "loginwindow"];
#[cfg(windows)]
const VITAL: &[&str] = &[
    "csrss.exe",
    "lsass.exe",
    "Memory Compression",
    "Registry",
    "Secure System",
    "services.exe",
    "smss.exe",
    "wininit.exe",
    "winlogon.exe",
];

/// Whether [`act`] refuses to touch a process.
pub fn is_protected(pid: Pid, name: &str, kernel: bool) -> bool {
    // 0 is the idle task or the kernel. 1 is the first process on Unix, and 4
    // is the kernel on Windows.
    let fixed = pid <= 1 || (cfg!(windows) && pid == 4);
    fixed
        || kernel
        || pid == std::process::id()
        || VITAL.iter().any(|vital| vital.eq_ignore_ascii_case(name))
}

pub fn act(key: ProcessKey, name: &str, kernel: bool, action: Action) -> Result<(), ActionError> {
    if is_protected(key.pid, name, kernel) {
        return Err(ActionError::Protected);
    }
    system_act(key, action)
}
