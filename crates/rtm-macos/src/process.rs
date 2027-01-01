//! Reads every process through libproc.

use rtm_model::{Pid, Priority, ProcessKey, ProcessState, ProcessText, RawProcess};
use rustc_hash::FxHashMap;
use std::{
    ffi::{CStr, c_char, c_int, c_void},
    io,
    sync::Arc,
};

/// Values of `pbi_status`.
const STATUS_STOPPED: u32 = 4;
const STATUS_ZOMBIE: u32 = 5;

#[repr(C)]
struct Timebase {
    numer: u32,
    denom: u32,
}

unsafe extern "C" {
    fn mach_timebase_info(info: *mut Timebase) -> c_int;
}

struct Known {
    start: u64,
    /// The kernel's short name, which changes when the process runs a new program.
    short_name: String,
    text: Arc<ProcessText>,
    seen: u64,
}

pub struct Processes {
    pids: Vec<c_int>,
    known: FxHashMap<Pid, Known>,
    users: FxHashMap<u32, String>,
    round: u64,
    /// Turns Mach time into nanoseconds: multiply, then divide. The two are
    /// equal on Intel, and 125 and 3 on Apple silicon.
    timebase: (u64, u64),
}

/// What every process shows to every user.
struct Basic {
    parent: Pid,
    uid: u32,
    status: u32,
    start: u64,
    nice: Option<i32>,
    short_name: String,
    long_name: String,
}

impl Processes {
    pub fn new() -> Self {
        let mut timebase = Timebase { numer: 1, denom: 1 };
        // SAFETY: the structure is valid for the write.
        unsafe { mach_timebase_info(&mut timebase) };
        Self {
            pids: Vec::new(),
            known: FxHashMap::default(),
            users: FxHashMap::default(),
            round: 0,
            timebase: (timebase.numer.into(), timebase.denom.max(1).into()),
        }
    }

    pub fn sample(&mut self, out: &mut Vec<RawProcess>) -> io::Result<()> {
        out.clear();
        self.round += 1;
        let pids = self.list()?;
        for pid in &pids {
            if let Some(process) = self.read(*pid) {
                out.push(process);
            }
        }
        self.pids = pids;
        let round = self.round;
        self.known.retain(|_, known| known.seen == round);
        Ok(())
    }

    /// The App Sandbox refuses `proc_listallpids`, but not this.
    #[cfg(feature = "store")]
    fn list(&mut self) -> io::Result<Vec<c_int>> {
        /// Size of `kinfo_proc`, and where it has the process ID, on 64 bits.
        const ENTRY: usize = 648;
        const PID: usize = 40;
        let mut pids = std::mem::take(&mut self.pids);
        pids.clear();
        let mut query = [libc::CTL_KERN, libc::KERN_PROC, libc::KERN_PROC_ALL];
        let raw = sysctl(&mut query).ok_or_else(io::Error::last_os_error)?;
        pids.extend(raw.as_chunks::<ENTRY>().0.iter().filter_map(|entry| {
            let (pid, _) = entry[PID..].split_first_chunk::<4>()?;
            Some(c_int::from_ne_bytes(*pid))
        }));
        // The app itself always runs, so without it the layout is not as expected.
        if !pids.contains(&(std::process::id() as c_int)) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(pids)
    }

    #[cfg(not(feature = "store"))]
    fn list(&mut self) -> io::Result<Vec<c_int>> {
        let mut pids = std::mem::take(&mut self.pids);
        pids.resize(pids.capacity().max(1024), 0);
        loop {
            let size = (pids.len() * size_of::<c_int>()) as c_int;
            // SAFETY: the buffer is valid for `size` bytes.
            let count = unsafe { libc::proc_listallpids(pids.as_mut_ptr().cast(), size) };
            if count <= 0 {
                return Err(io::Error::last_os_error());
            }
            // A full buffer means that the list may be cut off.
            if (count as usize) < pids.len() {
                pids.truncate(count as usize);
                return Ok(pids);
            }
            pids.resize(pids.len() * 2, 0);
        }
    }

