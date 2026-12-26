//! Ends, suspends and reprioritizes processes.

use crate::process::start_time;
use rtm_model::{Action, ActionError, ProcessKey};
use std::io;

pub fn act(key: ProcessKey, action: Action) -> Result<(), ActionError> {
    // macOS has no handle that pins a process, so an ID could in theory be
    // reused between this check and the call below.
    if start_time(key.pid) != Some(key.start) {
        return Err(ActionError::Gone);
    }
    let pid = key.pid as libc::pid_t;
    // SAFETY: plain system calls.
    let code = unsafe {
        match action {
            Action::End => libc::kill(pid, libc::SIGTERM),
            Action::Kill => libc::kill(pid, libc::SIGKILL),
            Action::Suspend => libc::kill(pid, libc::SIGSTOP),
            Action::Resume => libc::kill(pid, libc::SIGCONT),
            Action::SetPriority(priority) => {
                libc::setpriority(libc::PRIO_PROCESS, key.pid, priority.nice())
            }
        }
    };
    if code == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error().into())
    }
}
