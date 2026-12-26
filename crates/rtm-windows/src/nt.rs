//! The NT calls that Win32 has no fast equivalent for. One call returns every
//! process with all its counters, without opening any of them. The layouts are
//! the ones in the `phnt` headers of System Informer.

use std::{ffi::c_void, io};
use windows_sys::Win32::Foundation::{HANDLE, NTSTATUS};

windows_link::link!("ntdll.dll" "system" fn NtQuerySystemInformation(class: i32, buffer: *mut c_void, length: u32, needed: *mut u32) -> NTSTATUS);
windows_link::link!("ntdll.dll" "system" fn NtQuerySystemInformationEx(class: i32, input: *const c_void, input_length: u32, buffer: *mut c_void, length: u32, needed: *mut u32) -> NTSTATUS);
windows_link::link!("ntdll.dll" "system" fn NtQueryInformationProcess(process: HANDLE, class: i32, buffer: *mut c_void, length: u32, needed: *mut u32) -> NTSTATUS);
windows_link::link!("ntdll.dll" "system" fn NtSuspendProcess(process: HANDLE) -> NTSTATUS);
windows_link::link!("ntdll.dll" "system" fn NtResumeProcess(process: HANDLE) -> NTSTATUS);
windows_link::link!("ntdll.dll" "system" fn RtlNtStatusToDosError(status: NTSTATUS) -> u32);

const PROCESS_INFORMATION: i32 = 5;
const PROCESSOR_PERFORMANCE: i32 = 8;
const PAGE_FILES: i32 = 18;
const PROCESS_PATH: i32 = 88;
const PROCESS_COMMAND_LINE: i32 = 60;