    fn read(&mut self, pid: c_int) -> Option<RawProcess> {
        let id = pid as Pid;
        let basic = basic(pid)?;
        let known = match self.known.get_mut(&id) {
            Some(known) if known.start == basic.start && known.short_name == basic.short_name => {
                known
            }
            _ => {
                let user = self
                    .users
                    .entry(basic.uid)
                    .or_insert_with(|| user_name(basic.uid))
                    .clone();
                let known = Known {
                    start: basic.start,
                    text: Arc::new(read_text(pid, &basic, user)),
                    short_name: basic.short_name,
                    seen: 0,
                };
                self.known.insert(id, known);
                self.known.get_mut(&id)?
            }
        };
        known.seen = self.round;
        // Both answers are only for the user's own processes, or for root.
        let task = info::<libc::proc_taskinfo>(pid, libc::PROC_PIDTASKINFO);
        let usage = usage(pid);
        let state = match (basic.status, &task) {
            (STATUS_STOPPED, _) => ProcessState::Stopped,
            (STATUS_ZOMBIE, _) => ProcessState::Zombie,
            (_, Some(task)) if task.pti_numrunning > 0 => ProcessState::Running,
            _ => ProcessState::Sleeping,
        };
        let (multiply, divide) = self.timebase;
        Some(RawProcess {
            key: ProcessKey {
                pid: id,
                start: basic.start,
            },
            parent: basic.parent,
            text: Arc::clone(&known.text),
            state,
            threads: task.map_or(0, |task| task.pti_threadnum.max(0) as u32),
            // The sandbox only allows the second source.
            cpu_ns: usage
                .map(|usage| (usage.ri_user_time, usage.ri_system_time))
                .or(task.map(|task| (task.pti_total_user, task.pti_total_system)))
                .map(|(user, system)| {
                    let time = u128::from(user) + u128::from(system);
                    (time * u128::from(multiply) / u128::from(divide)) as u64
                }),
            // The first one is the number that Activity Monitor shows.
            memory: usage
                .map(|usage| usage.ri_phys_footprint)
                .or(task.map(|task| task.pti_resident_size)),
            io: usage.map(|usage| (usage.ri_diskio_bytesread, usage.ri_diskio_byteswritten)),
            priority: basic.nice.map(Priority::from_nice),
            kernel: pid == 0,
        })
    }
}

fn basic(pid: c_int) -> Option<Basic> {
    if let Some(info) = info::<libc::proc_bsdinfo>(pid, libc::PROC_PIDTBSDINFO) {
        return Some(Basic {
            parent: info.pbi_ppid,
            uid: info.pbi_uid,
            status: info.pbi_status,
            start: info.pbi_start_tvsec * 1_000_000 + info.pbi_start_tvusec,
            nice: Some(info.pbi_nice),
            short_name: text(&info.pbi_comm),
            long_name: text(&info.pbi_name),
        });
    }
    // Always allowed, but without the start time and the nice value.
    let info = info::<libc::proc_bsdshortinfo>(pid, libc::PROC_PIDT_SHORTBSDINFO)?;
    Some(Basic {
        parent: info.pbsi_ppid,
        uid: info.pbsi_uid,
        status: info.pbsi_status,
        start: 0,
        nice: None,
        short_name: text(&info.pbsi_comm),
        long_name: String::new(),
    })
}

/// The start time in the unit of [`ProcessKey`], or `None` when the process has
/// exited.
pub fn start_time(pid: Pid) -> Option<u64> {
    basic(pid as c_int).map(|basic| basic.start)
}

/// Calls `proc_pidinfo` for a structure of plain numbers.
fn info<T: Copy>(pid: c_int, flavor: c_int) -> Option<T> {
    let mut value = std::mem::MaybeUninit::<T>::uninit();
    let size = size_of::<T>() as c_int;
    // SAFETY: the buffer is valid for `size` bytes.
    let written = unsafe { libc::proc_pidinfo(pid, flavor, 0, value.as_mut_ptr().cast(), size) };
    // SAFETY: the call filled the whole structure.
    (written == size).then(|| unsafe { value.assume_init() })
}

fn usage(pid: c_int) -> Option<libc::rusage_info_v2> {
    let mut usage = std::mem::MaybeUninit::<libc::rusage_info_v2>::uninit();
    // SAFETY: the buffer matches the flavor.
    let code =
        unsafe { libc::proc_pid_rusage(pid, libc::RUSAGE_INFO_V2, usage.as_mut_ptr().cast()) };
    // SAFETY: on success the call filled the whole structure.
    (code == 0).then(|| unsafe { usage.assume_init() })
}

