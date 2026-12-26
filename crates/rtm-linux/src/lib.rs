//! Linux backend: `/proc`, `/sys` and pidfd.
#![cfg(target_os = "linux")]

mod control;
mod parse;
mod process;
mod sockets;
mod system;

pub use control::act;

use rtm_model::{Backend, Connection, RawSnapshot, SystemInfo, Volume};
use std::{fs::File, io, os::unix::fs::FileExt};

pub struct LinuxBackend {
    processes: process::Processes,
    system: system::System,
}

impl LinuxBackend {
    pub fn new() -> io::Result<Self> {
        Ok(Self {
            processes: process::Processes::new(),
            system: system::System::new()?,
        })
    }
}

impl Backend for LinuxBackend {
    fn sample(&mut self, out: &mut RawSnapshot) -> io::Result<()> {
        self.system.sample(out)?;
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

/// Reads a whole `/proc` file through a descriptor that stays open, which skips
/// the path lookup of a new `open`. The result borrows `buffer`.
fn read_again<'a>(file: &File, buffer: &'a mut Vec<u8>) -> io::Result<&'a [u8]> {
    if buffer.is_empty() {
        buffer.resize(4096, 0);
    }
    let mut length = 0;
    loop {
        let read = file.read_at(&mut buffer[length..], length as u64)?;
        length += read;
        if read == 0 {
            return Ok(&buffer[..length]);
        }
        if length == buffer.len() {
            buffer.resize(length * 2, 0);
        }
    }
}

/// Like [`read_again`], for the short files of one process. The kernel writes
/// each of them in one go, so a read that leaves room has all of it, and the
/// second read that looks for the end can be skipped.
fn read_short<'a>(file: &File, buffer: &'a mut Vec<u8>) -> io::Result<&'a [u8]> {
    if buffer.is_empty() {
        buffer.resize(4096, 0);
    }
    let length = file.read_at(buffer, 0)?;
    if length < buffer.len() {
        return Ok(&buffer[..length]);
    }
    read_again(file, buffer)
}
