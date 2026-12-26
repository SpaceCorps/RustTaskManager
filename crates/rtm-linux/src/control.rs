//! Ends, suspends and reprioritizes processes.

use crate::parse;
use rtm_model::{Action, ActionError, ProcessKey};
use std::{
    fs, io,
    os::fd::{AsRawFd, FromRawFd, OwnedFd},
};

pub fn act(key: ProcessKey, action: Action) -> Result<(), ActionError> {
    let signal = match action {
        Action::End => libc::SIGTERM,
        Action::Kill => libc::SIGKILL,
        Action::Suspend => libc::SIGSTOP,
        Action::Resume => libc::SIGCONT,
        Action::SetPriority(priority) => return set_nice(key, priority.nice()),
    };
    // The descriptor pins the process. When the start time still matches after
    // it is open, the signal can't reach a new process with the same ID.
    let process = open_process(key.pid);
    check(key)?;
    // SAFETY: plain system calls with valid arguments. A null `siginfo` makes
    // the first one behave like `kill`.
    let result = unsafe {
        match &process {
            Ok(process) => libc::syscall(
                libc::SYS_pidfd_send_signal,
                process.as_raw_fd(),
                signal,
                std::ptr::null::<libc::siginfo_t>(),
                0,
            ),
            // Linux before 5.3 has no pidfd.
            Err(error) if error.raw_os_error() == Some(libc::ENOSYS) => {
                libc::kill(key.pid as i32, signal).into()
            }
            Err(error) => {
                return Err(io::Error::from_raw_os_error(error.raw_os_error().unwrap_or(0)).into());
            }
        }
    };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error().into())
    }
}

fn open_process(pid: u32) -> io::Result<OwnedFd> {
    // SAFETY: a plain system call.
    let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the call returned a new descriptor that nothing else owns.
    Ok(unsafe { OwnedFd::from_raw_fd(fd as i32) })
}

fn check(key: ProcessKey) -> Result<(), ActionError> {
    let text = fs::read(format!("/proc/{}/stat", key.pid)).map_err(|_| ActionError::Gone)?;
    match parse::stat(&text) {
        Some(stat) if stat.start == key.start => Ok(()),
        _ => Err(ActionError::Gone),
    }
}

/// On Linux the nice value belongs to a thread, so set it on each of them.
fn set_nice(key: ProcessKey, nice: i32) -> Result<(), ActionError> {
    check(key)?;
    let threads = fs::read_dir(format!("/proc/{}/task", key.pid)).map_err(|_| ActionError::Gone)?;
    for thread in threads.flatten() {
        let Some(id) = parse::number(thread.file_name().as_encoded_bytes()) else {
            continue;
        };
        // SAFETY: a plain system call.
        if unsafe { libc::setpriority(libc::PRIO_PROCESS, id as libc::id_t, nice) } != 0 {
            let error = io::Error::last_os_error();
            // A thread may have exited since the listing.
            if error.raw_os_error() != Some(libc::ESRCH) {
                // Lowering the nice value needs a privilege, and the kernel
                // answers EACCES or EPERM. Both mean "denied".
                return Err(error.into());
            }
        }
    }
    Ok(())
}
