//! CPU, memory and network counters of the whole system, and local volumes.

use crate::process::sysctl;
use rtm_model::{CoreTicks, Memory, RawDevice, RawSnapshot, SystemInfo, Volume};
use std::{
    ffi::{CStr, c_char, c_int},
    io,
    mem::MaybeUninit,
    time::{Duration, SystemTime},
};

const HOST_VM_INFO64: c_int = 4;
/// `CPU_STATE_IDLE`, and the number of states that each core reports.
const STATE_IDLE: usize = 2;
const STATES: usize = 4;

unsafe extern "C" {
    /// The page size that `host_statistics64` counts in. It differs from the
    /// size that a program sees when it runs under Rosetta.
    static vm_kernel_page_size: usize;
}

pub struct System {
    host: libc::mach_port_t,
    total_memory: u64,
}

impl System {
    pub fn new() -> io::Result<Self> {
        let total_memory = by_name::<u64>(c"hw.memsize").ok_or_else(io::Error::last_os_error)?;
        // SAFETY: a plain system call. Each call adds a reference to the port, so
        // the program makes it once and keeps the answer.
        #[allow(deprecated)]
        let host = unsafe { libc::mach_host_self() };
        Ok(Self { host, total_memory })
    }

    pub fn sample(&mut self, out: &mut RawSnapshot) -> io::Result<()> {
        self.cores(&mut out.cores)?;
        out.memory = self.memory()?;
        networks(&mut out.networks);
        Ok(())
    }

    fn cores(&self, out: &mut Vec<CoreTicks>) -> io::Result<()> {
        out.clear();
        let (mut cores, mut length) = (0, 0);
        let mut info: libc::processor_info_array_t = std::ptr::null_mut();
        // SAFETY: every pointer is valid for the write.
        let code = unsafe {
            libc::host_processor_info(
                self.host,
                libc::PROCESSOR_CPU_LOAD_INFO,
                &mut cores,
                &mut info,
                &mut length,
            )
        };
        if code != 0 || info.is_null() {
            return Err(io::Error::other(format!("host_processor_info: {code}")));
        }
        // SAFETY: on success the kernel mapped `length` numbers at `info`.
        let ticks = unsafe { std::slice::from_raw_parts(info.cast::<u32>(), length as usize) };
        out.extend(ticks.as_chunks::<STATES>().0.iter().map(|core| {
            let total = core.iter().map(|&ticks| u64::from(ticks)).sum();
            CoreTicks {
                busy: total - u64::from(core[STATE_IDLE]),
                total,
            }
        }));
        // SAFETY: the mapping belongs to this program and is not used again.
        #[allow(deprecated)]
        unsafe {
            libc::vm_deallocate(
                libc::mach_task_self(),
                info as libc::vm_address_t,
                length as usize * size_of::<c_int>(),
            );
        }
        Ok(())
    }

    fn memory(&self) -> io::Result<Memory> {
        let mut vm = MaybeUninit::<libc::vm_statistics64>::zeroed();
        let mut count = (size_of::<libc::vm_statistics64>() / size_of::<c_int>()) as u32;
        // SAFETY: the buffer holds `count` numbers.
        let code = unsafe {
            libc::host_statistics64(
                self.host,
                HOST_VM_INFO64,
                vm.as_mut_ptr().cast(),
                &mut count,
            )
        };
        if code != 0 {
            return Err(io::Error::other(format!("host_statistics64: {code}")));
        }
        // SAFETY: the structure only holds numbers and started as zeros.
        // `vm_kernel_page_size` is set before the program starts.
        let (vm, page) = unsafe { (vm.assume_init(), vm_kernel_page_size as u64) };
        // The same sum as "Memory Used" in Activity Monitor: apps, wired and
        // compressed.
        let apps = u64::from(vm.internal_page_count).saturating_sub(u64::from(vm.purgeable_count));
        let pages = apps + u64::from(vm.wire_count) + u64::from(vm.compressor_page_count);
        let swap = by_name::<libc::xsw_usage>(c"vm.swapusage");
        Ok(Memory {
            total: self.total_memory,
            used: (pages * page).min(self.total_memory),
            swap_total: swap.map_or(0, |swap| swap.xsu_total),
            swap_used: swap.map_or(0, |swap| swap.xsu_used),
            cached: (u64::from(vm.external_page_count) + u64::from(vm.purgeable_count)) * page,
            committed: None,
        })
    }
}

