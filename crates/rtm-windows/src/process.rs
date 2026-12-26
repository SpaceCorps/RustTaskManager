//! Reads every process with one system call.

use crate::{
    Process, narrow,
    nt::{self, Buffer, ProcessInfo, ThreadInfo},
    version,
};
use rtm_model::{Pid, Priority, ProcessKey, ProcessState, ProcessText, RawProcess};
use rustc_hash::FxHashMap;
use std::{
    io,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    sync::Arc,
};
use windows_sys::Win32::{
    Security::{
        GetLengthSid, GetTokenInformation, LookupAccountSidW, TOKEN_QUERY, TOKEN_USER, TokenUser,
    },
    System::Threading::{
        OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    },
};

/// Values of `KTHREAD_STATE` and `KWAIT_REASON`.
const THREAD_RUNNING: u32 = 2;
const THREAD_WAITING: u32 = 5;
const WAIT_SUSPENDED: u32 = 5;

struct Known {
    start: u64,
    text: Arc<ProcessText>,
    seen: u64,
}

#[derive(Default)]
pub struct Processes {
    buffer: Buffer,
    known: FxHashMap<Pid, Known>,
    users: FxHashMap<Vec<u8>, String>,
    /// What each program file calls itself.
    descriptions: FxHashMap<String, String>,
    round: u64,
}

impl Processes {
    pub fn sample(&mut self, out: &mut Vec<RawProcess>) -> io::Result<()> {
        out.clear();
        self.round += 1;
        nt::processes(&mut self.buffer)?;
        let mut offset = 0;
        while let Some(info) = self.buffer.read::<ProcessInfo>(offset) {
            if let Some(process) = self.convert(&info, offset + size_of::<ProcessInfo>()) {
                out.push(process);
            }
            if info.next == 0 {
                break;
            }
            offset += info.next as usize;
        }
        let round = self.round;
        self.known.retain(|_, known| known.seen == round);
        Ok(())
    }

    fn convert(&mut self, info: &ProcessInfo, threads_at: usize) -> Option<RawProcess> {
        let pid = info.pid as Pid;
        // The idle process stands for unused CPU time, so it isn't a process.
        if pid == 0 {
            return None;
        }
        let start = info.created as u64;
        let known = match self.known.get_mut(&pid) {
            Some(known) if known.start == start => known,
            _ => {
                let mut text = read_text(pid, self.buffer.text(&info.name), &mut self.users);
                if !text.path.is_empty() {
                    let known = self.descriptions.entry(text.path.clone());
                    text.description = known
                        .or_insert_with_key(|path| version::description(path).unwrap_or_default())
                        .clone();
                }
                let text = Arc::new(text);
                self.known.insert(
                    pid,
                    Known {
                        start,
                        text,
                        seen: 0,
                    },
                );
                self.known.get_mut(&pid)?
            }
        };
        known.seen = self.round;
        let text = Arc::clone(&known.text);
        let kernel = pid == 4
            || matches!(
                &*text.name,
                "Registry" | "Memory Compression" | "Secure System"
            );
        // It has exited, and only an open handle keeps the record.
        if info.threads == 0 && !kernel {
            return None;
        }
        let memory = if info.private_working_set > 0 {
            info.private_working_set as u64
        } else {
            info.working_set as u64
        };
        Some(RawProcess {
            key: ProcessKey { pid, start },
            parent: info.parent as Pid,
            text,
            state: self.state(info.threads as usize, threads_at),
            threads: info.threads,
            // The unit is 100 nanoseconds.
            cpu_ns: Some((info.user_time + info.kernel_time) as u64 * 100),
            memory: Some(memory),
            io: Some((info.read_bytes as u64, info.write_bytes as u64)),
            priority: Some(match info.base_priority {
                ..=4 => Priority::Idle,
                5..=7 => Priority::Low,
                8..=9 => Priority::Normal,
                10..=12 => Priority::High,
                13.. => Priority::Highest,
            }),
            kernel,
        })
    }

