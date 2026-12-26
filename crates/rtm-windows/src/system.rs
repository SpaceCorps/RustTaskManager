//! CPU, memory, disk and network counters of the whole system.

use crate::{
    narrow,
    nt::{self, Buffer},
    wide,
};
use rtm_model::{CoreTicks, Memory, RawDevice, RawSnapshot, SystemInfo, Volume};
use std::{
    io,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    sync::Arc,
    time::{Duration, SystemTime},
};
use windows_sys::Win32::{
    Foundation::INVALID_HANDLE_VALUE,
    NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_TABLE2},
    Storage::FileSystem::{
        CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, GetDiskFreeSpaceExW, GetDriveTypeW,
        GetLogicalDrives, OPEN_EXISTING,
    },
    System::{
        IO::DeviceIoControl,
        Ioctl::{DISK_PERFORMANCE, IOCTL_DISK_PERFORMANCE},
        ProcessStatus::{GetPerformanceInfo, PERFORMANCE_INFORMATION},
        Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW},
        SystemInformation::{
            GetLogicalProcessorInformationEx, GetSystemInfo, GetTickCount64, GlobalMemoryStatusEx,
            MEMORYSTATUSEX, RelationProcessorCore, SYSTEM_INFO,
        },
        Threading::GetActiveProcessorGroupCount,
        WindowsProgramming::DRIVE_FIXED,
    },
};

/// How many samples pass before looking for a disk that was plugged in.
const DISK_SCAN: u32 = 30;
const MAX_DISKS: usize = 32;

/// Bits of `InterfaceAndOperStatusFlags` in `MIB_IF_ROW2`.
const HARDWARE_INTERFACE: u8 = 1 << 0;
const FILTER_INTERFACE: u8 = 1 << 1;
const STATUS_UP: i32 = 1;

struct Disk {
    index: usize,
    name: Arc<str>,
    handle: OwnedHandle,
}

#[derive(Default)]
pub struct System {
    buffer: Buffer,
    disks: Vec<Disk>,
    round: u32,
}

impl System {
    pub fn sample(&mut self, out: &mut RawSnapshot) -> io::Result<()> {
        out.cores.clear();
        // SAFETY: a plain system call.
        let groups = unsafe { GetActiveProcessorGroupCount() };
        nt::cores(groups, &mut self.buffer, |core| {
            let total = (core.kernel + core.user) as u64;
            out.cores.push(CoreTicks {
                busy: total.saturating_sub(core.idle as u64),
                total,
            });
        })?;
        out.memory = self.memory()?;
        self.sample_disks(&mut out.disks);
        out.networks.clear();
        networks(&mut out.networks)
    }