/// Reads a system value of a fixed size. `T` must be plain numbers.
fn by_name<T: Copy>(name: &CStr) -> Option<T> {
    let mut value = MaybeUninit::<T>::uninit();
    let mut length = size_of::<T>();
    // SAFETY: the name is a C string, and the buffer holds `length` bytes.
    let code = unsafe {
        libc::sysctlbyname(
            name.as_ptr(),
            value.as_mut_ptr().cast(),
            &mut length,
            std::ptr::null_mut(),
            0,
        )
    };
    // SAFETY: the call filled the whole value.
    (code == 0 && length == size_of::<T>()).then(|| unsafe { value.assume_init() })
}

pub fn info() -> SystemInfo {
    SystemInfo {
        cpu_name: text_by_name(c"machdep.cpu.brand_string").unwrap_or_default(),
        cores: by_name::<c_int>(c"hw.physicalcpu").map(|cores| cores as u32),
        // Apple silicon does not tell its speed.
        base_mhz: by_name::<u64>(c"hw.cpufrequency").map(|hertz| (hertz / 1_000_000) as u32),
        booted: by_name::<libc::timeval>(c"kern.boottime").and_then(|time| {
            SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(time.tv_sec as u64))
        }),
    }
}

fn text_by_name(name: &CStr) -> Option<String> {
    let mut buffer = [0u8; 256];
    let mut length = buffer.len();
    // SAFETY: the name is a C string, and the buffer holds `length` bytes.
    let code = unsafe {
        libc::sysctlbyname(
            name.as_ptr(),
            buffer.as_mut_ptr().cast(),
            &mut length,
            std::ptr::null_mut(),
            0,
        )
    };
    let text = CStr::from_bytes_until_nul(&buffer).ok()?;
    (code == 0).then(|| text.to_string_lossy().into_owned())
}

fn networks(out: &mut Vec<RawDevice>) {
    out.clear();
    let mut query = [libc::CTL_NET, libc::PF_ROUTE, 0, 0, libc::NET_RT_IFLIST2, 0];
    let messages = sysctl(&mut query).unwrap_or_default();
    let mut rest = messages.as_slice();
    // Every message starts with its length as 16 bits, a version and a type.
    while let [low, high, _, kind, ..] = *rest {
        let length = usize::from(u16::from_ne_bytes([low, high]));
        if length == 0 || length > rest.len() {
            break;
        }
        if c_int::from(kind) == libc::RTM_IFINFO2 && length >= size_of::<libc::if_msghdr2>() {
            // SAFETY: the message is long enough, and holds only numbers.
            let message = unsafe { rest.as_ptr().cast::<libc::if_msghdr2>().read_unaligned() };
            let name = adapter_name(message.ifm_index.into());
            // `en` is Ethernet and Wi-Fi. Tunnels and bridges would count the
            // same bytes twice.
            if name.starts_with("en") {
                out.push(RawDevice {
                    name: name.into(),
                    input: message.ifm_data.ifi_ibytes,
                    output: message.ifm_data.ifi_obytes,
                    busy_ns: None,
                });
            }
        }
        rest = &rest[length..];
    }
}

fn adapter_name(index: u32) -> String {
    let mut name = [0 as c_char; libc::IFNAMSIZ];
    // SAFETY: the buffer has the size that the call needs.
    if unsafe { libc::if_indextoname(index, name.as_mut_ptr()) }.is_null() {
        return String::new();
    }
    // SAFETY: on success the buffer holds a C string.
    unsafe { CStr::from_ptr(name.as_ptr()) }
        .to_string_lossy()
        .into_owned()
}

pub fn volumes() -> Vec<Volume> {
    // SAFETY: a null buffer asks for the count only.
    let count = unsafe { libc::getfsstat(std::ptr::null_mut(), 0, libc::MNT_NOWAIT) };
    let mut mounts: Vec<libc::statfs> = Vec::with_capacity(count.max(0) as usize + 4);
    let size = (mounts.capacity() * size_of::<libc::statfs>()) as c_int;
    // SAFETY: the buffer is valid for `size` bytes, and the call returns how many
    // entries it filled.
    unsafe {
        let count = libc::getfsstat(mounts.as_mut_ptr(), size, libc::MNT_NOWAIT);
        mounts.set_len((count.max(0) as usize).min(mounts.capacity()));
    }
    mounts
        .iter()
        .filter(|mount| mount.f_flags & libc::MNT_LOCAL as u32 != 0 && mount.f_blocks > 0)
        .filter_map(|mount| {
            // SAFETY: the kernel ends the path with a zero.
            let path = unsafe { CStr::from_ptr(mount.f_mntonname.as_ptr()) }
                .to_string_lossy()
                .into_owned();
            // The other mounts are hidden parts of the system volume.
            let shown = path == "/" || path.starts_with("/Volumes/");
            shown.then(|| Volume {
                mount: path,
                total: mount.f_blocks * u64::from(mount.f_bsize),
                free: mount.f_bavail * u64::from(mount.f_bsize),
            })
        })
        .collect()
}
