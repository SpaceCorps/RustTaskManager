//! Which processes of a system must not be ended, whether it is this computer
//! or one that is only shown here.

use rtm_model::Pid;

/// Processes whose end takes the whole session or the machine down.
const MACOS: &[&str] = &["launchd", "WindowServer", "loginwindow"];
const WINDOWS: &[&str] = &[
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

/// `os` is written as in [`std::env::consts::OS`].
pub fn is_vital(os: &str, pid: Pid, name: &str, kernel: bool) -> bool {
    let vital: &[&str] = match os {
        "windows" => WINDOWS,
        "macos" => MACOS,
        _ => &[],
    };
    // 0 is the idle task or the kernel. 1 is the first process on Unix, and 4
    // is the kernel on Windows.
    pid <= 1
        || (os == "windows" && pid == 4)
        || kernel
        || vital.iter().any(|vital| vital.eq_ignore_ascii_case(name))
}