/// Text from a fixed array, up to the first zero.
fn text(raw: &[c_char]) -> String {
    let bytes: Vec<u8> = raw
        .iter()
        .take_while(|&&unit| unit != 0)
        .map(|&unit| unit as u8)
        .collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

fn read_text(pid: c_int, basic: &Basic, user: String) -> ProcessText {
    let path = path(pid);
    let name = path
        .rsplit('/')
        .find(|part| !part.is_empty())
        .or((!basic.long_name.is_empty()).then_some(&*basic.long_name))
        .unwrap_or(&basic.short_name);
    ProcessText {
        name: if pid == 0 { "kernel_task" } else { name }.to_owned(),
        description: app_name(&path).unwrap_or_default().to_owned(),
        command: arguments(pid)
            .filter(|all| !all.is_empty())
            .unwrap_or_else(|| path.clone()),
        path,
        user,
    }
}

/// The app that a program belongs to. Helpers are apps inside of the main app, so
/// the first one counts.
fn app_name(path: &str) -> Option<&str> {
    let (before, _) = path.split_once(".app/")?;
    before.rsplit('/').next()
}

fn path(pid: c_int) -> String {
    let mut buffer = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // SAFETY: the buffer is valid for the size given.
    let length =
        unsafe { libc::proc_pidpath(pid, buffer.as_mut_ptr().cast(), buffer.len() as u32) };
    String::from_utf8_lossy(&buffer[..length.max(0) as usize]).into_owned()
}

/// The command line. Only allowed for the user's own processes, or for root.
#[cfg(feature = "store")]
fn arguments(_: c_int) -> Option<String> {
    None
}

#[cfg(not(feature = "store"))]
fn arguments(pid: c_int) -> Option<String> {
    let mut query = [libc::CTL_KERN, libc::KERN_PROCARGS2, pid];
    let raw = sysctl(&mut query)?;
    // The argument count, the program path, zeros, and then the arguments. The
    // environment follows, so the count decides where to stop.
    let (count, rest) = raw.split_first_chunk::<4>()?;
    let count = usize::try_from(i32::from_ne_bytes(*count)).ok()?;
    let path_end = rest.iter().position(|&byte| byte == 0)?;
    let rest = &rest[path_end..];
    let first = rest.iter().position(|&byte| byte != 0)?;
    let arguments: Vec<_> = rest[first..]
        .split(|&byte| byte == 0)
        .take(count)
        .map(String::from_utf8_lossy)
        .collect();
    Some(arguments.join(" "))
}

/// Reads a system value of any length.
pub fn sysctl(query: &mut [c_int]) -> Option<Vec<u8>> {
    let mut length = 0;
    // SAFETY: a null buffer asks for the length only.
    let code = unsafe {
        libc::sysctl(
            query.as_mut_ptr(),
            query.len() as u32,
            std::ptr::null_mut(),
            &mut length,
            std::ptr::null_mut(),
            0,
        )
    };
    if code != 0 {
        return None;
    }
    // Leave room, because the value can grow between the two calls.
    length += length / 4 + 256;
    let mut buffer = vec![0u8; length];
    // SAFETY: the buffer is valid for `length` bytes.
    let code = unsafe {
        libc::sysctl(
            query.as_mut_ptr(),
            query.len() as u32,
            buffer.as_mut_ptr().cast::<c_void>(),
            &mut length,
            std::ptr::null_mut(),
            0,
        )
    };
    buffer.truncate(length);
    (code == 0).then_some(buffer)
}

fn user_name(uid: u32) -> String {
    let mut buffer = vec![0; 16 * 1024];
    // SAFETY: `passwd` only holds numbers and pointers, for which zero is valid.
    let mut entry: libc::passwd = unsafe { std::mem::zeroed() };
    let mut found = std::ptr::null_mut();
    // SAFETY: every pointer is valid for the call, and the size is the buffer's.
    let code = unsafe {
        libc::getpwuid_r(
            uid,
            &mut entry,
            buffer.as_mut_ptr(),
            buffer.len(),
            &mut found,
        )
    };
    if code != 0 || found.is_null() || entry.pw_name.is_null() {
        return uid.to_string();
    }
    // SAFETY: on success the name is a C string inside `buffer`, still alive.
    unsafe { CStr::from_ptr(entry.pw_name) }
        .to_string_lossy()
        .into_owned()
}