const LENGTH_MISMATCH: NTSTATUS = 0xC000_0004_u32 as i32;
const BUFFER_OVERFLOW: NTSTATUS = 0x8000_0005_u32 as i32;
const BUFFER_TOO_SMALL: NTSTATUS = 0xC000_0023_u32 as i32;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct UnicodeString {
    /// In bytes.
    pub length: u16,
    pub capacity: u16,
    pub buffer: *const u16,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ProcessInfo {
    pub next: u32,
    pub threads: u32,
    pub private_working_set: i64,
    pub hard_faults: u32,
    pub most_threads: u32,
    pub cycles: u64,
    pub created: i64,
    pub user_time: i64,
    pub kernel_time: i64,
    pub name: UnicodeString,
    pub base_priority: i32,
    pub pid: usize,
    pub parent: usize,
    pub handles: u32,
    pub session: u32,
    pub unique_key: usize,
    pub peak_virtual_size: usize,
    pub virtual_size: usize,
    pub page_faults: u32,
    pub peak_working_set: usize,
    pub working_set: usize,
    pub pools: [usize; 4],
    pub page_file: usize,
    pub peak_page_file: usize,
    pub private_pages: usize,
    pub read_operations: i64,
    pub write_operations: i64,
    pub other_operations: i64,
    pub read_bytes: i64,
    pub write_bytes: i64,
    pub other_bytes: i64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ThreadInfo {
    pub kernel_time: i64,
    pub user_time: i64,
    pub created: i64,
    pub wait_time: u32,
    pub start_address: usize,
    pub process: usize,
    pub thread: usize,
    pub priority: i32,
    pub base_priority: i32,
    pub context_switches: u32,
    pub state: u32,
    pub wait_reason: u32,
}

#[cfg(target_pointer_width = "64")]
const _: () = {
    assert!(size_of::<ProcessInfo>() == 0x100);
    assert!(size_of::<ThreadInfo>() == 0x50);
};

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct CoreInfo {
    pub idle: i64,
    /// Includes the idle time.
    pub kernel: i64,
    pub user: i64,
    pub dpc: i64,
    pub interrupt: i64,
    pub interrupts: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct PageFileInfo {
    next: u32,
    total: u32,
    used: u32,
    peak: u32,
    name: UnicodeString,
}

pub fn check(status: NTSTATUS) -> io::Result<()> {
    if status >= 0 {
        return Ok(());
    }
    // SAFETY: a plain conversion.
    let code = unsafe { RtlNtStatusToDosError(status) };
    Err(io::Error::from_raw_os_error(code as i32))
}

/// A buffer that every record type here can start in.
#[derive(Default)]
pub struct Buffer {
    /// Whole `u64`s, because the records need 8-byte alignment.
    words: Vec<u64>,
    /// In bytes, and never more than `words` holds.
    length: usize,
}

impl Buffer {
    /// Calls `query` with a buffer, and grows the buffer until the answer fits.
    fn fill(
        &mut self,
        mut query: impl FnMut(*mut c_void, u32, &mut u32) -> NTSTATUS,
    ) -> io::Result<()> {
        if self.words.is_empty() {
            self.words.resize(64, 0);
        }
        loop {
            let size = self.words.len() * 8;
            let mut needed = 0;
            let status = query(self.words.as_mut_ptr().cast(), size as u32, &mut needed);
            if matches!(status, LENGTH_MISMATCH | BUFFER_OVERFLOW | BUFFER_TOO_SMALL) {
                // Leave room, because new processes start between the two calls.
                let wanted = (needed as usize).max(size) / 8;
                self.words.resize(wanted + wanted / 4 + 8, 0);
                continue;
            }
            self.length = 0;
            check(status)?;
            self.length = (needed as usize).min(size);
            return Ok(());
        }
    }

    /// Reads a record, or `None` when it doesn't fit inside the answer.
    pub fn read<T: Copy>(&self, offset: usize) -> Option<T> {
        if offset.checked_add(size_of::<T>())? > self.length {
            return None;
        }
        // SAFETY: the record is inside the buffer. The types here only hold
        // numbers and pointers, so every bit pattern is valid.
        Some(unsafe {
            self.words
                .as_ptr()
                .cast::<u8>()
                .add(offset)
                .cast::<T>()
                .read_unaligned()
        })
    }

    /// The text of a string that points into this buffer.
    pub fn text(&self, string: &UnicodeString) -> String {
        let start = (string.buffer as usize).wrapping_sub(self.words.as_ptr() as usize);
        let units: Vec<u16> = (0..usize::from(string.length) / 2)
            .map_while(|index| self.read(start.checked_add(index * 2)?))
            .collect();
        String::from_utf16_lossy(&units)
    }
}

pub fn processes(buffer: &mut Buffer) -> io::Result<()> {
    buffer.fill(|data, size, needed| {
        // SAFETY: `data` is valid for `size` bytes.
        unsafe { NtQuerySystemInformation(PROCESS_INFORMATION, data, size, needed) }
    })
}

/// Calls `each` for every logical CPU of every processor group.
pub fn cores(groups: u16, buffer: &mut Buffer, mut each: impl FnMut(CoreInfo)) -> io::Result<()> {
    let mut read_all = |buffer: &Buffer| {
        let mut offset = 0;
        while let Some(core) = buffer.read(offset) {
            each(core);
            offset += size_of::<CoreInfo>();
        }
    };
    // One group holds up to 64 CPUs. The plain call only sees the first group.
    if groups > 1 {
        for group in 0..groups {
            fill_cores(buffer, |data, size, needed| {
                // SAFETY: both buffers are valid for the sizes given.
                unsafe {
                    NtQuerySystemInformationEx(
                        PROCESSOR_PERFORMANCE,
                        (&raw const group).cast(),
                        size_of::<u16>() as u32,
                        data,
                        size,
                        needed,
                    )
                }
            })?;
            read_all(buffer);
        }
    } else {
        fill_cores(buffer, |data, size, needed| {
            // SAFETY: `data` is valid for `size` bytes.
            unsafe { NtQuerySystemInformation(PROCESSOR_PERFORMANCE, data, size, needed) }
        })?;
        read_all(buffer);
    }
    Ok(())
}

/// This call wants a size that is a whole number of records.
fn fill_cores(
    buffer: &mut Buffer,
    mut query: impl FnMut(*mut c_void, u32, &mut u32) -> NTSTATUS,
) -> io::Result<()> {
    let record = size_of::<CoreInfo>() as u32;
    // Enough for a full group, so the size never has to grow.
    buffer.words.resize(buffer.words.len().max(64 * 6), 0);
    buffer.fill(|data, size, needed| query(data, size / record * record, needed))
}

/// The size and the used part of all page files, in pages.
pub fn page_files(buffer: &mut Buffer) -> io::Result<(u64, u64)> {
    buffer.fill(|data, size, needed| {
        // SAFETY: `data` is valid for `size` bytes.
        unsafe { NtQuerySystemInformation(PAGE_FILES, data, size, needed) }
    })?;
    let (mut offset, mut total, mut used) = (0, 0, 0);
    while let Some(file) = buffer.read::<PageFileInfo>(offset) {
        total += u64::from(file.total);
        used += u64::from(file.used);
        if file.next == 0 {
            break;
        }
        offset += file.next as usize;
    }
    Ok((total, used))
}

#[repr(C)]
struct ProcessPath {
    pid: usize,
    path: UnicodeString,
}

/// The program file of any process, also when it can't be opened. The path
/// starts with a device and not with a drive letter.
pub fn device_path(pid: u32) -> io::Result<String> {
    let mut text = vec![0u16; 1024];
    let mut query = ProcessPath {
        pid: pid as usize,
        path: UnicodeString {
            length: 0,
            capacity: (text.len() * 2) as u16,
            buffer: text.as_mut_ptr(),
        },
    };
    // SAFETY: the structure is valid, and its text buffer has the capacity given.
    check(unsafe {
        NtQuerySystemInformation(
            PROCESS_PATH,
            (&raw mut query).cast(),
            size_of::<ProcessPath>() as u32,
            std::ptr::null_mut(),
        )
    })?;
    text.truncate(usize::from(query.path.length) / 2);
    Ok(String::from_utf16_lossy(&text))
}

pub fn command_line(process: HANDLE) -> io::Result<String> {
    let mut buffer = Buffer::default();
    buffer.fill(|data, size, needed| {
        // SAFETY: `data` is valid for `size` bytes.
        unsafe { NtQueryInformationProcess(process, PROCESS_COMMAND_LINE, data, size, needed) }
    })?;
    Ok(buffer
        .read::<UnicodeString>(0)
        .map(|string| buffer.text(&string))
        .unwrap_or_default())
}

pub fn suspend(process: HANDLE) -> io::Result<()> {
    // SAFETY: the caller holds an open handle.
    check(unsafe { NtSuspendProcess(process) })
}

pub fn resume(process: HANDLE) -> io::Result<()> {
    // SAFETY: the caller holds an open handle.
    check(unsafe { NtResumeProcess(process) })
}
