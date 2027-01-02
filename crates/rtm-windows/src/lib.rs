//! Windows backend: NT and Win32 system calls.
#![cfg(windows)]

mod control;
mod nt;
mod process;
mod sockets;
mod system;
mod version;

pub use control::act;

use rtm_model::{Backend, Connection, RawSnapshot, SystemInfo, Volume};
use std::{
    io,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
};
use windows_sys::Win32::{Foundation::HANDLE, System::Threading::OpenProcess};

pub struct WindowsBackend {
    processes: process::Processes,
    system: system::System,
    gpus: rtm_windows_gpu::Gpus,
}

impl WindowsBackend {
    pub fn new() -> io::Result<Self> {
        Ok(Self {
            processes: process::Processes::default(),
            system: system::System::default(),
            gpus: rtm_windows_gpu::Gpus::default(),
        })
    }
}

impl Backend for WindowsBackend {
    fn sample(&mut self, out: &mut RawSnapshot) -> io::Result<()> {
        self.system.sample(out)?;
        self.gpus.sample(&mut out.gpus);
        self.processes.sample(&mut out.processes)
    }

    fn info(&mut self) -> SystemInfo {
        system::info()
    }

    fn volumes(&mut self) -> Vec<Volume> {
        system::volumes()
    }

    fn connections(&mut self) -> io::Result<Vec<Connection>> {
        sockets::connections()
    }
}

struct Process(OwnedHandle);

impl Process {
    fn open(pid: u32, access: u32) -> io::Result<Self> {
        // SAFETY: a plain system call.
        let handle = unsafe { OpenProcess(access, 0, pid) };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the call returned a new handle that nothing else owns.
        Ok(Self(unsafe { OwnedHandle::from_raw_handle(handle) }))
    }

    fn raw(&self) -> HANDLE {
        self.0.as_raw_handle()
    }
}

/// Text for a Win32 call: UTF-16 with a zero at the end.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Text from a Win32 call, up to the first zero.
fn narrow(text: &[u16]) -> String {
    let end = text
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(text.len());
    String::from_utf16_lossy(&text[..end])
}
