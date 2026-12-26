//! Ends, suspends and reprioritizes processes.

use crate::{Process, nt};
use rtm_model::{Action, ActionError, Priority, ProcessKey};
use std::io;
use windows_sys::Win32::{
    Foundation::{ERROR_INVALID_PARAMETER, FILETIME, WAIT_OBJECT_0},
    System::Threading::{
        ABOVE_NORMAL_PRIORITY_CLASS, BELOW_NORMAL_PRIORITY_CLASS, GetProcessTimes,
        HIGH_PRIORITY_CLASS, IDLE_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS,
        PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_INFORMATION, PROCESS_SUSPEND_RESUME,
        PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, SetPriorityClass, TerminateProcess,
        WaitForSingleObject,
    },
};

pub fn act(key: ProcessKey, action: Action) -> Result<(), ActionError> {
    let access = match action {
        Action::End | Action::Kill => PROCESS_TERMINATE,
        Action::Suspend | Action::Resume => PROCESS_SUSPEND_RESUME,
        Action::SetPriority(_) => PROCESS_SET_INFORMATION,
    };
    let process = Process::open(
        key.pid,
        access | PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
    )
    .map_err(|error| {
        // Windows gives this answer for an ID that no process has.
        if error.raw_os_error() == Some(ERROR_INVALID_PARAMETER as i32) {
            ActionError::Gone
        } else {
            error.into()
        }
    })?;
    // The handle pins the process, so after this check the action can't reach a
    // new process with the same ID.
    if started(&process)? != key.start || has_exited(&process) {
        return Err(ActionError::Gone);
    }
    // SAFETY: the handle is open and has the access that each call needs.
    let ok = unsafe {
        match action {
            Action::End | Action::Kill => TerminateProcess(process.raw(), 1),
            Action::Suspend => return Ok(nt::suspend(process.raw())?),
            Action::Resume => return Ok(nt::resume(process.raw())?),
            Action::SetPriority(priority) => SetPriorityClass(
                process.raw(),
                match priority {
                    Priority::Idle => IDLE_PRIORITY_CLASS,
                    Priority::Low => BELOW_NORMAL_PRIORITY_CLASS,
                    Priority::Normal => NORMAL_PRIORITY_CLASS,
                    Priority::High => ABOVE_NORMAL_PRIORITY_CLASS,
                    Priority::Highest => HIGH_PRIORITY_CLASS,
                },
            ),
        }
    };
    if ok == 0 {
        Err(io::Error::last_os_error().into())
    } else {
        Ok(())
    }
}

/// The start time, in the same unit as the process list.
fn started(process: &Process) -> io::Result<u64> {
    let mut times = [FILETIME::default(); 4];
    let [created, exited, kernel, user] = &mut times;
    // SAFETY: the handle is open, and the four times are valid for the write.
    if unsafe { GetProcessTimes(process.raw(), created, exited, kernel, user) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(u64::from(created.dwHighDateTime) << 32 | u64::from(created.dwLowDateTime))
}

fn has_exited(process: &Process) -> bool {
    // SAFETY: the handle is open and allows waiting.
    unsafe { WaitForSingleObject(process.raw(), 0) == WAIT_OBJECT_0 }
}