    fn memory(&mut self) -> io::Result<Memory> {
        let mut status = MEMORYSTATUSEX {
            dwLength: size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        // SAFETY: the structure is valid and knows its size.
        if unsafe { GlobalMemoryStatusEx(&mut status) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut info = SYSTEM_INFO::default();
        // SAFETY: the structure is valid for the write.
        unsafe { GetSystemInfo(&mut info) };
        let page = u64::from(info.dwPageSize);
        let size = size_of::<PERFORMANCE_INFORMATION>() as u32;
        let mut performance = PERFORMANCE_INFORMATION {
            cb: size,
            ..Default::default()
        };
        // SAFETY: the structure is valid and has the size given.
        if unsafe { GetPerformanceInfo(&mut performance, size) } == 0 {
            return Err(io::Error::last_os_error());
        }
        // Without a page file there is nothing to show, so an error is no reason
        // to fail.
        let (swap_total, swap_used) = nt::page_files(&mut self.buffer).unwrap_or_default();
        Ok(Memory {
            total: status.ullTotalPhys,
            used: status.ullTotalPhys.saturating_sub(status.ullAvailPhys),
            swap_total: swap_total * page,
            swap_used: swap_used * page,
            cached: performance.SystemCache as u64 * page,
            committed: Some((
                performance.CommitTotal as u64 * page,
                performance.CommitLimit as u64 * page,
            )),
        })
    }

    fn sample_disks(&mut self, out: &mut Vec<RawDevice>) {
        if self.round.is_multiple_of(DISK_SCAN) {
            for index in 0..MAX_DISKS {
                if !self.disks.iter().any(|disk| disk.index == index)
                    && let Some(handle) = open_disk(index)
                {
                    self.disks.push(Disk {
                        index,
                        name: format!("Disk {index}").into(),
                        handle,
                    });
                }
            }
            self.disks.sort_by_key(|disk| disk.index);
        }
        self.round = self.round.wrapping_add(1);
        out.clear();
        // A disk that was unplugged stops answering.
        self.disks.retain(|disk| match disk_counters(&disk.handle) {
            Some((input, output, busy_ns)) => {
                out.push(RawDevice {
                    name: Arc::clone(&disk.name),
                    input,
                    output,
                    busy_ns: Some(busy_ns),
                });
                true
            }
            None => false,
        });
    }
}

/// Asks for no access at all, which is enough to read the counters and needs no
/// administrator rights.
fn open_disk(index: usize) -> Option<OwnedHandle> {
    let path = wide(&format!(r"\\.\PhysicalDrive{index}"));
    // SAFETY: the path ends with a zero, and the other pointers may be null.
    let handle = unsafe {
        CreateFileW(
            path.as_ptr(),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return None;
    }
    // SAFETY: the call returned a new handle that nothing else owns.
    Some(unsafe { OwnedHandle::from_raw_handle(handle) })
}

fn disk_counters(disk: &OwnedHandle) -> Option<(u64, u64, u64)> {
    let mut counters = DISK_PERFORMANCE::default();
    let mut returned = 0;
    // SAFETY: the handle is open, and the output buffer has the size given.
    let ok = unsafe {
        DeviceIoControl(
            disk.as_raw_handle(),
            IOCTL_DISK_PERFORMANCE,
            std::ptr::null(),
            0,
            (&raw mut counters).cast(),
            size_of::<DISK_PERFORMANCE>() as u32,
            &mut returned,
            std::ptr::null_mut(),
        )
    };
    // Both times count units of 100 nanoseconds, and the query time is a clock.
    let busy = counters.QueryTime.saturating_sub(counters.IdleTime);
    (ok != 0).then_some((
        counters.BytesRead as u64,
        counters.BytesWritten as u64,
        busy as u64 * 100,
    ))
}

fn networks(out: &mut Vec<RawDevice>) -> io::Result<()> {
    let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
    // SAFETY: `table` is valid for the write.
    let code = unsafe { GetIfTable2(&mut table) };
    if code != 0 {
        return Err(io::Error::from_raw_os_error(code as i32));
    }
    // SAFETY: on success the table holds `NumEntries` rows, until it is freed.
    let rows = unsafe {
        std::slice::from_raw_parts(
            (&raw const (*table).Table).cast(),
            (*table).NumEntries as usize,
        )
    };
    out.extend(rows.iter().filter_map(|row| {
        let row: &windows_sys::Win32::NetworkManagement::IpHelper::MIB_IF_ROW2 = row;
        // Windows lists each adapter once more for every filter driver on it.
        let flags = row.InterfaceAndOperStatusFlags._bitfield;
        let real = flags & HARDWARE_INTERFACE != 0 && flags & FILTER_INTERFACE == 0;
        (real && row.OperStatus == STATUS_UP).then(|| RawDevice {
            name: narrow(&row.Alias).into(),
            input: row.InOctets,
            output: row.OutOctets,
            busy_ns: None,
        })
    }));
    // SAFETY: the table came from GetIfTable2, and `rows` is not used again.
    unsafe { FreeMibTable(table.cast()) };
    Ok(())
}

pub fn info() -> SystemInfo {
    let mut name = [0u16; 128];
    let mut mhz = [0u16; 2];
    let has_name = registry("ProcessorNameString", RRF_RT_REG_SZ, &mut name);
    let has_mhz = registry("~MHz", RRF_RT_REG_DWORD, &mut mhz);
    // SAFETY: a plain system call.
    let uptime = Duration::from_millis(unsafe { GetTickCount64() });
    SystemInfo {
        cpu_name: if has_name {
            narrow(&name).trim().to_owned()
        } else {
            String::new()
        },
        cores: cores(),
        base_mhz: has_mhz.then(|| u32::from(mhz[1]) << 16 | u32::from(mhz[0])),
        booted: SystemTime::now().checked_sub(uptime),
    }
}

/// Reads a value that describes the first CPU.
fn registry(value: &str, kind: u32, out: &mut [u16]) -> bool {
    let key = wide(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0");
    let value = wide(value);
    let mut size = size_of_val(out) as u32;
    // SAFETY: both names end with a zero, and the buffer has the size given.
    let code = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            value.as_ptr(),
            kind,
            std::ptr::null_mut(),
            out.as_mut_ptr().cast(),
            &mut size,
        )
    };
    code == 0
}

/// Counts physical cores. The answer has one record for each, and each record
/// starts with a kind and its own size.
fn cores() -> Option<u32> {
    let mut size = 0;
    // SAFETY: a null buffer asks for the size only.
    unsafe {
        GetLogicalProcessorInformationEx(RelationProcessorCore, std::ptr::null_mut(), &mut size);
    }
    let mut words = vec![0u64; (size as usize).div_ceil(8)];
    // SAFETY: the buffer is valid for `size` bytes and aligned for the records.
    let ok = unsafe {
        GetLogicalProcessorInformationEx(
            RelationProcessorCore,
            words.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if ok == 0 {
        return None;
    }
    let (mut offset, mut count) = (0, 0);
    while let Some(word) = words.get(offset / 8).filter(|_| offset < size as usize) {
        // The size is in the upper half on every Windows, which is little-endian.
        let length = (word >> 32) as usize;
        if length == 0 {
            break;
        }
        offset += length;
        count += 1;
    }
    Some(count)
}

pub fn volumes() -> Vec<Volume> {
    // SAFETY: a plain system call.
    let drives = unsafe { GetLogicalDrives() };
    (0..26)
        .filter(|bit| drives & (1 << bit) != 0)
        .filter_map(|bit| {
            let mount = format!("{}:", char::from(b'A' + bit));
            let root = wide(&format!("{mount}\\"));
            let (mut free, mut total) = (0, 0);
            // SAFETY: the path ends with a zero, and both numbers are valid for
            // the write.
            let ok = unsafe {
                GetDriveTypeW(root.as_ptr()) == DRIVE_FIXED
                    && GetDiskFreeSpaceExW(
                        root.as_ptr(),
                        &mut free,
                        &mut total,
                        std::ptr::null_mut(),
                    ) != 0
            };
            (ok && total > 0).then_some(Volume { mount, total, free })
        })
        .collect()
}