    fn state(&self, count: usize, threads_at: usize) -> ProcessState {
        let mut suspended = count > 0;
        for index in 0..count {
            let at = threads_at + index * size_of::<ThreadInfo>();
            let Some(thread) = self.buffer.read::<ThreadInfo>(at) else {
                return ProcessState::Sleeping;
            };
            if thread.state == THREAD_RUNNING {
                return ProcessState::Running;
            }
            suspended &= thread.state == THREAD_WAITING && thread.wait_reason == WAIT_SUSPENDED;
        }
        if suspended {
            ProcessState::Stopped
        } else {
            ProcessState::Sleeping
        }
    }
}

fn read_text(pid: Pid, name: String, users: &mut FxHashMap<Vec<u8>, String>) -> ProcessText {
    let name = if name.is_empty() && pid == 4 {
        "System".to_owned()
    } else {
        name
    };
    // Fails for the processes of other users, unless run as administrator.
    let Ok(process) = Process::open(pid, PROCESS_QUERY_LIMITED_INFORMATION) else {
        // Programs open this form of the path like any other.
        let path = nt::device_path(pid)
            .ok()
            .filter(|path| path.starts_with('\\'))
            .map(|path| format!(r"\\?\GLOBALROOT{path}"))
            .unwrap_or_default();
        return ProcessText {
            name,
            path,
            ..ProcessText::default()
        };
    };
    let path = image_path(&process);
    let command = match nt::command_line(process.raw()) {
        Ok(command) if !command.is_empty() => command,
        _ => path.clone(),
    };
    ProcessText {
        name,
        description: String::new(),
        path,
        command,
        user: user(&process, users).unwrap_or_default(),
    }
}

fn image_path(process: &Process) -> String {
    let mut path = vec![0; 32 * 1024];
    let mut length = path.len() as u32;
    // SAFETY: the handle is open, and `path` holds `length` units.
    let ok =
        unsafe { QueryFullProcessImageNameW(process.raw(), 0, path.as_mut_ptr(), &mut length) };
    if ok == 0 {
        String::new()
    } else {
        narrow(&path)
    }
}

fn user(process: &Process, users: &mut FxHashMap<Vec<u8>, String>) -> Option<String> {
    let mut token = std::ptr::null_mut();
    // SAFETY: the handle is open and `token` is valid for the write.
    if unsafe { OpenProcessToken(process.raw(), TOKEN_QUERY, &mut token) } == 0 {
        return None;
    }
    // SAFETY: the call returned a new handle that nothing else owns.
    let token = unsafe { OwnedHandle::from_raw_handle(token) };
    // A TOKEN_USER and the longest SID need less than this.
    let mut buffer = [0u64; 32];
    let mut needed = 0;
    // SAFETY: the buffer is valid for the size given, and aligned for TOKEN_USER.
    let ok = unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            buffer.as_mut_ptr().cast(),
            size_of_val(&buffer) as u32,
            &mut needed,
        )
    };
    if ok == 0 {
        return None;
    }
    // SAFETY: on success the buffer starts with a TOKEN_USER, whose SID pointer
    // points into the same buffer.
    let (sid, sid_bytes) = unsafe {
        let sid = (*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid;
        let length = GetLengthSid(sid) as usize;
        (sid, std::slice::from_raw_parts(sid.cast::<u8>(), length))
    };
    if let Some(known) = users.get(sid_bytes) {
        return Some(known.clone());
    }
    let (mut name, mut domain) = ([0; 257], [0; 257]);
    let (mut name_length, mut domain_length) = (257, 257);
    let mut kind = 0;
    // SAFETY: the SID is valid, and both buffers hold the lengths given.
    let ok = unsafe {
        LookupAccountSidW(
            std::ptr::null(),
            sid,
            name.as_mut_ptr(),
            &mut name_length,
            domain.as_mut_ptr(),
            &mut domain_length,
            &mut kind,
        )
    };
    let name = if ok == 0 {
        String::new()
    } else {
        narrow(&name)
    };
    users.insert(sid_bytes.to_vec(), name.clone());
    Some(name)
}
